//! OEM computability and evaluation (CCSDS ODM 502.0-B-3 §5.2.3–5.2.4).
//!
//! `crate::ccsds::parse_oem` reads the syntax; this module decides whether a parsed message can be
//! computed with and evaluates it on the internal TAI timeline in ICRF km and km/s. The rules are
//! written from the standard's semantics; no standard text or example is copied.
//! - One time system for the whole message, converted with `crate::timecode` (CCSDS 301.0-B-4 §3.5);
//!   one object.
//! - Epochs strictly increase inside a segment and lie in [START_TIME, STOP_TIME].
//! - The useable span is USEABLE_START/STOP_TIME when given, otherwise the first and last data
//!   line; it must lie inside the data lines. Consecutive useable spans may share only an endpoint.
//! - REF_FRAME ICRF and GCRF are used as ICRF axes; EME2000 and J2000 are rotated by the constant
//!   `stkcraft-frames` frame bias. Frames that need velocity transport are refused for now.
//! - CENTER_NAME must name a body of the `stkcraft-ephem` hierarchy.
//! - With neither interpolation keyword, only exact samples are available unless the caller
//!   selects a method and degree. Partial declarations fail. LAGRANGE degree d uses d+1 lines,
//!   HERMITE odd degree d uses (d+1)/2 position and velocity pairs, LINEAR needs degree 1.
//! - Evaluation uses only the segment whose useable span holds the request (the later one at a
//!   shared endpoint), never mixes segments and never extrapolates. A window may use lines outside
//!   the useable span, which is what such extra lines are for.
//!
//! Accuracy against an external oracle is unverified.

use std::fmt;

use stkcraft_ephem::BodyId;
use stkcraft_math::Vec3;
use stkcraft_mathlib::formulas::num::{MAX_INTERPOLATION_POINTS, hermite_with_derivative, lagrange};
use stkcraft_time::Epoch;
use stkcraft_trace::json;

use crate::ccsds::{MAX_OEM_SEGMENTS, MAX_STATE_VECTORS, MAX_TEXT, Oem, OemSegment};
use crate::timecode::{TimeCodeError, TimeSystem, parse_ascii_time};

/// Most Hermite nodes (each carries a position and a velocity) in one window.
pub const MAX_HERMITE_NODES: usize = MAX_INTERPOLATION_POINTS / 2;
const MAX_TRACED_SEGMENTS: usize = 16;

/// Interpolation methods this program evaluates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OemInterpolation {
    /// Local evaluation policy only. This is never a message keyword value.
    SamplesOnly,
    Lagrange,
    Hermite,
    Linear,
}

impl OemInterpolation {
    /// Const label recorded at runtime by the `formats::oem::interpolation` DEBUG boundary.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SamplesOnly => "SAMPLES_ONLY",
            Self::Lagrange => "LAGRANGE",
            Self::Hermite => "HERMITE",
            Self::Linear => "LINEAR",
        }
    }
}

/// REF_FRAME values this program accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OemFrame {
    Icrf,
    Gcrf,
    Eme2000,
}

impl OemFrame {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Icrf => "ICRF",
            Self::Gcrf => "GCRF",
            Self::Eme2000 => "EME2000",
        }
    }
}

/// A checked OEM segment. States are ICRF km and km/s relative to `center`.
#[derive(Clone, Debug, PartialEq)]
pub struct EphemerisSegment {
    pub center: BodyId,
    pub source_frame: OemFrame,
    pub method: OemInterpolation,
    /// True only for a caller selection filling in two absent interpolation keywords.
    pub user_selected: bool,
    pub degree: u32,
    pub points: usize,
    pub start: Epoch,
    pub stop: Epoch,
    pub useable_start: Epoch,
    pub useable_stop: Epoch,
    pub epochs: Vec<Epoch>,
    pub states_icrf: Vec<[f64; 6]>,
}

/// A computable OEM on the internal TAI timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct OemEphemeris {
    pub time_system: TimeSystem,
    pub segments: Vec<EphemerisSegment>,
}

/// A sampled or interpolated state in ICRF km and km/s relative to `center`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OemState {
    pub position_km: [f64; 3],
    pub velocity_kms: [f64; 3],
    pub center: BodyId,
    pub segment: usize,
    pub window_start: usize,
    /// One for an exact sample, otherwise the number of records used to interpolate.
    pub window_size: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OemErrorKind {
    Time(TimeCodeError),
    UnsupportedVersion,
    UnsupportedField,
    InvalidMetadata,
    InputLimit,
    InconsistentStates,
    NonFiniteState,
    NoSegments,
    MixedObject,
    MixedTimeSystem,
    EpochOrder,
    BadSpan,
    StateOutsideSpan,
    BadUseable,
    UseableOverlap,
    UnsupportedFrame,
    UnknownCenter,
    MissingInterpolation,
    MissingDegree,
    UnsupportedInterpolation,
    UnusedInterpolation,
    BadDegree,
    TooManyPoints,
    TooFewStates,
    TimeRange,
    OutsideCoverage,
    /// The request lies between two useable spans: after `previous_stop` and before `next_start`.
    /// Segments are never interpolated across, so there is no state there.
    CoverageGap {
        previous_stop: Epoch,
        next_start: Epoch,
    },
    IllConditioned,
    InterpolationFailed,
}

impl OemErrorKind {
    /// Const label recorded at runtime by the evaluator and state-query DEBUG boundaries.
    /// Time-code failures keep the `TimeCodeError` class.
    pub const fn class(&self) -> &'static str {
        match self {
            Self::Time(error) => error.class(),
            Self::UnsupportedVersion => "unsupported_version",
            Self::UnsupportedField => "unsupported_field",
            Self::InvalidMetadata => "invalid_metadata",
            Self::InputLimit => "input_limit",
            Self::InconsistentStates => "inconsistent_states",
            Self::NonFiniteState => "non_finite_state",
            Self::NoSegments => "no_segments",
            Self::MixedObject => "mixed_object",
            Self::MixedTimeSystem => "mixed_time_system",
            Self::EpochOrder => "epoch_order",
            Self::BadSpan => "bad_span",
            Self::StateOutsideSpan => "state_outside_span",
            Self::BadUseable => "bad_useable",
            Self::UseableOverlap => "useable_overlap",
            Self::UnsupportedFrame => "unsupported_frame",
            Self::UnknownCenter => "unknown_center",
            Self::MissingInterpolation => "missing_interpolation",
            Self::MissingDegree => "missing_degree",
            Self::UnsupportedInterpolation => "unsupported_interpolation",
            Self::UnusedInterpolation => "unused_interpolation",
            Self::BadDegree => "bad_degree",
            Self::TooManyPoints => "too_many_points",
            Self::TooFewStates => "too_few_states",
            Self::TimeRange => "time_range",
            Self::OutsideCoverage => "outside_coverage",
            Self::CoverageGap { .. } => "coverage_gap",
            Self::IllConditioned => "ill_conditioned",
            Self::InterpolationFailed => "interpolation_failed",
        }
    }
}

/// Why an OEM is not computable or a state is not available. `segment` and `index` are zero-based;
/// `field` names the keyword or `EPOCH` for a data line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OemError {
    pub segment: Option<usize>,
    pub index: Option<usize>,
    pub field: Option<&'static str>,
    pub kind: OemErrorKind,
}

impl OemError {
    pub const fn class(&self) -> &'static str {
        self.kind.class()
    }

    const fn new(segment: Option<usize>, index: Option<usize>, field: Option<&'static str>, kind: OemErrorKind) -> Self {
        Self { segment, index, field, kind }
    }
}

impl fmt::Display for OemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OEM")?;
        if let Some(segment) = self.segment {
            write!(f, " segment {}", segment + 1)?;
        }
        if let Some(index) = self.index {
            write!(f, " data line {}", index + 1)?;
        }
        if let Some(field) = self.field {
            write!(f, " {field}")?;
        }
        match &self.kind {
            OemErrorKind::Time(error) => write!(f, ": {error}"),
            other => write!(f, ": {}", other.class()),
        }
    }
}

impl std::error::Error for OemError {}

/// Check a parsed OEM and convert it to a computable ephemeris. Traced as
/// `formats::oem::oem_ephemeris`: segment and data-line counts, the time system, each segment's
/// center, frame, method, degree, points and useable span (TAI, first 16 segments), or the error
/// class with segment, index and keyword. Object names and raw text are never traced.
pub fn oem_ephemeris(oem: &Oem) -> Result<OemEphemeris, OemError> {
    let result = oem_ephemeris_with_policy(oem, None);
    stkcraft_trace::function_result("formats::oem::oem_ephemeris", || {
        let ephemeris = result.as_ref().ok();
        let error = result.as_ref().err();
        json!({
            "input": {
                "segments": oem.segments.len(),
                "states": oem.segments.iter().take(MAX_OEM_SEGMENTS).fold(0_usize, |n, s| n.saturating_add(s.states.len())),
            },
            "output": {
                "time_system": ephemeris.map(|ephemeris| ephemeris.time_system.as_str()),
                "frame": ephemeris.map(|_| "ICRF"),
                "segments": ephemeris.map(|ephemeris| ephemeris
                    .segments
                    .iter()
                    .take(MAX_TRACED_SEGMENTS)
                    .map(|segment| json!({
                        "center": segment.center.name(),
                        "source_frame": segment.source_frame.as_str(),
                        "method": segment.method.as_str(),
                        "user_selected": segment.user_selected,
                        "degree": segment.degree,
                        "points": segment.points,
                        "states": segment.epochs.len(),
                        "useable_start_tai": segment.useable_start.parts().ok(),
                        "useable_stop_tai": segment.useable_stop.parts().ok(),
                    }))
                    .collect::<Vec<_>>()),
            },
            "error_class": error.map(OemError::class),
            "error_segment": error.and_then(|error| error.segment),
            "error_index": error.and_then(|error| error.index),
            "error_field": error.and_then(|error| error.field),
        })
    });
    result
}

/// Fill in the interpolation policy only for segments missing both keywords. A choice that
/// applies to no segment is rejected so the caller never mistakes a declaration for its choice.
/// DEBUG records the bounded input shape, requested method, TAI output context or failing field.
pub fn oem_ephemeris_with_policy(oem: &Oem, missing: Option<(OemInterpolation, u32)>) -> Result<OemEphemeris, OemError> {
    let states = oem.segments.iter().take(MAX_OEM_SEGMENTS).fold(0_usize, |n, s| n.saturating_add(s.states.len()));
    let check = || {
        let first = oem.segments.first().ok_or(OemError::new(None, None, None, OemErrorKind::NoSegments))?;
        // Public model construction can bypass the KVN and XML parsers' allocation limits.
        if oem.segments.len() > MAX_OEM_SEGMENTS || states > MAX_STATE_VECTORS {
            return Err(OemError::new(None, None, None, OemErrorKind::InputLimit));
        }
        if !matches!(oem.version.as_str(), "2.0" | "3.0") {
            return Err(OemError::new(None, None, Some("CCSDS_OEM_VERS"), OemErrorKind::UnsupportedVersion));
        }
        parse_ascii_time(&oem.creation_date, TimeSystem::Utc)
            .map_err(|error| OemError::new(None, None, Some("CREATION_DATE"), OemErrorKind::Time(error)))?;
        if oem.originator.len() > MAX_TEXT || oem.originator.trim().is_empty() {
            return Err(OemError::new(None, None, Some("ORIGINATOR"), OemErrorKind::InvalidMetadata));
        }
        // Only descriptive header extensions are inert for state evaluation.
        if (oem.version == "2.0" && !oem.extra.is_empty())
            || oem.extra.len() > 2
            || oem.extra.iter().any(|f| !matches!(f.key.as_str(), "MESSAGE_ID" | "CLASSIFICATION"))
        {
            return Err(OemError::new(None, None, Some("HEADER"), OemErrorKind::UnsupportedField));
        }
        if oem.extra.windows(2).any(|pair| matches!(pair, [a, b] if a.key == b.key)) {
            return Err(OemError::new(None, None, Some("HEADER"), OemErrorKind::InvalidMetadata));
        }
        let time_system =
            TimeSystem::parse(&first.time_system).map_err(|error| OemError::new(Some(0), None, Some("TIME_SYSTEM"), OemErrorKind::Time(error)))?;
        let mut segments: Vec<EphemerisSegment> = Vec::with_capacity(oem.segments.len());
        for (number, segment) in oem.segments.iter().enumerate() {
            if segment.object_name != first.object_name {
                return Err(OemError::new(Some(number), None, Some("OBJECT_NAME"), OemErrorKind::MixedObject));
            }
            if segment.object_id != first.object_id {
                return Err(OemError::new(Some(number), None, Some("OBJECT_ID"), OemErrorKind::MixedObject));
            }
            let system = TimeSystem::parse(&segment.time_system)
                .map_err(|error| OemError::new(Some(number), None, Some("TIME_SYSTEM"), OemErrorKind::Time(error)))?;
            if system != time_system {
                return Err(OemError::new(Some(number), None, Some("TIME_SYSTEM"), OemErrorKind::MixedTimeSystem));
            }
            let checked = check_segment(number, segment, time_system, missing)?;
            if segments.last().is_some_and(|previous| checked.useable_start < previous.useable_stop) {
                return Err(OemError::new(Some(number), None, Some("USEABLE_START_TIME"), OemErrorKind::UseableOverlap));
            }
            segments.push(checked);
        }
        if missing.is_some() && !segments.iter().any(|s| s.user_selected) {
            return Err(OemError::new(None, None, Some("INTERPOLATION"), OemErrorKind::UnusedInterpolation));
        }
        Ok(OemEphemeris { time_system, segments })
    };
    let result = check();
    stkcraft_trace::function_result("formats::oem::oem_ephemeris_with_policy", || {
        let checked = result.as_ref().ok();
        let error = result.as_ref().err();
        json!({
            "input": {
                "segments": oem.segments.len(), "states": states,
                "missing_method": missing.map(|(method, _)| method.as_str()), "missing_degree": missing.map(|(_, degree)| degree),
            },
            "output": {
                "time_system": checked.map(|e| e.time_system.as_str()), "frame": checked.map(|_| "ICRF"),
                "user_selected": checked.map(|e| e.segments.iter().any(|s| s.user_selected)),
                "useable_start_tai": checked.and_then(|e| e.segments.first()).and_then(|s| s.useable_start.parts().ok()),
                "useable_stop_tai": checked.and_then(|e| e.segments.last()).and_then(|s| s.useable_stop.parts().ok()),
            },
            "error_class": error.map(OemError::class), "error_segment": error.and_then(|e| e.segment),
            "error_index": error.and_then(|e| e.index), "error_field": error.and_then(|e| e.field),
        })
    });
    result
}

/// Resolve a declaration or an explicit choice. DEBUG records presence, degree, resolved
/// method and window size or the error class. Unrecognised method text stays out of logs.
fn interpolation(segment: &OemSegment, missing: Option<(OemInterpolation, u32)>) -> Result<(OemInterpolation, u32, usize), OemErrorKind> {
    let resolve = || {
        let (method, degree) = match (segment.interpolation.as_deref(), segment.interpolation_degree) {
            (None, None) => match missing {
                Some(selection) => selection,
                None => return Ok((OemInterpolation::SamplesOnly, 0, 1)),
            },
            (None, Some(_)) => return Err(OemErrorKind::MissingInterpolation),
            (Some(text), degree) => {
                let method = match text.trim().to_ascii_uppercase().as_str() {
                    "LAGRANGE" => OemInterpolation::Lagrange,
                    "HERMITE" => OemInterpolation::Hermite,
                    "LINEAR" => OemInterpolation::Linear,
                    _ => return Err(OemErrorKind::UnsupportedInterpolation),
                };
                (method, degree.ok_or(OemErrorKind::MissingDegree)?)
            }
        };
        let d = usize::try_from(degree).map_err(|_| OemErrorKind::TooManyPoints)?;
        let points = match method {
            OemInterpolation::SamplesOnly => return Err(OemErrorKind::UnsupportedInterpolation),
            OemInterpolation::Lagrange | OemInterpolation::Hermite if d >= MAX_INTERPOLATION_POINTS => {
                return Err(OemErrorKind::TooManyPoints);
            }
            OemInterpolation::Lagrange if d >= 1 => d + 1,
            // Each Hermite node supplies both value and slope. n nodes fit degree 2n-1.
            OemInterpolation::Hermite if d >= 3 && d % 2 == 1 => d.div_ceil(2),
            OemInterpolation::Linear if d == 1 => 2,
            _ => return Err(OemErrorKind::BadDegree),
        };
        Ok((method, degree, points))
    };
    let result = resolve();
    stkcraft_trace::function_result("formats::oem::interpolation", || {
        let choice = result.as_ref().ok();
        json!({
            "input": {
                "declared_method_present": segment.interpolation.is_some(), "declared_degree": segment.interpolation_degree,
                "missing_method": missing.map(|(method, _)| method.as_str()), "missing_degree": missing.map(|(_, degree)| degree),
            },
            "output": {
                "method": choice.map(|(m, _, _)| m.as_str()), "degree": choice.map(|(_, d, _)| d), "points": choice.map(|(_, _, p)| p),
                "user_selected": choice.map(|_| segment.interpolation.is_none() && missing.is_some()),
            },
            "error_class": result.as_ref().err().map(OemErrorKind::class),
        })
    });
    result
}

/// Convert a segment to ICRF. DEBUG records its index, shape, time system, axes, center,
/// method, useable TAI bounds or the failing field and state index.
fn check_segment(
    number: usize,
    segment: &OemSegment,
    system: TimeSystem,
    missing: Option<(OemInterpolation, u32)>,
) -> Result<EphemerisSegment, OemError> {
    let fail = |index: Option<usize>, field: &'static str, kind: OemErrorKind| OemError::new(Some(number), index, Some(field), kind);
    let check = || {
        let invalid_text = |text: &str| text.len() > MAX_TEXT || text.trim().is_empty();
        if invalid_text(&segment.object_name) {
            return Err(fail(None, "OBJECT_NAME", OemErrorKind::InvalidMetadata));
        }
        if segment.object_id.as_deref().is_none_or(invalid_text) {
            return Err(fail(None, "OBJECT_ID", OemErrorKind::InvalidMetadata));
        }
        if !segment.extra.is_empty() {
            // For instance, interpreting a frame with an unmodelled epoch as fixed would rotate the state incorrectly.
            return Err(fail(None, "METADATA", OemErrorKind::UnsupportedField));
        }
        if segment.accelerations.len() != segment.states.len() {
            return Err(fail(None, "ACCELERATION", OemErrorKind::InconsistentStates));
        }
        if segment.ref_frame.len() > MAX_TEXT || segment.interpolation.as_ref().is_some_and(|method| method.len() > MAX_TEXT) {
            return Err(fail(None, "METADATA", OemErrorKind::InputLimit));
        }
        let center = BodyId::parse(&segment.center_name).ok_or_else(|| fail(None, "CENTER_NAME", OemErrorKind::UnknownCenter))?;
        let source_frame = match segment.ref_frame.trim().to_ascii_uppercase().as_str() {
            "ICRF" => OemFrame::Icrf,
            "GCRF" => OemFrame::Gcrf,
            "EME2000" | "J2000" => OemFrame::Eme2000,
            _ => return Err(fail(None, "REF_FRAME", OemErrorKind::UnsupportedFrame)),
        };
        let (method, degree, points) = interpolation(segment, missing).map_err(|kind| {
            let field = match kind {
                OemErrorKind::MissingDegree | OemErrorKind::BadDegree | OemErrorKind::TooManyPoints => "INTERPOLATION_DEGREE",
                _ => "INTERPOLATION",
            };
            fail(None, field, kind)
        })?;
        let user_selected = segment.interpolation.is_none() && missing.is_some();
        let epoch = |text: &str, index: Option<usize>, field: &'static str| {
            parse_ascii_time(text, system).map_err(|error| fail(index, field, OemErrorKind::Time(error)))
        };
        let start = epoch(&segment.start_time, None, "START_TIME")?;
        let stop = epoch(&segment.stop_time, None, "STOP_TIME")?;
        let singleton = method == OemInterpolation::SamplesOnly && segment.states.len() == 1;
        if start > stop || (start == stop && !singleton) {
            return Err(fail(None, "STOP_TIME", OemErrorKind::BadSpan));
        }
        if segment.states.len() < points {
            return Err(fail(None, "INTERPOLATION_DEGREE", OemErrorKind::TooFewStates));
        }
        let bias = matches!(source_frame, OemFrame::Eme2000).then(stkcraft_frames::frame_bias_j2000_to_icrf);
        let mut epochs = Vec::with_capacity(segment.states.len());
        let mut states_icrf = Vec::with_capacity(segment.states.len());
        for (index, (state, acceleration)) in segment.states.iter().zip(&segment.accelerations).enumerate() {
            let at = epoch(&state.epoch, Some(index), "EPOCH")?;
            if at < start || at > stop {
                return Err(fail(Some(index), "EPOCH", OemErrorKind::StateOutsideSpan));
            }
            if epochs.last().is_some_and(|previous| *previous >= at) {
                return Err(fail(Some(index), "EPOCH", OemErrorKind::EpochOrder));
            }
            epochs.push(at);
            let [x, y, z] = state.position;
            let [vx, vy, vz] = state.velocity;
            let (position, velocity) = (Vec3::new(x, y, z), Vec3::new(vx, vy, vz));
            let (position, velocity) = match bias {
                Some(bias) => (bias.mul_vec(position), bias.mul_vec(velocity)),
                None => (position, velocity),
            };
            let converted = [position.x, position.y, position.z, velocity.x, velocity.y, velocity.z];
            if !converted.iter().chain(acceleration.iter().flatten()).all(|value| value.is_finite()) {
                return Err(fail(Some(index), "STATE_VECTOR", OemErrorKind::NonFiniteState));
            }
            states_icrf.push(converted);
        }
        let first = *epochs.first().ok_or_else(|| fail(None, "EPOCH", OemErrorKind::TooFewStates))?;
        let last = *epochs.last().ok_or_else(|| fail(None, "EPOCH", OemErrorKind::TooFewStates))?;
        let useable_start = match &segment.useable_start_time {
            Some(text) => epoch(text, None, "USEABLE_START_TIME")?,
            None => first,
        };
        let useable_stop = match &segment.useable_stop_time {
            Some(text) => epoch(text, None, "USEABLE_STOP_TIME")?,
            None => last,
        };
        if useable_start > useable_stop || (useable_start == useable_stop && !singleton) || useable_start < first || useable_stop > last {
            return Err(fail(None, "USEABLE_START_TIME", OemErrorKind::BadUseable));
        }
        if method == OemInterpolation::SamplesOnly {
            let index = epochs.partition_point(|time| *time < useable_start);
            if epochs.get(index).is_none_or(|time| *time > useable_stop) {
                return Err(fail(None, "USEABLE_START_TIME", OemErrorKind::BadUseable));
            }
        }
        Ok(EphemerisSegment {
            center,
            source_frame,
            method,
            user_selected,
            degree,
            points,
            start,
            stop,
            useable_start,
            useable_stop,
            epochs,
            states_icrf,
        })
    };
    let result = check();
    stkcraft_trace::function_result("formats::oem::check_segment", || {
        let output = result.as_ref().ok();
        let error = result.as_ref().err();
        json!({
            "input": {"segment": number, "states": segment.states.len(), "time_system": system.as_str(), "acceleration_slots": segment.accelerations.len()},
            "output": {
                "center": output.map(|s| s.center.name()), "source_frame": output.map(|s| s.source_frame.as_str()), "frame": output.map(|_| "ICRF"),
                "method": output.map(|s| s.method.as_str()), "user_selected": output.map(|s| s.user_selected),
                "degree": output.map(|s| s.degree), "points": output.map(|s| s.points),
                "useable_start_tai": output.and_then(|s| s.useable_start.parts().ok()),
                "useable_stop_tai": output.and_then(|s| s.useable_stop.parts().ok()),
            },
            "error_class": error.map(OemError::class), "error_field": error.and_then(|e| e.field), "error_index": error.and_then(|e| e.index),
        })
    });
    result
}

impl OemEphemeris {
    /// ICRF state at a TAI epoch inside a useable span. DEBUG records the epoch, segment, method,
    /// center, window and position/velocity norms in km and km/s, or the error class and segment.
    pub fn state_at(&self, epoch: Epoch) -> Result<OemState, OemError> {
        let selected = self.segments.iter().enumerate().rev().find(|(_, s)| s.useable_start <= epoch && epoch <= s.useable_stop);
        let evaluate = || {
            let (number, segment) = selected.ok_or_else(|| self.uncovered(epoch))?;
            let fail = || OemError::new(Some(number), None, None, OemErrorKind::InterpolationFailed);
            // Match the integer TAI epoch before any rounding. Hermite recomputation can change
            // the last bits of a stored derivative, and +/- 1 ns must remain distinct from a node.
            let (out, window_start, window_size) = match segment.epochs.binary_search(&epoch) {
                Ok(index) => (*segment.states_icrf.get(index).ok_or_else(fail)?, index, 1),
                Err(_) if segment.method == OemInterpolation::SamplesOnly => {
                    return Err(OemError::new(Some(number), None, Some("INTERPOLATION"), OemErrorKind::MissingInterpolation));
                }
                Err(upper) => {
                    let count = segment.points;
                    let total = segment.epochs.len();
                    if !(2..=MAX_INTERPOLATION_POINTS).contains(&count) || count > total || upper == 0 || upper >= total {
                        return Err(fail());
                    }
                    // Same rule as mathlib::num::centred_window, using exact TAI differences.
                    // For an odd window the nearer node is central, with ties going to the left.
                    // Distant samples can coincide in floating-point seconds. Convert only the
                    // chosen nodes, relative to the request, after resolving the window.
                    let range_error = |_| OemError::new(Some(number), None, Some("EPOCH"), OemErrorKind::TimeRange);
                    let extra_left = count % 2 == 1
                        && epoch.duration_since(*segment.epochs.get(upper - 1).ok_or_else(fail)?).map_err(range_error)?
                            <= segment.epochs.get(upper).ok_or_else(fail)?.duration_since(epoch).map_err(range_error)?;
                    let start = upper.saturating_sub(count / 2 + usize::from(extra_left)).min(total - count);
                    let end = start.checked_add(count).ok_or_else(fail)?;
                    let times = segment
                        .epochs
                        .get(start..end)
                        .ok_or_else(fail)?
                        .iter()
                        .map(|at| at.duration_since(epoch).map(|dt| dt.seconds_f64()))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(range_error)?;
                    let states = segment.states_icrf.get(start..end).ok_or_else(fail)?;
                    let column =
                        |component: usize| -> Vec<f64> { states.iter().map(|state| state.get(component).copied().unwrap_or(f64::NAN)).collect() };
                    // Detect catastrophic cancellation before returning a finite but
                    // unreliable vector. Lagrange amplification is the local sum of
                    // absolute basis weights. Hermite uses squared cardinal bases.
                    // Reject when the n*epsilon estimate exceeds sqrt(epsilon).
                    // This is a numerical screen, not an orbit accuracy estimate.
                    let mut amplification = 0.0;
                    let mut unity = 0.0;
                    for (i, ti) in times.iter().enumerate() {
                        let weight = times.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, tj)| tj / (tj - ti)).product::<f64>();
                        unity += weight;
                        amplification += if segment.method == OemInterpolation::Hermite { weight * weight } else { weight.abs() };
                    }
                    let threshold = f64::EPSILON.sqrt();
                    if !amplification.is_finite() || amplification * (count as f64) * f64::EPSILON > threshold || (unity - 1.0).abs() > threshold {
                        return Err(OemError::new(Some(number), None, Some("INTERPOLATION"), OemErrorKind::IllConditioned));
                    }
                    let mut output = [0.0_f64; 6];
                    if segment.method == OemInterpolation::Hermite {
                        // Exact Hermite interpolation is invariant under t -> -t and
                        // v -> -v. Newton evaluation can lose most digits at a far
                        // endpoint even when the local cardinal weights look benign.
                        let mirrored = times.iter().rev().map(|t| -t).collect::<Vec<_>>();
                        let (positions, velocities) = output.split_at_mut(3);
                        for (component, (position, velocity)) in positions.iter_mut().zip(velocities.iter_mut()).enumerate() {
                            let mut p = column(component);
                            let mut v = column(component + 3);
                            (*position, *velocity) = hermite_with_derivative(&times, &p, &v, 0.0).ok_or_else(fail)?;
                            p.reverse();
                            v.reverse();
                            for speed in &mut v {
                                *speed = -*speed;
                            }
                            let (other, opposite) = hermite_with_derivative(&mirrored, &p, &v, 0.0).ok_or_else(fail)?;
                            // Implementation consistency budgets in km and km/s.
                            if (*position - other).abs() > 1e-7 || (*velocity + opposite).abs() > 1e-9 {
                                return Err(OemError::new(Some(number), None, Some("INTERPOLATION"), OemErrorKind::IllConditioned));
                            }
                        }
                    } else {
                        for (component, slot) in output.iter_mut().enumerate() {
                            *slot = lagrange(&times, &column(component), 0.0).ok_or_else(fail)?;
                        }
                    }
                    (output, start, count)
                }
            };
            if !out.iter().all(|value| value.is_finite()) {
                return Err(fail());
            }
            let [x, y, z, vx, vy, vz] = out;
            Ok(OemState { position_km: [x, y, z], velocity_kms: [vx, vy, vz], center: segment.center, segment: number, window_start, window_size })
        };
        let result = evaluate();
        stkcraft_trace::function_result("formats::oem::OemEphemeris::state_at", || {
            let state = result.as_ref().ok();
            let norm = |vector: [f64; 3]| vector.iter().map(|value| value * value).sum::<f64>().sqrt();
            json!({
                "input": {"epoch_tai": epoch.parts().ok(), "segments": self.segments.len(), "source": "OEM",
                    "method": selected.map(|(_, s)| s.method.as_str()), "user_selected": selected.map(|(_, s)| s.user_selected),
                    "degree": selected.map(|(_, s)| s.degree), "source_frame": selected.map(|(_, s)| s.source_frame.as_str())},
                "output": {
                    "frame": state.map(|_| "ICRF"),
                    "segment": state.map(|state| state.segment),
                    "center": state.map(|state| state.center.name()),
                    "window_start": state.map(|state| state.window_start),
                    "window_size": state.map(|state| state.window_size),
                    "position_norm_km": state.map(|state| norm(state.position_km)),
                    "velocity_norm_kms": state.map(|state| norm(state.velocity_kms)),
                },
                "error_class": result.as_ref().err().map(OemError::class),
                "error_segment": result.as_ref().err().and_then(|error| error.segment),
            })
        });
        result
    }

    /// Why no useable span holds `epoch`: a gap between two spans (`coverage_gap`, with the later
    /// segment and both bounds) or before the first or after the last span (`outside_coverage`).
    /// Spans are ordered and never overlap (`useable_overlap`), so the gap is bounded by the last
    /// span that stops before the request and the span after it. Runs only inside the traced
    /// `formats::oem::OemEphemeris::state_at` boundary, whose error class and segment cover it.
    fn uncovered(&self, epoch: Epoch) -> OemError {
        let outside = OemError::new(None, None, None, OemErrorKind::OutsideCoverage);
        let Some(previous) = self.segments.iter().rposition(|segment| segment.useable_stop < epoch) else {
            return outside;
        };
        let Some(next) = previous.checked_add(1) else {
            return outside;
        };
        match (self.segments.get(previous), self.segments.get(next)) {
            (Some(before), Some(after)) if epoch < after.useable_start => OemError::new(
                Some(next),
                None,
                None,
                OemErrorKind::CoverageGap { previous_stop: before.useable_stop, next_start: after.useable_start },
            ),
            _ => outside,
        }
    }
}

#[cfg(test)]
mod tests;
