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
use stkcraft_time::{TaiSeconds, tdb_from_tai};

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
/// Seconds from the `TaiSeconds` epoch to the SPICE J2000 TDB epoch.
// TDB readings share the TAI timeline's epoch at 2000-01-01 00:00 UTC,
// when the corresponding TAI clock read 00:00:32.
pub const J2000_TDB_OFFSET_SECONDS: f64 = 43_200.0 - 32.0;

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
        let __trace = stkcraft_trace::begin("ephem::spice::FileSource::open", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let file = File::open(path).map_err(|error| SpiceError::Io(error.to_string()))?;
            let len = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?.len();
            Ok(Self { file: Mutex::new(file), len, verified: None })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","bytes":v.len,"verified":v.verified.is_some()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    fn from_verified_file(mut file: File, expected: &str) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::FileSource::from_verified_file",
            || serde_json::json!({"expected_sha256":if expected.len()==64 && expected.bytes().all(|b|b.is_ascii_hexdigit()){Some(expected)}else{None},"path_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","bytes":v.len,"verified":v.verified.is_some()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

impl std::fmt::Debug for FileSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let __trace = stkcraft_trace::begin("ephem::spice::FileSource::fmt", || serde_json::json!({"bytes":self.len}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| formatter.debug_struct("FileSource").field("len", &self.len).finish())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"}})
        });
        __result
    }
}

impl SpkStorage {
    fn len(&self) -> u64 {
        let __trace = stkcraft_trace::begin("ephem::spice::SpkStorage::len", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::Owned(bytes) => bytes.len() as u64,
            Self::File(source) => source.len,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"bytes":value})
        });
        __result
    }

    fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<(), SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::SpkStorage::read_at", || serde_json::json!({"offset":offset,"bytes_requested":out.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => serde_json::json!({"status":"ok","bytes_read":out.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

// The bounded cache belongs to one parsing/evaluation operation, never to the open file:
// a later state query must read and authenticate the relevant disk blocks again.
type VerifiedCache = Option<(u64, Vec<u8>)>;

fn read_verified_at(source: &FileSource, offset: u64, out: &mut [u8], cache: &mut VerifiedCache) -> Result<(), SpiceError> {
    let __trace = stkcraft_trace::begin(
        "ephem::spice::read_verified_at",
        || serde_json::json!({"source_bytes":source.len,"offset":offset,"bytes_requested":out.len(),"cache_present":cache.is_some()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok","bytes_read":out.len()}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

struct CachedSpkReader<'a> {
    storage: &'a SpkStorage,
    cache: RefCell<VerifiedCache>,
}
impl<'a> CachedSpkReader<'a> {
    fn new(storage: &'a SpkStorage) -> Self {
        let __trace = stkcraft_trace::begin("ephem::spice::CachedSpkReader::new", || serde_json::json!({"bytes":storage.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { storage, cache: RefCell::new(None) })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"ready":true})
        });
        __result
    }
    fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<(), SpiceError> {
        let __trace =
            stkcraft_trace::begin("ephem::spice::CachedSpkReader::read_at", || serde_json::json!({"offset":offset,"bytes_requested":out.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self.storage {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => serde_json::json!({"status":"ok","bytes_read":out.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
    fn read_i32(&self, offset: usize) -> Result<i32, SpiceError> {
        stkcraft_trace::function(
            "CachedSpkReader::read_i32",
            || serde_json::json!({"offset_bytes":offset}),
            || {
                let mut bytes = [0; 4];
                self.read_at(offset as u64, &mut bytes)?;
                Ok(i32::from_le_bytes(bytes))
            },
            |value| match value {
                Ok(v) => serde_json::json!({"result":"ok","value":v}),
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }
    fn read_f64(&self, offset: usize) -> Result<f64, SpiceError> {
        stkcraft_trace::function(
            "CachedSpkReader::read_f64",
            || serde_json::json!({"offset_bytes":offset}),
            || {
                let mut bytes = [0; 8];
                self.read_at(offset as u64, &mut bytes)?;
                let value = f64::from_le_bytes(bytes);
                if value.is_finite() { Ok(value) } else { Err(SpiceError::Malformed("non-finite double")) }
            },
            |value| match value {
                Ok(v) => serde_json::json!({"result":"ok","value":v}),
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }
    fn read_word(&self, word: i32) -> Result<f64, SpiceError> {
        stkcraft_trace::function(
            "CachedSpkReader::read_word",
            || serde_json::json!({"word_address":word}),
            || {
                if word <= 0 {
                    return Err(SpiceError::Malformed("word address out of range"));
                }
                let offset = (word as usize - 1).checked_mul(8).ok_or(SpiceError::Malformed("word offset overflow"))?;
                self.read_f64(offset)
            },
            |value| match value {
                Ok(v) => serde_json::json!({"result":"ok","value":v}),
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }
}

impl std::fmt::Debug for SpkStorage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let __trace = stkcraft_trace::begin("ephem::spice::SpkStorage::fmt", || serde_json::json!({"bytes":self.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::Owned(bytes) => formatter.debug_tuple("Owned").field(&bytes.len()).finish(),
            Self::File(source) => formatter.debug_tuple("File").field(&source.len).finish(),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"}})
        });
        __result
    }
}

#[derive(Clone, Debug)]
pub struct Spk {
    storage: SpkStorage,
    segments: Vec<SpkSegment>,
}

fn read_i32(bytes: &[u8], offset: usize) -> Result<i32, SpiceError> {
    stkcraft_trace::function(
        "ephem::spice::read_i32",
        || serde_json::json!({"offset":offset}),
        || {
            let slice = bytes.get(offset..offset + 4).ok_or(SpiceError::Malformed("truncated integer"))?;
            let mut array = [0u8; 4];
            array.copy_from_slice(slice);
            Ok(i32::from_le_bytes(array))
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","value":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
}

fn read_f64(bytes: &[u8], offset: usize) -> Result<f64, SpiceError> {
    stkcraft_trace::function(
        "ephem::spice::read_f64",
        || serde_json::json!({"offset":offset}),
        || {
            let slice = bytes.get(offset..offset + 8).ok_or(SpiceError::Malformed("truncated double"))?;
            let mut array = [0u8; 8];
            array.copy_from_slice(slice);
            let value = f64::from_le_bytes(array);
            if value.is_finite() { Ok(value) } else { Err(SpiceError::Malformed("non-finite double")) }
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
}

fn record_offset(record: i32) -> Result<usize, SpiceError> {
    stkcraft_trace::function(
        "ephem::spice::record_offset",
        || serde_json::json!({"record":record}),
        || {
            if record <= 0 || record as usize > MAX_RECORDS {
                return Err(SpiceError::Malformed("record number out of range"));
            }
            (record as usize - 1).checked_mul(RECORD_BYTES).ok_or(SpiceError::Malformed("record offset overflow"))
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","value":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
}

fn word_f64(bytes: &[u8], word: i32) -> Result<f64, SpiceError> {
    stkcraft_trace::function(
        "ephem::spice::word_f64",
        || serde_json::json!({"word":word,"bytes":bytes.len()}),
        || {
            if word <= 0 {
                return Err(SpiceError::Malformed("word address out of range"));
            }
            let offset = (word as usize - 1).checked_mul(8).ok_or(SpiceError::Malformed("word offset overflow"))?;
            read_f64(bytes, offset)
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
}

struct RawSummary {
    start_et: f64,
    stop_et: f64,
    ints: Vec<i32>,
    begin_word: i32,
    end_word: i32,
}

fn check_summary_record(visited: &mut HashSet<i32>, record: i32, total: usize, count: usize, summary_size: usize) -> Result<(), SpiceError> {
    let __trace = stkcraft_trace::begin(
        "ephem::spice::check_summary_record",
        || serde_json::json!({"record":record,"total":total,"count":count,"summary_size":summary_size,"visited":visited.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok","visited":visited.len()}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn next_summary_record(next: f64) -> Result<i32, SpiceError> {
    stkcraft_trace::function(
        "ephem::spice::next_summary_record",
        || serde_json::json!({"next":stkcraft_trace::number(next)}),
        || {
            if !next.is_finite() || next.fract() != 0.0 || next < 0.0 || next > f64::from(i32::MAX) {
                return Err(SpiceError::Malformed("next record out of range"));
            }
            Ok(next as i32)
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","value":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
}

fn parse_daf(bytes: &[u8], magic: &[u8]) -> Result<(usize, usize, Vec<RawSummary>), SpiceError> {
    let __trace = stkcraft_trace::begin("ephem::spice::parse_daf", || serde_json::json!({"bytes":bytes.len(),"magic_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok((nd, ni, items)) => serde_json::json!({"status":"ok","nd":nd,"ni":ni,"summaries":items.len()}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn parse_daf_source(source: &SpkStorage, magic: &[u8]) -> Result<(usize, usize, Vec<RawSummary>), SpiceError> {
    let __trace = stkcraft_trace::begin("ephem::spice::parse_daf_source", || serde_json::json!({"bytes":source.len(),"magic_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok((nd, ni, items)) => serde_json::json!({"status":"ok","nd":nd,"ni":ni,"summaries":items.len()}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn validate_words_source(source: &SpkStorage, begin: i32, end: i32) -> Result<(), SpiceError> {
    stkcraft_trace::function(
        "ephem::spice::validate_words_source",
        || serde_json::json!({"begin":begin,"end":end}),
        || {
            if begin <= 0 || end < begin {
                return Err(SpiceError::Malformed("invalid word range"));
            }
            let bytes_end = (end as u64).checked_mul(8).ok_or(SpiceError::Malformed("word range overflow"))?;
            if bytes_end > source.len() {
                return Err(SpiceError::Malformed("word range extends past end of file"));
            }
            Ok(())
        },
        |value| match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
}

fn validate_words(bytes: &[u8], begin: i32, end: i32) -> Result<(), SpiceError> {
    stkcraft_trace::function(
        "ephem::spice::validate_words",
        || serde_json::json!({"bytes":bytes.len(),"begin":begin,"end":end}),
        || {
            if begin <= 0 || end < begin {
                return Err(SpiceError::Malformed("invalid word range"));
            }
            let bytes_end = (end as usize).checked_mul(8).ok_or(SpiceError::Malformed("word range overflow"))?;
            if bytes_end > bytes.len() {
                return Err(SpiceError::Malformed("word range extends past end of file"));
            }
            Ok(())
        },
        |value| match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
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
        stkcraft_trace::function(
            "SpkSet::state_between",
            || serde_json::json!({"target_naif_id":target,"center_naif_id":center,"et_tdb_s":et,"kernel_count":self.kernels.len()}),
            || self.state_between_with_sources(target, center, et).map(|(state, _)| state),
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }

    /// State and contributing kernel indices, in path order, for provenance.
    pub fn state_between_with_sources(&self, target: i32, center: i32, et: f64) -> Result<(SpkState, Vec<usize>), SpiceError> {
        stkcraft_trace::function(
            "SpkSet::state_between_with_sources",
            || serde_json::json!({"target_naif_id":target,"center_naif_id":center,"et_tdb_s":et,"kernel_count":self.kernels.len()}),
            || {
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
            },
            |value| match value {
                Ok((v, sources)) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame,"source_indices":sources})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }

    /// Body state relative to the SSB at a TAI instant, composed across every kernel in the set.
    /// Velocity is per TAI second using the time crate's unverified single-sine approximation.
    pub fn body_state(&self, body: BodyId, origin: Origin, tai: TaiSeconds) -> Result<BodyState, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::SpkSet::body_state",
            || serde_json::json!({"body":body.name(),"origin":origin.name(),"tai_seconds":stkcraft_trace::number(tai.0),"kernels":self.kernels.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if origin != Origin::Ssb {
                return Err(SpiceError::Unsupported("SPK set body_state supports only the SSB origin"));
            }
            if !tai.0.is_finite() {
                return Err(SpiceError::Malformed("non-finite TAI time"));
            }
            let et = et_from_tai(tai)?;
            let relative = self.state_between(body.naif_id(), 0, et)?;
            let tdb_rate = stkcraft_time::tdb_rate_from_tai(tai).map_err(|_| SpiceError::Malformed("TAI time is out of range"))?;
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","body":v.body.name(),"origin":v.origin.name(),"position_icrf_km":[v.position_icrf_km.x,v.position_icrf_km.y,v.position_icrf_km.z],"velocity_icrf_km_s":[v.velocity_icrf_km_s.x,v.velocity_icrf_km_s.y,v.velocity_icrf_km_s.z]})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}
impl Spk {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::Spk::parse", || serde_json::json!({"bytes":bytes.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self::from_storage(SpkStorage::Owned(bytes)))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","bytes":v.byte_len(),"segments":v.segments.len(),"verified_sha256":v.verified_sha256(),"file_backed":v.is_file_backed()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    fn from_storage(storage: SpkStorage) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::Spk::from_storage", || serde_json::json!({"bytes":storage.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","bytes":v.byte_len(),"segments":v.segments.len(),"verified_sha256":v.verified_sha256(),"file_backed":v.is_file_backed()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Open a SPK file and read it through a seek/read handle. The file is never loaded into
    /// memory as a whole; DAF summaries and the record needed for each query are read on demand.
    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::Spk::from_path", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let source = FileSource::open(path)?;
            Self::from_storage(SpkStorage::File(Arc::new(source)))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","bytes":v.byte_len(),"segments":v.segments.len(),"verified_sha256":v.verified_sha256(),"file_backed":v.is_file_backed()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Retain the same open file that a caller has inspected, without reopening its path.
    pub fn from_file(file: File) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::Spk::from_file", || serde_json::json!({"file_handle":"provided"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let len = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?.len();
            Self::from_storage(SpkStorage::File(Arc::new(FileSource { file: Mutex::new(file), len, verified: None })))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","bytes":v.byte_len(),"segments":v.segments.len(),"verified_sha256":v.verified_sha256(),"file_backed":v.is_file_backed()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Open one external file, pin its supplied SHA-256, and authenticate each block
    /// before returning bytes from it. File contents are not read into memory as a whole.
    pub fn from_verified_path(path: &Path, expected_sha256: &str) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::Spk::from_verified_path",
            || serde_json::json!({"path_redacted":true,"expected_hash_present":!expected_sha256.is_empty()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let file = File::open(path).map_err(|error| SpiceError::Io(error.to_string()))?;
            Self::from_verified_file(file, expected_sha256)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","bytes":v.byte_len(),"segments":v.segments.len(),"verified_sha256":v.verified_sha256(),"file_backed":v.is_file_backed()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Verify and retain this same open handle; path replacement cannot redirect reads.
    pub fn from_verified_file(file: File, expected_sha256: &str) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::Spk::from_verified_file",
            || serde_json::json!({"file_handle":"provided","expected_hash_present":!expected_sha256.is_empty()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let source = FileSource::from_verified_file(file, expected_sha256)?;
            Self::from_storage(SpkStorage::File(Arc::new(source)))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","bytes":v.byte_len(),"segments":v.segments.len(),"verified_sha256":v.verified_sha256(),"file_backed":v.is_file_backed()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// The verified full-file identity, or None for unverified and memory-backed sources.
    pub fn verified_sha256(&self) -> Option<&str> {
        let __trace = stkcraft_trace::begin("ephem::spice::Spk::verified_sha256", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match &self.storage {
            SpkStorage::File(source) => source.verified.as_ref().map(|verified| verified.sha256.as_str()),
            SpkStorage::Owned(_) => None,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"sha256":value})
        });
        __result
    }

    /// Length captured from the opened source. For verified files this is the length hashed;
    /// it does not establish that the path still refers to the same file or remains unchanged.
    pub fn byte_len(&self) -> u64 {
        let __trace = stkcraft_trace::begin("ephem::spice::Spk::byte_len", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.storage.len())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"bytes":value})
        });
        __result
    }

    pub fn is_file_backed(&self) -> bool {
        let __trace = stkcraft_trace::begin("ephem::spice::Spk::is_file_backed", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| matches!(self.storage, SpkStorage::File(_)))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"file_backed":value})
        });
        __result
    }

    pub fn segments(&self) -> &[SpkSegment] {
        let __trace = stkcraft_trace::begin("ephem::spice::Spk::segments", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.segments)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"segments":value.len(),"prefix":value.iter().take(16).map(|s|serde_json::json!({"target":s.target,"center":s.center,"frame":s.frame,"type":s.data_type,"start_et":s.start_et,"stop_et":s.stop_et})).collect::<Vec<_>>(),"truncated":value.len()>16})
        });
        __result
    }

    /// Inspect one explicitly identified segment, without priority selection.
    pub fn segment_state(&self, index: usize, et: f64) -> Result<SpkState, SpiceError> {
        stkcraft_trace::function(
            "Spk::segment_state",
            || serde_json::json!({"segment_index":index,"et_tdb_s":et,"kernel_sha256":self.verified_sha256()}),
            || {
                if !et.is_finite() {
                    return Err(SpiceError::Malformed("non-finite query time"));
                }
                let segment = self.segments.get(index).ok_or(SpiceError::Malformed("SPK segment index out of range"))?;
                if et < segment.start_et || et > segment.stop_et {
                    return Err(SpiceError::OutOfRange);
                }
                self.evaluate(segment, et)
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }

    pub fn state_at(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        stkcraft_trace::function(
            "Spk::state_at",
            || serde_json::json!({"target_naif_id":target,"center_naif_id":center,"et_tdb_s":et,"kernel_sha256":self.verified_sha256()}),
            || {
                if !et.is_finite() {
                    return Err(SpiceError::Malformed("non-finite query time"));
                }
                if let Some(segment) =
                    self.segments.iter().rev().find(|segment| segment.target == target && et >= segment.start_et && et <= segment.stop_et)
                {
                    if segment.center != center {
                        return Err(SpiceError::NoSegment { target, center });
                    }
                    return self.evaluate(segment, et);
                }
                let found_any = self.segments.iter().any(|segment| segment.target == target && segment.center == center);
                if found_any { Err(SpiceError::OutOfRange) } else { Err(SpiceError::NoSegment { target, center }) }
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }

    /// Compose a state between any two bodies using this kernel's segment graph.
    pub fn state_between(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        stkcraft_trace::function(
            "Spk::state_between",
            || serde_json::json!({"target_naif_id":target,"center_naif_id":center,"et_tdb_s":et,"kernel_sha256":self.verified_sha256()}),
            || {
                let kernels = [self];
                SpkSet::new(&kernels).state_between(target, center, et)
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }
    pub fn state(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        stkcraft_trace::function(
            "Spk::state",
            || serde_json::json!({"target_naif_id":target,"center_naif_id":center,"et_tdb_s":et,"kernel_sha256":self.verified_sha256()}),
            || self.state_at(target, center, et),
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }

    /// Sample a compact trajectory without reading the whole kernel. Only records needed for
    /// each sample are touched through the memory map. The sample count is bounded.
    pub fn trajectory(&self, target: i32, center: i32, start_et: f64, stop_et: f64, step_seconds: f64) -> Result<SpkTrajectory, SpiceError> {
        stkcraft_trace::function(
            "Spk::trajectory",
            || serde_json::json!({"target_naif_id":target,"center_naif_id":center,"start_et_tdb_s":start_et,"stop_et_tdb_s":stop_et,"step_s":step_seconds,"kernel_sha256":self.verified_sha256()}),
            || self.trajectory_limited(target, center, start_et, stop_et, step_seconds, MAX_TRAJECTORY_SAMPLES),
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","samples":v.samples.len(),"start_et_tdb_s":v.start_et,"stop_et_tdb_s":v.stop_et,"step_s":v.step_seconds})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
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
        stkcraft_trace::function(
            "Spk::trajectory_limited",
            || serde_json::json!({"target_naif_id":target,"center_naif_id":center,"start_et_tdb_s":start_et,"stop_et_tdb_s":stop_et,"step_s":step_seconds,"max_samples":max_samples,"kernel_sha256":self.verified_sha256()}),
            || {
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
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","samples":v.samples.len(),"start_et_tdb_s":v.start_et,"stop_et_tdb_s":v.stop_et,"step_s":v.step_seconds})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }

    fn evaluate(&self, segment: &SpkSegment, et: f64) -> Result<SpkState, SpiceError> {
        stkcraft_trace::function(
            "Spk::evaluate",
            || serde_json::json!({"target_naif_id":segment.target,"center_naif_id":segment.center,"et_tdb_s":et,"segment_type":segment.data_type,"kernel_sha256":self.verified_sha256()}),
            || {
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
                    9 | 13 => {
                        let mid = words(0)?;
                        let radius = words(1)?;
                        let n = words(2)?;
                        if !radius.is_finite() || radius <= 0.0 || !n.is_finite() || n <= 0.0 || n.fract() != 0.0 {
                            return Err(SpiceError::Malformed("invalid SPK record header"));
                        }
                        let n = n as usize;
                        if n > MAX_TABLE_ENTRIES {
                            return Err(SpiceError::Malformed("SPK record count is too large"));
                        }
                        let remaining = count - 3;
                        if !remaining.is_multiple_of(n) {
                            return Err(SpiceError::Malformed("SPK record sizes do not divide evenly"));
                        }
                        let record_len = remaining / n;
                        let _ = mid;
                        self.evaluate_states(segment, et, n, record_len, words)
                    }
                    _ => Err(SpiceError::Unsupported("unsupported SPK data type")),
                }?;
                j2000_to_icrf(state, et)
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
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
        stkcraft_trace::function(
            "Spk::evaluate_chebyshev",
            || serde_json::json!({"target_naif_id":segment.target,"center_naif_id":segment.center,"et_tdb_s":et,"segment_type":segment.data_type,"begin_word":begin,"end_word":end,"unused_radius":_radius,"unused_n":_n,"unused_record_len":_record_len,"coefficients":"read from verified kernel"}),
            || {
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
                        if !(rsize - 2).is_multiple_of(3) {
                            return Err(SpiceError::Malformed("invalid type 2 record length"));
                        }
                        (rsize - 2) / 3
                    }
                    3 => {
                        if !(rsize - 2).is_multiple_of(6) {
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
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }

    fn evaluate_states(
        &self,
        segment: &SpkSegment,
        et: f64,
        n: usize,
        record_len: usize,
        words: impl Fn(usize) -> Result<f64, SpiceError>,
    ) -> Result<SpkState, SpiceError> {
        stkcraft_trace::function(
            "Spk::evaluate_states",
            || serde_json::json!({"target_naif_id":segment.target,"center_naif_id":segment.center,"et_tdb_s":et,"segment_type":segment.data_type,"record_count":n,"record_length":record_len,"states":"read from verified kernel"}),
            || {
                if record_len != 7 {
                    return Err(SpiceError::Unsupported("state-record types 9/13 must use 7 doubles per record"));
                }
                let mut states = Vec::with_capacity(n);
                for index in 0..n {
                    let base = 3 + index * record_len;
                    states.push((
                        words(base)?,
                        Vec3::new(words(base + 1)?, words(base + 2)?, words(base + 3)?),
                        Vec3::new(words(base + 4)?, words(base + 5)?, words(base + 6)?),
                    ));
                }
                if states.is_empty() {
                    return Err(SpiceError::Malformed("empty state table"));
                }
                if segment.data_type == 13 {
                    if states.len() == 1 {
                        return Ok(SpkState { position_km: states[0].1, velocity_km_s: states[0].2, frame: segment.frame });
                    }
                    for pair in states.windows(2) {
                        let (t0, p0, v0) = pair[0];
                        let (t1, p1, v1) = pair[1];
                        if et >= t0 && et <= t1 {
                            let dt = t1 - t0;
                            if dt <= 0.0 {
                                return Err(SpiceError::Malformed("non-increasing state times"));
                            }
                            let s = (et - t0) / dt;
                            let s2 = s * s;
                            let s3 = s2 * s;
                            let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
                            let h10 = s3 - 2.0 * s2 + s;
                            let h01 = -2.0 * s3 + 3.0 * s2;
                            let h11 = s3 - s2;
                            let position = p0.scale(h00) + v0.scale(h10 * dt) + p1.scale(h01) + v1.scale(h11 * dt);
                            let h00d = 6.0 * s2 - 6.0 * s;
                            let h10d = 3.0 * s2 - 4.0 * s + 1.0;
                            let h01d = -6.0 * s2 + 6.0 * s;
                            let h11d = 3.0 * s2 - 2.0 * s;
                            let velocity = p0.scale(h00d / dt) + v0.scale(h10d) + p1.scale(h01d / dt) + v1.scale(h11d);
                            return Ok(SpkState { position_km: position, velocity_km_s: velocity, frame: segment.frame });
                        }
                    }
                    return Err(SpiceError::OutOfRange);
                }
                if et < states[0].0 || et > states[states.len() - 1].0 {
                    return Err(SpiceError::OutOfRange);
                }
                let start = states.iter().position(|(t, _, _)| *t >= et).unwrap_or(states.len() - 1);
                let first = start.saturating_sub(2);
                let last = (start + 3).min(states.len());
                let selected = &states[first..last];
                let mut position = Vec3::new(0.0, 0.0, 0.0);
                let mut velocity = Vec3::new(0.0, 0.0, 0.0);
                for (index, (time, p, v)) in selected.iter().enumerate() {
                    let mut weight = 1.0;
                    for (other_index, (other_time, _, _)) in selected.iter().enumerate() {
                        if other_index != index {
                            let denominator = *time - *other_time;
                            if denominator.abs() < 1e-12 {
                                return Err(SpiceError::Malformed("duplicate state time"));
                            }
                            weight *= (et - *other_time) / denominator;
                        }
                    }
                    position = position + p.scale(weight);
                    velocity = velocity + v.scale(weight);
                }
                Ok(SpkState { position_km: position, velocity_km_s: velocity, frame: segment.frame })
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s_tdb":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
                }
                Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
            },
        )
    }
}

fn chebyshev(words: &impl Fn(usize) -> Result<f64, SpiceError>, offset: usize, count: usize, tau: f64) -> Result<f64, SpiceError> {
    stkcraft_trace::function(
        "spice::chebyshev",
        || serde_json::json!({"word_offset":offset,"coefficient_count":count,"tau":tau,"coefficients":"reader outputs traced separately"}),
        || {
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
        },
        |value| match value {
            Ok(v) => serde_json::json!({"result":"ok","value":v}),
            Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
        },
    )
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
        let __trace = stkcraft_trace::begin("ephem::spice::BinaryPck::parse", || serde_json::json!({"bytes":bytes.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","segments":v.segments.len(),"bytes":v.bytes.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::BinaryPck::from_path", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self::parse(std::fs::read(path).map_err(|error| SpiceError::Io(error.to_string()))?))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","segments":v.segments.len(),"bytes":v.bytes.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn segments(&self) -> &[PckSegment] {
        let __trace = stkcraft_trace::begin("ephem::spice::BinaryPck::segments", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.segments)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"segments":value.len()})
        });
        __result
    }

    pub fn orientation_at(&self, body: i32, frame: i32, et: f64) -> Result<PckState, SpiceError> {
        stkcraft_trace::function(
            "ephem::spice::orientation_at",
            || serde_json::json!({"body":body,"frame":frame,"et_tdb_seconds":stkcraft_trace::number(et),"segment_count":self.segments.len()}),
            || {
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
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","quaternion_wxyz":v.quaternion,"euler_angles_rad":v.euler_angles_rad,"euler_rates_rad_s":v.euler_rates_rad_s,"frame":v.frame})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            },
        )
    }

    fn evaluate(&self, segment: &PckSegment, et: f64) -> Result<PckState, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::BinaryPck::evaluate",
            || serde_json::json!({"body":segment.body,"frame":segment.frame,"type":segment.data_type,"et_tdb_seconds":stkcraft_trace::number(et)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
            if rsize.checked_mul(n).is_none_or(|records| records + 4 > total) || !(rsize - 2).is_multiple_of(groups) {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","quaternion_wxyz":v.quaternion,"angles_rad":v.euler_angles_rad,"rates_rad_s":v.euler_rates_rad_s,"frame":v.frame})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

fn chebyshev_derivative(words: &impl Fn(usize) -> Result<f64, SpiceError>, offset: usize, count: usize, tau: f64) -> Result<f64, SpiceError> {
    let __trace = stkcraft_trace::begin(
        "ephem::spice::chebyshev_derivative",
        || serde_json::json!({"offset":offset,"count":count,"tau":stkcraft_trace::number(tau),"coefficient_reader":"provided"}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn quat_multiply(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let __trace = stkcraft_trace::begin("ephem::spice::quat_multiply", || serde_json::json!({"a_wxyz":a,"b_wxyz":b}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        [
            a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
            a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
            a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
            a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
        ]
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"quaternion_wxyz":value})
    });
    __result
}

fn quat_axis(axis: Vec3, angle: f64) -> [f64; 4] {
    let __trace = stkcraft_trace::begin(
        "ephem::spice::quat_axis",
        || serde_json::json!({"axis":[axis.x,axis.y,axis.z],"angle_rad":stkcraft_trace::number(angle)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let magnitude = axis.norm();
        if magnitude <= 1e-15 {
            return [1.0, 0.0, 0.0, 0.0];
        }
        let half = 0.5 * angle;
        let scale = half.sin() / magnitude;
        [half.cos(), axis.x * scale, axis.y * scale, axis.z * scale]
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"quaternion_wxyz":value})
    });
    __result
}

fn normalize_quaternion(mut quaternion: [f64; 4]) -> Result<[f64; 4], SpiceError> {
    let __trace = stkcraft_trace::begin("ephem::spice::normalize_quaternion", || serde_json::json!({"quaternion_wxyz":quaternion}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let norm = quaternion.iter().map(|value| value * value).sum::<f64>().sqrt();
        if !norm.is_finite() || norm < 1e-12 {
            return Err(SpiceError::Malformed("invalid quaternion"));
        }
        for value in &mut quaternion {
            *value /= norm;
        }
        Ok(quaternion)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","quaternion_wxyz":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn euler_to_quaternion(ra: f64, dec: f64, w: f64) -> [f64; 4] {
    let __trace = stkcraft_trace::begin(
        "ephem::spice::euler_to_quaternion",
        || serde_json::json!({"ra_rad":stkcraft_trace::number(ra),"dec_rad":stkcraft_trace::number(dec),"w_rad":stkcraft_trace::number(w)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let qz_ra = quat_axis(Vec3::new(0.0, 0.0, 1.0), ra + std::f64::consts::FRAC_PI_2);
        let qx_dec = quat_axis(Vec3::new(1.0, 0.0, 0.0), std::f64::consts::FRAC_PI_2 - dec);
        let qz_w = quat_axis(Vec3::new(0.0, 0.0, 1.0), w);
        normalize_quaternion(quat_multiply(quat_multiply(qz_ra, qx_dec), qz_w)).unwrap_or([1.0, 0.0, 0.0, 0.0])
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"quaternion_wxyz":value})
    });
    __result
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
        let __trace = stkcraft_trace::begin("ephem::spice::Sclk::parse", || serde_json::json!({"bytes":text.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","partitions":v.partitions.len(),"data_type":v.data_type}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::Sclk::from_path", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self::parse(&std::fs::read_to_string(path).map_err(|error| SpiceError::Io(error.to_string()))?))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","partitions":v.partitions.len(),"data_type":v.data_type}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn partitions(&self) -> &[SclkPartition] {
        let __trace = stkcraft_trace::begin("ephem::spice::Sclk::partitions", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.partitions)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"partitions":value.len(),"prefix":value.iter().take(16).map(|p|serde_json::json!({"ticks_per_second":p.ticks_per_second,"offset_s":p.offset_s,"start_tick":stkcraft_trace::number(p.start_tick),"stop_tick":stkcraft_trace::number(p.stop_tick),"code_redacted":true})).collect::<Vec<_>>(),"truncated":value.len()>16})
        });
        __result
    }

    pub fn tick_to_et(&self, ticks: f64) -> Result<f64, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::Sclk::tick_to_et",
            || serde_json::json!({"ticks":stkcraft_trace::number(ticks),"partitions":self.partitions.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.tick_to_et_for(ticks, None))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn tick_to_et_for(&self, ticks: f64, code: Option<&str>) -> Result<f64, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::tick_to_et_for",
            || serde_json::json!({"ticks":stkcraft_trace::number(ticks),"partitions":self.partitions.len(),"clock_code_redacted":code.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn et_to_tick(&self, et: f64) -> Result<f64, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::et_to_tick",
            || serde_json::json!({"et_seconds":stkcraft_trace::number(et),"partitions":self.partitions.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.et_to_tick_for(et, None))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn et_to_tick_for(&self, et: f64, code: Option<&str>) -> Result<f64, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::et_to_tick_for",
            || serde_json::json!({"et_seconds":stkcraft_trace::number(et),"partitions":self.partitions.len(),"clock_code_redacted":code.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

fn unquote(value: &str) -> String {
    stkcraft_trace::function(
        "ephem::spice::unquote",
        || serde_json::json!({"input_bytes":value.len(),"content_redacted":true}),
        || value.trim().trim_matches('\'').trim().to_string(),
        |output| serde_json::json!({"output_bytes":output.len(),"content_redacted":true}),
    )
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
        let __trace = stkcraft_trace::begin("ephem::spice::Ck::parse", || serde_json::json!({"bytes":bytes.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","segments":v.segments.len(),"bytes":v.bytes.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::Ck::from_path", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self::parse(std::fs::read(path).map_err(|error| SpiceError::Io(error.to_string()))?))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","segments":v.segments.len(),"bytes":v.bytes.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn segments(&self) -> &[CkSegment] {
        let __trace = stkcraft_trace::begin("ephem::spice::Ck::segments", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.segments)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"segments":value.len()})
        });
        __result
    }

    pub fn quaternion_at(&self, instrument: i32, frame: i32, et: f64) -> Result<CkState, SpiceError> {
        stkcraft_trace::function(
            "ephem::spice::quaternion_at",
            || serde_json::json!({"instrument":instrument,"frame":frame,"et_tdb_seconds":stkcraft_trace::number(et),"segment_count":self.segments.len()}),
            || self.quaternion_at_internal(instrument, frame, et, None, None),
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","quaternion_wxyz":v.quaternion,"angular_velocity_rad_s":v.angular_velocity_rad_s,"frame":v.frame})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            },
        )
    }

    pub fn quaternion_at_with_sclk(&self, instrument: i32, frame: i32, et: f64, sclk: &Sclk) -> Result<CkState, SpiceError> {
        stkcraft_trace::function(
            "ephem::spice::quaternion_at_with_sclk",
            || serde_json::json!({"instrument":instrument,"frame":frame,"et_tdb_seconds":stkcraft_trace::number(et),"segment_count":self.segments.len(),"sclk_partitions":sclk.partitions.len()}),
            || self.quaternion_at_internal(instrument, frame, et, Some(sclk), None),
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","quaternion_wxyz":v.quaternion,"angular_velocity_rad_s":v.angular_velocity_rad_s,"frame":v.frame})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            },
        )
    }

    pub fn quaternion_at_with_sclk_code(&self, instrument: i32, frame: i32, et: f64, sclk: &Sclk, code: &str) -> Result<CkState, SpiceError> {
        stkcraft_trace::function(
            "ephem::spice::quaternion_at_with_sclk_code",
            || serde_json::json!({"instrument":instrument,"frame":frame,"et_tdb_seconds":stkcraft_trace::number(et),"segment_count":self.segments.len(),"sclk_partitions":sclk.partitions.len(),"code_redacted":true}),
            || self.quaternion_at_internal(instrument, frame, et, Some(sclk), Some(code)),
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","quaternion_wxyz":v.quaternion,"angular_velocity_rad_s":v.angular_velocity_rad_s,"frame":v.frame})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            },
        )
    }

    fn quaternion_at_internal(&self, instrument: i32, frame: i32, et: f64, sclk: Option<&Sclk>, code: Option<&str>) -> Result<CkState, SpiceError> {
        stkcraft_trace::function(
            "ephem::spice::quaternion_at_internal",
            || serde_json::json!({"instrument":instrument,"frame":frame,"et_tdb_seconds":stkcraft_trace::number(et),"segment_count":self.segments.len(),"sclk_present":sclk.is_some(),"code_present":code.is_some()}),
            || {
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
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","quaternion_wxyz":v.quaternion,"angular_velocity_rad_s":v.angular_velocity_rad_s,"frame":v.frame})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            },
        )
    }

    fn tick_to_et(value: f64, sclk: Option<&Sclk>, code: Option<&str>) -> Result<f64, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::Ck::tick_to_et",
            || serde_json::json!({"ticks":stkcraft_trace::number(value),"sclk_present":sclk.is_some(),"code_present":code.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match sclk {
            Some(sclk) => sclk.tick_to_et_for(value, code),
            None => Ok(value),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    fn evaluate(&self, segment: &CkSegment, et: f64, sclk: Option<&Sclk>, code: Option<&str>) -> Result<CkState, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::Ck::evaluate",
            || serde_json::json!({"instrument":segment.instrument,"frame":segment.frame,"type":segment.data_type,"et_tdb_seconds":stkcraft_trace::number(et),"sclk_present":sclk.is_some(),"code_present":code.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let total = (segment.end_word - segment.begin_word + 1) as usize;
            let word = |index: usize| word_f64(&self.bytes, segment.begin_word + index as i32);
            match segment.data_type {
                2 => {
                    if total >= 10 && total.is_multiple_of(10) {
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
                    if total.is_multiple_of(9) {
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
                    if !total.is_multiple_of(5) {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","quaternion_wxyz":v.quaternion,"angular_velocity_rad_s":v.angular_velocity_rad_s,"frame":v.frame})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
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
        let __trace = stkcraft_trace::begin("ephem::spice::TextPck::parse", || serde_json::json!({"bytes":text.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let (arrays, _) = parse_assignments(text)?;
            let mut pck = Self::default();
            for (name, values) in arrays {
                if let Some(first) = values.first() {
                    pck.values.insert(name.clone(), *first);
                }
                pck.arrays.insert(name, values);
            }
            Ok(pck)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","values":v.values.len(),"arrays":v.arrays.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn value(&self, name: &str) -> Option<f64> {
        let __trace = stkcraft_trace::begin("ephem::spice::TextPck::value", || serde_json::json!({"name_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.values.get(name).copied())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"value":value.map(stkcraft_trace::number)})
        });
        __result
    }

    pub fn array(&self, name: &str) -> Option<&[f64]> {
        let __trace = stkcraft_trace::begin("ephem::spice::TextPck::array", || serde_json::json!({"name_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.arrays.get(name).map(Vec::as_slice))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"present":value.is_some(),"count":value.map(|v|v.len()),"prefix":value.map(|v|v.iter().take(32).map(|x|stkcraft_trace::number(*x)).collect::<Vec<_>>()),"truncated":value.is_some_and(|v|v.len()>32)})
        });
        __result
    }

    pub fn radii(&self, body: i32) -> Option<[f64; 3]> {
        let __trace = stkcraft_trace::begin("ephem::spice::TextPck::radii", || serde_json::json!({"body":body}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let values = self.arrays.get(&format!("BODY{body}_RADII"))?;
            if values.len() < 3 {
                return None;
            }
            Some([values[0], values[1], values[2]])
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"radii_km":value})
        });
        __result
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
        let __trace = stkcraft_trace::begin("ephem::spice::Lsk::parse", || serde_json::json!({"bytes":text.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let (values, strings) = parse_assignments(text)?;
            let leap_seconds = strings.get("DELTET/DELTA_AT").map(|value| parse_lsk_leaps(value)).transpose()?.unwrap_or_default();
            Ok(Self { values, leap_seconds })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","values":v.values.len(),"leaps":v.leap_seconds.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn value(&self, name: &str) -> Option<f64> {
        let __trace = stkcraft_trace::begin("ephem::spice::Lsk::value", || serde_json::json!({"name_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.values.get(name).and_then(|values| values.first()).copied())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"value":value.map(stkcraft_trace::number)})
        });
        __result
    }

    pub fn delta_t_a(&self) -> Option<f64> {
        let __trace = stkcraft_trace::begin("ephem::spice::Lsk::delta_t_a", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.value("DELTET/DELTA_T_A"))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"value":value.map(stkcraft_trace::number)})
        });
        __result
    }

    pub fn leap_seconds(&self) -> &[LskLeap] {
        let __trace = stkcraft_trace::begin("ephem::spice::Lsk::leap_seconds", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.leap_seconds)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"count":value.len(),"entries":value.iter().take(64).map(|v|[v.effective_utc_unix,i64::from(v.tai_minus_utc)]).collect::<Vec<_>>(),"truncated":value.len()>64})
        });
        __result
    }

    /// Establish that UTC conversion and the selected kernel use the same leap data.
    pub fn matches_utc_policy(&self) -> bool {
        let __trace = stkcraft_trace::begin("ephem::spice::Lsk::matches_utc_policy", || serde_json::json!({"leaps":self.leap_seconds.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.leap_seconds.len() == stkcraft_time::leap_transitions().len()
                && self
                    .leap_seconds
                    .iter()
                    .zip(stkcraft_time::leap_transitions())
                    .all(|(entry, (unix, offset))| entry.effective_utc_unix == *unix && entry.tai_minus_utc == *offset)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"matches":value})
        });
        __result
    }

    pub fn time_model(&self) -> Result<stkcraft_time::SpiceTimeModel, SpiceError> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::Lsk::time_model",
            || serde_json::json!({"values":self.values.len(),"leaps":self.leap_seconds.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
            stkcraft_time::SpiceTimeModel::new(
                scalar("DELTET/DELTA_T_A")?,
                scalar("DELTET/K")?,
                scalar("DELTET/EB")?,
                *mean.first().ok_or(SpiceError::Malformed("LSK mean anomaly missing"))?,
                *mean.get(1).ok_or(SpiceError::Malformed("LSK mean rate missing"))?,
            )
            .map_err(|_| SpiceError::Malformed("invalid LSK time model"))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","model":format!("{:?}",v)}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

fn parse_lsk_leaps(value: &str) -> Result<Vec<LskLeap>, SpiceError> {
    let __trace = stkcraft_trace::begin("ephem::spice::parse_lsk_leaps", || serde_json::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        const MAX_LEAPS: usize = 128;
        let content = value.trim().trim_start_matches('(').trim_end_matches(')');
        let tokens: Vec<_> =
            content.split(|ch: char| ch.is_ascii_whitespace() || ch == ',').filter(|token| !token.is_empty()).take(MAX_LEAPS * 2 + 1).collect();
        if tokens.is_empty() || tokens.len() > MAX_LEAPS * 2 || tokens.len() % 2 != 0 {
            return Err(SpiceError::Malformed("invalid LSK leap-second table"));
        }
        let mut leaps: Vec<LskLeap> = Vec::with_capacity(tokens.len() / 2);
        for pair in tokens.as_chunks::<2>().0 {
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
            if let Some(previous) = leaps.last()
                && (effective <= previous.effective_utc_unix || (offset - previous.tai_minus_utc).abs() != 1)
            {
                return Err(SpiceError::Malformed("unordered or invalid LSK leap transition"));
            }
            leaps.push(LskLeap { effective_utc_unix: effective, tai_minus_utc: offset });
        }
        Ok(leaps)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                serde_json::json!({"status":"ok","count":v.len(),"entries":v.iter().take(64).map(|v|[v.effective_utc_unix,i64::from(v.tai_minus_utc)]).collect::<Vec<_>>(),"truncated":v.len()>64})
            }
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[derive(Clone, Debug, Default)]
pub struct Fk {
    frames: HashMap<String, i32>,
    strings: HashMap<String, String>,
}

impl Fk {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let __trace = stkcraft_trace::begin("ephem::spice::Fk::parse", || serde_json::json!({"bytes":text.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let (arrays, strings) = parse_assignments(text)?;
            let mut fk = Self::default();
            for (name, values) in arrays {
                if let (Some(first), true) = (values.first(), name.starts_with("FRAME_"))
                    && first.fract() == 0.0
                    && first.is_finite()
                {
                    fk.frames.insert(name, *first as i32);
                }
            }
            fk.strings = strings;
            Ok(fk)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","frames":v.frames.len(),"strings":v.strings.len()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn frame_id(&self, name: &str) -> Option<i32> {
        let __trace = stkcraft_trace::begin("ephem::spice::Fk::frame_id", || serde_json::json!({"name_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.frames.get(name).copied().or_else(|| self.frames.get(&format!("FRAME_{name}")).copied()))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"frame_id":value})
        });
        __result
    }

    pub fn string(&self, name: &str) -> Option<&str> {
        let __trace = stkcraft_trace::begin("ephem::spice::Fk::string", || serde_json::json!({"name_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.strings.get(name).map(String::as_str))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"present":value.is_some(),"content_redacted":true})
        });
        __result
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
        let __trace = stkcraft_trace::begin("ephem::spice::MetaKernel::parse", || serde_json::json!({"bytes":text.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let (_, strings) = parse_assignments(text)?;
            let kernel_paths = strings.get("KERNELS_TO_LOAD").map(|value| parse_quoted_strings(value)).unwrap_or_default();
            let path_values = strings.get("PATH_VALUES").map(|value| parse_quoted_strings(value)).unwrap_or_default();
            let path_symbols = strings.get("PATH_SYMBOLS").map(|value| parse_quoted_strings(value)).unwrap_or_default();
            if kernel_paths.len() > MAX_TABLE_ENTRIES {
                return Err(SpiceError::Malformed("too many meta-kernel entries"));
            }
            Ok(Self { kernel_paths, path_values, path_symbols })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","kernels":v.kernel_paths.len(),"symbols":v.path_symbols.len(),"values":v.path_values.len(),"paths_redacted":true})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn resolve(&self, base: &Path) -> Vec<PathBuf> {
        let __trace = stkcraft_trace::begin(
            "ephem::spice::MetaKernel::resolve",
            || serde_json::json!({"kernels":self.kernel_paths.len(),"base_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result: Vec<PathBuf> = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"paths":value.len(),"paths_redacted":true})
        });
        __result
    }
}

fn parse_quoted_strings(value: &str) -> Vec<String> {
    let __trace = stkcraft_trace::begin("ephem::spice::parse_quoted_strings", || serde_json::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"count":value.len(),"content_redacted":true})
    });
    __result
}

type AssignmentMaps = (HashMap<String, Vec<f64>>, HashMap<String, String>);

fn parse_assignments(text: &str) -> Result<AssignmentMaps, SpiceError> {
    let __trace = stkcraft_trace::begin("ephem::spice::parse_assignments", || serde_json::json!({"bytes":text.len(),"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
                        if !token.starts_with('@') && token.replace(['D', 'd'], "E").parse::<f64>().ok().filter(|number| number.is_finite()).is_none()
                        {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok((a, s)) => serde_json::json!({"status":"ok","arrays":a.len(),"strings":s.len()}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Convert the shared TAI timeline to SPK ephemeris seconds past J2000 TDB.
pub fn et_from_tai(tai: TaiSeconds) -> Result<f64, SpiceError> {
    let __trace = stkcraft_trace::begin(
        "ephem::spice::et_from_tai",
        || serde_json::json!({"tai_seconds":stkcraft_trace::number(tai.0),"model":"analytic_unverified"}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let tdb = tdb_from_tai(tai).map_err(|_| SpiceError::Malformed("TAI time is out of range"))?;
        Ok(tdb.0 - J2000_TDB_OFFSET_SECONDS)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// State of an analytical body relative to the Solar System barycentre (NAIF 0), composed
/// from the loaded SPK graph. ET is derived from TAI with the time crate's TDB conversion;
/// body-fixed attitude is reused from [`BodyFrame`].
pub fn spk_body_state(spk: &Spk, body: BodyId, origin: Origin, tai: TaiSeconds) -> Result<BodyState, SpiceError> {
    let __trace = stkcraft_trace::begin(
        "ephem::spice::spk_body_state",
        || serde_json::json!({"body":body.name(),"origin":origin.name(),"tai_seconds":stkcraft_trace::number(tai.0),"segments":spk.segments.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let kernels = [spk];
        SpkSet::new(&kernels).body_state(body, origin, tai)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                serde_json::json!({"status":"ok","position_icrf_km":[v.position_icrf_km.x,v.position_icrf_km.y,v.position_icrf_km.z],"velocity_icrf_km_s":[v.velocity_icrf_km_s.x,v.velocity_icrf_km_s.y,v.velocity_icrf_km_s.z]})
            }
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}
/// Rotate a J2000 (SPK frame 1) state into ICRF using the frames crate. Velocity is a free
/// vector under the same rotation; there is no origin translation.
fn j2000_to_icrf(state: SpkState, et: f64) -> Result<SpkState, SpiceError> {
    let __trace = stkcraft_trace::begin(
        "ephem::spice::j2000_to_icrf",
        || serde_json::json!({"et_tdb_seconds":stkcraft_trace::number(et),"position_km":[state.position_km.x,state.position_km.y,state.position_km.z],"velocity_km_s":[state.velocity_km_s.x,state.velocity_km_s.y,state.velocity_km_s.z],"frame":state.frame}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        // The J2000/ICRF frame bias is constant; no time conversion is needed.
        let time = TaiSeconds(0.0);
        let eop = Eop::default();
        let rotate = |vector: Vec3| {
            stkcraft_frames::transform(Frame::J2000, Frame::Icrf, vector, time, &eop)
                .map_err(|_| SpiceError::Unsupported("SPK J2000 to ICRF frame rotation failed"))
        };
        Ok(SpkState { position_km: rotate(state.position_km)?, velocity_km_s: rotate(state.velocity_km_s)?, frame: SPK_STATE_FRAME_ICRF })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                serde_json::json!({"status":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z],"frame":v.frame})
            }
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}
#[cfg(test)]
mod tests {
    use super::*;

    fn put_i32(bytes: &mut [u8], offset: usize, value: i32) {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::put_i32", || stkcraft_trace::json!({"offset":offset, "value":value}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    fn put_f64(bytes: &mut [u8], offset: usize, value: f64) {
        let __trace = stkcraft_trace::begin(
            "crates::ephem::src::spice::put_f64",
            || stkcraft_trace::json!({"offset":offset, "value":stkcraft_trace::number(value)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    // Each record can hold 25 SPK summaries, with no segment payload required for DAF parsing.
    fn summary_chain(count: usize) -> Vec<u8> {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::summary_chain", || stkcraft_trace::json!({"count":count}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
        __result
    }

    fn check_summary_parsers(bytes: &[u8], expected: Result<usize, &str>) {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::check_summary_parsers", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn daf_summary_chain_rejects_cycles() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::daf_summary_chain_rejects_cycles", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut bytes = summary_chain(0);
            put_f64(&mut bytes, RECORD_BYTES, 2.0);
            check_summary_parsers(&bytes, Err("summary record cycle"));
            let mut bytes = summary_chain(26);
            put_f64(&mut bytes, 2 * RECORD_BYTES, 2.0);
            check_summary_parsers(&bytes, Err("summary record cycle"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn daf_summary_chain_caps_total_summaries() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::daf_summary_chain_caps_total_summaries", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let bytes = summary_chain(65_537);
            check_summary_parsers(&bytes, Err("too many DAF summaries"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn daf_summary_chain_accepts_multiple_records() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::daf_summary_chain_accepts_multiple_records", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            check_summary_parsers(&summary_chain(26), Ok(26));
            check_summary_parsers(&summary_chain(65_536), Ok(65_536));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn daf_summary_chain_rejects_invalid_links_and_record_overrun() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::daf_summary_chain_rejects_invalid_links_and_record_overrun", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for next in [-1.0, 2.5, f64::NAN, f64::INFINITY] {
                let mut bytes = summary_chain(0);
                put_f64(&mut bytes, RECORD_BYTES, next);
                let error = if next.is_finite() { "next record out of range" } else { "non-finite double" };
                check_summary_parsers(&bytes, Err(error));
            }
            let mut bytes = summary_chain(26);
            put_f64(&mut bytes, RECORD_BYTES + 16, 26.0);
            check_summary_parsers(&bytes, Err("summaries exceed record boundary"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn j2000_to_icrf(v: Vec3) -> Vec3 {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::j2000_to_icrf", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || stkcraft_frames::transform(Frame::J2000, Frame::Icrf, v, TaiSeconds(0.0), &Eop::default()).unwrap_or(v))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    /// Build a two-dimensional SPK graph where every edge is a constant position at et=0.
    fn build_spk_graph(edges: &[(i32, i32, f64, f64, f64)]) -> Vec<u8> {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::build_spk_graph", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
        __result
    }
    fn build_spk(data_type: i32, data: &[f64], start: f64, stop: f64) -> Vec<u8> {
        let __trace = stkcraft_trace::begin(
            "crates::ephem::src::spice::build_spk",
            || stkcraft_trace::json!({"data_type":data_type, "start":stkcraft_trace::number(start), "stop":stkcraft_trace::number(stop)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
        __result
    }

    fn build_cheb_spk(data_type: i32, records: &[f64], init: f64, intlen: f64, rsize: usize) -> Vec<u8> {
        let __trace = stkcraft_trace::begin(
            "crates::ephem::src::spice::build_cheb_spk",
            || stkcraft_trace::json!({"data_type":data_type, "init":stkcraft_trace::number(init), "intlen":stkcraft_trace::number(intlen), "rsize":rsize}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let n = records.len() / rsize;
            let mut data = records.to_vec();
            data.extend([init, intlen, rsize as f64, n as f64]);
            build_spk(data_type, &data, init, init + intlen * n as f64)
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
        __result
    }

    fn build_daf(magic: &[u8], ni: usize, ints: &[i32], data: &[f64], start: f64, stop: f64) -> Vec<u8> {
        let __trace = stkcraft_trace::begin(
            "crates::ephem::src::spice::build_daf",
            || stkcraft_trace::json!({"ni":ni, "start":stkcraft_trace::number(start), "stop":stkcraft_trace::number(stop)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
        __result
    }

    #[test]
    fn binary_pck_type2_quaternion() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::binary_pck_type2_quaternion", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn binary_pck_type3_angles_and_rates() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::binary_pck_type3_angles_and_rates", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn binary_pck_rejects_corrupt() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::binary_pck_rejects_corrupt", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let data = [0.0, 1000.0, 10.0, 20.0, 30.0, 0.0, 2000.0, 5.0, 1.0];
            let mut bytes = build_daf(b"DAF/PCK ", 5, &[31008, 1, 2], &data, -2000.0, 2000.0);
            bytes[0] = b'X';
            assert!(BinaryPck::parse(bytes).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn binary_ck_type2_and_type3() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::binary_ck_type2_and_type3", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "local NAIF kernels are not a CI dependency"]
    fn local_moon_bpc_smoke() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::local_moon_bpc_smoke", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn type2_velocity_is_the_derivative_of_position_at_record_boundaries() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::type2_velocity_is_the_derivative_of_position_at_record_boundaries", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            // x = 10 + 2*T1 + 3*T2, y = -5 + 4*T1, z = 7 - 6*T2.
            // tau = et/10; dT2/dtau = 4*tau, and dtau/det = 1/10.
            let record = [0.0, 10.0, 10.0, 2.0, 3.0, -5.0, 4.0, 0.0, 7.0, 0.0, -6.0];
            let spk = Spk::parse(build_cheb_spk(2, &record, -10.0, 20.0, record.len())).unwrap();
            for et in [-10.0_f64, 0.0, 10.0] {
                let tau = et / 10.0;
                let velocity = Vec3::new((2.0 + 12.0 * tau) / 10.0, 0.4, -24.0 * tau / 10.0);
                let expected = stkcraft_frames::transform(Frame::J2000, Frame::Icrf, velocity, TaiSeconds(0.0), &Eop::default()).unwrap();
                let state = spk.state_at(10, 0, et).unwrap();
                assert!((state.velocity_km_s - expected).norm() < 1e-10, "et {et}: {:?}", state.velocity_km_s);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "requires external NAIF de440s.bsp and sat441.bsp"]
    fn local_type2_velocity_matches_independent_position_difference() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::local_type2_velocity_matches_independent_position_difference", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn type2_chebyshev_query() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::type2_chebyshev_query", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
            let spk = Spk::parse(build_cheb_spk(2, &records, -1000.0, 2000.0, 11)).unwrap();
            let state = spk.state_at(10, 0, 0.0).unwrap();
            assert_eq!(state.position_km, j2000_to_icrf(Vec3::new(1.0, 4.0, 7.0)));
            assert!(spk.state_at(10, 0, 2000.0).is_err());
            assert!(spk.state_at(99, 0, 0.0).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn spk_graph_composes_direct_reverse_and_multi_hop_states() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::spk_graph_composes_direct_reverse_and_multi_hop_states", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let spk = Spk::parse(build_spk_graph(&[(399, 301, 1000.0, 0.0, 0.0), (301, 0, 500.0, 0.0, 0.0)])).unwrap();
            assert_eq!(spk.segments().len(), 2);
            let direct = spk.state_between(399, 301, 0.0).unwrap();
            let handle = |value: f64| {
                stkcraft_frames::transform(Frame::J2000, Frame::Icrf, Vec3::new(value, 0.0, 0.0), TaiSeconds(0.0), &Eop::default()).unwrap()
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn spk_body_state_uses_ssb_and_tdb_epoch() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::spk_body_state_uses_ssb_and_tdb_epoch", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let spk = Spk::parse(build_spk_graph(&[(399, 0, 1.0, 2.0, 3.0)])).unwrap();
            let tai = stkcraft_time::tai_from_tdb(TaiSeconds(J2000_TDB_OFFSET_SECONDS)).unwrap();
            let state = spk_body_state(&spk, BodyId::Earth, Origin::Ssb, tai).unwrap();
            assert_eq!(state.origin, Origin::Ssb);
            let expected = stkcraft_frames::transform(Frame::J2000, Frame::Icrf, Vec3::new(1.0, 2.0, 3.0), tai, &Eop::default()).unwrap();
            assert!((state.position_icrf_km - expected).norm() < 1e-9);
            assert_eq!(state.body, BodyId::Earth);
            assert!((state.attitude_icrf_to_body.norm() - 1.0).abs() < 1e-12);
            assert!(spk_body_state(&spk, BodyId::Earth, Origin::Geocentric, tai).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn tai_body_state_converts_spk_velocity_once_and_et_api_stays_unchanged() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::tai_body_state_converts_spk_velocity_once_and_et_api_stays_unchanged", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let records = [0.0, 100_000.0, 0.0, 1_000_000.0, 0.0, -2_000_000.0, 0.0, 500_000.0];
            let mut bytes = build_cheb_spk(2, &records, -100_000.0, 200_000.0, records.len());
            put_i32(&mut bytes, RECORD_BYTES + 40, 399);
            let spk = Spk::parse(bytes).unwrap();
            let kernels = [&spk];
            let set = SpkSet::new(&kernels);
            let tai = TaiSeconds(0.0);
            let raw = set.state_between(399, 0, et_from_tai(tai).unwrap()).unwrap();
            let expected = j2000_to_icrf(Vec3::new(10.0, -20.0, 5.0));
            assert!((raw.velocity_km_s - expected).norm() < 1e-12);
            let body = set.body_state(BodyId::Earth, Origin::Ssb, tai).unwrap();
            assert!((body.position_icrf_km - raw.position_km).norm() < 1e-12);
            assert!((body.velocity_icrf_km_s - expected.scale(1.000_000_000_329_463)).norm() < 1e-12);
            assert!((body.velocity_icrf_km_s - raw.velocity_km_s).norm() > 1e-9);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn j2000_utc_noon_has_the_correct_ephemeris_time_offset() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::j2000_utc_noon_has_the_correct_ephemeris_time_offset", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            // At UTC noon, TAI-UTC=32 s and TT-TAI=32.184 s; TDB-TT is under 2 ms.
            let et = et_from_tai(TaiSeconds(43_200.0)).unwrap();
            assert!((et - 64.184).abs() < 0.002, "ET at UTC noon: {et}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "requires local kernels/naif/de440s.bsp"]
    fn local_de440s_ssb_body_state_smoke() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::local_de440s_ssb_body_state_smoke", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let path = Path::new("kernels/naif/de440s.bsp");
            if !path.exists() {
                return;
            }
            let spk = Spk::from_path(path).unwrap();
            let state = spk_body_state(&spk, BodyId::Earth, Origin::Ssb, TaiSeconds(800_000_000.0)).unwrap();
            let au = state.position_icrf_km.norm() / 149_597_870.7;
            assert!((0.97..1.03).contains(&au), "Earth-SSB distance = {au} AU");
            assert!(state.velocity_icrf_km_s.norm().is_finite());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn spk_set_composes_across_kernels_and_enforces_depth() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::spk_set_composes_across_kernels_and_enforces_depth", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let a = Spk::parse(build_spk_graph(&[(399, 301, 1000.0, 0.0, 0.0)])).unwrap();
            let b = Spk::parse(build_spk_graph(&[(301, 0, 500.0, 0.0, 0.0)])).unwrap();
            let kernels = [&a, &b];
            let set = SpkSet::new(&kernels);
            let handle = |value: f64| {
                stkcraft_frames::transform(Frame::J2000, Frame::Icrf, Vec3::new(value, 0.0, 0.0), TaiSeconds(0.0), &Eop::default()).unwrap()
            };
            assert!((set.state_between(399, 301, 0.0).unwrap().position_km - handle(1000.0)).norm() < 1e-9);
            assert!((set.state_between(399, 0, 0.0).unwrap().position_km - handle(1500.0)).norm() < 1e-9);
            assert!((set.state_between(0, 399, 0.0).unwrap().position_km - handle(-1500.0)).norm() < 1e-9);
            assert!(matches!(set.state_between(999, 0, 0.0), Err(SpiceError::NoSegment { .. })));
            assert!(matches!(a.state_between(399, 0, 0.0), Err(SpiceError::NoSegment { .. })));
            assert!(set.body_state(BodyId::Earth, Origin::Geocentric, TaiSeconds(800_000_000.0)).is_err());

            let left =
                Spk::parse(build_spk_graph(&[(1, 2, 1.0, 0.0, 0.0), (2, 3, 1.0, 0.0, 0.0), (3, 4, 1.0, 0.0, 0.0), (4, 5, 1.0, 0.0, 0.0)])).unwrap();
            let right =
                Spk::parse(build_spk_graph(&[(5, 6, 1.0, 0.0, 0.0), (6, 7, 1.0, 0.0, 0.0), (7, 8, 1.0, 0.0, 0.0), (8, 9, 1.0, 0.0, 0.0)])).unwrap();
            let depth_ok = [&left, &right];
            assert!((SpkSet::new(&depth_ok).state_between(1, 9, 0.0).unwrap().position_km.norm() - 8.0).abs() < 1e-9);
            let deeper = Spk::parse(build_spk_graph(&[(9, 10, 1.0, 0.0, 0.0)])).unwrap();
            let depth_too_deep = [&left, &right, &deeper];
            assert!(matches!(SpkSet::new(&depth_too_deep).state_between(1, 10, 0.0), Err(SpiceError::NoSegment { .. })));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn spk_states_respect_later_segment_and_kernel_priority() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::spk_states_respect_later_segment_and_kernel_priority", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "requires local kernels/naif/de440s.bsp and kernels/naif/jup365.bsp"]
    fn local_de440s_and_jup365_cross_kernel_smoke() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::local_de440s_and_jup365_cross_kernel_smoke", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let earth_path = Path::new("kernels/naif/de440s.bsp");
            let jupiter_path = Path::new("kernels/naif/jup365.bsp");
            if !earth_path.exists() || !jupiter_path.exists() {
                return;
            }
            let earth = Spk::from_path(earth_path).unwrap();
            let jupiter = Spk::from_path(jupiter_path).unwrap();
            let kernels = [&earth, &jupiter];
            let set = SpkSet::new(&kernels);
            let tai = TaiSeconds(800_000_000.0);
            let earth_ssb = set.body_state(BodyId::Earth, Origin::Ssb, tai).unwrap();
            let au = earth_ssb.position_icrf_km.norm() / 149_597_870.7;
            assert!((0.97..1.03).contains(&au), "Earth-SSB distance = {au} AU");
            let et = tdb_from_tai(tai).unwrap().0 - J2000_TDB_OFFSET_SECONDS;
            let jupiter_ssb = set.state_between(599, 0, et).or_else(|_| set.state_between(5, 0, et)).unwrap();
            assert!(jupiter_ssb.position_km.norm() > 3.0 * 149_597_870.7);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn spk_j2000_frames_are_rotated_to_icrf_and_other_frames_rejected() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::spk_j2000_frames_are_rotated_to_icrf_and_other_frames_rejected", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
            let mut j2000_bytes = build_cheb_spk(2, &records, -1000.0, 2000.0, 11);
            put_i32(&mut j2000_bytes, RECORD_BYTES + 48, 1);
            let j2000 = Spk::parse(j2000_bytes).unwrap();
            let state = j2000.state_at(10, 0, 0.0).unwrap();
            let expected = stkcraft_frames::transform(Frame::J2000, Frame::Icrf, Vec3::new(1.0, 4.0, 7.0), TaiSeconds(0.0), &Eop::default()).unwrap();
            assert_eq!(state.position_km, expected);
            assert_eq!(state.frame, 1);

            let mut non_j2000_bytes = build_cheb_spk(2, &records, -1000.0, 2000.0, 11);
            put_i32(&mut non_j2000_bytes, RECORD_BYTES + 48, 2);
            let non_j2000 = Spk::parse(non_j2000_bytes).unwrap();
            let error = non_j2000.state_at(10, 0, 0.0).unwrap_err();
            assert!(matches!(error, SpiceError::Unsupported(_)), "unexpected error: {error}");
            assert!(error.to_string().contains("J2000"), "clear frame error: {error}");
            assert!(non_j2000.trajectory(10, 0, -500.0, 500.0, 100.0).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn trajectory_samples_compact_states_and_limits() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::trajectory_samples_compact_states_and_limits", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn file_backed_spk_matches_owned_random_access() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::file_backed_spk_matches_owned_random_access", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn verified_spk_length_records_the_opened_snapshot() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::verified_spk_length_records_the_opened_snapshot", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn file_backed_state_detects_same_size_in_place_mutation() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::file_backed_state_detects_same_size_in_place_mutation", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn verified_spk_rejects_bad_identity_and_later_truncation() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::verified_spk_rejects_bad_identity_and_later_truncation", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn verified_reads_authenticate_every_block_across_boundary() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::verified_reads_authenticate_every_block_across_boundary", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "requires local NAIF de440s.bsp"]
    fn verified_de440s_state_matches_unverified_file() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::verified_de440s_state_matches_unverified_file", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif/de440s.bsp");
            let expected = "c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2";
            let verified = Spk::from_verified_path(&path, expected).unwrap();
            let ordinary = Spk::from_path(&path).unwrap();
            let et = et_from_tai(TaiSeconds(800_000_000.0)).unwrap();
            for index in 0..180 {
                let sample_et = et + f64::from(index) * 60.0;
                let a = verified.state_between(399, 0, sample_et).unwrap();
                let b = ordinary.state_between(399, 0, sample_et).unwrap();
                assert_eq!(a, b);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn parsed_spk_is_owned_and_has_no_mapping() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::parsed_spk_is_owned_and_has_no_mapping", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let records = [0.0, 1000.0, 1.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0, 0.0, 0.0];
            let spk = Spk::parse(build_cheb_spk(2, &records, -1000.0, 2000.0, 11)).unwrap();
            assert!(!spk.is_file_backed());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn type3_has_velocity() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::type3_has_velocity", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn state_table() -> Vec<f64> {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::state_table", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || vec![0.0, 1000.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0])();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
        __result
    }

    #[test]
    fn type9_lagrange_interpolates() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::type9_lagrange_interpolates", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let spk = Spk::parse(build_spk(9, &state_table(), 0.0, 10.0)).unwrap();
            let state = spk.state_at(10, 0, 5.0).unwrap();
            assert!((state.position_km.x - 5.0).abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn type13_hermite_interpolates() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::type13_hermite_interpolates", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let spk = Spk::parse(build_spk(13, &state_table(), 0.0, 10.0)).unwrap();
            let state = spk.state_at(10, 0, 5.0).unwrap();
            assert!((state.position_km.x - 6.25).abs() < 1e-12);
            assert!((state.velocity_km_s.x - 1.25).abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn corrupt_kernels_error() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::corrupt_kernels_error", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(Spk::parse(vec![0u8; 10]).is_err());
            let mut bad = build_spk(2, &[0.0, 1.0, 1.0], 0.0, 1.0);
            bad[0] = b'X';
            assert!(Spk::parse(bad).is_err());
            let mut truncated = build_spk(2, &[0.0, 1.0, 1.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0], 0.0, 1.0);
            truncated.truncate(RECORD_BYTES * 2);
            assert!(Spk::parse(truncated).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "local NAIF kernels are not a CI dependency"]
    fn local_de440s_smoke() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::local_de440s_smoke", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "local NAIF kernels are not a CI dependency"]
    fn local_de440s_and_jup365_trajectory_smoke() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::local_de440s_and_jup365_trajectory_smoke", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sclk_parses_and_converts_partitions() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::sclk_parses_and_converts_partitions", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn ck_optional_sclk_converts_ticks_to_et() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::ck_optional_sclk_converts_ticks_to_et", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn text_kernels_parse() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::text_kernels_parse", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let pck = TextPck::parse("\\begindata\nBODY301_RADII = ( 1737.4 1737.4 1737.4 )\nBODY301_POLE_RA = ( 269.9949 0.0031 0.0 )\n").unwrap();
            assert_eq!(pck.radii(301), Some([1737.4, 1737.4, 1737.4]));
            let lsk = Lsk::parse("\\begindata\nDELTET/DELTA_T_A = 32.184\nDELTET/K = 1.657e-3\n").unwrap();
            assert_eq!(lsk.delta_t_a(), Some(32.184));
            let fk = Fk::parse("\\begindata\nFRAME_MYFRAME = 1400000\nTKFRAME_MYFRAME_RELATIVE = 'J2000'\n").unwrap();
            assert_eq!(fk.frame_id("MYFRAME"), Some(1_400_000));
            assert_eq!(fk.string("TKFRAME_MYFRAME_RELATIVE"), Some("'J2000'"));
            let mk = MetaKernel::parse("\\begindata\nKERNELS_TO_LOAD = ( 'a.bsp' 'b.tpc' )\n").unwrap();
            assert_eq!(mk.kernel_paths, vec!["a.bsp", "b.tpc"]);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn text_pck_reads_only_data_and_handles_d_exponents_and_append() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::text_pck_reads_only_data_and_handles_d_exponents_and_append", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let text = "KPL/PCK\nBODY399_GM = 999\n\\begindata\nBODY399_GM = 3.9860043550702266D+05\nBODY399_RADII = ( 6378.1366 )\nBODY399_RADII += ( 6378.1366 6356.7519 )\n\\begintext\nBODY399_GM = 123\n";
            let pck = TextPck::parse(text).unwrap();
            assert_eq!(pck.value("BODY399_GM"), Some(398_600.435_507_022_66));
            assert_eq!(pck.radii(399), Some([6378.1366, 6378.1366, 6356.7519]));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn text_kernel_rejects_malformed_numeric_and_unclosed_assignment() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::text_kernel_rejects_malformed_numeric_and_unclosed_assignment", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for text in [
                "\\begindata\nA = ( 1 invalid 2 )\n",
                "\\begindata\nA = ( 1 2\n",
                "\\begindata\nA = NaN\n",
                "\\begindata\nA = 'x' invalid\n",
                "\\begindata\nA = ((1))\n",
            ] {
                assert!(TextPck::parse(text).is_err(), "{text}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn text_kernel_replaces_and_appends_in_data_blocks() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::spice::text_kernel_replaces_and_appends_in_data_blocks", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let text = "A = ( 999 )\n\\begindata\nA += ( 1 2 )\nA += ( 3 )\nA = ( 4 )\nA += ( 5 )\n\\begintext\nA = ( 777 )\n";
            let pck = TextPck::parse(text).unwrap();
            assert_eq!(pck.array("A"), Some(&[4.0, 5.0][..]));
            let mk = MetaKernel::parse("\\begindata\nKERNELS_TO_LOAD = ( 'a.bsp' )\nKERNELS_TO_LOAD += ( 'b.bsp' )\n").unwrap();
            assert_eq!(mk.kernel_paths, ["a.bsp", "b.bsp"]);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn text_kernel_rejects_excessive_input() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::spice::text_kernel_rejects_excessive_input", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let text = format!("\\begindata\nA = ( {} )\n", "1 ".repeat(3000));
            assert!(TextPck::parse(&text).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "requires external NAIF generic text kernels"]
    fn local_naif_gm_and_pck_are_read_without_comment_pollution() {
        let __trace =
            stkcraft_trace::begin(
                "crates::ephem::src::spice::local_naif_gm_and_pck_are_read_without_comment_pollution",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
            let gm = TextPck::parse(&std::fs::read_to_string(root.join("gm_de440.tpc")).unwrap()).unwrap();
            assert!((gm.value("BODY399_GM").unwrap() - 398_600.435_507_022_66).abs() < 1e-9);
            assert!((gm.value("BODY301_GM").unwrap() - 4_902.800_118_457_55).abs() < 1e-9);
            let shape = TextPck::parse(&std::fs::read_to_string(root.join("pck00011.tpc")).unwrap()).unwrap();
            assert_eq!(shape.radii(499), Some([3396.19, 3396.19, 3376.2]));
            let lsk = Lsk::parse(&std::fs::read_to_string(root.join("naif0012.tls")).unwrap()).unwrap();
            assert_eq!(lsk.delta_t_a(), Some(32.184));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
