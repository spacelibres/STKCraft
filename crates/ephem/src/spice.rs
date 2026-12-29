//! SPICE kernel readers (M8): DAF summary parsing, SPK type 2/3/9/13 position queries,
//! text PCK/LSK/FK assignments and meta-kernel lists. All parsing is bounded and returns errors.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod daf;
use daf::{CachedDafReader, DafStorage, FileSource, daf_summaries};
#[cfg(test)]
use daf::{RECORD_BYTES, RawSummary, VERIFIED_BLOCK_BYTES};
#[cfg(test)]
use sha2::{Digest, Sha256};
use stkcraft_frames::{Eop, Frame};
use stkcraft_math::Vec3;
use stkcraft_modules::geometry;
use stkcraft_time::Epoch;

use crate::bodies::{BodyId, BodyState};
use crate::origin::Origin;
use thiserror::Error;

const MAX_TABLE_ENTRIES: usize = 2_000_000;

/// Shared cap on in-memory DAF snapshots loaded by the host and the path APIs.
pub use stkcraft_modules::MAX_BINARY_KERNEL_MEMORY_BYTES;

#[derive(Debug, Error)]
pub enum SpiceError {
    #[error("I/O error: {0}")]
    Io(String),
    #[error("kernel integrity failure: {0}")]
    Integrity(&'static str),
    #[error("malformed SPICE kernel: {0}")]
    Malformed(&'static str),
    #[error("unsupported SPICE feature: {0}")]
    Unsupported(&'static str),
    #[error("time is outside the segment coverage")]
    OutOfRange,
    #[error("no SPK segment for target {target} and center {center}")]
    NoSegment { target: i32, center: i32 },
}

/// Frame code of the ICRF output. The SPK numeric frame 1 label by itself
/// does not tell whether the underlying axes are mean J2000 or ICRF.
pub const SPK_STATE_FRAME_ICRF: i32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct SpkState {
    pub position_km: Vec3,
    /// Velocity per TDB second, matching the ET argument used by SPK state APIs.
    pub velocity_km_s: Vec3,
    /// Always [`SPK_STATE_FRAME_ICRF`] for a resolved state.
    pub frame: i32,
}

impl SpkState {
    // Finite input words can overflow during interpolation, rotation or path addition.
    fn checked_icrf(self) -> Result<Self, SpiceError> {
        let finite = |v: Vec3| v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
        let position_ok = finite(self.position_km);
        let velocity_ok = finite(self.velocity_km_s);
        stkcraft_trace::function_result("ephem::SpkState::checked_icrf", || {
            stkcraft_trace::json!({
                "input":{"frame":"icrf","finite_position_km":position_ok,"finite_velocity_km_per_tdb_s":velocity_ok},
                "output":{"accepted":position_ok && velocity_ok},"error":!position_ok || !velocity_ok
            })
        });
        if position_ok && velocity_ok { Ok(self) } else { Err(SpiceError::Malformed("non-finite SPK state")) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpkSample {
    pub et: f64,
    pub position_km: Vec3,
    pub velocity_km_s: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpkTrajectory {
    pub target: i32,
    pub center: i32,
    pub frame: i32,
    pub start_et: f64,
    pub stop_et: f64,
    pub step_seconds: f64,
    pub samples: Vec<SpkSample>,
}

/// Hard cap for one trajectory request; keeps UI/plot requests bounded.
pub const MAX_TRAJECTORY_SAMPLES: usize = 100_000;
/// Maximum number of SPK segment edges composed for one `state_between` query.
pub const MAX_GRAPH_DEPTH: usize = 8;
/// Bound memory and graph traversal for hostile kernels with many distinct targets.
const MAX_GRAPH_TARGETS: usize = 100_000;
const MAX_GRAPH_VISITS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpkSegment {
    pub start_et: f64,
    pub stop_et: f64,
    pub target: i32,
    pub center: i32,
    pub frame: i32,
    pub data_type: i32,
    pub begin_word: i32,
    pub end_word: i32,
}

#[derive(Clone, Debug)]
pub struct Spk {
    storage: DafStorage,
    frame1_axes: Frame,
    segments: Vec<SpkSegment>,
}

/// A borrowed set of SPK kernels whose segment graphs are merged for cross-kernel state composition.
#[derive(Clone, Copy, Debug, Default)]
pub struct SpkSet<'a> {
    kernels: &'a [&'a Spk],
}

/// Alias used by callers that think in terms of a single merged segment graph.
pub type KernelGraph<'a> = SpkSet<'a>;

/// BFS path of (kernel index, segment index, direction sign).
type GraphPath = Vec<(usize, usize, i32)>;

impl<'a> SpkSet<'a> {
    pub const fn new(kernels: &'a [&'a Spk]) -> Self {
        Self { kernels }
    }

    pub const fn kernels(&self) -> &'a [&'a Spk] {
        self.kernels
    }

    /// Compose target-relative-to-center across all kernels with a bounded BFS. Direct and
    /// reversed edges are both usable; edges outside their coverage are skipped; a missing path
    /// returns `SpiceError::NoSegment`.
    pub fn state_between(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        self.state_between_with_sources(target, center, et).map(|(state, _)| state)
    }

    /// State and contributing kernel indices, in path order, for provenance.
    pub fn state_between_with_sources(&self, target: i32, center: i32, et: f64) -> Result<(SpkState, Vec<usize>), SpiceError> {
        let result = (|| {
            if !et.is_finite() {
                return Err(SpiceError::Malformed("non-finite query time"));
            }
            if target == center {
                return Ok((SpkState { position_km: Vec3::ZERO, velocity_km_s: Vec3::ZERO, frame: SPK_STATE_FRAME_ICRF }, Vec::new()));
            }
            // NAIF selects one highest-priority covering segment per target before
            // composing the graph; a later segment can change that target's center.
            let mut selected = std::collections::BTreeMap::new();
            for (kernel_index, kernel) in self.kernels.iter().enumerate() {
                for (segment_index, segment) in kernel.segments.iter().enumerate() {
                    if et >= segment.start_et && et <= segment.stop_et {
                        if selected.len() >= MAX_GRAPH_TARGETS && !selected.contains_key(&segment.target) {
                            return Err(SpiceError::Malformed("SPK target limit exceeded"));
                        }
                        selected.insert(segment.target, (kernel_index, segment_index));
                    }
                }
            }
            let mut visited: BTreeSet<i32> = BTreeSet::new();
            let mut queue: VecDeque<(i32, GraphPath)> = VecDeque::new();
            queue.push_back((center, Vec::new()));
            visited.insert(center);
            while let Some((current, path)) = queue.pop_front() {
                if current == target {
                    let mut position = Vec3::ZERO;
                    let mut velocity = Vec3::ZERO;
                    let mut sources = Vec::new();
                    for (edge, (kernel_index, segment_index, sign)) in path.into_iter().enumerate() {
                        let kernel = self.kernels.get(kernel_index).ok_or(SpiceError::Malformed("SPK kernel index out of range"))?;
                        let segment = kernel.segments.get(segment_index).ok_or(SpiceError::Malformed("SPK segment index out of range"))?;
                        let state = kernel.evaluate(segment, et)?;
                        let factor = f64::from(sign);
                        let offset = state.position_km.scale(factor);
                        let rate = state.velocity_km_s.scale(factor);
                        // Adding +0 to the first edge destroys the provider's negative zero.
                        if edge == 0 {
                            position = offset;
                            velocity = rate;
                        } else {
                            position = position + offset;
                            velocity = velocity + rate;
                        }
                        if !sources.contains(&kernel_index) {
                            sources.push(kernel_index);
                        }
                    }
                    let state = SpkState { position_km: position, velocity_km_s: velocity, frame: SPK_STATE_FRAME_ICRF };
                    return Ok((state.checked_icrf()?, sources));
                }
                if path.len() >= MAX_GRAPH_DEPTH {
                    continue;
                }
                for &(kernel_index, segment_index) in selected.values() {
                    let Some(kernel) = self.kernels.get(kernel_index) else { continue };
                    let Some(segment) = kernel.segments.get(segment_index) else { continue };
                    let (next, sign) = if segment.center == current {
                        (segment.target, 1)
                    } else if segment.target == current {
                        (segment.center, -1)
                    } else {
                        continue;
                    };
                    if !visited.insert(next) {
                        continue;
                    }
                    if visited.len() > MAX_GRAPH_VISITS {
                        return Err(SpiceError::Malformed("SPK graph traversal limit exceeded"));
                    }
                    let mut next_path = path.clone();
                    next_path.push((kernel_index, segment_index, sign));
                    queue.push_back((next, next_path));
                }
            }
            Err(SpiceError::NoSegment { target, center })
        })();
        stkcraft_trace::function_result("ephem::SpkSet::state_between_with_sources", || {
            let sources = result.as_ref().ok().map(|(_, indices)| {
                indices.iter().take(MAX_GRAPH_DEPTH).map(|i| self.kernels.get(*i).and_then(|k| k.verified_sha256())).collect::<Vec<_>>()
            });
            stkcraft_trace::json!({
                "input":{"target":target,"center":center,"et_tdb_s":et,"kernels":self.kernels.len()},
                "output":{"frame":"icrf","position_unit":"km","velocity_unit":"km/TDB s","source_sha256":sources},
                "error":result.is_err()
            })
        });
        result
    }

    /// Body state relative to the SSB at a TAI instant, composed across every kernel in the set.
    /// Velocity is per TAI second using the time crate's unverified single-sine approximation.
    pub fn body_state(&self, body: BodyId, origin: Origin, tai: Epoch) -> Result<BodyState, SpiceError> {
        let result = (|| {
            if origin != Origin::Ssb {
                return Err(SpiceError::Unsupported("SPK set body_state supports only the SSB origin"));
            }
            let et = et_from_tai(tai)?;
            let relative = self.state_between(body.naif_id(), 0, et)?;
            let tdb_rate = stkcraft_time::tdb_rate(tai);
            let velocity = relative.velocity_km_s.scale(tdb_rate);
            if !velocity.x.is_finite() || !velocity.y.is_finite() || !velocity.z.is_finite() {
                return Err(SpiceError::Malformed("non-finite TAI velocity"));
            }
            BodyState::from_translation(body, origin, tai, relative.position_km, velocity)
                .map_err(|_| SpiceError::Unsupported("body-fixed attitude is unavailable for this body"))
        })();
        stkcraft_trace::function_result("ephem::SpkSet::body_state", || {
            stkcraft_trace::json!({
                "input": {"naif_id": body.naif_id(), "origin": origin.name(), "epoch_tai": tai.parts().ok(), "time_scale": "TAI"},
                "output": {
                    "position_icrf_km": result.as_ref().ok().map(|s| [s.position_icrf_km.x, s.position_icrf_km.y, s.position_icrf_km.z]),
                    "velocity_icrf_km_s": result.as_ref().ok().map(|s| [s.velocity_icrf_km_s.x, s.velocity_icrf_km_s.y, s.velocity_icrf_km_s.z]),
                "icrf_to_body_wxyz": result.as_ref().ok().map(|s| {let q=s.attitude_icrf_to_body;[q.w,q.x,q.y,q.z]}),
                    "velocity_time_scale": "TAI", "source": "SPK",
                },
                "error": result.as_ref().err().map(ToString::to_string),
            })
        });
        result
    }
}
impl Spk {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        Self::from_storage(DafStorage::Owned(bytes))
    }

    fn from_storage(storage: DafStorage) -> Result<Self, SpiceError> {
        let bytes = storage.len();
        let result = (|| {
            let raw = daf_summaries(&storage, b"DAF/SPK ", 6)?;
            let mut segments = Vec::with_capacity(raw.len());
            for summary in raw {
                let target = *summary.ints.first().ok_or(SpiceError::Malformed("SPK summary target"))?;
                let center = *summary.ints.get(1).ok_or(SpiceError::Malformed("SPK summary center"))?;
                let frame = *summary.ints.get(2).ok_or(SpiceError::Malformed("SPK summary frame"))?;
                let data_type = *summary.ints.get(3).ok_or(SpiceError::Malformed("SPK summary type"))?;
                segments.push(SpkSegment {
                    start_et: summary.start,
                    stop_et: summary.stop,
                    target,
                    center,
                    frame,
                    data_type,
                    begin_word: summary.begin_word,
                    end_word: summary.end_word,
                });
            }
            Ok(Self { storage, segments, frame1_axes: Frame::J2000 })
        })();
        stkcraft_trace::function_result("ephem::Spk::from_storage", || {
            stkcraft_trace::json!({
                "input":{"bytes":bytes},"output":{"segments":result.as_ref().ok().map(|s|s.segments.len())},"error":result.is_err()
            })
        });
        result
    }

    /// Input axes for segments tagged frame 1. All evaluated states use ICRF.
    pub fn frame1_axes(&self) -> Frame {
        stkcraft_trace::function_result("ephem::Spk::frame1_axes", || {
            stkcraft_trace::json!({
                "input":{"verified":self.verified_sha256().is_some()},"output":{"axes":self.frame1_axes.as_str()}
            })
        });
        self.frame1_axes
    }

    /// Explicit axes for an unverified file. This is a caller declaration,
    /// not an integrity check. The application uses verified files instead.
    pub fn from_path_with_frame1_axes(path: &Path, axes: Frame) -> Result<Self, SpiceError> {
        let result = (|| {
            if !matches!(axes, Frame::Icrf | Frame::J2000) {
                return Err(SpiceError::Unsupported("frame 1 axes must be ICRF or mean J2000"));
            }
            let mut spk = Self::from_path(path)?;
            spk.frame1_axes = axes;
            Ok(spk)
        })();
        stkcraft_trace::function_result("ephem::Spk::from_path_with_frame1_axes", || {
            stkcraft_trace::json!({
                "input":{"axes":axes.as_str(),"source":"unverified"},"output":{"segments":result.as_ref().ok().map(|s|s.segments.len())},"error":result.is_err()
            })
        });
        result
    }

    /// Compatibility reader for unverified mean J2000 data. For JPL ICRF data
    /// use a pinned catalog kernel or explicitly specify the axes.
    /// Open a SPK file and read it through a seek/read handle. The file is never loaded into
    /// memory as a whole; DAF summaries and the record needed for each query are read on demand.
    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let source = FileSource::open(path)?;
        Self::from_storage(DafStorage::File(Arc::new(source)))
    }

    /// Retain the same open file that a caller has inspected, without reopening its path.
    pub fn from_file(file: File) -> Result<Self, SpiceError> {
        let result = FileSource::from_file(file).and_then(|source| Self::from_storage(DafStorage::File(Arc::new(source))));
        stkcraft_trace::function_result(
            "ephem::Spk::from_file",
            || stkcraft_trace::json!({"input":{"source":"file","verified":false},"output":{"loaded":result.is_ok()},"error":result.is_err()}),
        );
        result
    }

    /// Open one external file, pin its supplied SHA-256, and authenticate each block
    /// before returning bytes from it. File contents are not read into memory as a whole.
    pub fn from_verified_path(path: &Path, expected_sha256: &str) -> Result<Self, SpiceError> {
        let file = File::open(path).map_err(|error| SpiceError::Io(error.to_string()))?;
        Self::from_verified_file(file, expected_sha256)
    }

    /// Verify and retain this same open handle; path replacement cannot redirect reads.
    pub fn from_verified_file(file: File, expected_sha256: &str) -> Result<Self, SpiceError> {
        let result = (|| {
            let source = FileSource::from_verified_file(file, expected_sha256)?;
            let mut spk = Self::from_storage(DafStorage::File(Arc::new(source)))?;
            // NAIF Frames Required Reading, "ICRF vs J2000". Only apply the
            // JPL convention to verified identities, never a filename or ID.
            if let Some(digest) = spk.verified_sha256() {
                if include_str!("../../../assets/naif/kernels.tsv").lines().any(|line| {
                    let mut fields = line.split('\t');
                    let (_, name, hash) = (fields.next(), fields.next(), fields.next());
                    matches!(name, Some("de440s.bsp" | "sat441.bsp" | "jup365.bsp" | "mar099.bsp")) && hash == Some(digest)
                }) {
                    spk.frame1_axes = Frame::Icrf;
                }
            }
            Ok::<_, SpiceError>(spk)
        })();
        stkcraft_trace::function_result("ephem::Spk::from_verified_file", || {
            stkcraft_trace::json!({
                "input":{"expected_digest_chars":expected_sha256.len()},
                "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"frame1_axes":s.frame1_axes.as_str(),"sha256":s.verified_sha256()})),
                "error":result.is_err()
            })
        });
        result
    }

    /// The verified full-file identity, or None for unverified and memory-backed sources.
    pub fn verified_sha256(&self) -> Option<&str> {
        match &self.storage {
            DafStorage::File(source) => source.verified.as_ref().map(|verified| verified.sha256.as_str()),
            DafStorage::Owned(_) => None,
        }
    }

    /// Length captured from the opened source. For verified files this is the length hashed;
    /// it does not establish that the path still refers to the same file or remains unchanged.
    pub fn byte_len(&self) -> u64 {
        self.storage.len()
    }

    pub fn is_file_backed(&self) -> bool {
        matches!(self.storage, DafStorage::File(_))
    }

    pub fn segments(&self) -> &[SpkSegment] {
        &self.segments
    }

    /// Inspect one explicitly identified segment, without priority selection.
    pub fn segment_state(&self, index: usize, et: f64) -> Result<SpkState, SpiceError> {
        if !et.is_finite() {
            return Err(SpiceError::Malformed("non-finite query time"));
        }
        let segment = self.segments.get(index).ok_or(SpiceError::Malformed("SPK segment index out of range"))?;
        if et < segment.start_et || et > segment.stop_et {
            return Err(SpiceError::OutOfRange);
        }
        self.evaluate(segment, et)
    }

    pub fn state_at(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        if !et.is_finite() {
            return Err(SpiceError::Malformed("non-finite query time"));
        }
        if let Some(segment) = self.segments.iter().rev().find(|segment| segment.target == target && et >= segment.start_et && et <= segment.stop_et)
        {
            if segment.center != center {
                return Err(SpiceError::NoSegment { target, center });
            }
            return self.evaluate(segment, et);
        }
        let found_any = self.segments.iter().any(|segment| segment.target == target && segment.center == center);
        if found_any { Err(SpiceError::OutOfRange) } else { Err(SpiceError::NoSegment { target, center }) }
    }

    /// Compose a state between any two bodies using this kernel's segment graph.
    pub fn state_between(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        let kernels = [self];
        SpkSet::new(&kernels).state_between(target, center, et)
    }
    pub fn state(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        self.state_at(target, center, et)
    }

    /// Sample a compact trajectory without reading the whole kernel. Only records needed for
    /// each sample are touched through the memory map. The sample count is bounded.
    pub fn trajectory(&self, target: i32, center: i32, start_et: f64, stop_et: f64, step_seconds: f64) -> Result<SpkTrajectory, SpiceError> {
        self.trajectory_limited(target, center, start_et, stop_et, step_seconds, MAX_TRAJECTORY_SAMPLES)
    }

    pub fn trajectory_limited(
        &self,
        target: i32,
        center: i32,
        start_et: f64,
        stop_et: f64,
        step_seconds: f64,
        max_samples: usize,
    ) -> Result<SpkTrajectory, SpiceError> {
        if !start_et.is_finite() || !stop_et.is_finite() || !step_seconds.is_finite() {
            return Err(SpiceError::Malformed("non-finite trajectory bounds"));
        }
        if step_seconds <= 0.0 || stop_et < start_et {
            return Err(SpiceError::Malformed("invalid trajectory interval or step"));
        }
        if max_samples == 0 {
            return Err(SpiceError::Malformed("trajectory sample limit must be positive"));
        }
        let count_f = ((stop_et - start_et) / step_seconds).floor() + 1.0;
        if !count_f.is_finite() || count_f <= 0.0 {
            return Err(SpiceError::Malformed("invalid trajectory sample count"));
        }
        if count_f > max_samples as f64 {
            return Err(SpiceError::Unsupported("trajectory sample limit exceeded"));
        }
        let count = count_f as usize;
        let mut samples = Vec::with_capacity(count);
        let mut frame = None;
        for index in 0..count {
            let et = start_et + index as f64 * step_seconds;
            if et > stop_et {
                break;
            }
            let state = self.state_at(target, center, et)?;
            frame.get_or_insert(state.frame);
            samples.push(SpkSample { et, position_km: state.position_km, velocity_km_s: state.velocity_km_s });
        }
        if samples.is_empty() {
            return Err(SpiceError::NoSegment { target, center });
        }
        Ok(SpkTrajectory { target, center, frame: frame.unwrap_or(0), start_et, stop_et, step_seconds, samples })
    }

    fn evaluate(&self, segment: &SpkSegment, et: f64) -> Result<SpkState, SpiceError> {
        let result = (|| {
            // Only frame code 1 has a declared interpretation. Never relabel another frame.
            if segment.frame != 1 {
                return Err(SpiceError::Unsupported("SPK segment frame is not J2000"));
            }
            let begin = segment.begin_word;
            let end = segment.end_word;
            let count = (end - begin + 1) as usize;
            if count < 3 {
                return Err(SpiceError::Malformed("segment data is too short"));
            }
            let reader = CachedDafReader::new(&self.storage);
            let words = |index: usize| reader.read_word(begin + index as i32);
            let state = match segment.data_type {
                2 | 3 => evaluate_record(RecordSource::Spk(segment), et, count, words).map(|result| {
                    let [x, y, z] = result.values;
                    let [vx, vy, vz] = result.rates;
                    SpkState { position_km: Vec3::new(x, y, z), velocity_km_s: Vec3::new(vx, vy, vz), frame: segment.frame }
                }),
                9 | 13 => evaluate_states(segment, et, count, words),
                _ => Err(SpiceError::Unsupported("unsupported SPK data type")),
            }?;
            match self.frame1_axes {
                Frame::Icrf => Ok(state),
                Frame::J2000 => j2000_to_icrf(state, et),
                _ => Err(SpiceError::Unsupported("undeclared SPK frame 1 axes")),
            }
            .and_then(SpkState::checked_icrf)
        })();
        stkcraft_trace::function_result("ephem::Spk::evaluate", || {
            stkcraft_trace::json!({
                "input":{"target":segment.target,"center":segment.center,"et_tdb_s":et,"frame":segment.frame,
                    "frame1_axes":self.frame1_axes.as_str(),"source_sha256":self.verified_sha256(),"type":segment.data_type},
                "output":{"resolved":result.is_ok(),"frame":"icrf","position_unit":"km","velocity_unit":"km/TDB s"},"error":result.is_err()
            })
        });
        result
    }
}

#[derive(Clone, Copy)]
enum RecordSource<'a> {
    Spk(&'a SpkSegment),
    Pck(&'a PckSegment, bool),
}

/// Read the selected record from an already opened source. PCK and SPK
/// share polynomial evaluation. Only SPK uses its writer's edge allowance.
fn evaluate_record(
    source: RecordSource<'_>,
    et: f64,
    total: usize,
    word: impl Fn(usize) -> Result<f64, SpiceError>,
) -> Result<geometry::Triplet, SpiceError> {
    let (kind, object, frame, data_type, unit) = match source {
        RecordSource::Spk(s) => ("SPK", s.target, s.frame, s.data_type, "km"),
        RecordSource::Pck(s, legacy) => ("PCK", s.body, s.frame, s.data_type, if legacy { "deg" } else { "rad" }),
    };
    let result = (|| {
        if total < 9 {
            return Err(SpiceError::Malformed("truncated Chebyshev directory"));
        }
        let init = word(total - 4)?;
        let interval = word(total - 3)?;
        let size = word(total - 2)?;
        let count = word(total - 1)?;
        // Bound hostile floats before integer conversion, allocation or address arithmetic.
        if !init.is_finite()
            || !interval.is_finite()
            || interval <= 0.0
            || !(5.0..=geometry::MAX_RECORD_WORDS as f64).contains(&size)
            || size.fract() != 0.0
            || !(1.0..=MAX_TABLE_ENTRIES as f64).contains(&count)
            || count.fract() != 0.0
        {
            return Err(SpiceError::Malformed("invalid Chebyshev directory"));
        }
        let (size, count) = (size as usize, count as usize);
        if size.checked_mul(count) != Some(total - 4) {
            return Err(SpiceError::Malformed("inconsistent Chebyshev directory"));
        }
        let (index, selection) = match source {
            RecordSource::Spk(segment) => {
                let selected = geometry::ChebyshevSelection::new(init, interval, count, et, segment.start_et..=segment.stop_et)
                    .map_err(|_| SpiceError::Malformed("inconsistent SPK segment coverage"))?;
                (selected.index(), Some(selected))
            }
            RecordSource::Pck(_, legacy) => {
                let location = ((et - init) / interval).floor();
                let stop = init + interval * count as f64;
                // A closed native descriptor admits the last epoch. Do not clamp
                // the query itself or allow extrapolation through a short record.
                if !stop.is_finite()
                    || !(init..=stop).contains(&et)
                    || !(0.0..=count as f64).contains(&location)
                    || (legacy && location == count as f64)
                {
                    return Err(SpiceError::OutOfRange);
                }
                ((location as usize).min(count - 1), None)
            }
        };
        let offset = index * size;
        let record = (offset..offset + size).map(word).collect::<Result<Vec<_>, _>>()?;
        let result = match selection {
            Some(selected) => selected.evaluate(data_type, &record),
            None => geometry::chebyshev_record(data_type, &record, et),
        };
        // Classify rejected coverage only after the provider has resolved rounded SPK edges.
        result.map_err(|_| match record.as_slice() {
            [mid, radius, ..] if mid.is_finite() && radius.is_finite() && *radius > 0.0 && !(mid - radius..=mid + radius).contains(&et) => {
                SpiceError::OutOfRange
            }
            _ => SpiceError::Malformed("invalid Chebyshev record"),
        })
    })();
    stkcraft_trace::function_result("ephem::spice::evaluate_record", || {
        stkcraft_trace::json!({
            "input":{"source":kind,"object":object,"frame":frame,"data_type":data_type,"et_tdb_s":et,"words":total},
            "output":result.as_ref().ok().map(|v|stkcraft_trace::json!({"values":v.values,"rates":v.rates,"unit":unit,"per":"ET s"})),
            "error_class":result.as_ref().err().map(|e|if matches!(e,SpiceError::OutOfRange) {"out_of_range"} else {"malformed"})
        })
    });
    result
}

/// Largest type 9 interpolation window (degree + 1) and type 13 window this reader accepts. These
/// are hostile-input bounds of STKCraft (the mathlib interpolation caps), not NAIF limits.
const MAX_TYPE9_POINTS: usize = stkcraft_mathlib::formulas::num::MAX_INTERPOLATION_POINTS;
const MAX_TYPE13_WINDOW: usize = stkcraft_mathlib::formulas::num::MAX_INTERPOLATION_POINTS / 2;

/// SPK types 9 (Lagrange) and 13 (Hermite), unequal time steps, laid out as in the NAIF SPK Required
/// Reading: N states of six words (km, km/s), then N epochs (TDB seconds past J2000), then
/// floor((N - 1) / 100) directory epochs, then the degree (type 9) or the window size minus one
/// (type 13), then N. Both control words give a window of `control + 1` states, centred on `et` by
/// GeoCalc's SPK bracket policy. Type 9 interpolates all six components with Lagrange polynomials;
/// type 13 fits each position component and its velocity with a Hermite polynomial and takes the
/// velocity as its derivative. Traced as `ephem::spice::evaluate_states` (type, target, center, ET,
/// N, window size and start, or an error class).
fn evaluate_states(segment: &SpkSegment, et: f64, count: usize, words: impl Fn(usize) -> Result<f64, SpiceError>) -> Result<SpkState, SpiceError> {
    let result = (|| {
        let n_word = words(count.checked_sub(1).ok_or(SpiceError::Malformed("SPK state segment is too short"))?)?;
        let control = words(count.checked_sub(2).ok_or(SpiceError::Malformed("SPK state segment is too short"))?)?;
        if !n_word.is_finite() || n_word < 1.0 || n_word.fract() != 0.0 || n_word > MAX_TABLE_ENTRIES as f64 {
            return Err(SpiceError::Malformed("invalid SPK state count"));
        }
        let n = n_word as usize;
        // A single Hermite sample already carries a first derivative.
        let min_control = if segment.data_type == 13 { 0.0 } else { 1.0 };
        if !control.is_finite() || control < min_control || control.fract() != 0.0 || control > MAX_TYPE9_POINTS as f64 {
            return Err(SpiceError::Malformed("invalid SPK degree or window size"));
        }
        let window = control as usize + 1;
        let limit = if segment.data_type == 13 { MAX_TYPE13_WINDOW } else { MAX_TYPE9_POINTS };
        if window > limit {
            return Err(SpiceError::Malformed("SPK interpolation window exceeds this reader's limit"));
        }
        if window > n {
            return Err(SpiceError::Malformed("SPK segment has fewer states than its interpolation window"));
        }
        let directory = (n - 1) / 100;
        let expected = n.checked_mul(7).and_then(|words| words.checked_add(directory + 2));
        if expected != Some(count) {
            return Err(SpiceError::Malformed("SPK state segment size does not match N"));
        }
        let epoch_base = 6 * n;
        let mut epochs = Vec::with_capacity(n);
        for index in 0..n {
            let epoch = words(epoch_base + index)?;
            if !epoch.is_finite() || epochs.last().is_some_and(|previous| epoch <= *previous) {
                return Err(SpiceError::Malformed("SPK epochs are not finite and strictly increasing"));
            }
            epochs.push(epoch);
        }
        let (Some(first), Some(last)) = (epochs.first(), epochs.last()) else {
            return Err(SpiceError::Malformed("empty state table"));
        };
        if !et.is_finite() || et < *first || et > *last {
            return Err(SpiceError::OutOfRange);
        }
        let start = geometry::window_start(&epochs, window, et).map_err(|_| SpiceError::Malformed("SPK interpolation window"))?;
        let times = epochs.get(start..start + window).ok_or(SpiceError::Malformed("SPK interpolation window"))?;
        let offset = 6 * start;
        let rows = (offset..offset + 6 * window).map(words).collect::<Result<Vec<_>, _>>()?;
        let result = geometry::sampled_window_in_segment(segment.data_type, times, &rows, et, segment.start_et..=segment.stop_et)
            .map_err(|_| SpiceError::Malformed("SPK interpolation failed"))?;
        let [x, y, z] = result.values;
        let [vx, vy, vz] = result.rates;
        let state = SpkState { position_km: Vec3::new(x, y, z), velocity_km_s: Vec3::new(vx, vy, vz), frame: segment.frame };
        Ok((state, n, window, start))
    })();
    stkcraft_trace::function_result("ephem::spice::evaluate_states", || {
        stkcraft_trace::json!({
            "input": {"data_type": segment.data_type, "target": segment.target, "center": segment.center, "et_tdb": et, "words": count, "frame":segment.frame, "source":"SPK"},
            "output": result.as_ref().ok().map(|(_, n, window, start)| stkcraft_trace::json!({"states": n, "window": window, "start": start, "units":["km","km/ET s"]})),
            "error_class": result.as_ref().err().map(|error| match error {
                SpiceError::OutOfRange => "out_of_range",
                SpiceError::Malformed(_) => "malformed",
                _ => "other",
            }),
        })
    });
    result.map(|(state, _, _, _)| state)
}

mod binary_pck;
pub use binary_pck::{BinaryPck, PckSegment, PckState};

fn quat_multiply(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    ]
}

fn quat_axis(axis: Vec3, angle: f64) -> [f64; 4] {
    let magnitude = axis.norm();
    if magnitude <= 1e-15 {
        return [1.0, 0.0, 0.0, 0.0];
    }
    let half = 0.5 * angle;
    let scale = half.sin() / magnitude;
    [half.cos(), axis.x * scale, axis.y * scale, axis.z * scale]
}

fn normalize_quaternion(mut quaternion: [f64; 4]) -> Result<[f64; 4], SpiceError> {
    let norm = quaternion.iter().map(|value| value * value).sum::<f64>().sqrt();
    if !norm.is_finite() || norm < 1e-12 {
        return Err(SpiceError::Malformed("invalid quaternion"));
    }
    for value in &mut quaternion {
        *value /= norm;
    }
    Ok(quaternion)
}

// ---------- spacecraft clock (SCLK) ----------

mod clock;
pub use clock::{
    CkBinding, CkDescriptorTime, CkEpochQuery, CkPointing, CkSnapshot, CkTickQuery, ClockSource, ClockText, MAX_CLOCK_TEXT_BYTES, Type1Clock,
};

mod legacy_clock;
pub use legacy_clock::{Sclk, SclkPartition};

// ---------- binary CK ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CkSegment {
    pub start_et: f64,
    pub stop_et: f64,
    pub instrument: i32,
    pub frame: i32,
    pub data_type: i32,
    pub begin_word: i32,
    pub end_word: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CkState {
    /// Instrument-to-inertial rotation as (q0, q1, q2, q3).
    pub quaternion: [f64; 4],
    /// Only the legacy type-2 fixture carries measured rate components.
    /// Type 3 has no rate payload. A missing rate is distinct from zero.
    pub angular_velocity_rad_s: Option<[f64; 3]>,
    pub frame: i32,
}

#[derive(Clone, Debug)]
pub struct Ck {
    storage: DafStorage,
    segments: Vec<CkSegment>,
}

impl Ck {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        let storage = DafStorage::Owned(bytes);
        let result = (|| {
            let raw = daf_summaries(&storage, b"DAF/CK  ", 5)?;
            let mut segments = Vec::with_capacity(raw.len());
            for summary in raw {
                let instrument = *summary.ints.first().ok_or(SpiceError::Malformed("CK summary instrument"))?;
                let frame = *summary.ints.get(1).ok_or(SpiceError::Malformed("CK summary frame"))?;
                let data_type = *summary.ints.get(2).ok_or(SpiceError::Malformed("CK summary type"))?;
                segments.push(CkSegment {
                    start_et: summary.start,
                    stop_et: summary.stop,
                    instrument,
                    frame,
                    data_type,
                    begin_word: summary.begin_word,
                    end_word: summary.end_word,
                });
            }
            Ok(segments)
        })();
        stkcraft_trace::function_result("ephem::Ck::parse", || {
            stkcraft_trace::json!({"input":{"bytes":storage.len(),"family":"Ck","units":"ET s"},
                "output":{"segments":result.as_ref().ok().map(Vec::len)},"error":result.is_err()})
        });
        result.map(|segments| Self { storage, segments })
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let result = daf::read_snapshot(path).and_then(Self::parse);
        stkcraft_trace::function_result("ephem::Ck::from_path", || {
            stkcraft_trace::json!({
                "input":{"source":"local legacy CK"},"output":{"loaded":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    pub fn segments(&self) -> &[CkSegment] {
        &self.segments
    }

    pub fn quaternion_at(&self, instrument: i32, frame: i32, et: f64) -> Result<CkState, SpiceError> {
        self.quaternion_at_internal(instrument, frame, et, None, None)
    }

    pub fn quaternion_at_with_sclk(&self, instrument: i32, frame: i32, et: f64, sclk: &Sclk) -> Result<CkState, SpiceError> {
        self.quaternion_at_internal(instrument, frame, et, Some(sclk), None)
    }

    pub fn quaternion_at_with_sclk_code(&self, instrument: i32, frame: i32, et: f64, sclk: &Sclk, code: &str) -> Result<CkState, SpiceError> {
        self.quaternion_at_internal(instrument, frame, et, Some(sclk), Some(code))
    }

    fn quaternion_at_internal(&self, instrument: i32, frame: i32, et: f64, sclk: Option<&Sclk>, code: Option<&str>) -> Result<CkState, SpiceError> {
        if !et.is_finite() {
            return Err(SpiceError::Malformed("non-finite query time"));
        }
        let mut found = false;
        for segment in &self.segments {
            if segment.instrument != instrument || segment.frame != frame {
                continue;
            }
            found = true;
            if et >= segment.start_et && et <= segment.stop_et {
                return self.evaluate(segment, et, sclk, code);
            }
        }
        if found { Err(SpiceError::OutOfRange) } else { Err(SpiceError::NoSegment { target: instrument, center: frame }) }
    }

    fn tick_to_et(value: f64, sclk: Option<&Sclk>, code: Option<&str>) -> Result<f64, SpiceError> {
        match sclk {
            Some(sclk) => sclk.tick_to_et_for(value, code),
            None => Ok(value),
        }
    }

    fn evaluate(&self, segment: &CkSegment, et: f64, sclk: Option<&Sclk>, code: Option<&str>) -> Result<CkState, SpiceError> {
        let total = (segment.end_word - segment.begin_word + 1) as usize;
        let reader = CachedDafReader::new(&self.storage);
        let word = |index: usize| reader.read_word(segment.begin_word + index as i32);
        let result = (|| match segment.data_type {
            2 => {
                if total >= 10 && total % 10 == 0 {
                    let n = total / 10;
                    for index in 0..n {
                        let raw_start = word(8 * n + index)?;
                        let raw_stop = word(9 * n + index)?;
                        let start = Self::tick_to_et(raw_start, sclk, code)?;
                        let stop = Self::tick_to_et(raw_stop, sclk, code)?;
                        if et >= start && et <= stop {
                            let record = index * 8;
                            let quaternion = normalize_quaternion([word(record)?, word(record + 1)?, word(record + 2)?, word(record + 3)?])?;
                            let omega = Vec3::new(word(record + 4)?, word(record + 5)?, word(record + 6)?);
                            let rate = word(record + 7)?;
                            let delta = if sclk.is_some() { et - start } else { (et - raw_start) * rate };
                            let rotation = quat_axis(omega, omega.norm() * delta);
                            return Ok(CkState {
                                quaternion: normalize_quaternion(quat_multiply(rotation, quaternion))?,
                                angular_velocity_rad_s: Some([omega.x, omega.y, omega.z]),
                                frame: segment.frame,
                            });
                        }
                    }
                    return Err(SpiceError::OutOfRange);
                }
                if total % 9 == 0 {
                    let n = total / 9;
                    for index in 0..n {
                        let record = index * 9;
                        let raw_start = word(record)?;
                        let raw_stop = if index + 1 < n { word(record + 9)? } else { segment.stop_et };
                        let start = Self::tick_to_et(raw_start, sclk, code)?;
                        let stop = if index + 1 < n { Self::tick_to_et(raw_stop, sclk, code)? } else { segment.stop_et };
                        if et >= start && et <= stop {
                            let quaternion = normalize_quaternion([word(record + 1)?, word(record + 2)?, word(record + 3)?, word(record + 4)?])?;
                            let omega = Vec3::new(word(record + 5)?, word(record + 6)?, word(record + 7)?);
                            let rate = word(record + 8)?;
                            let delta = if sclk.is_some() { et - start } else { (et - raw_start) * rate };
                            let rotation = quat_axis(omega, omega.norm() * delta);
                            return Ok(CkState {
                                quaternion: normalize_quaternion(quat_multiply(rotation, quaternion))?,
                                angular_velocity_rad_s: Some([omega.x, omega.y, omega.z]),
                                frame: segment.frame,
                            });
                        }
                    }
                    return Err(SpiceError::OutOfRange);
                }
                Err(SpiceError::Unsupported("unsupported CK type 2 layout"))
            }
            3 => {
                if total % 5 != 0 {
                    return Err(SpiceError::Unsupported("CK type 3 must contain 5-double pointing records"));
                }
                let n = total / 5;
                if n == 0 || n > MAX_TABLE_ENTRIES {
                    return Err(SpiceError::Malformed("invalid CK type 3 record count"));
                }
                // Validate the entire fixture even at an exact node. Keep just the
                // bracketing samples so the record count does not drive an allocation.
                let (mut previous, mut left, mut right) = (None, None, None);
                for index in 0..n {
                    let record = index * 5;
                    let time = Self::tick_to_et(word(record)?, sclk, code)?;
                    if !time.is_finite() || previous.is_some_and(|t| time <= t) {
                        return Err(SpiceError::Malformed("invalid or non-increasing CK times"));
                    }
                    previous = Some(time);
                    let q = normalize_quaternion([word(record + 1)?, word(record + 2)?, word(record + 3)?, word(record + 4)?])?;
                    if time < et {
                        left = Some((time, q));
                    } else if right.is_none() {
                        right = Some((time, q));
                    }
                }
                let (t1, q1) = right.ok_or(SpiceError::OutOfRange)?;
                if t1 == et {
                    return Ok(CkState { quaternion: q1, angular_velocity_rad_s: None, frame: segment.frame });
                }
                let (t0, q0) = left.ok_or(SpiceError::OutOfRange)?;
                let dt = t1 - t0;
                if !dt.is_finite() {
                    return Err(SpiceError::Malformed("non-finite CK interval"));
                }
                // Legacy fixtures only. Khronos glTF 2.0, appendix C.4 (SLERP).
                // q and -q carry the same rotation. Align the second weight too.
                // At a half-turn keep the stored arc. At zero angle use the limit.
                let fraction = (et - t0) / dt;
                let dot = q0.iter().zip(q1).map(|(a, b)| a * b).sum::<f64>();
                let theta = dot.abs().min(1.0).acos();
                let (weight0, weight1) = if theta == 0.0 {
                    (1.0 - fraction, fraction)
                } else {
                    let sine = theta.sin();
                    (((1.0 - fraction) * theta).sin() / sine, (fraction * theta).sin() / sine)
                };
                let weight1 = if dot < 0.0 { -weight1 } else { weight1 };
                let quaternion = normalize_quaternion([
                    q0[0] * weight0 + q1[0] * weight1,
                    q0[1] * weight0 + q1[1] * weight1,
                    q0[2] * weight0 + q1[2] * weight1,
                    q0[3] * weight0 + q1[3] * weight1,
                ])?;
                Ok(CkState { quaternion, angular_velocity_rad_s: None, frame: segment.frame })
            }
            _ => Err(SpiceError::Unsupported("only CK types 2 and 3 are implemented")),
        })();
        stkcraft_trace::function_result("ephem::Ck::evaluate", || {
            stkcraft_trace::json!({"input":{"source":"legacy CK","instrument":segment.instrument,"frame":segment.frame,"et_s":et,"clock":sclk.is_some(),"type":segment.data_type},
                "output":{"quaternion":result.as_ref().ok().map(|s|s.quaternion),"angular_velocity_rad_s":result.as_ref().ok().and_then(|s|s.angular_velocity_rad_s)},"error":result.is_err()})
        });
        result
    }
}

// ---------- text kernels ----------

mod text_pck;
pub use text_pck::TextPck;

#[derive(Clone, Debug, Default)]
pub struct Lsk {
    values: HashMap<String, Vec<f64>>,
    leap_seconds: Vec<LskLeap>,
}

pub use stkcraft_time::LskLeap;

impl Lsk {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let result = (|| {
            let (values, strings) = parse_assignments(text)?;
            if values.contains_key("DELTET/DELTA_AT") {
                // A numeric-only table is corrupt. Only a genuinely absent table
                // may be inspected as an incomplete kernel.
                return Err(SpiceError::Malformed("LSK leap dates missing"));
            }
            let leap_seconds = strings
                .get("DELTET/DELTA_AT")
                .map(|value| LskLeap::from_delta_at(value))
                .transpose()
                .map_err(SpiceError::Malformed)?
                .unwrap_or_default();
            Ok(Self { values, leap_seconds })
        })();
        stkcraft_trace::function_result("ephem::Lsk::parse", || {
            stkcraft_trace::json!({"input":{"bytes":text.len(),"source":"LSK","scale":"UTC"},
                "output":{"entries":result.as_ref().ok().map(|lsk| lsk.leap_seconds.len())},"error":result.is_err()})
        });
        result
    }

    pub fn value(&self, name: &str) -> Option<f64> {
        self.values.get(name).and_then(|values| values.first()).copied()
    }

    pub fn delta_t_a(&self) -> Option<f64> {
        self.value("DELTET/DELTA_T_A")
    }

    pub fn leap_seconds(&self) -> &[LskLeap] {
        &self.leap_seconds
    }

    /// Establish that UTC conversion and the selected kernel use the same leap data.
    pub fn matches_utc_policy(&self) -> bool {
        let policy = stkcraft_time::leap_transitions();
        // Two missing tables cannot establish agreement.
        let matches = !policy.is_empty()
            && self.leap_seconds.len() == policy.len()
            && self
                .leap_seconds
                .iter()
                .zip(policy)
                .all(|(entry, (unix, offset))| entry.effective_utc_unix == *unix && entry.tai_minus_utc == *offset);
        stkcraft_trace::function_result("ephem::Lsk::matches_utc_policy", || {
            stkcraft_trace::json!({
                "input":{"lsk_entries":self.leap_seconds.len(),"policy":stkcraft_time::POLICY_ID,"utc_transitions":policy.len()},
                "output":{"matches":matches},"error":policy.is_empty()
            })
        });
        matches
    }

    pub fn time_model(&self) -> Result<stkcraft_time::SpiceTimeModel, SpiceError> {
        let result = self.validated_parameters().map(|(model, _)| model);
        stkcraft_trace::function_result(
            "ephem::Lsk::time_model",
            || stkcraft_trace::json!({"input":{"source":"LSK"},"output":{"model":"implicit ET","valid":result.is_ok()},"error":result.is_err()}),
        );
        result
    }

    // Both conversion conventions must see the same final assignments. No
    // re-parsing of raw LSK literals through a second kernel-pool dialect.
    fn validated_parameters(&self) -> Result<(stkcraft_time::SpiceTimeModel, [f64; 5]), SpiceError> {
        let result = (|| {
            let scalar = |name: &str| {
                self.values
                    .get(name)
                    .filter(|values| values.len() == 1)
                    .and_then(|values| values.first())
                    .copied()
                    .ok_or(SpiceError::Malformed("LSK time parameter missing or malformed"))
            };
            let mean = self
                .values
                .get("DELTET/M")
                .filter(|values| values.len() == 2)
                .ok_or(SpiceError::Malformed("LSK mean anomaly missing or malformed"))?;
            let parameters = [
                scalar("DELTET/DELTA_T_A")?,
                scalar("DELTET/K")?,
                scalar("DELTET/EB")?,
                *mean.first().ok_or(SpiceError::Malformed("LSK mean anomaly missing"))?,
                *mean.get(1).ok_or(SpiceError::Malformed("LSK mean rate missing"))?,
            ];
            let [delta_t_a, k, eb, m0, m1] = parameters;
            let model = stkcraft_time::SpiceTimeModel::new(delta_t_a, k, eb, m0, m1).map_err(|_| SpiceError::Malformed("invalid LSK time model"))?;
            Ok((model, parameters))
        })();
        stkcraft_trace::function_result("ephem::Lsk::validated_parameters", || {
            stkcraft_trace::json!({"input":{"source":"LSK","variables":self.values.len()},
                "output":{"valid":result.is_ok(),"units":["s","s","1","rad","rad/s"]},"error":result.is_err()})
        });
        result
    }
}

#[derive(Clone, Debug, Default)]
pub struct Fk {
    frames: HashMap<String, i32>,
    strings: HashMap<String, String>,
}

impl Fk {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let (arrays, strings) = parse_assignments(text)?;
        let mut fk = Self::default();
        for (name, values) in arrays {
            if let (Some(first), true) = (values.first(), name.starts_with("FRAME_")) {
                if first.fract() == 0.0 && first.is_finite() {
                    fk.frames.insert(name, *first as i32);
                }
            }
        }
        fk.strings = strings;
        Ok(fk)
    }

    pub fn frame_id(&self, name: &str) -> Option<i32> {
        self.frames.get(name).copied().or_else(|| self.frames.get(&format!("FRAME_{name}")).copied())
    }

    pub fn string(&self, name: &str) -> Option<&str> {
        self.strings.get(name).map(String::as_str)
    }
}

#[derive(Clone, Debug, Default)]
pub struct MetaKernel {
    pub kernel_paths: Vec<String>,
    pub path_values: Vec<String>,
    pub path_symbols: Vec<String>,
}

impl MetaKernel {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let (_, strings) = parse_assignments(text)?;
        let kernel_paths = strings.get("KERNELS_TO_LOAD").map(|value| parse_quoted_strings(value)).unwrap_or_default();
        let path_values = strings.get("PATH_VALUES").map(|value| parse_quoted_strings(value)).unwrap_or_default();
        let path_symbols = strings.get("PATH_SYMBOLS").map(|value| parse_quoted_strings(value)).unwrap_or_default();
        if kernel_paths.len() > MAX_TABLE_ENTRIES {
            return Err(SpiceError::Malformed("too many meta-kernel entries"));
        }
        Ok(Self { kernel_paths, path_values, path_symbols })
    }

    pub fn resolve(&self, base: &Path) -> Vec<PathBuf> {
        self.kernel_paths
            .iter()
            .map(|path| {
                let mut candidate = path.clone();
                for (symbol, value) in self.path_symbols.iter().zip(self.path_values.iter()) {
                    candidate = candidate.replace(symbol, value);
                }
                let path = Path::new(&candidate);
                if path.is_absolute() { path.to_path_buf() } else { base.join(path) }
            })
            .collect()
    }
}

fn parse_quoted_strings(value: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in value.chars() {
        if character == '\'' {
            if quoted {
                strings.push(current.clone());
                current.clear();
            }
            quoted = !quoted;
        } else if quoted {
            current.push(character);
        }
    }
    strings
}

type AssignmentMaps = (HashMap<String, Vec<f64>>, HashMap<String, String>);

#[derive(Clone, Copy, PartialEq)]
enum AssignmentMode {
    Local,
    StandalonePck,
}

fn parse_assignments(text: &str) -> Result<AssignmentMaps, SpiceError> {
    let result = parse_assignments_observed(text, AssignmentMode::Local, |_, _, _| {});
    stkcraft_trace::function_result("ephem::spice::parse_assignments", || {
        stkcraft_trace::json!({"input":{"bytes":text.len(),"source":"text kernel"},
           "output":result.as_ref().ok().map(|(a,s)|stkcraft_trace::json!({"numeric":a.len(),"text_or_date":s.len()})),
           "error":result.is_err()})
    });
    result
}

/// The operator audit uses exactly the same file limit as the runtime.
pub const MAX_TEXT_KERNEL_BYTES: usize = 16 * 1024 * 1024;
fn parse_assignments_observed(text: &str, mode: AssignmentMode, mut observe: impl FnMut(&str, usize, &str)) -> Result<AssignmentMaps, SpiceError> {
    let result = (|| {
        // Bounded independently of the caller; text kernels must never allocate like SPKs.
        const MAX_TEXT_BYTES: usize = MAX_TEXT_KERNEL_BYTES;
        const MAX_ASSIGNMENT_BYTES: usize = 4096;
        const MAX_VALUES: usize = 400_000;
        const MAX_VARIABLES: usize = 26_003;
        if text.len() > MAX_TEXT_BYTES {
            return Err(SpiceError::Malformed("text kernel exceeds size limit"));
        }
        let mut arrays: HashMap<String, Vec<f64>> = HashMap::new();
        let mut strings: HashMap<String, String> = HashMap::new();
        let mut total_values = 0usize;
        let mut active = false;
        let mut lines = text.lines();
        while let Some(raw) = lines.next() {
            let line = raw.trim();
            if line.eq_ignore_ascii_case("\\begindata") {
                active = true;
                continue;
            }
            if line.eq_ignore_ascii_case("\\begintext") {
                active = false;
                continue;
            }
            if !active || line.is_empty() {
                continue;
            }
            let Some(position) = line.find('=') else {
                return Err(SpiceError::Malformed("invalid text kernel assignment"));
            };
            let raw_name = line[..position].trim();
            let append = raw_name.ends_with('+');
            // A standalone file cannot prove that an earlier pool did not contribute
            // to the value. Check the operator here, never inside continuation lines.
            if append && mode == AssignmentMode::StandalonePck {
                return Err(SpiceError::Unsupported("incremental PCK assignment requires a combined kernel pool"));
            }
            let name = if append { raw_name[..raw_name.len() - 1].trim_end() } else { raw_name };
            if name.is_empty() || name.len() > 32 || name.chars().any(|ch| ch.is_whitespace() || matches!(ch, ',' | '(' | ')' | '=')) {
                return Err(SpiceError::Malformed("invalid kernel assignment name"));
            }
            let mut value = line[position + 1..].trim().to_string();
            if value.len() > MAX_ASSIGNMENT_BYTES {
                return Err(SpiceError::Malformed("kernel assignment is too long"));
            }
            let balance = |text: &str| -> Option<i32> {
                let mut depth = 0i32;
                let mut quoted = false;
                for ch in text.chars() {
                    if ch == '\'' {
                        quoted = !quoted;
                    }
                    if !quoted && ch == '(' {
                        depth += 1;
                    }
                    if !quoted && ch == ')' {
                        depth -= 1;
                        if depth < 0 {
                            return None;
                        }
                    }
                }
                if quoted { None } else { Some(depth) }
            };
            let mut depth = balance(&value).ok_or(SpiceError::Malformed("invalid kernel value"))?;
            while depth > 0 {
                let Some(next) = lines.next() else {
                    return Err(SpiceError::Malformed("unterminated kernel assignment"));
                };
                if next.trim().starts_with('\\') {
                    return Err(SpiceError::Malformed("unterminated kernel assignment"));
                }
                if value.len().saturating_add(next.len()).saturating_add(1) > MAX_ASSIGNMENT_BYTES {
                    return Err(SpiceError::Malformed("kernel assignment is too long"));
                }
                value.push(' ');
                value.push_str(next.trim());
                depth = balance(&value).ok_or(SpiceError::Malformed("invalid kernel value"))?;
            }
            if value.contains('\'') || value.contains('@') {
                // Keep literal dates until the time adapter can validate them.
                if value.contains('\'') {
                    let mut quoted = false;
                    for ch in value.chars() {
                        if ch == '\'' {
                            quoted = !quoted;
                        } else if !quoted && !ch.is_whitespace() && !matches!(ch, '(' | ')' | ',') {
                            return Err(SpiceError::Malformed("invalid string kernel value"));
                        }
                    }
                    if quoted {
                        return Err(SpiceError::Malformed("unterminated kernel string"));
                    }
                } else {
                    let content = value.strip_prefix('(').and_then(|inner| inner.strip_suffix(')')).unwrap_or(&value);
                    if content.contains(['(', ')']) {
                        return Err(SpiceError::Malformed("invalid date vector"));
                    }
                    for token in content.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|part| !part.is_empty()) {
                        if !token.starts_with('@') && token.replace(['D', 'd'], "E").parse::<f64>().ok().filter(|number| number.is_finite()).is_none()
                        {
                            return Err(SpiceError::Malformed("invalid date kernel value"));
                        }
                    }
                    // Join the elements of each += vector, never its parentheses.
                    // Preserve the original syntax of unrelated opaque kernel fields.
                    if name == "DELTET/DELTA_AT" {
                        value = content.to_owned();
                    }
                }
                if append && arrays.contains_key(name) {
                    return Err(SpiceError::Malformed("kernel assignment type mismatch"));
                }
                if !append {
                    if let Some(previous) = arrays.remove(name) {
                        total_values = total_values.saturating_sub(previous.len());
                    }
                    strings.insert(name.to_string(), value);
                } else if let Some(existing) = strings.get_mut(name) {
                    if existing.len().saturating_add(value.len()).saturating_add(1) > MAX_ASSIGNMENT_BYTES {
                        return Err(SpiceError::Malformed("kernel assignment is too long"));
                    }
                    existing.push(' ');
                    existing.push_str(&value);
                } else {
                    strings.insert(name.to_string(), value);
                }
            } else {
                let value = value.trim();
                let trimmed = value.strip_prefix('(').and_then(|inner| inner.strip_suffix(')')).unwrap_or(value);
                let mut numbers = Vec::new();
                for token in trimmed.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|part| !part.is_empty()) {
                    let normalized = token.replace(['D', 'd'], "E");
                    let number = normalized.parse::<f64>().map_err(|_| SpiceError::Malformed("invalid numeric kernel value"))?;
                    if !number.is_finite() {
                        return Err(SpiceError::Malformed("non-finite kernel value"));
                    }
                    observe(name, numbers.len(), token);
                    numbers.push(number);
                }
                if numbers.is_empty() {
                    return Err(SpiceError::Malformed("empty kernel assignment"));
                }
                if append && strings.contains_key(name) {
                    return Err(SpiceError::Malformed("kernel assignment type mismatch"));
                }
                let previous = if append { 0 } else { arrays.get(name).map_or(0, Vec::len) };
                total_values = total_values.saturating_sub(previous);
                total_values = total_values.checked_add(numbers.len()).ok_or(SpiceError::Malformed("kernel value count overflow"))?;
                if total_values > MAX_VALUES {
                    return Err(SpiceError::Malformed("too many kernel values"));
                }
                if !append {
                    strings.remove(name);
                    arrays.insert(name.to_string(), numbers);
                } else {
                    let existing = arrays.entry(name.to_string()).or_default();
                    if existing.len().saturating_add(numbers.len()) > MAX_VALUES {
                        return Err(SpiceError::Malformed("too many kernel values"));
                    }
                    existing.extend(numbers);
                }
            }
            if arrays.len().saturating_add(strings.len()) > MAX_VARIABLES {
                return Err(SpiceError::Malformed("too many kernel assignments"));
            }
        }
        Ok((arrays, strings))
    })();
    stkcraft_trace::function_result("ephem::spice::parse_assignments_observed", || {
        stkcraft_trace::json!({"input":{"bytes":text.len(),"source":"text kernel","standalone":mode==AssignmentMode::StandalonePck},
           "output":result.as_ref().ok().map(|(a,s)|stkcraft_trace::json!({"numeric":a.len(),"text_or_date":s.len()})),
           "error":result.is_err()})
    });
    result
}

/// Convert the shared TAI timeline to SPK ephemeris seconds past J2000 TDB.
/// Uses the time crate's single-sine TDB model; its physical accuracy is unverified.
pub fn et_from_tai(tai: Epoch) -> Result<f64, SpiceError> {
    let et = stkcraft_time::tdb_seconds_since_j2000(tai);
    let result = if et.is_finite() { Ok(et) } else { Err(SpiceError::Malformed("TAI time is out of range")) };
    stkcraft_trace::function_result("ephem::spice::et_from_tai", || {
        stkcraft_trace::json!({
            "input": {"epoch_tai": tai.parts().ok(), "time_scale": "TAI"},
            "output": {"et_tdb_s": result.as_ref().ok(), "model": "single-sine TDB-TT, unverified"},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

/// State of an analytical body relative to the Solar System barycentre (NAIF 0), composed
/// from the loaded SPK graph. ET is derived from TAI with the time crate's TDB conversion;
/// body-fixed attitude is reused from [`crate::BodyFrame`].
pub fn spk_body_state(spk: &Spk, body: BodyId, origin: Origin, tai: Epoch) -> Result<BodyState, SpiceError> {
    let kernels = [spk];
    SpkSet::new(&kernels).body_state(body, origin, tai)
}
/// Rotate a J2000 (SPK frame 1) state into ICRF using the frames crate. Velocity is a free
/// vector under the same rotation; there is no origin translation.
fn j2000_to_icrf(state: SpkState, et: f64) -> Result<SpkState, SpiceError> {
    let input_km = state.position_km;
    let result = j2000_to_icrf_untraced(state);
    stkcraft_trace::function_result("ephem::j2000_to_icrf", || {
        stkcraft_trace::json!({
            "input": {"et_tdb_s": et, "position_km": [input_km.x, input_km.y, input_km.z], "frame": "J2000"},
            "output": {"position_icrf_km": result.as_ref().ok().map(|s| [s.position_km.x, s.position_km.y, s.position_km.z])},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

fn j2000_to_icrf_untraced(state: SpkState) -> Result<SpkState, SpiceError> {
    // The J2000/ICRF frame bias is constant, so any epoch gives the same rotation.
    let time = stkcraft_time::Epoch::default();
    let eop = Eop::default();
    let rotate = |vector: Vec3| {
        stkcraft_frames::transform(Frame::J2000, Frame::Icrf, vector, time, &eop)
            .map_err(|_| SpiceError::Unsupported("SPK J2000 to ICRF frame rotation failed"))
    };
    Ok(SpkState { position_km: rotate(state.position_km)?, velocity_km_s: rotate(state.velocity_km_s)?, frame: SPK_STATE_FRAME_ICRF })
}
#[cfg(test)]
#[path = "../../../tests/support/de440.rs"]
mod de440;
#[cfg(test)]
#[path = "../../../tests/support/naif.rs"]
mod naif_test_data;

#[cfg(test)]
mod tests {
    use super::*;

    // Share each checked file handle across tests. The file-backed reader
    // verifies individual blocks as they are fetched after the initial hash.
    fn local_spk(name: &str) -> &'static Spk {
        use std::sync::OnceLock;
        static DE440S: OnceLock<Spk> = OnceLock::new();
        static JUP365: OnceLock<Spk> = OnceLock::new();
        static SAT441: OnceLock<Spk> = OnceLock::new();
        let slot = match name {
            "de440s.bsp" => &DE440S,
            "jup365.bsp" => &JUP365,
            "sat441.bsp" => &SAT441,
            _ => panic!("unknown test SPK {name}"),
        };
        slot.get_or_init(|| {
            let (path, digest) = naif_test_data::required(name);
            Spk::from_verified_path(&path, digest).expect("external SPK must match the catalog")
        })
    }

    fn put_i32(bytes: &mut [u8], offset: usize, value: i32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn put_f64(bytes: &mut [u8], offset: usize, value: f64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    // Each record can hold 25 SPK summaries, with no segment payload required for DAF parsing.
    fn summary_chain(count: usize) -> Vec<u8> {
        let records = count.div_ceil(25).max(1);
        let mut bytes = vec![0; (records + 1) * RECORD_BYTES];
        bytes[..8].copy_from_slice(b"DAF/SPK ");
        put_i32(&mut bytes, 8, 2);
        put_i32(&mut bytes, 12, 6);
        put_i32(&mut bytes, 76, 2);
        for index in 0..records {
            let offset = (index + 1) * RECORD_BYTES;
            let n = (count - index * 25).min(25);
            put_f64(&mut bytes, offset, if index + 1 == records { 0.0 } else { (index + 3) as f64 });
            put_f64(&mut bytes, offset + 16, n as f64);
            for item in 0..n {
                let summary = offset + 24 + item * 40;
                put_f64(&mut bytes, summary, -1.0);
                put_f64(&mut bytes, summary + 8, 1.0);
                put_i32(&mut bytes, summary + 32, 1);
                put_i32(&mut bytes, summary + 36, 1);
            }
        }
        bytes
    }

    fn check_summary_parsers(bytes: &[u8], expected: Result<usize, &str>) {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "stkcraft-daf-bounds-{}-{}.bsp",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::write(&path, bytes).unwrap();
        let file = DafStorage::File(Arc::new(FileSource::open(&path).unwrap()));
        let owned = DafStorage::Owned(bytes.to_vec());
        let check = |result: Result<Vec<RawSummary>, SpiceError>| match expected {
            Ok(count) => assert_eq!(result.unwrap().len(), count),
            Err(reason) => assert!(matches!(result, Err(SpiceError::Malformed(message)) if message == reason)),
        };
        check(daf_summaries(&owned, b"DAF/SPK ", 6));
        check(daf_summaries(&file, b"DAF/SPK ", 6));
        drop(file);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn daf_rejects_reversed_coverage_across_all_storage_and_kernel_families() {
        let spk = build_daf(b"DAF/SPK ", 6, &[1, 0, 1, 2], &[0.0], 3.0, 2.0);
        assert!(matches!(Spk::parse(spk.clone()), Err(SpiceError::Malformed("invalid segment coverage"))));
        check_summary_parsers(&spk, Err("invalid segment coverage"));
        let pck = build_daf(b"DAF/PCK ", 5, &[1, 1, 2], &[0.0], 3.0, 2.0);
        assert!(matches!(BinaryPck::parse(pck), Err(SpiceError::Malformed("invalid segment coverage"))));
        let ck = build_daf(b"DAF/CK  ", 5, &[1, 1, 2], &[0.0], 3.0, 2.0);
        assert!(matches!(Ck::parse(ck), Err(SpiceError::Malformed("invalid segment coverage"))));
    }

    #[test]
    fn daf_summary_chain_rejects_cycles() {
        let mut bytes = summary_chain(0);
        put_f64(&mut bytes, RECORD_BYTES, 2.0);
        check_summary_parsers(&bytes, Err("summary record cycle"));
        let mut bytes = summary_chain(26);
        put_f64(&mut bytes, 2 * RECORD_BYTES, 2.0);
        check_summary_parsers(&bytes, Err("summary record cycle"));
    }

    #[test]
    fn daf_summary_chain_caps_total_summaries() {
        let bytes = summary_chain(65_537);
        check_summary_parsers(&bytes, Err("too many DAF summaries"));
    }

    #[test]
    fn daf_summary_chain_accepts_multiple_records() {
        check_summary_parsers(&summary_chain(26), Ok(26));
        check_summary_parsers(&summary_chain(65_536), Ok(65_536));
    }

    #[test]
    fn daf_summary_chain_rejects_invalid_links_and_record_overrun() {
        for next in [-1.0, 2.5, f64::NAN, f64::INFINITY] {
            let mut bytes = summary_chain(0);
            put_f64(&mut bytes, RECORD_BYTES, next);
            let error = if next.is_finite() { "next record out of range" } else { "non-finite double" };
            check_summary_parsers(&bytes, Err(error));
        }
        let mut bytes = summary_chain(26);
        put_f64(&mut bytes, RECORD_BYTES + 16, 26.0);
        check_summary_parsers(&bytes, Err("summaries exceed record boundary"));
    }

    fn j2000_to_icrf(v: Vec3) -> Vec3 {
        stkcraft_frames::transform(Frame::J2000, Frame::Icrf, v, stkcraft_time::Epoch::default(), &Eop::default()).unwrap_or(v)
    }

    /// Build a two-dimensional SPK graph where every edge is a constant position at et=0.
    fn build_spk_graph(edges: &[(i32, i32, f64, f64, f64)]) -> Vec<u8> {
        let data_offset = 3 * RECORD_BYTES;
        let summary_size = 40usize;
        let mut data = Vec::new();
        let mut summaries = Vec::new();
        for (target, center, px, py, pz) in edges {
            let begin_word = (data_offset + data.len() * 8) as i32 / 8 + 1;
            let record = [0.0, 1000.0, *px, 0.0, 0.0, *py, 0.0, 0.0, *pz, 0.0, 0.0, -1000.0, 2000.0, 11.0, 1.0];
            let end_word = begin_word + record.len() as i32 - 1;
            data.extend_from_slice(&record);
            summaries.push((*target, *center, begin_word, end_word));
        }
        let length = (data_offset + data.len() * 8).div_ceil(RECORD_BYTES) * RECORD_BYTES;
        let mut bytes = vec![0u8; length];
        bytes[0..8].copy_from_slice(b"DAF/SPK ");
        put_i32(&mut bytes, 8, 2);
        put_i32(&mut bytes, 12, 6);
        put_i32(&mut bytes, 76, 2);
        put_i32(&mut bytes, 80, 2);
        put_f64(&mut bytes, RECORD_BYTES + 16, summaries.len() as f64);
        for (index, (target, center, begin_word, end_word)) in summaries.iter().enumerate() {
            let summary = RECORD_BYTES + 24 + index * summary_size;
            put_f64(&mut bytes, summary, -1000.0);
            put_f64(&mut bytes, summary + 8, 1000.0);
            put_i32(&mut bytes, summary + 16, *target);
            put_i32(&mut bytes, summary + 20, *center);
            put_i32(&mut bytes, summary + 24, 1);
            put_i32(&mut bytes, summary + 28, 2);
            put_i32(&mut bytes, summary + 32, *begin_word);
            put_i32(&mut bytes, summary + 36, *end_word);
        }
        for (index, value) in data.iter().enumerate() {
            put_f64(&mut bytes, data_offset + index * 8, *value);
        }
        bytes
    }
    fn build_spk(data_type: i32, data: &[f64], start: f64, stop: f64) -> Vec<u8> {
        let data_offset = 3 * RECORD_BYTES;
        let begin_word = (data_offset / 8 + 1) as i32;
        let end_word = begin_word + data.len() as i32 - 1;
        let length = (data_offset + data.len() * 8).div_ceil(RECORD_BYTES) * RECORD_BYTES;
        let mut bytes = vec![0u8; length];
        bytes[0..8].copy_from_slice(b"DAF/SPK ");
        put_i32(&mut bytes, 8, 2);
        put_i32(&mut bytes, 12, 6);
        put_i32(&mut bytes, 76, 2);
        put_i32(&mut bytes, 80, 2);
        let summary = RECORD_BYTES;
        put_f64(&mut bytes, summary, 0.0);
        put_f64(&mut bytes, summary + 8, 0.0);
        put_f64(&mut bytes, summary + 16, 1.0);
        put_f64(&mut bytes, summary + 24, start);
        put_f64(&mut bytes, summary + 32, stop);
        put_i32(&mut bytes, summary + 40, 10);
        put_i32(&mut bytes, summary + 44, 0);
        put_i32(&mut bytes, summary + 48, 1);
        put_i32(&mut bytes, summary + 52, data_type);
        put_i32(&mut bytes, summary + 56, begin_word);
        put_i32(&mut bytes, summary + 60, end_word);
        for (index, value) in data.iter().enumerate() {
            put_f64(&mut bytes, data_offset + index * 8, *value);
        }
        bytes
    }

    fn build_cheb_spk(data_type: i32, records: &[f64], init: f64, intlen: f64, rsize: usize) -> Vec<u8> {
        let n = records.len() / rsize;
        let mut data = records.to_vec();
        data.extend([init, intlen, rsize as f64, n as f64]);
        build_spk(data_type, &data, init, init + intlen * n as f64)
    }

    fn build_daf(magic: &[u8], ni: usize, ints: &[i32], data: &[f64], start: f64, stop: f64) -> Vec<u8> {
        let data_offset = 3 * RECORD_BYTES;
        let begin_word = (data_offset / 8 + 1) as i32;
        let end_word = begin_word + data.len() as i32 - 1;
        let length = (data_offset + data.len() * 8).div_ceil(RECORD_BYTES) * RECORD_BYTES;
        let mut bytes = vec![0u8; length];
        bytes[0..8].copy_from_slice(magic);
        put_i32(&mut bytes, 8, 2);
        put_i32(&mut bytes, 12, ni as i32);
        put_i32(&mut bytes, 76, 2);
        put_i32(&mut bytes, 80, 2);
        let summary = RECORD_BYTES;
        put_f64(&mut bytes, summary, 0.0);
        put_f64(&mut bytes, summary + 8, 0.0);
        put_f64(&mut bytes, summary + 16, 1.0);
        put_f64(&mut bytes, summary + 24, start);
        put_f64(&mut bytes, summary + 32, stop);
        for (index, value) in ints.iter().enumerate() {
            put_i32(&mut bytes, summary + 40 + index * 4, *value);
        }
        put_i32(&mut bytes, summary + 40 + ints.len() * 4, begin_word);
        put_i32(&mut bytes, summary + 44 + ints.len() * 4, end_word);
        for (index, value) in data.iter().enumerate() {
            put_f64(&mut bytes, data_offset + index * 8, *value);
        }
        bytes
    }

    fn sample_ck_clock() -> Type1Clock {
        let text = b"KPL/SCLK\n\\begindata\nSCLK_DATA_TYPE_9=1\nSCLK01_TIME_SYSTEM_9=1\nSCLK01_N_FIELDS_9=1\n\
            SCLK01_MODULI_9=(100)\nSCLK01_OFFSETS_9=(0)\nSCLK01_OUTPUT_DELIM_9=2\nSCLK_PARTITION_START_9=(0)\n\
            SCLK_PARTITION_END_9=(64)\nSCLK01_COEFFICIENTS_9=(0 1024 0.25)\n\\begintext\n";
        Type1Clock::load(-9, ClockText { bytes: text, sha256: Sha256::digest(text).into() }, None).unwrap()
    }

    #[test]
    fn checked_ck_scale_errors_are_not_absent_samples() {
        let clock = sample_ck_clock();
        // The squared norm 4t² rounds to zero, is subnormal (2^-1024),
        // is exactly one or overflows. Only the unit case is accepted.
        for t in [f64::from_bits(1), 2_f64.powi(-513), 0.5, f64::MAX] {
            let mut bytes = build_daf(b"DAF/CK  ", 6, &[-901, 1, 1, 0], &[t, -t, t, -t, 4., 1.], 4., 4.);
            bytes[88..96].copy_from_slice(b"LTL-IEEE");
            let binding = CkBinding { spacecraft_id: -9, instrument: -901, frame: 1, ck_sha256: Sha256::digest(&bytes).into() };
            let result = clock.ck_snapshot(bytes, binding).unwrap().pointing(4., false);
            if t == 0.5 {
                // Stkcraft.GeoCalc.q_stress, reference to instrument.
                assert_eq!(result.unwrap().unwrap().reference_to_instrument, [[0., 0., 1.], [-1., 0., 0.], [0., -1., 0.]]);
            } else {
                assert!(matches!(result, Err(SpiceError::Malformed(_))));
            }
        }
    }

    #[test]
    fn verified_ck_snapshots_separate_gaps_rates_and_query_errors() {
        use std::sync::{Arc, Mutex};
        use stkcraft_trace::{Sink, Value};
        #[derive(Default)]
        struct Capture(Mutex<Vec<Value>>);
        impl Sink for Capture {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _: &'static str, fields: Value) {
                self.0.lock().unwrap().push(fields);
            }
        }
        let capture = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(capture.clone());
        let clock = sample_ck_clock();
        let native = |av, data: &[f64], end| {
            let mut image = build_daf(b"DAF/CK  ", 6, &[-901, 1, 1, av], data, 4., end);
            image[88..96].copy_from_slice(b"LTL-IEEE");
            image
        };
        let bind = |bytes: &[u8]| CkBinding { spacecraft_id: -9, instrument: -901, frame: 1, ck_sha256: Sha256::digest(bytes).into() };
        // Synthetic discrete samples at two times, with a gap inside the descriptor.
        let bytes = native(0, &[1., 0., 0., 0., 0., 1., 0., 0., 4., 8., 2.], 8.);
        let binding = bind(&bytes);
        let image = clock.ck_snapshot(bytes.clone(), binding).unwrap();
        assert_eq!(image.descriptors()[0].et_tdb_s, [1025., 1026.]);
        let first = image.pointing(4., false).unwrap().unwrap();
        assert_eq!((first.binding, first.clock), (binding, clock.source()));
        assert_eq!(first.et_tdb_s, 1025.);
        assert_eq!(first.reference_to_instrument, [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
        assert_eq!(first.angular_velocity_rad_s, None);
        assert!(image.pointing(4., true).unwrap().is_none());
        assert!(image.pointing(4_f64.next_up(), false).unwrap().is_none());
        assert!(image.pointing(6., false).unwrap().is_none());
        assert!(image.pointing(f64::NAN, false).is_err());
        assert!(image.pointing(65., false).is_err());
        for other in [
            CkBinding { ck_sha256: [0; 32], ..binding },
            CkBinding { spacecraft_id: -10, ..binding },
            CkBinding { instrument: -902, ..binding },
            CkBinding { frame: 2, ..binding },
        ] {
            assert!(clock.ck_snapshot(bytes.clone(), other).is_err());
        }
        let bad = native(0, &[1., 0., 0., 0., 4., 1.], 65.);
        assert!(clock.ck_snapshot(bad.clone(), bind(&bad)).is_err());
        let bad = native(0, &[1., 0., 0., 0., 4., f64::MAX], 4.);
        let corrupted = clock.ck_snapshot(bad.clone(), bind(&bad)).unwrap();
        assert!(matches!(corrupted.pointing(4., false), Err(SpiceError::Malformed(_))));
        let av = native(1, &[1., 0., 0., 0., 0.5, -0.25, 0., 4., 1.], 4.);
        let rates = clock.ck_snapshot(av.clone(), bind(&av)).unwrap();
        let hit = rates.pointing(4., true).unwrap().unwrap();
        assert_eq!(hit.angular_velocity_rad_s, Some([0.5, -0.25, 0.]));
        assert_eq!(rates.pointing(4., false).unwrap().unwrap().angular_velocity_rad_s, None);
        // Add a later descriptor for the same instrument in a different frame.
        let mut mixed = bytes;
        put_f64(&mut mixed, RECORD_BYTES + 16, 2.);
        mixed.copy_within(RECORD_BYTES + 24..RECORD_BYTES + 64, RECORD_BYTES + 64);
        put_i32(&mut mixed, RECORD_BYTES + 84, 2);
        let selected = clock.ck_snapshot(mixed.clone(), bind(&mixed)).unwrap();
        assert!(matches!(selected.pointing(4., false), Err(SpiceError::Unsupported(_))));
        drop(guard);
        let records = capture.0.lock().unwrap();
        for name in ["ephem::Type1Clock::ck_snapshot", "ephem::Type1Clock::descriptor_time", "ephem::CkSnapshot::pointing"] {
            for failed in [false, true] {
                assert!(records.iter().any(|r| r["function"] == name && r["error"] == failed), "{name} error={failed}");
            }
        }
        assert!(records.iter().any(|r| r["function"] == "ephem::CkSnapshot::descriptors" && r["output"]["segments"] == 1));
        assert!(records.iter().any(|r| r["function"] == "ephem::CkSnapshot::pointing"
            && r["input"]["frame"] == 1
            && r["output"]["pointing"]["et_tdb_j2000_s"] == 1025.
            && r["output"]["pointing"]["angular_velocity_rad_s"][1] == -0.25));
        assert!(records.iter().any(|r| r["function"] == "ephem::CkSnapshot::pointing" && r["output"]["found"] == false && r["error"] == false));
    }

    #[test]
    fn ck_snapshot_limit_does_not_shrink_verified_file_access() {
        use std::io::Write;
        let clock = sample_ck_clock();
        let mut bytes = build_daf(b"DAF/CK  ", 6, &[-901, 1, 1, 0], &[1., 0., 0., 0., 4., 1.], 4., 4.);
        bytes[88..96].copy_from_slice(b"LTL-IEEE");
        bytes.resize(MAX_BINARY_KERNEL_MEMORY_BYTES as usize + RECORD_BYTES, 0);
        let binding = CkBinding { spacecraft_id: -9, instrument: -901, frame: 1, ck_sha256: Sha256::digest(&bytes).into() };
        let path = std::env::temp_dir().join(format!("stkcraft-ck-stream-{}.bc", std::process::id()));
        let mut f = File::options().create_new(true).read(true).write(true).open(&path).unwrap();
        f.write_all(&bytes).unwrap();
        assert!(matches!(clock.ck_snapshot(bytes, binding), Err(SpiceError::Unsupported(_))));
        let result = clock.ck_descriptor_times(f, binding);
        std::fs::remove_file(path).unwrap();
        let records = result.unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].et_tdb_s, [1025., 1025.]);
    }

    #[test]
    fn native_ck_descriptor_times_keep_ticks_separate_from_fixture_et() {
        use std::io::Write;
        let clock = sample_ck_clock();
        let path = std::env::temp_dir().join(format!("stkcraft-ck-descriptor-{}.bc", std::process::id()));
        let read = |start, stop, flag| {
            let mut bytes = build_daf(b"DAF/CK  ", 6, &[-901, 1, 3, flag], &[0.0], start, stop);
            bytes[88..96].copy_from_slice(b"LTL-IEEE");
            assert!(matches!(Ck::parse(bytes.clone()), Err(SpiceError::Unsupported(_))));
            let binding = CkBinding { spacecraft_id: -9, instrument: -901, frame: 1, ck_sha256: Sha256::digest(&bytes).into() };
            let mut file = File::options().read(true).write(true).create_new(true).open(&path).unwrap();
            file.write_all(&bytes).unwrap();
            let result = clock.ck_descriptor_times(file, binding);
            std::fs::remove_file(&path).unwrap();
            result
        };
        let records = read(4., 64., 1).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].et_tdb_s, [1025., 1040.]);
        assert_eq!(records[0].encoded_ticks, [4., 64.]);
        assert!(records[0].has_rates);
        assert!(!read(4., 4., 0).unwrap()[0].has_rates);
        assert!(read(4., 65., 0).is_err());
        assert!(read(4., 3., 1).is_err());
        assert!(read(-1., 3., 1).is_err());
        assert!(read(0., 3., 2).is_err());
    }

    #[test]
    fn binary_pck_rotation_uses_raw_angles_and_closed_verified_records() {
        let data = [-1., 1., 0., 0., 0., 0., 0., 0.5, 1., 1., 0., 0., 0., 0., 2., 1., -2., 2., 8., 2.];
        let mut bytes = build_daf(b"DAF/PCK ", 5, &[31008, 1, 2], &data, -2., 2.);
        bytes[88..96].copy_from_slice(b"LTL-IEEE");
        assert!(BinaryPck::parse_legacy_fixed_degrees(bytes.clone()).is_err());
        let pck = BinaryPck::parse(bytes.clone()).unwrap();
        for (et, spin, rate) in [(-2., -0.5, 0.5), (-1., 0., 0.5), (0., 1., 1.), (2., 3., 1.)] {
            let state = pck.orientation_at(31008, 1, et).unwrap();
            assert_eq!(state.euler_angles_rad, [0., 0., spin]);
            assert_eq!(state.euler_rates_rad_s, [0., 0., rate]);
            let [w, x, y, z] = state.quaternion;
            assert!(w >= 0. && x.abs() < 1e-14 && y.abs() < 1e-14);
            assert!((w - (spin * 0.5).cos()).abs() < 1e-14 && (z - (spin * 0.5).sin()).abs() < 1e-14);
        }
        assert!(matches!(pck.orientation_at(31008, 1, 2.0_f64.next_up()), Err(SpiceError::OutOfRange)));
        assert!(pck.orientation_at(31008, 1, f64::NAN).is_err());
        assert!(pck.orientation_at(301, 1, 0.).is_err());

        let dir = std::env::temp_dir().join(format!("stkcraft-pck-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("pck.bpc");
        let hash = format!("{:x}", Sha256::digest(&bytes));
        assert!(BinaryPck::from_path(&path).is_err());
        std::fs::write(&path, &bytes).unwrap();
        let snapshot = BinaryPck::from_path(&path).unwrap();
        assert!(BinaryPck::from_verified_file(File::open(&path).unwrap(), &"0".repeat(64)).is_err());
        let checked = BinaryPck::from_verified_file(File::open(&path).unwrap(), &hash).unwrap();
        let last = pck.orientation_at(31008, 1, 2.).unwrap();
        assert_eq!(checked.orientation_at(31008, 1, 2.).unwrap(), last);
        bytes[0] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(checked.orientation_at(31008, 1, 2.), Err(SpiceError::Integrity(_))));
        assert_eq!(snapshot.orientation_at(31008, 1, 2.).unwrap(), last);
        drop(checked);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn pck_higher_priority_class_rejects_a_mismatched_base_instead_of_falling_back() {
        let data = [0., 1., 0., 0., 0., -1., 2., 5., 1.];
        let mut bytes = build_daf(b"DAF/PCK ", 5, &[42, 1, 2], &data, -1., 1.);
        let desc = RECORD_BYTES + 24;
        bytes.copy_within(desc..desc + 40, desc + 40);
        put_f64(&mut bytes, RECORD_BYTES + 16, 2.);
        put_f64(&mut bytes, desc + 40, 0.);
        put_i32(&mut bytes, desc + 40 + 20, 17);
        let pck = BinaryPck::parse(bytes).unwrap();
        assert!(pck.orientation_at(42, 1, -0.5).is_ok());
        assert!(matches!(pck.orientation_at(42, 1, 0.), Err(SpiceError::Unsupported(_))));
        assert_eq!(pck.orientation_at(42, 17, 0.).unwrap().quaternion, [1., 0., 0., 0.]);
    }

    #[test]
    fn binary_pck_type2_quaternion() {
        let data = [0.0, 1000.0, 10.0, 20.0, 30.0, 0.0, 2000.0, 5.0, 1.0];
        let start = -2000.0;
        let stop = 2000.0;
        let bytes = build_daf(b"DAF/PCK ", 5, &[31008, 1, 2], &data, start, stop);
        let pck = BinaryPck::parse(bytes.clone()).unwrap();
        let state = pck.orientation_at(31008, 1, 0.0).unwrap();
        assert_eq!(state.frame, 1);
        assert_eq!(state.euler_angles_rad, [10., 20., 30.]);
        let legacy = BinaryPck::parse_legacy_fixed_degrees(bytes).unwrap();
        assert_eq!(legacy.orientation_at(31008, 1, 0.).unwrap().euler_angles_rad[0], 10.0_f64.to_radians());
        let norm = state.quaternion.iter().map(|value| value * value).sum::<f64>().sqrt();
        assert!((norm - 1.0).abs() < 1e-12);
        assert!(pck.orientation_at(31008, 1, 10_000.0).is_err());
    }

    #[test]
    fn binary_pck_type3_angles_and_rates() {
        let mut data = vec![0.0, 1000.0];
        data.extend([10.0, 0.0]);
        data.extend([20.0, 0.0]);
        data.extend([30.0, 0.0]);
        data.extend([1.0, 0.0]);
        data.extend([2.0, 0.0]);
        data.extend([3.0, 0.0]);
        data.extend([-1000.0, 2000.0, 14.0, 1.0]);
        let bytes = build_daf(b"DAF/PCK ", 5, &[31008, 1, 3], &data, -2000.0, 2000.0);
        let native = BinaryPck::parse(bytes.clone()).unwrap();
        assert!(matches!(native.orientation_at(31008, 1, 0.), Err(SpiceError::Unsupported(_))));
        let pck = BinaryPck::parse_legacy_fixed_degrees(bytes).unwrap();
        let state = pck.orientation_at(31008, 1, 0.0).unwrap();
        assert!((state.euler_angles_rad[0] - 10.0_f64.to_radians()).abs() < 1e-12);
        assert!((state.euler_rates_rad_s[0] - 1.0_f64.to_radians()).abs() < 1e-12);
        assert!((state.euler_rates_rad_s[2] - 3.0_f64.to_radians()).abs() < 1e-12);
        assert!(pck.orientation_at(31008, 1, 10_000.0).is_err());
    }

    #[test]
    fn binary_pck_rejects_corrupt() {
        let data = [0.0, 1000.0, 10.0, 20.0, 30.0, 0.0, 2000.0, 5.0, 1.0];
        let mut bytes = build_daf(b"DAF/PCK ", 5, &[31008, 1, 2], &data, -2000.0, 2000.0);
        bytes[0] = b'X';
        assert!(BinaryPck::parse(bytes).is_err());
    }

    #[test]
    fn legacy_type3_uses_short_arc_and_preserves_stationary_rotations() {
        // Compare the rotated X axis with a constant Z rotation, independently of quaternion sign.
        for end in [[1., 0., 0., 0.], [-1., 0., 0., 0.], [1., 0., 0., 1.], [-1., 0., 0., -1.]] {
            let data = [4., 1., 0., 0., 0., 8., end[0], end[1], end[2], end[3]];
            let ck = Ck::parse(build_daf(b"DAF/CK  ", 5, &[5, 1, 3], &data, 4., 8.)).unwrap();
            for et in [4., 5., 6., 7., 8.] {
                let state = ck.quaternion_at(5, 1, et).unwrap();
                let [w, x, y, z] = state.quaternion;
                let angle = if end[3] == 0. { 0. } else { (et - 4.) * std::f64::consts::FRAC_PI_8 };
                assert_eq!([x, y], [0., 0.]);
                assert!((w * w - z * z - angle.cos()).abs() <= 16. * f64::EPSILON);
                assert!((2. * w * z - angle.sin()).abs() <= 16. * f64::EPSILON);
                assert!(state.angular_velocity_rad_s.is_none());
                if et == 8. {
                    assert_eq!(w.signum(), end[0].signum());
                }
            }
        }
    }

    #[test]
    fn legacy_type3_rejects_disordered_records_even_after_the_query() {
        for time in [4., 3., f64::NAN, f64::INFINITY] {
            let data = [4., 1., 0., 0., 0., time, 0., 0., 0., 1., 8., 0., 0., 1., 0.];
            let ck = Ck::parse(build_daf(b"DAF/CK  ", 5, &[5, 1, 3], &data, 4., 8.)).unwrap();
            assert!(ck.quaternion_at(5, 1, 4.).is_err());
        }
        let data = [-f64::MAX, 1., 0., 0., 0., f64::MAX, 0., 0., 0., 1.];
        let ck = Ck::parse(build_daf(b"DAF/CK  ", 5, &[5, 1, 3], &data, -f64::MAX, f64::MAX)).unwrap();
        assert!(ck.quaternion_at(5, 1, 0.).is_err());
    }

    #[test]
    fn binary_ck_type2_and_type3() {
        let mut type2 = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.1, 1.0, 0.0, 10.0];
        type2.truncate(10);
        let bytes = build_daf(b"DAF/CK  ", 5, &[5, 1, 2], &type2, 0.0, 10.0);
        let ck = Ck::parse(bytes).unwrap();
        let state = ck.quaternion_at(5, 1, 5.0).unwrap();
        assert_eq!(state.frame, 1);
        assert!((state.angular_velocity_rad_s.unwrap()[2] - 0.1).abs() < 1e-12);

        let type3 = [0.0, 0.0, 0.0, 0.0, 1.0, 10.0, 0.0, 0.0, 1.0, 0.0];
        let bytes = build_daf(b"DAF/CK  ", 5, &[5, 1, 3], &type3, 0.0, 10.0);
        let ck = Ck::parse(bytes).unwrap();
        let state = ck.quaternion_at(5, 1, 5.0).unwrap();
        assert!(state.angular_velocity_rad_s.is_none());
        assert!((state.quaternion[2].abs() - 0.5_f64.sqrt()).abs() < 1e-9);
        assert!(ck.quaternion_at(5, 1, 20.0).is_err());
    }

    #[test]
    #[ignore = "requires external NAIF moon_pa_de440_200625.bpc"]
    fn local_moon_bpc_smoke() {
        let (path, expected) = naif_test_data::required("moon_pa_de440_200625.bpc");
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected);
        let pck = BinaryPck::parse(bytes).unwrap();
        assert!(!pck.segments().is_empty());
        for segment in pck.segments() {
            let middle = 0.5 * (segment.start_et + segment.stop_et);
            let state = pck.orientation_at(segment.body, segment.frame, middle).unwrap();
            let norm = state.quaternion.iter().map(|value| value * value).sum::<f64>().sqrt();
            assert!((norm - 1.0).abs() < 1e-9);
            assert_eq!(state.frame, segment.frame);
        }
    }

    #[test]
    fn chebyshev_coverage_uses_closed_et_endpoints_before_normalization() {
        let exterior = f64::from_bits(1.1_f64.to_bits() + 1);
        for sign in [-1., 1.] {
            let mut record = vec![sign, 0.1, 0., 1., 0., 0., 0., 0.];
            for kind in [2, 3] {
                if kind == 3 {
                    record.extend([0., 2., 0., 0., 0., 0.]);
                }
                // Widen the directory and segment to test the record's own bounds.
                let mut spk = Spk::parse(build_cheb_spk(kind, &record, sign - 0.2, 0.4, record.len())).unwrap();
                spk.frame1_axes = Frame::Icrf;
                let state = spk.state_at(10, 0, sign * 1.1).unwrap();
                let expected = sign * f64::from_bits(0x3ff0_0000_0000_0004);
                assert_eq!(state.position_km.x, expected);
                assert_eq!(state.velocity_km_s.x, if kind == 2 { 10. } else { 2. * expected });
                assert!(matches!(spk.state_at(10, 0, sign * exterior), Err(SpiceError::OutOfRange)));
            }
        }
    }

    #[test]
    fn spk_record_selection_preserves_directory_and_descriptor_endpoints() {
        let directory_stop = 3.0_f64 * 0.2;
        let descriptor_stop = f64::from_bits(directory_stop.to_bits() + 1);
        let exterior = f64::from_bits(descriptor_stop.to_bits() + 1);
        for kind in [2, 3] {
            let mut data = vec![];
            for mid in [0.1, 0.3, 0.5] {
                data.extend([mid, 0.1, 0., 1., 0., 0., 0., 0.]);
                if kind == 3 {
                    data.extend([0., 2., 0., 0., 0., 0.]);
                }
            }
            data.extend([0., 0.2, (data.len() / 3) as f64, 3.]);
            let mut spk = Spk::parse(build_spk(kind, &data, 0., descriptor_stop)).unwrap();
            spk.frame1_axes = Frame::Icrf;
            for et in [directory_stop, descriptor_stop] {
                let state = spk.state_at(10, 0, et).unwrap();
                let expected = (et - 0.5) / 0.1;
                assert_eq!(state.position_km.x.to_bits(), expected.to_bits());
                assert_eq!(state.velocity_km_s.x, if kind == 2 { 10. } else { 2. * expected });
            }
            assert!(spk.state_at(10, 0, exterior).is_err());
        }
    }

    #[test]
    fn type2_velocity_is_the_derivative_of_position_at_record_boundaries() {
        // x = 10 + 2*T1 + 3*T2, y = -5 + 4*T1, z = 7 - 6*T2.
        // tau = et/10; dT2/dtau = 4*tau, and dtau/det = 1/10.
        let record = [0.0, 10.0, 10.0, 2.0, 3.0, -5.0, 4.0, 0.0, 7.0, 0.0, -6.0];
        let spk = Spk::parse(build_cheb_spk(2, &record, -10.0, 20.0, record.len())).unwrap();
        for et in [-10.0_f64, 0.0, 10.0] {
            let tau = et / 10.0;
            let velocity = Vec3::new((2.0 + 12.0 * tau) / 10.0, 0.4, -24.0 * tau / 10.0);
            let expected = stkcraft_frames::transform(Frame::J2000, Frame::Icrf, velocity, stkcraft_time::Epoch::default(), &Eop::default()).unwrap();
            let state = spk.state_at(10, 0, et).unwrap();
            assert!((state.velocity_km_s - expected).norm() < 1e-10, "et {et}: {:?}", state.velocity_km_s);
        }
    }

    #[test]
    #[ignore = "requires external NAIF de440s.bsp and sat441.bsp"]
    fn local_type2_velocity_matches_independent_position_difference() {
        for name in ["de440s.bsp", "sat441.bsp"] {
            let spk = local_spk(name);
            let mut tested = 0;
            for (index, segment) in spk.segments().iter().enumerate() {
                if segment.data_type != 2 || segment.stop_et - segment.start_et < 10.0 {
                    continue;
                }
                let et = (segment.start_et + segment.stop_et) * 0.5;
                let state = spk.segment_state(index, et).unwrap();
                let before = spk.segment_state(index, et - 0.5).unwrap().position_km;
                let after = spk.segment_state(index, et + 0.5).unwrap().position_km;
                let numerical = after - before;
                assert!((state.velocity_km_s - numerical).norm() < 1e-3, "{name} segment {index}");
                tested += 1;
                if tested == 5 {
                    break;
                }
            }
            assert!(tested > 0, "{name} has no testable type 2 segments");
        }
    }

    #[test]
    fn bounded_records_reject_untrusted_directory_sizes_and_extrapolation() {
        for size in [f64::MAX, 5.5, 24_581.0] {
            let data = [0., 1., 1., 2., 3., -1., 2., size, 1.];
            let spk = Spk::parse(build_spk(2, &data, -1., 1.)).unwrap();
            assert!(matches!(spk.state_at(10, 0, 0.), Err(SpiceError::Malformed(_))));
            let pck = BinaryPck::parse(build_daf(b"DAF/PCK ", 5, &[31008, 1, 2], &data, -1., 1.)).unwrap();
            assert!(matches!(pck.orientation_at(31008, 1, 0.), Err(SpiceError::Malformed(_))));
        }
        // A contradictory directory interval cannot extend a shorter record.
        let just_outside = f64::from_bits(1.0_f64.to_bits() + 1);
        let spk = Spk::parse(build_cheb_spk(2, &[0., 1., 1., 2., 3.], -1., 3., 5)).unwrap();
        assert!(spk.state_at(10, 0, 1.).is_ok());
        assert!(matches!(spk.state_at(10, 0, just_outside), Err(SpiceError::OutOfRange)));
    }

    #[test]
    fn single_edge_retains_provider_signed_zero() {
        let times = [-1., -0.875, -0.55, -0.25];
        let states: Vec<_> = times.iter().map(|t| [0., 0., 0., 2. + 2. * t, 0., 0.]).collect();
        let mut spk = state_spk(9, &times, &states, 3.);
        spk.frame1_axes = Frame::Icrf;
        let direct = spk.state_at(10, 0, -1.).unwrap();
        assert_eq!(direct.velocity_km_s.x.to_bits(), (-0.0_f64).to_bits());
        let graph = spk.state_between(10, 0, -1.).unwrap();
        assert_eq!(graph.velocity_km_s.x.to_bits(), direct.velocity_km_s.x.to_bits());
    }

    #[test]
    fn type13_single_node_tangent_uses_the_nearest_covered_sample() {
        // Type 13 stores (degree-1)/2. A zero control means degree one.
        let epochs = [0., 4.];
        let states = [[1., 0., 0., 2., 0., 0.], [10., 0., 0., 3., 0., 0.]];
        let spk = state_spk(13, &epochs, &states, 0.);
        // At the midpoint the later sample supplies 10 + 3*(2-4).
        for (t, x, v) in [(0., 1., 2.), (1., 3., 2.), (2., 4., 3.), (3., 7., 3.), (4., 10., 3.)] {
            assert_state(&spk, t, [x, 0., 0., v, 0., 0.], 0.);
        }
        assert!(spk.state_at(10, 0, 4.1).is_err());
        let trimmed = Spk::parse(build_spk(13, &naif_state_segment(&epochs, &states, 0.), 1., 3.)).unwrap();
        assert!(trimmed.state_at(10, 0, 0.5).is_err());
        assert_state(&trimmed, 3., [7., 0., 0., 3., 0., 0.], 0.);
    }

    #[test]
    fn sampled_records_use_the_native_later_midpoint_window() {
        let epochs = [0., 1., 2., 3.];
        let states = [[0.; 6], [0.; 6], [0.; 6], [32.; 6]];
        // Earlier window returns zero. The last basis polynomial on [1,2,3]
        // is L=(t-1)(t-2)/2. L(1.5)=-1/8 and its derivative vanishes there.
        assert_state(&state_spk(9, &epochs, &states, 2.), 1.5, [-4.; 6], 0.);
        // The Hermite combination is 32*(1-2*(t-3))*L².
        assert_state(&state_spk(13, &epochs, &states, 2.), 1.5, [2., 2., 2., -1., -1., -1.], 0.);
    }

    #[test]
    fn type2_chebyshev_query() {
        let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
        let spk = Spk::parse(build_cheb_spk(2, &records, -1000.0, 2000.0, 11)).unwrap();
        let state = spk.state_at(10, 0, 0.0).unwrap();
        assert_eq!(state.position_km, j2000_to_icrf(Vec3::new(1.0, 4.0, 7.0)));
        assert!(spk.state_at(10, 0, 2000.0).is_err());
        assert!(spk.state_at(99, 0, 0.0).is_err());
    }

    #[test]
    fn spk_graph_composes_direct_reverse_and_multi_hop_states() {
        let spk = Spk::parse(build_spk_graph(&[(399, 301, 1000.0, 0.0, 0.0), (301, 0, 500.0, 0.0, 0.0)])).unwrap();
        assert_eq!(spk.segments().len(), 2);
        let direct = spk.state_between(399, 301, 0.0).unwrap();
        let handle = |value: f64| {
            stkcraft_frames::transform(Frame::J2000, Frame::Icrf, Vec3::new(value, 0.0, 0.0), stkcraft_time::Epoch::default(), &Eop::default())
                .unwrap()
        };
        assert!((direct.position_km - handle(1000.0)).norm() < 1e-9);
        let reverse = spk.state_between(301, 399, 0.0).unwrap();
        assert!((reverse.position_km - handle(-1000.0)).norm() < 1e-9);
        let composed = spk.state_between(399, 0, 0.0).unwrap();
        assert!((composed.position_km - handle(1500.0)).norm() < 1e-9);
        assert!(matches!(spk.state_between(999, 0, 0.0), Err(SpiceError::NoSegment { .. })));

        let chain = Spk::parse(build_spk_graph(&[
            (1, 2, 1.0, 0.0, 0.0),
            (2, 3, 1.0, 0.0, 0.0),
            (3, 4, 1.0, 0.0, 0.0),
            (4, 5, 1.0, 0.0, 0.0),
            (5, 6, 1.0, 0.0, 0.0),
            (6, 7, 1.0, 0.0, 0.0),
            (7, 8, 1.0, 0.0, 0.0),
            (8, 9, 1.0, 0.0, 0.0),
        ]))
        .unwrap();
        assert!((chain.state_between(1, 9, 0.0).unwrap().position_km.norm() - 8.0).abs() < 1e-9);
        let too_deep = Spk::parse(build_spk_graph(&[
            (1, 2, 1.0, 0.0, 0.0),
            (2, 3, 1.0, 0.0, 0.0),
            (3, 4, 1.0, 0.0, 0.0),
            (4, 5, 1.0, 0.0, 0.0),
            (5, 6, 1.0, 0.0, 0.0),
            (6, 7, 1.0, 0.0, 0.0),
            (7, 8, 1.0, 0.0, 0.0),
            (8, 9, 1.0, 0.0, 0.0),
            (9, 10, 1.0, 0.0, 0.0),
        ]))
        .unwrap();
        assert!(matches!(too_deep.state_between(1, 10, 0.0), Err(SpiceError::NoSegment { .. })));
    }

    #[test]
    fn spk_body_state_uses_ssb_and_tdb_epoch() {
        let spk = Spk::parse(build_spk_graph(&[(399, 0, 1.0, 2.0, 3.0)])).unwrap();
        let tai = stkcraft_time::epoch_from_tdb_seconds_since_j2000(0.0).unwrap();
        let state = spk_body_state(&spk, BodyId::Earth, Origin::Ssb, tai).unwrap();
        assert_eq!(state.origin, Origin::Ssb);
        let expected = stkcraft_frames::transform(Frame::J2000, Frame::Icrf, Vec3::new(1.0, 2.0, 3.0), tai, &Eop::default()).unwrap();
        assert!((state.position_icrf_km - expected).norm() < 1e-9);
        assert_eq!(state.body, BodyId::Earth);
        assert!((state.attitude_icrf_to_body.norm() - 1.0).abs() < 1e-12);
        assert!(spk_body_state(&spk, BodyId::Earth, Origin::Geocentric, tai).is_err());
        let unsupported = Spk::parse(build_spk_graph(&[(401, 0, 1., 2., 3.)])).unwrap();
        assert!(matches!(
            spk_body_state(&unsupported, BodyId::Phobos, Origin::Ssb, tai),
            Err(SpiceError::Unsupported("body-fixed attitude is unavailable for this body"))
        ));
    }

    #[test]
    fn tai_body_state_converts_spk_velocity_once_and_et_api_stays_unchanged() {
        let records = [0.0, 100_000.0, 0.0, 1_000_000.0, 0.0, -2_000_000.0, 0.0, 500_000.0];
        let mut bytes = build_cheb_spk(2, &records, -100_000.0, 200_000.0, records.len());
        put_i32(&mut bytes, RECORD_BYTES + 40, 399);
        let spk = Spk::parse(bytes).unwrap();
        let kernels = [&spk];
        let set = SpkSet::new(&kernels);
        let tai = Epoch::default();
        let raw = set.state_between(399, 0, et_from_tai(tai).unwrap()).unwrap();
        let expected = j2000_to_icrf(Vec3::new(10.0, -20.0, 5.0));
        assert!((raw.velocity_km_s - expected).norm() < 1e-12);
        let body = set.body_state(BodyId::Earth, Origin::Ssb, tai).unwrap();
        assert!((body.position_icrf_km - raw.position_km).norm() < 1e-12);
        assert!((body.velocity_icrf_km_s - expected.scale(1.000_000_000_329_463)).norm() < 1e-12);
        assert!((body.velocity_icrf_km_s - raw.velocity_km_s).norm() > 1e-9);
    }

    #[test]
    fn j2000_utc_noon_has_the_correct_ephemeris_time_offset() {
        // At UTC noon, TAI-UTC=32 s and TT-TAI=32.184 s; TDB-TT is under 2 ms.
        let et = et_from_tai(Epoch::from_tai_nanoseconds(43_200_000_000_000)).unwrap();
        assert!((et - 64.184).abs() < 0.002, "ET at UTC noon: {et}");
    }

    #[test]
    #[ignore = "requires local kernels/naif/de440s.bsp"]
    fn local_de440s_ssb_body_state_smoke() {
        let spk = local_spk("de440s.bsp");
        let state = spk_body_state(spk, BodyId::Earth, Origin::Ssb, Epoch::from_tai_nanoseconds(800_000_000_000_000_000)).unwrap();
        let au = state.position_icrf_km.norm() / 149_597_870.7;
        assert!((0.97..1.03).contains(&au), "Earth-SSB distance = {au} AU");
        assert!(state.velocity_icrf_km_s.norm().is_finite());
    }
    #[test]
    fn spk_set_composes_across_kernels_and_enforces_depth() {
        let a = Spk::parse(build_spk_graph(&[(399, 301, 1000.0, 0.0, 0.0)])).unwrap();
        let b = Spk::parse(build_spk_graph(&[(301, 0, 500.0, 0.0, 0.0)])).unwrap();
        let kernels = [&a, &b];
        let set = SpkSet::new(&kernels);
        let handle = |value: f64| {
            stkcraft_frames::transform(Frame::J2000, Frame::Icrf, Vec3::new(value, 0.0, 0.0), stkcraft_time::Epoch::default(), &Eop::default())
                .unwrap()
        };
        assert!((set.state_between(399, 301, 0.0).unwrap().position_km - handle(1000.0)).norm() < 1e-9);
        assert!((set.state_between(399, 0, 0.0).unwrap().position_km - handle(1500.0)).norm() < 1e-9);
        assert!((set.state_between(0, 399, 0.0).unwrap().position_km - handle(-1500.0)).norm() < 1e-9);
        assert!(matches!(set.state_between(999, 0, 0.0), Err(SpiceError::NoSegment { .. })));
        assert!(matches!(a.state_between(399, 0, 0.0), Err(SpiceError::NoSegment { .. })));
        assert!(set.body_state(BodyId::Earth, Origin::Geocentric, Epoch::from_tai_nanoseconds(800_000_000_000_000_000)).is_err());

        let left =
            Spk::parse(build_spk_graph(&[(1, 2, 1.0, 0.0, 0.0), (2, 3, 1.0, 0.0, 0.0), (3, 4, 1.0, 0.0, 0.0), (4, 5, 1.0, 0.0, 0.0)])).unwrap();
        let right =
            Spk::parse(build_spk_graph(&[(5, 6, 1.0, 0.0, 0.0), (6, 7, 1.0, 0.0, 0.0), (7, 8, 1.0, 0.0, 0.0), (8, 9, 1.0, 0.0, 0.0)])).unwrap();
        let depth_ok = [&left, &right];
        assert!((SpkSet::new(&depth_ok).state_between(1, 9, 0.0).unwrap().position_km.norm() - 8.0).abs() < 1e-9);
        let deeper = Spk::parse(build_spk_graph(&[(9, 10, 1.0, 0.0, 0.0)])).unwrap();
        let depth_too_deep = [&left, &right, &deeper];
        assert!(matches!(SpkSet::new(&depth_too_deep).state_between(1, 10, 0.0), Err(SpiceError::NoSegment { .. })));
    }

    #[test]
    fn spk_states_respect_later_segment_and_kernel_priority() {
        // NAIF SPK Required Reading, Data Precedence and Segment Order and Priority.
        let first = Spk::parse(build_spk_graph(&[(42, 0, 10.0, 0.0, 0.0), (42, 0, 20.0, 0.0, 0.0)])).unwrap();
        let expected = j2000_to_icrf(Vec3::new(20.0, 0.0, 0.0));
        assert!((first.state_at(42, 0, 0.0).unwrap().position_km - expected).norm() < 1e-9);
        let later = Spk::parse(build_spk_graph(&[(42, 3, 30.0, 0.0, 0.0), (3, 0, 40.0, 0.0, 0.0)])).unwrap();
        let set = [&first, &later];
        let expected = j2000_to_icrf(Vec3::new(70.0, 0.0, 0.0));
        assert!((SpkSet::new(&set).state_between(42, 0, 0.0).unwrap().position_km - expected).norm() < 1e-9);
        let shadow = Spk::parse(build_spk_graph(&[(42, 0, 10.0, 0.0, 0.0), (42, 3, 30.0, 0.0, 0.0)])).unwrap();
        assert!(matches!(shadow.state_at(42, 0, 0.0), Err(SpiceError::NoSegment { .. })));
        assert!(matches!(shadow.state_between(42, 0, 0.0), Err(SpiceError::NoSegment { .. })));
        let mut limited_bytes = build_spk_graph(&[(42, 0, 10.0, 0.0, 0.0), (42, 0, 20.0, 0.0, 0.0)]);
        put_f64(&mut limited_bytes, RECORD_BYTES + 24 + 40, 100.0);
        let limited = Spk::parse(limited_bytes).unwrap();
        assert!((limited.state_at(42, 0, 0.0).unwrap().position_km - j2000_to_icrf(Vec3::new(10.0, 0.0, 0.0))).norm() < 1e-9);
    }

    #[test]
    #[ignore = "requires local kernels/naif/de440s.bsp and kernels/naif/jup365.bsp"]
    fn local_de440s_and_jup365_cross_kernel_smoke() {
        let earth = local_spk("de440s.bsp");
        let jupiter = local_spk("jup365.bsp");
        // Both files contain 5 relative to 0. Give DE440s priority for that
        // edge so a query for the planet must traverse both kernels.
        let kernels = [jupiter, earth];
        let set = SpkSet::new(&kernels);
        let tai = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let earth_ssb = set.body_state(BodyId::Earth, Origin::Ssb, tai).unwrap();
        let au = earth_ssb.position_icrf_km.norm() / 149_597_870.7;
        assert!((0.97..1.03).contains(&au), "Earth-SSB distance = {au} AU");
        let et = stkcraft_time::tdb_seconds_since_j2000(tai);
        assert!(SpkSet::new(&[earth]).state_between(599, 0, et).is_err());
        let (jupiter_ssb, sources) = set.state_between_with_sources(599, 0, et).unwrap();
        assert_eq!(sources, [1, 0]);
        let barycenter = earth.state_at(5, 0, et).unwrap();
        let planet = jupiter.state_at(599, 5, et).unwrap();
        assert_eq!(jupiter_ssb.position_km, barycenter.position_km + planet.position_km);
        assert_eq!(jupiter_ssb.velocity_km_s, barycenter.velocity_km_s + planet.velocity_km_s);
        assert_ne!(jupiter_ssb.position_km, barycenter.position_km);
        assert!(jupiter_ssb.position_km.norm() > 3.0 * 149_597_870.7);
    }
    // Arithmetic rejection only. These hostile coefficients are not orbit references.
    #[test]
    fn spk_nonfinite_segment_is_rejected_before_publication() {
        for axis in 0..6 {
            let mut record = [0.0; 14];
            record[1] = 1.0;
            record[2 + 2 * axis] = f64::MAX;
            record[3 + 2 * axis] = f64::MAX;
            let mut spk = Spk::parse(build_cheb_spk(3, &record, -1.0, 2.0, record.len())).unwrap();
            spk.frame1_axes = Frame::Icrf;
            assert!(spk.state_at(10, 0, 0.0).is_ok());
            assert!(spk.state_at(10, 0, 1.0).is_err(), "overflow accepted on component {axis}");
            assert!(spk.trajectory(10, 0, 0.0, 1.0, 1.0).is_err());
        }
    }

    #[test]
    fn spk_nonfinite_sum_is_rejected_even_for_finite_segments() {
        let large = 0.75 * f64::MAX;
        let mut spk = Spk::parse(build_spk_graph(&[(1, 0, large, 0.0, 0.0), (2, 1, large, 0.0, 0.0)])).unwrap();
        spk.frame1_axes = Frame::Icrf;
        assert_eq!(spk.state_at(1, 0, 0.0).unwrap().position_km.x, large);
        assert_eq!(spk.state_at(2, 1, 0.0).unwrap().position_km.x, large);
        assert!(spk.state_between(2, 0, 0.0).is_err());
        assert!(spk.state_between(0, 2, 0.0).is_err());
    }

    #[test]
    fn mean_j2000_spk_is_rotated_to_icrf_and_other_frames_rejected() {
        let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
        let mut j2000_bytes = build_cheb_spk(2, &records, -1000.0, 2000.0, 11);
        put_i32(&mut j2000_bytes, RECORD_BYTES + 48, 1);
        let j2000 = Spk::parse(j2000_bytes).unwrap();
        let state = j2000.state_at(10, 0, 0.0).unwrap();
        let expected =
            stkcraft_frames::transform(Frame::J2000, Frame::Icrf, Vec3::new(1.0, 4.0, 7.0), stkcraft_time::Epoch::default(), &Eop::default())
                .unwrap();
        assert_eq!(state.position_km, expected);
        assert_eq!(state.frame, 1);

        let mut non_j2000_bytes = build_cheb_spk(2, &records, -1000.0, 2000.0, 11);
        put_i32(&mut non_j2000_bytes, RECORD_BYTES + 48, 2);
        let non_j2000 = Spk::parse(non_j2000_bytes).unwrap();
        let error = non_j2000.state_at(10, 0, 0.0).unwrap_err();
        assert!(matches!(error, SpiceError::Unsupported(_)), "unexpected error: {error}");
        assert!(error.to_string().contains("J2000"), "clear frame error: {error}");
        assert!(non_j2000.trajectory(10, 0, -500.0, 500.0, 100.0).is_err());
    }
    #[test]
    fn trajectory_samples_compact_states_and_limits() {
        let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
        let spk = Spk::parse(build_cheb_spk(2, &records, -1000.0, 2000.0, 11)).unwrap();
        let trajectory = spk.trajectory(10, 0, -500.0, 500.0, 100.0).unwrap();
        assert_eq!(trajectory.samples.len(), 11);
        assert_eq!(trajectory.samples[0].et, -500.0);
        assert_eq!(trajectory.samples[10].et, 500.0);
        assert_eq!(trajectory.samples[0].position_km, j2000_to_icrf(Vec3::new(1.0, 4.0, 7.0)));
        assert_eq!(trajectory.frame, 1);
        assert!(spk.trajectory(10, 0, 0.0, 1.0, 0.0).is_err());
        assert!(spk.trajectory(10, 0, 10.0, 0.0, 1.0).is_err());
        assert!(spk.trajectory(10, 0, 0.0, 1.0e9, 0.001).is_err());
        assert!(spk.trajectory_limited(10, 0, 0.0, 500.0, 100.0, 3).is_err());
        assert!(spk.trajectory(99, 0, 0.0, 1.0, 1.0).is_err());
        let outside = spk.trajectory(10, 0, -2000.0, 0.0, 1000.0);
        assert!(outside.is_err());
    }

    #[test]
    fn file_backed_spk_matches_owned_random_access() {
        let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
        let bytes = build_cheb_spk(2, &records, -1000.0, 2000.0, 11);
        let mut path = std::env::temp_dir();
        path.push(format!("stkcraft-spk-lod-{}.bsp", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        assert!(Spk::from_path_with_frame1_axes(&path, Frame::Itrf).is_err());
        let declared = Spk::from_path_with_frame1_axes(&path, Frame::Icrf).unwrap();
        assert_eq!(declared.state_at(10, 0, 0.0).unwrap().position_km, Vec3::new(1.0, 4.0, 7.0));
        let mapped = Spk::from_path(&path).unwrap();
        assert_eq!(mapped.frame1_axes(), Frame::J2000);
        assert!(mapped.is_file_backed());
        let owned = Spk::parse(bytes).unwrap();
        assert_eq!(mapped.segments(), owned.segments());
        assert_eq!(mapped.state_at(10, 0, 0.0).unwrap().position_km, owned.state_at(10, 0, 0.0).unwrap().position_km);
        let trajectory = mapped.trajectory(10, 0, -500.0, 500.0, 100.0).unwrap();
        assert_eq!(trajectory.samples.len(), 11);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn verified_spk_length_records_the_opened_snapshot() {
        let bytes = build_cheb_spk(2, &[0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0], -1000.0, 2000.0, 11);
        let path = std::env::temp_dir().join(format!("stkcraft-spk-length-{}.bsp", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let digest = format!("{:x}", Sha256::digest(&bytes));
        let verified = Spk::from_verified_path(&path, &digest).unwrap();
        assert_eq!(verified.byte_len(), bytes.len() as u64);
        std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(1024).unwrap();
        assert_eq!(verified.byte_len(), bytes.len() as u64, "the snapshot length does not claim current path freshness");
        drop(verified);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn file_backed_state_detects_same_size_in_place_mutation() {
        use std::io::{Seek, SeekFrom, Write};
        let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
        let bytes = build_cheb_spk(2, &records, -1000.0, 2000.0, 11);
        let path = std::env::temp_dir().join(format!("stkcraft-spk-integrity-{}.bsp", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let sha = format!("{:x}", Sha256::digest(&bytes));
        let spk = Spk::from_verified_path(&path, &sha).unwrap();
        assert_eq!(spk.verified_sha256(), Some(sha.as_str()));
        assert_eq!(spk.state_at(10, 0, 0.0).unwrap(), Spk::parse(bytes).unwrap().state_at(10, 0, 0.0).unwrap());
        let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.seek(SeekFrom::Start((3 * RECORD_BYTES + 16) as u64)).unwrap();
        file.write_all(&2.0_f64.to_le_bytes()).unwrap();
        file.flush().unwrap();
        assert!(spk.state_at(10, 0, 0.0).is_err(), "same-size in-place change must be rejected");
        drop(spk);
        drop(file);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn verified_spk_rejects_bad_identity_and_later_truncation() {
        let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
        let bytes = build_cheb_spk(2, &records, -1000.0, 2000.0, 11);
        let path = std::env::temp_dir().join(format!("stkcraft-spk-bad-identity-{}.bsp", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let sha = format!("{:x}", Sha256::digest(&bytes));
        assert!(Spk::from_verified_path(&path, "bad").is_err());
        assert!(Spk::from_verified_path(&path, &"0".repeat(64)).is_err());
        let file = File::open(&path).unwrap();
        let spk = Spk::from_verified_file(file, &sha).unwrap();
        assert!(spk.is_file_backed());
        assert!(Spk::from_path(&path).unwrap().verified_sha256().is_none());
        assert!(Spk::parse(bytes.clone()).unwrap().verified_sha256().is_none());
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(512).unwrap();
        assert!(matches!(spk.state_at(10, 0, 0.0), Err(SpiceError::Integrity(_))));
        assert!(Spk::from_verified_path(&path, &sha).is_err());
        drop(spk);
        drop(file);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn verified_reads_authenticate_every_block_across_boundary() {
        use std::io::{Seek, SeekFrom, Write};
        let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
        let mut bytes = build_cheb_spk(2, &records, -1000.0, 2000.0, 11);
        bytes.resize(VERIFIED_BLOCK_BYTES + 200, 0x5a);
        let path = std::env::temp_dir().join(format!("stkcraft-spk-boundary-{}.bsp", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let sha = format!("{:x}", Sha256::digest(&bytes));
        let spk = Spk::from_verified_path(&path, &sha).unwrap();
        let mut output = [0; 32];
        spk.storage.read_at((VERIFIED_BLOCK_BYTES - 16) as u64, &mut output).unwrap();
        assert_eq!(&output[..], &bytes[VERIFIED_BLOCK_BYTES - 16..VERIFIED_BLOCK_BYTES + 16]);
        let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.seek(SeekFrom::Start((VERIFIED_BLOCK_BYTES + 1) as u64)).unwrap();
        file.write_all(&[0x33]).unwrap();
        file.flush().unwrap();
        assert!(matches!(spk.storage.read_at((VERIFIED_BLOCK_BYTES - 16) as u64, &mut output), Err(SpiceError::Integrity(_))));
        drop(spk);
        drop(file);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    #[ignore = "requires local NAIF de440s.bsp"]
    fn verified_de440s_state_matches_unverified_file() {
        let (path, _) = naif_test_data::required("de440s.bsp");
        let verified = local_spk("de440s.bsp");
        assert_eq!(verified.frame1_axes(), Frame::Icrf);
        let ordinary = Spk::from_path_with_frame1_axes(&path, Frame::Icrf).unwrap();
        assert!(ordinary.verified_sha256().is_none());
        let et = et_from_tai(Epoch::from_tai_nanoseconds(800_000_000_000_000_000)).unwrap();
        for index in 0..180 {
            let sample_et = et + f64::from(index) * 60.0;
            let a = verified.state_between(399, 0, sample_et).unwrap();
            let b = ordinary.state_between(399, 0, sample_et).unwrap();
            assert_eq!(a, b);
        }
    }

    #[test]
    fn parsed_spk_is_owned_and_has_no_mapping() {
        let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
        let spk = Spk::parse(build_cheb_spk(2, &records, -1000.0, 2000.0, 11)).unwrap();
        assert!(!spk.is_file_backed());
    }

    #[test]
    fn type3_has_velocity() {
        let mut records = vec![0.0, 1000.0];
        records.extend([1.0, 0.0, 0.0]);
        records.extend([4.0, 0.0, 0.0]);
        records.extend([7.0, 0.0, 0.0]);
        records.extend([2.0, 0.0, 0.0]);
        records.extend([3.0, 0.0, 0.0]);
        records.extend([4.0, 0.0, 0.0]);
        let spk = Spk::parse(build_cheb_spk(3, &records, -1000.0, 2000.0, 20)).unwrap();
        let state = spk.state_at(10, 0, 0.0).unwrap();
        assert_eq!(state.position_km, j2000_to_icrf(Vec3::new(1.0, 4.0, 7.0)));
        assert_eq!(state.velocity_km_s, j2000_to_icrf(Vec3::new(2.0, 3.0, 4.0)));
    }

    /// SPK types 9 and 13 as laid out in the NAIF SPK Required Reading: N six-component states,
    /// then the N epochs, then every 100th epoch as a directory, then the polynomial degree (type 9)
    /// or the window size minus one (type 13), then N.
    fn naif_state_segment(epochs: &[f64], states: &[[f64; 6]], control: f64) -> Vec<f64> {
        let mut data: Vec<f64> = states.iter().flatten().copied().collect();
        data.extend_from_slice(epochs);
        let n = epochs.len();
        data.extend((1..=(n - 1) / 100).map(|k| epochs[k * 100 - 1]));
        data.push(control);
        data.push(n as f64);
        data
    }

    /// Unevenly spaced epochs t_i = 10 i + i^2 (0, 11, 24, 39, ...).
    fn uneven_epochs(count: usize) -> Vec<f64> {
        (0..count)
            .map(|i| {
                let i = i as f64;
                10.0 * i + i * i
            })
            .collect()
    }

    /// One segment for target 10 around center 0 covering exactly the epochs.
    fn state_spk(data_type: i32, epochs: &[f64], states: &[[f64; 6]], control: f64) -> Spk {
        let start = epochs[0];
        let stop = epochs[epochs.len() - 1];
        Spk::parse(build_spk(data_type, &naif_state_segment(epochs, states, control), start, stop)).unwrap()
    }

    fn assert_state(spk: &Spk, et: f64, expected: [f64; 6], tolerance: f64) {
        let state = spk.state_at(10, 0, et).unwrap();
        let position = j2000_to_icrf(Vec3::new(expected[0], expected[1], expected[2]));
        let velocity = j2000_to_icrf(Vec3::new(expected[3], expected[4], expected[5]));
        assert!((state.position_km - position).norm() <= tolerance * position.norm().max(1.0), "et {et}: {:?} vs {position:?}", state.position_km);
        assert!(
            (state.velocity_km_s - velocity).norm() <= tolerance * velocity.norm().max(1.0),
            "et {et}: {:?} vs {velocity:?}",
            state.velocity_km_s
        );
    }

    /// Independent Lagrange evaluation through the given (t, value) nodes.
    fn lagrange_through(nodes: &[(f64, f64)], t: f64) -> f64 {
        nodes
            .iter()
            .enumerate()
            .map(|(i, (ti, value))| {
                value * nodes.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, (tj, _))| (t - tj) / (ti - tj)).product::<f64>()
            })
            .sum()
    }

    #[test]
    fn type9_lagrange_reproduces_a_cubic_on_uneven_epochs() {
        // Degree 3 Lagrange through 4 states reproduces a cubic position and its quadratic
        // velocity exactly, whichever window is chosen; velocity is interpolated from the stored
        // velocities, not differentiated.
        let x = |t: f64| 7_000.0 + 2.0 * t - 3.0e-3 * t * t + 1.0e-5 * t * t * t;
        let vx = |t: f64| 2.0 - 6.0e-3 * t + 3.0e-5 * t * t;
        let y = |t: f64| 100.0 - t + 2.0e-4 * t * t;
        let vy = |t: f64| -1.0 + 4.0e-4 * t;
        let epochs = uneven_epochs(8);
        let states: Vec<[f64; 6]> = epochs.iter().map(|&t| [x(t), y(t), 50.0, vx(t), vy(t), 0.0]).collect();
        let spk = state_spk(9, &epochs, &states, 3.0);
        for et in [0.0, 1.5, 30.0, 61.25, 118.0, epochs[7]] {
            assert_state(&spk, et, [x(et), y(et), 50.0, vx(et), vy(et), 0.0], 1e-12);
        }
    }

    #[test]
    fn type9_window_is_centred_and_shifted_at_the_ends() {
        // x = t^3 is not reproduced by degrees 1 or 2, so the value shows which states were used.
        let epochs = uneven_epochs(8);
        let states: Vec<[f64; 6]> = epochs.iter().map(|&t| [t * t * t, 0.0, 0.0, 3.0 * t * t, 0.0, 0.0]).collect();
        let node = |i: usize| (epochs[i], epochs[i].powi(3));
        let rate = |i: usize| (epochs[i], 3.0 * epochs[i].powi(2));
        // Degree 1 (two states, even): the pair bracketing the request.
        let linear = state_spk(9, &epochs, &states, 1.0);
        let et = 30.0; // between 24 (index 2) and 39 (index 3)
        let expected = [lagrange_through(&[node(2), node(3)], et), 0.0, 0.0, lagrange_through(&[rate(2), rate(3)], et), 0.0, 0.0];
        assert_state(&linear, et, expected, 1e-12);
        // Degree 2 (three states, odd): centred on the nearest state, here index 3 (t = 39).
        let quadratic = state_spk(9, &epochs, &states, 2.0);
        let et = 35.0;
        let expected = [lagrange_through(&[node(2), node(3), node(4)], et), 0.0, 0.0, lagrange_through(&[rate(2), rate(3), rate(4)], et), 0.0, 0.0];
        assert_state(&quadratic, et, expected, 1e-12);
        // Near the ends the window keeps its size but includes the first or last state.
        let et = 2.0;
        let expected = [lagrange_through(&[node(0), node(1), node(2)], et), 0.0, 0.0, lagrange_through(&[rate(0), rate(1), rate(2)], et), 0.0, 0.0];
        assert_state(&quadratic, et, expected, 1e-12);
        let et = epochs[7] - 1.0;
        let expected = [lagrange_through(&[node(5), node(6), node(7)], et), 0.0, 0.0, lagrange_through(&[rate(5), rate(6), rate(7)], et), 0.0, 0.0];
        assert_state(&quadratic, et, expected, 1e-12);
    }

    #[test]
    fn type13_hermite_uses_positions_and_velocities_in_its_window() {
        // Window size 3 (stored as 2) fits degree 5 through three positions and velocities, so a
        // quintic is exact and the velocity is the derivative of the position polynomial.
        let p = |t: f64| 6_500.0 + 0.5 * t - 2.0e-3 * t.powi(2) + 3.0e-5 * t.powi(3) - 1.0e-7 * t.powi(4) + 2.0e-10 * t.powi(5);
        let dp = |t: f64| 0.5 - 4.0e-3 * t + 9.0e-5 * t.powi(2) - 4.0e-7 * t.powi(3) + 1.0e-9 * t.powi(4);
        let epochs = uneven_epochs(7);
        let states: Vec<[f64; 6]> = epochs.iter().map(|&t| [p(t), -p(t), 10.0, dp(t), -dp(t), 0.0]).collect();
        let spk = state_spk(13, &epochs, &states, 2.0);
        for et in [0.0, 5.5, 47.0, 80.0, epochs[6]] {
            assert_state(&spk, et, [p(et), -p(et), 10.0, dp(et), -dp(et), 0.0], 1e-11);
        }
        // Window size 2 (stored as 1) is the cubic Hermite between the bracketing states.
        let q = |t: f64| t.powi(4);
        let dq = |t: f64| 4.0 * t.powi(3);
        let states: Vec<[f64; 6]> = epochs.iter().map(|&t| [q(t), 0.0, 0.0, dq(t), 0.0, 0.0]).collect();
        let spk = state_spk(13, &epochs, &states, 1.0);
        let (t0, t1, et) = (epochs[2], epochs[3], 30.0);
        let h = t1 - t0;
        let s = (et - t0) / h;
        let cubic = (2.0 * s.powi(3) - 3.0 * s * s + 1.0) * q(t0)
            + (s.powi(3) - 2.0 * s * s + s) * h * dq(t0)
            + (-2.0 * s.powi(3) + 3.0 * s * s) * q(t1)
            + (s.powi(3) - s * s) * h * dq(t1);
        let slope = (6.0 * s * s - 6.0 * s) / h * q(t0)
            + (3.0 * s * s - 4.0 * s + 1.0) * dq(t0)
            + (-6.0 * s * s + 6.0 * s) / h * q(t1)
            + (3.0 * s * s - 2.0 * s) * dq(t1);
        assert_state(&spk, et, [cubic, 0.0, 0.0, slope, 0.0, 0.0], 1e-12);
    }

    #[test]
    fn state_segments_with_an_epoch_directory_are_read_in_place() {
        // 250 states store a two-entry directory (epochs 100 and 200) between the epochs and the
        // control words; reading at the wrong offsets would not reproduce the linear motion.
        let epochs = uneven_epochs(250);
        let states: Vec<[f64; 6]> = epochs.iter().map(|&t| [1_000.0 + 0.25 * t, 2.0 * t, -t, 0.25, 2.0, -1.0]).collect();
        for (data_type, control) in [(9, 1.0), (13, 1.0)] {
            let spk = state_spk(data_type, &epochs, &states, control);
            for et in [5.0, epochs[150] + 3.0, epochs[249] - 0.5] {
                assert_state(&spk, et, [1_000.0 + 0.25 * et, 2.0 * et, -et, 0.25, 2.0, -1.0], 1e-12);
            }
        }
    }

    #[test]
    fn state_segment_evaluation_traces_type_window_and_error_class() {
        use std::sync::{Arc, Mutex};
        use stkcraft_trace::{Sink, Value};
        #[derive(Default)]
        struct Capture(Mutex<Vec<Value>>);
        impl Sink for Capture {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _event: &'static str, fields: Value) {
                self.0.lock().unwrap().push(fields);
            }
        }
        let capture = |function: &str, run: &dyn Fn()| -> Vec<Value> {
            let sink = Arc::new(Capture::default());
            let guard = stkcraft_trace::install(sink.clone());
            run();
            drop(guard);
            sink.0.lock().unwrap().iter().filter(|record| record["function"] == function).cloned().collect()
        };
        let records = |run: &dyn Fn()| capture("ephem::spice::evaluate_states", run);
        let data = [0., 1., 1., 2., 3., -1., 4., 5., 1.];
        let spk = Spk::parse(build_spk(2, &data, -1., 3.)).unwrap();
        let record = capture("ephem::spice::evaluate_record", &|| {
            spk.state_at(10, 0, 0.).unwrap();
            assert!(spk.state_at(10, 0, 2.).is_err());
        });
        assert_eq!(record.len(), 2);
        assert_eq!(record[0]["input"]["source"], "SPK");
        assert_eq!(record[0]["output"]["unit"], "km");
        assert_eq!(record[0]["output"]["values"][1], 2.);
        assert_eq!(record[1]["error_class"], "out_of_range");
        let pck = BinaryPck::parse(build_daf(b"DAF/PCK ", 5, &[31008, 1, 2], &data, -1., 3.)).unwrap();
        let angular = capture("ephem::BinaryPck::evaluate", &|| {
            pck.orientation_at(31008, 1, 0.).unwrap();
            assert!(pck.orientation_at(31008, 1, 2.).is_err());
        });
        assert_eq!(angular.len(), 2);
        assert_eq!(angular[0]["input"]["body"], 31008);
        assert_eq!(angular[0]["output"]["angles_rad"][0], 1.0);
        assert_eq!(angular[1]["error"], true);
        let epochs = uneven_epochs(6);
        let states: Vec<[f64; 6]> = epochs.iter().map(|&t| [t, 0.0, 0.0, 1.0, 0.0, 0.0]).collect();
        let spk = state_spk(13, &epochs, &states, 2.0);
        // Window 3 at ET 30 centres on 24 (index 2), the nearer of 24 and 39, so it starts at index 1.
        let ok = records(&|| {
            spk.state_at(10, 0, 30.0).unwrap();
        });
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0]["input"]["data_type"], 13);
        assert_eq!(ok[0]["input"]["target"], 10);
        assert_eq!(ok[0]["input"]["et_tdb"], 30.0);
        assert_eq!(ok[0]["output"]["states"], 6);
        assert_eq!(ok[0]["output"]["window"], 3);
        assert_eq!(ok[0]["output"]["start"], 1);
        assert!(ok[0]["error_class"].is_null());
        let even = state_spk(9, &epochs, &states, 1.);
        let exact = records(&|| {
            even.state_at(10, 0, epochs[2]).unwrap();
        });
        assert_eq!(exact[0]["output"]["start"], 1);
        let late: Vec<f64> = epochs.iter().map(|t| t + 5.0).collect();
        let late_spk = Spk::parse(build_spk(9, &naif_state_segment(&late, &states, 1.0), 0.0, late[5])).unwrap();
        let failed = records(&|| {
            assert!(late_spk.state_at(10, 0, 1.0).is_err());
        });
        assert_eq!(failed[0]["error_class"], "out_of_range");
        assert!(failed[0]["output"].is_null());
    }

    #[test]
    fn malformed_state_segments_are_refused() {
        let epochs = uneven_epochs(4);
        let states: Vec<[f64; 6]> = epochs.iter().map(|&t| [t, 0.0, 0.0, 1.0, 0.0, 0.0]).collect();
        let state = |data_type: i32, data: Vec<f64>, et: f64| Spk::parse(build_spk(data_type, &data, 0.0, epochs[3])).unwrap().state_at(10, 0, et);
        // Type 9 needs more states than its degree; type 13 needs at least its window.
        assert!(matches!(state(9, naif_state_segment(&epochs, &states, 4.0), 5.0), Err(SpiceError::Malformed(_))));
        assert!(matches!(state(13, naif_state_segment(&epochs, &states, 4.0), 5.0), Err(SpiceError::Malformed(_))));
        for bad_control in [0.0, -1.0, 1.5, f64::NAN] {
            assert!(matches!(state(9, naif_state_segment(&epochs, &states, bad_control), 5.0), Err(SpiceError::Malformed(_))), "{bad_control}");
        }
        let mut extra = naif_state_segment(&epochs, &states, 1.0);
        extra.insert(0, 0.0);
        assert!(matches!(state(9, extra, 5.0), Err(SpiceError::Malformed(_))), "word count must match N");
        let mut reversed = epochs.clone();
        reversed.swap(1, 2);
        assert!(matches!(state(9, naif_state_segment(&reversed, &states, 1.0), 5.0), Err(SpiceError::Malformed(_))), "epochs must increase");
        let mut wrong_n = naif_state_segment(&epochs, &states, 1.0);
        *wrong_n.last_mut().unwrap() = 1.0e12;
        assert!(matches!(state(9, wrong_n, 5.0), Err(SpiceError::Malformed(_))));
        // Inside the summary interval but before the first epoch.
        let late: Vec<f64> = epochs.iter().map(|t| t + 5.0).collect();
        let states_late: Vec<[f64; 6]> = late.iter().map(|&t| [t, 0.0, 0.0, 1.0, 0.0, 0.0]).collect();
        let spk = Spk::parse(build_spk(9, &naif_state_segment(&late, &states_late, 1.0), 0.0, late[3])).unwrap();
        assert!(matches!(spk.state_at(10, 0, 1.0), Err(SpiceError::OutOfRange)));
    }

    #[test]
    fn corrupt_kernels_error() {
        assert!(Spk::parse(vec![0u8; 10]).is_err());
        let mut bad = build_spk(2, &[0.0, 1.0, 1.0], 0.0, 1.0);
        bad[0] = b'X';
        assert!(Spk::parse(bad).is_err());
        let mut truncated = build_spk(2, &[0.0, 1.0, 1.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0], 0.0, 1.0);
        truncated.truncate(RECORD_BYTES * 2);
        assert!(Spk::parse(truncated).is_err());
    }

    /// Official DE testpo.440 rows use DE numbering, au and au/day. Read the
    /// external file intact. No SPK evaluator is used to make expected values.
    #[test]
    #[ignore = "requires external DE440s and the JPL testpo.440 reference file"]
    fn de440s_matches_published_earth_barycentric_components() {
        let spk = local_spk("de440s.bsp");
        de440::check_earth_ssb(|et| {
            let state = spk.state_between(399, 0, et).unwrap();
            let p = state.position_km;
            let v = state.velocity_km_s;
            [p.x, p.y, p.z, v.x, v.y, v.z]
        })
        .unwrap();
    }

    #[test]
    #[ignore = "requires external NAIF de440s.bsp"]
    fn local_de440s_smoke() {
        let spk = local_spk("de440s.bsp");
        assert!(!spk.segments().is_empty());
        let checks = [(3, 0, 0.0, 1.0e8, 2.0e8), (3, 0, 1.0e8, 1.0e8, 2.0e8), (301, 3, 0.0, 3.0e5, 5.0e5), (10, 0, 0.0, 0.0, 1.0e7)];
        for (target, center, et, min, max) in checks {
            let state = spk.state_at(target, center, et).unwrap();
            let norm = state.position_km.norm();
            assert!(norm >= min && norm <= max, "target {target} center {center} et {et}: |r|={norm}");
        }
        assert!(spk.state_at(3, 0, -5.0e9).is_err());
        assert!(spk.state_at(3, 0, 5.0e9).is_err());
    }

    #[test]
    #[ignore = "requires external NAIF de440s.bsp and jup365.bsp"]
    fn local_de440s_and_jup365_trajectory_smoke() {
        for name in ["de440s.bsp", "jup365.bsp"] {
            let spk = local_spk(name);
            assert!(spk.is_file_backed(), "{name} must use random file access");
            let segment = spk.segments().first().expect("trajectory requires at least one SPK segment");
            let span = (segment.stop_et - segment.start_et).max(1.0);
            let start = segment.start_et + span * 0.25;
            let stop = segment.start_et + span * 0.75;
            let step = (stop - start) / 8.0;
            let trajectory = spk.trajectory(segment.target, segment.center, start, stop, step).unwrap();
            assert!(trajectory.samples.len() >= 8);
            for sample in &trajectory.samples {
                assert!(sample.position_km.norm().is_finite());
                assert!(sample.velocity_km_s.norm().is_finite());
            }
        }
    }

    #[test]
    fn sclk_parses_and_converts_partitions() {
        let text = "\\begindata\nSCLK_KERNEL_ID = 'TEST'\nSCLK_DATA_TYPE = 1\nSCLK01_CODE = 'TEST'\nSCLK01_TICKS_PER_SECOND = 100.0\nSCLK01_OFFSETS = ( 10.0 20.0 )\nSCLK01_PARTITION_START = ( 0.0 1000.0 )\nSCLK01_PARTITION_END = ( 999.0 1999.0 )\n";
        let sclk = Sclk::parse(text).unwrap();
        assert_eq!(sclk.kernel_id, "TEST");
        assert_eq!(sclk.data_type, Some(1));
        assert_eq!(sclk.partitions().len(), 2);
        assert!((sclk.tick_to_et(500.0).unwrap() - 15.0).abs() < 1e-12);
        assert!((sclk.tick_to_et(1500.0).unwrap() - 35.0).abs() < 1e-12);
        assert!((sclk.et_to_tick(15.0).unwrap() - 500.0).abs() < 1e-9);
        assert!(sclk.tick_to_et(5000.0).is_err());
        assert!(Sclk::parse("\\begindata\nSCLK_KERNEL_ID = 'X'\n").is_err());
    }

    #[test]
    fn ck_optional_sclk_converts_ticks_to_et() {
        let sclk = Sclk::parse("\\begindata\nSCLK_KERNEL_ID = 'TEST'\nSCLK_DATA_TYPE = 1\nSCLK01_CODE = 'TEST'\nSCLK01_TICKS_PER_SECOND = 100.0\nSCLK01_OFFSETS = ( 0.0 )\nSCLK01_PARTITION_START = ( 0.0 )\nSCLK01_PARTITION_END = ( 1000.0 )\n").unwrap();
        // Standard CK type 2: 8 pointing doubles, then start/stop ticks.
        let data = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.1, 0.01, 0.0, 1000.0];
        let bytes = build_daf(b"DAF/CK  ", 5, &[5, 1, 2], &data, 0.0, 10.0);
        let ck = Ck::parse(bytes).unwrap();
        let state = ck.quaternion_at_with_sclk(5, 1, 5.0, &sclk).unwrap();
        assert_eq!(state.frame, 1);
        assert!((state.angular_velocity_rad_s.unwrap()[2] - 0.1).abs() < 1e-12);
        let without = ck.quaternion_at(5, 1, 5.0).unwrap();
        assert!((state.quaternion[0] - without.quaternion[0]).abs() > 1e-6);
        assert!(ck.quaternion_at_with_sclk(5, 1, 20.0, &sclk).is_err());
    }

    #[test]
    fn text_kernels_parse() {
        let pck = TextPck::parse("\\begindata\nBODY301_RADII = ( 1737.4 1737.4 1737.4 )\nBODY301_POLE_RA = ( 269.9949 0.0031 0.0 )\n").unwrap();
        assert_eq!(pck.radii(301), Some([1737.4, 1737.4, 1737.4]));
        let lsk = Lsk::parse("\\begindata\nDELTET/DELTA_T_A = 32.184\nDELTET/K = 1.657e-3\n").unwrap();
        assert_eq!(lsk.delta_t_a(), Some(32.184));
        let fk = Fk::parse("\\begindata\nFRAME_MYFRAME = 1400000\nTKFRAME_MYFRAME_RELATIVE = 'J2000'\n").unwrap();
        assert_eq!(fk.frame_id("MYFRAME"), Some(1_400_000));
        assert_eq!(fk.string("TKFRAME_MYFRAME_RELATIVE"), Some("'J2000'"));
        let mk = MetaKernel::parse("\\begindata\nKERNELS_TO_LOAD = ( 'a.bsp' 'b.tpc' )\n").unwrap();
        assert_eq!(mk.kernel_paths, vec!["a.bsp", "b.tpc"]);
    }

    #[test]
    fn text_pck_radii_require_the_complete_physical_triplet() {
        for values in ["1 2 3 4", "1 2 0", "1 -2 3", "1 2", "1 2 1e-400"] {
            let raw = format!("\\begindata\nBODY399_RADII = ({values})\n");
            let pck = TextPck::parse(&raw).unwrap();
            assert!(pck.radii(399).is_none(), "{values}");
        }
        assert!(TextPck::parse("KPL/PCK\nBODY399_GM = 1").is_err());
    }

    #[test]
    fn text_pck_reads_only_data_and_handles_d_exponents_and_append() {
        let text = "KPL/PCK\nBODY399_GM = 999\n\\begindata\nBODY399_GM = 3.9860043550702266D+05\nBODY399_RADII = ( 6378.1366 )\nBODY399_RADII += ( 6378.1366 6356.7519 )\n\\begintext\nBODY399_GM = 123\n";
        let pck = TextPck::parse(text).unwrap();
        assert_eq!(pck.value("BODY399_GM"), Some(398_600.435_507_022_66));
        assert_eq!(pck.radii(399), Some([6378.1366, 6378.1366, 6356.7519]));
    }

    #[test]
    fn text_kernel_rejects_malformed_numeric_and_unclosed_assignment() {
        for text in [
            "\\begindata\nA = ( 1 invalid 2 )\n",
            "\\begindata\nA = ( 1 2\n",
            "\\begindata\nA = NaN\n",
            "\\begindata\nA = 'x' invalid\n",
            "\\begindata\nA = ((1))\n",
        ] {
            assert!(TextPck::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn text_kernel_replaces_and_appends_in_data_blocks() {
        let text = "A = ( 999 )\n\\begindata\nA += ( 1 2 )\nA += ( 3 )\nA = ( 4 )\nA += ( 5 )\n\\begintext\nA = ( 777 )\n";
        let pck = TextPck::parse(text).unwrap();
        assert_eq!(pck.array("A"), Some(&[4.0, 5.0][..]));
        let mk = MetaKernel::parse("\\begindata\nKERNELS_TO_LOAD = ( 'a.bsp' )\nKERNELS_TO_LOAD += ( 'b.bsp' )\n").unwrap();
        assert_eq!(mk.kernel_paths, ["a.bsp", "b.bsp"]);
    }

    #[test]
    fn text_kernel_rejects_excessive_input() {
        let text = format!("\\begindata\nA = ( {} )\n", "1 ".repeat(3000));
        assert!(TextPck::parse(&text).is_err());
    }

    #[test]
    #[ignore = "requires external NAIF generic text kernels"]
    fn local_naif_gm_and_pck_are_read_without_comment_pollution() {
        let text = |name| {
            let (path, expected) = naif_test_data::required(name);
            let bytes = std::fs::read(path).unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected);
            String::from_utf8(bytes).unwrap()
        };
        let gm = TextPck::parse(&text("gm_de440.tpc")).unwrap();
        assert!((gm.value("BODY399_GM").unwrap() - 398_600.435_507_022_66).abs() < 1e-9);
        assert!((gm.value("BODY301_GM").unwrap() - 4_902.800_118_457_55).abs() < 1e-9);
        let shape = TextPck::parse(&text("pck00011.tpc")).unwrap();
        assert_eq!(shape.radii(499), Some([3396.19, 3396.19, 3376.2]));
        let lsk = Lsk::parse(&text("naif0012.tls")).unwrap();
        assert!(lsk.matches_utc_policy());
        assert!(!Lsk::default().matches_utc_policy());
        assert_eq!(lsk.delta_t_a(), Some(32.184));
    }
}
