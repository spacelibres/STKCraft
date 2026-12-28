//! Compatibility with the original synthetic, ET-tagged test kernels.
//! This format has no NAIF encoding, parallel scale or cumulative clock partitions.
use super::{SpiceError, parse_assignments};
use std::{fs::File, io::Read, path::Path};
use stkcraft_trace::{function_result, json};

/// Legacy fixture calibration. Real kernel partitions contain clock readouts
/// and must be loaded through [`super::Type1Clock`].
#[derive(Clone, Debug, PartialEq)]
pub struct SclkPartition {
    pub code: String,
    pub ticks_per_second: f64,
    pub offset_s: f64,
    pub start_tick: f64,
    pub stop_tick: f64,
}

/// Compatibility API for the original fixed-frequency test layout only.
/// Native KPL/SCLK clocks use [`super::Type1Clock`] and cannot be used as ET-tagged CK fixtures.
#[derive(Clone, Debug, Default)]
pub struct Sclk {
    pub kernel_id: String,
    pub data_type: Option<i32>,
    partitions: Vec<SclkPartition>,
}

impl Sclk {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let result = (|| {
            if text.lines().map(str::trim).find(|line| !line.is_empty()).is_some_and(|line| line.eq_ignore_ascii_case("KPL/SCLK")) {
                return Err(SpiceError::Unsupported("KPL/SCLK requires a pinned Type1Clock"));
            }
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
        function_result(
            "ephem::Sclk::parse",
            || json!({"input":{"source":"legacy fixture","bytes":text.len()},"output":{"loaded":result.is_ok()},"error":result.is_err()}),
        );
        result
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let result = (|| {
            let mut text = String::new();
            File::open(path)
                .and_then(|file| file.take(16 * 1024 * 1024 + 1).read_to_string(&mut text))
                .map_err(|error| SpiceError::Io(error.to_string()))?;
            Self::parse(&text)
        })();
        function_result(
            "ephem::Sclk::from_path",
            || json!({"input":{"source":"legacy fixture","local":true},"output":{"loaded":result.is_ok()},"error":result.is_err()}),
        );
        result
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
