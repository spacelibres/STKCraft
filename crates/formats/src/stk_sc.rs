//! Read-only STK .sc scenario directory import (M9 v1).
//!
//! The scanner treats the directory as hostile: symlinks are skipped, entries and bytes are
//! bounded, paths must stay under the root, and files are only ever read. Known text formats are
//! parsed tolerantly (KVN-style blocks, text key/value lines and TLE lines); anything else is
//! reported in ImportReport::unknown_items and never written back.
//!
//! Supported object files in v1: .sat, .fac, .tgt and .sen. The main file is the root-level .sc
//! whose stem matches the directory, or the first root-level .sc. Workbook files are recorded but
//! not imported. Fidelity A-D is documented on Fidelity.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, NaiveDateTime, Utc};
use thiserror::Error;

pub const MAX_ENTRIES: usize = 10_000;
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_DEPTH: usize = 4;
pub const MAX_UNKNOWN_ITEMS: usize = 2_000;
pub const MAX_PROPERTIES: usize = 5_000;
pub const MAX_LINE_BYTES: usize = 16 * 1024;
pub const MAX_TLE_BYTES: usize = 80;

#[derive(Debug, Error)]
pub enum StkScError {
    #[error("scenario path not found: {0}")]
    NotFound(String),
    #[error("not a scenario directory or .sc file: {0}")]
    NotDirectory(String),
    #[error("directory entry limit exceeded ({0})")]
    TooManyEntries(usize),
    #[error("path escapes the scenario root: {0}")]
    PathEscape(String),
    #[error("io error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid scenario path: {0}")]
    InvalidPath(String),
}

/// Import confidence for a scanned scenario.
///
/// A: complete main time block and every scanned object is importable, with no blocking unknown
/// items (a recorded Workbook alone does not block A).
/// B: main time block and at least half of the objects importable, but some items are unknown or
/// partial.
/// C: scenario timing is incomplete, or fewer than half of the objects are importable.
/// D: no main .sc file was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fidelity {
    A,
    B,
    C,
    D,
}

impl Fidelity {
    pub fn as_str(self) -> &'static str {
        let __trace = stkcraft_trace::begin("formats::stk_sc::as_str", || stkcraft_trace::json!({"kind":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"kind":value})
        });
        __result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportedKind {
    Satellite,
    Facility,
    Target,
    Sensor,
    Unknown,
}

impl ImportedKind {
    pub fn as_str(self) -> &'static str {
        let __trace = stkcraft_trace::begin("formats::stk_sc::as_str", || stkcraft_trace::json!({"kind":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::Satellite => "satellite",
            Self::Facility => "facility",
            Self::Target => "target",
            Self::Sensor => "sensor",
            Self::Unknown => "unknown",
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"kind":value})
        });
        __result
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedTime {
    pub raw: String,
    pub tai_seconds: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedScenario {
    pub name: String,
    pub main_file: String,
    pub version: Option<String>,
    pub epoch: Option<ImportedTime>,
    pub start: Option<ImportedTime>,
    pub stop: Option<ImportedTime>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GroundPosition {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub height_km: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SensorSpec {
    pub parent: String,
    pub half_angle_deg: f64,
    pub az_deg: f64,
    pub el_deg: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OrbitElements {
    pub semi_major_axis_km: Option<f64>,
    pub eccentricity: Option<f64>,
    pub inclination_deg: Option<f64>,
    pub raan_deg: Option<f64>,
    pub arg_perigee_deg: Option<f64>,
    pub mean_anomaly_deg: Option<f64>,
    pub epoch: Option<String>,
}

impl OrbitElements {
    fn is_empty(&self) -> bool {
        let __trace = stkcraft_trace::begin(
            "formats::stk_sc::is_empty",
            || stkcraft_trace::json!({"sma_km":self.semi_major_axis_km,"eccentricity":self.eccentricity,"inclination_deg":self.inclination_deg,"raan_deg":self.raan_deg,"arg_perigee_deg":self.arg_perigee_deg,"mean_anomaly_deg":self.mean_anomaly_deg}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.semi_major_axis_km.is_none()
                && self.eccentricity.is_none()
                && self.inclination_deg.is_none()
                && self.raan_deg.is_none()
                && self.arg_perigee_deg.is_none()
                && self.mean_anomaly_deg.is_none()
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"empty":value})
        });
        __result
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedObject {
    pub name: String,
    pub kind: ImportedKind,
    pub source: String,
    pub file_version: Option<String>,
    pub parent: Option<String>,
    pub properties: BTreeMap<String, String>,
    pub tle: Option<[String; 2]>,
    pub orbit: Option<OrbitElements>,
    pub ground: Option<GroundPosition>,
    pub sensor: Option<SensorSpec>,
    pub importable: bool,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnknownItem {
    pub path: String,
    pub kind: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportReport {
    pub root: String,
    pub main_file: Option<String>,
    pub scenario: Option<ImportedScenario>,
    pub objects: Vec<ImportedObject>,
    pub unknown_items: Vec<UnknownItem>,
    pub fidelity: Fidelity,
    pub entries_scanned: usize,
    pub bytes_read: u64,
}

#[derive(Default)]
struct RawFile {
    version: Option<String>,
    block: Option<String>,
    properties: Vec<(String, String)>,
    tle_lines: Vec<String>,
    issues: Vec<(usize, String)>,
}

#[derive(Clone)]
struct FileEntry {
    path: PathBuf,
    relative: PathBuf,
    extension: String,
    size: u64,
}

struct ScanState {
    root: PathBuf,
    files: Vec<FileEntry>,
    unknown: Vec<UnknownItem>,
    entries: usize,
    total_bytes: u64,
    truncated: bool,
}

impl ScanState {
    fn push_unknown(&mut self, path: &str, kind: &str, reason: impl Into<String>) {
        let __trace =
            stkcraft_trace::begin("formats::stk_sc::push_unknown", || stkcraft_trace::json!({"count":self.unknown.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if self.unknown.len() < MAX_UNKNOWN_ITEMS {
                self.unknown.push(UnknownItem { path: path.to_string(), kind: kind.to_string(), reason: reason.into() });
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"count":self.unknown.len()})
        });
        __result
    }
}

fn relative_text(path: &Path) -> String {
    let __trace = stkcraft_trace::begin("formats::stk_sc::relative_text", || stkcraft_trace::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| path.to_string_lossy().replace('\\', "/"))();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"path_redacted":true})
    });
    __result
}

fn check_relative(relative: &Path) -> bool {
    let __trace = stkcraft_trace::begin("formats::stk_sc::check_relative", || stkcraft_trace::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result =
        (|| !relative.components().any(|component| matches!(component, Component::ParentDir | Component::RootDir | Component::Prefix(_))))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"valid":value})
    });
    __result
}

fn collect_directory(state: &mut ScanState, directory: &Path, depth: usize) -> Result<(), StkScError> {
    let __trace = stkcraft_trace::begin(
        "formats::stk_sc::collect_directory",
        || stkcraft_trace::json!({"path_redacted":true,"depth":depth,"entries":state.entries,"files":state.files.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if state.truncated {
            return Ok(());
        }
        let mut entries: Vec<fs::DirEntry> = match fs::read_dir(directory) {
            Ok(entries) => entries.filter_map(Result::ok).collect(),
            Err(_) => {
                state.push_unknown(
                    &relative_text(directory.strip_prefix(&state.root).unwrap_or(directory)),
                    "unreadableDirectory",
                    "directory could not be read",
                );
                return Ok(());
            }
        };
        entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase());
        for entry in entries {
            state.entries += 1;
            if state.entries > MAX_ENTRIES {
                return Err(StkScError::TooManyEntries(MAX_ENTRIES));
            }
            let path = entry.path();
            let relative = match path.strip_prefix(&state.root) {
                Ok(relative) => relative.to_path_buf(),
                Err(_) => return Err(StkScError::PathEscape(path.display().to_string())),
            };
            if !check_relative(&relative) {
                return Err(StkScError::PathEscape(path.display().to_string()));
            }
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => {
                    state.push_unknown(&relative_text(&relative), "unreadableEntry", "metadata could not be read");
                    continue;
                }
            };
            if metadata.file_type().is_symlink() {
                state.push_unknown(&relative_text(&relative), "symlink", "symlinks are not followed");
                continue;
            }
            if metadata.is_dir() {
                if depth >= MAX_DEPTH {
                    state.push_unknown(&relative_text(&relative), "depthLimit", "directory nesting limit exceeded");
                    continue;
                }
                collect_directory(state, &path, depth + 1)?;
                continue;
            }
            if !metadata.is_file() {
                state.push_unknown(&relative_text(&relative), "specialFile", "not a regular file");
                continue;
            }
            let size = metadata.len();
            if size > MAX_FILE_BYTES {
                state.push_unknown(&relative_text(&relative), "tooLarge", format!("file exceeds {MAX_FILE_BYTES} bytes"));
                continue;
            }
            if state.total_bytes.saturating_add(size) > MAX_TOTAL_BYTES {
                state.push_unknown(&relative_text(&relative), "totalSizeLimit", format!("scenario exceeds {MAX_TOTAL_BYTES} bytes"));
                state.truncated = true;
                break;
            }
            state.total_bytes += size;
            let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or_default().to_ascii_lowercase();
            state.files.push(FileEntry { path, relative, extension, size });
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok","entries":state.entries,"files":state.files.len(),"unknown":state.unknown.len()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn read_text_file(entry: &FileEntry) -> Result<String, String> {
    let __trace = stkcraft_trace::begin("formats::stk_sc::read_text_file", || stkcraft_trace::json!({"path_redacted":true,"size":entry.size}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if entry.size > MAX_FILE_BYTES {
            return Err("file exceeds the size limit".to_string());
        }
        let bytes = fs::read(&entry.path).map_err(|_| "file could not be read".to_string())?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err("file exceeds the size limit".to_string());
        }
        let text = String::from_utf8(bytes).map_err(|_| "file is not valid UTF-8".to_string())?;
        Ok(text.strip_prefix('﻿').unwrap_or(&text).to_string())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
            Err(_) => stkcraft_trace::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn normalize_key(key: &str) -> String {
    let __trace = stkcraft_trace::begin("formats::stk_sc::normalize_key", || stkcraft_trace::json!({"key_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| key.chars().filter(|character| character.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect())();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"key_redacted":true})
    });
    __result
}

fn unquote(value: &str) -> String {
    let __trace = stkcraft_trace::begin("formats::stk_sc::unquote", || stkcraft_trace::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let trimmed = value.trim().trim_end_matches(',').trim();
        if trimmed.len() >= 2 {
            let first = trimmed.chars().next();
            let last = trimmed.chars().last();
            if matches!((first, last), (Some('"'), Some('"')) | (Some('\''), Some('\''))) {
                return trimmed[1..trimmed.len() - 1].to_string();
            }
        }
        trimmed.to_string()
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"content_redacted":true})
    });
    __result
}

fn parse_raw_file(text: &str) -> RawFile {
    let __trace = stkcraft_trace::begin("formats::stk_sc::parse_raw_file", || stkcraft_trace::json!({"bytes":text.len(),"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut raw = RawFile::default();
        for (index, line) in text.lines().enumerate() {
            let line_number = index + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('*') || trimmed.starts_with("//") || trimmed.starts_with(';') {
                continue;
            }
            if trimmed.len() > MAX_LINE_BYTES {
                raw.issues.push((line_number, "line exceeds the length limit".to_string()));
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("stk.v.") {
                raw.version = Some(trimmed.to_string());
                continue;
            }
            if lower == "begin" || lower.starts_with("begin ") {
                raw.block = Some(trimmed[5..].trim().to_string());
                continue;
            }
            if lower == "end" || lower.starts_with("end ") {
                raw.block = None;
                continue;
            }
            let is_tle_line = (trimmed.starts_with("1 ") || trimmed.starts_with("2 ")) && trimmed.len() >= 60;
            if is_tle_line {
                if raw.tle_lines.len() < 2 && trimmed.len() <= MAX_TLE_BYTES {
                    raw.tle_lines.push(trimmed.to_string());
                }
                continue;
            }
            let (key, value) = if let Some((key, value)) = trimmed.split_once('=') {
                (key.trim(), value.trim())
            } else if let Some((key, value)) = trimmed.split_once(char::is_whitespace) {
                (key.trim(), value.trim())
            } else {
                (trimmed, "true")
            };
            let normalized = normalize_key(key);
            if normalized.is_empty() {
                raw.issues.push((line_number, "line has no usable key".to_string()));
                continue;
            }
            let value = unquote(value);
            let original_key = key.to_string();
            if matches!(normalized.as_str(), "tle1" | "tle2" | "line1" | "line2")
                && value.len() >= 60
                && value.len() <= MAX_TLE_BYTES
                && raw.tle_lines.len() < 2
            {
                raw.tle_lines.push(value.clone());
            }
            if raw.properties.len() >= MAX_PROPERTIES {
                raw.issues.push((line_number, "property limit exceeded".to_string()));
                break;
            }
            let _ = original_key;
            raw.properties.push((normalized, value));
        }
        raw
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"properties":value.properties.len(),"tle_lines":value.tle_lines.len(),"issues":value.issues.len()})
    });
    __result
}

fn parse_tai(raw: &str) -> Option<f64> {
    let __trace = stkcraft_trace::begin("formats::stk_sc::parse_tai", || stkcraft_trace::json!({"input_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let trimmed = raw.trim().trim_matches('"').trim_matches('\'').trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Ok(parsed) = DateTime::parse_from_rfc3339(trimmed) {
            return stkcraft_time::tai_from_utc(parsed.with_timezone(&Utc)).ok().map(|time| time.0);
        }
        let cleaned = trimmed.trim_end_matches('Z').trim();
        for format in [
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%d %H:%M:%S%.f",
            "%d %b %Y %H:%M:%S%.f",
            "%d %B %Y %H:%M:%S%.f",
            "%d-%b-%Y %H:%M:%S%.f",
            "%Y/%m/%d %H:%M:%S%.f",
            "%m/%d/%Y %H:%M:%S%.f",
            "%Y-%m-%dT%H:%M:%S",
            "%Y-%m-%d %H:%M:%S",
            "%d %b %Y %H:%M:%S",
            "%d %B %Y %H:%M:%S",
        ] {
            if let Ok(naive) = NaiveDateTime::parse_from_str(cleaned, format) {
                return stkcraft_time::tai_from_utc(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc)).ok().map(|time| time.0);
            }
        }
        None
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"tai_seconds":value.map(stkcraft_trace::number)})
    });
    __result
}

fn imported_time(raw: &str) -> ImportedTime {
    let __trace = stkcraft_trace::begin("formats::stk_sc::imported_time", || stkcraft_trace::json!({"input_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let value = raw.trim().to_string();
        let tai_seconds = parse_tai(&value);
        ImportedTime { raw: value, tai_seconds }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"tai_seconds":value.tai_seconds.map(stkcraft_trace::number),"raw_redacted":true})
    });
    __result
}

fn property(raw: &RawFile, names: &[&str]) -> Option<String> {
    let __trace = stkcraft_trace::begin(
        "formats::stk_sc::property",
        || stkcraft_trace::json!({"properties":raw.properties.len(),"names":names.len(),"content_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        for (key, value) in &raw.properties {
            if names.contains(&key.as_str()) && !value.is_empty() {
                return Some(value.clone());
            }
        }
        None
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"present":value.is_some(),"content_redacted":true})
    });
    __result
}

fn number_property(raw: &RawFile, names: &[&str]) -> Option<f64> {
    let __trace = stkcraft_trace::begin(
        "formats::stk_sc::number_property",
        || stkcraft_trace::json!({"properties":raw.properties.len(),"names":names.len(),"content_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| property(raw, names).and_then(|value| value.parse::<f64>().ok()).filter(|value| value.is_finite()))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"number":value.map(stkcraft_trace::number)})
    });
    __result
}

fn ground_position(raw: &RawFile) -> Option<GroundPosition> {
    let __trace = stkcraft_trace::begin("formats::stk_sc::ground_position", || stkcraft_trace::json!({"properties":raw.properties.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let lat_deg = number_property(raw, &["latitude", "lat", "latitudedeg", "latdeg"])?;
        let lon_deg = number_property(raw, &["longitude", "lon", "longitudedeg", "londeg"])?;
        let height_km = number_property(raw, &["height", "heightkm", "altitude", "altitudekm"]).unwrap_or(0.0);
        if !(-90.0..=90.0).contains(&lat_deg) || !(-360.0..=360.0).contains(&lon_deg) {
            return None;
        }
        Some(GroundPosition { lat_deg, lon_deg, height_km })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some(v) => stkcraft_trace::json!({"present":true,"lat_deg":v.lat_deg,"lon_deg":v.lon_deg,"height_km":v.height_km}),
            None => stkcraft_trace::json!({"present":false}),
        }
    });
    __result
}

fn sensor_spec(raw: &RawFile) -> Option<SensorSpec> {
    let __trace = stkcraft_trace::begin("formats::stk_sc::sensor_spec", || stkcraft_trace::json!({"properties":raw.properties.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let parent = property(raw, &["parent", "parentname", "parentobject", "parentobjectname"])?;
        let half_angle_deg = number_property(raw, &["halfangle", "halfangledeg", "halfanglecone", "conehalfangle", "fovhalfangle"])?;
        if !(0.0..=180.0).contains(&half_angle_deg) {
            return None;
        }
        let az_deg = number_property(raw, &["azimuth", "az", "azdeg", "azimuthdeg"]).unwrap_or(0.0);
        let el_deg = number_property(raw, &["elevation", "el", "eldeg", "elevationdeg"]).unwrap_or(0.0);
        Some(SensorSpec { parent, half_angle_deg, az_deg, el_deg })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some(v) => {
                stkcraft_trace::json!({"present":true,"half_angle_deg":v.half_angle_deg,"az_deg":v.az_deg,"el_deg":v.el_deg,"parent_redacted":true})
            }
            None => stkcraft_trace::json!({"present":false}),
        }
    });
    __result
}

fn orbit_elements(raw: &RawFile) -> Option<OrbitElements> {
    let __trace = stkcraft_trace::begin("formats::stk_sc::orbit_elements", || stkcraft_trace::json!({"properties":raw.properties.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let orbit = OrbitElements {
            semi_major_axis_km: number_property(raw, &["semimajoraxis", "semimajoraxiskm", "sma", "a"]),
            eccentricity: number_property(raw, &["eccentricity", "ecc"]),
            inclination_deg: number_property(raw, &["inclination", "inclinationdeg", "inc"]),
            raan_deg: number_property(raw, &["raan", "raofascnode", "rightascensionofascendingnode"]),
            arg_perigee_deg: number_property(raw, &["argofperigee", "argofperigee deg", "argumentofperigee", "argp"]),
            mean_anomaly_deg: number_property(raw, &["meananomaly", "meananomalydeg", "ma"]),
            epoch: property(raw, &["epoch"]),
        };
        if orbit.is_empty() { None } else { Some(orbit) }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some(v) => {
                stkcraft_trace::json!({"present":true,"semi_major_axis_km":v.semi_major_axis_km,"eccentricity":v.eccentricity,"inclination_deg":v.inclination_deg,"raan_deg":v.raan_deg,"arg_perigee_deg":v.arg_perigee_deg,"mean_anomaly_deg":v.mean_anomaly_deg,"epoch_redacted":true})
            }
            None => stkcraft_trace::json!({"present":false}),
        }
    });
    __result
}

fn object_kind(extension: &str, raw: &RawFile) -> ImportedKind {
    let __trace = stkcraft_trace::begin(
        "formats::stk_sc::object_kind",
        || stkcraft_trace::json!({"extension_redacted":true,"properties":raw.properties.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let from_block = raw.block.as_ref().map(|block| block.to_ascii_lowercase());
        match extension {
            "sat" => ImportedKind::Satellite,
            "fac" => ImportedKind::Facility,
            "tgt" => ImportedKind::Target,
            "sen" => ImportedKind::Sensor,
            _ => match from_block.as_deref() {
                Some("satellite") => ImportedKind::Satellite,
                Some("facility") => ImportedKind::Facility,
                Some("target") => ImportedKind::Target,
                Some("sensor") => ImportedKind::Sensor,
                _ => ImportedKind::Unknown,
            },
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"kind":value.as_str()})
    });
    __result
}

fn build_object(entry: &FileEntry, raw: &RawFile) -> ImportedObject {
    let __trace =
        stkcraft_trace::begin("formats::stk_sc::build_object", || stkcraft_trace::json!({"path_redacted":true,"properties":raw.properties.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let kind = object_kind(&entry.extension, raw);
        let fallback_name = entry.path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("Object").to_string();
        let name = property(raw, &["name", "objectname", "instancename"]).unwrap_or(fallback_name);
        let mut properties = BTreeMap::new();
        for (key, value) in &raw.properties {
            properties.insert(key.clone(), value.clone());
        }
        let mut notes = Vec::new();
        let tle = {
            let mut first = None;
            let mut second = None;
            for line in &raw.tle_lines {
                if line.starts_with("1 ") && first.is_none() {
                    first = Some(line.clone());
                } else if line.starts_with("2 ") && second.is_none() {
                    second = Some(line.clone());
                }
            }
            match (first, second) {
                (Some(first), Some(second)) => Some([first, second]),
                _ => {
                    if !raw.tle_lines.is_empty() {
                        notes.push("TLE lines are incomplete".to_string());
                    }
                    None
                }
            }
        };
        let orbit = orbit_elements(raw);
        let ground = ground_position(raw);
        let sensor = if kind == ImportedKind::Sensor { sensor_spec(raw) } else { None };
        let parent = sensor.as_ref().map(|sensor| sensor.parent.clone());
        let importable = match kind {
            ImportedKind::Satellite => tle.is_some(),
            ImportedKind::Facility | ImportedKind::Target => ground.is_some(),
            ImportedKind::Sensor => sensor.is_some(),
            ImportedKind::Unknown => false,
        };
        ImportedObject {
            name,
            kind,
            source: relative_text(&entry.relative),
            file_version: raw.version.clone(),
            parent,
            properties,
            tle,
            orbit,
            ground,
            sensor,
            importable,
            notes,
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"kind":value.kind.as_str(),"properties":value.properties.len(),"importable":value.importable,"tle_present":value.tle.is_some(),"orbit_present":value.orbit.is_some(),"ground_present":value.ground.is_some(),"sensor_present":value.sensor.is_some(),"names_redacted":true})
    });
    __result
}

fn build_scenario(main: &FileEntry, raw: &RawFile, root_name: &str) -> ImportedScenario {
    let __trace = stkcraft_trace::begin(
        "formats::stk_sc::build_scenario",
        || stkcraft_trace::json!({"path_redacted":true,"properties":raw.properties.len(),"name_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let name = property(raw, &["name", "scenarioname"]).unwrap_or_else(|| root_name.to_string());
        let epoch_raw = property(raw, &["epoch", "scenarioepoch"]);
        let start_raw = property(raw, &["begintime", "starttime", "scenariostart", "start"]);
        let stop_raw = property(raw, &["endtime", "stoptime", "scenariostop", "stop"]);
        let epoch = epoch_raw.as_deref().map(imported_time).or_else(|| start_raw.as_deref().map(imported_time));
        let start = start_raw.as_deref().map(imported_time).or_else(|| epoch.clone());
        let stop = stop_raw.as_deref().map(imported_time);
        ImportedScenario { name, main_file: relative_text(&main.relative), version: raw.version.clone(), epoch, start, stop }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"epoch_tai_seconds":value.epoch.as_ref().and_then(|v|v.tai_seconds),"start_tai_seconds":value.start.as_ref().and_then(|v|v.tai_seconds),"stop_tai_seconds":value.stop.as_ref().and_then(|v|v.tai_seconds),"names_redacted":true})
    });
    __result
}

fn blocking_unknown(kind: &str) -> bool {
    let __trace = stkcraft_trace::begin("formats::stk_sc::blocking_unknown", || stkcraft_trace::json!({"kind_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| !matches!(kind, "workbook"))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"blocking":value})
    });
    __result
}

fn grade(report: &ImportReport) -> Fidelity {
    let __trace = stkcraft_trace::begin(
        "formats::stk_sc::grade",
        || stkcraft_trace::json!({"objects":report.objects.len(),"unknown":report.unknown_items.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let Some(scenario) = report.scenario.as_ref() else {
            return Fidelity::D;
        };
        let has_time = scenario.start.as_ref().is_some_and(|time| time.tai_seconds.is_some())
            && scenario.stop.as_ref().is_some_and(|time| time.tai_seconds.is_some());
        if !has_time {
            return Fidelity::C;
        }
        let importable = report.objects.iter().filter(|object| object.importable).count();
        if importable == 0 {
            return Fidelity::C;
        }
        let blocking = report.unknown_items.iter().any(|item| blocking_unknown(&item.kind));
        if !blocking && importable == report.objects.len() {
            Fidelity::A
        } else if importable * 2 >= report.objects.len() {
            Fidelity::B
        } else {
            Fidelity::C
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"fidelity":value.as_str()})
    });
    __result
}

fn main_candidate(files: &[FileEntry], root_name: &str) -> Option<FileEntry> {
    let __trace = stkcraft_trace::begin("formats::stk_sc::main_candidate", || stkcraft_trace::json!({"files":files.len(),"root_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut scen_files: Vec<&FileEntry> = files.iter().filter(|entry| entry.extension == "sc").collect();
        scen_files.sort_by_key(|entry| entry.relative.components().count());
        let root_level: Vec<&&FileEntry> =
            scen_files.iter().filter(|entry| entry.relative.parent().is_none_or(|parent| parent.as_os_str().is_empty())).collect();
        for entry in &root_level {
            let stem = entry.path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
            if stem.eq_ignore_ascii_case(root_name) {
                return Some((**entry).clone());
            }
        }
        root_level.first().map(|entry| (**entry).clone()).or_else(|| scen_files.first().map(|entry| (**entry).clone()))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"present":value.is_some(),"size":value.as_ref().map(|v|v.size),"paths_redacted":true})
    });
    __result
}

pub fn scan_sc_dir(path: &Path) -> Result<ImportReport, StkScError> {
    let __trace = stkcraft_trace::begin("formats::stk_sc::scan_sc_dir", || stkcraft_trace::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let metadata = fs::symlink_metadata(path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                StkScError::NotFound(path.display().to_string())
            } else {
                StkScError::Io { path: path.display().to_string(), source: error }
            }
        })?;
        if metadata.file_type().is_symlink() {
            return Err(StkScError::PathEscape(path.display().to_string()));
        }
        let explicit_main = if metadata.is_file() {
            let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or_default().to_ascii_lowercase();
            if extension != "sc" {
                return Err(StkScError::NotDirectory(path.display().to_string()));
            }
            Some(fs::canonicalize(path).map_err(|error| StkScError::Io { path: path.display().to_string(), source: error })?)
        } else if metadata.is_dir() {
            None
        } else {
            return Err(StkScError::NotDirectory(path.display().to_string()));
        };
        let root_source = if explicit_main.is_some() { path.parent().unwrap_or(path) } else { path };
        let root = fs::canonicalize(root_source).map_err(|error| StkScError::Io { path: root_source.display().to_string(), source: error })?;
        let root_name = root.file_name().and_then(|name| name.to_str()).unwrap_or("Scenario").to_string();
        let mut state = ScanState { root: root.clone(), files: Vec::new(), unknown: Vec::new(), entries: 0, total_bytes: 0, truncated: false };
        collect_directory(&mut state, &root, 0)?;
        if let Some(explicit) = explicit_main.as_ref() {
            if !explicit.starts_with(&root) {
                return Err(StkScError::PathEscape(explicit.display().to_string()));
            }
            if !state.files.iter().any(|entry| entry.path == *explicit) {
                let relative = explicit.strip_prefix(&root).unwrap_or(explicit);
                let extension = explicit.extension().and_then(|extension| extension.to_str()).unwrap_or_default().to_ascii_lowercase();
                let size = fs::metadata(explicit).map(|metadata| metadata.len()).unwrap_or(0);
                state.files.push(FileEntry { path: explicit.clone(), relative: relative.to_path_buf(), extension, size });
            }
        }
        let main = explicit_main
            .and_then(|path| state.files.iter().find(|entry| entry.path == path).cloned())
            .or_else(|| main_candidate(&state.files, &root_name));
        let mut unknown = state.unknown;
        let mut objects = Vec::new();
        let mut scenario = None;
        let mut main_file = None;
        let mut bytes_read = 0_u64;
        let main_path = main.as_ref().map(|entry| entry.path.clone());
        for entry in &state.files {
            if main_path.as_ref().is_some_and(|main_path| main_path == &entry.path) {
                match read_text_file(entry) {
                    Ok(text) => {
                        bytes_read += text.len() as u64;
                        let raw = parse_raw_file(&text);
                        scenario = Some(build_scenario(entry, &raw, &root_name));
                        main_file = Some(relative_text(&entry.relative));
                        for (line, issue) in raw.issues {
                            if unknown.len() < MAX_UNKNOWN_ITEMS {
                                unknown.push(UnknownItem {
                                    path: format!("{}:{line}", relative_text(&entry.relative)),
                                    kind: "parseIssue".to_string(),
                                    reason: issue,
                                });
                            }
                        }
                    }
                    Err(reason) => {
                        if unknown.len() < MAX_UNKNOWN_ITEMS {
                            unknown.push(UnknownItem { path: relative_text(&entry.relative), kind: "mainFile".to_string(), reason });
                        }
                    }
                }
                continue;
            }
            if entry.extension == "sc" {
                if unknown.len() < MAX_UNKNOWN_ITEMS {
                    unknown.push(UnknownItem {
                        path: relative_text(&entry.relative),
                        kind: "extraScenarioFile".to_string(),
                        reason: "only one main .sc is imported".to_string(),
                    });
                }
                continue;
            }
            if matches!(entry.extension.as_str(), "sat" | "fac" | "tgt" | "sen") {
                match read_text_file(entry) {
                    Ok(text) => {
                        bytes_read += text.len() as u64;
                        let raw = parse_raw_file(&text);
                        for (line, issue) in &raw.issues {
                            if unknown.len() < MAX_UNKNOWN_ITEMS {
                                unknown.push(UnknownItem {
                                    path: format!("{}:{line}", relative_text(&entry.relative)),
                                    kind: "parseIssue".to_string(),
                                    reason: issue.clone(),
                                });
                            }
                        }
                        let object = build_object(entry, &raw);
                        if object.importable {
                            objects.push(object);
                        } else {
                            objects.push(object);
                            if unknown.len() < MAX_UNKNOWN_ITEMS {
                                unknown.push(UnknownItem {
                                    path: relative_text(&entry.relative),
                                    kind: "partialObject".to_string(),
                                    reason: "object metadata is incomplete; kept in report only".to_string(),
                                });
                            }
                        }
                    }
                    Err(reason) => {
                        if unknown.len() < MAX_UNKNOWN_ITEMS {
                            unknown.push(UnknownItem { path: relative_text(&entry.relative), kind: "objectFile".to_string(), reason });
                        }
                    }
                }
                continue;
            }
            if entry.extension == "wb"
                || entry.path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.eq_ignore_ascii_case("workbook.wb"))
            {
                if unknown.len() < MAX_UNKNOWN_ITEMS {
                    unknown.push(UnknownItem {
                        path: relative_text(&entry.relative),
                        kind: "workbook".to_string(),
                        reason: "Workbook recorded but not imported in v1".to_string(),
                    });
                }
                continue;
            }
            if unknown.len() < MAX_UNKNOWN_ITEMS {
                unknown.push(UnknownItem {
                    path: relative_text(&entry.relative),
                    kind: "unknownFile".to_string(),
                    reason: "unrecognized file type".to_string(),
                });
            }
        }
        if scenario.is_none() && unknown.len() < MAX_UNKNOWN_ITEMS {
            unknown.push(UnknownItem { path: ".".to_string(), kind: "mainFile".to_string(), reason: "no main .sc file found".to_string() });
        }
        let mut report = ImportReport {
            root: root.display().to_string(),
            main_file,
            scenario,
            objects,
            unknown_items: unknown,
            fidelity: Fidelity::D,
            entries_scanned: state.entries,
            bytes_read,
        };
        report.fidelity = grade(&report);
        Ok(report)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                stkcraft_trace::json!({"status":"ok","objects":v.objects.len(),"unknown":v.unknown_items.len(),"fidelity":v.fidelity.as_str(),"entries":v.entries_scanned,"bytes":v.bytes_read})
            }
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    const TLE1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
    const TLE2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";

    fn fixture(label: &str) -> PathBuf {
        let __trace = stkcraft_trace::begin("crates::formats::src::stk_sc::fixture", || stkcraft_trace::json!({"label":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir =
                std::env::temp_dir().join(format!("stkcraft-stk-sc-{}-{}-{label}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            dir
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn write(dir: &Path, name: &str, text: &str) {
        let __trace = stkcraft_trace::begin(
            "crates::formats::src::stk_sc::write",
            || stkcraft_trace::json!({"dir":"redacted", "name":"redacted", "text":"redacted"}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            fs::write(dir.join(name), text).unwrap();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn clean_fixture(label: &str) -> PathBuf {
        let __trace = stkcraft_trace::begin("crates::formats::src::stk_sc::clean_fixture", || stkcraft_trace::json!({"label":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = fixture(label);
            write(
                &dir,
                "Demo.sc",
                "stk.v.12.0\nBEGIN Scenario\n Name \"Demo\"\n BeginTime \"1 Jan 2026 00:00:00.000\"\n EndTime \"1 Jan 2026 01:00:00.000\"\nEND Scenario\n",
            );
            write(
                &dir,
                "Sat1.sat",
                &format!("stk.v.12.0\nBEGIN Satellite\n Name \"Sat1\"\n Propagator \"SGP4\"\n TLE1 \"{TLE1}\"\n TLE2 \"{TLE2}\"\nEND Satellite\n"),
            );
            write(&dir, "Gs.fac", "stk.v.12.0\nBEGIN Facility\n Name \"Gs\"\n Latitude 10.0\n Longitude 20.0\n Height 0.5\nEND Facility\n");
            write(
                &dir,
                "Sensor1.sen",
                "stk.v.12.0\nBEGIN Sensor\n Name \"Sensor1\"\n Parent \"Sat1\"\n HalfAngle 10.0\n Azimuth 45.0\n Elevation 5.0\nEND Sensor\n",
            );
            write(&dir, "Workbook.wb", "not imported in v1\n");
            dir
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn clean_fixture_is_fidelity_a_and_extracts_tree() {
        let __trace =
            stkcraft_trace::begin("crates::formats::src::stk_sc::clean_fixture_is_fidelity_a_and_extracts_tree", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = clean_fixture("clean");
            let report = scan_sc_dir(&dir).unwrap();
            assert_eq!(report.fidelity, Fidelity::A);
            assert_eq!(report.main_file.as_deref(), Some("Demo.sc"));
            let scenario = report.scenario.as_ref().unwrap();
            assert_eq!(scenario.name, "Demo");
            assert!(scenario.start.as_ref().unwrap().tai_seconds.is_some());
            assert!(scenario.stop.as_ref().unwrap().tai_seconds.is_some());
            assert_eq!(report.objects.len(), 3);
            let satellite = report.objects.iter().find(|object| object.name == "Sat1").unwrap();
            assert_eq!(satellite.kind, ImportedKind::Satellite);
            assert!(satellite.importable);
            assert!(satellite.tle.is_some());
            let facility = report.objects.iter().find(|object| object.name == "Gs").unwrap();
            assert_eq!(facility.kind, ImportedKind::Facility);
            assert_eq!(facility.ground.as_ref().unwrap().height_km, 0.5);
            let sensor = report.objects.iter().find(|object| object.name == "Sensor1").unwrap();
            assert_eq!(sensor.kind, ImportedKind::Sensor);
            assert_eq!(sensor.sensor.as_ref().unwrap().parent, "Sat1");
            assert!(report.unknown_items.iter().any(|item| item.kind == "workbook"));
            assert_eq!(report.unknown_items.iter().filter(|item| blocking_unknown(&item.kind)).count(), 0);
            let _ = fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn unknown_format_and_partial_object_are_reported() {
        let __trace =
            stkcraft_trace::begin("crates::formats::src::stk_sc::unknown_format_and_partial_object_are_reported", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = clean_fixture("partial");
            write(&dir, "Bad.sat", "stk.v.12.0\nBEGIN Satellite\n Name \"Bad\"\nEND Satellite\n");
            write(&dir, "notes.txt", "free text\n");
            let report = scan_sc_dir(&dir).unwrap();
            assert_eq!(report.fidelity, Fidelity::B);
            assert!(report.unknown_items.iter().any(|item| item.kind == "unknownFile"));
            let bad = report.objects.iter().find(|object| object.name == "Bad").unwrap();
            assert!(!bad.importable);
            assert!(report.unknown_items.iter().any(|item| item.kind == "partialObject"));
            assert_eq!(report.entries_scanned, 7);
            let _ = fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn missing_main_is_fidelity_d_and_large_files_are_skipped() {
        let __trace = stkcraft_trace::begin("crates::formats::src::stk_sc::missing_main_is_fidelity_d_and_large_files_are_skipped", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = fixture("nomain");
            write(&dir, "Only.sat", &format!("stk.v.12.0\nBEGIN Satellite\n Name \"Only\"\n TLE1 \"{TLE1}\"\n TLE2 \"{TLE2}\"\nEND Satellite\n"));
            write(&dir, "huge.bin", "");
            let huge = fs::OpenOptions::new().write(true).open(dir.join("huge.bin")).unwrap();
            huge.set_len(MAX_FILE_BYTES + 1).unwrap();
            let report = scan_sc_dir(&dir).unwrap();
            assert_eq!(report.fidelity, Fidelity::D);
            assert!(report.unknown_items.iter().any(|item| item.kind == "tooLarge"));
            let _ = fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn iso_time_and_extra_scenario_file_are_handled() {
        let __trace =
            stkcraft_trace::begin("crates::formats::src::stk_sc::iso_time_and_extra_scenario_file_are_handled", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = fixture("iso");
            write(
                &dir,
                "Demo.sc",
                "stk.v.13.0\nBEGIN Scenario\n Name \"IsoDemo\"\n BeginTime \"2026-01-01T00:00:00Z\"\n EndTime \"2026-01-01T02:00:00Z\"\nEND Scenario\n",
            );
            write(&dir, "Other.sc", "stk.v.13.0\nBEGIN Scenario\nEND Scenario\n");
            write(&dir, "Sat1.sat", &format!("stk.v.13.0\nBEGIN Satellite\n Name \"Sat1\"\n TLE1 \"{TLE1}\"\n TLE2 \"{TLE2}\"\nEND Satellite\n"));
            let report = scan_sc_dir(&dir).unwrap();
            assert_eq!(report.scenario.as_ref().unwrap().name, "IsoDemo");
            assert!(report.scenario.as_ref().unwrap().start.as_ref().unwrap().tai_seconds.is_some());
            assert!(report.unknown_items.iter().any(|item| item.kind == "extraScenarioFile"));
            assert_eq!(report.fidelity, Fidelity::B);
            let _ = fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn path_errors_are_clean() {
        let __trace = stkcraft_trace::begin("crates::formats::src::stk_sc::path_errors_are_clean", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let missing = std::env::temp_dir().join(format!("stkcraft-stk-sc-missing-{}", COUNTER.fetch_add(1, Ordering::Relaxed)));
            assert!(matches!(scan_sc_dir(&missing), Err(StkScError::NotFound(_))));
            let file = std::env::temp_dir().join(format!("stkcraft-stk-sc-file-{}.txt", std::process::id()));
            fs::write(&file, "x").unwrap();
            assert!(matches!(scan_sc_dir(&file), Err(StkScError::NotDirectory(_))));
            let _ = fs::remove_file(file);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn direct_sc_file_path_is_accepted() {
        let __trace = stkcraft_trace::begin("crates::formats::src::stk_sc::direct_sc_file_path_is_accepted", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = fixture("direct");
            write(
                &dir,
                "Demo.sc",
                "stk.v.12.0\nBEGIN Scenario\n Name \"Direct\"\n BeginTime \"2026-01-01T00:00:00Z\"\n EndTime \"2026-01-01T01:00:00Z\"\nEND Scenario\n",
            );
            let report = scan_sc_dir(&dir.join("Demo.sc")).unwrap();
            assert_eq!(report.main_file.as_deref(), Some("Demo.sc"));
            assert_eq!(report.scenario.as_ref().unwrap().name, "Direct");
            let _ = fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
