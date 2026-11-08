//! SPICE kernel readers (M8): DAF summary parsing, SPK type 2/3/9/13 position queries,
//! text PCK/LSK/FK assignments and meta-kernel lists. All parsing is bounded and returns errors.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use stkcraft_math::Vec3;
use thiserror::Error;

const RECORD_BYTES: usize = 1024;
const SUMMARY_CONTROL_BYTES: usize = 24;
const MAX_SUMMARIES: usize = 125;
const MAX_RECORDS: usize = 100_000;
const MAX_TABLE_ENTRIES: usize = 100_000;

#[derive(Debug, Error)]
pub enum SpiceError {
    #[error("I/O error: {0}")]
    Io(String),
    #[error("malformed SPICE kernel: {0}")]
    Malformed(&'static str),
    #[error("unsupported SPICE feature: {0}")]
    Unsupported(&'static str),
    #[error("time is outside the segment coverage")]
    OutOfRange,
    #[error("no SPK segment for target {target} and center {center}")]
    NoSegment { target: i32, center: i32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpkState {
    pub position_km: Vec3,
    pub velocity_km_s: Vec3,
    pub frame: i32,
}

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
    bytes: Vec<u8>,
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

fn parse_summaries(bytes: &[u8]) -> Result<(Vec<SpkSegment>, usize, usize), SpiceError> {
    if bytes.len() < RECORD_BYTES {
        return Err(SpiceError::Malformed("file smaller than one DAF record"));
    }
    if bytes.get(0..8) != Some(b"DAF/SPK ") {
        return Err(SpiceError::Malformed("not a DAF/SPK file"));
    }
    let nd = read_i32(bytes, 8)?;
    let ni = read_i32(bytes, 12)?;
    if !(0..=124).contains(&nd) || !(2..=250).contains(&ni) {
        return Err(SpiceError::Malformed("invalid DAF summary sizes"));
    }
    if nd != 2 || ni != 6 {
        return Err(SpiceError::Unsupported("SPK summaries must have ND=2, NI=6"));
    }
    let nd = nd as usize;
    let ni = ni as usize;
    let summary_size = nd * 8 + ni * 4;
    let mut record = read_i32(bytes, 76)?;
    let mut visited = 0usize;
    let mut segments = Vec::new();
    while record != 0 {
        visited += 1;
        if visited > MAX_RECORDS {
            return Err(SpiceError::Malformed("summary record chain is too long"));
        }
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
        for index in 0..count {
            let summary = offset + SUMMARY_CONTROL_BYTES + index * summary_size;
            if summary + summary_size > bytes.len() {
                return Err(SpiceError::Malformed("summary is truncated"));
            }
            let start_et = read_f64(bytes, summary)?;
            let stop_et = read_f64(bytes, summary + 8)?;
            let target = read_i32(bytes, summary + 16)?;
            let center = read_i32(bytes, summary + 20)?;
            let frame = read_i32(bytes, summary + 24)?;
            let data_type = read_i32(bytes, summary + 28)?;
            let begin_word = read_i32(bytes, summary + 32)?;
            let end_word = read_i32(bytes, summary + 36)?;
            if !start_et.is_finite() || !stop_et.is_finite() || stop_et < start_et {
                return Err(SpiceError::Malformed("invalid segment coverage"));
            }
            if begin_word <= 0 || end_word < begin_word {
                return Err(SpiceError::Malformed("invalid segment address range"));
            }
            segments.push(SpkSegment { start_et, stop_et, target, center, frame, data_type, begin_word, end_word });
        }
        let next = next as i64;
        if next < 0 || next > i32::MAX as i64 {
            return Err(SpiceError::Malformed("next record out of range"));
        }
        record = next as i32;
    }
    Ok((segments, nd, ni))
}

impl Spk {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        let (segments, nd, ni) = parse_summaries(&bytes)?;
        for segment in &segments {
            let begin = segment.begin_word as usize;
            let end = segment.end_word as usize;
            if begin == 0 || end < begin {
                return Err(SpiceError::Malformed("invalid SPK segment bounds"));
            }
            if end.checked_mul(8).is_none_or(|bytes_end| bytes_end > bytes.len()) {
                return Err(SpiceError::Malformed("SPK segment extends past end of file"));
            }
        }
        let _ = (nd, ni);
        Ok(Self { bytes, segments })
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let bytes = std::fs::read(path).map_err(|error| SpiceError::Io(error.to_string()))?;
        Self::parse(bytes)
    }

    pub fn segments(&self) -> &[SpkSegment] {
        &self.segments
    }

    pub fn state_at(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        if !et.is_finite() {
            return Err(SpiceError::Malformed("non-finite query time"));
        }
        let mut matching = self.segments.iter().filter(|segment| segment.target == target && segment.center == center);
        let mut found_any = false;
        for segment in matching.by_ref() {
            found_any = true;
            if et >= segment.start_et && et <= segment.stop_et {
                return self.evaluate(segment, et);
            }
        }
        if found_any { Err(SpiceError::OutOfRange) } else { Err(SpiceError::NoSegment { target, center }) }
    }

    pub fn state(&self, target: i32, center: i32, et: f64) -> Result<SpkState, SpiceError> {
        self.state_at(target, center, et)
    }

    fn evaluate(&self, segment: &SpkSegment, et: f64) -> Result<SpkState, SpiceError> {
        let begin = segment.begin_word;
        let end = segment.end_word;
        let count = (end - begin + 1) as usize;
        if count < 3 {
            return Err(SpiceError::Malformed("segment data is too short"));
        }
        let words = |index: usize| word_f64(&self.bytes, begin + index as i32);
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
        if remaining % n != 0 {
            return Err(SpiceError::Malformed("SPK record sizes do not divide evenly"));
        }
        let record_len = remaining / n;
        let _ = mid;
        match segment.data_type {
            2 | 3 => self.evaluate_chebyshev(segment, et, radius, n, record_len, words),
            9 | 13 => self.evaluate_states(segment, et, n, record_len, words),
            other => Err(SpiceError::Unsupported(if other == 9 { "SPK type 9" } else { "SPK data type" })),
        }
    }

    fn evaluate_chebyshev(
        &self,
        segment: &SpkSegment,
        et: f64,
        radius: f64,
        n: usize,
        record_len: usize,
        words: impl Fn(usize) -> Result<f64, SpiceError>,
    ) -> Result<SpkState, SpiceError> {
        let per_coordinate = if segment.data_type == 2 {
            if record_len < 4 || (record_len - 1) % 3 != 0 {
                return Err(SpiceError::Malformed("invalid type 2 record length"));
            }
            (record_len - 1) / 3
        } else {
            if record_len < 7 || (record_len - 1) % 6 != 0 {
                return Err(SpiceError::Malformed("invalid type 3 record length"));
            }
            (record_len - 1) / 6
        };
        for index in 0..n {
            let base = 3 + index * record_len;
            let x = words(base)?;
            if (et - x).abs() <= radius + 1e-9 {
                let tau = if radius > 0.0 { (et - x) / radius } else { 0.0 };
                let offset = base + 1;
                let px = chebyshev(&words, offset, per_coordinate, tau)?;
                let py = chebyshev(&words, offset + per_coordinate, per_coordinate, tau)?;
                let pz = chebyshev(&words, offset + 2 * per_coordinate, per_coordinate, tau)?;
                let (vx, vy, vz) = if segment.data_type == 3 || record_len > 6 * per_coordinate {
                    let velocity_offset = offset + 3 * per_coordinate;
                    (
                        chebyshev(&words, velocity_offset, per_coordinate, tau)?,
                        chebyshev(&words, velocity_offset + per_coordinate, per_coordinate, tau)?,
                        chebyshev(&words, velocity_offset + 2 * per_coordinate, per_coordinate, tau)?,
                    )
                } else {
                    (0.0, 0.0, 0.0)
                };
                return Ok(SpkState { position_km: Vec3::new(px, py, pz), velocity_km_s: Vec3::new(vx, vy, vz), frame: segment.frame });
            }
        }
        Err(SpiceError::OutOfRange)
    }

    fn evaluate_states(
        &self,
        segment: &SpkSegment,
        et: f64,
        n: usize,
        record_len: usize,
        words: impl Fn(usize) -> Result<f64, SpiceError>,
    ) -> Result<SpkState, SpiceError> {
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
    }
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
    values: HashMap<String, f64>,
}

impl Lsk {
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let (arrays, _) = parse_assignments(text)?;
        let mut lsk = Self::default();
        for (name, values) in arrays {
            if let Some(first) = values.first() {
                lsk.values.insert(name, *first);
            }
        }
        Ok(lsk)
    }

    pub fn value(&self, name: &str) -> Option<f64> {
        self.values.get(name).copied()
    }

    pub fn delta_t_a(&self) -> Option<f64> {
        self.value("DELTET/DELTA_T_A")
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

fn parse_assignments(text: &str) -> Result<AssignmentMaps, SpiceError> {
    let mut arrays = HashMap::new();
    let mut strings = HashMap::new();
    let mut lines = text.lines();
    while let Some(raw) = lines.next() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('*') || line.starts_with("\\") {
            continue;
        }
        let Some(position) = line.find('=') else {
            continue;
        };
        let name = line[..position].trim().to_string();
        if name.is_empty() || name.len() > 256 {
            return Err(SpiceError::Malformed("invalid kernel assignment name"));
        }
        let mut value = line[position + 1..].trim().to_string();
        while value.matches('(').count() > value.matches(')').count() {
            let Some(next) = lines.next() else {
                break;
            };
            value.push(' ');
            value.push_str(next.trim());
            if value.len() > 4_096 {
                return Err(SpiceError::Malformed("kernel assignment is too long"));
            }
        }
        let numbers = parse_numbers(&value);
        if !numbers.is_empty() {
            arrays.insert(name.clone(), numbers);
        }
        if value.contains('\'') {
            strings.insert(name, value);
        }
        if arrays.len() > MAX_TABLE_ENTRIES || strings.len() > MAX_TABLE_ENTRIES {
            return Err(SpiceError::Malformed("too many kernel assignments"));
        }
    }
    Ok((arrays, strings))
}

fn parse_numbers(value: &str) -> Vec<f64> {
    let mut numbers = Vec::new();
    let mut current = String::new();
    let mut quote = false;
    for character in value.chars() {
        if character == '\'' {
            quote = !quote;
            continue;
        }
        if quote {
            continue;
        }
        if character.is_ascii_digit() || matches!(character, '.' | '-' | '+' | 'e' | 'E' | 'd' | 'D') {
            current.push(character);
        } else if !current.is_empty() {
            if let Ok(number) = current.parse::<f64>() {
                if number.is_finite() {
                    numbers.push(number);
                }
            }
            current.clear();
        }
    }
    if !current.is_empty() {
        if let Ok(number) = current.parse::<f64>() {
            if number.is_finite() {
                numbers.push(number);
            }
        }
    }
    numbers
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

    #[test]
    fn type2_chebyshev_query() {
        let data = [0.0, 1000.0, 1.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0];
        let spk = Spk::parse(build_spk(2, &data, -1000.0, 1000.0)).unwrap();
        let state = spk.state_at(10, 0, 0.0).unwrap();
        assert_eq!(state.position_km, Vec3::new(-2.0, -2.0, -2.0));
        assert!(spk.state_at(10, 0, 2000.0).is_err());
        assert!(spk.state_at(99, 0, 0.0).is_err());
    }

    #[test]
    fn type3_has_velocity() {
        let mut data = vec![0.0, 1000.0, 1.0, 0.0];
        data.extend([1.0, 0.0, 0.0]);
        data.extend([4.0, 0.0, 0.0]);
        data.extend([7.0, 0.0, 0.0]);
        data.extend([2.0, 0.0, 0.0]);
        data.extend([3.0, 0.0, 0.0]);
        data.extend([4.0, 0.0, 0.0]);
        let spk = Spk::parse(build_spk(3, &data, -1000.0, 1000.0)).unwrap();
        let state = spk.state_at(10, 0, 0.0).unwrap();
        assert_eq!(state.position_km, Vec3::new(1.0, 4.0, 7.0));
        assert_eq!(state.velocity_km_s, Vec3::new(2.0, 3.0, 4.0));
    }

    fn state_table() -> Vec<f64> {
        vec![0.0, 1000.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0]
    }

    #[test]
    fn type9_lagrange_interpolates() {
        let spk = Spk::parse(build_spk(9, &state_table(), 0.0, 10.0)).unwrap();
        let state = spk.state_at(10, 0, 5.0).unwrap();
        assert!((state.position_km.x - 5.0).abs() < 1e-12);
    }

    #[test]
    fn type13_hermite_interpolates() {
        let spk = Spk::parse(build_spk(13, &state_table(), 0.0, 10.0)).unwrap();
        let state = spk.state_at(10, 0, 5.0).unwrap();
        assert!((state.position_km.x - 6.25).abs() < 1e-12);
        assert!((state.velocity_km_s.x - 1.25).abs() < 1e-12);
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
        let segment = spk.segments()[0];
        let middle = 0.5 * (segment.start_et + segment.stop_et);
        assert!(spk.state_at(segment.target, segment.center, middle).is_ok());
    }

    #[test]
    fn text_kernels_parse() {
        let pck = TextPck::parse("BODY301_RADII = ( 1737.4 1737.4 1737.4 )\nBODY301_POLE_RA = ( 269.9949 0.0031 0.0 )\n").unwrap();
        assert_eq!(pck.radii(301), Some([1737.4, 1737.4, 1737.4]));
        let lsk = Lsk::parse("DELTET/DELTA_T_A = 32.184\nDELTET/K = 1.657e-3\n").unwrap();
        assert_eq!(lsk.delta_t_a(), Some(32.184));
        let fk = Fk::parse("FRAME_MYFRAME = 1400000\nTKFRAME_MYFRAME_RELATIVE = 'J2000'\n").unwrap();
        assert_eq!(fk.frame_id("MYFRAME"), Some(1_400_000));
        assert_eq!(fk.string("TKFRAME_MYFRAME_RELATIVE"), Some("'J2000'"));
        let mk = MetaKernel::parse("KERNELS_TO_LOAD = ( 'a.bsp' 'b.tpc' )\n").unwrap();
        assert_eq!(mk.kernel_paths, vec!["a.bsp", "b.tpc"]);
    }
}
