//! SPICE kernel readers (M8): DAF summary parsing, SPK type 2/3/9/13 position queries,
//! text PCK/LSK/FK assignments and meta-kernel lists. All parsing is bounded and returns errors.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};
use stkcraft_frames::{Eop, Frame};
use stkcraft_math::Vec3;
use stkcraft_time::Epoch;

use crate::bodies::{BodyFrame, BodyId, BodyState, body_rotation_rate_rad_s, quat_from_rotation};
use crate::origin::Origin;
use thiserror::Error;

const RECORD_BYTES: usize = 1024;
const MAX_SUMMARIES: usize = 125;
const MAX_RECORDS: usize = 4_000_000;
// Bound allocation and work independently of the maximum valid DAF record address.
const MAX_DAF_SUMMARIES: usize = 65_536;
const MAX_SUMMARY_RECORDS: usize = 65_536;
const MAX_TABLE_ENTRIES: usize = 2_000_000;
/// File-backed verification hashes at most 4 GiB in 64 KiB blocks.
const MAX_VERIFIED_SPK_BYTES: u64 = 4_294_967_296;
const VERIFIED_BLOCK_BYTES: usize = 65_536;
const MAX_VERIFIED_BLOCKS: usize = 65_536;

#[derive(Debug, Error)]
pub enum SpiceError {
    #[error("I/O error: {0}")]
    Io(String),
    #[error("SPK file integrity failure: {0}")]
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

/// Frame code reported by SPK states after the J2000->ICRF rotation: SPK frame 1 is J2000 and
/// the crate contract exposes ICRF vectors under the same numeric code.
pub const SPK_STATE_FRAME_ICRF: i32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct SpkState {
    pub position_km: Vec3,
    /// Velocity per TDB second, matching the ET argument used by SPK state APIs.
    pub velocity_km_s: Vec3,
    /// Always [`SPK_STATE_FRAME_ICRF`]; the stored SPK J2000 frame is never exposed raw.
    pub frame: i32,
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

#[derive(Clone)]
enum SpkStorage {
    Owned(Vec<u8>),
    File(Arc<FileSource>),
}

struct FileSource {
    file: Mutex<File>,
    len: u64,
    verified: Option<VerifiedBlocks>,
}

struct VerifiedBlocks {
    sha256: String,
    hashes: Vec<[u8; 32]>,
}

impl FileSource {
    fn open(path: &Path) -> Result<Self, SpiceError> {
        let file = File::open(path).map_err(|error| SpiceError::Io(error.to_string()))?;
        let len = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?.len();
        Ok(Self { file: Mutex::new(file), len, verified: None })
    }

    fn from_verified_file(mut file: File, expected: &str) -> Result<Self, SpiceError> {
        if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(SpiceError::Integrity("expected SHA-256 must be 64 hexadecimal digits"));
        }
        let metadata = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?;
        let len = metadata.len();
        if !metadata.is_file() || len == 0 || len > MAX_VERIFIED_SPK_BYTES {
            return Err(SpiceError::Integrity("SPK must be a non-empty regular file no larger than 4 GiB"));
        }
        let count = len.div_ceil(VERIFIED_BLOCK_BYTES as u64) as usize;
        if count > MAX_VERIFIED_BLOCKS {
            return Err(SpiceError::Integrity("SPK block count exceeds limit"));
        }
        file.seek(SeekFrom::Start(0)).map_err(|error| SpiceError::Io(error.to_string()))?;
        let mut full = Sha256::new();
        let mut hashes = Vec::with_capacity(count);
        let mut buffer = vec![0u8; VERIFIED_BLOCK_BYTES];
        let mut remaining = len;
        while remaining > 0 {
            let size = remaining.min(VERIFIED_BLOCK_BYTES as u64) as usize;
            file.read_exact(&mut buffer[..size]).map_err(|_| SpiceError::Integrity("file truncated while verifying"))?;
            full.update(&buffer[..size]);
            hashes.push(Sha256::digest(&buffer[..size]).into());
            remaining -= size as u64;
        }
        if file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?.len() != len {
            return Err(SpiceError::Integrity("file length changed while verifying"));
        }
        let actual = format!("{:x}", full.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(SpiceError::Integrity("SHA-256 mismatch"));
        }
        Ok(Self { file: Mutex::new(file), len, verified: Some(VerifiedBlocks { sha256: actual, hashes }) })
    }
}

impl std::fmt::Debug for FileSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("FileSource").field("len", &self.len).finish()
    }
}

impl SpkStorage {
    fn len(&self) -> u64 {
        match self {
            Self::Owned(bytes) => bytes.len() as u64,
            Self::File(source) => source.len,
        }
    }

    fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<(), SpiceError> {
        let end = offset.checked_add(out.len() as u64).ok_or(SpiceError::Malformed("file offset overflow"))?;
        if end > self.len() {
            return Err(SpiceError::Malformed("truncated kernel read"));
        }
        match self {
            Self::Owned(bytes) => {
                let start = offset as usize;
                let end = start + out.len();
                out.copy_from_slice(&bytes[start..end]);
                Ok(())
            }
            Self::File(source) if source.verified.is_some() => {
                let mut cache = None;
                read_verified_at(source, offset, out, &mut cache)
            }
            Self::File(source) => {
                let mut file = source.file.lock().map_err(|_| SpiceError::Io("SPK file lock poisoned".to_string()))?;
                file.seek(SeekFrom::Start(offset)).map_err(|error| SpiceError::Io(error.to_string()))?;
                file.read_exact(out).map_err(|error| SpiceError::Io(error.to_string()))?;
                Ok(())
            }
        }
    }
}

// The bounded cache belongs to one parsing/evaluation operation, never to the open file:
// a later state query must read and authenticate the relevant disk blocks again.
type VerifiedCache = Option<(u64, Vec<u8>)>;

fn read_verified_at(source: &FileSource, offset: u64, out: &mut [u8], cache: &mut VerifiedCache) -> Result<(), SpiceError> {
    let verified = source.verified.as_ref().ok_or(SpiceError::Integrity("source is not verified"))?;
    let end = offset.checked_add(out.len() as u64).ok_or(SpiceError::Malformed("file offset overflow"))?;
    if end > source.len {
        return Err(SpiceError::Malformed("truncated kernel read"));
    }
    let mut file = source.file.lock().map_err(|_| SpiceError::Io("SPK file lock poisoned".to_string()))?;
    if file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?.len() != source.len {
        return Err(SpiceError::Integrity("file length changed"));
    }
    let mut cursor = offset;
    let mut written = 0usize;
    while cursor < end {
        let block = cursor / VERIFIED_BLOCK_BYTES as u64;
        if cache.as_ref().is_none_or(|(index, _)| *index != block) {
            let start = block * VERIFIED_BLOCK_BYTES as u64;
            let size = (source.len - start).min(VERIFIED_BLOCK_BYTES as u64) as usize;
            let mut bytes = vec![0u8; size];
            file.seek(SeekFrom::Start(start)).map_err(|error| SpiceError::Io(error.to_string()))?;
            file.read_exact(&mut bytes).map_err(|_| SpiceError::Integrity("file truncated while reading a block"))?;
            let actual: [u8; 32] = Sha256::digest(&bytes).into();
            let expected = verified.hashes.get(block as usize).ok_or(SpiceError::Integrity("block index out of range"))?;
            if &actual != expected {
                return Err(SpiceError::Integrity("file block SHA-256 mismatch"));
            }
            *cache = Some((block, bytes));
        }
        let (_, bytes) = cache.as_ref().ok_or(SpiceError::Integrity("verified block unavailable"))?;
        let within = (cursor % VERIFIED_BLOCK_BYTES as u64) as usize;
        let count = (end - cursor).min((bytes.len() - within) as u64) as usize;
        out[written..written + count].copy_from_slice(&bytes[within..within + count]);
        cursor += count as u64;
        written += count;
    }
    Ok(())
}

struct CachedSpkReader<'a> {
    storage: &'a SpkStorage,
    cache: RefCell<VerifiedCache>,
}
impl<'a> CachedSpkReader<'a> {
    fn new(storage: &'a SpkStorage) -> Self {
        Self { storage, cache: RefCell::new(None) }
    }
    fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<(), SpiceError> {
        match self.storage {
            SpkStorage::File(source) if source.verified.is_some() => {
                let mut cache = self.cache.try_borrow_mut().map_err(|_| SpiceError::Integrity("verified read cache is already borrowed"))?;
                if let Some((index, bytes)) = cache.as_ref() {
                    let block = offset / VERIFIED_BLOCK_BYTES as u64;
                    let within = (offset % VERIFIED_BLOCK_BYTES as u64) as usize;
                    if *index == block && within.checked_add(out.len()).is_some_and(|end| end <= bytes.len()) {
                        out.copy_from_slice(&bytes[within..within + out.len()]);
                        return Ok(());
                    }
                }
                read_verified_at(source, offset, out, &mut cache)
            }
            _ => self.storage.read_at(offset, out),
        }
    }
    fn read_i32(&self, offset: usize) -> Result<i32, SpiceError> {
        let mut bytes = [0; 4];
        self.read_at(offset as u64, &mut bytes)?;
        Ok(i32::from_le_bytes(bytes))
    }
    fn read_f64(&self, offset: usize) -> Result<f64, SpiceError> {
        let mut bytes = [0; 8];
        self.read_at(offset as u64, &mut bytes)?;
        let value = f64::from_le_bytes(bytes);
        if value.is_finite() { Ok(value) } else { Err(SpiceError::Malformed("non-finite double")) }
    }
    fn read_word(&self, word: i32) -> Result<f64, SpiceError> {
        if word <= 0 {
            return Err(SpiceError::Malformed("word address out of range"));
        }
        let offset = (word as usize - 1).checked_mul(8).ok_or(SpiceError::Malformed("word offset overflow"))?;
        self.read_f64(offset)
    }
}

impl std::fmt::Debug for SpkStorage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Owned(bytes) => formatter.debug_tuple("Owned").field(&bytes.len()).finish(),
            Self::File(source) => formatter.debug_tuple("File").field(&source.len).finish(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Spk {
    storage: SpkStorage,
    segments: Vec<SpkSegment>,
}

fn read_i32(bytes: &[u8], offset: usize) -> Result<i32, SpiceError> {
    let slice = bytes.get(offset..offset + 4).ok_or(SpiceError::Malformed("truncated integer"))?;
    let mut array = [0u8; 4];
    array.copy_from_slice(slice);
    Ok(i32::from_le_bytes(array))
}

fn read_f64(bytes: &[u8], offset: usize) -> Result<f64, SpiceError> {
    let slice = bytes.get(offset..offset + 8).ok_or(SpiceError::Malformed("truncated double"))?;
    let mut array = [0u8; 8];
    array.copy_from_slice(slice);
    let value = f64::from_le_bytes(array);
    if value.is_finite() { Ok(value) } else { Err(SpiceError::Malformed("non-finite double")) }
}

fn record_offset(record: i32) -> Result<usize, SpiceError> {
    if record <= 0 || record as usize > MAX_RECORDS {
        return Err(SpiceError::Malformed("record number out of range"));
    }
    (record as usize - 1).checked_mul(RECORD_BYTES).ok_or(SpiceError::Malformed("record offset overflow"))
}

fn word_f64(bytes: &[u8], word: i32) -> Result<f64, SpiceError> {
    if word <= 0 {
        return Err(SpiceError::Malformed("word address out of range"));
    }
    let offset = (word as usize - 1).checked_mul(8).ok_or(SpiceError::Malformed("word offset overflow"))?;
    read_f64(bytes, offset)
}

struct RawSummary {
    start_et: f64,
    stop_et: f64,
    ints: Vec<i32>,
    begin_word: i32,
    end_word: i32,
}

fn check_summary_record(visited: &mut HashSet<i32>, record: i32, total: usize, count: usize, summary_size: usize) -> Result<(), SpiceError> {
    if !visited.insert(record) {
        return Err(SpiceError::Malformed("summary record cycle"));
    }
    if visited.len() > MAX_SUMMARY_RECORDS {
        return Err(SpiceError::Malformed("summary record chain is too long"));
    }
    if count.checked_mul(summary_size).and_then(|size| size.checked_add(24)).is_none_or(|end| end > RECORD_BYTES) {
        return Err(SpiceError::Malformed("summaries exceed record boundary"));
    }
    if total.checked_add(count).is_none_or(|size| size > MAX_DAF_SUMMARIES) {
        return Err(SpiceError::Malformed("too many DAF summaries"));
    }
    Ok(())
}

fn next_summary_record(next: f64) -> Result<i32, SpiceError> {
    if !next.is_finite() || next.fract() != 0.0 || next < 0.0 || next > f64::from(i32::MAX) {
        return Err(SpiceError::Malformed("next record out of range"));
    }
    Ok(next as i32)
}

fn parse_daf(bytes: &[u8], magic: &[u8]) -> Result<(usize, usize, Vec<RawSummary>), SpiceError> {
    if bytes.len() < RECORD_BYTES {
        return Err(SpiceError::Malformed("file smaller than one DAF record"));
    }
    if bytes.get(0..magic.len()) != Some(magic) {
        return Err(SpiceError::Malformed("unexpected DAF file type"));
    }
    let nd = read_i32(bytes, 8)?;
    let ni = read_i32(bytes, 12)?;
    if !(0..=124).contains(&nd) || !(2..=250).contains(&ni) {
        return Err(SpiceError::Malformed("invalid DAF summary sizes"));
    }
    let nd = nd as usize;
    let ni = ni as usize;
    let summary_size = (nd + ni.div_ceil(2)) * 8;
    let mut record = read_i32(bytes, 76)?;
    let mut visited = HashSet::new();
    let mut summaries = Vec::new();
    while record != 0 {
        let offset = record_offset(record)?;
        if offset + RECORD_BYTES > bytes.len() {
            return Err(SpiceError::Malformed("summary record is truncated"));
        }
        let next = read_f64(bytes, offset)?;
        let _previous = read_f64(bytes, offset + 8)?;
        let count = read_f64(bytes, offset + 16)?;
        if !count.is_finite() || count < 0.0 || count > MAX_SUMMARIES as f64 || count.fract() != 0.0 {
            return Err(SpiceError::Malformed("invalid summary count"));
        }
        let count = count as usize;
        check_summary_record(&mut visited, record, summaries.len(), count, summary_size)?;
        for index in 0..count {
            let summary = offset + 24 + index * summary_size;
            if summary + summary_size > bytes.len() {
                return Err(SpiceError::Malformed("summary is truncated"));
            }
            let start_et = read_f64(bytes, summary)?;
            let stop_et = read_f64(bytes, summary + 8)?;
            if !start_et.is_finite() || !stop_et.is_finite() || stop_et < start_et {
                return Err(SpiceError::Malformed("invalid segment coverage"));
            }
            let mut ints = Vec::with_capacity(ni);
            for position in 0..ni {
                ints.push(read_i32(bytes, summary + nd * 8 + position * 4)?);
            }
            let begin_word = *ints.get(ni.saturating_sub(2)).ok_or(SpiceError::Malformed("summary has no address"))?;
            let end_word = *ints.get(ni.saturating_sub(1)).ok_or(SpiceError::Malformed("summary has no end address"))?;
            if begin_word <= 0 || end_word < begin_word {
                return Err(SpiceError::Malformed("invalid segment address range"));
            }
            summaries.push(RawSummary { start_et, stop_et, ints, begin_word, end_word });
        }
        record = next_summary_record(next)?;
    }
    Ok((nd, ni, summaries))
}

fn parse_daf_source(source: &SpkStorage, magic: &[u8]) -> Result<(usize, usize, Vec<RawSummary>), SpiceError> {
    let reader = CachedSpkReader::new(source);
    let len = source.len();
    if len < RECORD_BYTES as u64 {
        return Err(SpiceError::Malformed("file smaller than one DAF record"));
    }
    let mut header = vec![0; magic.len()];
    reader.read_at(0, &mut header)?;
    if header.as_slice() != magic {
        return Err(SpiceError::Malformed("unexpected DAF file type"));
    }
    let nd = reader.read_i32(8)?;
    let ni = reader.read_i32(12)?;
    if !(0..=124).contains(&nd) || !(2..=250).contains(&ni) {
        return Err(SpiceError::Malformed("invalid DAF summary sizes"));
    }
    let nd = nd as usize;
    let ni = ni as usize;
    let summary_size = (nd + ni.div_ceil(2)) * 8;
    let mut record = reader.read_i32(76)?;
    let mut visited = HashSet::new();
    let mut summaries = Vec::new();
    while record != 0 {
        let offset = record_offset(record)?;
        if offset as u64 + RECORD_BYTES as u64 > len {
            return Err(SpiceError::Malformed("summary record is truncated"));
        }
        let next = reader.read_f64(offset)?;
        let _previous = reader.read_f64(offset + 8)?;
        let count = reader.read_f64(offset + 16)?;
        if !count.is_finite() || count < 0.0 || count > MAX_SUMMARIES as f64 || count.fract() != 0.0 {
            return Err(SpiceError::Malformed("invalid summary count"));
        }
        let count = count as usize;
        check_summary_record(&mut visited, record, summaries.len(), count, summary_size)?;
        for index in 0..count {
            let summary = offset + 24 + index * summary_size;
            if summary as u64 + summary_size as u64 > len {
                return Err(SpiceError::Malformed("summary is truncated"));
            }
            let start_et = reader.read_f64(summary)?;
            let stop_et = reader.read_f64(summary + 8)?;
            let mut ints = Vec::with_capacity(ni);
            for position in 0..ni {
                ints.push(reader.read_i32(summary + nd * 8 + position * 4)?);
            }
            let begin_word = *ints.get(ni - 2).ok_or(SpiceError::Malformed("DAF summary begin word"))?;
            let end_word = *ints.get(ni - 1).ok_or(SpiceError::Malformed("DAF summary end word"))?;
            summaries.push(RawSummary { start_et, stop_et, ints, begin_word, end_word });
        }
        record = next_summary_record(next)?;
    }
    Ok((nd, ni, summaries))
}

fn validate_words_source(source: &SpkStorage, begin: i32, end: i32) -> Result<(), SpiceError> {
    if begin <= 0 || end < begin {
        return Err(SpiceError::Malformed("invalid word range"));
    }
    let bytes_end = (end as u64).checked_mul(8).ok_or(SpiceError::Malformed("word range overflow"))?;
    if bytes_end > source.len() {
        return Err(SpiceError::Malformed("word range extends past end of file"));
    }
    Ok(())
}

fn validate_words(bytes: &[u8], begin: i32, end: i32) -> Result<(), SpiceError> {
    if begin <= 0 || end < begin {
        return Err(SpiceError::Malformed("invalid word range"));
    }
    let bytes_end = (end as usize).checked_mul(8).ok_or(SpiceError::Malformed("word range overflow"))?;
    if bytes_end > bytes.len() {
        return Err(SpiceError::Malformed("word range extends past end of file"));
    }
    Ok(())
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
                for (kernel_index, segment_index, sign) in path {
                    let kernel = self.kernels.get(kernel_index).ok_or(SpiceError::Malformed("SPK kernel index out of range"))?;
                    let segment = kernel.segments.get(segment_index).ok_or(SpiceError::Malformed("SPK segment index out of range"))?;
                    let state = kernel.evaluate(segment, et)?;
                    let factor = f64::from(sign);
                    position = position + state.position_km.scale(factor);
                    velocity = velocity + state.velocity_km_s.scale(factor);
                    if !sources.contains(&kernel_index) {
                        sources.push(kernel_index);
                    }
                }
                return Ok((SpkState { position_km: position, velocity_km_s: velocity, frame: SPK_STATE_FRAME_ICRF }, sources));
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
    }

    /// Body state relative to the SSB at a TAI instant, composed across every kernel in the set.
    /// Velocity is per TAI second using the time crate's unverified single-sine approximation.
    pub fn body_state(&self, body: BodyId, origin: Origin, tai: Epoch) -> Result<BodyState, SpiceError> {
        let result = self.body_state_untraced(body, origin, tai);
        stkcraft_trace::function_result("ephem::SpkSet::body_state", || {
            stkcraft_trace::json!({
                "input": {"naif_id": body.naif_id(), "origin": origin.name(), "epoch_tai": tai.parts().ok(), "time_scale": "TAI"},
                "output": {
                    "position_icrf_km": result.as_ref().ok().map(|s| [s.position_icrf_km.x, s.position_icrf_km.y, s.position_icrf_km.z]),
                    "velocity_icrf_km_s": result.as_ref().ok().map(|s| [s.velocity_icrf_km_s.x, s.velocity_icrf_km_s.y, s.velocity_icrf_km_s.z]),
                    "velocity_time_scale": "TAI", "source": "SPK",
                },
                "error": result.as_ref().err().map(ToString::to_string),
            })
        });
        result
    }

    fn body_state_untraced(&self, body: BodyId, origin: Origin, tai: Epoch) -> Result<BodyState, SpiceError> {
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
        let rotation = BodyFrame::body_fixed(body)
            .rotation_from_icrf(tai)
            .map_err(|_| SpiceError::Unsupported("body-fixed attitude is unavailable for this body"))?;
        let rate = body_rotation_rate_rad_s(body).unwrap_or(0.0);
        Ok(BodyState {
            body,
            origin,
            position_icrf_km: relative.position_km,
            velocity_icrf_km_s: velocity,
            attitude_icrf_to_body: quat_from_rotation(rotation),
            angular_velocity_body_rad_s: Vec3::new(0.0, 0.0, rate),
            parent_chain: body.chain(),
        })
    }
}
impl Spk {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        Self::from_storage(SpkStorage::Owned(bytes))
    }

    fn from_storage(storage: SpkStorage) -> Result<Self, SpiceError> {
        let (nd, ni, raw) = parse_daf_source(&storage, b"DAF/SPK ")?;
        if nd != 2 || ni != 6 {
            return Err(SpiceError::Unsupported("SPK summaries must have ND=2, NI=6"));
        }
        let mut segments = Vec::with_capacity(raw.len());
        for summary in raw {
            let target = *summary.ints.first().ok_or(SpiceError::Malformed("SPK summary target"))?;
            let center = *summary.ints.get(1).ok_or(SpiceError::Malformed("SPK summary center"))?;
            let frame = *summary.ints.get(2).ok_or(SpiceError::Malformed("SPK summary frame"))?;
            let data_type = *summary.ints.get(3).ok_or(SpiceError::Malformed("SPK summary type"))?;
            segments.push(SpkSegment {
                start_et: summary.start_et,
                stop_et: summary.stop_et,
                target,
                center,
                frame,
                data_type,
                begin_word: summary.begin_word,
                end_word: summary.end_word,
            });
        }
        for segment in &segments {
            validate_words_source(&storage, segment.begin_word, segment.end_word)?;
        }
        Ok(Self { storage, segments })
    }

    /// Open a SPK file and read it through a seek/read handle. The file is never loaded into
    /// memory as a whole; DAF summaries and the record needed for each query are read on demand.
    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let source = FileSource::open(path)?;
        Self::from_storage(SpkStorage::File(Arc::new(source)))
    }

    /// Retain the same open file that a caller has inspected, without reopening its path.
    pub fn from_file(file: File) -> Result<Self, SpiceError> {
        let len = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?.len();
        Self::from_storage(SpkStorage::File(Arc::new(FileSource { file: Mutex::new(file), len, verified: None })))
    }

    /// Open one external file, pin its supplied SHA-256, and authenticate each block
    /// before returning bytes from it. File contents are not read into memory as a whole.
    pub fn from_verified_path(path: &Path, expected_sha256: &str) -> Result<Self, SpiceError> {
        let file = File::open(path).map_err(|error| SpiceError::Io(error.to_string()))?;
        Self::from_verified_file(file, expected_sha256)
    }

    /// Verify and retain this same open handle; path replacement cannot redirect reads.
    pub fn from_verified_file(file: File, expected_sha256: &str) -> Result<Self, SpiceError> {
        let source = FileSource::from_verified_file(file, expected_sha256)?;
        Self::from_storage(SpkStorage::File(Arc::new(source)))
    }

    /// The verified full-file identity, or None for unverified and memory-backed sources.
    pub fn verified_sha256(&self) -> Option<&str> {
        match &self.storage {
            SpkStorage::File(source) => source.verified.as_ref().map(|verified| verified.sha256.as_str()),
            SpkStorage::Owned(_) => None,
        }
    }

    /// Length captured from the opened source. For verified files this is the length hashed;
    /// it does not establish that the path still refers to the same file or remains unchanged.
    pub fn byte_len(&self) -> u64 {
        self.storage.len()
    }

    pub fn is_file_backed(&self) -> bool {
        matches!(self.storage, SpkStorage::File(_))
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
        // SPK summary frame 1 is J2000; the crate contract is ICRF. Reject every other frame
        // explicitly rather than returning mislabelled vectors.
        if segment.frame != 1 {
            return Err(SpiceError::Unsupported("SPK segment frame is not J2000"));
        }
        let begin = segment.begin_word;
        let end = segment.end_word;
        let count = (end - begin + 1) as usize;
        if count < 3 {
            return Err(SpiceError::Malformed("segment data is too short"));
        }
        let reader = CachedSpkReader::new(&self.storage);
        let words = |index: usize| reader.read_word(begin + index as i32);
        let state = match segment.data_type {
            2 | 3 => self.evaluate_chebyshev(segment, et, 0.0, 0, 0, words, begin, end),
            9 | 13 => evaluate_states(segment, et, count, words),
            _ => Err(SpiceError::Unsupported("unsupported SPK data type")),
        }?;
        j2000_to_icrf(state, et)
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_chebyshev(
        &self,
        segment: &SpkSegment,
        et: f64,
        _radius: f64,
        _n: usize,
        _record_len: usize,
        words: impl Fn(usize) -> Result<f64, SpiceError>,
        begin: i32,
        end: i32,
    ) -> Result<SpkState, SpiceError> {
        let total = (end - begin + 1) as usize;
        if total < 6 {
            return Err(SpiceError::Malformed("SPK type 2/3 segment is too short"));
        }
        let init = words(total - 4)?;
        let intlen = words(total - 3)?;
        let rsize = words(total - 2)?;
        let n = words(total - 1)?;
        if !init.is_finite()
            || !intlen.is_finite()
            || intlen <= 0.0
            || !rsize.is_finite()
            || rsize.fract() != 0.0
            || rsize < 5.0
            || !n.is_finite()
            || n.fract() != 0.0
            || n <= 0.0
            || n > MAX_TABLE_ENTRIES as f64
        {
            return Err(SpiceError::Malformed("invalid SPK type 2/3 directory"));
        }
        let rsize = rsize as usize;
        let n = n as usize;
        if rsize.checked_mul(n).is_none_or(|records| records + 4 != total) {
            return Err(SpiceError::Malformed("SPK type 2/3 directory does not match segment size"));
        }
        let per_coordinate = match segment.data_type {
            2 => {
                if (rsize - 2) % 3 != 0 {
                    return Err(SpiceError::Malformed("invalid type 2 record length"));
                }
                (rsize - 2) / 3
            }
            3 => {
                if (rsize - 2) % 6 != 0 {
                    return Err(SpiceError::Malformed("invalid type 3 record length"));
                }
                (rsize - 2) / 6
            }
            _ => return Err(SpiceError::Unsupported("not a Chebyshev SPK type")),
        };
        if et < init || et > init + n as f64 * intlen {
            return Err(SpiceError::OutOfRange);
        }
        let index = ((et - init) / intlen).floor().max(0.0) as usize;
        let index = index.min(n - 1);
        let record = index * rsize;
        let mid = words(record)?;
        let radius = words(record + 1)?;
        if !radius.is_finite() || radius <= 0.0 {
            return Err(SpiceError::Malformed("invalid SPK record radius"));
        }
        let tau = (et - mid) / radius;
        if !(-1.0 - 1e-9..=1.0 + 1e-9).contains(&tau) {
            return Err(SpiceError::OutOfRange);
        }
        let offset = record + 2;
        let px = chebyshev(&words, offset, per_coordinate, tau)?;
        let py = chebyshev(&words, offset + per_coordinate, per_coordinate, tau)?;
        let pz = chebyshev(&words, offset + 2 * per_coordinate, per_coordinate, tau)?;
        let (vx, vy, vz) = if segment.data_type == 3 {
            let velocity_offset = offset + 3 * per_coordinate;
            (
                chebyshev(&words, velocity_offset, per_coordinate, tau)?,
                chebyshev(&words, velocity_offset + per_coordinate, per_coordinate, tau)?,
                chebyshev(&words, velocity_offset + 2 * per_coordinate, per_coordinate, tau)?,
            )
        } else {
            (
                chebyshev_derivative(&words, offset, per_coordinate, tau)? / radius,
                chebyshev_derivative(&words, offset + per_coordinate, per_coordinate, tau)? / radius,
                chebyshev_derivative(&words, offset + 2 * per_coordinate, per_coordinate, tau)? / radius,
            )
        };
        Ok(SpkState { position_km: Vec3::new(px, py, pz), velocity_km_s: Vec3::new(vx, vy, vz), frame: segment.frame })
    }
}

/// Largest type 9 interpolation window (degree + 1) and type 13 window this reader accepts. These
/// are hostile-input bounds of STKCraft (the mathlib interpolation caps), not NAIF limits.
const MAX_TYPE9_POINTS: usize = stkcraft_mathlib::formulas::num::MAX_INTERPOLATION_POINTS;
const MAX_TYPE13_WINDOW: usize = stkcraft_mathlib::formulas::num::MAX_INTERPOLATION_POINTS / 2;

/// SPK types 9 (Lagrange) and 13 (Hermite), unequal time steps, laid out as in the NAIF SPK Required
/// Reading: N states of six words (km, km/s), then N epochs (TDB seconds past J2000), then
/// floor((N - 1) / 100) directory epochs, then the degree (type 9) or the window size minus one
/// (type 13), then N. Both control words give a window of `control + 1` states, centred on `et` by
/// `mathlib::num::centred_window`. Type 9 interpolates all six components with Lagrange polynomials;
/// type 13 fits each position component and its velocity with a Hermite polynomial and takes the
/// velocity as its derivative. Traced as `ephem::spice::evaluate_states` (type, target, center, ET,
/// N, window size and start, or an error class).
fn evaluate_states(segment: &SpkSegment, et: f64, count: usize, words: impl Fn(usize) -> Result<f64, SpiceError>) -> Result<SpkState, SpiceError> {
    let result = evaluate_states_untraced(segment, et, count, &words);
    stkcraft_trace::function_result("ephem::spice::evaluate_states", || {
        stkcraft_trace::json!({
            "input": {"data_type": segment.data_type, "target": segment.target, "center": segment.center, "et_tdb": et, "words": count},
            "output": result.as_ref().ok().map(|(_, n, window, start)| stkcraft_trace::json!({"states": n, "window": window, "start": start})),
            "error_class": result.as_ref().err().map(|error| match error {
                SpiceError::OutOfRange => "out_of_range",
                SpiceError::Malformed(_) => "malformed",
                _ => "other",
            }),
        })
    });
    result.map(|(state, _, _, _)| state)
}

fn evaluate_states_untraced(
    segment: &SpkSegment,
    et: f64,
    count: usize,
    words: &impl Fn(usize) -> Result<f64, SpiceError>,
) -> Result<(SpkState, usize, usize, usize), SpiceError> {
    use stkcraft_mathlib::formulas::num::{centred_window, hermite_with_derivative, lagrange};
    let n_word = words(count.checked_sub(1).ok_or(SpiceError::Malformed("SPK state segment is too short"))?)?;
    let control = words(count.checked_sub(2).ok_or(SpiceError::Malformed("SPK state segment is too short"))?)?;
    if !n_word.is_finite() || n_word < 1.0 || n_word.fract() != 0.0 || n_word > MAX_TABLE_ENTRIES as f64 {
        return Err(SpiceError::Malformed("invalid SPK state count"));
    }
    let n = n_word as usize;
    if !control.is_finite() || control < 1.0 || control.fract() != 0.0 || control > MAX_TYPE9_POINTS as f64 {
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
    let start = centred_window(&epochs, window, et).ok_or(SpiceError::Malformed("SPK interpolation window"))?;
    let times = epochs.get(start..start + window).ok_or(SpiceError::Malformed("SPK interpolation window"))?;
    let mut components = [[0.0_f64; MAX_TYPE9_POINTS]; 6];
    for offset in 0..window {
        for (component, column) in components.iter_mut().enumerate() {
            let value = words(6 * (start + offset) + component)?;
            if let Some(slot) = column.get_mut(offset) {
                *slot = value;
            }
        }
    }
    let column = |component: usize| components.get(component).and_then(|values| values.get(..window)).unwrap_or(&[]);
    let failed = || SpiceError::Malformed("SPK interpolation failed");
    let mut out = [0.0_f64; 6];
    if segment.data_type == 13 {
        for axis in 0..3 {
            let (position, velocity) = hermite_with_derivative(times, column(axis), column(axis + 3), et).ok_or_else(failed)?;
            out[axis] = position;
            out[axis + 3] = velocity;
        }
    } else {
        for (component, slot) in out.iter_mut().enumerate() {
            *slot = lagrange(times, column(component), et).ok_or_else(failed)?;
        }
    }
    let state = SpkState { position_km: Vec3::new(out[0], out[1], out[2]), velocity_km_s: Vec3::new(out[3], out[4], out[5]), frame: segment.frame };
    Ok((state, n, window, start))
}

fn chebyshev(words: &impl Fn(usize) -> Result<f64, SpiceError>, offset: usize, count: usize, tau: f64) -> Result<f64, SpiceError> {
    if count == 0 {
        return Err(SpiceError::Malformed("empty Chebyshev coefficients"));
    }
    let mut t0 = 1.0;
    let mut t1 = tau;
    let mut sum = words(offset)?;
    if count > 1 {
        sum += words(offset + 1)? * t1;
    }
    for index in 2..count {
        let t2 = 2.0 * tau * t1 - t0;
        sum += words(offset + index)? * t2;
        t0 = t1;
        t1 = t2;
    }
    Ok(sum)
}

// ---------- binary PCK ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PckSegment {
    pub start_et: f64,
    pub stop_et: f64,
    pub body: i32,
    pub frame: i32,
    pub data_type: i32,
    pub begin_word: i32,
    pub end_word: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PckState {
    /// Body-fixed to inertial rotation as (w, x, y, z).
    pub quaternion: [f64; 4],
    pub euler_angles_rad: [f64; 3],
    pub euler_rates_rad_s: [f64; 3],
    pub frame: i32,
}

#[derive(Clone, Debug)]
pub struct BinaryPck {
    bytes: Vec<u8>,
    segments: Vec<PckSegment>,
}

impl BinaryPck {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        let (nd, ni, raw) = parse_daf(&bytes, b"DAF/PCK ")?;
        if nd != 2 || ni != 5 {
            return Err(SpiceError::Unsupported("binary PCK summaries must have ND=2, NI=5"));
        }
        let mut segments = Vec::with_capacity(raw.len());
        for summary in raw {
            let body = *summary.ints.first().ok_or(SpiceError::Malformed("PCK summary body"))?;
            let frame = *summary.ints.get(1).ok_or(SpiceError::Malformed("PCK summary frame"))?;
            let data_type = *summary.ints.get(2).ok_or(SpiceError::Malformed("PCK summary type"))?;
            validate_words(&bytes, summary.begin_word, summary.end_word)?;
            segments.push(PckSegment {
                start_et: summary.start_et,
                stop_et: summary.stop_et,
                body,
                frame,
                data_type,
                begin_word: summary.begin_word,
                end_word: summary.end_word,
            });
        }
        Ok(Self { bytes, segments })
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        Self::parse(std::fs::read(path).map_err(|error| SpiceError::Io(error.to_string()))?)
    }

    pub fn segments(&self) -> &[PckSegment] {
        &self.segments
    }

    pub fn orientation_at(&self, body: i32, frame: i32, et: f64) -> Result<PckState, SpiceError> {
        if !et.is_finite() {
            return Err(SpiceError::Malformed("non-finite query time"));
        }
        let mut found = false;
        for segment in &self.segments {
            if segment.body != body || segment.frame != frame {
                continue;
            }
            found = true;
            if et >= segment.start_et && et <= segment.stop_et {
                return self.evaluate(segment, et);
            }
        }
        if found { Err(SpiceError::OutOfRange) } else { Err(SpiceError::NoSegment { target: body, center: frame }) }
    }

    fn evaluate(&self, segment: &PckSegment, et: f64) -> Result<PckState, SpiceError> {
        if segment.data_type != 2 && segment.data_type != 3 {
            return Err(SpiceError::Unsupported("only binary PCK types 2 and 3 are implemented"));
        }
        let total = (segment.end_word - segment.begin_word + 1) as usize;
        if total < 8 {
            return Err(SpiceError::Malformed("binary PCK segment is too short"));
        }
        let word = |index: usize| word_f64(&self.bytes, segment.begin_word + index as i32);
        let init = word(total - 4)?;
        let intlen = word(total - 3)?;
        let rsize = word(total - 2)?;
        let n = word(total - 1)?;
        if !rsize.is_finite()
            || rsize.fract() != 0.0
            || rsize < if segment.data_type == 2 { 5.0 } else { 8.0 }
            || !n.is_finite()
            || n.fract() != 0.0
            || n <= 0.0
            || n > MAX_TABLE_ENTRIES as f64
            || !intlen.is_finite()
            || intlen <= 0.0
        {
            return Err(SpiceError::Malformed("invalid binary PCK directory"));
        }
        let rsize = rsize as usize;
        let n = n as usize;
        let groups = if segment.data_type == 2 { 3 } else { 6 };
        if rsize.checked_mul(n).is_none_or(|records| records + 4 > total) || (rsize - 2) % groups != 0 {
            return Err(SpiceError::Malformed("binary PCK record layout is invalid"));
        }
        let index = ((et - init) / intlen).floor();
        if !index.is_finite() || index < 0.0 || index >= n as f64 {
            return Err(SpiceError::OutOfRange);
        }
        let index = index as usize;
        let record = index * rsize;
        let mid = word(record)?;
        let radius = word(record + 1)?;
        if !radius.is_finite() || radius <= 0.0 {
            return Err(SpiceError::Malformed("invalid binary PCK record radius"));
        }
        let tau = (et - mid) / radius;
        if !(-1.0 - 1e-9..=1.0 + 1e-9).contains(&tau) {
            return Err(SpiceError::OutOfRange);
        }
        let per_coordinate = (rsize - 2) / groups;
        let ra = chebyshev(&word, record + 2, per_coordinate, tau)?;
        let dec = chebyshev(&word, record + 2 + per_coordinate, per_coordinate, tau)?;
        let w = chebyshev(&word, record + 2 + 2 * per_coordinate, per_coordinate, tau)?;
        let (dra, ddec, dw) = if segment.data_type == 2 {
            (
                chebyshev_derivative(&word, record + 2, per_coordinate, tau)? / radius,
                chebyshev_derivative(&word, record + 2 + per_coordinate, per_coordinate, tau)? / radius,
                chebyshev_derivative(&word, record + 2 + 2 * per_coordinate, per_coordinate, tau)? / radius,
            )
        } else {
            (
                chebyshev(&word, record + 2 + 3 * per_coordinate, per_coordinate, tau)?,
                chebyshev(&word, record + 2 + 4 * per_coordinate, per_coordinate, tau)?,
                chebyshev(&word, record + 2 + 5 * per_coordinate, per_coordinate, tau)?,
            )
        };
        let angles = [ra.to_radians(), dec.to_radians(), w.to_radians()];
        Ok(PckState {
            quaternion: euler_to_quaternion(angles[0], angles[1], angles[2]),
            euler_angles_rad: angles,
            euler_rates_rad_s: [dra.to_radians(), ddec.to_radians(), dw.to_radians()],
            frame: segment.frame,
        })
    }
}

fn chebyshev_derivative(words: &impl Fn(usize) -> Result<f64, SpiceError>, offset: usize, count: usize, tau: f64) -> Result<f64, SpiceError> {
    if count == 0 {
        return Err(SpiceError::Malformed("empty Chebyshev coefficients"));
    }
    if count == 1 {
        return Ok(0.0);
    }
    let mut t0 = 1.0;
    let mut t1 = tau;
    let mut d0 = 0.0;
    let mut d1 = 1.0;
    let mut sum = words(offset + 1)?;
    for index in 2..count {
        let t2 = 2.0 * tau * t1 - t0;
        let d2 = 2.0 * t1 + 2.0 * tau * d1 - d0;
        sum += words(offset + index)? * d2;
        t0 = t1;
        t1 = t2;
        d0 = d1;
        d1 = d2;
    }
    Ok(sum)
}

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

fn euler_to_quaternion(ra: f64, dec: f64, w: f64) -> [f64; 4] {
    let qz_ra = quat_axis(Vec3::new(0.0, 0.0, 1.0), ra + std::f64::consts::FRAC_PI_2);
    let qx_dec = quat_axis(Vec3::new(1.0, 0.0, 0.0), std::f64::consts::FRAC_PI_2 - dec);
    let qz_w = quat_axis(Vec3::new(0.0, 0.0, 1.0), w);
    normalize_quaternion(quat_multiply(quat_multiply(qz_ra, qx_dec), qz_w)).unwrap_or([1.0, 0.0, 0.0, 0.0])
}

// ---------- spacecraft clock (SCLK) ----------

#[derive(Clone, Debug, PartialEq)]
pub struct SclkPartition {
    pub code: String,
    pub ticks_per_second: f64,
    pub offset_s: f64,
    pub start_tick: f64,
    pub stop_tick: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Sclk {
    pub kernel_id: String,
    pub data_type: Option<i32>,
    partitions: Vec<SclkPartition>,
}

impl Sclk {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let (arrays, strings) = parse_assignments(text)?;
        let kernel_id = strings.get("SCLK_KERNEL_ID").map(|value| unquote(value)).unwrap_or_default();
        let data_type = arrays
            .get("SCLK_DATA_TYPE")
            .and_then(|values| values.first())
            .and_then(|value| if value.fract() == 0.0 && value.is_finite() { Some(*value as i32) } else { None });
        let mut prefixes = std::collections::BTreeSet::new();
        for key in arrays.keys().chain(strings.keys()) {
            let Some(rest) = key.strip_prefix("SCLK") else {
                continue;
            };
            if let Some(position) = rest.find('_') {
                prefixes.insert(format!("SCLK{}", &rest[..position]));
            }
        }
        let mut partitions = Vec::new();
        for prefix in prefixes {
            let code = strings.get(&format!("{prefix}_CODE")).map(|value| unquote(value)).unwrap_or_else(|| prefix.clone());
            let ticks_per_second = arrays.get(&format!("{prefix}_TICKS_PER_SECOND")).and_then(|values| values.first()).copied();
            let Some(ticks_per_second) = ticks_per_second else {
                continue;
            };
            if !ticks_per_second.is_finite() || ticks_per_second <= 0.0 {
                return Err(SpiceError::Malformed("SCLK ticks per second must be positive"));
            }
            let offsets = arrays.get(&format!("{prefix}_OFFSETS")).cloned().unwrap_or_else(|| vec![0.0]);
            let starts = arrays.get(&format!("{prefix}_PARTITION_START")).cloned().unwrap_or_default();
            let stops = arrays.get(&format!("{prefix}_PARTITION_END")).cloned().unwrap_or_default();
            let count = offsets.len().max(starts.len()).max(stops.len()).max(1);
            for index in 0..count {
                let offset_s = offsets.get(index).copied().unwrap_or(0.0);
                let start_tick = starts.get(index).copied().unwrap_or(f64::NEG_INFINITY);
                let stop_tick = stops.get(index).copied().unwrap_or(f64::INFINITY);
                if !offset_s.is_finite() || stop_tick < start_tick {
                    return Err(SpiceError::Malformed("invalid SCLK partition"));
                }
                partitions.push(SclkPartition { code: code.clone(), ticks_per_second, offset_s, start_tick, stop_tick });
            }
        }
        if partitions.is_empty() {
            return Err(SpiceError::Malformed("no SCLK partitions"));
        }
        Ok(Self { kernel_id, data_type, partitions })
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        Self::parse(&std::fs::read_to_string(path).map_err(|error| SpiceError::Io(error.to_string()))?)
    }

    pub fn partitions(&self) -> &[SclkPartition] {
        &self.partitions
    }

    pub fn tick_to_et(&self, ticks: f64) -> Result<f64, SpiceError> {
        self.tick_to_et_for(ticks, None)
    }

    pub fn tick_to_et_for(&self, ticks: f64, code: Option<&str>) -> Result<f64, SpiceError> {
        if !ticks.is_finite() {
            return Err(SpiceError::Malformed("non-finite SCLK tick"));
        }
        for partition in &self.partitions {
            if code.is_some_and(|wanted| wanted != partition.code) {
                continue;
            }
            if ticks >= partition.start_tick && ticks <= partition.stop_tick {
                return Ok(ticks / partition.ticks_per_second + partition.offset_s);
            }
        }
        Err(SpiceError::OutOfRange)
    }

    pub fn et_to_tick(&self, et: f64) -> Result<f64, SpiceError> {
        self.et_to_tick_for(et, None)
    }

    pub fn et_to_tick_for(&self, et: f64, code: Option<&str>) -> Result<f64, SpiceError> {
        if !et.is_finite() {
            return Err(SpiceError::Malformed("non-finite ET"));
        }
        for partition in &self.partitions {
            if code.is_some_and(|wanted| wanted != partition.code) {
                continue;
            }
            let start_et = partition.start_tick / partition.ticks_per_second + partition.offset_s;
            let stop_et = partition.stop_tick / partition.ticks_per_second + partition.offset_s;
            if et >= start_et && et <= stop_et {
                return Ok((et - partition.offset_s) * partition.ticks_per_second);
            }
        }
        Err(SpiceError::OutOfRange)
    }
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches('\'').trim().to_string()
}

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
    pub angular_velocity_rad_s: [f64; 3],
    pub frame: i32,
}

#[derive(Clone, Debug)]
pub struct Ck {
    bytes: Vec<u8>,
    segments: Vec<CkSegment>,
}

impl Ck {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        let (nd, ni, raw) = parse_daf(&bytes, b"DAF/CK  ")?;
        if nd != 2 || ni != 5 {
            return Err(SpiceError::Unsupported("CK summaries must have ND=2, NI=5"));
        }
        let mut segments = Vec::with_capacity(raw.len());
        for summary in raw {
            let instrument = *summary.ints.first().ok_or(SpiceError::Malformed("CK summary instrument"))?;
            let frame = *summary.ints.get(1).ok_or(SpiceError::Malformed("CK summary frame"))?;
            let data_type = *summary.ints.get(2).ok_or(SpiceError::Malformed("CK summary type"))?;
            validate_words(&bytes, summary.begin_word, summary.end_word)?;
            segments.push(CkSegment {
                start_et: summary.start_et,
                stop_et: summary.stop_et,
                instrument,
                frame,
                data_type,
                begin_word: summary.begin_word,
                end_word: summary.end_word,
            });
        }
        Ok(Self { bytes, segments })
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        Self::parse(std::fs::read(path).map_err(|error| SpiceError::Io(error.to_string()))?)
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
        let word = |index: usize| word_f64(&self.bytes, segment.begin_word + index as i32);
        match segment.data_type {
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
                                angular_velocity_rad_s: [omega.x, omega.y, omega.z],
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
                                angular_velocity_rad_s: [omega.x, omega.y, omega.z],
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
                if n == 0 {
                    return Err(SpiceError::Malformed("empty CK type 3 segment"));
                }
                let mut records = Vec::with_capacity(n);
                for index in 0..n {
                    let record = index * 5;
                    let time = Self::tick_to_et(word(record)?, sclk, code)?;
                    records.push((time, normalize_quaternion([word(record + 1)?, word(record + 2)?, word(record + 3)?, word(record + 4)?])?));
                }
                if et < records[0].0 || et > records[n - 1].0 {
                    return Err(SpiceError::OutOfRange);
                }
                let start = records.iter().position(|(time, _)| *time >= et).unwrap_or(n - 1);
                if start == 0 {
                    return Ok(CkState { quaternion: records[0].1, angular_velocity_rad_s: [0.0; 3], frame: segment.frame });
                }
                let (t0, q0) = records[start - 1];
                let (t1, q1) = records[start];
                let dt = t1 - t0;
                if dt <= 0.0 {
                    return Err(SpiceError::Malformed("non-increasing CK times"));
                }
                let fraction = (et - t0) / dt;
                let dot = 4.0_f64.min(q0.iter().zip(q1.iter()).map(|(a, b)| a * b).sum::<f64>().abs());
                let theta = dot.clamp(-1.0, 1.0).acos();
                let weight0 = ((1.0 - fraction) * theta).sin() / theta.sin().max(1e-15);
                let weight1 = (fraction * theta).sin() / theta.sin().max(1e-15);
                let quaternion = normalize_quaternion([
                    q0[0] * weight0 + q1[0] * weight1,
                    q0[1] * weight0 + q1[1] * weight1,
                    q0[2] * weight0 + q1[2] * weight1,
                    q0[3] * weight0 + q1[3] * weight1,
                ])?;
                Ok(CkState { quaternion, angular_velocity_rad_s: [0.0; 3], frame: segment.frame })
            }
            _ => Err(SpiceError::Unsupported("only CK types 2 and 3 are implemented")),
        }
    }
}

// ---------- text kernels ----------

#[derive(Clone, Debug, Default)]
pub struct TextPck {
    values: HashMap<String, f64>,
    arrays: HashMap<String, Vec<f64>>,
}

impl TextPck {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let (arrays, _) = parse_assignments(text)?;
        let mut pck = Self::default();
        for (name, values) in arrays {
            if let Some(first) = values.first() {
                pck.values.insert(name.clone(), *first);
            }
            pck.arrays.insert(name, values);
        }
        Ok(pck)
    }

    pub fn value(&self, name: &str) -> Option<f64> {
        self.values.get(name).copied()
    }

    pub fn array(&self, name: &str) -> Option<&[f64]> {
        self.arrays.get(name).map(Vec::as_slice)
    }

    pub fn radii(&self, body: i32) -> Option<[f64; 3]> {
        let values = self.arrays.get(&format!("BODY{body}_RADII"))?;
        if values.len() < 3 {
            return None;
        }
        Some([values[0], values[1], values[2]])
    }
}

#[derive(Clone, Debug, Default)]
pub struct Lsk {
    values: HashMap<String, Vec<f64>>,
    leap_seconds: Vec<LskLeap>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LskLeap {
    pub effective_utc_unix: i64,
    pub tai_minus_utc: i32,
}

impl Lsk {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let (values, strings) = parse_assignments(text)?;
        let leap_seconds = strings.get("DELTET/DELTA_AT").map(|value| parse_lsk_leaps(value)).transpose()?.unwrap_or_default();
        Ok(Self { values, leap_seconds })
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
        self.leap_seconds.len() == stkcraft_time::leap_transitions().len()
            && self
                .leap_seconds
                .iter()
                .zip(stkcraft_time::leap_transitions())
                .all(|(entry, (unix, offset))| entry.effective_utc_unix == *unix && entry.tai_minus_utc == *offset)
    }

    pub fn time_model(&self) -> Result<stkcraft_time::SpiceTimeModel, SpiceError> {
        let scalar = |name: &str| {
            self.values
                .get(name)
                .filter(|values| values.len() == 1)
                .and_then(|values| values.first())
                .copied()
                .ok_or(SpiceError::Malformed("LSK time parameter missing or malformed"))
        };
        let mean =
            self.values.get("DELTET/M").filter(|values| values.len() == 2).ok_or(SpiceError::Malformed("LSK mean anomaly missing or malformed"))?;
        stkcraft_time::SpiceTimeModel::new(
            scalar("DELTET/DELTA_T_A")?,
            scalar("DELTET/K")?,
            scalar("DELTET/EB")?,
            *mean.first().ok_or(SpiceError::Malformed("LSK mean anomaly missing"))?,
            *mean.get(1).ok_or(SpiceError::Malformed("LSK mean rate missing"))?,
        )
        .map_err(|_| SpiceError::Malformed("invalid LSK time model"))
    }
}

fn parse_lsk_leaps(value: &str) -> Result<Vec<LskLeap>, SpiceError> {
    const MAX_LEAPS: usize = 128;
    let content = value.trim().trim_start_matches('(').trim_end_matches(')');
    let tokens: Vec<_> =
        content.split(|ch: char| ch.is_ascii_whitespace() || ch == ',').filter(|token| !token.is_empty()).take(MAX_LEAPS * 2 + 1).collect();
    if tokens.is_empty() || tokens.len() > MAX_LEAPS * 2 || tokens.len() % 2 != 0 {
        return Err(SpiceError::Malformed("invalid LSK leap-second table"));
    }
    let mut leaps: Vec<LskLeap> = Vec::with_capacity(tokens.len() / 2);
    for pair in tokens.chunks_exact(2) {
        let offset = pair
            .first()
            .and_then(|value| value.replace(['D', 'd'], "E").parse::<f64>().ok())
            .filter(|value| value.is_finite() && value.fract() == 0.0 && (0.0..=100.0).contains(value))
            .ok_or(SpiceError::Malformed("invalid LSK leap offset"))? as i32;
        let date = pair.get(1).and_then(|value| value.strip_prefix('@')).ok_or(SpiceError::Malformed("invalid LSK leap date"))?;
        let mut parts = date.split('-');
        let year = parts.next().and_then(|value| value.parse::<i32>().ok()).ok_or(SpiceError::Malformed("invalid LSK leap year"))?;
        let month = match parts.next().map(str::to_ascii_uppercase).as_deref() {
            Some("JAN") => 1,
            Some("FEB") => 2,
            Some("MAR") => 3,
            Some("APR") => 4,
            Some("MAY") => 5,
            Some("JUN") => 6,
            Some("JUL") => 7,
            Some("AUG") => 8,
            Some("SEP") => 9,
            Some("OCT") => 10,
            Some("NOV") => 11,
            Some("DEC") => 12,
            _ => return Err(SpiceError::Malformed("invalid LSK leap month")),
        };
        let day = parts
            .next()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|_| parts.next().is_none())
            .ok_or(SpiceError::Malformed("invalid LSK leap day"))?;
        let effective = stkcraft_time::utc_date(year, month, day).map_err(|_| SpiceError::Malformed("invalid LSK leap date"))?.timestamp();
        if let Some(previous) = leaps.last() {
            if effective <= previous.effective_utc_unix || (offset - previous.tai_minus_utc).abs() != 1 {
                return Err(SpiceError::Malformed("unordered or invalid LSK leap transition"));
            }
        }
        leaps.push(LskLeap { effective_utc_unix: effective, tai_minus_utc: offset });
    }
    Ok(leaps)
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

fn parse_assignments(text: &str) -> Result<AssignmentMaps, SpiceError> {
    // Bounded independently of the caller; text kernels must never allocate like SPKs.
    const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;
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
            // Date-valued LSK assignments remain opaque: they are not converted into
            // fabricated numbers, and LSK currently exposes no leap-table API.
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
                let content = value.trim().trim_start_matches('(').trim_end_matches(')');
                for token in content.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|part| !part.is_empty()) {
                    if !token.starts_with('@') && token.replace(['D', 'd'], "E").parse::<f64>().ok().filter(|number| number.is_finite()).is_none() {
                        return Err(SpiceError::Malformed("invalid date kernel value"));
                    }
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
/// body-fixed attitude is reused from [`BodyFrame`].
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
mod tests {
    use super::*;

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
        let file = SpkStorage::File(Arc::new(FileSource::open(&path).unwrap()));
        let owned = SpkStorage::Owned(bytes.to_vec());
        let check = |result: Result<(usize, usize, Vec<RawSummary>), SpiceError>| match expected {
            Ok(count) => assert_eq!(result.unwrap().2.len(), count),
            Err(reason) => assert!(matches!(result, Err(SpiceError::Malformed(message)) if message == reason)),
        };
        check(parse_daf(bytes, b"DAF/SPK "));
        check(parse_daf_source(&owned, b"DAF/SPK "));
        check(parse_daf_source(&file, b"DAF/SPK "));
        drop(file);
        let _ = std::fs::remove_file(path);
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

    #[test]
    fn binary_pck_type2_quaternion() {
        let data = [0.0, 1000.0, 10.0, 20.0, 30.0, 0.0, 2000.0, 5.0, 1.0];
        let start = -2000.0;
        let stop = 2000.0;
        let bytes = build_daf(b"DAF/PCK ", 5, &[31008, 1, 2], &data, start, stop);
        let pck = BinaryPck::parse(bytes).unwrap();
        let state = pck.orientation_at(31008, 1, 0.0).unwrap();
        assert_eq!(state.frame, 1);
        assert!((state.euler_angles_rad[0] - 10.0_f64.to_radians()).abs() < 1e-12);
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
        let pck = BinaryPck::parse(bytes).unwrap();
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
    fn binary_ck_type2_and_type3() {
        let mut type2 = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.1, 1.0, 0.0, 10.0];
        type2.truncate(10);
        let bytes = build_daf(b"DAF/CK  ", 5, &[5, 1, 2], &type2, 0.0, 10.0);
        let ck = Ck::parse(bytes).unwrap();
        let state = ck.quaternion_at(5, 1, 5.0).unwrap();
        assert_eq!(state.frame, 1);
        assert!((state.angular_velocity_rad_s[2] - 0.1).abs() < 1e-12);

        let type3 = [0.0, 0.0, 0.0, 0.0, 1.0, 10.0, 0.0, 0.0, 1.0, 0.0];
        let bytes = build_daf(b"DAF/CK  ", 5, &[5, 1, 3], &type3, 0.0, 10.0);
        let ck = Ck::parse(bytes).unwrap();
        let state = ck.quaternion_at(5, 1, 5.0).unwrap();
        assert!((state.quaternion[2].abs() - 0.5_f64.sqrt()).abs() < 1e-9);
        assert!(ck.quaternion_at(5, 1, 20.0).is_err());
    }

    #[test]
    #[ignore = "local NAIF kernels are not a CI dependency"]
    fn local_moon_bpc_smoke() {
        let path = Path::new("kernels/naif/moon_pa_de440_200625.bpc");
        if !path.exists() {
            return;
        }
        let pck = BinaryPck::from_path(path).unwrap();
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
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
        for name in ["de440s.bsp", "sat441.bsp"] {
            let spk = Spk::from_path(&root.join(name)).unwrap();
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
        let path = Path::new("kernels/naif/de440s.bsp");
        if !path.exists() {
            return;
        }
        let spk = Spk::from_path(path).unwrap();
        let state = spk_body_state(&spk, BodyId::Earth, Origin::Ssb, Epoch::from_tai_nanoseconds(800_000_000_000_000_000)).unwrap();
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
        let earth_path = Path::new("kernels/naif/de440s.bsp");
        let jupiter_path = Path::new("kernels/naif/jup365.bsp");
        if !earth_path.exists() || !jupiter_path.exists() {
            return;
        }
        let earth = Spk::from_path(earth_path).unwrap();
        let jupiter = Spk::from_path(jupiter_path).unwrap();
        let kernels = [&earth, &jupiter];
        let set = SpkSet::new(&kernels);
        let tai = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let earth_ssb = set.body_state(BodyId::Earth, Origin::Ssb, tai).unwrap();
        let au = earth_ssb.position_icrf_km.norm() / 149_597_870.7;
        assert!((0.97..1.03).contains(&au), "Earth-SSB distance = {au} AU");
        let et = stkcraft_time::tdb_seconds_since_j2000(tai);
        let jupiter_ssb = set.state_between(599, 0, et).or_else(|_| set.state_between(5, 0, et)).unwrap();
        assert!(jupiter_ssb.position_km.norm() > 3.0 * 149_597_870.7);
    }
    #[test]
    fn spk_j2000_frames_are_rotated_to_icrf_and_other_frames_rejected() {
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
        let mapped = Spk::from_path(&path).unwrap();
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
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif/de440s.bsp");
        let expected = "c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2";
        let verified = Spk::from_verified_path(&path, expected).unwrap();
        let ordinary = Spk::from_path(&path).unwrap();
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
        let records = |run: &dyn Fn()| -> Vec<Value> {
            let sink = Arc::new(Capture::default());
            let guard = stkcraft_trace::install(sink.clone());
            run();
            drop(guard);
            sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ephem::spice::evaluate_states").cloned().collect()
        };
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

    #[test]
    #[ignore = "local NAIF kernels are not a CI dependency"]
    fn local_de440s_smoke() {
        let path = Path::new("kernels/naif/de440s.bsp");
        if !path.exists() {
            return;
        }
        let spk = Spk::from_path(path).unwrap();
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
    #[ignore = "local NAIF kernels are not a CI dependency"]
    fn local_de440s_and_jup365_trajectory_smoke() {
        for path in [Path::new("kernels/naif/de440s.bsp"), Path::new("kernels/naif/jup365.bsp")] {
            if !path.exists() {
                continue;
            }
            let spk = Spk::from_path(path).unwrap();
            assert!(spk.is_file_backed(), "{} must use random file access", path.display());
            let Some(segment) = spk.segments().first().copied() else { continue };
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
        assert!((state.angular_velocity_rad_s[2] - 0.1).abs() < 1e-12);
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
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
        let gm = TextPck::parse(&std::fs::read_to_string(root.join("gm_de440.tpc")).unwrap()).unwrap();
        assert!((gm.value("BODY399_GM").unwrap() - 398_600.435_507_022_66).abs() < 1e-9);
        assert!((gm.value("BODY301_GM").unwrap() - 4_902.800_118_457_55).abs() < 1e-9);
        let shape = TextPck::parse(&std::fs::read_to_string(root.join("pck00011.tpc")).unwrap()).unwrap();
        assert_eq!(shape.radii(499), Some([3396.19, 3396.19, 3376.2]));
        let lsk = Lsk::parse(&std::fs::read_to_string(root.join("naif0012.tls")).unwrap()).unwrap();
        assert_eq!(lsk.delta_t_a(), Some(32.184));
    }
}
