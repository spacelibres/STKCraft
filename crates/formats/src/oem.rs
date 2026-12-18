//! OEM computability and evaluation (CCSDS ODM 502.0-B-3, orbit ephemeris message).
//!
//! `crate::ccsds::parse_oem` reads the syntax; this module decides whether a parsed message can be
//! computed with and evaluates it on the internal TAI timeline in ICRF km and km/s. The rules are
//! written from the standard's semantics; no standard text or example is copied.
//! - One time system for the whole message, converted with `crate::timecode`; one object.
//! - Epochs strictly increase inside a segment and lie in [START_TIME, STOP_TIME].
//! - The useable span is USEABLE_START/STOP_TIME when given, otherwise the first and last data
//!   line; it must lie inside the data lines. Consecutive useable spans may share only an endpoint.
//! - REF_FRAME ICRF and GCRF are used as ICRF axes; EME2000 and J2000 are rotated by the constant
//!   `stkcraft-frames` frame bias. Frames that need velocity transport are refused for now.
//! - CENTER_NAME must name a body of the `stkcraft-ephem` hierarchy.
//! - INTERPOLATION is required (no invented default): LAGRANGE degree d uses d+1 lines, HERMITE
//!   degree d uses (d+2)/2 lines of position and velocity, LINEAR needs degree 1.
//! - Evaluation uses only the segment whose useable span holds the request (the later one at a
//!   shared endpoint), never mixes segments and never extrapolates. A window may use lines outside
//!   the useable span, which is what such extra lines are for.
//!
//! Accuracy against an external oracle is unverified.

use std::fmt;

use stkcraft_ephem::BodyId;
use stkcraft_math::Vec3;
use stkcraft_mathlib::formulas::num::{MAX_INTERPOLATION_POINTS, centred_window, hermite_with_derivative, lagrange};
use stkcraft_time::Epoch;
use stkcraft_trace::json;

use crate::ccsds::{Oem, OemSegment};
use crate::timecode::{TimeCodeError, TimeSystem, parse_ascii_time};

/// Most Hermite nodes (each carries a position and a velocity) in one window.
pub const MAX_HERMITE_NODES: usize = MAX_INTERPOLATION_POINTS / 2;
const MAX_TRACED_SEGMENTS: usize = 16;

/// Interpolation methods this program evaluates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OemInterpolation {
    Lagrange,
    Hermite,
    Linear,
}

impl OemInterpolation {
    pub const fn as_str(self) -> &'static str {
        match self {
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
    pub degree: u32,
    pub points: usize,
    pub start: Epoch,
    pub stop: Epoch,
    pub useable_start: Epoch,
    pub useable_stop: Epoch,
    pub epochs: Vec<Epoch>,
    pub states_icrf: Vec<[f64; 6]>,
    /// Seconds from the first data line, strictly increasing.
    offsets: Vec<f64>,
}

/// A computable OEM on the internal TAI timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct OemEphemeris {
    pub time_system: TimeSystem,
    pub segments: Vec<EphemerisSegment>,
}

/// An interpolated state: ICRF km and km/s relative to `center`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OemState {
    pub position_km: [f64; 3],
    pub velocity_kms: [f64; 3],
    pub center: BodyId,
    pub segment: usize,
    pub window_start: usize,
    pub window_size: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OemErrorKind {
    Time(TimeCodeError),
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
    InterpolationFailed,
}

impl OemErrorKind {
    /// Stable, text-free class. Time-code failures keep the `TimeCodeError` class.
    pub const fn class(&self) -> &'static str {
        match self {
            Self::Time(error) => error.class(),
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
            Self::BadDegree => "bad_degree",
            Self::TooManyPoints => "too_many_points",
            Self::TooFewStates => "too_few_states",
            Self::TimeRange => "time_range",
            Self::OutsideCoverage => "outside_coverage",
            Self::CoverageGap { .. } => "coverage_gap",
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
    let result = oem_ephemeris_untraced(oem);
    stkcraft_trace::function_result("formats::oem::oem_ephemeris", || {
        let ephemeris = result.as_ref().ok();
        let error = result.as_ref().err();
        json!({
            "input": {
                "segments": oem.segments.len(),
                "states": oem.segments.iter().map(|segment| segment.states.len()).sum::<usize>(),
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

fn oem_ephemeris_untraced(oem: &Oem) -> Result<OemEphemeris, OemError> {
    let first = oem.segments.first().ok_or(OemError::new(None, None, None, OemErrorKind::NoSegments))?;
    let time_system =
        TimeSystem::parse(&first.time_system).map_err(|error| OemError::new(Some(0), None, Some("TIME_SYSTEM"), OemErrorKind::Time(error)))?;
    let mut segments: Vec<EphemerisSegment> = Vec::with_capacity(oem.segments.len());
    for (number, segment) in oem.segments.iter().enumerate() {
        if segment.object_name != first.object_name || segment.object_id != first.object_id {
            return Err(OemError::new(Some(number), None, Some("OBJECT_NAME"), OemErrorKind::MixedObject));
        }
        let system = TimeSystem::parse(&segment.time_system)
            .map_err(|error| OemError::new(Some(number), None, Some("TIME_SYSTEM"), OemErrorKind::Time(error)))?;
        if system != time_system {
            return Err(OemError::new(Some(number), None, Some("TIME_SYSTEM"), OemErrorKind::MixedTimeSystem));
        }
        let checked = check_segment(number, segment, time_system)?;
        if segments.last().is_some_and(|previous| checked.useable_start < previous.useable_stop) {
            return Err(OemError::new(Some(number), None, Some("USEABLE_START_TIME"), OemErrorKind::UseableOverlap));
        }
        segments.push(checked);
    }
    Ok(OemEphemeris { time_system, segments })
}

/// Method, degree and window size from INTERPOLATION and INTERPOLATION_DEGREE. Runs only inside
/// the traced `formats::oem::oem_ephemeris` boundary.
fn interpolation(segment: &OemSegment) -> Result<(OemInterpolation, u32, usize), OemErrorKind> {
    let method = segment.interpolation.as_deref().ok_or(OemErrorKind::MissingInterpolation)?;
    let method = match method.trim().to_ascii_uppercase().as_str() {
        "LAGRANGE" => OemInterpolation::Lagrange,
        "HERMITE" => OemInterpolation::Hermite,
        "LINEAR" => OemInterpolation::Linear,
        _ => return Err(OemErrorKind::UnsupportedInterpolation),
    };
    let degree = segment.interpolation_degree.ok_or(OemErrorKind::MissingDegree)?;
    let wide = usize::try_from(degree).map_err(|_| OemErrorKind::TooManyPoints)?;
    let points = match method {
        OemInterpolation::Lagrange => {
            if degree < 1 {
                return Err(OemErrorKind::BadDegree);
            }
            let points = wide.checked_add(1).ok_or(OemErrorKind::TooManyPoints)?;
            if points > MAX_INTERPOLATION_POINTS {
                return Err(OemErrorKind::TooManyPoints);
            }
            points
        }
        OemInterpolation::Hermite => {
            if degree < 2 {
                return Err(OemErrorKind::BadDegree);
            }
            let points = wide.checked_add(2).ok_or(OemErrorKind::TooManyPoints)? / 2;
            if points > MAX_HERMITE_NODES {
                return Err(OemErrorKind::TooManyPoints);
            }
            points
        }
        OemInterpolation::Linear => {
            if degree != 1 {
                return Err(OemErrorKind::BadDegree);
            }
            2
        }
    };
    Ok((method, degree, points))
}

/// Check one segment and convert its data lines. Runs only inside the traced
/// `formats::oem::oem_ephemeris` boundary, whose error class, segment, index and keyword cover it.
fn check_segment(number: usize, segment: &OemSegment, system: TimeSystem) -> Result<EphemerisSegment, OemError> {
    let fail = |index: Option<usize>, field: &'static str, kind: OemErrorKind| OemError::new(Some(number), index, Some(field), kind);
    let center = BodyId::parse(&segment.center_name).ok_or_else(|| fail(None, "CENTER_NAME", OemErrorKind::UnknownCenter))?;
    let source_frame = match segment.ref_frame.trim().to_ascii_uppercase().as_str() {
        "ICRF" => OemFrame::Icrf,
        "GCRF" => OemFrame::Gcrf,
        "EME2000" | "J2000" => OemFrame::Eme2000,
        _ => return Err(fail(None, "REF_FRAME", OemErrorKind::UnsupportedFrame)),
    };
    let (method, degree, points) = interpolation(segment).map_err(|kind| fail(None, "INTERPOLATION", kind))?;
    let epoch = |text: &str, index: Option<usize>, field: &'static str| {
        parse_ascii_time(text, system).map_err(|error| fail(index, field, OemErrorKind::Time(error)))
    };
    let start = epoch(&segment.start_time, None, "START_TIME")?;
    let stop = epoch(&segment.stop_time, None, "STOP_TIME")?;
    if start >= stop {
        return Err(fail(None, "STOP_TIME", OemErrorKind::BadSpan));
    }
    let mut epochs = Vec::with_capacity(segment.states.len());
    for (index, state) in segment.states.iter().enumerate() {
        let at = epoch(&state.epoch, Some(index), "EPOCH")?;
        if at < start || at > stop {
            return Err(fail(Some(index), "EPOCH", OemErrorKind::StateOutsideSpan));
        }
        epochs.push(at);
    }
    if epochs.len() < points {
        return Err(fail(None, "INTERPOLATION_DEGREE", OemErrorKind::TooFewStates));
    }
    let first = *epochs.first().ok_or_else(|| fail(None, "EPOCH", OemErrorKind::TooFewStates))?;
    let last = *epochs.last().ok_or_else(|| fail(None, "EPOCH", OemErrorKind::TooFewStates))?;
    // Order is checked on the seconds used for interpolation, so two lines that f64 cannot tell
    // apart are refused here rather than by the interpolator.
    let mut offsets: Vec<f64> = Vec::with_capacity(epochs.len());
    for (index, at) in epochs.iter().enumerate() {
        let offset = at.duration_since(first).map_err(|_| fail(Some(index), "EPOCH", OemErrorKind::TimeRange))?.seconds_f64();
        if offsets.last().is_some_and(|previous| *previous >= offset) {
            return Err(fail(Some(index), "EPOCH", OemErrorKind::EpochOrder));
        }
        offsets.push(offset);
    }
    let useable_start = match &segment.useable_start_time {
        Some(text) => epoch(text, None, "USEABLE_START_TIME")?,
        None => first,
    };
    let useable_stop = match &segment.useable_stop_time {
        Some(text) => epoch(text, None, "USEABLE_STOP_TIME")?,
        None => last,
    };
    if useable_start >= useable_stop || useable_start < first || useable_stop > last {
        return Err(fail(None, "USEABLE_START_TIME", OemErrorKind::BadUseable));
    }
    let bias = matches!(source_frame, OemFrame::Eme2000).then(stkcraft_frames::frame_bias_j2000_to_icrf);
    let states_icrf = segment
        .states
        .iter()
        .map(|state| {
            let [x, y, z] = state.position;
            let [vx, vy, vz] = state.velocity;
            let (position, velocity) = (Vec3::new(x, y, z), Vec3::new(vx, vy, vz));
            let (position, velocity) = match bias {
                Some(bias) => (bias.mul_vec(position), bias.mul_vec(velocity)),
                None => (position, velocity),
            };
            [position.x, position.y, position.z, velocity.x, velocity.y, velocity.z]
        })
        .collect();
    Ok(EphemerisSegment { center, source_frame, method, degree, points, start, stop, useable_start, useable_stop, epochs, states_icrf, offsets })
}

impl OemEphemeris {
    /// Interpolated ICRF state at a TAI epoch, only inside a useable span. Traced as
    /// `formats::oem::OemEphemeris::state_at`: the TAI epoch, segment, center, window start and
    /// size, and the position (km) and velocity (km/s) norms, or the error class and segment.
    pub fn state_at(&self, epoch: Epoch) -> Result<OemState, OemError> {
        let result = self.state_at_untraced(epoch);
        stkcraft_trace::function_result("formats::oem::OemEphemeris::state_at", || {
            let state = result.as_ref().ok();
            let norm = |vector: [f64; 3]| vector.iter().map(|value| value * value).sum::<f64>().sqrt();
            json!({
                "input": {"epoch_tai": epoch.parts().ok(), "segments": self.segments.len()},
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

    fn state_at_untraced(&self, epoch: Epoch) -> Result<OemState, OemError> {
        let (number, segment) = self
            .segments
            .iter()
            .enumerate()
            .rev()
            .find(|(_, segment)| segment.useable_start <= epoch && epoch <= segment.useable_stop)
            .ok_or_else(|| self.uncovered(epoch))?;
        let fail = |kind: OemErrorKind| OemError::new(Some(number), None, None, kind);
        let first = *segment.epochs.first().ok_or_else(|| fail(OemErrorKind::InterpolationFailed))?;
        let at = epoch.duration_since(first).map_err(|_| fail(OemErrorKind::TimeRange))?.seconds_f64();
        let start = centred_window(&segment.offsets, segment.points, at).ok_or_else(|| fail(OemErrorKind::InterpolationFailed))?;
        let end = start.checked_add(segment.points).ok_or_else(|| fail(OemErrorKind::InterpolationFailed))?;
        let times = segment.offsets.get(start..end).ok_or_else(|| fail(OemErrorKind::InterpolationFailed))?;
        let states = segment.states_icrf.get(start..end).ok_or_else(|| fail(OemErrorKind::InterpolationFailed))?;
        let column = |component: usize| -> Vec<f64> { states.iter().map(|state| state.get(component).copied().unwrap_or(f64::NAN)).collect() };
        let mut out = [0.0_f64; 6];
        match segment.method {
            OemInterpolation::Lagrange | OemInterpolation::Linear => {
                for (component, slot) in out.iter_mut().enumerate() {
                    *slot = lagrange(times, &column(component), at).ok_or_else(|| fail(OemErrorKind::InterpolationFailed))?;
                }
            }
            OemInterpolation::Hermite => {
                let (positions, velocities) = out.split_at_mut(3);
                for (component, (position, velocity)) in positions.iter_mut().zip(velocities.iter_mut()).enumerate() {
                    let (value, derivative) = hermite_with_derivative(times, &column(component), &column(component + 3), at)
                        .ok_or_else(|| fail(OemErrorKind::InterpolationFailed))?;
                    *position = value;
                    *velocity = derivative;
                }
            }
        }
        if !out.iter().all(|value| value.is_finite()) {
            return Err(fail(OemErrorKind::InterpolationFailed));
        }
        let [x, y, z, vx, vy, vz] = out;
        Ok(OemState {
            position_km: [x, y, z],
            velocity_kms: [vx, vy, vz],
            center: segment.center,
            segment: number,
            window_start: start,
            window_size: segment.points,
        })
    }
}

#[cfg(test)]
mod tests;
