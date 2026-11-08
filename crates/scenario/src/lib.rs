//! Scenario and objects. M0 keeps satellites and TLEs, plus a versioned `.stkcraft` JSON file.
//!
//! Hostile input rules: bounded sizes, finite numbers, validated object names, strict schema, and
//! atomic replacement on save. This file has no UI or rendering concerns.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use stkcraft_astro::{AstroError, Tle};
use stkcraft_math::Vec3;
use stkcraft_time::{TaiSeconds, tai_from_utc, utc_date};
use thiserror::Error;

/// Current `.stkcraft` schema version. Bump only on an incompatible layout change.
pub const SCENARIO_SCHEMA_VERSION: u32 = 1;
/// Largest scenario file accepted, in bytes. The JSON is small; a larger file is rejected.
pub const MAX_SCENARIO_BYTES: u64 = 8 * 1024 * 1024;
/// Upper bound on objects in one scenario (defensive cap; project files are user input).
pub const MAX_OBJECTS: usize = 10_000;
/// Upper bound on an object name in characters.
pub const MAX_OBJECT_NAME_CHARS: usize = 128;
/// Upper bound on a stored TLE line in bytes (TLE lines are 69 chars; room for longer sources).
pub const MAX_TLE_LINE_BYTES: usize = 256;

const DEFAULT_COLORS: [[u8; 3]; 6] = [[80, 200, 255], [255, 190, 90], [120, 230, 150], [230, 140, 255], [255, 120, 120], [200, 200, 120]];
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Error)]
pub enum ScenarioError {
    #[error("unknown object {0}")]
    UnknownObject(String),
    #[error("object {0} already exists")]
    DuplicateObject(String),
    #[error("invalid object name: {0}")]
    InvalidName(String),
    #[error("object limit {limit} exceeded")]
    TooManyObjects { limit: usize },
    #[error(transparent)]
    Astro(#[from] AstroError),
    #[error("scenario has no start epoch")]
    NoEpoch,
    #[error("scenario file is too large: {size} bytes (limit {limit})")]
    TooLarge { size: u64, limit: u64 },
    #[error("invalid scenario file: {0}")]
    Corrupt(String),
    #[error("unsupported scenario schema version {0}")]
    UnsupportedSchema(u32),
    #[error("path is not allowed: {0}")]
    PathEscape(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug)]
pub struct Satellite {
    pub name: String,
    pub tle: Tle,
    pub color: [u8; 3],
}

/// Orbit parameters exposed by `object.list`; read-only summary of the TLE.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrbitSummary {
    pub inclination_deg: f64,
    pub raan_deg: f64,
    pub eccentricity: f64,
    pub arg_perigee_deg: f64,
    pub mean_anomaly_deg: f64,
    pub mean_motion_rev_per_day: f64,
    pub semi_major_axis_km: f64,
    pub period_minutes: f64,
}

impl Satellite {
    pub fn orbit_summary(&self) -> OrbitSummary {
        OrbitSummary {
            inclination_deg: self.tle.inclination_deg,
            raan_deg: self.tle.raan_deg,
            eccentricity: self.tle.eccentricity,
            arg_perigee_deg: self.tle.arg_perigee_deg,
            mean_anomaly_deg: self.tle.mean_anomaly_deg,
            mean_motion_rev_per_day: self.tle.mean_motion_rev_day,
            semi_major_axis_km: self.tle.semi_major_axis_km(),
            period_minutes: self.tle.period_minutes(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scenario {
    pub name: String,
    pub epoch: TaiSeconds,
    pub start: TaiSeconds,
    pub stop: TaiSeconds,
    pub satellites: Vec<Satellite>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ScenarioFile {
    schema_version: u32,
    name: String,
    epoch_tai: f64,
    start_tai: f64,
    stop_tai: f64,
    satellites: Vec<SatelliteFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SatelliteFile {
    name: String,
    color: [u8; 3],
    tle: [String; 2],
}

impl Scenario {
    pub fn sample() -> Self {
        let epoch = utc_date(2026, 1, 1).map(tai_from_utc).unwrap_or_default();
        let iss = Tle::parse(
            "ISS (ZARYA)",
            "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999",
            "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345",
        );
        let hst = Tle::parse(
            "HST",
            "1 20580U 90037B   24001.50000000  .00000000  00000-0  00000-0 0  9999",
            "2 20580  28.4700  50.0000 0002000 100.0000 260.0000 15.09000000 12345",
        );
        let mut satellites = Vec::new();
        if let Ok(tle) = iss {
            satellites.push(Satellite { name: tle.name.clone(), tle, color: [80, 200, 255] });
        }
        if let Ok(tle) = hst {
            satellites.push(Satellite { name: tle.name.clone(), tle, color: [255, 190, 90] });
        }
        Self { name: "Sample Scenario".to_string(), epoch, start: epoch, stop: TaiSeconds(epoch.0 + 7.0 * 86_400.0), satellites }
    }

    pub fn object_names(&self) -> Vec<String> {
        self.satellites.iter().map(|s| s.name.clone()).collect()
    }

    pub fn satellite(&self, name: &str) -> Result<&Satellite, ScenarioError> {
        self.satellites.iter().find(|s| s.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))
    }

    /// Create a satellite from two TLE lines. The name must be unique and path-safe.
    pub fn add_satellite(&mut self, name: &str, line1: &str, line2: &str, color: Option<[u8; 3]>) -> Result<&Satellite, ScenarioError> {
        validate_object_name(name)?;
        if self.satellites.iter().any(|s| s.name == name) {
            return Err(ScenarioError::DuplicateObject(name.to_string()));
        }
        if self.satellites.len() >= MAX_OBJECTS {
            return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
        }
        if line1.len() > MAX_TLE_LINE_BYTES || line2.len() > MAX_TLE_LINE_BYTES {
            return Err(ScenarioError::Corrupt("TLE line too long".to_string()));
        }
        let tle = Tle::parse(name, line1, line2)?;
        let color = color.unwrap_or_else(|| DEFAULT_COLORS[self.satellites.len() % DEFAULT_COLORS.len()]);
        self.satellites.push(Satellite { name: name.to_string(), tle, color });
        self.satellites.last().ok_or_else(|| ScenarioError::Corrupt("satellite disappeared".to_string()))
    }

    /// Remove an object by name and return it.
    pub fn remove_satellite(&mut self, name: &str) -> Result<Satellite, ScenarioError> {
        let index = self.satellites.iter().position(|s| s.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        Ok(self.satellites.remove(index))
    }

    /// ICRF position (km) for an object at `minutes` after the scenario epoch.
    pub fn state_eci(&self, name: &str, minutes: f64) -> Result<Vec3, ScenarioError> {
        if !minutes.is_finite() {
            return Err(ScenarioError::Corrupt("time is not finite".to_string()));
        }
        let sat = self.satellite(name)?;
        Ok(sat.tle.position_eci(minutes)?)
    }

    /// Serialise to the versioned `.stkcraft` JSON form.
    pub fn to_json_bytes(&self) -> Result<Vec<u8>, ScenarioError> {
        if self.satellites.len() > MAX_OBJECTS {
            return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
        }
        if !self.epoch.0.is_finite() || !self.start.0.is_finite() || !self.stop.0.is_finite() || self.start.0 > self.stop.0 {
            return Err(ScenarioError::Corrupt("invalid scenario time range".to_string()));
        }
        let satellites = self
            .satellites
            .iter()
            .map(|s| SatelliteFile { name: s.name.clone(), color: s.color, tle: [s.tle.line1.clone(), s.tle.line2.clone()] })
            .collect::<Vec<_>>();
        let file = ScenarioFile {
            schema_version: SCENARIO_SCHEMA_VERSION,
            name: self.name.clone(),
            epoch_tai: self.epoch.0,
            start_tai: self.start.0,
            stop_tai: self.stop.0,
            satellites,
        };
        let bytes = serde_json::to_vec(&file).map_err(|err| ScenarioError::Corrupt(err.to_string()))?;
        if bytes.len() as u64 > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: bytes.len() as u64, limit: MAX_SCENARIO_BYTES });
        }
        Ok(bytes)
    }

    /// Parse a `.stkcraft` JSON document with size, schema and object validation.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, ScenarioError> {
        if bytes.len() as u64 > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: bytes.len() as u64, limit: MAX_SCENARIO_BYTES });
        }
        let file: ScenarioFile = serde_json::from_slice(bytes).map_err(|err| ScenarioError::Corrupt(err.to_string()))?;
        if file.schema_version != SCENARIO_SCHEMA_VERSION {
            return Err(ScenarioError::UnsupportedSchema(file.schema_version));
        }
        validate_object_name(&file.name).map_err(|_| ScenarioError::Corrupt("invalid scenario name".to_string()))?;
        for value in [file.epoch_tai, file.start_tai, file.stop_tai] {
            if !value.is_finite() {
                return Err(ScenarioError::Corrupt("scenario time is not finite".to_string()));
            }
        }
        if file.start_tai > file.stop_tai {
            return Err(ScenarioError::Corrupt("scenario start is after stop".to_string()));
        }
        if file.satellites.len() > MAX_OBJECTS {
            return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
        }
        let mut names = HashSet::with_capacity(file.satellites.len());
        let mut satellites = Vec::with_capacity(file.satellites.len());
        for satellite in file.satellites {
            validate_object_name(&satellite.name)?;
            if !names.insert(satellite.name.clone()) {
                return Err(ScenarioError::DuplicateObject(satellite.name));
            }
            if satellite.tle[0].len() > MAX_TLE_LINE_BYTES || satellite.tle[1].len() > MAX_TLE_LINE_BYTES {
                return Err(ScenarioError::Corrupt("TLE line too long".to_string()));
            }
            let tle = Tle::parse(&satellite.name, &satellite.tle[0], &satellite.tle[1])?;
            satellites.push(Satellite { name: satellite.name, tle, color: satellite.color });
        }
        Ok(Self {
            name: file.name,
            epoch: TaiSeconds(file.epoch_tai),
            start: TaiSeconds(file.start_tai),
            stop: TaiSeconds(file.stop_tai),
            satellites,
        })
    }

    /// Save atomically: write a sibling temporary file, fsync, then rename over `path`.
    pub fn save_to_path(&self, path: &Path) -> Result<u64, ScenarioError> {
        validate_scenario_path(path)?;
        let bytes = self.to_json_bytes()?;
        let size = bytes.len() as u64;
        if size > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size, limit: MAX_SCENARIO_BYTES });
        }
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let name = path.file_name().ok_or_else(|| ScenarioError::PathEscape(path.display().to_string()))?;
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".{}.{}.tmp", name.to_string_lossy(), counter));
        let write_result = (|| -> Result<(), ScenarioError> {
            let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            match fs::rename(&temp, path) {
                Ok(()) => Ok(()),
                // Windows cannot rename over an existing file; replace it as a second step.
                Err(_) if path.exists() => {
                    fs::remove_file(path)?;
                    fs::rename(&temp, path)?;
                    Ok(())
                }
                Err(err) => Err(ScenarioError::Io(err)),
            }
        })();
        if write_result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        write_result?;
        Ok(size)
    }

    /// Load a `.stkcraft` JSON document, rejecting oversized or path-escaping files.
    pub fn load_from_path(path: &Path) -> Result<Self, ScenarioError> {
        validate_scenario_path(path)?;
        let metadata = fs::metadata(path)?;
        if metadata.len() > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: metadata.len(), limit: MAX_SCENARIO_BYTES });
        }
        let file = File::open(path)?;
        let mut bytes = Vec::new();
        file.take(MAX_SCENARIO_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: bytes.len() as u64, limit: MAX_SCENARIO_BYTES });
        }
        Self::from_json_bytes(&bytes)
    }
}

/// Object names are also tree path segments, so `/`, `\` and control characters are refused.
pub fn validate_object_name(name: &str) -> Result<(), ScenarioError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_OBJECT_NAME_CHARS {
        return Err(ScenarioError::InvalidName(name.to_string()));
    }
    if trimmed != name || name == "." || name == ".." {
        return Err(ScenarioError::InvalidName(name.to_string()));
    }
    if name.chars().any(|c| c.is_control() || c == '/' || c == '\\') {
        return Err(ScenarioError::InvalidName(name.to_string()));
    }
    Ok(())
}

/// Reject empty, unnamed and `..`-containing paths before any file is touched.
pub fn validate_scenario_path(path: &Path) -> Result<(), ScenarioError> {
    if path.as_os_str().is_empty() || path.file_name().is_none() {
        return Err(ScenarioError::PathEscape(path.display().to_string()));
    }
    if path.as_os_str().len() > 4_096 {
        return Err(ScenarioError::PathEscape("path too long".to_string()));
    }
    if path.components().any(|component| matches!(component, Component::ParentDir)) {
        return Err(ScenarioError::PathEscape(path.display().to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir() -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("stkcraft-scenario-test-{}-{}", std::process::id(), TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn l1() -> &'static str {
        "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999"
    }

    fn l2() -> &'static str {
        "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345"
    }

    #[test]
    fn sample_has_objects() {
        let s = Scenario::sample();
        assert!(!s.satellites.is_empty());
        assert!(s.state_eci(&s.object_names()[0], 0.0).is_ok());
    }

    #[test]
    fn unknown_object_is_an_error() {
        let s = Scenario::sample();
        assert!(s.state_eci("nope", 0.0).is_err());
    }

    #[test]
    fn add_and_remove_satellite() {
        let mut s = Scenario::sample();
        let before = s.satellites.len();
        s.add_satellite("TEST-1", l1(), l2(), Some([1, 2, 3])).unwrap();
        assert_eq!(s.satellites.len(), before + 1);
        assert_eq!(s.satellite("TEST-1").unwrap().color, [1, 2, 3]);
        s.remove_satellite("TEST-1").unwrap();
        assert_eq!(s.satellites.len(), before);
        assert!(s.remove_satellite("TEST-1").is_err());
    }

    #[test]
    fn duplicate_and_unsafe_names_are_rejected() {
        let mut s = Scenario::sample();
        s.add_satellite("TEST-2", l1(), l2(), None).unwrap();
        assert!(matches!(s.add_satellite("TEST-2", l1(), l2(), None), Err(ScenarioError::DuplicateObject(_))));
        for name in ["", "  ", "a/b", "a\\b", "..", "a\u{7}b"] {
            assert!(s.add_satellite(name, l1(), l2(), None).is_err(), "name {name:?} must be rejected");
        }
    }

    #[test]
    fn json_round_trip() {
        let s = Scenario::sample();
        let bytes = s.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":1"));
        let back = Scenario::from_json_bytes(&bytes).unwrap();
        assert_eq!(back.name, s.name);
        assert_eq!(back.satellites.len(), s.satellites.len());
        assert_eq!(back.satellites[0].color, s.satellites[0].color);
        assert!((back.satellites[0].tle.inclination_deg - s.satellites[0].tle.inclination_deg).abs() < 1e-12);
    }

    #[test]
    fn save_and_load_file() {
        let dir = temp_dir();
        let path = dir.join("mission.stkcraft");
        let s = Scenario::sample();
        let size = s.save_to_path(&path).unwrap();
        assert!(size > 0);
        assert!(path.exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "temporary file must be removed");
        let back = Scenario::load_from_path(&path).unwrap();
        assert_eq!(back.name, s.name);

        // Saving over an existing file replaces its content and leaves no temporary sibling.
        let mut updated = back;
        updated.name = "Updated Scenario".to_string();
        updated.save_to_path(&path).unwrap();
        let reloaded = Scenario::load_from_path(&path).unwrap();
        assert_eq!(reloaded.name, "Updated Scenario");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "temporary file must be removed after overwrite");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn path_escape_is_rejected() {
        let dir = temp_dir();
        let escape = dir.join("..").join("escape.stkcraft");
        let s = Scenario::sample();
        assert!(matches!(s.save_to_path(&escape), Err(ScenarioError::PathEscape(_))));
        assert!(matches!(Scenario::load_from_path(&escape), Err(ScenarioError::PathEscape(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn oversized_file_is_rejected_before_parsing() {
        let dir = temp_dir();
        let path = dir.join("huge.stkcraft");
        let file = File::create(&path).unwrap();
        file.set_len(MAX_SCENARIO_BYTES + 1).unwrap();
        assert!(matches!(Scenario::load_from_path(&path), Err(ScenarioError::TooLarge { .. })));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_json_and_schema_are_rejected() {
        assert!(matches!(Scenario::from_json_bytes(b"{not json"), Err(ScenarioError::Corrupt(_))));
        let s = Scenario::sample();
        let text = String::from_utf8(s.to_json_bytes().unwrap()).unwrap().replace("\"schemaVersion\":1", "\"schemaVersion\":999");
        assert!(matches!(Scenario::from_json_bytes(text.as_bytes()), Err(ScenarioError::UnsupportedSchema(999))));
    }

    #[test]
    fn duplicate_names_in_file_are_rejected() {
        let json = format!(
            "{{\"schemaVersion\":1,\"name\":\"bad\",\"epochTai\":0.0,\"startTai\":0.0,\"stopTai\":1.0,\"satellites\":[{{\"name\":\"A\",\"color\":[1,2,3],\"tle\":[\"{}\",\"{}\"]}},{{\"name\":\"A\",\"color\":[4,5,6],\"tle\":[\"{}\",\"{}\"]}}]}}",
            l1(),
            l2(),
            l1(),
            l2()
        );
        assert!(matches!(Scenario::from_json_bytes(json.as_bytes()), Err(ScenarioError::DuplicateObject(_))));
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let s = Scenario::sample();
        let text = String::from_utf8(s.to_json_bytes().unwrap()).unwrap().replacen("{", "{\"unknown\":true,", 1);
        assert!(matches!(Scenario::from_json_bytes(text.as_bytes()), Err(ScenarioError::Corrupt(_))));
    }
}
