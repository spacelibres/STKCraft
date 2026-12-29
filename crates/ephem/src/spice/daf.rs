//! Bounded DAF storage and descriptor chains shared by SPK, PCK and CK.
use super::SpiceError;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex};
use stkcraft_trace::{function_result, json};

use sha2::{Digest, Sha256};

pub(super) const RECORD_BYTES: usize = 1024;
const MAX_SUMMARIES: usize = 125;
const MAX_RECORDS: usize = 4_000_000;
// Bound allocation and work independently of the maximum valid DAF record address.
pub(super) const MAX_DAF_SUMMARIES: usize = 65_536;
const MAX_SUMMARY_RECORDS: usize = 65_536;
/// File-backed verification hashes at most 4 GiB in 64 KiB blocks.
const MAX_VERIFIED_DAF_BYTES: u64 = 4_294_967_296;
pub(super) const VERIFIED_BLOCK_BYTES: usize = 65_536;
const MAX_VERIFIED_BLOCKS: usize = 65_536;

#[derive(Clone)]
pub(super) enum DafStorage {
    Owned(Vec<u8>),
    File(Arc<FileSource>),
}

pub(super) struct FileSource {
    file: Mutex<File>,
    len: u64,
    pub(super) verified: Option<VerifiedBlocks>,
}

pub(super) struct VerifiedBlocks {
    pub(super) sha256: String,
    hashes: Vec<[u8; 32]>,
}

/// Snapshot-based path APIs keep the old immutable view. Larger PCKs
/// can use the verified file API without allocating the entire kernel.
pub(super) fn read_snapshot(path: &Path) -> Result<Vec<u8>, SpiceError> {
    use super::MAX_BINARY_KERNEL_MEMORY_BYTES as LIMIT;
    let result = (|| {
        let file = File::open(path).map_err(|e| SpiceError::Io(e.to_string()))?;
        let meta = file.metadata().map_err(|e| SpiceError::Io(e.to_string()))?;
        if !meta.is_file() || meta.len() > LIMIT {
            return Err(SpiceError::Malformed("binary kernel exceeds snapshot limit or is not a file"));
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        file.take(LIMIT + 1).read_to_end(&mut bytes).map_err(|e| SpiceError::Io(e.to_string()))?;
        if bytes.len() as u64 != meta.len() {
            return Err(SpiceError::Integrity("binary kernel length changed during read"));
        }
        Ok(bytes)
    })();
    function_result("ephem::daf::read_snapshot", || {
        json!({
            "input":{"source":"local DAF","limit_bytes":LIMIT},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()
        })
    });
    result
}

impl FileSource {
    pub(super) fn open(path: &Path) -> Result<Self, SpiceError> {
        let result = File::open(path).map_err(|error| SpiceError::Io(error.to_string())).and_then(Self::from_file);
        function_result("ephem::FileSource::open", || json!({"input":{"source":"file"},"output":{"opened":result.is_ok()},"error":result.is_err()}));
        result
    }

    pub(super) fn from_file(file: File) -> Result<Self, SpiceError> {
        let result = (|| {
            let len = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?.len();
            Ok(Self { file: Mutex::new(file), len, verified: None })
        })();
        function_result(
            "ephem::FileSource::from_file",
            || json!({"input":{"source":"file","verified":false},"output":{"ok":result.is_ok()},"error":result.is_err()}),
        );
        result
    }

    pub(super) fn from_verified_file(mut file: File, expected: &str) -> Result<Self, SpiceError> {
        let result = (|| {
            if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(SpiceError::Integrity("expected SHA-256 must be 64 hexadecimal digits"));
            }
            let metadata = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?;
            let len = metadata.len();
            if !metadata.is_file() || len == 0 || len > MAX_VERIFIED_DAF_BYTES {
                return Err(SpiceError::Integrity("DAF must be a non-empty regular file no larger than 4 GiB"));
            }
            let count = len.div_ceil(VERIFIED_BLOCK_BYTES as u64) as usize;
            if count > MAX_VERIFIED_BLOCKS {
                return Err(SpiceError::Integrity("DAF block count exceeds limit"));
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
        function_result(
            "ephem::FileSource::from_verified_file",
            || json!({"input":{"source":"file","pin_chars":expected.len()},"output":{"ok":result.is_ok()},"error":result.is_err()}),
        );
        result
    }
}

impl std::fmt::Debug for FileSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("FileSource").field("len", &self.len).finish()
    }
}

impl DafStorage {
    pub(super) fn len(&self) -> u64 {
        let len = match self {
            Self::Owned(bytes) => bytes.len() as u64,
            Self::File(source) => source.len,
        };
        function_result("ephem::DafStorage::len", || json!({"input":{"file":matches!(self,Self::File(_))},"output":{"bytes":len},"error":false}));
        len
    }

    pub(super) fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<(), SpiceError> {
        let result = (|| {
            let end = offset.checked_add(out.len() as u64).ok_or(SpiceError::Malformed("file offset overflow"))?;
            if end > self.len() {
                return Err(SpiceError::Malformed("truncated kernel read"));
            }
            match self {
                Self::Owned(bytes) => {
                    let start = offset as usize;
                    let end = start + out.len();
                    out.copy_from_slice(bytes.get(start..end).ok_or(SpiceError::Malformed("invalid buffer range"))?);
                    Ok(())
                }
                Self::File(source) if source.verified.is_some() => {
                    let mut cache = None;
                    read_verified_at(source, offset, out, &mut cache)
                }
                Self::File(source) => {
                    let mut file = source.file.lock().map_err(|_| SpiceError::Io("DAF file lock poisoned".to_string()))?;
                    file.seek(SeekFrom::Start(offset)).map_err(|error| SpiceError::Io(error.to_string()))?;
                    file.read_exact(out).map_err(|error| SpiceError::Io(error.to_string()))?;
                    Ok(())
                }
            }
        })();
        function_result(
            "ephem::DafStorage::read_at",
            || json!({"input":{"offset_bytes":offset,"count_bytes":out.len()},"output":{"ok":result.is_ok()},"error":result.is_err()}),
        );
        result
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
    let mut file = source.file.lock().map_err(|_| SpiceError::Io("DAF file lock poisoned".to_string()))?;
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

pub(super) struct CachedDafReader<'a> {
    storage: &'a DafStorage,
    cache: RefCell<VerifiedCache>,
}
impl<'a> CachedDafReader<'a> {
    pub(super) fn new(storage: &'a DafStorage) -> Self {
        function_result(
            "ephem::CachedDafReader::new",
            || json!({"input":{"file":matches!(storage,DafStorage::File(_))},"output":{"empty_cache":true},"error":false}),
        );
        Self { storage, cache: RefCell::new(None) }
    }
    fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<(), SpiceError> {
        match self.storage {
            DafStorage::File(source) if source.verified.is_some() => {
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
    pub(super) fn read_word(&self, word: i32) -> Result<f64, SpiceError> {
        let result = (|| {
            if word <= 0 {
                return Err(SpiceError::Malformed("word address out of range"));
            }
            let offset = (word as usize - 1).checked_mul(8).ok_or(SpiceError::Malformed("word offset overflow"))?;
            self.read_f64(offset)
        })();
        function_result(
            "ephem::CachedDafReader::read_word",
            || json!({"input":{"word":word,"word_bytes":8},"output":{"ok":result.is_ok()},"error":result.is_err()}),
        );
        result
    }
}

impl std::fmt::Debug for DafStorage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Owned(bytes) => formatter.debug_tuple("Owned").field(&bytes.len()).finish(),
            Self::File(source) => formatter.debug_tuple("File").field(&source.len).finish(),
        }
    }
}

fn record_offset(record: i32) -> Result<usize, SpiceError> {
    if record <= 0 || record as usize > MAX_RECORDS {
        return Err(SpiceError::Malformed("record number out of range"));
    }
    (record as usize - 1).checked_mul(RECORD_BYTES).ok_or(SpiceError::Malformed("record offset overflow"))
}

pub(super) struct RawSummary {
    pub(super) start: f64,
    pub(super) stop: f64,
    pub(super) ints: Vec<i32>,
    pub(super) begin_word: i32,
    pub(super) end_word: i32,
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

/// Read the descriptor chain once for all little-endian kernel families.
/// The two bounds retain their native units until the caller interprets them.
pub(super) fn daf_summaries(source: &DafStorage, magic: &[u8; 8], expected_ni: i32) -> Result<Vec<RawSummary>, SpiceError> {
    let reader = CachedDafReader::new(source);
    let len = source.len();
    let result = (|| {
        if len < RECORD_BYTES as u64 {
            return Err(SpiceError::Malformed("file smaller than one DAF record"));
        }
        let mut header = [0; 8];
        reader.read_at(0, &mut header)?;
        if &header != magic {
            return Err(SpiceError::Malformed("unexpected DAF file type"));
        }
        if reader.read_i32(8)? != 2 || !matches!(expected_ni, 5 | 6) || reader.read_i32(12)? != expected_ni {
            return Err(SpiceError::Unsupported("DAF summary dimensions do not match kernel family"));
        }
        let nd = 2;
        let ni = expected_ni as usize;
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
                let start = reader.read_f64(summary)?;
                let stop = reader.read_f64(summary + 8)?;
                if stop < start {
                    return Err(SpiceError::Malformed("invalid segment coverage"));
                }
                let mut ints = Vec::with_capacity(ni);
                for position in 0..ni {
                    ints.push(reader.read_i32(summary + nd * 8 + position * 4)?);
                }
                let begin_word = *ints.get(ni - 2).ok_or(SpiceError::Malformed("DAF summary begin word"))?;
                let end_word = *ints.get(ni - 1).ok_or(SpiceError::Malformed("DAF summary end word"))?;
                if begin_word <= 0 || end_word < begin_word {
                    return Err(SpiceError::Malformed("invalid word range"));
                }
                if (end_word as u64) * 8 > len {
                    return Err(SpiceError::Malformed("word range extends past end of file"));
                }
                summaries.push(RawSummary { start, stop, ints, begin_word, end_word });
            }
            record = next_summary_record(next)?;
        }

        Ok(summaries)
    })();
    stkcraft_trace::function_result("ephem::spice::daf_summaries", || {
        stkcraft_trace::json!({
            "input":{"bytes":len,"family":std::str::from_utf8(magic).ok(),"ni":expected_ni,"file":matches!(source,DafStorage::File(_))},
            "output":{"segments":result.as_ref().ok().map(Vec::len)},"error":result.is_err()
        })
    });
    result
}
