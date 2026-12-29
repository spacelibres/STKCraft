//! Pinned type-1 spacecraft clocks. The time provider owns encoding,
//! partitions, piecewise rate selection, and both directions of conversion.
//! See NAIF SCLK Required Reading, and the SCT2E and SCE2C contracts.
use super::{DafStorage, FileSource, Lsk, SpiceError, daf_summaries};
use sha2::{Digest, Sha256};
use std::{fs::File, sync::Arc};
use stkcraft_modules::time::{LeapSecondTable, SclkKernel, SclkTimeSystem};
use stkcraft_trace::{function_result, json};
mod pointing;
pub use pointing::{CkEpochQuery, CkPointing, CkSnapshot, CkTickQuery};

/// Bound each SCLK or LSK before loading it into memory.
pub const MAX_CLOCK_TEXT_BYTES: usize = 1_048_576;

/// An immutable kernel and its independently selected digest over original bytes.
#[derive(Clone, Copy)]
pub struct ClockText<'a> {
    pub bytes: &'a [u8],
    pub sha256: [u8; 32],
}

/// Source identities for a numerical result. Never infer a clock from an instrument number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockSource {
    pub spacecraft_id: i32,
    pub parallel: SclkTimeSystem,
    pub sclk_sha256: [u8; 32],
    pub lsk_sha256: Option<[u8; 32]>,
}

/// Read-only time conversion for one clock. The clock is bound once and cannot
/// be switched between queries. Native CK times are continuous encoded ticks.
#[derive(Clone)]
pub struct Type1Clock {
    source: ClockSource,
    kernel: SclkKernel,
    table: Option<LeapSecondTable>,
}

impl<'a> ClockText<'a> {
    fn checked(self, family: &'static str) -> Result<&'a str, SpiceError> {
        let result = (|| {
            // The independent parser tokenizes the text. Bound work before hashing or parsing.
            if self.bytes.is_empty() || self.bytes.len() > MAX_CLOCK_TEXT_BYTES {
                return Err(SpiceError::Malformed("clock kernel size outside supported range"));
            }
            if <[u8; 32]>::from(Sha256::digest(self.bytes)) != self.sha256 {
                return Err(SpiceError::Integrity("clock kernel SHA-256 mismatch"));
            }
            let text = std::str::from_utf8(self.bytes).map_err(|_| SpiceError::Malformed("invalid clock kernel text"))?;
            if text.contains('\0') || text.lines().next().map(str::trim) != Some(family) {
                return Err(SpiceError::Malformed("clock kernel family mismatch"));
            }
            Ok(text)
        })();
        function_result("ephem::ClockText::checked", || {
            json!({
                "input":{"family":family,"bytes":self.bytes.len(),"expected_sha256":self.sha256},
                "output":{"accepted":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }
}

// The provider accepts either sign and the last matching token. Restrict
// discovery to canonical positive suffixes and one assignment per variable, so another
// clock, an append operation or prose cannot silently replace its calibration.
fn check_pool(text: &str, spacecraft_id: i32) -> Result<(), SpiceError> {
    let result = (|| {
        if spacecraft_id >= 0 || spacecraft_id == i32::MIN {
            return Err(SpiceError::Unsupported("expected a negative NAIF spacecraft ID"));
        }
        let suffix = spacecraft_id.unsigned_abs().to_string();
        let mut seen = std::collections::BTreeSet::new();
        let mut active = false;
        let mut opened = false;
        for line in text.lines().map(str::trim) {
            if line == "\\begindata" && !opened {
                active = true;
                opened = true;
                continue;
            }
            if line == "\\begintext" && active {
                active = false;
                continue;
            }
            if line.contains("\\begindata") || line.contains("\\begintext") {
                return Err(SpiceError::Unsupported("ambiguous clock data section"));
            }
            if !active || line.is_empty() {
                continue;
            }
            let Some((name, value)) = line.split_once('=') else {
                if !line.bytes().all(|b| b.is_ascii_whitespace() || b.is_ascii_digit() || b"+-.EDed,)".contains(&b)) {
                    return Err(SpiceError::Malformed("invalid clock continuation"));
                }
                continue;
            };
            let name = name.trim();
            if value.contains('=') || name.len() > 32 || !seen.insert(name) {
                return Err(SpiceError::Malformed("ambiguous clock assignment"));
            }
            if name == "SCLK_KERNEL_ID" {
                if value.contains("SCLK") {
                    return Err(SpiceError::Malformed("ambiguous clock metadata"));
                }
                continue;
            }
            let (base, id) = name.rsplit_once('_').ok_or(SpiceError::Malformed("missing clock selector"))?;
            // Each complete clock in a shared kernel remains independently selectable.
            if id.starts_with('0')
                || !id.bytes().all(|b| b.is_ascii_digit())
                || id.parse::<i32>().is_err()
                || !matches!(
                    base,
                    "SCLK_DATA_TYPE"
                        | "SCLK01_N_FIELDS"
                        | "SCLK01_TIME_SYSTEM"
                        | "SCLK01_MODULI"
                        | "SCLK01_OFFSETS"
                        | "SCLK01_OUTPUT_DELIM"
                        | "SCLK_PARTITION_START"
                        | "SCLK_PARTITION_END"
                        | "SCLK01_COEFFICIENTS"
                )
            {
                return Err(SpiceError::Unsupported("expected type-1 clock variables without incremental assignments"));
            }
            if id == suffix && matches!(base, "SCLK_DATA_TYPE" | "SCLK01_TIME_SYSTEM") {
                let token = value.trim();
                let token = token.strip_prefix('(').and_then(|t| t.strip_suffix(')')).unwrap_or(token).trim();
                if token != "1" && !(base == "SCLK01_TIME_SYSTEM" && token == "2") {
                    return Err(SpiceError::Unsupported("invalid clock type or time system selector"));
                }
            }
        }
        // Do not rely on the provider's optional type and parallel-time defaults.
        for key in ["SCLK_DATA_TYPE", "SCLK01_TIME_SYSTEM"] {
            if !seen.contains(format!("{key}_{suffix}").as_str()) {
                return Err(SpiceError::Malformed("explicit clock type and time system required"));
            }
        }
        Ok(())
    })();
    function_result("ephem::clock::check_pool", || {
        json!({
            "input":{"bytes":text.len(),"spacecraft":spacecraft_id,"source":"SCLK"},
            "output":{"accepted":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

impl Type1Clock {
    /// Use a single type-1 clock with explicit spacecraft ID and parallel
    /// time system. TDT clocks require a pinned, mission-compatible LSK.
    /// TDB clocks need only the SCLK. No clock data leave the caller.
    pub fn load(spacecraft_id: i32, clock: ClockText<'_>, lsk: Option<ClockText<'_>>) -> Result<Self, SpiceError> {
        let result = (|| {
            let text = clock.checked("KPL/SCLK")?;
            check_pool(text, spacecraft_id)?;
            let kernel = SclkKernel::parse_native(text, spacecraft_id).map_err(|_| SpiceError::Malformed("invalid type-1 clock"))?;
            if !kernel.ticks_per_msb().is_finite()
                || kernel.coefficients().iter().any(|c| !c.ticks.is_finite() || !c.seconds.is_finite() || !c.rate.is_finite())
            {
                return Err(SpiceError::Malformed("non-finite clock calibration"));
            }
            let parallel = kernel.time_system();
            let table = match (parallel, lsk) {
                (SclkTimeSystem::Tdb, None) => None,
                (SclkTimeSystem::Tdt, Some(selected)) => {
                    let parsed = Lsk::parse(selected.checked("KPL/LSK")?)?;
                    if !parsed.matches_utc_policy() {
                        return Err(SpiceError::Malformed("clock LSK conflicts with mission UTC policy"));
                    }
                    let (_, parameters) = parsed.validated_parameters()?;
                    // The provider needs a table even for UNITIM. The transition
                    // list has just been checked against the mission policy.
                    // All five numerical parameters come from the selected file.
                    let mut table = LeapSecondTable::builtin().map_err(|_| SpiceError::Malformed("missing clock time table"))?;
                    [table.delta_t_a, table.k, table.eb, table.m0, table.m1] = parameters;
                    Some(table)
                }
                (SclkTimeSystem::Tdt, None) => return Err(SpiceError::Malformed("TDT clock requires a pinned LSK")),
                (SclkTimeSystem::Tdb, Some(_)) => return Err(SpiceError::Unsupported("TDB clock does not consume an LSK")),
            };
            let source = ClockSource { spacecraft_id, parallel, sclk_sha256: clock.sha256, lsk_sha256: lsk.map(|t| t.sha256) };
            Ok(Self { source, kernel, table })
        })();
        function_result("ephem::Type1Clock::load", || {
            json!({
                "input":{"spacecraft":spacecraft_id,"sclk_sha256":clock.sha256,"lsk_sha256":lsk.map(|s|s.sha256)},
                "output":{"loaded":result.is_ok(),"parallel":result.as_ref().ok().map(|v|format!("{:?}",v.source.parallel))},
                "error":result.is_err()
            })
        });
        result
    }

    pub fn source(&self) -> ClockSource {
        function_result("ephem::Type1Clock::source", || {
            json!({
                "input":{"source":"SCLK"},"output":{"spacecraft":self.source.spacecraft_id,"parallel":format!("{:?}",self.source.parallel),
                "sclk_sha256":self.source.sclk_sha256,"lsk_sha256":self.source.lsk_sha256},"error":false
            })
        });
        self.source
    }

    /// Continuous encoded ticks to TDB seconds past J2000. TDT uses the
    /// provider's UNITIM convention, separate from the implicit SPK model.
    pub fn tick_to_et(&self, ticks: f64) -> Result<f64, SpiceError> {
        let result = match &self.table {
            Some(table) => self.kernel.ticks_to_et(ticks, table),
            None => self.kernel.parallel_seconds(ticks),
        }
        .ok()
        .filter(|v| v.is_finite())
        .ok_or(SpiceError::OutOfRange);
        function_result("ephem::Type1Clock::tick_to_et", || {
            json!({
                "input":{"encoded_ticks":ticks,"spacecraft":self.source.spacecraft_id,"sclk_sha256":self.source.sclk_sha256,"lsk_sha256":self.source.lsk_sha256},
                "output":{"et_tdb_j2000_s":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result
    }

    /// TDB seconds past J2000 to continuous encoded ticks, without integer rounding.
    pub fn et_to_tick(&self, et: f64) -> Result<f64, SpiceError> {
        let result = match &self.table {
            Some(table) => self.kernel.et_to_ticks(et, table),
            None => self.kernel.ticks_from_parallel(et),
        }
        .ok()
        .filter(|v| v.is_finite())
        .ok_or(SpiceError::OutOfRange);
        function_result("ephem::Type1Clock::et_to_tick", || {
            json!({
                "input":{"et_tdb_j2000_s":et,"spacecraft":self.source.spacecraft_id,"sclk_sha256":self.source.sclk_sha256,"lsk_sha256":self.source.lsk_sha256},
                "output":{"encoded_ticks":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result
    }
}

/// Explicit instrument-to-clock mapping supplied by a trusted host. Do not
/// infer it by integer division or choose a clock from file ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CkBinding {
    pub spacecraft_id: i32,
    pub instrument: i32,
    pub frame: i32,
    pub ck_sha256: [u8; 32],
}

/// The two descriptor endpoints only. Native CK segments can have internal
/// gaps and overlap each other. These bounds never establish pointing availability.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CkDescriptorTime {
    pub binding: CkBinding,
    pub clock: ClockSource,
    pub segment_index: usize,
    pub data_type: i32,
    pub has_rates: bool,
    pub encoded_ticks: [f64; 2],
    pub et_tdb_s: [f64; 2],
}

impl Type1Clock {
    /// Inspect standard CK descriptors in file order, preserving the original
    /// ticks and both source identities. No attitude interpolation or merging.
    /// The verified file handle is consumed without resolving its path again.
    /// Both IEEE orders use GeoCalc within the snapshot limit. Larger
    /// little-endian files retain bounded, block-verified directory access.
    pub fn ck_descriptor_times(&self, file: File, binding: CkBinding) -> Result<Vec<CkDescriptorTime>, SpiceError> {
        let result = (|| {
            if binding.spacecraft_id != self.source.spacecraft_id {
                return Err(SpiceError::Integrity("CK binding selects a different spacecraft clock"));
            }
            let pin = format!("{:x}", sha2::digest::Output::<Sha256>::from(binding.ck_sha256));
            let storage = DafStorage::File(Arc::new(FileSource::from_verified_file(file, &pin)?));
            let len = storage.len();
            if len <= super::MAX_BINARY_KERNEL_MEMORY_BYTES {
                // Recheck touched blocks on the same open handle. The byte API
                // authenticates the completed snapshot before it is decoded.
                let mut image = vec![0; len as usize];
                storage.read_at(0, &mut image)?;
                return Ok(self.ck_snapshot(image, binding)?.times);
            }
            // NAIF CK Required Reading, Segment Descriptors. Six integers
            // include the angular-rate flag. Do not consume legacy NI=5 data.
            let mut bff = [0; 8];
            storage.read_at(88, &mut bff)?;
            if &bff != b"LTL-IEEE" {
                return Err(SpiceError::Unsupported("large CK descriptors require LTL-IEEE"));
            }
            let mut records = Vec::new();
            for (segment_index, descriptor) in daf_summaries(&storage, b"DAF/CK  ", 6)?.into_iter().enumerate() {
                let &[instrument, frame, data_type, flag, _, _] = descriptor.ints.as_slice() else {
                    return Err(SpiceError::Malformed("incomplete CK descriptor"));
                };
                if !matches!(flag, 0 | 1) || data_type < 1 || descriptor.start < 0. {
                    return Err(SpiceError::Malformed("invalid CK descriptor"));
                }
                if (instrument, frame) != (binding.instrument, binding.frame) {
                    continue;
                }
                records.push(self.descriptor_time(binding, segment_index, data_type, flag == 1, [descriptor.start, descriptor.stop])?);
            }
            if records.is_empty() {
                return Err(SpiceError::OutOfRange);
            }
            Ok(records)
        })();
        function_result("ephem::Type1Clock::ck_descriptor_times", || {
            json!({
                "input":{"spacecraft":binding.spacecraft_id,"instrument":binding.instrument,"frame":binding.frame,
                    "ck_sha256":binding.ck_sha256,"sclk_sha256":self.source.sclk_sha256,"lsk_sha256":self.source.lsk_sha256},
                "output":{"segments":result.as_ref().ok().map(Vec::len),"scale":"TDB J2000","units":["encoded ticks","s"]},
                "error":result.is_err()
            })
        });
        result
    }
}
