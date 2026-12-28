//! OEM import and state evaluation. Synthetic fixtures exercise contracts and error cases.
//! Only the opt-in pinned_iss test reads external NASA products. No standard example is copied.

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
        "CCSDS_OEM_VERS = 3.0\nCREATION_DATE = {}\nORIGINATOR = SYNTHETIC\nMETA_START\nOBJECT_NAME = {object}\nOBJECT_ID = UNKNOWN\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = {}\nSTOP_TIME = {}\n{interpolation}META_STOP\n",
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
        let fixed = engine.execute("object.state", &json!({"name":"OEMSAT","frame":"bodyfixed","minutes":edge})).unwrap();
        let source = &fixed["stateContext"]["sources"][0];
        assert_eq!(source["kind"], "oem");
        assert_eq!(source["contentSha256"], sha.as_str());
        assert_eq!(fixed["epochTai"], json!(state.identity.epoch_tai));
        assert_eq!(fixed["originNaifId"], 399);
        for (key, component) in [("vx", state.velocity.x), ("vy", state.velocity.y), ("vz", state.velocity.z)] {
            assert_eq!(fixed[key], component);
        }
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
    let (no_method, _) = write(&dir, "no-method.oem", oem_text(epoch, "OEMSAT", "INTERPOLATION = LAGRANGE\n", 30).as_bytes());
    let (binary, _) = write(&dir, "binary.oem", &[0xff, 0xfe, 0x00, 0x41]);
    let (huge, _) = write(&dir, "huge.oem", &vec![b' '; MAX_MESSAGE_BYTES + 1]);
    let (garbage, _) = write(&dir, "garbage.oem", b"not an orbit ephemeris message\n");
    let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    let undo = engine.undo_len();
    let cases: Vec<(Value, &str)> = vec![
        (json!({"path": path, "sha256": "0".repeat(64)}), "does not match"),
        (json!({"path": path, "sha256": "xyz"}), "64-digit"),
        (json!({"path":"//invalid-host/share/satellite.oem"}), "local regular file"),
        (json!({"path": path, "sha256": 5}), "sha256"),
        (json!({"path": path, "name": 5}), "name"),
        (json!({"path": dir.file("missing.oem").display().to_string()}), "OEM path"),
        (json!({"path": dir.0.display().to_string()}), "OEM"),
        (json!({"path": format!("{}/../sat.oem", dir.0.display())}), ""),
        (json!({"path": huge}), "8 MiB"),
        (json!({"path": binary}), "UTF-8"),
        (json!({"path": garbage}), "not readable"),
        (json!({"path": no_method}), "missing_degree"),
        (json!({"path":path,"missingInterpolation":{"method":"LINEAR","degree":1}}), "unused_interpolation"),
        (json!({"path":path,"missingInterpolation":{"method":"HERMITE","degree":1.5}}), "missingInterpolation"),
        (json!({"path":path,"missingInterpolation":{"method":"AUTO","degree":3}}), "missingInterpolation"),
        (json!({"path":path,"missingInterpolation":{"method":"LAGRANGE","degree":3,"other":true}}), "missingInterpolation"),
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
fn portable_references_are_not_local_file_names() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let (path, sha) = write(&dir, "orbit.oem", oem_text(epoch_of(&engine), "PORTABLE", LAGRANGE7, 10).as_bytes());
    engine.execute("object.import.oem", &json!({"path":path,"sha256":sha})).unwrap();
    let OrbitSource::Oem(source) = &mut engine.scenario.as_mut().unwrap().satellites.last_mut().unwrap().orbit_source else { panic!("expected OEM") };
    source.path = format!("unbound-oem-{sha}");
    let sink = Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(sink.clone());
    let status = engine.execute("oem.reverify", &json!({})).unwrap();
    assert_eq!(status["sources"][0]["status"], "unavailable");
    assert!(!sink.0.lock().unwrap().iter().any(|row| row["function"] == "engine::read_oem_file"));
}

#[test]
fn project_snapshot_enforces_oem_budget_for_in_memory_edits() {
    let dir = TempDir::new();
    let mut original = sample_engine();
    let (path, sha) = write(&dir, "orbit.oem", oem_text(epoch_of(&original), "PIN", LAGRANGE7, 15).as_bytes());
    for i in 0..=stkcraft_scenario::MAX_OEM_SOURCES {
        original.execute("object.import.oem", &json!({"path":path,"sha256":sha,"name":format!("Pin{i}")})).unwrap();
    }
    let mut scene = original.scenario.take().unwrap();
    // Rust callers can edit public satellite fields after the last check by the decoder.
    for (i, sat) in scene.satellites.iter_mut().enumerate() {
        if let OrbitSource::Oem(source) = &mut sat.orbit_source {
            source.sha256 = format!("{i:064x}");
            source.path = format!("unbound-oem-{}", source.sha256);
        }
    }
    assert!(Engine::from_project_snapshot(scene, None, None).is_err());
}

#[test]
fn project_snapshot_does_not_guess_between_oem_satellites_or_substitute_eop() {
    let dir = TempDir::new();
    let mut original = sample_engine();
    let (path, sha) = write(&dir, "orbit.oem", oem_text(epoch_of(&original), "MULTI", LAGRANGE7, 15).as_bytes());
    for name in ["FIRST", "SECOND"] {
        original.execute("object.import.oem", &json!({"path":path,"sha256":sha,"name":name})).unwrap();
    }
    let mut scene = original.scenario.take().unwrap();
    assert!(scene.detach_source_paths().unwrap());
    let mut doc: Value = serde_json::from_slice(&scene.to_json_bytes().unwrap()).unwrap();
    doc["finals2000a"] = json!({"sha256":"c".repeat(64),"allowPredicted":true});
    let detached = Scenario::from_json_bytes(&serde_json::to_vec(&doc).unwrap()).unwrap();
    let file = Some(Path::new(&path));
    let mut engine = Engine::from_project_snapshot(detached, file, file).unwrap();
    assert!(engine.project_files.oem.is_empty());
    for name in ["FIRST", "SECOND"] {
        assert!(engine.mission_state(name, Frame::Icrf, 5.).is_err());
    }
    let (selection, table) = engine.require_scenario().unwrap().daily_eop().unwrap();
    assert!(selection.allow_predicted && table.is_none());
    assert_eq!(selection.sha256, "c".repeat(64));
    assert!(engine.execute("eop.at", &json!({"minutes":5})).is_err());
    // Only the daily file was selected. Protect its location despite the mismatch.
    assert!(engine.check_source_output(Path::new(&path)).is_err());
    engine.execute("scenario.new", &json!({})).unwrap();
    assert!(engine.check_source_output(Path::new(&path)).is_ok());
}

#[test]
fn project_sources_match_by_digest_keep_policy_and_withdraw_only_changed_data() {
    let dir = TempDir::new();
    let mut native = sample_engine();
    let epoch = epoch_of(&native);
    let (a, first) = write(&dir, "private-a.oem", oem_text(epoch, "First", "", 10).as_bytes());
    let (b, second) = write(&dir, "private-b.oem", oem_text(epoch, "Second", LAGRANGE7, 15).as_bytes());
    native.execute("object.import.oem", &json!({"path":a,"name":"Nodes"})).unwrap();
    native.execute("object.import.oem", &json!({"path":a,"name":"Line","missingInterpolation":{"method":"LINEAR","degree":1}})).unwrap();
    for name in ["Third", "Alias"] {
        native.execute("object.import.oem", &json!({"path":b,"name":name})).unwrap();
    }
    let mut scene = native.require_scenario().unwrap().clone();
    assert!(scene.detach_source_paths().unwrap());
    let portable = scene.to_json_bytes().unwrap();
    let files = [(second.as_str(), Path::new(&b)), (first.as_str(), Path::new(&a))];
    let load = |files: &[(&str, &Path)]| Engine::from_project_sources(scene.clone(), ProjectOems::BySha256(files), None).unwrap();
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let mut session = load(&files);
    drop(guard);
    let rows = sink.0.lock().unwrap();
    assert_eq!(rows.iter().filter(|r| r["function"] == "engine::read_oem_file").count(), 3);
    let opened = rows.iter().find(|r| r["function"] == "engine::Engine::from_project_sources").unwrap();
    assert_eq!(opened["input"]["oem_files"], 2);
    assert_eq!(opened["output"]["oem_verified"], 3);
    assert!(!rows.iter().any(|r| r.to_string().contains("private-")));
    assert_eq!(session.require_scenario().unwrap().to_json_bytes().unwrap(), portable);
    assert!(!session.can_undo());
    assert!(session.mission_state("Nodes", Frame::Icrf, 1.5).is_err());
    for name in ["Line", "Third", "Alias"] {
        let state = session.mission_state(name, Frame::Icrf, 1.5).unwrap();
        let before = native.mission_state(name, Frame::Icrf, 1.5).unwrap();
        assert_eq!((state.position, state.velocity), (before.position, before.velocity));
    }
    let partial = load(&files[..1]);
    assert!(partial.mission_state("Nodes", Frame::Icrf, 1.).is_err());
    assert!(partial.mission_state("Alias", Frame::Icrf, 1.).is_ok());
    let swapped = load(&[(first.as_str(), Path::new(&b)), (second.as_str(), Path::new(&a))]);
    assert!(swapped.oem_sources.values().all(Result::is_err));
    session.execute("object.rename", &json!({"name":"Line","newName":"Renamed"})).unwrap();
    session.execute("edit.undo", &json!({})).unwrap();
    session.execute("edit.redo", &json!({})).unwrap();
    std::fs::write(&b, "changed").unwrap();
    let status = session.execute("oem.reverify", &json!({})).unwrap();
    assert!(!status.to_string().contains("private-"));
    // A content mismatch must not turn the operator's input into an output target.
    let output = dir.file("independent.stkcraft");
    let log = Arc::new(Capture::default());
    let tracing = stkcraft_trace::install(log.clone());
    assert!(session.check_source_output(&output).is_ok());
    assert!(session.check_source_output(Path::new(&b)).is_err());
    drop(tracing);
    let log = log.0.lock().unwrap();
    for allowed in [true, false] {
        assert!(log.iter().any(|r| r["function"] == "engine::Engine::check_session_output" && r["output"]["allowed"] == allowed));
    }
    assert!(!log.iter().any(|r| r.to_string().contains("private-")));
    assert!(session.prepare_analysis("report.generate", json!({"kind":"orbit","target":"Renamed","path":b})).is_err());
    assert!(session.execute("scenario.save", &json!({"path":b})).is_err());
    let alias = dir.file("linked.csv");
    std::fs::hard_link(&b, &alias).unwrap();
    let report = json!({"kind":"orbit","target":"Renamed","fromMinutes":0.0,"toMinutes":1.0,"path":alias});
    let other = dir.file("unrelated.csv");
    std::fs::write(&other, b"changed").unwrap();
    assert!(session.execute("report.generate", &json!({"kind":"orbit","target":"Renamed","fromMinutes":0.0,"toMinutes":1.0,"path":other})).is_ok());
    assert!(session.execute("report.generate", &report).is_err());
    assert!(session.prepare_analysis("report.generate", report).is_err());
    assert!(session.check_session_output(&alias).is_err());
    assert_eq!(std::fs::read(&b).unwrap(), b"changed");
    assert!(session.mission_state("Renamed", Frame::Icrf, 1.5).is_ok());
    for name in ["Third", "Alias"] {
        assert!(session.mission_state(name, Frame::Icrf, 1.5).is_err());
    }
    session.execute("scenario.new", &json!({})).unwrap();
    assert!(session.project_files.oem.is_empty());
    assert!(session.check_source_output(Path::new(&b)).is_ok());
}

#[test]
fn project_sources_validate_all_selections_before_reading_only_referenced_files() {
    let dir = TempDir::new();
    let mut native = sample_engine();
    let (a, first) = write(&dir, "private-a.oem", oem_text(epoch_of(&native), "First", LAGRANGE7, 15).as_bytes());
    native.execute("object.import.oem", &json!({"path":a})).unwrap();
    let mut scene = native.scenario.take().unwrap();
    scene.detach_source_paths().unwrap();
    let path = Path::new(&a);
    let valid = (first.as_str(), path);
    let other = "b".repeat(64);
    let uppercase = "F".repeat(64);
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let load = |files: &[(&str, &Path)]| Engine::from_project_sources(scene.clone(), ProjectOems::BySha256(files), None);
    assert!(!local_source_path(Path::new("//example.invalid/share/unused")));
    assert!(local_source_path(path));
    for bad in [
        vec![valid, valid],
        vec![valid, (first.as_str(), Path::new(&dir.0))],
        vec![valid, (other.as_str(), Path::new("host-relative.oem"))],
        vec![valid, (uppercase.as_str(), path)],
        vec![valid, ("short", path)],
        vec![valid; stkcraft_scenario::MAX_OEM_SOURCES + 1],
    ] {
        assert!(load(&bad).is_err());
    }
    let unused = load(&[(other.as_str(), path)]).unwrap();
    assert!(unused.project_files.oem.is_empty());
    assert!(unused.mission_state("First", Frame::Icrf, 1.).is_err());
    drop(guard);
    let rows = sink.0.lock().unwrap();
    assert!(!rows.iter().any(|r| r["function"] == "engine::read_oem_file"));
    assert!(rows.iter().any(|r| r["function"] == "engine::Engine::from_project_sources" && r["error_class"].is_string()));
    assert!(!rows.iter().any(|r| r.to_string().contains("private-")));
}

#[test]
fn project_snapshot_preserves_identity_across_history_and_withdraws_changed_data() {
    let dir = TempDir::new();
    let mut original = sample_engine();
    let text = oem_text(epoch_of(&original), "PORTABLE", LAGRANGE7, 30);
    let (path, sha) = write(&dir, "private-orbit.oem", text.as_bytes());
    original.execute("object.import.oem", &json!({"path":path,"sha256":sha})).unwrap();
    original.execute("scenario.set", &json!({"startMinutes":4,"stopMinutes":10})).unwrap();
    let expected = original.mission_state("PORTABLE", Frame::Icrf, 5.).unwrap();
    let mut scene = original.scenario.take().unwrap();
    let sink = Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(sink.clone());
    let file = Some(Path::new(&path));
    assert!(Engine::from_project_snapshot(scene.clone(), file, None).is_err());
    assert!(scene.detach_source_paths().unwrap());
    assert!(!scene.detach_source_paths().unwrap());
    let portable = scene.to_json_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&portable).contains("private-orbit"));
    assert!(Engine::from_project_snapshot(scene.clone(), Some(Path::new("relative.oem")), None).is_err());
    let unavailable = Engine::from_project_snapshot(scene.clone(), None, None).unwrap();
    assert!(unavailable.mission_state("PORTABLE", Frame::Icrf, 5.).is_err());
    let mut engine = Engine::from_project_snapshot(scene.clone(), file, None).unwrap();
    assert_eq!(engine.minutes, 4.);
    assert!(!engine.can_undo());
    assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), portable);
    assert!(engine.check_source_output(Path::new(&path)).is_err());
    engine.execute("object.rename", &json!({"name":"PORTABLE","newName":"EDITED"})).unwrap();
    for (command, name) in [("edit.undo", "PORTABLE"), ("edit.redo", "EDITED")] {
        engine.execute(command, &json!({})).unwrap();
        let state = engine.mission_state(name, Frame::Icrf, 5.).unwrap();
        assert_eq!(state.position, expected.position);
        assert_eq!(state.velocity, expected.velocity);
    }
    std::fs::write(&path, format!("{text}COMMENT changed\n")).unwrap();
    assert_eq!(engine.execute("oem.reverify", &json!({})).unwrap()["sources"][0]["status"], "unavailable");
    assert!(engine.mission_state("EDITED", Frame::Icrf, 5.).is_err());
    std::fs::write(&path, &text).unwrap();
    engine.execute("scenario.new", &json!({})).unwrap();
    assert!(engine.project_files.oem.is_empty());
    let OrbitSource::Oem(source) = &mut scene.satellites.last_mut().unwrap().orbit_source else { panic!("expected OEM") };
    source.segments += 1;
    let mismatch = Engine::from_project_snapshot(scene.clone(), file, None).unwrap();
    assert!(mismatch.mission_state("PORTABLE", Frame::Icrf, 5.).is_err());
    let OrbitSource::Oem(source) = &mut scene.satellites.last_mut().unwrap().orbit_source else { panic!("expected OEM") };
    source.sha256 = "../bad".into();
    assert!(scene.detach_source_paths().is_err());
    let rows = sink.0.lock().unwrap();
    for (function, field) in [("engine::Engine::from_project_snapshot", "error_class"), ("scenario::Scenario::detach_source_paths", "error")] {
        for failed in [false, true] {
            assert!(rows.iter().any(|row| row["function"] == function && (row[field].is_string() || row[field] == true) == failed));
        }
    }
    assert!(!rows.iter().any(|row| row.to_string().contains("private-orbit")));
}

#[test]
fn reopened_projects_verify_the_pinned_file_and_never_fall_back() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let text = oem_text(epoch, "OEMSAT", LAGRANGE7, 30);
    let (path, sha) = write(&dir, "sat.oem", text.as_bytes());
    engine.execute("object.import.oem", &json!({"path": path, "sha256": sha})).unwrap();
    engine.execute("object.create.sensor", &json!({"name":"Mounted","parent":"OEMSAT","halfAngleDeg":1,"azDeg":0,"elDeg":-90})).unwrap();
    let expected = engine.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap();
    let project = dir.file("mission.stkcraft").display().to_string();
    engine.execute("scenario.save", &json!({"path": project})).unwrap();

    let mut reopened = Engine::new();
    reopened.execute("scenario.load", &json!({"path": project})).unwrap();
    assert_eq!(reopened.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap().position, expected.position);

    std::fs::write(&path, format!("{text}COMMENT changed after import\n")).unwrap();
    let stale = reopened.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap();
    let prior = reopened.mission_state("Mounted", Frame::Icrf, 5.).unwrap();
    assert_eq!(prior.identity.position_source_id, stale.identity.object_id);
    reopened.execute("oem.reverify", &json!({})).unwrap();
    assert!(reopened.mission_state("Mounted", Frame::Icrf, 5.).is_err());
    assert!(
        stkcraft_scenario::resolve_for_body(
            reopened.require_scenario().unwrap(),
            &|_, _, _| Ok(prior.clone()),
            "Mounted",
            Frame::Icrf,
            5.,
            BodyId::Earth
        )
        .is_err()
    );
    assert!(
        stkcraft_scenario::resolve_for_body(
            reopened.require_scenario().unwrap(),
            &|_, _, _| Ok(stale.clone()),
            "OEMSAT",
            Frame::Icrf,
            5.0,
            BodyId::Earth
        )
        .is_err()
    );
    let mut tampered = Engine::new();
    tampered.execute("scenario.load", &json!({"path": project})).unwrap();
    let error = tampered.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap_err().to_string();
    assert!(error.contains("OEM file unavailable") && error.contains("SHA-256"), "{error}");
    let before = tampered.scene_revision();
    let status = tampered.execute("oem.reverify", &json!({})).unwrap();
    assert_eq!(status["sources"][0]["status"], "unavailable");
    assert_eq!(before, tampered.scene_revision());
    std::fs::write(&path, &text).unwrap();
    let status = tampered.execute("oem.reverify", &json!({})).unwrap();
    assert_eq!(status["sources"][0]["status"], "verified");
    assert_ne!(before, tampered.scene_revision());
    let pointing = tampered.execute("sensor.pointing", &json!({"name":"Mounted","minutes":5.})).unwrap();
    assert_eq!(pointing["rollDefined"], true);
    assert!(pointing["stateContext"]["sources"][0]["oemSample"].is_object());
    assert!(tampered.execute("sensor.pointing", &json!({"name":"OEMSAT","minutes":5.})).is_err());
    assert_eq!(tampered.mission_state("OEMSAT", Frame::Icrf, 5.0).unwrap().position, expected.position);
    assert_eq!(tampered.mission_state("Mounted", Frame::Icrf, 5.).unwrap().position, expected.position);

    std::fs::remove_file(&path).unwrap();
    let mut missing = Engine::new();
    missing.execute("scenario.load", &json!({"path": project})).unwrap();
    assert!(missing.execute("sensor.pointing", &json!({"name":"Mounted","minutes":5.})).unwrap_err().to_string().contains("OEM file unavailable"));
    assert!(missing.mission_state("Mounted", Frame::Icrf, 5.).unwrap_err().to_string().contains("OEM file unavailable"));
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
#[ignore = "requires external NAIF naif0012.tls and de440s.bsp"]
fn mission_identity_lunar_oem_rejects_an_old_host_after_kernel_install() {
    // A constructed local offset exercises cache invalidation only. The change
    // of the Moon's host state comes from the pinned external DE440s.
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let text = oem_text(epoch_of(&engine), "LUNAR", LAGRANGE7, 30).replace("CENTER_NAME = EARTH", "CENTER_NAME = MOON");
    let (path, sha) = write(&dir, "lunar.oem", text.as_bytes());
    engine.execute("object.import.oem", &json!({"path":path,"sha256":sha})).unwrap();
    load_naif_kernel(&mut engine, "naif0012.tls");
    let old = engine.mission_state("LUNAR", Frame::Icrf, 5.0).unwrap();
    engine.execute("object.create.facility", &json!({"name":"UNDO-STATION","body":"earth","lat":10,"lon":0,"height":0})).unwrap();
    let check = |e: &Engine, s: &ObjectState| {
        stkcraft_scenario::resolve_for_body(e.require_scenario().unwrap(), &|_, _, _| Ok(s.clone()), "LUNAR", Frame::Icrf, 5.0, BodyId::Moon)
    };
    let previous_edit = engine.mission_state("LUNAR", Frame::Icrf, 5.0).unwrap();
    assert!(check(&engine, &previous_edit).is_ok());
    load_naif_kernel(&mut engine, "de440s.bsp");
    let new_host = engine.mission_state("LUNAR", Frame::Icrf, 5.0).unwrap();
    assert_ne!(new_host.position, previous_edit.position);
    assert!(check(&engine, &previous_edit).is_err());
    assert!(check(&engine, &new_host).is_ok());

    engine.execute("edit.undo", &json!({})).unwrap();
    let current = engine.mission_state("LUNAR", Frame::Icrf, 5.0).unwrap();
    assert_eq!(current.position, new_host.position);
    assert!(check(&engine, &current).is_ok());
    assert!(check(&engine, &old).is_err());

    engine.execute("edit.redo", &json!({})).unwrap();
    // The sample predates the redo but already uses the current DE440s.
    // Kernel invalidation alone cannot make this assertion pass.
    assert!(check(&engine, &new_host).is_err());
    let redone = engine.mission_state("LUNAR", Frame::Icrf, 5.0).unwrap();
    assert_eq!(redone.position, new_host.position);
    assert!(check(&engine, &redone).is_ok());
}

#[test]
fn mission_identity_access_retains_the_oem_mount_and_refuses_extrapolation() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let (path, sha) = write(&dir, "sat.oem", oem_text(epoch_of(&engine), "OEMSAT", LAGRANGE7, 30).as_bytes());
    engine.execute("object.import.oem", &json!({"path":path,"sha256":sha})).unwrap();
    engine.execute("object.create.sensor", &json!({"name":"CAM","parent":"OEMSAT","halfAngleDeg":10,"azDeg":0,"elDeg":90})).unwrap();
    let cam = engine.mission_state("CAM", Frame::Ecef, 1.).unwrap();
    let parent = engine.mission_state("OEMSAT", Frame::Ecef, 1.).unwrap();
    assert_ne!(cam.identity.object_id, parent.identity.object_id);
    assert_eq!(cam.identity.position_source_id, parent.identity.object_id);
    assert!(cam.identity.oem_sample.is_some());
    assert_eq!(cam.identity.oem_sample, parent.identity.oem_sample);
    assert!(cam.identity.check(&parent.identity).is_err());
    for (cmd, args) in [
        ("object.state", json!({"name":"CAM","frame":"ecef","minutes":31})),
        ("access.compute", json!({"from":"CAM","to":"ISS (ZARYA)","startMinutes":1,"stopMinutes":31})),
        ("report.generate", json!({"kind":"access","to":"CAM","from":"ISS (ZARYA)","fromMinutes":1,"toMinutes":31})),
    ] {
        let error = engine.execute(cmd, &args).unwrap_err().to_string();
        assert!(error.contains("outside OEM coverage"), "{cmd} {error}");
    }
}

#[test]
fn a_moon_centred_oem_sensor_preserves_the_mount_owner_and_frame_limits() {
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
    let cam = engine.mission_state("CAM", Frame::Icrf, 5.0).unwrap();
    assert!(engine.execute("sensor.pointing", &json!({"name":"CAM","minutes":5.})).unwrap_err().to_string().contains("non-Earth"));
    assert_eq!(cam.parent_body, BodyId::Moon);
    assert_eq!(cam.identity.position_source_id, state.identity.object_id);
    assert_eq!(cam.position, state.position);
    assert_eq!(cam.velocity, state.velocity);
    assert!(engine.mission_state("CAM", Frame::Itrf, 5.).is_err());
}

#[test]
fn a_time_between_oem_segments_names_the_gap_not_the_whole_coverage() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let mut text = oem_text(epoch, "GAPSAT", LAGRANGE7, 30);
    text.push_str(&format!(
        "META_START\nOBJECT_NAME = GAPSAT\nOBJECT_ID = UNKNOWN\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = {}\nSTOP_TIME = {}\n{LAGRANGE7}META_STOP\n",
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

#[test]
fn exports_cannot_replace_original_oem_or_byte_identical_copies() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let text = oem_text(epoch_of(&engine), "Protected", LAGRANGE7, 10);
    let (path, _) = write(&dir, "keep.oem", text.as_bytes());
    engine.execute("object.import.oem", &json!({"path":path})).unwrap();
    let alias = dir.file("alias.csv");
    std::fs::hard_link(&path, &alias).unwrap();
    for destination in [Path::new(&path), alias.as_path()] {
        for (cmd, params) in [
            ("scenario.save", json!({"path":destination})),
            ("report.generate", json!({"kind":"orbit","target":"Protected","fromMinutes":0,"toMinutes":5,"path":destination})),
            ("report.chart", json!({"kind":"orbit","target":"Protected","fromMinutes":0,"toMinutes":5,"format":"svg","path":destination})),
        ] {
            let err = engine.execute(cmd, &params).unwrap_err().to_string();
            assert!(err.contains("referenced OEM"), "{cmd}: {err}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
    }
    engine.execute("oem.reverify", &json!({})).unwrap();
    assert!(engine.mission_state("Protected", Frame::Icrf, 1.0).is_ok());
    let out = dir.file("real.csv");
    std::fs::write(&out, "previous").unwrap();
    engine.execute("report.generate", &json!({"kind":"orbit","format":"csv","target":"Protected","fromMinutes":0,"toMinutes":5,"path":out})).unwrap();
    assert_ne!(std::fs::read_to_string(out).unwrap(), "previous");
}

#[test]
fn identical_bytes_at_two_paths_are_verified_independently() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let text = oem_text(epoch_of(&engine), "P", LAGRANGE7, 10);
    let (a, _) = write(&dir, "a.oem", text.as_bytes());
    let (b, _) = write(&dir, "b.oem", text.as_bytes());
    for (name, path) in [("A", &a), ("B", &b)] {
        engine.execute("object.import.oem", &json!({"path":path,"name":name})).unwrap();
    }
    std::fs::remove_file(a).unwrap();
    engine.execute("oem.reverify", &json!({})).unwrap();
    assert!(engine.mission_state("A", Frame::Icrf, 1.0).is_err());
    assert!(engine.mission_state("B", Frame::Icrf, 1.0).is_ok());
}

#[test]
fn samples_and_explicit_interpolation_stay_distinct_on_replay() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let text = oem_text(epoch_of(&engine), "Nodes", "", 10);
    let (path, sha) = write(&dir, "a.oem", text.as_bytes());
    let reply = engine.execute("object.import.oem", &json!({"path":path})).unwrap();
    assert_eq!(reply["segments"][0]["methodSource"], "samplesOnly");
    assert!(reply["segments"][0]["degree"].is_null());
    let policy = json!({"method":"HERMITE","degree":3});
    let reply = engine.execute("object.import.oem", &json!({"path":path,"name":"Cubic","missingInterpolation":policy})).unwrap();
    assert_eq!(reply["segments"][0]["methodSource"], "user");
    assert_eq!(reply["sha256"], sha);
    engine.execute("object.import.oem", &json!({"path":path,"name":"Line","missingInterpolation":{"method":"LINEAR","degree":1}})).unwrap();
    engine.execute("edit.undo", &json!({})).unwrap();
    engine.execute("edit.redo", &json!({})).unwrap();
    let project = dir.file("states.stkcraft");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let mut reopened = Engine::new();
    reopened.execute("scenario.load", &json!({"path":project})).unwrap();
    for session in [&mut engine, &mut reopened] {
        assert!(session.mission_state("Nodes", Frame::Icrf, 1.0).is_ok());
        assert!(session.mission_state("Nodes", Frame::Icrf, 1.0 + 1e-9 / 60.0).is_err());
        let line = session.mission_state("Line", Frame::Icrf, 1.5).unwrap();
        let cubic = session.mission_state("Cubic", Frame::Icrf, 1.5).unwrap();
        assert_ne!(line.position, cubic.position);
        let state = |s: &mut Engine, name: &str| s.execute("object.state", &json!({"name":name,"frame":"icrf","minutes":1.0})).unwrap();
        let first = state(session, "Cubic");
        assert_eq!(first["stateContext"]["sources"][0]["oemSample"]["windowSize"], 1);
        assert_eq!(first["stateContext"]["sources"][0]["oemSample"]["model"], policy);
        assert_eq!(cubic.identity.oem_sample.unwrap().window_size, 2);
        assert!(line.identity.oem_sample.unwrap().user_selected);
        let other = state(session, "Line");
        let id = "/stateContext/sources/0/inputSha256";
        assert_ne!(first.pointer(id), other.pointer(id));
        assert_eq!(first.pointer("/stateContext/sources/0/missingInterpolation"), Some(&policy));
        for (cmd, params) in [
            ("access.compute", json!({"from":"Line","to":"Nodes","startMinutes":0,"stopMinutes":3,"stepSeconds":60,"searchMode":"fixed"})),
            ("report.generate", json!({"kind":"orbit","target":"Nodes","fromMinutes":0,"toMinutes":3})),
            ("propagate.track", json!({"name":"Nodes","minutes":3,"step":1})),
        ] {
            let error = session.execute(cmd, &params).unwrap_err().to_string();
            assert!(error.contains("missing_interpolation"), "{error}");
        }
    }
    assert_eq!(std::fs::read(path).unwrap(), text.as_bytes());
}

#[test]
fn xml_content_detection_pins_original_bytes_and_rejects_unsupported_input() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let parsed = parse_oem(&oem_text(epoch_of(&engine), "XML", LAGRANGE7, 9)).unwrap();
    let text = format!("\u{feff}{}", stkcraft_formats::ccsds::write_oem_xml(&parsed).unwrap());
    let (path, sha) = write(&dir, "orbit.txt", text.as_bytes());
    let reply = engine.execute("object.import.oem", &json!({"path":path,"sha256":sha})).unwrap();
    assert_eq!(reply["encoding"], "xml");
    assert_eq!(reply["oemVersion"], "3.0");
    assert_eq!(reply["segments"][0]["methodSource"], "file");
    assert_eq!(reply["segments"][0]["useableStartTai"], reply["coverage"]["startTai"]);
    assert!(engine.mission_state("XML", Frame::Icrf, 1.5).is_ok());
    assert_eq!(std::fs::read(&path).unwrap(), text.as_bytes());
    std::fs::write(&path, text.replace("</ndm>", "")).unwrap();
    let before = engine.undo_len();
    assert!(engine.execute("object.import.oem", &json!({"path":path})).unwrap_err().to_string().contains("not readable"));
    assert_eq!(engine.undo_len(), before);
    engine.execute("edit.undo", &json!({})).unwrap();
    engine.execute("edit.redo", &json!({})).unwrap();
    assert!(engine.mission_state("XML", Frame::Icrf, 1.5).unwrap_err().to_string().contains("unavailable"));
}

#[test]
fn continuous_commands_refuse_even_substep_gaps() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let epoch = epoch_of(&engine);
    let linear = "INTERPOLATION = LINEAR\nINTERPOLATION_DEGREE = 1\n";
    let mut text = oem_text(epoch, "Gap", linear, 1);
    let next = oem_text(epoch.checked_add(TimeSpan::from_nanoseconds(61_000_000_000)).unwrap(), "Gap", linear, 2);
    text.push_str(&next[next.find("META_START").unwrap()..]);
    let (path, _) = write(&dir, "gap.oem", text.as_bytes());
    engine.execute("object.import.oem", &json!({"path":path})).unwrap();
    for minutes in [0.0, 1.0, 2.0, 3.0] {
        assert!(engine.mission_state("Gap", Frame::Icrf, minutes).is_ok());
    }
    let from = "Observer";
    engine.execute("object.create.facility", &json!({"name":from,"lat":0.0,"lon":0.0,"height":0.0,"body":"earth"})).unwrap();
    engine
        .execute(
            "object.create.sensor",
            &json!({"name":"Look","parent":from,"fovType":"cone","halfAngleDeg":40,"boresight":"tracking","target":"Gap"}),
        )
        .unwrap();
    engine.execute("object.create.sensor", &json!({"name":"Mounted","parent":"Gap","halfAngleDeg":1,"azDeg":0,"elDeg":-90})).unwrap();
    for (cmd, params) in [
        ("access.compute", json!({"from":from,"to":"Mounted","startMinutes":0,"stopMinutes":3,"stepSeconds":60,"searchMode":"fixed"})),
        ("report.generate", json!({"kind":"orbit","target":"Mounted","fromMinutes":0,"toMinutes":3,"sampleSeconds":60})),
        ("propagate.track", json!({"name":"Mounted","minutes":3,"step":1})),
        ("propagate.track", json!({"name":"Mounted","fromMinutes":0,"toMinutes":3,"sampleSeconds":60})),
        ("access.compute", json!({"from":from,"to":"Gap","startMinutes":0,"stopMinutes":3,"stepSeconds":60,"searchMode":"fixed"})),
        ("access.compute", json!({"from":"Look","to":"ISS (ZARYA)","startMinutes":0,"stopMinutes":3,"stepSeconds":60,"searchMode":"fixed"})),
        ("report.generate", json!({"kind":"orbit","target":"Gap","fromMinutes":0,"toMinutes":3})),
        ("report.chart", json!({"kind":"orbit","format":"svg","target":"Gap","fromMinutes":0,"toMinutes":3})),
        ("propagate.track", json!({"name":"Gap","minutes":3,"step":1})),
    ] {
        let error = engine.execute(cmd, &params).unwrap_err().to_string();
        assert!(error.contains("no OEM data between segments"), "{cmd} {error}");
    }
    assert!(engine.execute("propagate.track", &json!({"name":"Gap","minutes":1,"step":1})).is_ok());
}

#[test]
fn lunar_fixed_velocity_uses_the_supplied_sample_at_coverage_boundaries() {
    let dir = TempDir::new();
    let mut engine = sample_engine();
    let text = oem_text(epoch_of(&engine), "Luna", "", 2).replace("CENTER_NAME = EARTH", "CENTER_NAME = MOON");
    let (path, _) = write(&dir, "moon.oem", text.as_bytes());
    engine.execute("object.import.oem", &json!({"path":path})).unwrap();
    for t in [0.0, 2.0] {
        let state = engine.mission_state_body_fixed("Luna", t).unwrap();
        // Independent rotational invariants of a circular input. Transport
        // contributes only a tangential velocity. No off-node samples exist.
        assert!((state.position.norm() - 7000.0).abs() < 1e-8);
        assert!(state.position.dot(state.velocity).abs() < 1e-6);
        let expected = (398600.4418_f64 / 7000.0).sqrt();
        let spin_bound = 7000.0 * 13.176_358_15_f64.to_radians() / 86400.0;
        assert!((state.velocity.norm() - expected).abs() <= spin_bound + 1e-7);
        assert_eq!(state.identity.oem_sample.unwrap().window_size, 1);
    }
    assert!(engine.mission_state_body_fixed("Luna", 0.5).is_err());
    let satellite = engine.scenario.as_mut().unwrap().satellites.iter_mut().find(|sat| sat.name == "Luna").unwrap();
    satellite.body = BodyId::Earth;
    let status = engine.execute("oem.reverify", &json!({})).unwrap();
    assert_eq!(status["sources"][0]["status"], "unavailable");
}

/// Pinned NASA ISS trajectory, published 2026-12-18. See the mission foundations
/// plan for both product hashes, the separate ERFA/SciPy check and its limits.
/// The closed-form midpoint identities check the numerical implementation only.
#[test]
#[ignore = "requires the pinned STKCRAFT_ISS_OEM_KVN and STKCRAFT_ISS_OEM_XML files"]
fn pinned_iss_oem_nodes_and_midpoints_in_both_encodings() {
    use std::io::Read;
    use stkcraft_formats::ccsds::{parse_oem_xml, write_oem, write_oem_xml};
    use stkcraft_formats::oem::{OemInterpolation, oem_ephemeris_with_policy};
    for (key, hash, xml) in [
        ("STKCRAFT_ISS_OEM_KVN", "ffc7214b2db8a0b8560c06094478f857a6eed5d98293e9993070e0b84c17c183", false),
        ("STKCRAFT_ISS_OEM_XML", "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad", true),
    ] {
        let path = PathBuf::from(std::env::var_os(key).unwrap_or_else(|| panic!("required input {key}")));
        let mut raw = String::new();
        std::fs::File::open(&path).unwrap().take(MAX_MESSAGE_BYTES as u64 + 1).read_to_string(&mut raw).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(raw.as_bytes())), hash, "wrong external bytes for {key}");
        let message = if xml { parse_oem_xml(&raw) } else { parse_oem(&raw) }.unwrap();
        assert_eq!(parse_oem(&write_oem(&message)).unwrap(), message);
        assert_eq!(parse_oem_xml(&write_oem_xml(&message).unwrap()).unwrap(), message);
        let nodes = oem_ephemeris(&message).unwrap();
        let cubic = oem_ephemeris_with_policy(&message, Some((OemInterpolation::Hermite, 3))).unwrap();
        assert_eq!(nodes.segments.len(), 1);
        let epochs = &nodes.segments[0].epochs;
        assert_eq!(epochs.len(), 5403);
        let mut max = [0.0_f64; 2];
        for epoch in epochs {
            let sample = nodes.state_at(*epoch).unwrap();
            let via_model = cubic.state_at(*epoch).unwrap();
            assert_eq!(sample.position_km, via_model.position_km);
            assert_eq!(sample.velocity_kms, via_model.velocity_kms);
        }
        for pair in epochs.windows(2) {
            let h = pair[1].duration_since(pair[0]).unwrap().seconds_f64();
            let middle = pair[0].checked_add(TimeSpan::from_seconds_f64(h / 2.0).unwrap()).unwrap();
            assert_eq!(nodes.state_at(middle).unwrap_err().class(), "missing_interpolation");
            let left = nodes.state_at(pair[0]).unwrap();
            let right = nodes.state_at(pair[1]).unwrap();
            let sample = cubic.state_at(middle).unwrap();
            for i in 0..3 {
                let (x, y, v, w) = (left.position_km[i], right.position_km[i], left.velocity_kms[i], right.velocity_kms[i]);
                let p = (x + y) / 2.0 + h * (v - w) / 8.0;
                let d = 1.5 * (y - x) / h - (v + w) / 4.0;
                assert!(p.is_finite() && d.is_finite() && sample.position_km[i].is_finite() && sample.velocity_kms[i].is_finite());
                max[0] = max[0].max((sample.position_km[i] - p).abs());
                max[1] = max[1].max((sample.velocity_kms[i] - d).abs());
            }
        }
        assert!(max[0] <= 1e-7 && max[1] <= 1e-9, "midpoint differences in km and km/s {max:?}");
        let high = oem_ephemeris_with_policy(&message, Some((OemInterpolation::Lagrange, 63))).unwrap();
        let first_midpoint = epochs[0].checked_add(TimeSpan::from_seconds_f64(120.0).unwrap()).unwrap();
        assert_eq!(high.state_at(first_midpoint).unwrap_err().class(), "ill_conditioned");
        let high = oem_ephemeris_with_policy(&message, Some((OemInterpolation::Hermite, 63))).unwrap();
        let near_end = epochs.last().unwrap().checked_add(TimeSpan::from_nanoseconds(-1_000_000)).unwrap();
        assert_eq!(high.state_at(near_end).unwrap_err().class(), "ill_conditioned");
        assert!(cubic.state_at(near_end).is_ok());
        println!("{key}: 5403 nodes / 5402 midpoints, max |delta| = {} km and {} km/s", max[0], max[1]);
    }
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
