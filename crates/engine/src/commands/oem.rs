//! CCSDS OEM ephemeris import (`object.import.oem`) and re-verification (`oem.reverify`).
//!
//! The scenario stores only the file identity (`OemSource`: canonical path, pinned SHA-256,
//! coverage, segment count and optional user policy). This module reads the file read-only, bounds it, pins its hash, checks
//! it is computable with `stkcraft_formats::oem` and keeps the evaluated ephemeris for the session.
//! A missing or changed file never falls back to another orbit model: the satellite's states are
//! refused with the reason until the original file is back and `oem.reverify` runs.

use crate::*;
use stkcraft_formats::ccsds::{MAX_MESSAGE_BYTES, parse_oem, parse_oem_xml};
use stkcraft_formats::oem::{OemEphemeris, OemInterpolation, oem_ephemeris_with_policy};
use stkcraft_scenario::{OemMethod, OemPolicy, OemSource};

/// Highest numeric suffix tried when the OEM object name is already taken.
const MAX_NAME_SUFFIX: usize = 100;

/// A read, pinned and computable OEM file.
pub(crate) struct OemFile {
    pub(crate) path: String,
    pub(crate) sha256: String,
    pub(crate) bytes: usize,
    pub(crate) object_name: String,
    encoding: &'static str,
    version: String,
    policy: Option<OemPolicy>,
    pub(crate) accelerations: usize,
    pub(crate) ephemeris: OemEphemeris,
}

/// Reject network shares and Windows device paths before any filesystem lookup.
/// This is a lexical preflight. The actual loader still checks the opened file.
pub(crate) fn local_source_path(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    let local = match path.components().next() {
        Some(Component::Prefix(prefix)) => matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)),
        _ => !path.to_str().is_some_and(|text| text.starts_with("//") || text.starts_with(r"\\")),
    };
    stkcraft_trace::function_result("engine::local_source_path", || {
        json!({
            "input":{"path_bytes":path.as_os_str().len()},"output":{"local":local},"error":!local
        })
    });
    local
}

/// Read an OEM file read-only and check it can be computed with. The file must be a regular file of
/// at most `MAX_MESSAGE_BYTES`; when `expected_sha256` is given the bytes must match it.
/// DEBUG contract `engine::read_oem_file`: whether a hash was expected in; byte count, the first 12
/// hex digits of the hash, segment and data-line counts and the time system out, or the failing
/// stage (`sha256`, `path`, `read`, `size`, `utf8`, `parse`, `computable`). Paths, object names
/// and file text are never recorded.
pub(crate) fn read_oem_file(path: &Path, expected: Option<&str>, policy: Option<OemPolicy>) -> Result<OemFile, EngineError> {
    let result: Result<OemFile, (&'static str, EngineError)> = (|| {
        if let Some(expected) = expected {
            if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(("sha256", invalid_params("sha256: expected a 64-digit hexadecimal string")));
            }
        }
        stkcraft_scenario::validate_scenario_path(path).map_err(|error| ("path", EngineError::from(error)))?;
        let refused = || ("path", invalid_params("OEM path must be a local regular file"));
        if !local_source_path(path) {
            return Err(refused());
        }
        let canonical = std::fs::canonicalize(path).map_err(|error| ("path", invalid_params(format!("OEM path: {error}"))))?;
        if !local_source_path(&canonical) {
            return Err(refused());
        }
        // Preflight before opening a possible FIFO. Recheck the actual handle below.
        if !canonical.is_file() {
            return Err(("size", invalid_params("OEM must be a regular file")));
        }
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

        // Pin the complete original bytes. Strip a UTF-8 BOM only for parsing.
        let content = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let xml = content.trim_start().starts_with('<');
        let encoding = if xml { "xml" } else { "kvn" };
        let oem = if xml { parse_oem_xml(content) } else { parse_oem(content) }
            .map_err(|error| ("parse", invalid_params(format!("OEM is not readable ({}): {error}", error.class()))))?;
        let missing = policy.map(|p| {
            (
                match p.method {
                    OemMethod::Linear => OemInterpolation::Linear,
                    OemMethod::Lagrange => OemInterpolation::Lagrange,
                    OemMethod::Hermite => OemInterpolation::Hermite,
                },
                p.degree,
            )
        });
        let ephemeris = oem_ephemeris_with_policy(&oem, missing)
            .map_err(|error| ("computable", invalid_params(format!("OEM is not computable ({}): {error}", error.class()))))?;
        let object_name = oem.segments.first().map(|segment| segment.object_name.clone()).unwrap_or_default();
        let accelerations = oem.segments.iter().map(|segment| segment.accelerations.iter().filter(|value| value.is_some()).count()).sum();
        Ok(OemFile { path: text_path, sha256, bytes: size, object_name, accelerations, ephemeris, encoding, version: oem.version, policy })
    })();
    stkcraft_trace::function_result("engine::read_oem_file", || {
        let file = result.as_ref().ok();
        json!({
            "input": {"expected_sha256": expected.is_some(),"missing_interpolation":policy},
            "output": {
                "encoding":file.map(|f|f.encoding),"frame":"ICRF","units":["km","km/s"],"bytes": file.map(|file| file.bytes),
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

/// The scenario identity of a read file. Runs inside the traced `read_oem_file` callers.
fn oem_source_of(file: &OemFile) -> Result<OemSource, EngineError> {
    let result: Result<OemSource, EngineError> = (|| {
        let first = file.ephemeris.segments.first().ok_or_else(|| invalid_params("OEM has no segments"))?;
        let last = file.ephemeris.segments.last().ok_or_else(|| invalid_params("OEM has no segments"))?;
        let parts = |epoch: Epoch| epoch.parts().map_err(|error| invalid_params(format!("OEM coverage: {error}")));
        Ok(OemSource {
            missing_interpolation: file.policy,
            path: file.path.clone(),
            sha256: file.sha256.clone(),
            source_kind: OemSource::SOURCE_KIND.to_string(),
            coverage_start_tai: parts(first.useable_start)?,
            coverage_stop_tai: parts(last.useable_stop)?,
            segments: u32::try_from(file.ephemeris.segments.len()).map_err(|_| invalid_params("too many OEM segments"))?,
        })
    })();
    stkcraft_trace::function_result(
        "engine::oem_source_of",
        || json!({"input":{"sha256_prefix":file.sha256.get(..12),"segments":file.ephemeris.segments.len(),"missing_interpolation":file.policy},"output":result.as_ref().ok().map(|s|json!({"start_tai":s.coverage_start_tai,"stop_tai":s.coverage_stop_tai})),"error":result.as_ref().err().map(error_class)}),
    );
    result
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
    let result: Result<Value, EngineError> =
        (|| {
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
            let policy = params
                .get("missingInterpolation")
                .map(<OemPolicy as serde::Deserialize>::deserialize)
                .transpose()
                .map_err(|_| invalid_params("missingInterpolation: expected method LINEAR, LAGRANGE or HERMITE and integer degree"))?;
            let file = read_oem_file(&path, expected, policy)?;
            let center = single_center(&file)?;
            let source = oem_source_of(&file)?;
            let (coverage_start, coverage_stop) = source.coverage()?;
            let scenario = engine.require_scenario()?;
            let name = match requested {
                Some(name) => name,
                None => unique_name(scenario, file.object_name.trim())?,
            };
            let mut warnings = Vec::new();
            if file.ephemeris.segments.iter().any(|s| s.method == OemInterpolation::SamplesOnly) {
                warnings.push("Missing interpolation metadata. Only exact sample epochs are available in those segments.".to_string());
            }
            if policy.is_some() {
                warnings.push("User-selected interpolation for segments without a declared method. Physical accuracy unverified.".to_string());
            }
            if file.encoding == "xml" {
                warnings.push("OEM XML subset parsed without XSD validation.".to_string());
            }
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
            let samples=segment.method==OemInterpolation::SamplesOnly;
            let source=if samples{"samplesOnly"}else if segment.user_selected{"user"}else{"file"};
            json!({"method":segment.method.as_str(), "methodSource":source,"degree":(!samples).then_some(segment.degree),"points":segment.points,
                "startTai":segment.start,"stopTai":segment.stop,"useableStartTai":segment.useable_start,"useableStopTai":segment.useable_stop,
                "sourceFrame": segment.source_frame.as_str(), "states": segment.epochs.len()})
        })
        .collect();
            let time_system = file.ephemeris.time_system.as_str();
            engine.require_scenario_mut()?.add_satellite_oem(&name, center, source.clone(), None)?;
            engine.oem_sources.insert(source.clone(), Ok(Arc::new(file.ephemeris)));
            engine.prune_oem_sources();
            Ok(json!({
                "object": name,
                "encoding":file.encoding,"oemVersion":file.version,"missingInterpolation":policy,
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
        })();
    stkcraft_trace::function_result(
        "engine::cmd_object_import_oem",
        || json!({"input":{"pinned":params.get("sha256").is_some(),"user_policy":params.get("missingInterpolation").is_some()},"output":result.as_ref().ok().map(|v|json!({"encoding":v.get("encoding"),"segments":v.get("segments").and_then(Value::as_array).map(Vec::len),"missing_interpolation":v.get("missingInterpolation"),"frame":"ICRF","time_system":v.get("timeSystem")})),"error":result.as_ref().err().map(error_class)}),
    );
    result
}

/// `oem.reverify`: re-read every OEM file the scenario references and report each satellite.
pub(crate) fn cmd_oem_reverify(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    engine.require_scenario()?;
    Ok(json!({"sources": engine.verify_oem_sources()}))
}

/// Read one referenced file and check it still has the recorded identity.
fn verify_source(source: &OemSource, provisioned: Option<&Path>) -> Result<Arc<OemEphemeris>, String> {
    let detached = source.path.strip_prefix(OemSource::DETACHED_PREFIX) == Some(source.sha256.as_str());
    let result: Result<Arc<OemEphemeris>, String> = (|| {
        let path = if detached { provisioned.ok_or("detached OEM source")? } else { Path::new(&source.path) };
        let file = read_oem_file(path, Some(&source.sha256), source.missing_interpolation)
            .map_err(|error| if detached { "provisioned OEM unavailable".into() } else { error.to_string() })?;
        single_center(&file).map_err(|e| e.to_string())?;
        let mut actual = oem_source_of(&file).map_err(|error| error.to_string())?;
        if detached {
            // Only the locator differs. Require the complete scientific identity as before.
            actual.path.clone_from(&source.path);
        }
        if actual != *source {
            return Err("the file no longer has the recorded OEM identity".to_string());
        }
        Ok(Arc::new(file.ephemeris))
    })();
    stkcraft_trace::function_result(
        "engine::verify_source",
        || json!({"input":{"detached":detached,"provisioned":provisioned.is_some(),"sha256_prefix":source.sha256.get(..12).filter(|s|s.bytes().all(|b|b.is_ascii_hexdigit())),"missing_interpolation":source.missing_interpolation},"output":{"verified":result.is_ok()},"error":result.is_err().then_some("unavailable")}),
    );
    result
}

impl Engine {
    /// Re-read every OEM file the scenario references (each distinct identity once) and replace the
    /// session cache with the results; one status per OEM satellite. Called when a project is
    /// opened and by `oem.reverify`. DEBUG contract `engine::verify_oem_sources`: OEM satellite
    /// count in; verified and unavailable counts out. Names, paths and reasons are never recorded.
    pub(crate) fn verify_oem_sources(&mut self) -> Vec<Value> {
        let satellites: Vec<(String, BodyId, OemSource)> = self
            .scenario
            .as_ref()
            .map(|scenario| {
                scenario
                    .satellites
                    .iter()
                    .filter_map(|satellite| satellite.orbit_source.oem().map(|source| (satellite.name.clone(), satellite.body, source.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let mut verified: HashMap<OemSource, Result<Arc<OemEphemeris>, String>> = HashMap::new();
        let mut statuses = Vec::with_capacity(satellites.len());
        for (name, body, source) in &satellites {
            let provisioned = self.project_files.oem.get(source).map(PathBuf::as_path);
            let result = verified.entry(source.clone()).or_insert_with(|| verify_source(source, provisioned)).clone();
            let result = result.and_then(|ephemeris| {
                if ephemeris.segments.first().is_some_and(|segment| segment.center == *body) {
                    Ok(ephemeris)
                } else {
                    Err("OEM center differs from the satellite's body".to_string())
                }
            });
            statuses.push(match result {
                Ok(_) => json!({"object": name, "missingInterpolation":source.missing_interpolation,"sha256": source.sha256, "status": "verified"}),
                Err(reason) => json!({"object": name, "missingInterpolation":source.missing_interpolation,"sha256": source.sha256, "status": "unavailable", "reason": reason}),
            });
        }
        let available = verified.values().filter(|result| result.is_ok()).count();
        let unavailable = verified.len() - available;
        // Reverification can withdraw a state source without editing the scenario.
        // Discard derived windows and trajectories when availability changes.
        let availability_changed = self.oem_sources.len() != verified.len()
            || verified.iter().any(|(hash, result)| self.oem_sources.get(hash).is_none_or(|old| old.is_ok() != result.is_ok()));
        if availability_changed {
            if let Some(scene) = &mut self.scenario {
                scene.invalidate_state_sources();
            }
            self.scenario_revision = self.scenario_revision.saturating_add(1);
        }
        self.oem_sources = verified;
        stkcraft_trace::function_result("engine::verify_oem_sources", || {
            json!({"input": {"oem_satellites": satellites.len()}, "output": {"verified_files": available, "unavailable_files": unavailable,
                "availability_changed":availability_changed}})
        });
        statuses
    }

    /// Check the continuous usable domain before sampling. A fixed grid can miss a
    /// gap shorter than its stride, or hit only nodes of an undeclared model.
    pub(crate) fn check_oem_interval(&self, name: &str, start: f64, stop: f64) -> Result<(), EngineError> {
        let mut prefix = None;
        let mut ids = None;
        let result: Result<(), EngineError> = (|| {
            let scene = self.require_scenario()?;
            let Some(object) = scene.object(name) else { return Ok(()) };
            // Even a grid made entirely of valid nodes does not establish
            // coverage between nodes. Follow the bound parent for sensors.
            let position = match object {
                ObjectRef::Sensor(sensor) => scene.bound_sensor_links(sensor)?.parent,
                terminal => terminal,
            };
            ids = Some((object.id(), position.id()));
            let ObjectRef::Satellite(satellite) = position else { return Ok(()) };
            let Some(source) = satellite.orbit_source.oem() else { return Ok(()) };
            prefix = source.sha256.get(..12).filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()));
            // The ordinary point resolver reports missing files and invalid endpoints.
            let Some(Ok(ephemeris)) = self.oem_sources.get(source) else { return Ok(()) };
            if start >= stop {
                return Ok(());
            }
            let at = |minutes: f64| -> Result<Epoch, ScenarioError> { Ok(scene.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?) };
            let (first, last) = (at(start)?, at(stop)?);
            let (begin, end) = source.coverage()?;
            if first < begin || last > end {
                return Err(invalid_params(format!("outside OEM coverage {}", oem_coverage_text(source))));
            }
            let mut covered = first;
            for segment in &ephemeris.segments {
                if segment.useable_stop <= covered {
                    continue;
                }
                if segment.useable_start > covered {
                    return Err(invalid_params(format!(
                        "no OEM data between segments from {} to {}",
                        oem_utc_text(covered),
                        oem_utc_text(segment.useable_start)
                    )));
                }
                if segment.method == OemInterpolation::SamplesOnly {
                    return Err(invalid_params("missing_interpolation: continuous analysis needs a declared or explicitly selected OEM method"));
                }
                covered = segment.useable_stop;
                if covered >= last {
                    return Ok(());
                }
            }
            Err(invalid_params("outside OEM coverage"))
        })();
        stkcraft_trace::function_result("engine::check_oem_interval", || {
            json!({
                "input":{"object_id":ids.map(|p|p.0),"position_source_id":ids.map(|p|p.1),"sha256_prefix":prefix,"time_scale":"TAI","start_minutes":start,"stop_minutes":stop},
                "output":{"accepted":result.is_ok()},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    /// Keep only the cached ephemerides the current scenario references.
    pub(crate) fn prune_oem_sources(&mut self) {
        let previous = self.oem_sources.len();
        let referenced: std::collections::HashSet<&OemSource> =
            self.scenario.iter().flat_map(|s| &s.satellites).filter_map(|sat| sat.orbit_source.oem()).collect();
        self.oem_sources.retain(|source, _| referenced.contains(source));
        stkcraft_trace::function_result("engine::prune_oem_sources", || {
            json!({
                "input":{"cached":previous,"referenced":referenced.len()},"output":{"retained":self.oem_sources.len()}
            })
        });
    }
}

#[cfg(test)]
#[path = "../unit_tests/oem_import_tests.rs"]
mod oem_import_tests;
