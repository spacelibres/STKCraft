//! CCSDS NDM KVN core (M8): generic KVN blocks and OPM/OMM/OEM messages.
//!
//! Policy and bounds:
//! - Keys are case-insensitive; writers emit uppercase keys and a deterministic field order.
//! - Unknown keys are retained in ExtraField and re-emitted, so optional extensions survive a
//!   round trip; COMMENT lines are ignored. Duplicate keys and malformed lines fail with a line
//!   number.
//! - Limits: 8 MiB per message, 200k lines, 10k fields per block/segment, 1k OEM segments,
//!   200k OEM state vectors; numeric values must be finite and within +/-1e18.
//! - Test messages in this module are synthetic; no standard text is copied.
//!
//! Covered core fields: OPM/OMM/OEM/ADM(AEM/APM/ACM)/TDM/CDM/RDM/PRM headers, object and frame
//! metadata, OPM covariance, OEM/ADM/TDM segments, attitude quaternion states, TDM observations,
//! CDM conjunction metadata, RDM reentry state and PRM pointing states.
//! Not covered in M8: ADM/ACM covariance and physical-property blocks, CDM state-vector blocks,
//! TDM observation-type tables, XML/NDM encodings and binary NDM. Those fields are retained as
//! unknown extra fields where they appear as KVN keys, but are not typed.

pub(crate) mod opm;

use crate::FormatError;
pub use crate::ndm_xml::{parse_oem_xml, write_oem_xml};
use stkcraft_trace::json;

pub const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KvnBlock {
    pub name: String,
    pub entries: Vec<(String, String)>,
}

pub fn parse_kvn(text: &str) -> Result<KvnBlock, FormatError> {
    if text.len() > MAX_MESSAGE_BYTES {
        return Err(FormatError::TooLarge);
    }
    let mut block = KvnBlock::default();
    let mut first = true;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("COMMENT") {
            continue;
        }
        if first {
            block.name = line.to_string();
            first = false;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(FormatError::Parse { line: index + 1, message: "expected key=value".to_string() });
        };
        block.entries.push((key.trim().to_string(), value.trim().to_string()));
    }
    if block.name.is_empty() {
        return Err(FormatError::Missing("block name"));
    }
    Ok(block)
}

pub fn write_kvn(block: &KvnBlock) -> String {
    let mut out = String::new();
    out.push_str(&block.name);
    out.push('\n');
    for (key, value) in &block.entries {
        out.push_str(&format!("{key} = {value}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_a_block() {
        let text = "BLOCK\nA = 3.0\nB = 2026-01-01T00:00:00Z\n";
        let block = parse_kvn(text).unwrap();
        assert_eq!(block.entries.len(), 2);
        let again = parse_kvn(&write_kvn(&block)).unwrap();
        assert_eq!(block, again);
    }

    #[test]
    fn rejects_large_or_bad_input() {
        assert!(parse_kvn(&"x".repeat(MAX_MESSAGE_BYTES + 1)).is_err());
        assert!(parse_kvn("NAME\nnot a pair").is_err());
    }
}

use std::collections::HashSet;

pub const MAX_KVN_LINES: usize = 200_000;
pub const MAX_FIELDS: usize = 10_000;
pub const MAX_OEM_SEGMENTS: usize = 1_000;
pub const MAX_STATE_VECTORS: usize = 200_000;
pub const MAX_VALUE: f64 = 1.0e18;
pub const MAX_TEXT: usize = 1_024;

#[derive(Clone, Debug, PartialEq)]
pub struct ExtraField {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StateVector {
    pub epoch: String,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Covariance {
    pub matrix: [[f64; 6]; 6],
}

impl Covariance {
    pub fn zero() -> Self {
        Self { matrix: [[0.0; 6]; 6] }
    }

    pub fn get(&self, row: usize, column: usize) -> f64 {
        self.matrix.get(row).and_then(|row| row.get(column)).copied().unwrap_or(0.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opm {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub object_name: String,
    pub object_id: Option<String>,
    pub center_name: String,
    pub ref_frame: String,
    pub time_system: String,
    pub state: StateVector,
    pub covariance: Option<Covariance>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Omm {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub object_name: String,
    pub object_id: Option<String>,
    pub center_name: String,
    pub ref_frame: String,
    pub time_system: String,
    pub epoch: String,
    pub semi_major_axis_km: f64,
    pub eccentricity: f64,
    pub inclination_deg: f64,
    pub raan_deg: f64,
    pub arg_pericenter_deg: f64,
    pub mean_anomaly_deg: f64,
    pub gm_km3_s2: f64,
    pub mean_motion_rev_day: Option<f64>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Oem {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub segments: Vec<OemSegment>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OemSegment {
    pub object_name: String,
    pub object_id: Option<String>,
    pub center_name: String,
    pub ref_frame: String,
    pub time_system: String,
    pub start_time: String,
    pub stop_time: String,
    pub interpolation: Option<String>,
    pub interpolation_degree: Option<u32>,
    /// USEABLE_START_TIME and USEABLE_STOP_TIME as written; checked by `crate::oem`.
    pub useable_start_time: Option<String>,
    pub useable_stop_time: Option<String>,
    pub states: Vec<StateVector>,
    /// Accelerations in km/s^2, parallel to `states`; `None` for a line without them. They are
    /// kept and written back but not used for interpolation.
    pub accelerations: Vec<Option<[f64; 3]>>,
    pub extra: Vec<ExtraField>,
}

#[derive(Default)]
struct OemSegmentBuilder {
    object_name: Option<String>,
    object_id: Option<String>,
    center_name: Option<String>,
    ref_frame: Option<String>,
    time_system: Option<String>,
    start_time: Option<String>,
    stop_time: Option<String>,
    interpolation: Option<String>,
    interpolation_degree: Option<u32>,
    useable_start_time: Option<String>,
    useable_stop_time: Option<String>,
    states: Vec<StateVector>,
    extra: Vec<ExtraField>,
    seen: HashSet<String>,
}

impl OemSegmentBuilder {
    fn finish(self, line: usize) -> Result<OemSegment, FormatError> {
        let segment = OemSegment {
            object_name: required_text(self.object_name, line, "OBJECT_NAME")?,
            object_id: self.object_id,
            center_name: required_text(self.center_name, line, "CENTER_NAME")?,
            ref_frame: required_text(self.ref_frame, line, "REF_FRAME")?,
            time_system: required_text(self.time_system, line, "TIME_SYSTEM")?,
            start_time: required_text(self.start_time, line, "START_TIME")?,
            stop_time: required_text(self.stop_time, line, "STOP_TIME")?,
            interpolation: self.interpolation,
            interpolation_degree: self.interpolation_degree,
            useable_start_time: self.useable_start_time,
            useable_stop_time: self.useable_stop_time,
            accelerations: self.states.iter().map(|_| None).collect(),
            states: self.states,
            extra: self.extra,
        };
        Ok(segment)
    }
}

fn ensure_size(text: &str) -> Result<(), FormatError> {
    if text.len() > MAX_MESSAGE_BYTES { Err(FormatError::TooLarge) } else { Ok(()) }
}

fn check_line_count(line: usize) -> Result<(), FormatError> {
    if line > MAX_KVN_LINES { Err(FormatError::Limit("KVN line limit exceeded")) } else { Ok(()) }
}

fn split_entry(line_number: usize, line: &str) -> Result<(String, String), FormatError> {
    let (key, value) = line.split_once('=').ok_or_else(|| FormatError::Parse { line: line_number, message: "expected KEY = VALUE".to_string() })?;
    let mut key = key.trim().to_ascii_uppercase();
    let value = value.trim().to_string();
    if key.is_empty() || key.len() > 64 || !key.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return Err(FormatError::BadValue { line: line_number, key: "KEY".to_string(), message: "invalid key".to_string() });
    }
    if key == "COMMENT" {
        return Ok((key, value));
    }
    if value.len() > MAX_TEXT {
        return Err(FormatError::Limit("KVN value is too long"));
    }
    key.shrink_to_fit();
    Ok((key, value))
}

fn text_value(line: usize, key: &str, value: String) -> Result<String, FormatError> {
    if value.is_empty() {
        return Err(FormatError::BadValue { line, key: key.to_string(), message: "empty value".to_string() });
    }
    Ok(value)
}

fn number_value(line: usize, key: &str, value: &str) -> Result<f64, FormatError> {
    let number = value.parse::<f64>().map_err(|_| FormatError::BadValue { line, key: key.to_string(), message: "not a number".to_string() })?;
    if !number.is_finite() || number.abs() > MAX_VALUE {
        return Err(FormatError::BadValue { line, key: key.to_string(), message: "non-finite or out of range".to_string() });
    }
    Ok(number)
}

fn required_text(value: Option<String>, line: usize, key: &'static str) -> Result<String, FormatError> {
    value.ok_or(FormatError::MissingKey { line, key })
}

fn required_number(value: Option<f64>, line: usize, key: &'static str) -> Result<f64, FormatError> {
    value.ok_or(FormatError::MissingKey { line, key })
}

fn epoch_value(line: usize, value: String) -> Result<String, FormatError> {
    if value.len() < 10 || !value.contains('T') || value.len() > MAX_TEXT {
        return Err(FormatError::BadValue { line, key: "EPOCH".to_string(), message: "expected an ISO 8601 epoch".to_string() });
    }
    Ok(value)
}

fn check_duplicate(seen: &mut HashSet<String>, key: &str, line: usize) -> Result<(), FormatError> {
    if !seen.insert(key.to_string()) {
        return Err(FormatError::DuplicateKey { line, key: key.to_string() });
    }
    if seen.len() > MAX_FIELDS {
        return Err(FormatError::Limit("too many KVN fields"));
    }
    Ok(())
}

/// One field order for KVN, XML and typed handoffs. Row order is X, Y, Z, VX, VY, VZ.
const COVARIANCE_FIELDS: [(&str, usize, usize); 21] = [
    ("CX_X", 0, 0),
    ("CY_X", 1, 0),
    ("CY_Y", 1, 1),
    ("CZ_X", 2, 0),
    ("CZ_Y", 2, 1),
    ("CZ_Z", 2, 2),
    ("CX_DOT_X", 3, 0),
    ("CX_DOT_Y", 3, 1),
    ("CX_DOT_Z", 3, 2),
    ("CX_DOT_X_DOT", 3, 3),
    ("CY_DOT_X", 4, 0),
    ("CY_DOT_Y", 4, 1),
    ("CY_DOT_Z", 4, 2),
    ("CY_DOT_X_DOT", 4, 3),
    ("CY_DOT_Y_DOT", 4, 4),
    ("CZ_DOT_X", 5, 0),
    ("CZ_DOT_Y", 5, 1),
    ("CZ_DOT_Z", 5, 2),
    ("CZ_DOT_X_DOT", 5, 3),
    ("CZ_DOT_Y_DOT", 5, 4),
    ("CZ_DOT_Z_DOT", 5, 5),
];

pub(crate) fn covariance_key(key: &str) -> Option<(usize, usize)> {
    let result = COVARIANCE_FIELDS.iter().find(|(name, _, _)| *name == key).map(|(_, row, column)| (*row, *column));
    stkcraft_trace::function_result(
        "formats::ccsds::covariance_key",
        || json!({"input":{"key_bytes":key.len()},"output":{"indices":result},"error":result.is_none()}),
    );
    result
}

pub(crate) fn covariance_name(row: usize, column: usize) -> &'static str {
    let name = COVARIANCE_FIELDS.iter().find(|(_, r, c)| *r == row && *c == column).map(|(name, _, _)| *name);
    stkcraft_trace::function_result(
        "formats::ccsds::covariance_name",
        || json!({"input":{"row":row,"column":column},"output":{"name":name},"error":name.is_none()}),
    );
    name.unwrap_or_default()
}

/// Extract the complete lower triangle without conflating missing fields with measured zeros.
/// An upper entry, when supplied, must agree exactly. This checks structure, not definiteness.
/// Only pass original presence information. Legacy zero-filled exports cannot recover missing fields.
pub fn checked_covariance_entries(matrix: &[[Option<f64>; 6]; 6]) -> Option<[f64; 21]> {
    let result = (|| {
        let mut entries = [0.; 21];
        for (slot, (_, row, column)) in entries.iter_mut().zip(COVARIANCE_FIELDS) {
            let value = (*matrix.get(row)?.get(column)?)?;
            let mirror = *matrix.get(column)?.get(row)?;
            if !value.is_finite() || value.abs() > MAX_VALUE || (row == column && value < 0.) || mirror.is_some_and(|m| m != value) {
                return None;
            }
            *slot = value;
        }
        Some(entries)
    })();
    stkcraft_trace::function_result("formats::ccsds::checked_covariance_entries", || {
        json!({"input":{"supplied":matrix.iter().flatten().flatten().count(),"axes":"X,Y,Z,VX,VY,VZ"},
               "output":{"entries":result.as_ref().map(|values|values.len())},"error":result.is_none()})
    });
    result
}

/// The 21 lower-triangle covariance entries as (row, column, value), in the order of
/// `covariance_name` (CX_X to CZ_DOT_Z_DOT). DEBUG contract `formats::ccsds::covariance_lower_triangle`:
/// the matrix size in; the entry count, the first and last (row, column) and the number of
/// non-finite values out. Covariance values are never recorded.
pub(crate) fn covariance_lower_triangle(matrix: &[[f64; 6]; 6]) -> [(usize, usize, f64); 21] {
    let entries =
        COVARIANCE_FIELDS.map(|(_, row, column)| (row, column, matrix.get(row).and_then(|values| values.get(column)).copied().unwrap_or(f64::NAN)));
    stkcraft_trace::function_result("formats::ccsds::covariance_lower_triangle", || {
        json!({
            "input": {"rows": matrix.len()},
            "output": {
                "entries": entries.len(),
                "first": entries.first().map(|(row, column, _)| [*row, *column]),
                "last": entries.last().map(|(row, column, _)| [*row, *column]),
                "non_finite": entries.iter().filter(|(_, _, value)| !value.is_finite()).count(),
            },
        })
    });
    entries
}

// OEM and OPM share one finite Cartesian component domain. A nonzero
// significand that parses as zero cannot be treated as a measured zero.
pub(crate) fn orbital_number(text: &str) -> Result<f64, &'static str> {
    let result = (|| {
        let value = text.parse::<f64>().map_err(|_| "expected a number")?;
        if !value.is_finite() || value.abs() > MAX_VALUE {
            return Err("non-finite or out of range");
        }
        let mantissa = text.split_once(['e', 'E']).map_or(text, |(m, _)| m);
        if value == 0. && mantissa.bytes().any(|digit| matches!(digit, b'1'..=b'9')) {
            return Err("component underflow");
        }
        Ok(value)
    })();
    stkcraft_trace::function_result("formats::ccsds::orbital_number", || {
        json!({
            "input":{"bytes":text.len(),"source":"CCSDS ODM"},"output":{"finite":result.is_ok()},"error":result.as_ref().err()
        })
    });
    result
}

/// One OEM ephemeris data line: an epoch and six numbers, or nine with accelerations. At most
/// eleven fields are collected, so an overlong line cannot force a large allocation.
/// DEBUG records only the line number, component count, units and error class.
fn parse_oem_state_line(line_number: usize, line: &str) -> Result<(StateVector, Option<[f64; 3]>), FormatError> {
    let fields: Vec<&str> = line.split_whitespace().take(11).collect();
    let result = (|| {
        if fields.len() != 7 && fields.len() != 10 {
            return Err(FormatError::Parse { line: line_number, message: "ephemeris line needs an epoch and six or nine numbers".to_string() });
        }
        let epoch = fields.first().copied().ok_or_else(|| FormatError::Parse { line: line_number, message: "missing epoch".to_string() })?;
        let epoch = epoch_value(line_number, epoch.to_string())?;
        let mut numbers = [0.0_f64; 9];
        for (slot, value) in numbers.iter_mut().zip(fields.iter().skip(1)) {
            *slot =
                orbital_number(value).map_err(|message| FormatError::BadValue { line: line_number, key: "STATE".into(), message: message.into() })?;
        }
        let [x, y, z, vx, vy, vz, ax, ay, az] = numbers;
        let acceleration = if fields.len() == 10 { Some([ax, ay, az]) } else { None };
        Ok((StateVector { epoch, position: [x, y, z], velocity: [vx, vy, vz] }, acceleration))
    })();
    stkcraft_trace::function_result("formats::ccsds::parse_oem_state_line", || {
        json!({
            "input":{"line":line_number,"fields":fields.len(),"units":["km","km/s","km/s**2"]},
            "output":{"parsed":result.is_ok(),"acceleration":result.as_ref().ok().map(|s|s.1.is_some())},
            "error_class":result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

pub fn parse_opm(text: &str) -> Result<Opm, FormatError> {
    let result: Result<Opm, FormatError> = (|| {
        ensure_size(text)?;
        let mut seen = HashSet::new();
        let mut first_key = true;
        let mut version = None;
        let mut creation_date = None;
        let mut originator = None;
        let mut object_name = None;
        let mut object_id = None;
        let mut center_name = None;
        let mut ref_frame = None;
        let mut time_system = None;
        let mut epoch = None;
        let mut numbers = opm::Numbers::default();
        let mut covariance_frame = None;
        let mut extra = Vec::new();
        let mut last_line = 1;
        for (index, raw) in text.lines().enumerate() {
            let line_number = index + 1;
            check_line_count(line_number)?;
            last_line = line_number;
            let line = raw.trim();
            if line.is_empty() || line.starts_with("COMMENT") {
                continue;
            }
            let (key, value) = split_entry(line_number, line)?;
            if key == "COMMENT" {
                continue;
            }
            if first_key {
                if key != "CCSDS_OPM_VERS" {
                    return Err(FormatError::Parse { line: line_number, message: "expected CCSDS_OPM_VERS header".to_string() });
                }
                first_key = false;
            }
            let key = opm::canonical(&key);
            check_duplicate(&mut seen, key, line_number)?;
            match key {
                "CCSDS_OPM_VERS" => version = Some(text_value(line_number, "CCSDS_OPM_VERS", value)?),
                "CREATION_DATE" => creation_date = Some(text_value(line_number, "CREATION_DATE", value)?),
                "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
                "OBJECT_NAME" => object_name = Some(text_value(line_number, "OBJECT_NAME", value)?),
                "OBJECT_ID" => object_id = Some(text_value(line_number, "OBJECT_ID", value)?),
                "CENTER_NAME" => center_name = Some(text_value(line_number, "CENTER_NAME", value)?),
                "REF_FRAME" => ref_frame = Some(text_value(line_number, "REF_FRAME", value)?),
                "TIME_SYSTEM" => time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
                "EPOCH" => epoch = Some(epoch_value(line_number, value)?),
                "COV_REF_FRAME" => covariance_frame = Some(text_value(line_number, key, value)?),
                other => {
                    let (text, units) = match value.split_once('[') {
                        Some((v, u)) => (v.trim_end(), Some(u.strip_suffix(']').unwrap_or(""))),
                        None => (value.as_str(), None),
                    };
                    let recognized = numbers.record(other, text, units).map_err(|message| FormatError::BadValue {
                        line: line_number,
                        key: other.into(),
                        message: message.into(),
                    })?;
                    if !recognized {
                        extra.push(ExtraField { key: other.into(), value });
                    }
                }
            }
        }
        if first_key {
            return Err(FormatError::MissingKey { line: last_line, key: "CCSDS_OPM_VERS" });
        }
        let covariance =
            numbers.covariance(covariance_frame.is_some()).map_err(|message| FormatError::Parse { line: last_line, message: message.into() })?;
        if let Some(value) = covariance_frame {
            extra.insert(0, ExtraField { key: "COV_REF_FRAME".into(), value });
        }
        Ok(Opm {
            version: required_text(version, last_line, "CCSDS_OPM_VERS")?,
            creation_date: required_text(creation_date, last_line, "CREATION_DATE")?,
            originator: required_text(originator, last_line, "ORIGINATOR")?,
            object_name: required_text(object_name, last_line, "OBJECT_NAME")?,
            object_id,
            center_name: required_text(center_name, last_line, "CENTER_NAME")?,
            ref_frame: required_text(ref_frame, last_line, "REF_FRAME")?,
            time_system: required_text(time_system, last_line, "TIME_SYSTEM")?,
            state: numbers.state(required_text(epoch, last_line, "EPOCH")?).map_err(|key| FormatError::MissingKey { line: last_line, key })?,
            covariance,
            extra,
        })
    })();
    stkcraft_trace::function_result("formats::ccsds::parse_opm", || {
        stkcraft_trace::json!({
            "input":{"bytes":text.len(),"source":"CCSDS ODM OPM","units":["km","km/s"]},
            "output":{"covariance":result.as_ref().ok().map(|opm| opm.covariance.is_some())},"error_class":result.as_ref().err().map(FormatError::class)
        })
    });
    result
}

/// Write a KVN OPM. Traced as `formats::ccsds::write_opm`: whether a covariance is written, the
/// extra-field count and the output bytes; never text or names.
pub fn write_opm(opm: &Opm) -> String {
    let mut out = String::new();
    push_field(&mut out, "CCSDS_OPM_VERS", &opm.version);
    push_field(&mut out, "CREATION_DATE", &opm.creation_date);
    push_field(&mut out, "ORIGINATOR", &opm.originator);
    push_field(&mut out, "OBJECT_NAME", &opm.object_name);
    if let Some(object_id) = &opm.object_id {
        push_field(&mut out, "OBJECT_ID", object_id);
    }
    push_field(&mut out, "CENTER_NAME", &opm.center_name);
    push_field(&mut out, "REF_FRAME", &opm.ref_frame);
    for field in opm.extra.iter().filter(|e| e.key == "REF_FRAME_EPOCH") {
        push_field(&mut out, &field.key, &field.value);
    }
    push_field(&mut out, "TIME_SYSTEM", &opm.time_system);
    push_field(&mut out, "EPOCH", &opm.state.epoch);
    for (key, value) in opm::COMPONENTS.into_iter().zip(opm.state.position.into_iter().chain(opm.state.velocity)) {
        push_field(&mut out, key, &format_number(value));
    }
    for frame in opm.extra.iter().filter(|field| field.key == "COV_REF_FRAME") {
        push_field(&mut out, &frame.key, &frame.value);
    }
    if let Some(covariance) = &opm.covariance {
        for (row, column, value) in covariance_lower_triangle(&covariance.matrix) {
            push_field(&mut out, covariance_name(row, column), &format_number(value));
        }
    }
    for field in opm.extra.iter().filter(|field| !matches!(field.key.as_str(), "COV_REF_FRAME" | "REF_FRAME_EPOCH")) {
        push_field(&mut out, &field.key, &field.value);
    }
    stkcraft_trace::function_result("formats::ccsds::write_opm", || {
        json!({
            "input": {"covariance": opm.covariance.is_some(), "extra_fields": opm.extra.len()},
            "output": {"bytes": out.len()},
            "error_class": Option::<&str>::None,
        })
    });
    out
}

pub fn parse_omm(text: &str) -> Result<Omm, FormatError> {
    ensure_size(text)?;
    let mut seen = HashSet::new();
    let mut first_key = true;
    let mut version = None;
    let mut creation_date = None;
    let mut originator = None;
    let mut object_name = None;
    let mut object_id = None;
    let mut center_name = None;
    let mut ref_frame = None;
    let mut time_system = None;
    let mut epoch = None;
    let mut semi_major_axis = None;
    let mut eccentricity = None;
    let mut inclination = None;
    let mut raan = None;
    let mut arg_pericenter = None;
    let mut mean_anomaly = None;
    let mut gm = None;
    let mut mean_motion = None;
    let mut extra = Vec::new();
    let mut last_line = 1;
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        check_line_count(line_number)?;
        last_line = line_number;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("COMMENT") {
            continue;
        }
        let (key, value) = split_entry(line_number, line)?;
        if key == "COMMENT" {
            continue;
        }
        if first_key {
            if key != "CCSDS_OMM_VERS" {
                return Err(FormatError::Parse { line: line_number, message: "expected CCSDS_OMM_VERS header".to_string() });
            }
            first_key = false;
        }
        check_duplicate(&mut seen, &key, line_number)?;
        match key.as_str() {
            "CCSDS_OMM_VERS" => version = Some(text_value(line_number, "CCSDS_OMM_VERS", value)?),
            "CREATION_DATE" => creation_date = Some(text_value(line_number, "CREATION_DATE", value)?),
            "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
            "OBJECT_NAME" => object_name = Some(text_value(line_number, "OBJECT_NAME", value)?),
            "OBJECT_ID" => object_id = Some(text_value(line_number, "OBJECT_ID", value)?),
            "CENTER_NAME" => center_name = Some(text_value(line_number, "CENTER_NAME", value)?),
            "REF_FRAME" => ref_frame = Some(text_value(line_number, "REF_FRAME", value)?),
            "TIME_SYSTEM" => time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
            "EPOCH" => epoch = Some(epoch_value(line_number, value)?),
            "SEMI_MAJOR_AXIS" => semi_major_axis = Some(number_value(line_number, "SEMI_MAJOR_AXIS", &value)?),
            "ECCENTRICITY" => eccentricity = Some(number_value(line_number, "ECCENTRICITY", &value)?),
            "INCLINATION" => inclination = Some(number_value(line_number, "INCLINATION", &value)?),
            "RA_OF_ASC_NODE" => raan = Some(number_value(line_number, "RA_OF_ASC_NODE", &value)?),
            "ARG_OF_PERICENTER" => arg_pericenter = Some(number_value(line_number, "ARG_OF_PERICENTER", &value)?),
            "MEAN_ANOMALY" => mean_anomaly = Some(number_value(line_number, "MEAN_ANOMALY", &value)?),
            "GM" => gm = Some(number_value(line_number, "GM", &value)?),
            "MEAN_MOTION" => mean_motion = Some(number_value(line_number, "MEAN_MOTION", &value)?),
            other => extra.push(ExtraField { key: other.to_string(), value }),
        }
    }
    if first_key {
        return Err(FormatError::MissingKey { line: last_line, key: "CCSDS_OMM_VERS" });
    }
    Ok(Omm {
        version: required_text(version, last_line, "CCSDS_OMM_VERS")?,
        creation_date: required_text(creation_date, last_line, "CREATION_DATE")?,
        originator: required_text(originator, last_line, "ORIGINATOR")?,
        object_name: required_text(object_name, last_line, "OBJECT_NAME")?,
        object_id,
        center_name: required_text(center_name, last_line, "CENTER_NAME")?,
        ref_frame: required_text(ref_frame, last_line, "REF_FRAME")?,
        time_system: required_text(time_system, last_line, "TIME_SYSTEM")?,
        epoch: required_text(epoch, last_line, "EPOCH")?,
        semi_major_axis_km: required_number(semi_major_axis, last_line, "SEMI_MAJOR_AXIS")?,
        eccentricity: required_number(eccentricity, last_line, "ECCENTRICITY")?,
        inclination_deg: required_number(inclination, last_line, "INCLINATION")?,
        raan_deg: required_number(raan, last_line, "RA_OF_ASC_NODE")?,
        arg_pericenter_deg: required_number(arg_pericenter, last_line, "ARG_OF_PERICENTER")?,
        mean_anomaly_deg: required_number(mean_anomaly, last_line, "MEAN_ANOMALY")?,
        gm_km3_s2: required_number(gm, last_line, "GM")?,
        mean_motion_rev_day: mean_motion,
        extra,
    })
}

pub fn write_omm(omm: &Omm) -> String {
    let mut out = String::new();
    push_field(&mut out, "CCSDS_OMM_VERS", &omm.version);
    push_field(&mut out, "CREATION_DATE", &omm.creation_date);
    push_field(&mut out, "ORIGINATOR", &omm.originator);
    push_field(&mut out, "OBJECT_NAME", &omm.object_name);
    if let Some(object_id) = &omm.object_id {
        push_field(&mut out, "OBJECT_ID", object_id);
    }
    push_field(&mut out, "CENTER_NAME", &omm.center_name);
    push_field(&mut out, "REF_FRAME", &omm.ref_frame);
    push_field(&mut out, "TIME_SYSTEM", &omm.time_system);
    push_field(&mut out, "EPOCH", &omm.epoch);
    push_field(&mut out, "SEMI_MAJOR_AXIS", &format_number(omm.semi_major_axis_km));
    push_field(&mut out, "ECCENTRICITY", &format_number(omm.eccentricity));
    push_field(&mut out, "INCLINATION", &format_number(omm.inclination_deg));
    push_field(&mut out, "RA_OF_ASC_NODE", &format_number(omm.raan_deg));
    push_field(&mut out, "ARG_OF_PERICENTER", &format_number(omm.arg_pericenter_deg));
    push_field(&mut out, "MEAN_ANOMALY", &format_number(omm.mean_anomaly_deg));
    push_field(&mut out, "GM", &format_number(omm.gm_km3_s2));
    if let Some(mean_motion) = omm.mean_motion_rev_day {
        push_field(&mut out, "MEAN_MOTION", &format_number(mean_motion));
    }
    push_extra(&mut out, &omm.extra);
    out
}

/// Parse a KVN OEM (syntax only; `crate::oem::oem_ephemeris` checks computability). Traced as
/// `formats::ccsds::parse_oem`: byte length, segment/state/acceleration counts, or the error class
/// and line. Object names and other text are never traced.
pub fn parse_oem(text: &str) -> Result<Oem, FormatError> {
    let result: Result<Oem, FormatError> = (|| {
        ensure_size(text)?;
        let mut seen = HashSet::new();
        let mut first_key = true;
        let mut version = None;
        let mut creation_date = None;
        let mut originator = None;
        let mut header_extra = Vec::new();
        let mut segments = Vec::new();
        let mut current: Option<OemSegmentBuilder> = None;
        let mut in_meta = false;
        let mut total_states = 0_usize;
        let mut last_line = 1;
        for (index, raw) in text.lines().enumerate() {
            let line_number = index + 1;
            check_line_count(line_number)?;
            last_line = line_number;
            let line = raw.trim();
            if line.is_empty() || line.split_whitespace().next().is_some_and(|key| key.eq_ignore_ascii_case("COMMENT")) {
                continue;
            }
            if line == "META_START" {
                if in_meta {
                    return Err(FormatError::Parse { line: line_number, message: "nested META_START".to_string() });
                }
                in_meta = true;
                current = Some(OemSegmentBuilder::default());
                continue;
            }
            if line == "META_STOP" {
                if !in_meta {
                    return Err(FormatError::Parse { line: line_number, message: "META_STOP without META_START".to_string() });
                }
                let builder =
                    current.take().ok_or_else(|| FormatError::Parse { line: line_number, message: "missing META_START state".to_string() })?;
                if builder.object_id.is_none() {
                    return Err(FormatError::MissingKey { line: line_number, key: "OBJECT_ID" });
                }
                segments.push(builder.finish(line_number)?);
                if segments.len() > MAX_OEM_SEGMENTS {
                    return Err(FormatError::Limit("OEM segment limit exceeded"));
                }
                in_meta = false;
                continue;
            }
            if in_meta {
                let (key, value) = split_entry(line_number, line)?;
                if key == "COMMENT" {
                    continue;
                }
                let segment =
                    current.as_mut().ok_or_else(|| FormatError::Parse { line: line_number, message: "metadata without META_START".to_string() })?;
                if !segment.seen.insert(key.clone()) {
                    return Err(FormatError::DuplicateKey { line: line_number, key });
                }
                if segment.seen.len() > MAX_FIELDS {
                    return Err(FormatError::Limit("too many KVN fields"));
                }
                match key.as_str() {
                    "OBJECT_NAME" => segment.object_name = Some(text_value(line_number, "OBJECT_NAME", value)?),
                    "OBJECT_ID" => segment.object_id = Some(text_value(line_number, "OBJECT_ID", value)?),
                    "CENTER_NAME" => segment.center_name = Some(text_value(line_number, "CENTER_NAME", value)?),
                    "REF_FRAME" => segment.ref_frame = Some(text_value(line_number, "REF_FRAME", value)?),
                    "TIME_SYSTEM" => segment.time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
                    "START_TIME" => segment.start_time = Some(text_value(line_number, "START_TIME", value)?),
                    "STOP_TIME" => segment.stop_time = Some(text_value(line_number, "STOP_TIME", value)?),
                    "INTERPOLATION" => segment.interpolation = Some(text_value(line_number, "INTERPOLATION", value)?),
                    "INTERPOLATION_DEGREE" => {
                        // Do not round a fractional literal into an integer through f64.
                        let degree = value.parse::<u32>().ok().filter(|d| *d <= 64).ok_or_else(|| FormatError::BadValue {
                            line: line_number,
                            key: "INTERPOLATION_DEGREE".to_string(),
                            message: "expected an integer in 0..=64".to_string(),
                        })?;
                        segment.interpolation_degree = Some(degree);
                    }
                    "USEABLE_START_TIME" => segment.useable_start_time = Some(text_value(line_number, "USEABLE_START_TIME", value)?),
                    "USEABLE_STOP_TIME" => segment.useable_stop_time = Some(text_value(line_number, "USEABLE_STOP_TIME", value)?),
                    other => segment.extra.push(ExtraField { key: other.to_string(), value }),
                }
                continue;
            }
            if line.contains('=') {
                let (key, value) = split_entry(line_number, line)?;
                if key == "COMMENT" {
                    continue;
                }
                if !segments.is_empty() {
                    return Err(FormatError::Parse { line: line_number, message: "header field after OEM data".to_string() });
                }
                if first_key {
                    if key != "CCSDS_OEM_VERS" {
                        return Err(FormatError::Parse { line: line_number, message: "expected CCSDS_OEM_VERS header".to_string() });
                    }
                    first_key = false;
                }
                check_duplicate(&mut seen, &key, line_number)?;
                match key.as_str() {
                    "CCSDS_OEM_VERS" => {
                        if !matches!(value.as_str(), "2.0" | "3.0") {
                            return Err(FormatError::Unsupported("OEM version"));
                        }
                        version = Some(value);
                    }
                    "CREATION_DATE" => {
                        crate::timecode::parse_ascii_time(&value, crate::timecode::TimeSystem::Utc).map_err(|_| FormatError::BadValue {
                            line: line_number,
                            key: "CREATION_DATE".to_string(),
                            message: "expected a valid UTC epoch".to_string(),
                        })?;
                        creation_date = Some(value);
                    }
                    "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
                    other => header_extra.push(ExtraField { key: other.to_string(), value }),
                }
                continue;
            }
            if line.eq_ignore_ascii_case("COVARIANCE_START") {
                return Err(FormatError::Unsupported("OEM covariance"));
            }
            if segments.is_empty() {
                return Err(FormatError::Parse { line: line_number, message: "state vector before any OEM segment".to_string() });
            }
            let (state, acceleration) = parse_oem_state_line(line_number, line)?;
            total_states += 1;
            if total_states > MAX_STATE_VECTORS {
                return Err(FormatError::Limit("OEM state vector limit exceeded"));
            }
            let segment = segments.last_mut().ok_or_else(|| FormatError::Parse { line: line_number, message: "missing OEM segment".to_string() })?;
            segment.states.push(state);
            segment.accelerations.push(acceleration);
        }
        if in_meta {
            return Err(FormatError::Parse { line: last_line, message: "META_STOP is missing".to_string() });
        }
        if first_key {
            return Err(FormatError::MissingKey { line: last_line, key: "CCSDS_OEM_VERS" });
        }
        if segments.is_empty() {
            return Err(FormatError::MissingKey { line: last_line, key: "OEM segment" });
        }
        if version.as_deref() == Some("2.0") && header_extra.iter().any(|f| matches!(f.key.as_str(), "MESSAGE_ID" | "CLASSIFICATION")) {
            return Err(FormatError::Unsupported("OEM 3.0 header in version 2.0"));
        }
        for segment in &segments {
            if segment.states.is_empty() {
                return Err(FormatError::Parse { line: last_line, message: "OEM segment has no state vectors".to_string() });
            }
            if segment.start_time.is_empty() || segment.stop_time.is_empty() {
                return Err(FormatError::Parse { line: last_line, message: "OEM segment is missing start/stop time".to_string() });
            }
        }
        Ok(Oem {
            version: required_text(version, last_line, "CCSDS_OEM_VERS")?,
            creation_date: required_text(creation_date, last_line, "CREATION_DATE")?,
            originator: required_text(originator, last_line, "ORIGINATOR")?,
            segments,
            extra: header_extra,
        })
    })();
    stkcraft_trace::function_result("formats::ccsds::parse_oem", || {
        let oem = result.as_ref().ok();
        json!({
            "input": {"bytes": text.len()},
            "output": {
                "segments": oem.map(|oem| oem.segments.len()),
                "states": oem.map(|oem| oem.segments.iter().map(|segment| segment.states.len()).sum::<usize>()),
                "accelerations": oem.map(|oem| oem
                    .segments
                    .iter()
                    .map(|segment| segment.accelerations.iter().filter(|value| value.is_some()).count())
                    .sum::<usize>()),
            },
            "error_class": result.as_ref().err().map(FormatError::class),
            "error_line": result.as_ref().err().and_then(FormatError::line),
        })
    });
    result
}

/// Write a KVN OEM, including USEABLE times and accelerations. Traced as
/// `formats::ccsds::write_oem`: segment/state/acceleration counts and output bytes, never text.
pub fn write_oem(oem: &Oem) -> String {
    let mut out = String::new();
    push_field(&mut out, "CCSDS_OEM_VERS", &oem.version);
    for f in oem.extra.iter().filter(|f| f.key == "CLASSIFICATION") {
        push_field(&mut out, &f.key, &f.value);
    }
    push_field(&mut out, "CREATION_DATE", &oem.creation_date);
    push_field(&mut out, "ORIGINATOR", &oem.originator);
    for f in oem.extra.iter().filter(|f| f.key != "CLASSIFICATION") {
        push_field(&mut out, &f.key, &f.value);
    }
    for segment in &oem.segments {
        out.push_str("META_START\n");
        push_field(&mut out, "OBJECT_NAME", &segment.object_name);
        if let Some(object_id) = &segment.object_id {
            push_field(&mut out, "OBJECT_ID", object_id);
        }
        push_field(&mut out, "CENTER_NAME", &segment.center_name);
        push_field(&mut out, "REF_FRAME", &segment.ref_frame);
        push_field(&mut out, "TIME_SYSTEM", &segment.time_system);
        push_field(&mut out, "START_TIME", &segment.start_time);

        if let Some(useable_start) = &segment.useable_start_time {
            push_field(&mut out, "USEABLE_START_TIME", useable_start);
        }
        if let Some(useable_stop) = &segment.useable_stop_time {
            push_field(&mut out, "USEABLE_STOP_TIME", useable_stop);
        }
        push_field(&mut out, "STOP_TIME", &segment.stop_time);
        if let Some(interpolation) = &segment.interpolation {
            push_field(&mut out, "INTERPOLATION", interpolation);
        }
        if let Some(degree) = segment.interpolation_degree {
            push_field(&mut out, "INTERPOLATION_DEGREE", &degree.to_string());
        }
        push_extra(&mut out, &segment.extra);
        out.push_str("META_STOP\n");
        for (index, state) in segment.states.iter().enumerate() {
            push_state_line(&mut out, state, segment.accelerations.get(index).copied().flatten());
        }
    }
    stkcraft_trace::function_result("formats::ccsds::write_oem", || {
        json!({
            "input": {
                "segments": oem.segments.len(),
                "states": oem.segments.iter().map(|segment| segment.states.len()).sum::<usize>(),
                "accelerations": oem
                    .segments
                    .iter()
                    .map(|segment| segment.accelerations.iter().filter(|value| value.is_some()).count())
                    .sum::<usize>(),
            },
            "output": {"bytes": out.len()},
            "error_class": Option::<&str>::None,
        })
    });
    out
}

fn push_field(out: &mut String, key: &str, value: &str) {
    out.push_str(key);
    out.push_str(" = ");
    out.push_str(value);
    out.push('\n');
}

fn push_extra(out: &mut String, extra: &[ExtraField]) {
    for field in extra {
        push_field(out, &field.key, &field.value);
    }
}

fn format_number(value: f64) -> String {
    if value == 0.0 { "0.0".to_string() } else { format!("{value}") }
}

fn push_state_line(out: &mut String, state: &StateVector, acceleration: Option<[f64; 3]>) {
    out.push_str(&state.epoch);
    for value in state.position.iter().chain(state.velocity.iter()).chain(acceleration.iter().flatten()) {
        out.push(' ');
        out.push_str(&format_number(*value));
    }
    out.push('\n');
}

#[cfg(test)]
mod ndm_tests {
    use super::*;

    const OPM: &str = "CCSDS_OPM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nOBJECT_NAME = SAT-A\nOBJECT_ID = 2026-001A\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nEPOCH = 2026-01-01T00:00:00Z\nX = 7000.0\nY = 10.0\nZ = 20.0\nVX = 0.1\nVY = 7.5\nVZ = 0.2\nSOLAR_RAD_AREA = 12.5\n";

    fn complete_opm() -> String {
        let lines: String = COVARIANCE_NAMES
            .iter()
            .enumerate()
            .map(|(i, key)| {
                let n = match i {
                    0 => 1.0,
                    1 => 0.1,
                    2 => 2.0,
                    _ => 0.0,
                };
                format!("{key} = {n}\n")
            })
            .collect();
        OPM.replace("SOLAR_RAD_AREA", &format!("{lines}SOLAR_RAD_AREA"))
    }

    const OMM: &str = "CCSDS_OMM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nOBJECT_NAME = SAT-A\nOBJECT_ID = 2026-001A\nCENTER_NAME = EARTH\nREF_FRAME = TEME\nTIME_SYSTEM = UTC\nEPOCH = 2026-01-01T00:00:00Z\nSEMI_MAJOR_AXIS = 7000.0\nECCENTRICITY = 0.001\nINCLINATION = 51.6\nRA_OF_ASC_NODE = 100.0\nARG_OF_PERICENTER = 90.0\nMEAN_ANOMALY = 270.0\nGM = 398600.4418\nMEAN_MOTION = 15.5\n";

    const OEM: &str = "CCSDS_OEM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nTEST_HEADER = kept\nMETA_START\nOBJECT_NAME = SAT-A\nOBJECT_ID = UNKNOWN\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nINTERPOLATION = LAGRANGE\nINTERPOLATION_DEGREE = 7\nTEST_SEGMENT = kept\nMETA_STOP\n2026-01-01T00:00:00Z 7000.0 0.0 0.0 0.0 7.5 0.0\n2026-01-01T00:01:00Z 7000.0 100.0 0.0 0.0 7.5 0.0\nMETA_START\nOBJECT_NAME = SAT-B\nOBJECT_ID = UNKNOWN\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:02:00Z\nMETA_STOP\n2026-01-01T00:00:00Z 8000.0 0.0 0.0 0.0 7.0 0.0\n";

    #[test]
    fn opm_round_trip_with_covariance_and_unknown_field() {
        let opm = parse_opm(&complete_opm()).unwrap();
        assert_eq!(opm.state.position, [7000.0, 10.0, 20.0]);
        assert_eq!(opm.state.velocity, [0.1, 7.5, 0.2]);
        let covariance = opm.covariance.as_ref().unwrap();
        assert_eq!(covariance.get(0, 0), 1.0);
        assert_eq!(covariance.get(1, 0), 0.1);
        assert_eq!(covariance.get(0, 1), 0.1);
        assert_eq!(covariance.get(1, 1), 2.0);
        assert_eq!(opm.extra.len(), 1);
        assert_eq!(opm.extra[0].key, "SOLAR_RAD_AREA");
        let text = write_opm(&opm);
        assert_eq!(text, write_opm(&opm));
        assert!(text.contains("SOLAR_RAD_AREA"));
        let again = parse_opm(&text).unwrap();
        assert_eq!(again, opm);
    }

    /// The 21 lower-triangle covariance keys in the order an OPM is written.
    const COVARIANCE_NAMES: [&str; 21] = [
        "CX_X",
        "CY_X",
        "CY_Y",
        "CZ_X",
        "CZ_Y",
        "CZ_Z",
        "CX_DOT_X",
        "CX_DOT_Y",
        "CX_DOT_Z",
        "CX_DOT_X_DOT",
        "CY_DOT_X",
        "CY_DOT_Y",
        "CY_DOT_Z",
        "CY_DOT_X_DOT",
        "CY_DOT_Y_DOT",
        "CZ_DOT_X",
        "CZ_DOT_Y",
        "CZ_DOT_Z",
        "CZ_DOT_X_DOT",
        "CZ_DOT_Y_DOT",
        "CZ_DOT_Z_DOT",
    ];

    #[test]
    fn safety_covariance_requires_every_lower_entry_and_consistent_axes() {
        let mut matrix = [[None; 6]; 6];
        for (i, name) in COVARIANCE_NAMES.iter().enumerate() {
            let (row, column) = covariance_key(name).unwrap();
            matrix[row][column] = Some(i as f64);
        }
        // Synthetic layout markers, including an explicitly supplied zero.
        assert_eq!(checked_covariance_entries(&matrix), Some(std::array::from_fn(|i| i as f64)));
        for name in COVARIANCE_NAMES {
            let (row, column) = covariance_key(name).unwrap();
            for invalid in [None, Some(f64::NAN), Some(f64::INFINITY), Some(MAX_VALUE * 2.)] {
                let mut incomplete = matrix;
                incomplete[row][column] = invalid;
                assert!(checked_covariance_entries(&incomplete).is_none());
            }
        }
        matrix[0][1] = Some(1.);
        assert!(checked_covariance_entries(&matrix).is_some());
        matrix[0][1] = Some(0.);
        assert!(checked_covariance_entries(&matrix).is_none());
        matrix[0][1] = None;
        matrix[2][2] = Some(-1.);
        assert!(checked_covariance_entries(&matrix).is_none());
        assert_eq!(covariance_key("private-name"), None);
        assert!(covariance_name(usize::MAX, 1).is_empty());
    }

    /// A full covariance (21 distinct values, the n-th key holding n + 0.5) is read, iterated in
    /// key order and written back in that order, so the KVN writer keeps every entry.
    #[test]
    fn opm_writes_the_full_covariance_lower_triangle_in_order() {
        let lines: String = COVARIANCE_NAMES.iter().enumerate().map(|(index, name)| format!("{name} = {}.5\n", index + 1)).collect();
        let text = OPM.replace("SOLAR_RAD_AREA", &format!("{lines}SOLAR_RAD_AREA"));
        let opm = parse_opm(&text).unwrap();
        let covariance = opm.covariance.as_ref().unwrap();
        let mut index = 0;
        for row in 0..6 {
            for column in 0..=row {
                index += 1;
                assert_eq!((covariance.get(row, column), covariance.get(column, row)), (index as f64 + 0.5, index as f64 + 0.5));
            }
        }
        let entries: Vec<(usize, usize, f64)> = covariance_lower_triangle(&covariance.matrix).to_vec();
        assert_eq!(entries.iter().map(|(row, column, _)| covariance_name(*row, *column)).collect::<Vec<_>>(), COVARIANCE_NAMES);
        assert_eq!(entries.iter().map(|(_, _, value)| *value).collect::<Vec<_>>(), (1..=21).map(|n| n as f64 + 0.5).collect::<Vec<_>>());
        let written = write_opm(&opm);
        let order: Vec<&str> =
            written.lines().filter_map(|line| line.split('=').next()).map(str::trim).filter(|key| COVARIANCE_NAMES.contains(key)).collect();
        assert_eq!(order, COVARIANCE_NAMES);
        assert_eq!(parse_opm(&written).unwrap(), opm);
    }

    #[test]
    fn opm_rejects_bad_values_with_line_numbers() {
        let bad_number = OPM.replace("X = 7000.0", "X = not-a-number");
        assert!(matches!(parse_opm(&bad_number), Err(FormatError::BadValue { line, .. }) if line == 10));
        let duplicate = format!("{OPM}X = 1.0\n");
        assert!(matches!(parse_opm(&duplicate), Err(FormatError::DuplicateKey { line, .. }) if line == OPM.lines().count()+1));
        let missing = OPM.replace("OBJECT_NAME = SAT-A\n", "");
        assert!(matches!(parse_opm(&missing), Err(FormatError::MissingKey { key: "OBJECT_NAME", .. })));
        assert!(matches!(parse_opm("CCSDS_OMM_VERS = 2.0\n"), Err(FormatError::Parse { line: 1, .. })));
        assert!(matches!(parse_opm(&"x".repeat(MAX_MESSAGE_BYTES + 1)), Err(FormatError::TooLarge)));
    }

    #[test]
    fn omm_round_trip_and_optional_mean_motion() {
        let omm = parse_omm(OMM).unwrap();
        assert_eq!(omm.object_name, "SAT-A");
        assert_eq!(omm.ref_frame, "TEME");
        assert_eq!(omm.semi_major_axis_km, 7000.0);
        assert_eq!(omm.eccentricity, 0.001);
        assert_eq!(omm.mean_motion_rev_day, Some(15.5));
        let text = write_omm(&omm);
        assert_eq!(text, write_omm(&omm));
        assert_eq!(parse_omm(&text).unwrap(), omm);

        let without_motion = OMM.replace("MEAN_MOTION = 15.5\n", "");
        let parsed = parse_omm(&without_motion).unwrap();
        assert!(parsed.mean_motion_rev_day.is_none());
        assert!(write_omm(&parsed).find("MEAN_MOTION").is_none());
        assert!(matches!(parse_omm(&OMM.replace("ECCENTRICITY = 0.001", "ECCENTRICITY = NaN")), Err(FormatError::BadValue { .. })));
    }

    #[test]
    fn oem_round_trip_with_segments_and_unknown_fields() {
        let oem = parse_oem(OEM).unwrap();
        assert_eq!(oem.segments.len(), 2);
        assert_eq!(oem.segments[0].states.len(), 2);
        assert_eq!(oem.segments[1].states.len(), 1);
        assert_eq!(oem.segments[0].interpolation_degree, Some(7));
        assert_eq!(oem.extra.len(), 1);
        assert_eq!(oem.segments[0].extra.len(), 1);
        let text = write_oem(&oem);
        assert_eq!(text, write_oem(&oem));
        let again = parse_oem(&text).unwrap();
        assert_eq!(again, oem);
    }

    #[test]
    fn oem_rejects_malformed_structure_and_bad_states() {
        let bad_state = OEM.replace("7000.0 0.0 0.0 0.0 7.5 0.0", "7000.0 0.0 0.0 0.0 7.5");
        assert!(matches!(parse_oem(&bad_state), Err(FormatError::Parse { .. })));
        let bad_epoch = OEM.replace("2026-01-01T00:00:00Z 7000.0", "not-an-epoch 7000.0");
        assert!(matches!(parse_oem(&bad_epoch), Err(FormatError::BadValue { .. })));
        let missing_stop = OEM.replace("META_STOP\n2026-01-01T00:00:00Z 7000.0 0.0 0.0 0.0 7.5 0.0\n", "");
        assert!(matches!(parse_oem(&missing_stop), Err(FormatError::Parse { .. })));
        let state_before_meta =
            "CCSDS_OEM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\n2026-01-01T00:00:00Z 1.0 2.0 3.0 4.0 5.0 6.0\n";
        assert!(matches!(parse_oem(state_before_meta), Err(FormatError::Parse { line: 4, .. })));
        let bad_degree = OEM.replace("INTERPOLATION_DEGREE = 7", "INTERPOLATION_DEGREE = 7.5");
        assert!(matches!(parse_oem(&bad_degree), Err(FormatError::BadValue { .. })));
    }

    #[test]
    fn oem_rejects_ambiguous_header_and_numeric_tokens() {
        for text in [
            OEM.replace("CCSDS_OEM_VERS = 2.0", "CCSDS_OEM_VERS = 4.0"),
            OEM.replace("CREATION_DATE = 2026-01-01", "CREATION_DATE = 2026-02-29"),
            OEM.replace("OBJECT_ID = UNKNOWN\n", ""),
            OEM.replace("DEGREE = 7", "DEGREE = 7.000000000000000001"),
            OEM.replace("7000.0", "1e-9999"),
            OEM.replace("TEST_HEADER = kept", "MESSAGE_ID = NEW"),
            format!("{OEM}COMMENTED invalid\n"),
        ] {
            assert!(parse_oem(&text).is_err());
        }
        let text = OEM.replace("CCSDS_OEM_VERS = 2.0", "CCSDS_OEM_VERS = 3.0\nCLASSIFICATION = PUBLIC").replace(
            "STOP_TIME = 2026-01-01T00:01:00Z",
            "USEABLE_START_TIME = 2026-01-01T00:00:00Z\nUSEABLE_STOP_TIME = 2026-01-01T00:01:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z",
        );
        let encoded = write_oem(&parse_oem(&text).unwrap());
        assert!(encoded.contains("CLASSIFICATION = PUBLIC\nCREATION_DATE"));
        assert!(encoded.contains("USEABLE_STOP_TIME = 2026-01-01T00:01:00Z\nSTOP_TIME"));
        assert_eq!(parse_oem(&encoded).unwrap(), parse_oem(&text).unwrap());
    }

    #[test]
    fn oem_segment_limit_is_enforced() {
        let mut text = "CCSDS_OEM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\n".to_string();
        for index in 0..=MAX_OEM_SEGMENTS {
            text.push_str(&format!(
                "META_START\nOBJECT_NAME = S{index}\nOBJECT_ID = UNKNOWN\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nMETA_STOP\n2026-01-01T00:00:00Z 7000.0 0.0 0.0 0.0 7.5 0.0\n"
            ));
        }
        assert!(matches!(parse_oem(&text), Err(FormatError::Limit(_))));
    }

    #[test]
    fn oem_keeps_useable_times_and_accelerations() {
        let text = OEM
            .replace(
                "STOP_TIME = 2026-01-01T00:01:00Z\nINTERPOLATION",
                "STOP_TIME = 2026-01-01T00:01:00Z\nUSEABLE_START_TIME = 2026-01-01T00:00:10Z\nUSEABLE_STOP_TIME = 2026-01-01T00:00:50Z\nINTERPOLATION",
            )
            .replace("2026-01-01T00:01:00Z 7000.0 100.0 0.0 0.0 7.5 0.0", "2026-01-01T00:01:00Z 7000.0 100.0 0.0 0.0 7.5 0.0 -0.008 0.0 0.0001");
        let oem = parse_oem(&text).unwrap();
        let first = &oem.segments[0];
        assert_eq!(first.useable_start_time.as_deref(), Some("2026-01-01T00:00:10Z"));
        assert_eq!(first.useable_stop_time.as_deref(), Some("2026-01-01T00:00:50Z"));
        assert_eq!(first.extra.len(), 1, "USEABLE times are fields, not extra keys");
        assert_eq!(first.accelerations, vec![None, Some([-0.008, 0.0, 0.0001])]);
        assert_eq!(oem.segments[1].accelerations, vec![None]);
        assert!(oem.segments[1].useable_start_time.is_none());
        let written = write_oem(&oem);
        assert!(written.contains("USEABLE_START_TIME = 2026-01-01T00:00:10Z\n"));
        assert!(written.contains(" -0.008 0.0 0.0001\n"));
        assert_eq!(parse_oem(&written).unwrap(), oem);
    }

    #[test]
    fn oem_refuses_other_line_shapes_and_covariance() {
        for extra in [" 1.0", " 1.0 2.0 3.0 4.0"] {
            let text = OEM.replace("7000.0 0.0 0.0 0.0 7.5 0.0", &format!("7000.0 0.0 0.0 0.0 7.5 0.0{extra}"));
            let error = parse_oem(&text).unwrap_err();
            assert!(matches!(error, FormatError::Parse { line: 17, .. }), "{error:?}");
            assert_eq!((error.class(), error.line()), ("parse", Some(17)));
        }
        let covariance = format!("{OEM}COVARIANCE_START\nEPOCH = 2026-01-01T00:00:00Z\nCOVARIANCE_STOP\n");
        let error = parse_oem(&covariance).unwrap_err();
        assert!(matches!(error, FormatError::Unsupported("OEM covariance")));
        assert_eq!((error.class(), error.line()), ("unsupported", None));
    }

    mod oem_traces {
        use super::*;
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

        fn traces(function: &str, run: impl FnOnce()) -> Vec<Value> {
            let sink = Arc::new(Capture::default());
            let guard = stkcraft_trace::install(sink.clone());
            run();
            drop(guard);
            sink.0.lock().unwrap().iter().filter(|record| record["function"] == function).cloned().collect()
        }

        #[test]
        fn safety_traces_include_outcomes_but_no_input_text_or_values() {
            for function in ["formats::ccsds::covariance_key", "formats::ccsds::covariance_name", "formats::ccsds::checked_covariance_entries"] {
                let records = traces(function, || {
                    let _ = covariance_key("CX_X");
                    let _ = covariance_key("sensitive-field");
                    let _ = covariance_name(0, 0);
                    let _ = covariance_name(0, 7);
                    let _ = checked_covariance_entries(&[[Some(9876.375); 6]; 6]);
                    let _ = checked_covariance_entries(&[[None; 6]; 6]);
                });
                assert_eq!(records.len(), 2);
                assert_eq!(records[0]["error"], false);
                assert_eq!(records[1]["error"], true);
                assert!(!format!("{records:?}").contains("9876.375"));
                assert!(!format!("{records:?}").contains("sensitive-field"));
            }
        }

        #[test]
        fn covariance_lower_triangle_traces_its_shape_but_never_values() {
            let mut matrix = [[0.25_f64; 6]; 6];
            matrix[3][1] = f64::NAN;
            let mut entries = Vec::new();
            let records = traces("formats::ccsds::covariance_lower_triangle", || entries = covariance_lower_triangle(&matrix).to_vec());
            assert_eq!(entries.len(), 21);
            assert_eq!((entries[0].0, entries[0].1, entries[20].0, entries[20].1), (0, 0, 5, 5));
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["input"]["rows"], 6);
            assert_eq!(records[0]["output"]["entries"], 21);
            assert_eq!(records[0]["output"]["first"], stkcraft_trace::json!([0, 0]));
            assert_eq!(records[0]["output"]["last"], stkcraft_trace::json!([5, 5]));
            assert_eq!(records[0]["output"]["non_finite"], 1);
            assert!(!records[0].to_string().contains("0.25"), "values are never traced");
        }

        #[test]
        fn opm_write_trace_records_counts_but_never_text() {
            let opm = parse_opm(&complete_opm()).unwrap();
            let mut text = String::new();
            let records = traces("formats::ccsds::write_opm", || text = write_opm(&opm));
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["input"]["covariance"], true);
            assert_eq!(records[0]["input"]["extra_fields"], 1);
            assert_eq!(records[0]["output"]["bytes"], text.len());
            assert!(!records[0].to_string().contains("SAT-A"));
        }

        #[test]
        fn oem_parse_and_write_trace_counts_but_never_text() {
            let mut parsed = None;
            let records = traces("formats::ccsds::parse_oem", || {
                parsed = Some(parse_oem(OEM).unwrap());
            });
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["input"]["bytes"], OEM.len());
            assert_eq!(records[0]["output"]["segments"], 2);
            assert_eq!(records[0]["output"]["states"], 3);
            assert_eq!(records[0]["output"]["accelerations"], 0);
            assert!(records[0]["error_class"].is_null());
            assert!(!records[0].to_string().contains("SAT-A"));
            let failed = traces("formats::ccsds::parse_oem", || {
                assert!(parse_oem(&OEM.replace("7000.0 0.0 0.0 0.0 7.5 0.0", "7000.0 0.0 0.0 0.0 7.5")).is_err());
            });
            assert_eq!(failed[0]["error_class"], "parse");
            assert_eq!(failed[0]["error_line"], 17);
            assert!(failed[0]["output"]["segments"].is_null());
            let parsed = parsed.unwrap();
            let written = traces("formats::ccsds::write_oem", || {
                write_oem(&parsed);
            });
            assert_eq!(written[0]["input"]["states"], 3);
            assert!(written[0]["output"]["bytes"].as_u64().unwrap() > 0);
            assert!(!written[0].to_string().contains("SAT-A"));
        }
    }

    #[test]
    fn kvn_blocks_still_round_trip() {
        let text = "BLOCK\nA = 1\nB = two\n";
        let block = parse_kvn(text).unwrap();
        assert_eq!(parse_kvn(&write_kvn(&block)).unwrap(), block);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AttitudeState {
    pub epoch: String,
    pub quaternion: [f64; 4],
    pub rates: Option<[f64; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AdmSegment {
    pub object_name: String,
    pub object_id: Option<String>,
    pub center_name: String,
    pub ref_frame_a: String,
    pub ref_frame_b: String,
    pub time_system: String,
    pub start_time: String,
    pub stop_time: String,
    pub interpolation: Option<String>,
    pub interpolation_degree: Option<u32>,
    pub states: Vec<AttitudeState>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Aem {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub segments: Vec<AdmSegment>,
    pub extra: Vec<ExtraField>,
}

pub type Acm = Aem;

#[derive(Clone, Debug, PartialEq)]
pub struct Apm {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub object_name: String,
    pub object_id: Option<String>,
    pub center_name: String,
    pub ref_frame_a: String,
    pub ref_frame_b: String,
    pub time_system: String,
    pub epoch: String,
    pub quaternion: [f64; 4],
    pub rates: Option<[f64; 4]>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TdmObservation {
    pub epoch: String,
    pub values: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TdmSegment {
    pub time_system: String,
    pub start_time: String,
    pub stop_time: String,
    pub participant_1: String,
    pub participant_2: Option<String>,
    pub mode: Option<String>,
    pub path: Option<String>,
    pub observations: Vec<TdmObservation>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tdm {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub segments: Vec<TdmSegment>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cdm {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub object1: String,
    pub object2: String,
    pub center_name: String,
    pub ref_frame: String,
    pub time_system: String,
    pub start_time: String,
    pub stop_time: String,
    pub miss_distance_km: f64,
    pub relative_speed_km_s: f64,
    pub collision_probability: f64,
    pub collision_probability_method: Option<String>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rdm {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub object_name: String,
    pub object_id: Option<String>,
    pub center_name: String,
    pub ref_frame: String,
    pub time_system: String,
    pub epoch: String,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub area_m2: Option<f64>,
    pub mass_kg: Option<f64>,
    pub extra: Vec<ExtraField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prm {
    pub version: String,
    pub creation_date: String,
    pub originator: String,
    pub object_name: String,
    pub object_id: Option<String>,
    pub center_name: String,
    pub ref_frame: String,
    pub time_system: String,
    pub start_time: String,
    pub stop_time: String,
    pub request_id: Option<String>,
    pub priority: Option<u32>,
    pub states: Vec<AttitudeState>,
    pub extra: Vec<ExtraField>,
}

fn parse_attitude_state(line_number: usize, line: &str) -> Result<AttitudeState, FormatError> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() != 5 && fields.len() != 9 {
        return Err(FormatError::Parse { line: line_number, message: "attitude line needs epoch + 4 quaternion values (or + 4 rates)".to_string() });
    }
    let epoch = fields.first().copied().ok_or_else(|| FormatError::Parse { line: line_number, message: "missing epoch".to_string() })?;
    let epoch = epoch_value(line_number, epoch.to_string())?;
    let mut quaternion = [0.0_f64; 4];
    let mut rates = [0.0_f64; 4];
    for (index, value) in fields.iter().skip(1).enumerate() {
        let number = number_value(line_number, "ATTITUDE", value)?;
        if index < 4 {
            quaternion[index] = number;
        } else {
            rates[index - 4] = number;
        }
    }
    Ok(AttitudeState { epoch, quaternion, rates: if fields.len() == 9 { Some(rates) } else { None } })
}

fn write_attitude_state(out: &mut String, state: &AttitudeState) {
    out.push_str(&state.epoch);
    for value in &state.quaternion {
        out.push(' ');
        out.push_str(&format_number(*value));
    }
    if let Some(rates) = &state.rates {
        for value in rates {
            out.push(' ');
            out.push_str(&format_number(*value));
        }
    }
    out.push('\n');
}

#[derive(Default)]
struct AdmSegmentBuilder {
    object_name: Option<String>,
    object_id: Option<String>,
    center_name: Option<String>,
    ref_frame_a: Option<String>,
    ref_frame_b: Option<String>,
    time_system: Option<String>,
    start_time: Option<String>,
    stop_time: Option<String>,
    interpolation: Option<String>,
    interpolation_degree: Option<u32>,
    states: Vec<AttitudeState>,
    extra: Vec<ExtraField>,
    seen: HashSet<String>,
}

impl AdmSegmentBuilder {
    fn finish(self, line: usize) -> Result<AdmSegment, FormatError> {
        Ok(AdmSegment {
            object_name: required_text(self.object_name, line, "OBJECT_NAME")?,
            object_id: self.object_id,
            center_name: required_text(self.center_name, line, "CENTER_NAME")?,
            ref_frame_a: required_text(self.ref_frame_a, line, "REF_FRAME_A")?,
            ref_frame_b: required_text(self.ref_frame_b, line, "REF_FRAME_B")?,
            time_system: required_text(self.time_system, line, "TIME_SYSTEM")?,
            start_time: required_text(self.start_time, line, "START_TIME")?,
            stop_time: required_text(self.stop_time, line, "STOP_TIME")?,
            interpolation: self.interpolation,
            interpolation_degree: self.interpolation_degree,
            states: self.states,
            extra: self.extra,
        })
    }
}

fn parse_interpolation_degree(line: usize, value: &str) -> Result<u32, FormatError> {
    let number = number_value(line, "INTERPOLATION_DEGREE", value)?;
    if number < 0.0 || number > 64.0 || number.fract() != 0.0 {
        return Err(FormatError::BadValue { line, key: "INTERPOLATION_DEGREE".to_string(), message: "expected an integer in 0..=64".to_string() });
    }
    Ok(number as u32)
}

type AdmParts = (String, String, String, Vec<AdmSegment>, Vec<ExtraField>);

fn parse_adm(text: &str, header_key: &'static str) -> Result<AdmParts, FormatError> {
    ensure_size(text)?;
    let mut seen = HashSet::new();
    let mut first_key = true;
    let mut version = None;
    let mut creation_date = None;
    let mut originator = None;
    let mut extra = Vec::new();
    let mut segments = Vec::new();
    let mut current: Option<AdmSegmentBuilder> = None;
    let mut in_meta = false;
    let mut total_states = 0_usize;
    let mut last_line = 1;
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        check_line_count(line_number)?;
        last_line = line_number;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("COMMENT") {
            continue;
        }
        if line == "META_START" {
            if in_meta {
                return Err(FormatError::Parse { line: line_number, message: "nested META_START".to_string() });
            }
            in_meta = true;
            current = Some(AdmSegmentBuilder::default());
            continue;
        }
        if line == "META_STOP" {
            if !in_meta {
                return Err(FormatError::Parse { line: line_number, message: "META_STOP without META_START".to_string() });
            }
            current
                .take()
                .ok_or_else(|| FormatError::Parse { line: line_number, message: "missing META_START".to_string() })?
                .finish(line_number)
                .map(|segment| segments.push(segment))?;
            if segments.len() > MAX_OEM_SEGMENTS {
                return Err(FormatError::Limit("ADM segment limit exceeded"));
            }
            in_meta = false;
            continue;
        }
        if in_meta {
            let (key, value) = split_entry(line_number, line)?;
            if key == "COMMENT" {
                continue;
            }
            let segment =
                current.as_mut().ok_or_else(|| FormatError::Parse { line: line_number, message: "metadata without META_START".to_string() })?;
            if !segment.seen.insert(key.clone()) {
                return Err(FormatError::DuplicateKey { line: line_number, key });
            }
            if segment.seen.len() > MAX_FIELDS {
                return Err(FormatError::Limit("too many KVN fields"));
            }
            match key.as_str() {
                "OBJECT_NAME" => segment.object_name = Some(text_value(line_number, "OBJECT_NAME", value)?),
                "OBJECT_ID" => segment.object_id = Some(text_value(line_number, "OBJECT_ID", value)?),
                "CENTER_NAME" => segment.center_name = Some(text_value(line_number, "CENTER_NAME", value)?),
                "REF_FRAME_A" => segment.ref_frame_a = Some(text_value(line_number, "REF_FRAME_A", value)?),
                "REF_FRAME_B" => segment.ref_frame_b = Some(text_value(line_number, "REF_FRAME_B", value)?),
                "TIME_SYSTEM" => segment.time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
                "START_TIME" => segment.start_time = Some(text_value(line_number, "START_TIME", value)?),
                "STOP_TIME" => segment.stop_time = Some(text_value(line_number, "STOP_TIME", value)?),
                "INTERPOLATION" => segment.interpolation = Some(text_value(line_number, "INTERPOLATION", value)?),
                "INTERPOLATION_DEGREE" => segment.interpolation_degree = Some(parse_interpolation_degree(line_number, &value)?),
                other => segment.extra.push(ExtraField { key: other.to_string(), value }),
            }
            continue;
        }
        if line.contains('=') {
            let (key, value) = split_entry(line_number, line)?;
            if key == "COMMENT" {
                continue;
            }
            if !segments.is_empty() {
                return Err(FormatError::Parse { line: line_number, message: "header field after ADM data".to_string() });
            }
            if first_key {
                if key != header_key {
                    return Err(FormatError::Parse { line: line_number, message: format!("expected {header_key} header") });
                }
                first_key = false;
            }
            check_duplicate(&mut seen, &key, line_number)?;
            match key.as_str() {
                "CCSDS_AEM_VERS" | "CCSDS_ACM_VERS" => version = Some(text_value(line_number, header_key, value)?),
                "CREATION_DATE" => creation_date = Some(text_value(line_number, "CREATION_DATE", value)?),
                "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
                other => extra.push(ExtraField { key: other.to_string(), value }),
            }
            continue;
        }
        if segments.is_empty() {
            return Err(FormatError::Parse { line: line_number, message: "attitude data before any segment".to_string() });
        }
        let state = parse_attitude_state(line_number, line)?;
        total_states += 1;
        if total_states > MAX_STATE_VECTORS {
            return Err(FormatError::Limit("ADM state limit exceeded"));
        }
        let segment = segments.last_mut().ok_or_else(|| FormatError::Parse { line: line_number, message: "missing ADM segment".to_string() })?;
        segment.states.push(state);
    }
    if in_meta {
        return Err(FormatError::Parse { line: last_line, message: "META_STOP is missing".to_string() });
    }
    if first_key {
        return Err(FormatError::MissingKey { line: last_line, key: header_key });
    }
    if segments.is_empty() {
        return Err(FormatError::MissingKey { line: last_line, key: "ADM segment" });
    }
    for segment in &segments {
        if segment.states.is_empty() {
            return Err(FormatError::Parse { line: last_line, message: "ADM segment has no attitude states".to_string() });
        }
    }
    Ok((
        required_text(version, last_line, header_key)?,
        required_text(creation_date, last_line, "CREATION_DATE")?,
        required_text(originator, last_line, "ORIGINATOR")?,
        segments,
        extra,
    ))
}

fn write_adm(header_key: &str, version: &str, creation_date: &str, originator: &str, segments: &[AdmSegment], extra: &[ExtraField]) -> String {
    let mut out = String::new();
    push_field(&mut out, header_key, version);
    push_field(&mut out, "CREATION_DATE", creation_date);
    push_field(&mut out, "ORIGINATOR", originator);
    push_extra(&mut out, extra);
    for segment in segments {
        out.push_str("META_START\n");
        push_field(&mut out, "OBJECT_NAME", &segment.object_name);
        if let Some(object_id) = &segment.object_id {
            push_field(&mut out, "OBJECT_ID", object_id);
        }
        push_field(&mut out, "CENTER_NAME", &segment.center_name);
        push_field(&mut out, "REF_FRAME_A", &segment.ref_frame_a);
        push_field(&mut out, "REF_FRAME_B", &segment.ref_frame_b);
        push_field(&mut out, "TIME_SYSTEM", &segment.time_system);
        push_field(&mut out, "START_TIME", &segment.start_time);
        push_field(&mut out, "STOP_TIME", &segment.stop_time);
        if let Some(interpolation) = &segment.interpolation {
            push_field(&mut out, "INTERPOLATION", interpolation);
        }
        if let Some(degree) = segment.interpolation_degree {
            push_field(&mut out, "INTERPOLATION_DEGREE", &degree.to_string());
        }
        push_extra(&mut out, &segment.extra);
        out.push_str("META_STOP\n");
        for state in &segment.states {
            write_attitude_state(&mut out, state);
        }
    }
    out
}

pub fn parse_aem(text: &str) -> Result<Aem, FormatError> {
    let (version, creation_date, originator, segments, extra) = parse_adm(text, "CCSDS_AEM_VERS")?;
    Ok(Aem { version, creation_date, originator, segments, extra })
}

pub fn write_aem(aem: &Aem) -> String {
    write_adm("CCSDS_AEM_VERS", &aem.version, &aem.creation_date, &aem.originator, &aem.segments, &aem.extra)
}

pub fn parse_acm(text: &str) -> Result<Acm, FormatError> {
    let (version, creation_date, originator, segments, extra) = parse_adm(text, "CCSDS_ACM_VERS")?;
    Ok(Acm { version, creation_date, originator, segments, extra })
}

pub fn write_acm(acm: &Acm) -> String {
    write_adm("CCSDS_ACM_VERS", &acm.version, &acm.creation_date, &acm.originator, &acm.segments, &acm.extra)
}

pub fn parse_apm(text: &str) -> Result<Apm, FormatError> {
    ensure_size(text)?;
    let mut seen = HashSet::new();
    let mut first_key = true;
    let mut version = None;
    let mut creation_date = None;
    let mut originator = None;
    let mut object_name = None;
    let mut object_id = None;
    let mut center_name = None;
    let mut ref_frame_a = None;
    let mut ref_frame_b = None;
    let mut time_system = None;
    let mut epoch = None;
    let mut q = [None; 4];
    let mut rates = [None; 4];
    let mut extra = Vec::new();
    let mut last_line = 1;
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        check_line_count(line_number)?;
        last_line = line_number;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("COMMENT") {
            continue;
        }
        let (key, value) = split_entry(line_number, line)?;
        if key == "COMMENT" {
            continue;
        }
        if first_key {
            if key != "CCSDS_APM_VERS" {
                return Err(FormatError::Parse { line: line_number, message: "expected CCSDS_APM_VERS header".to_string() });
            }
            first_key = false;
        }
        check_duplicate(&mut seen, &key, line_number)?;
        match key.as_str() {
            "CCSDS_APM_VERS" => version = Some(text_value(line_number, "CCSDS_APM_VERS", value)?),
            "CREATION_DATE" => creation_date = Some(text_value(line_number, "CREATION_DATE", value)?),
            "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
            "OBJECT_NAME" => object_name = Some(text_value(line_number, "OBJECT_NAME", value)?),
            "OBJECT_ID" => object_id = Some(text_value(line_number, "OBJECT_ID", value)?),
            "CENTER_NAME" => center_name = Some(text_value(line_number, "CENTER_NAME", value)?),
            "REF_FRAME_A" => ref_frame_a = Some(text_value(line_number, "REF_FRAME_A", value)?),
            "REF_FRAME_B" => ref_frame_b = Some(text_value(line_number, "REF_FRAME_B", value)?),
            "TIME_SYSTEM" => time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
            "EPOCH" => epoch = Some(epoch_value(line_number, value)?),
            "Q1" => q[0] = Some(number_value(line_number, "Q1", &value)?),
            "Q2" => q[1] = Some(number_value(line_number, "Q2", &value)?),
            "Q3" => q[2] = Some(number_value(line_number, "Q3", &value)?),
            "QC" => q[3] = Some(number_value(line_number, "QC", &value)?),
            "Q1_DOT" => rates[0] = Some(number_value(line_number, "Q1_DOT", &value)?),
            "Q2_DOT" => rates[1] = Some(number_value(line_number, "Q2_DOT", &value)?),
            "Q3_DOT" => rates[2] = Some(number_value(line_number, "Q3_DOT", &value)?),
            "QC_DOT" => rates[3] = Some(number_value(line_number, "QC_DOT", &value)?),
            other => extra.push(ExtraField { key: other.to_string(), value }),
        }
    }
    if first_key {
        return Err(FormatError::MissingKey { line: last_line, key: "CCSDS_APM_VERS" });
    }
    let quaternion = [
        required_number(q[0], last_line, "Q1")?,
        required_number(q[1], last_line, "Q2")?,
        required_number(q[2], last_line, "Q3")?,
        required_number(q[3], last_line, "QC")?,
    ];
    let any_rate = rates.iter().any(Option::is_some);
    let rate_values = if any_rate {
        Some([
            required_number(rates[0], last_line, "Q1_DOT")?,
            required_number(rates[1], last_line, "Q2_DOT")?,
            required_number(rates[2], last_line, "Q3_DOT")?,
            required_number(rates[3], last_line, "QC_DOT")?,
        ])
    } else {
        None
    };
    Ok(Apm {
        version: required_text(version, last_line, "CCSDS_APM_VERS")?,
        creation_date: required_text(creation_date, last_line, "CREATION_DATE")?,
        originator: required_text(originator, last_line, "ORIGINATOR")?,
        object_name: required_text(object_name, last_line, "OBJECT_NAME")?,
        object_id,
        center_name: required_text(center_name, last_line, "CENTER_NAME")?,
        ref_frame_a: required_text(ref_frame_a, last_line, "REF_FRAME_A")?,
        ref_frame_b: required_text(ref_frame_b, last_line, "REF_FRAME_B")?,
        time_system: required_text(time_system, last_line, "TIME_SYSTEM")?,
        epoch: required_text(epoch, last_line, "EPOCH")?,
        quaternion,
        rates: rate_values,
        extra,
    })
}

pub fn write_apm(apm: &Apm) -> String {
    let mut out = String::new();
    push_field(&mut out, "CCSDS_APM_VERS", &apm.version);
    push_field(&mut out, "CREATION_DATE", &apm.creation_date);
    push_field(&mut out, "ORIGINATOR", &apm.originator);
    push_field(&mut out, "OBJECT_NAME", &apm.object_name);
    if let Some(object_id) = &apm.object_id {
        push_field(&mut out, "OBJECT_ID", object_id);
    }
    push_field(&mut out, "CENTER_NAME", &apm.center_name);
    push_field(&mut out, "REF_FRAME_A", &apm.ref_frame_a);
    push_field(&mut out, "REF_FRAME_B", &apm.ref_frame_b);
    push_field(&mut out, "TIME_SYSTEM", &apm.time_system);
    push_field(&mut out, "EPOCH", &apm.epoch);
    for (index, value) in apm.quaternion.iter().enumerate() {
        let key = ["Q1", "Q2", "Q3", "QC"][index];
        push_field(&mut out, key, &format_number(*value));
    }
    if let Some(rates) = &apm.rates {
        for (index, value) in rates.iter().enumerate() {
            let key = ["Q1_DOT", "Q2_DOT", "Q3_DOT", "QC_DOT"][index];
            push_field(&mut out, key, &format_number(*value));
        }
    }
    push_extra(&mut out, &apm.extra);
    out
}

#[derive(Default)]
struct TdmSegmentBuilder {
    time_system: Option<String>,
    start_time: Option<String>,
    stop_time: Option<String>,
    participant_1: Option<String>,
    participant_2: Option<String>,
    mode: Option<String>,
    path: Option<String>,
    observations: Vec<TdmObservation>,
    extra: Vec<ExtraField>,
    seen: HashSet<String>,
}

impl TdmSegmentBuilder {
    fn finish(self, line: usize) -> Result<TdmSegment, FormatError> {
        Ok(TdmSegment {
            time_system: required_text(self.time_system, line, "TIME_SYSTEM")?,
            start_time: required_text(self.start_time, line, "START_TIME")?,
            stop_time: required_text(self.stop_time, line, "STOP_TIME")?,
            participant_1: required_text(self.participant_1, line, "PARTICIPANT_1")?,
            participant_2: self.participant_2,
            mode: self.mode,
            path: self.path,
            observations: self.observations,
            extra: self.extra,
        })
    }
}

pub fn parse_tdm(text: &str) -> Result<Tdm, FormatError> {
    ensure_size(text)?;
    let mut seen = HashSet::new();
    let mut first_key = true;
    let mut version = None;
    let mut creation_date = None;
    let mut originator = None;
    let mut extra = Vec::new();
    let mut segments = Vec::new();
    let mut current: Option<TdmSegmentBuilder> = None;
    let mut in_meta = false;
    let mut total_observations = 0_usize;
    let mut last_line = 1;
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        check_line_count(line_number)?;
        last_line = line_number;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("COMMENT") {
            continue;
        }
        if line == "META_START" {
            if in_meta {
                return Err(FormatError::Parse { line: line_number, message: "nested META_START".to_string() });
            }
            in_meta = true;
            current = Some(TdmSegmentBuilder::default());
            continue;
        }
        if line == "META_STOP" {
            if !in_meta {
                return Err(FormatError::Parse { line: line_number, message: "META_STOP without META_START".to_string() });
            }
            current
                .take()
                .ok_or_else(|| FormatError::Parse { line: line_number, message: "missing META_START".to_string() })?
                .finish(line_number)
                .map(|segment| segments.push(segment))?;
            if segments.len() > MAX_OEM_SEGMENTS {
                return Err(FormatError::Limit("TDM segment limit exceeded"));
            }
            in_meta = false;
            continue;
        }
        if in_meta {
            let (key, value) = split_entry(line_number, line)?;
            if key == "COMMENT" {
                continue;
            }
            let segment =
                current.as_mut().ok_or_else(|| FormatError::Parse { line: line_number, message: "metadata without META_START".to_string() })?;
            if !segment.seen.insert(key.clone()) {
                return Err(FormatError::DuplicateKey { line: line_number, key });
            }
            if segment.seen.len() > MAX_FIELDS {
                return Err(FormatError::Limit("too many KVN fields"));
            }
            match key.as_str() {
                "TIME_SYSTEM" => segment.time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
                "START_TIME" => segment.start_time = Some(text_value(line_number, "START_TIME", value)?),
                "STOP_TIME" => segment.stop_time = Some(text_value(line_number, "STOP_TIME", value)?),
                "PARTICIPANT_1" => segment.participant_1 = Some(text_value(line_number, "PARTICIPANT_1", value)?),
                "PARTICIPANT_2" => segment.participant_2 = Some(text_value(line_number, "PARTICIPANT_2", value)?),
                "MODE" => segment.mode = Some(text_value(line_number, "MODE", value)?),
                "PATH" => segment.path = Some(text_value(line_number, "PATH", value)?),
                other => segment.extra.push(ExtraField { key: other.to_string(), value }),
            }
            continue;
        }
        if line.contains('=') {
            let (key, value) = split_entry(line_number, line)?;
            if key == "COMMENT" {
                continue;
            }
            if !segments.is_empty() {
                return Err(FormatError::Parse { line: line_number, message: "header field after TDM data".to_string() });
            }
            if first_key {
                if key != "CCSDS_TDM_VERS" {
                    return Err(FormatError::Parse { line: line_number, message: "expected CCSDS_TDM_VERS header".to_string() });
                }
                first_key = false;
            }
            check_duplicate(&mut seen, &key, line_number)?;
            match key.as_str() {
                "CCSDS_TDM_VERS" => version = Some(text_value(line_number, "CCSDS_TDM_VERS", value)?),
                "CREATION_DATE" => creation_date = Some(text_value(line_number, "CREATION_DATE", value)?),
                "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
                other => extra.push(ExtraField { key: other.to_string(), value }),
            }
            continue;
        }
        if segments.is_empty() {
            return Err(FormatError::Parse { line: line_number, message: "TDM observation before any segment".to_string() });
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 2 || fields.len() > 7 {
            return Err(FormatError::Parse { line: line_number, message: "TDM observation needs epoch and 1-4 values".to_string() });
        }
        let epoch = fields.first().copied().ok_or_else(|| FormatError::Parse { line: line_number, message: "missing epoch".to_string() })?;
        let epoch = epoch_value(line_number, epoch.to_string())?;
        let mut values = Vec::with_capacity(fields.len() - 1);
        for value in fields.iter().skip(1) {
            values.push(number_value(line_number, "OBSERVATION", value)?);
        }
        total_observations += 1;
        if total_observations > MAX_STATE_VECTORS {
            return Err(FormatError::Limit("TDM observation limit exceeded"));
        }
        let segment = segments.last_mut().ok_or_else(|| FormatError::Parse { line: line_number, message: "missing TDM segment".to_string() })?;
        segment.observations.push(TdmObservation { epoch, values });
    }
    if in_meta {
        return Err(FormatError::Parse { line: last_line, message: "META_STOP is missing".to_string() });
    }
    if first_key {
        return Err(FormatError::MissingKey { line: last_line, key: "CCSDS_TDM_VERS" });
    }
    if segments.is_empty() {
        return Err(FormatError::MissingKey { line: last_line, key: "TDM segment" });
    }
    for segment in &segments {
        if segment.observations.is_empty() {
            return Err(FormatError::Parse { line: last_line, message: "TDM segment has no observations".to_string() });
        }
    }
    Ok(Tdm {
        version: required_text(version, last_line, "CCSDS_TDM_VERS")?,
        creation_date: required_text(creation_date, last_line, "CREATION_DATE")?,
        originator: required_text(originator, last_line, "ORIGINATOR")?,
        segments,
        extra,
    })
}

pub fn write_tdm(tdm: &Tdm) -> String {
    let mut out = String::new();
    push_field(&mut out, "CCSDS_TDM_VERS", &tdm.version);
    push_field(&mut out, "CREATION_DATE", &tdm.creation_date);
    push_field(&mut out, "ORIGINATOR", &tdm.originator);
    push_extra(&mut out, &tdm.extra);
    for segment in &tdm.segments {
        out.push_str("META_START\n");
        push_field(&mut out, "TIME_SYSTEM", &segment.time_system);
        push_field(&mut out, "START_TIME", &segment.start_time);
        push_field(&mut out, "STOP_TIME", &segment.stop_time);
        push_field(&mut out, "PARTICIPANT_1", &segment.participant_1);
        if let Some(participant_2) = &segment.participant_2 {
            push_field(&mut out, "PARTICIPANT_2", participant_2);
        }
        if let Some(mode) = &segment.mode {
            push_field(&mut out, "MODE", mode);
        }
        if let Some(path) = &segment.path {
            push_field(&mut out, "PATH", path);
        }
        push_extra(&mut out, &segment.extra);
        out.push_str("META_STOP\n");
        for observation in &segment.observations {
            out.push_str(&observation.epoch);
            for value in &observation.values {
                out.push(' ');
                out.push_str(&format_number(*value));
            }
            out.push('\n');
        }
    }
    out
}

pub fn parse_cdm(text: &str) -> Result<Cdm, FormatError> {
    ensure_size(text)?;
    let mut seen = HashSet::new();
    let mut first_key = true;
    let mut version = None;
    let mut creation_date = None;
    let mut originator = None;
    let mut object1 = None;
    let mut object2 = None;
    let mut center_name = None;
    let mut ref_frame = None;
    let mut time_system = None;
    let mut start_time = None;
    let mut stop_time = None;
    let mut miss_distance = None;
    let mut relative_speed = None;
    let mut probability = None;
    let mut probability_method = None;
    let mut extra = Vec::new();
    let mut last_line = 1;
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        check_line_count(line_number)?;
        last_line = line_number;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("COMMENT") {
            continue;
        }
        let (key, value) = split_entry(line_number, line)?;
        if key == "COMMENT" {
            continue;
        }
        if first_key {
            if key != "CCSDS_CDM_VERS" {
                return Err(FormatError::Parse { line: line_number, message: "expected CCSDS_CDM_VERS header".to_string() });
            }
            first_key = false;
        }
        check_duplicate(&mut seen, &key, line_number)?;
        match key.as_str() {
            "CCSDS_CDM_VERS" => version = Some(text_value(line_number, "CCSDS_CDM_VERS", value)?),
            "CREATION_DATE" => creation_date = Some(text_value(line_number, "CREATION_DATE", value)?),
            "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
            "OBJECT1" => object1 = Some(text_value(line_number, "OBJECT1", value)?),
            "OBJECT2" => object2 = Some(text_value(line_number, "OBJECT2", value)?),
            "CENTER_NAME" => center_name = Some(text_value(line_number, "CENTER_NAME", value)?),
            "REF_FRAME" => ref_frame = Some(text_value(line_number, "REF_FRAME", value)?),
            "TIME_SYSTEM" => time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
            "START_TIME" => start_time = Some(text_value(line_number, "START_TIME", value)?),
            "STOP_TIME" => stop_time = Some(text_value(line_number, "STOP_TIME", value)?),
            "MISS_DISTANCE" => miss_distance = Some(number_value(line_number, "MISS_DISTANCE", &value)?),
            "RELATIVE_SPEED" => relative_speed = Some(number_value(line_number, "RELATIVE_SPEED", &value)?),
            "COLLISION_PROBABILITY" => probability = Some(number_value(line_number, "COLLISION_PROBABILITY", &value)?),
            "COLLISION_PROBABILITY_METHOD" => probability_method = Some(text_value(line_number, "COLLISION_PROBABILITY_METHOD", value)?),
            other => extra.push(ExtraField { key: other.to_string(), value }),
        }
    }
    if first_key {
        return Err(FormatError::MissingKey { line: last_line, key: "CCSDS_CDM_VERS" });
    }
    let miss_distance_km = required_number(miss_distance, last_line, "MISS_DISTANCE")?;
    let relative_speed_km_s = required_number(relative_speed, last_line, "RELATIVE_SPEED")?;
    let collision_probability = required_number(probability, last_line, "COLLISION_PROBABILITY")?;
    if miss_distance_km < 0.0 {
        return Err(FormatError::BadValue { line: last_line, key: "MISS_DISTANCE".to_string(), message: "must be non-negative".to_string() });
    }
    if relative_speed_km_s < 0.0 {
        return Err(FormatError::BadValue { line: last_line, key: "RELATIVE_SPEED".to_string(), message: "must be non-negative".to_string() });
    }
    if !(0.0..=1.0).contains(&collision_probability) {
        return Err(FormatError::BadValue {
            line: last_line,
            key: "COLLISION_PROBABILITY".to_string(),
            message: "must be within [0, 1]".to_string(),
        });
    }
    Ok(Cdm {
        version: required_text(version, last_line, "CCSDS_CDM_VERS")?,
        creation_date: required_text(creation_date, last_line, "CREATION_DATE")?,
        originator: required_text(originator, last_line, "ORIGINATOR")?,
        object1: required_text(object1, last_line, "OBJECT1")?,
        object2: required_text(object2, last_line, "OBJECT2")?,
        center_name: required_text(center_name, last_line, "CENTER_NAME")?,
        ref_frame: required_text(ref_frame, last_line, "REF_FRAME")?,
        time_system: required_text(time_system, last_line, "TIME_SYSTEM")?,
        start_time: required_text(start_time, last_line, "START_TIME")?,
        stop_time: required_text(stop_time, last_line, "STOP_TIME")?,
        miss_distance_km,
        relative_speed_km_s,
        collision_probability,
        collision_probability_method: probability_method,
        extra,
    })
}

pub fn write_cdm(cdm: &Cdm) -> String {
    let mut out = String::new();
    push_field(&mut out, "CCSDS_CDM_VERS", &cdm.version);
    push_field(&mut out, "CREATION_DATE", &cdm.creation_date);
    push_field(&mut out, "ORIGINATOR", &cdm.originator);
    push_field(&mut out, "OBJECT1", &cdm.object1);
    push_field(&mut out, "OBJECT2", &cdm.object2);
    push_field(&mut out, "CENTER_NAME", &cdm.center_name);
    push_field(&mut out, "REF_FRAME", &cdm.ref_frame);
    push_field(&mut out, "TIME_SYSTEM", &cdm.time_system);
    push_field(&mut out, "START_TIME", &cdm.start_time);
    push_field(&mut out, "STOP_TIME", &cdm.stop_time);
    push_field(&mut out, "MISS_DISTANCE", &format_number(cdm.miss_distance_km));
    push_field(&mut out, "RELATIVE_SPEED", &format_number(cdm.relative_speed_km_s));
    push_field(&mut out, "COLLISION_PROBABILITY", &format_number(cdm.collision_probability));
    if let Some(method) = &cdm.collision_probability_method {
        push_field(&mut out, "COLLISION_PROBABILITY_METHOD", method);
    }
    push_extra(&mut out, &cdm.extra);
    out
}

pub fn parse_rdm(text: &str) -> Result<Rdm, FormatError> {
    ensure_size(text)?;
    let mut seen = HashSet::new();
    let mut first_key = true;
    let mut version = None;
    let mut creation_date = None;
    let mut originator = None;
    let mut object_name = None;
    let mut object_id = None;
    let mut center_name = None;
    let mut ref_frame = None;
    let mut time_system = None;
    let mut epoch = None;
    let mut position = [None; 3];
    let mut velocity = [None; 3];
    let mut area = None;
    let mut mass = None;
    let mut extra = Vec::new();
    let mut last_line = 1;
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        check_line_count(line_number)?;
        last_line = line_number;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("COMMENT") {
            continue;
        }
        let (key, value) = split_entry(line_number, line)?;
        if key == "COMMENT" {
            continue;
        }
        if first_key {
            if key != "CCSDS_RDM_VERS" {
                return Err(FormatError::Parse { line: line_number, message: "expected CCSDS_RDM_VERS header".to_string() });
            }
            first_key = false;
        }
        check_duplicate(&mut seen, &key, line_number)?;
        match key.as_str() {
            "CCSDS_RDM_VERS" => version = Some(text_value(line_number, "CCSDS_RDM_VERS", value)?),
            "CREATION_DATE" => creation_date = Some(text_value(line_number, "CREATION_DATE", value)?),
            "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
            "OBJECT_NAME" => object_name = Some(text_value(line_number, "OBJECT_NAME", value)?),
            "OBJECT_ID" => object_id = Some(text_value(line_number, "OBJECT_ID", value)?),
            "CENTER_NAME" => center_name = Some(text_value(line_number, "CENTER_NAME", value)?),
            "REF_FRAME" => ref_frame = Some(text_value(line_number, "REF_FRAME", value)?),
            "TIME_SYSTEM" => time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
            "EPOCH" => epoch = Some(epoch_value(line_number, value)?),
            "X" => position[0] = Some(number_value(line_number, "X", &value)?),
            "Y" => position[1] = Some(number_value(line_number, "Y", &value)?),
            "Z" => position[2] = Some(number_value(line_number, "Z", &value)?),
            "VX" => velocity[0] = Some(number_value(line_number, "VX", &value)?),
            "VY" => velocity[1] = Some(number_value(line_number, "VY", &value)?),
            "VZ" => velocity[2] = Some(number_value(line_number, "VZ", &value)?),
            "AREA" => area = Some(number_value(line_number, "AREA", &value)?),
            "MASS" => mass = Some(number_value(line_number, "MASS", &value)?),
            other => extra.push(ExtraField { key: other.to_string(), value }),
        }
    }
    if first_key {
        return Err(FormatError::MissingKey { line: last_line, key: "CCSDS_RDM_VERS" });
    }
    if let Some(area) = area {
        if area < 0.0 {
            return Err(FormatError::BadValue { line: last_line, key: "AREA".to_string(), message: "must be non-negative".to_string() });
        }
    }
    if let Some(mass) = mass {
        if mass < 0.0 {
            return Err(FormatError::BadValue { line: last_line, key: "MASS".to_string(), message: "must be non-negative".to_string() });
        }
    }
    Ok(Rdm {
        version: required_text(version, last_line, "CCSDS_RDM_VERS")?,
        creation_date: required_text(creation_date, last_line, "CREATION_DATE")?,
        originator: required_text(originator, last_line, "ORIGINATOR")?,
        object_name: required_text(object_name, last_line, "OBJECT_NAME")?,
        object_id,
        center_name: required_text(center_name, last_line, "CENTER_NAME")?,
        ref_frame: required_text(ref_frame, last_line, "REF_FRAME")?,
        time_system: required_text(time_system, last_line, "TIME_SYSTEM")?,
        epoch: required_text(epoch, last_line, "EPOCH")?,
        position: [
            required_number(position[0], last_line, "X")?,
            required_number(position[1], last_line, "Y")?,
            required_number(position[2], last_line, "Z")?,
        ],
        velocity: [
            required_number(velocity[0], last_line, "VX")?,
            required_number(velocity[1], last_line, "VY")?,
            required_number(velocity[2], last_line, "VZ")?,
        ],
        area_m2: area,
        mass_kg: mass,
        extra,
    })
}

pub fn write_rdm(rdm: &Rdm) -> String {
    let mut out = String::new();
    push_field(&mut out, "CCSDS_RDM_VERS", &rdm.version);
    push_field(&mut out, "CREATION_DATE", &rdm.creation_date);
    push_field(&mut out, "ORIGINATOR", &rdm.originator);
    push_field(&mut out, "OBJECT_NAME", &rdm.object_name);
    if let Some(object_id) = &rdm.object_id {
        push_field(&mut out, "OBJECT_ID", object_id);
    }
    push_field(&mut out, "CENTER_NAME", &rdm.center_name);
    push_field(&mut out, "REF_FRAME", &rdm.ref_frame);
    push_field(&mut out, "TIME_SYSTEM", &rdm.time_system);
    push_field(&mut out, "EPOCH", &rdm.epoch);
    push_field(&mut out, "X", &format_number(rdm.position[0]));
    push_field(&mut out, "Y", &format_number(rdm.position[1]));
    push_field(&mut out, "Z", &format_number(rdm.position[2]));
    push_field(&mut out, "VX", &format_number(rdm.velocity[0]));
    push_field(&mut out, "VY", &format_number(rdm.velocity[1]));
    push_field(&mut out, "VZ", &format_number(rdm.velocity[2]));
    if let Some(area) = rdm.area_m2 {
        push_field(&mut out, "AREA", &format_number(area));
    }
    if let Some(mass) = rdm.mass_kg {
        push_field(&mut out, "MASS", &format_number(mass));
    }
    push_extra(&mut out, &rdm.extra);
    out
}

pub fn parse_prm(text: &str) -> Result<Prm, FormatError> {
    ensure_size(text)?;
    let mut seen = HashSet::new();
    let mut first_key = true;
    let mut version = None;
    let mut creation_date = None;
    let mut originator = None;
    let mut object_name = None;
    let mut object_id = None;
    let mut center_name = None;
    let mut ref_frame = None;
    let mut time_system = None;
    let mut start_time = None;
    let mut stop_time = None;
    let mut request_id = None;
    let mut priority = None;
    let mut states = Vec::new();
    let mut extra = Vec::new();
    let mut last_line = 1;
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        check_line_count(line_number)?;
        last_line = line_number;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("COMMENT") || line == "META_START" || line == "META_STOP" {
            continue;
        }
        if line.contains('=') {
            let (key, value) = split_entry(line_number, line)?;
            if key == "COMMENT" {
                continue;
            }
            if first_key {
                if key != "CCSDS_PRM_VERS" {
                    return Err(FormatError::Parse { line: line_number, message: "expected CCSDS_PRM_VERS header".to_string() });
                }
                first_key = false;
            }
            check_duplicate(&mut seen, &key, line_number)?;
            match key.as_str() {
                "CCSDS_PRM_VERS" => version = Some(text_value(line_number, "CCSDS_PRM_VERS", value)?),
                "CREATION_DATE" => creation_date = Some(text_value(line_number, "CREATION_DATE", value)?),
                "ORIGINATOR" => originator = Some(text_value(line_number, "ORIGINATOR", value)?),
                "OBJECT_NAME" => object_name = Some(text_value(line_number, "OBJECT_NAME", value)?),
                "OBJECT_ID" => object_id = Some(text_value(line_number, "OBJECT_ID", value)?),
                "CENTER_NAME" => center_name = Some(text_value(line_number, "CENTER_NAME", value)?),
                "REF_FRAME" => ref_frame = Some(text_value(line_number, "REF_FRAME", value)?),
                "TIME_SYSTEM" => time_system = Some(text_value(line_number, "TIME_SYSTEM", value)?),
                "START_TIME" => start_time = Some(text_value(line_number, "START_TIME", value)?),
                "STOP_TIME" => stop_time = Some(text_value(line_number, "STOP_TIME", value)?),
                "REQUEST_ID" => request_id = Some(text_value(line_number, "REQUEST_ID", value)?),
                "PRIORITY" => {
                    let number = number_value(line_number, "PRIORITY", &value)?;
                    if number < 0.0 || number > 255.0 || number.fract() != 0.0 {
                        return Err(FormatError::BadValue {
                            line: line_number,
                            key: "PRIORITY".to_string(),
                            message: "expected an integer in 0..=255".to_string(),
                        });
                    }
                    priority = Some(number as u32);
                }
                other => extra.push(ExtraField { key: other.to_string(), value }),
            }
            continue;
        }
        let state = parse_attitude_state(line_number, line)?;
        states.push(state);
        if states.len() > MAX_STATE_VECTORS {
            return Err(FormatError::Limit("PRM state limit exceeded"));
        }
    }
    if first_key {
        return Err(FormatError::MissingKey { line: last_line, key: "CCSDS_PRM_VERS" });
    }
    if states.is_empty() {
        return Err(FormatError::MissingKey { line: last_line, key: "PRM pointing state" });
    }
    Ok(Prm {
        version: required_text(version, last_line, "CCSDS_PRM_VERS")?,
        creation_date: required_text(creation_date, last_line, "CREATION_DATE")?,
        originator: required_text(originator, last_line, "ORIGINATOR")?,
        object_name: required_text(object_name, last_line, "OBJECT_NAME")?,
        object_id,
        center_name: required_text(center_name, last_line, "CENTER_NAME")?,
        ref_frame: required_text(ref_frame, last_line, "REF_FRAME")?,
        time_system: required_text(time_system, last_line, "TIME_SYSTEM")?,
        start_time: required_text(start_time, last_line, "START_TIME")?,
        stop_time: required_text(stop_time, last_line, "STOP_TIME")?,
        request_id,
        priority,
        states,
        extra,
    })
}

pub fn write_prm(prm: &Prm) -> String {
    let mut out = String::new();
    push_field(&mut out, "CCSDS_PRM_VERS", &prm.version);
    push_field(&mut out, "CREATION_DATE", &prm.creation_date);
    push_field(&mut out, "ORIGINATOR", &prm.originator);
    push_field(&mut out, "OBJECT_NAME", &prm.object_name);
    if let Some(object_id) = &prm.object_id {
        push_field(&mut out, "OBJECT_ID", object_id);
    }
    push_field(&mut out, "CENTER_NAME", &prm.center_name);
    push_field(&mut out, "REF_FRAME", &prm.ref_frame);
    push_field(&mut out, "TIME_SYSTEM", &prm.time_system);
    push_field(&mut out, "START_TIME", &prm.start_time);
    push_field(&mut out, "STOP_TIME", &prm.stop_time);
    if let Some(request_id) = &prm.request_id {
        push_field(&mut out, "REQUEST_ID", request_id);
    }
    if let Some(priority) = prm.priority {
        push_field(&mut out, "PRIORITY", &priority.to_string());
    }
    push_extra(&mut out, &prm.extra);
    for state in &prm.states {
        write_attitude_state(&mut out, state);
    }
    out
}

#[cfg(test)]
mod ndm_extra_tests {
    use super::*;

    const AEM: &str = "CCSDS_AEM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nTEST_HEADER = kept\nMETA_START\nOBJECT_NAME = SAT-A\nCENTER_NAME = EARTH\nREF_FRAME_A = ICRF\nREF_FRAME_B = SC_BODY\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nINTERPOLATION_DEGREE = 3\nTEST_SEGMENT = kept\nMETA_STOP\n2026-01-01T00:00:00Z 0.0 0.0 0.0 1.0 0.1 0.2 0.3 0.4\n2026-01-01T00:00:30Z 0.0 0.0 0.0 1.0\nMETA_START\nOBJECT_NAME = SAT-B\nCENTER_NAME = EARTH\nREF_FRAME_A = ICRF\nREF_FRAME_B = SC_BODY\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nMETA_STOP\n2026-01-01T00:00:00Z 0.0 0.0 0.0 1.0\n";

    const TDM: &str = "CCSDS_TDM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nTEST_HEADER = kept\nMETA_START\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nPARTICIPANT_1 = GS\nPARTICIPANT_2 = SAT-A\nMODE = SEQUENTIAL\nPATH = 1\nTEST_SEGMENT = kept\nMETA_STOP\n2026-01-01T00:00:00Z 1000.0\n2026-01-01T00:00:30Z 1001.0 0.5\nMETA_START\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nPARTICIPANT_1 = SAT-A\nMETA_STOP\n2026-01-01T00:00:00Z 7.5\n";

    const CDM: &str = "CCSDS_CDM_VERS = 1.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nOBJECT1 = SAT-A\nOBJECT2 = SAT-B\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nMISS_DISTANCE = 0.5\nRELATIVE_SPEED = 12.0\nCOLLISION_PROBABILITY = 0.001\nCOLLISION_PROBABILITY_METHOD = FOSTER-1992\nTEST_EXTRA = kept\n";

    const RDM: &str = "CCSDS_RDM_VERS = 1.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nOBJECT_NAME = SAT-A\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nEPOCH = 2026-01-01T00:00:00Z\nX = 7000.0\nY = 0.0\nZ = 0.0\nVX = 0.0\nVY = 7.5\nVZ = 0.0\nAREA = 12.0\nMASS = 1000.0\nTEST_EXTRA = kept\n";

    const PRM: &str = "CCSDS_PRM_VERS = 1.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nOBJECT_NAME = SAT-A\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nREQUEST_ID = REQ-1\nPRIORITY = 5\nTEST_EXTRA = kept\nMETA_START\nMETA_STOP\n2026-01-01T00:00:00Z 0.0 0.0 0.0 1.0\n";

    #[test]
    fn aem_and_acm_round_trip() {
        let aem = parse_aem(AEM).unwrap();
        assert_eq!(aem.segments.len(), 2);
        assert_eq!(aem.segments[0].states.len(), 2);
        assert_eq!(aem.segments[0].states[0].rates, Some([0.1, 0.2, 0.3, 0.4]));
        assert!(aem.segments[0].states[1].rates.is_none());
        assert_eq!(aem.extra.len(), 1);
        let text = write_aem(&aem);
        assert_eq!(text, write_aem(&aem));
        assert_eq!(parse_aem(&text).unwrap(), aem);

        let acm_text = AEM.replacen("CCSDS_AEM_VERS", "CCSDS_ACM_VERS", 1);
        let acm = parse_acm(&acm_text).unwrap();
        assert_eq!(acm.segments.len(), 2);
        assert_eq!(parse_acm(&write_acm(&acm)).unwrap(), acm);
    }

    #[test]
    fn apm_round_trip_and_partial_rates_are_rejected() {
        let text = "CCSDS_APM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\nOBJECT_NAME = SAT-A\nCENTER_NAME = EARTH\nREF_FRAME_A = ICRF\nREF_FRAME_B = SC_BODY\nTIME_SYSTEM = UTC\nEPOCH = 2026-01-01T00:00:00Z\nQ1 = 0.0\nQ2 = 0.0\nQ3 = 0.0\nQC = 1.0\nQ1_DOT = 0.1\nQ2_DOT = 0.2\nQ3_DOT = 0.3\nQC_DOT = 0.4\nEXTRA = kept\n";
        let apm = parse_apm(text).unwrap();
        assert_eq!(apm.quaternion, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(apm.rates, Some([0.1, 0.2, 0.3, 0.4]));
        assert_eq!(parse_apm(&write_apm(&apm)).unwrap(), apm);
        let partial = text.replace("QC_DOT = 0.4\n", "");
        assert!(matches!(parse_apm(&partial), Err(FormatError::MissingKey { key: "QC_DOT", .. })));
        let bad_header = text.replace("CCSDS_APM_VERS", "CCSDS_AEM_VERS");
        assert!(matches!(parse_apm(&bad_header), Err(FormatError::Parse { .. })));
    }

    #[test]
    fn tdm_round_trip_and_bad_observations_are_rejected() {
        let tdm = parse_tdm(TDM).unwrap();
        assert_eq!(tdm.segments.len(), 2);
        assert_eq!(tdm.segments[0].observations.len(), 2);
        assert_eq!(tdm.segments[0].observations[1].values, vec![1001.0, 0.5]);
        assert_eq!(parse_tdm(&write_tdm(&tdm)).unwrap(), tdm);
        let no_values = TDM.replace("2026-01-01T00:00:00Z 1000.0", "2026-01-01T00:00:00Z");
        assert!(matches!(parse_tdm(&no_values), Err(FormatError::Parse { .. })));
        let no_participant = TDM.replace("PARTICIPANT_1 = GS\n", "");
        assert!(matches!(parse_tdm(&no_participant), Err(FormatError::MissingKey { key: "PARTICIPANT_1", .. })));
    }

    #[test]
    fn cdm_round_trip_and_ranges() {
        let cdm = parse_cdm(CDM).unwrap();
        assert_eq!(cdm.miss_distance_km, 0.5);
        assert_eq!(cdm.collision_probability, 0.001);
        assert_eq!(parse_cdm(&write_cdm(&cdm)).unwrap(), cdm);
        let bad_probability = CDM.replace("COLLISION_PROBABILITY = 0.001", "COLLISION_PROBABILITY = 1.5");
        assert!(matches!(parse_cdm(&bad_probability), Err(FormatError::BadValue { .. })));
        let negative = CDM.replace("MISS_DISTANCE = 0.5", "MISS_DISTANCE = -1.0");
        assert!(matches!(parse_cdm(&negative), Err(FormatError::BadValue { .. })));
        let missing = CDM.replace("OBJECT2 = SAT-B\n", "");
        assert!(matches!(parse_cdm(&missing), Err(FormatError::MissingKey { key: "OBJECT2", .. })));
    }

    #[test]
    fn rdm_round_trip_and_ranges() {
        let rdm = parse_rdm(RDM).unwrap();
        assert_eq!(rdm.position, [7000.0, 0.0, 0.0]);
        assert_eq!(rdm.area_m2, Some(12.0));
        assert_eq!(parse_rdm(&write_rdm(&rdm)).unwrap(), rdm);
        let negative_mass = RDM.replace("MASS = 1000.0", "MASS = -1.0");
        assert!(matches!(parse_rdm(&negative_mass), Err(FormatError::BadValue { .. })));
        let missing_state = RDM.replace("X = 7000.0\n", "");
        assert!(matches!(parse_rdm(&missing_state), Err(FormatError::MissingKey { key: "X", .. })));
    }

    #[test]
    fn prm_round_trip_and_priority_validation() {
        let prm = parse_prm(PRM).unwrap();
        assert_eq!(prm.priority, Some(5));
        assert_eq!(prm.states.len(), 1);
        assert_eq!(parse_prm(&write_prm(&prm)).unwrap(), prm);
        let bad_priority = PRM.replace("PRIORITY = 5", "PRIORITY = 300");
        assert!(matches!(parse_prm(&bad_priority), Err(FormatError::BadValue { .. })));
        let no_state = PRM.replace("2026-01-01T00:00:00Z 0.0 0.0 0.0 1.0\n", "");
        assert!(matches!(parse_prm(&no_state), Err(FormatError::MissingKey { key: "PRM pointing state", .. })));
    }

    #[test]
    fn adm_and_tdm_segment_limits_are_enforced() {
        let mut adm = "CCSDS_AEM_VERS = 2.0\nCREATION_DATE = 2026-01-01T00:00:00Z\nORIGINATOR = TEST\n".to_string();
        for index in 0..=MAX_OEM_SEGMENTS {
            adm.push_str(&format!(
                "META_START\nOBJECT_NAME = S{index}\nCENTER_NAME = EARTH\nREF_FRAME_A = ICRF\nREF_FRAME_B = SC\nTIME_SYSTEM = UTC\nSTART_TIME = 2026-01-01T00:00:00Z\nSTOP_TIME = 2026-01-01T00:01:00Z\nMETA_STOP\n2026-01-01T00:00:00Z 0.0 0.0 0.0 1.0\n"
            ));
        }
        assert!(matches!(parse_aem(&adm), Err(FormatError::Limit(_))));
        let bad_segment = AEM.replace("REF_FRAME_B = SC_BODY\n", "");
        assert!(matches!(parse_aem(&bad_segment), Err(FormatError::MissingKey { key: "REF_FRAME_B", .. })));
    }
}
