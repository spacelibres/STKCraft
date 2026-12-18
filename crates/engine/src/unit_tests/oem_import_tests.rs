//! `object.import.oem` and OEM satellite states. Every OEM here is synthetic, written by the tests
//! into a temporary directory; no standard example is copied.

use crate::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use stkcraft_formats::ccsds::{MAX_MESSAGE_BYTES, parse_oem};
use stkcraft_formats::oem::oem_ephemeris;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("stkcraft-oem-import-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const LAGRANGE7: &str = "INTERPOLATION = LAGRANGE\nINTERPOLATION_DEGREE = 7\n";

fn sample_engine() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &json!({})).unwrap();
    engine
}

fn epoch_of(engine: &Engine) -> Epoch {
    engine.scenario.as_ref().unwrap().epoch
}

fn satellite_count(engine: &Engine) -> usize {
    engine.scenario.as_ref().unwrap().satellites.len()
}

fn circular(t: f64) -> [f64; 6] {
    let r = 7000.0_f64;
    let n = (398600.4418_f64 / (r * r * r)).sqrt();
    let (s, c) = (n * t).sin_cos();
    [r * c, r * s * 0.8, r * s * 0.6, -r * n * s, r * n * c * 0.8, r * n * c * 0.6]
}

fn stamp(epoch: Epoch, seconds: i64) -> String {
    let at = epoch.checked_add(TimeSpan::from_nanoseconds(i128::from(seconds) * 1_000_000_000)).unwrap();
    at.to_utc().unwrap().format("%Y-%m-%dT%H:%M:%S%.3f").to_string()
}

/// One segment, one data line per minute from the scenario epoch to `last_minute`.
fn oem_text(epoch: Epoch, object: &str, interpolation: &str, last_minute: i64) -> String {
    let mut text = format!(
        "CCSDS_OEM_VERS = 3.0\nCREATION_DATE = {}\nORIGINATOR = SYNTHETIC\nMETA_START\nOBJECT_NAME = {object}\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = {}\nSTOP_TIME = {}\n{interpolation}META_STOP\n",
        stamp(epoch, 0),
        stamp(epoch, 0),
        stamp(epoch, last_minute * 60)
    );
    for minute in 0..=last_minute {
        let [x, y, z, vx, vy, vz] = circular((minute * 60) as f64);
        text.push_str(&format!("{} {x} {y} {z} {vx} {vy} {vz}\n", stamp(epoch, minute * 60)));
    }
    text
}

fn write(dir: &TempDir, name: &str, bytes: &[u8]) -> (String, String) {
    let path = dir.file(name);
    std::fs::write(&path, bytes).unwrap();
    (path.display().to_string(), format!("{:x}", Sha256::digest(bytes)))
}

fn assert_close(actual: stkcraft_math::Vec3, expected: [f64; 3], tolerance: f64) {
    for (a, e) in [actual.x, actual.y, actual.z].into_iter().zip(expected) {
        assert!((a - e).abs() <= tolerance, "{actual:?} vs {expected:?}");
    }
}

#[test]
fn imported_oem_states_are_the_formats_interpolation_inside_coverage_only() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let text = oem_text(epoch, "OEMSAT", LAGRANGE7, 30);
    let (path, sha) = write(&dir, "sat.oem", text.as_bytes());
    let before = satellite_count(&engine);
    let reply = engine.execute("object.import.oem", &json!({"path": path, "sha256": sha})).unwrap();
    assert_eq!(reply["object"], "OEMSAT");
    assert_eq!(reply["center"], "earth");
    assert_eq!(reply["timeSystem"], "UTC");
    assert_eq!(reply["frame"], "ICRF");
    assert_eq!(reply["integrity"], "content-matched");
    assert_eq!(reply["sha256"], sha.as_str());
    assert_eq!(reply["segments"][0]["method"], "LAGRANGE");
    assert_eq!(reply["segments"][0]["points"], 8);
    assert_eq!(reply["segments"][0]["states"], 31);
    assert!(reply["coverage"]["startUtc"].is_string() && reply["coverage"]["stopTai"].is_object());
    assert_eq!(satellite_count(&engine), before + 1);

    let ephemeris = oem_ephemeris(&parse_oem(&text).unwrap()).unwrap();
    for minutes in [0.0, 10.5, 29.75, 30.0] {
        let tai = epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0).unwrap()).unwrap();
        let expected = ephemeris.state_at(tai).unwrap();
        let state = engine.mission_state("OEMSAT", Frame::Icrf, minutes).unwrap();
        assert_eq!((state.frame, state.parent_body), (Frame::Icrf, BodyId::Earth));
        assert_close(state.position, expected.position_km, 1e-9);
        assert_close(state.velocity, expected.velocity_kms, 1e-12);
    }
    let itrf = engine.mission_state("OEMSAT", Frame::Itrf, 10.0).unwrap();
    assert!((itrf.position.norm() - 7000.0).abs() < 1e-3, "rotation keeps the radius: {}", itrf.position.norm());
    // The ITRF velocity equals a 1 s central difference of ITRF positions mid-coverage ...
    let half = 0.5 / 60.0;
    let back = engine.mission_state("OEMSAT", Frame::Itrf, 10.0 - half).unwrap().position;
    let ahead = engine.mission_state("OEMSAT", Frame::Itrf, 10.0 + half).unwrap().position;
    let difference = ahead - back;
    assert_close(itrf.velocity, [difference.x, difference.y, difference.z], 1e-6);
    // ... and, unlike that difference, never needs OEM data outside the coverage.
    for edge in [0.0, 30.0] {
        let state = engine.mission_state("OEMSAT", Frame::Itrf, edge).unwrap();
        assert!((state.velocity.norm() - 7.0).abs() < 0.6, "ITRF speed at the coverage edge: {}", state.velocity.norm());
    }
    for minutes in [30.0 + 1.0 / 60.0, -1.0 / 60.0] {
        let error = engine.mission_state("OEMSAT", Frame::Icrf, minutes).unwrap_err().to_string();
        assert!(error.contains("outside OEM coverage"), "{error}");
    }
    let error = engine.execute("satellite.state", &json!({"name": "OEMSAT", "minutes": 45.0})).unwrap_err().to_string();
    assert!(error.contains("outside OEM coverage"), "{error}");
    assert!(engine.execute("satellite.state", &json!({"name": "OEMSAT", "minutes": 12.0})).is_ok());

    let info = engine.execute("object.info", &json!({"name": "OEMSAT"})).unwrap();
    assert_eq!(info["orbitType"], "oem");
    assert_eq!(info["oem"]["file"], "sat.oem");
    assert_eq!(info["oem"]["sha256"], sha.as_str());
    assert!(!info["oem"].to_string().contains("stkcraft-oem-import"), "only the file name is reported");
    let second = engine.execute("object.import.oem", &json!({"path": path})).unwrap();
    assert_eq!(second["object"], "OEMSAT-2", "a taken OBJECT_NAME gets the next free suffix");
    engine.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(satellite_count(&engine), before + 1);
    assert!(engine.mission_state("OEMSAT", Frame::Icrf, 1.0).is_ok());
}

#[test]
fn refused_imports_leave_the_scenario_unchanged() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let (path, _) = write(&dir, "sat.oem", oem_text(epoch, "OEMSAT", LAGRANGE7, 30).as_bytes());
    let (no_method, _) = write(&dir, "no-method.oem", oem_text(epoch, "OEMSAT", "", 30).as_bytes());
    let (binary, _) = write(&dir, "binary.oem", &[0xff, 0xfe, 0x00, 0x41]);
    let (huge, _) = write(&dir, "huge.oem", &vec![b' '; MAX_MESSAGE_BYTES + 1]);
    let (garbage, _) = write(&dir, "garbage.oem", b"not an orbit ephemeris message\n");
    let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    let undo = engine.undo_len();
    let cases: Vec<(Value, &str)> = vec![
        (json!({"path": path, "sha256": "0".repeat(64)}), "does not match"),
        (json!({"path": path, "sha256": "xyz"}), "64-digit"),
        (json!({"path": path, "sha256": 5}), "sha256"),
        (json!({"path": path, "name": 5}), "name"),
        (json!({"path": dir.file("missing.oem").display().to_string()}), "OEM path"),
        (json!({"path": dir.0.display().to_string()}), "OEM"),
        (json!({"path": format!("{}/../sat.oem", dir.0.display())}), ""),
        (json!({"path": huge}), "8 MiB"),
        (json!({"path": binary}), "UTF-8"),
        (json!({"path": garbage}), "not readable"),
        (json!({"path": no_method}), "missing_interpolation"),
        (json!({}), ""),
    ];
    for (params, text) in &cases {
        let error = engine.execute("object.import.oem", params).unwrap_err().to_string();
        assert!(error.contains(text), "{params}: {error}");
    }
    let existing = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
    assert!(engine.execute("object.import.oem", &json!({"path": path, "name": existing})).is_err());
    assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before, "refusals never change the scenario");
    assert_eq!(engine.undo_len(), undo);
    assert!(Engine::new().execute("object.import.oem", &json!({"path": path})).is_err(), "no scenario");
}

#[test]
fn reopened_projects_verify_the_pinned_file_and_never_fall_back() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let text = oem_text(epoch, "OEMSAT", LAGRANGE7, 30);
    let (path, sha) = write(&dir, "sat.oem", text.as_bytes());
    engine.execute("object.import.oem", &json!({"path": path, "sha256": sha})).unwrap();
    let expected = engine.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap();
    let project = dir.file("mission.stkcraft").display().to_string();
    engine.execute("scenario.save", &json!({"path": project})).unwrap();

    let mut reopened = Engine::new();
    reopened.execute("scenario.load", &json!({"path": project})).unwrap();
    assert_eq!(reopened.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap().position, expected.position);

    std::fs::write(&path, format!("{text}COMMENT changed after import\n")).unwrap();
    let mut tampered = Engine::new();
    tampered.execute("scenario.load", &json!({"path": project})).unwrap();
    let error = tampered.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap_err().to_string();
    assert!(error.contains("OEM file unavailable") && error.contains("SHA-256"), "{error}");
    let status = tampered.execute("oem.reverify", &json!({})).unwrap();
    assert_eq!(status["sources"][0]["status"], "unavailable");
    std::fs::write(&path, &text).unwrap();
    let status = tampered.execute("oem.reverify", &json!({})).unwrap();
    assert_eq!(status["sources"][0]["status"], "verified");
    assert_eq!(tampered.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap().position, expected.position);

    std::fs::remove_file(&path).unwrap();
    let mut missing = Engine::new();
    missing.execute("scenario.load", &json!({"path": project})).unwrap();
    let error = missing.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap_err().to_string();
    assert!(error.contains("OEM file unavailable"), "{error}");

    let mut unverified = Engine::new();
    unverified.scenario = engine.scenario.clone();
    let error = unverified.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap_err().to_string();
    assert!(error.contains("not verified in this session"), "{error}");
}

#[test]
fn reports_and_access_are_refused_outside_coverage_and_work_inside() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let (path, _) = write(&dir, "sat.oem", oem_text(epoch, "OEMSAT", LAGRANGE7, 30).as_bytes());
    engine.execute("object.import.oem", &json!({"path": path})).unwrap();
    engine.execute("object.create.facility", &json!({"name": "GS", "lat": 0.0, "lon": 0.0, "height": 0.0, "body": "earth"})).unwrap();
    let facility = "GS";
    let outside = json!({"kind": "orbit", "target": "OEMSAT", "fromMinutes": 0.0, "toMinutes": 60.0});
    let error = engine.execute("report.generate", &outside).unwrap_err().to_string();
    assert!(error.contains("outside OEM coverage"), "{error}");
    assert!(engine.execute("report.generate", &json!({"kind": "orbit", "target": "OEMSAT", "fromMinutes": 0.0, "toMinutes": 20.0})).is_ok());
    let error = engine
        .execute("access.compute", &json!({"from": facility, "to": "OEMSAT", "startMinutes": 0.0, "stopMinutes": 60.0}))
        .unwrap_err()
        .to_string();
    assert!(error.contains("outside OEM coverage"), "{error}");
    engine
        .execute("access.compute", &json!({"from": facility, "to": "OEMSAT", "startMinutes": 0.0, "stopMinutes": 20.0}))
        .map_err(|error| error.to_string())
        .unwrap();
}

#[test]
fn a_moon_centred_oem_adds_the_moon_host_state_and_sensors_on_oem_satellites_are_refused() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let text = oem_text(epoch, "LUNAR", LAGRANGE7, 30).replace("CENTER_NAME = EARTH", "CENTER_NAME = MOON");
    let (path, _) = write(&dir, "lunar.oem", text.as_bytes());
    let reply = engine.execute("object.import.oem", &json!({"path": path})).unwrap();
    assert_eq!(reply["center"], "moon");
    let tai = epoch.checked_add(TimeSpan::from_seconds_f64(300.0).unwrap()).unwrap();
    let relative = oem_ephemeris(&parse_oem(&text).unwrap()).unwrap().state_at(tai).unwrap();
    let (host, _) = engine.element_host_state(BodyId::Moon, tai).unwrap();
    let state = engine.mission_state("LUNAR", Frame::Icrf, 5.0).unwrap();
    assert_eq!(state.parent_body, BodyId::Moon);
    assert_close(state.position - host.position_km, relative.position_km, 1e-6);
    assert_close(state.velocity - host.velocity_km_s, relative.velocity_kms, 1e-9);
    assert!((state.position - host.position_km).norm() < 8000.0 && state.position.norm() > 300_000.0, "the Moon's position is added");
    assert!(engine.mission_state("LUNAR", Frame::Itrf, 5.0).is_err(), "non-Earth owners are ICRF-only");

    engine.execute("object.create.sensor", &json!({"name": "CAM", "parent": "LUNAR", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 90.0})).unwrap();
    let error = engine.mission_state("CAM", Frame::Icrf, 5.0).unwrap_err().to_string();
    assert!(error.contains("sensors on OEM satellites"), "{error}");
}

#[test]
fn a_time_between_oem_segments_names_the_gap_not_the_whole_coverage() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let mut text = oem_text(epoch, "GAPSAT", LAGRANGE7, 30);
    text.push_str(&format!(
        "META_START\nOBJECT_NAME = GAPSAT\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = {}\nSTOP_TIME = {}\n{LAGRANGE7}META_STOP\n",
        stamp(epoch, 40 * 60),
        stamp(epoch, 60 * 60)
    ));
    for minute in 40..=60 {
        let [x, y, z, vx, vy, vz] = circular((minute * 60) as f64);
        text.push_str(&format!("{} {x} {y} {z} {vx} {vy} {vz}\n", stamp(epoch, minute * 60)));
    }
    let (path, _) = write(&dir, "gap.oem", text.as_bytes());
    engine.execute("object.import.oem", &json!({"path": path})).unwrap();
    assert!(engine.mission_state("GAPSAT", Frame::Icrf, 30.0).is_ok());
    assert!(engine.mission_state("GAPSAT", Frame::Icrf, 40.0).is_ok());
    for minutes in [35.0, 30.0 + 1.0 / 60.0, 40.0 - 1.0 / 60.0] {
        let error = engine.mission_state("GAPSAT", Frame::Icrf, minutes).unwrap_err().to_string();
        assert!(error.contains("no OEM data between segments"), "{error}");
        assert!(error.contains(&stamp(epoch, 30 * 60)) && error.contains(&stamp(epoch, 40 * 60)), "both gap bounds: {error}");
        assert!(!error.contains("outside OEM coverage"), "{error}");
    }
    let error = engine.mission_state("GAPSAT", Frame::Icrf, 61.0).unwrap_err().to_string();
    assert!(error.contains("outside OEM coverage"), "{error}");
    let error = engine
        .execute("report.generate", &json!({"kind": "orbit", "target": "GAPSAT", "fromMinutes": 0.0, "toMinutes": 60.0}))
        .unwrap_err()
        .to_string();
    assert!(error.contains("no OEM data between segments"), "a report across the gap names it: {error}");
}

#[derive(Default)]
struct Capture(Mutex<Vec<Value>>);

impl stkcraft_trace::Sink for Capture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

#[test]
fn oem_import_traces_never_record_paths_or_names() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let (path, sha) = write(&dir, "sat.oem", oem_text(epoch, "SECRET-SAT", LAGRANGE7, 30).as_bytes());
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    engine.execute("object.import.oem", &json!({"path": path, "sha256": sha})).unwrap();
    assert!(engine.mission_state("SECRET-SAT", Frame::Icrf, 3.0).is_ok());
    assert!(engine.mission_state("SECRET-SAT", Frame::Icrf, 90.0).is_err());
    assert!(engine.execute("object.import.oem", &json!({"path": path, "sha256": "0".repeat(64)})).is_err());
    engine.execute("oem.reverify", &json!({})).unwrap();
    drop(guard);
    let records = sink.0.lock().unwrap().clone();
    let named = |function: &str| -> Vec<Value> { records.iter().filter(|record| record["function"] == function).cloned().collect() };
    let reads = named("engine::read_oem_file");
    assert_eq!(reads.len(), 3, "import, refused import and re-verification");
    assert_eq!(reads[0]["output"]["segments"], 1);
    assert_eq!(reads[0]["output"]["states"], 31);
    assert_eq!(reads[0]["output"]["sha256_prefix"], &sha[..12]);
    assert!(reads[0]["error_stage"].is_null());
    assert_eq!(reads[1]["error_stage"], "sha256");
    let states = named("engine::oem_state");
    assert_eq!(states.len(), 2);
    assert!(states[0]["output"]["position_km"].is_array());
    assert!(states[1]["error_class"].is_string());
    let verified = named("engine::verify_oem_sources");
    assert_eq!(verified[0]["output"]["verified_files"], 1);
    for record in &records {
        let text = record.to_string();
        assert!(!text.contains("stkcraft-oem-import") && !text.contains("SECRET-SAT"), "path or name in trace: {text}");
    }
}
