//! CCSDS OEM ephemeris import (`object.import.oem`) and re-verification (`oem.reverify`).
//!
//! The scenario stores only the file identity (`OemSource`: canonical path, pinned SHA-256,
//! coverage, segment count). This module reads the file read-only, bounds it, pins its hash, checks
//! it is computable with `stkcraft_formats::oem` and keeps the evaluated ephemeris for the session.
//! A missing or changed file never falls back to another orbit model: the satellite's states are
//! refused with the reason until the original file is back and `oem.reverify` runs.

use crate::*;
use stkcraft_formats::ccsds::{MAX_MESSAGE_BYTES, parse_oem};
use stkcraft_formats::oem::{OemEphemeris, oem_ephemeris};
use stkcraft_scenario::OemSource;

/// Highest numeric suffix tried when the OEM object name is already taken.
const MAX_NAME_SUFFIX: usize = 100;

/// A read, pinned and computable OEM file.
pub(crate) struct OemFile {
    pub(crate) path: String,
    pub(crate) sha256: String,
    pub(crate) bytes: usize,
    pub(crate) object_name: String,
    pub(crate) accelerations: usize,
    pub(crate) ephemeris: OemEphemeris,
}

/// Read an OEM file read-only and check it can be computed with. The file must be a regular file of
/// at most `MAX_MESSAGE_BYTES`; when `expected_sha256` is given the bytes must match it.
/// DEBUG contract `engine::read_oem_file`: whether a hash was expected in; byte count, the first 12
/// hex digits of the hash, segment and data-line counts and the time system out, or the failing
/// stage (`sha256`, `path`, `read`, `size`, `utf8`, `parse`, `computable`). Paths, object names
/// and file text are never recorded.
pub(crate) fn read_oem_file(path: &Path, expected_sha256: Option<&str>) -> Result<OemFile, EngineError> {
    let result = read_oem_file_untraced(path, expected_sha256);
    stkcraft_trace::function_result("engine::read_oem_file", || {
        let file = result.as_ref().ok();
        json!({
            "input": {"expected_sha256": expected_sha256.is_some()},
            "output": {
                "bytes": file.map(|file| file.bytes),
                "sha256_prefix": file.and_then(|file| file.sha256.get(..12)),
                "segments": file.map(|file| file.ephemeris.segments.len()),
                "states": file.map(|file| file.ephemeris.segments.iter().map(|segment| segment.epochs.len()).sum::<usize>()),
                "time_system": file.map(|file| file.ephemeris.time_system.as_str()),
            },
            "error_stage": result.as_ref().err().map(|(stage, _)| *stage),
        })
    });
    result.map_err(|(_, error)| error)
}

fn read_oem_file_untraced(path: &Path, expected: Option<&str>) -> Result<OemFile, (&'static str, EngineError)> {
    if let Some(expected) = expected {
        if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(("sha256", invalid_params("sha256: expected a 64-digit hexadecimal string")));
        }
    }
    stkcraft_scenario::validate_scenario_path(path).map_err(|error| ("path", EngineError::from(error)))?;
    let canonical = std::fs::canonicalize(path).map_err(|error| ("path", invalid_params(format!("OEM path: {error}"))))?;
    let text_path = canonical.to_str().ok_or(("path", invalid_params("OEM path is not Unicode")))?.to_string();
    let file = std::fs::File::open(&canonical).map_err(|error| ("read", invalid_params(format!("OEM unavailable: {error}"))))?;
    let metadata = file.metadata().map_err(|error| ("read", invalid_params(format!("OEM metadata: {error}"))))?;
    let limit = MAX_MESSAGE_BYTES as u64;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(("size", invalid_params("OEM must be a regular file no larger than 8 MiB")));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).map_err(|error| ("read", invalid_params(format!("OEM read: {error}"))))?;
    if bytes.len() as u64 > limit {
        return Err(("size", invalid_params("OEM exceeds 8 MiB")));
    }
    let sha256 = format!("{:x}", Sha256::digest(&bytes));
    if let Some(expected) = expected {
        if !sha256.eq_ignore_ascii_case(expected) {
            return Err(("sha256", invalid_params("OEM SHA-256 does not match the requested identity")));
        }
    }
    let size = bytes.len();
    let text = String::from_utf8(bytes).map_err(|_| ("utf8", invalid_params("OEM is not UTF-8 text")))?;
    let oem = parse_oem(&text).map_err(|error| ("parse", invalid_params(format!("OEM is not readable ({}): {error}", error.class()))))?;
    let ephemeris =
        oem_ephemeris(&oem).map_err(|error| ("computable", invalid_params(format!("OEM is not computable ({}): {error}", error.class()))))?;
    let object_name = oem.segments.first().map(|segment| segment.object_name.clone()).unwrap_or_default();
    let accelerations = oem.segments.iter().map(|segment| segment.accelerations.iter().filter(|value| value.is_some()).count()).sum();
    Ok(OemFile { path: text_path, sha256, bytes: size, object_name, accelerations, ephemeris })
}

/// The scenario identity of a read file. Runs inside the traced `read_oem_file` callers.
fn oem_source_of(file: &OemFile) -> Result<OemSource, EngineError> {
    let first = file.ephemeris.segments.first().ok_or_else(|| invalid_params("OEM has no segments"))?;
    let last = file.ephemeris.segments.last().ok_or_else(|| invalid_params("OEM has no segments"))?;
    let parts = |epoch: Epoch| epoch.parts().map_err(|error| invalid_params(format!("OEM coverage: {error}")));
    Ok(OemSource {
        path: file.path.clone(),
        sha256: file.sha256.clone(),
        source_kind: OemSource::SOURCE_KIND.to_string(),
        coverage_start_tai: parts(first.useable_start)?,
        coverage_stop_tai: parts(last.useable_stop)?,
        segments: u32::try_from(file.ephemeris.segments.len()).map_err(|_| invalid_params("too many OEM segments"))?,
    })
}

/// One satellite has one dynamical owner, so every segment must share the OEM center.
fn single_center(file: &OemFile) -> Result<BodyId, EngineError> {
    let center = file.ephemeris.segments.first().map(|segment| segment.center).ok_or_else(|| invalid_params("OEM has no segments"))?;
    if file.ephemeris.segments.iter().any(|segment| segment.center != center) {
        return Err(invalid_params("OEM segments name different centers; one satellite needs one center"));
    }
    Ok(center)
}

/// The OEM object name, or the first free `name-N`, when no name is given.
fn unique_name(scenario: &Scenario, base: &str) -> Result<String, EngineError> {
    if base.is_empty() {
        return Err(invalid_params("name: the OEM has no OBJECT_NAME; give a satellite name"));
    }
    (1..=MAX_NAME_SUFFIX)
        .map(|suffix| if suffix == 1 { base.to_string() } else { format!("{base}-{suffix}") })
        .find(|candidate| scenario.object(candidate).is_none())
        .ok_or_else(|| invalid_params("name: no free satellite name; give a satellite name"))
}

fn utc_text(epoch: Epoch) -> Value {
    epoch.to_utc().ok().map(|time| Value::String(time.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())).unwrap_or(Value::Null)
}

/// `object.import.oem`: add one satellite whose orbit source is a CCSDS OEM file. Params: `path`
/// (required), `name` (default: the OEM OBJECT_NAME, made unique) and `sha256` (optional pinned
/// identity the file must match). The scenario time span is not changed. Programmatic calls never
/// open a dialog. Traced through `engine::read_oem_file` and `scenario::Scenario::add_satellite_oem`.
pub(crate) fn cmd_object_import_oem(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    engine.require_scenario()?;
    let path = PathBuf::from(string_param(params, "path")?);
    let expected = match params.get("sha256") {
        Some(value) => Some(value.as_str().ok_or_else(|| invalid_params("sha256: expected a string"))?),
        None => None,
    };
    let requested = match params.get("name") {
        Some(value) => Some(value.as_str().ok_or_else(|| invalid_params("name: expected a string"))?.to_string()),
        None => None,
    };
    let file = read_oem_file(&path, expected)?;
    let center = single_center(&file)?;
    let source = oem_source_of(&file)?;
    let (coverage_start, coverage_stop) = source.coverage()?;
    let scenario = engine.require_scenario()?;
    let name = match requested {
        Some(name) => name,
        None => unique_name(scenario, file.object_name.trim())?,
    };
    let mut warnings = Vec::new();
    if file.accelerations > 0 {
        warnings.push(format!("{} data lines carry accelerations; they are kept in the file but not used", file.accelerations));
    }
    if coverage_stop < scenario.start || coverage_start > scenario.stop {
        warnings.push("OEM coverage does not overlap the scenario time span".to_string());
    }
    let segments: Vec<Value> = file
        .ephemeris
        .segments
        .iter()
        .map(|segment| {
            json!({"method": segment.method.as_str(), "degree": segment.degree, "points": segment.points,
                "sourceFrame": segment.source_frame.as_str(), "states": segment.epochs.len()})
        })
        .collect();
    let time_system = file.ephemeris.time_system.as_str();
    engine.require_scenario_mut()?.add_satellite_oem(&name, center, source.clone(), None)?;
    engine.oem_sources.insert(file.sha256.clone(), Ok(Arc::new(file.ephemeris)));
    engine.prune_oem_sources();
    Ok(json!({
        "object": name,
        "path": source.path,
        "sha256": source.sha256,
        "integrity": "content-matched",
        "sourceKind": OemSource::SOURCE_KIND,
        "center": body_slug(center),
        "timeSystem": time_system,
        "frame": "ICRF",
        "segments": segments,
        "coverage": {"startTai": source.coverage_start_tai, "stopTai": source.coverage_stop_tai,
            "startUtc": utc_text(coverage_start), "stopUtc": utc_text(coverage_stop)},
        "warnings": warnings,
    }))
}

/// `oem.reverify`: re-read every OEM file the scenario references and report each satellite.
pub(crate) fn cmd_oem_reverify(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    engine.require_scenario()?;
    Ok(json!({"sources": engine.verify_oem_sources()}))
}

/// Read one referenced file and check it still has the recorded identity.
fn verify_source(source: &OemSource) -> Result<Arc<OemEphemeris>, String> {
    let file = read_oem_file(Path::new(&source.path), Some(&source.sha256)).map_err(|error| error.to_string())?;
    if oem_source_of(&file).map_err(|error| error.to_string())? != *source {
        return Err("the file no longer has the recorded OEM identity".to_string());
    }
    Ok(Arc::new(file.ephemeris))
}

impl Engine {
    /// Re-read every OEM file the scenario references (each distinct hash once) and replace the
    /// session cache with the results; one status per OEM satellite. Called when a project is
    /// opened and by `oem.reverify`. DEBUG contract `engine::verify_oem_sources`: OEM satellite
    /// count in; verified and unavailable counts out. Names, paths and reasons are never recorded.
    pub(crate) fn verify_oem_sources(&mut self) -> Vec<Value> {
        let satellites: Vec<(String, OemSource)> = self
            .scenario
            .as_ref()
            .map(|scenario| {
                scenario
                    .satellites
                    .iter()
                    .filter_map(|satellite| satellite.orbit_source.oem().map(|source| (satellite.name.clone(), source.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let mut verified: HashMap<String, Result<Arc<OemEphemeris>, String>> = HashMap::new();
        let mut statuses = Vec::with_capacity(satellites.len());
        for (name, source) in &satellites {
            let result = verified.entry(source.sha256.clone()).or_insert_with(|| verify_source(source)).clone();
            statuses.push(match result {
                Ok(_) => json!({"object": name, "sha256": source.sha256, "status": "verified"}),
                Err(reason) => json!({"object": name, "sha256": source.sha256, "status": "unavailable", "reason": reason}),
            });
        }
        let available = verified.values().filter(|result| result.is_ok()).count();
        let unavailable = verified.len() - available;
        self.oem_sources = verified;
        stkcraft_trace::function_result(
            "engine::verify_oem_sources",
            || json!({"input": {"oem_satellites": satellites.len()}, "output": {"verified_files": available, "unavailable_files": unavailable}}),
        );
        statuses
    }

    /// Keep only the cached ephemerides the current scenario references.
    pub(crate) fn prune_oem_sources(&mut self) {
        let referenced: BTreeSet<String> = self
            .scenario
            .as_ref()
            .map(|scenario| {
                scenario.satellites.iter().filter_map(|satellite| satellite.orbit_source.oem().map(|source| source.sha256.clone())).collect()
            })
            .unwrap_or_default();
        self.oem_sources.retain(|sha256, _| referenced.contains(sha256));
    }
}

#[cfg(test)]
#[path = "../unit_tests/oem_import_tests.rs"]
mod oem_import_tests;
