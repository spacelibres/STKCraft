use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use stkcraft_scenario::{MAX_SCENARIO_BYTES, SCENARIO_POLICY_VERSION};

const L1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
const L2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";
static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

fn sample_engine() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn with_all_objects() -> Engine {
    let mut engine = sample_engine();
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
    engine.execute("object.create.target", &json!({"body": "earth", "name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1})).unwrap();
    engine
        .execute("object.create.sensor", &json!({"name": "SENSOR-1", "parent": "STATION", "halfAngleDeg": 45.0, "azDeg": 10.0, "elDeg": 5.0}))
        .unwrap();
    engine
}

fn first_satellite(engine: &Engine) -> String {
    engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-engine-m1-{}-{}", std::process::id(), TEST_COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn object_value<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
    list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name))
}

#[test]
fn sample_info_and_list_are_compatible() {
    let mut engine = sample_engine();
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert!(info.get("objects").and_then(Value::as_array).is_some());
    assert!(info.get("epoch").and_then(Value::as_str).is_some());
    assert!(info.get("policyId").and_then(Value::as_str).is_some());
    assert!(info.get("objectCount").and_then(Value::as_u64).is_some());
    let list = engine.execute("object.list", &Value::Null).unwrap();
    let objects = list.get("objects").and_then(Value::as_array).expect("objects");
    assert_eq!(list.get("count").and_then(Value::as_u64), Some(objects.len() as u64));
    assert!(objects.iter().any(|object| object.get("kind").and_then(Value::as_str) == Some("satellite")));
    assert!(objects.iter().all(|object| object.get("type").and_then(Value::as_str).is_some()));
    assert!(list.get("policyVersion").and_then(Value::as_u64).is_some());
}

#[test]
fn state_works_in_km_by_default() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let state = engine.execute("satellite.state", &json!({"name": name, "minutes": 1.0})).unwrap();
    assert!(state.get("x").and_then(Value::as_f64).is_some());
    assert_eq!(state.get("unit").and_then(Value::as_str), Some("km"));
}

#[test]
fn create_all_object_kinds_and_reject_bad_input() {
    let mut engine = with_all_objects();
    let list = engine.execute("object.list", &Value::Null).unwrap();
    let station = object_value(&list, "STATION").expect("station");
    assert_eq!(station.get("kind").and_then(Value::as_str), Some("facility"));
    assert_eq!(station.get("latDeg").and_then(Value::as_f64), Some(10.0));
    let sensor = object_value(&list, "SENSOR-1").expect("sensor");
    assert_eq!(sensor.get("kind").and_then(Value::as_str), Some("sensor"));
    assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("STATION"));
    assert_eq!(sensor.get("halfAngleDeg").and_then(Value::as_f64), Some(45.0));

    assert!(engine.execute("object.create.facility", &json!({"body": "earth", "name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0})).is_err());
    assert!(engine.execute("object.create.facility", &json!({"body": "earth", "name": "BAD", "lat": 91.0, "lon": 0.0, "height": 0.0})).is_err());
    assert!(engine.execute("object.create.target", &json!({"body": "earth", "name": "T", "lat": 0.0, "lon": 0.0, "height": "high"})).is_err());
    assert!(
        engine
            .execute("object.create.sensor", &json!({"name": "S", "parent": "TARGET-1", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
            .is_err()
    );
    assert!(
        engine.execute("object.create.sensor", &json!({"name": "S", "parent": "STATION", "halfAngleDeg": 0.0, "azDeg": 0.0, "elDeg": 0.0})).is_err()
    );
    assert!(engine.execute("object.create.satellite", &json!({"body": "earth", "name": "SAT-X", "tle": [L1, L2]})).is_ok());
    assert!(engine.execute("object.create.satellite", &json!({"body": "earth", "name": "SAT-X", "tle": [L1, L2]})).is_err());
}

#[test]
fn rename_updates_sensor_parent_and_rejects_duplicates() {
    let mut engine = with_all_objects();
    engine.execute("object.rename", &json!({"name": "STATION", "newName": "STATION-2"})).unwrap();
    let list = engine.execute("object.list", &Value::Null).unwrap();
    let sensor = object_value(&list, "SENSOR-1").expect("sensor");
    assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("STATION-2"));
    assert!(object_value(&list, "STATION").is_none());
    assert!(engine.execute("object.rename", &json!({"name": "TARGET-1", "newName": "STATION-2"})).is_err());
    assert!(engine.execute("object.rename", &json!({"name": "NOPE", "newName": "X"})).is_err());
    assert!(engine.execute("object.rename", &json!({"name": "STATION-2", "newName": "bad/name"})).is_err());
}

#[test]
fn remove_and_delete_keep_m0_shape() {
    let mut engine = with_all_objects();
    assert!(
        engine
            .execute("object.create.sensor", &json!({"name": "SENSOR-2", "parent": "TARGET-1", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
            .is_err()
    );
    let removed = engine.execute("object.remove", &json!({"name": "STATION"})).unwrap();
    let names = removed.get("removed").and_then(Value::as_array).expect("removed");
    assert!(names.iter().any(|name| name.as_str() == Some("STATION")));
    assert!(names.iter().any(|name| name.as_str() == Some("SENSOR-1")));
    assert!(engine.execute("object.remove", &json!({"name": "STATION"})).is_err());

    let name = first_satellite(&engine);
    engine.execute("object.create.sensor", &json!({"name": "SENSOR-3", "parent": name, "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0})).unwrap();
    let deleted = engine.execute("object.delete", &json!({"name": name})).unwrap();
    assert_eq!(deleted.get("deleted").and_then(Value::as_str), Some(name.as_str()));
    assert!(deleted.get("objectCount").and_then(Value::as_u64).is_some());
    assert!(engine.execute("object.delete", &json!({})).is_err());
}

#[test]
fn units_set_converts_positions_and_heights() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let km_state = engine.execute("satellite.state", &json!({"name": name, "minutes": 0.0})).unwrap();
    let x_km = km_state.get("x").and_then(Value::as_f64).expect("x");
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "STATION", "lat": 1.0, "lon": 2.0, "height": 1.0})).unwrap();
    let set = engine.execute("units.set", &json!({"lengthUnit": "mi"})).unwrap();
    assert_eq!(set.get("lengthUnit").and_then(Value::as_str), Some("mi"));
    let mi_state = engine.execute("satellite.state", &json!({"name": name, "minutes": 0.0})).unwrap();
    let x_mi = mi_state.get("x").and_then(Value::as_f64).expect("x");
    assert!((x_mi - x_km * 0.621_371_192_237_334).abs() < 1e-6);
    assert_eq!(mi_state.get("unit").and_then(Value::as_str), Some("mi"));

    let list = engine.execute("object.list", &Value::Null).unwrap();
    assert_eq!(list.get("lengthUnit").and_then(Value::as_str), Some("mi"));
    let station = object_value(&list, "STATION").expect("station");
    let height = station.get("height").and_then(Value::as_f64).expect("height");
    assert!((height - 0.621_371_192_237_334).abs() < 1e-6);
    assert!(engine.execute("units.set", &json!({"lengthUnit": "parsec"})).is_err());
    assert_eq!(engine.execute("units.set", &json!({"lengthUnit": "nmi"})).unwrap().get("lengthUnit").and_then(Value::as_str), Some("nmi"));
    assert!(engine.execute("units.set", &json!({"lengthUnit": "nm"})).is_err());
}

#[test]
fn time_format_changes_info_output() {
    let mut engine = sample_engine();
    let iso = engine.execute("scenario.info", &Value::Null).unwrap();
    let iso_epoch = iso.get("epoch").and_then(Value::as_str).expect("iso epoch");
    assert!(iso_epoch.contains('T'));
    assert!(iso_epoch.ends_with('Z'));

    let utcg = engine.execute("time.format", &json!({"format": "utcg"})).unwrap();
    assert_eq!(utcg.get("timeFormat").and_then(Value::as_str), Some("utcg"));
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    let text = info.get("epoch").and_then(Value::as_str).expect("utcg epoch");
    assert!(text.contains(' ') && !text.contains('T'));

    let jd = engine.execute("time.format", &json!({"format": "jd"})).unwrap();
    let jd_value = jd.get("epoch").and_then(Value::as_str).expect("jd").parse::<f64>().expect("jd number");
    assert!(jd_value > 2_400_000.0 && jd_value < 3_000_000.0);
    let mjd = engine.execute("time.format", &json!({"format": "mjd"})).unwrap();
    let mjd_value = mjd.get("epoch").and_then(Value::as_str).expect("mjd").parse::<f64>().expect("mjd number");
    assert!(mjd_value > 50_000.0 && mjd_value < 100_000.0);
    assert!(engine.execute("time.format", &json!({"format": "nope"})).is_err());
}

#[test]
fn undo_redo_sequence_and_redo_clearing() {
    let mut engine = sample_engine();
    assert!(!engine.can_undo());
    assert!(engine.execute("edit.undo", &Value::Null).is_err());
    assert!(engine.execute("edit.redo", &Value::Null).is_err());
    let before = engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects());
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    assert_eq!(engine.undo_len(), 1);
    let undo = engine.execute("edit.undo", &Value::Null).unwrap();
    assert_eq!(undo.get("undone").and_then(Value::as_bool), Some(true));
    assert_eq!(engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()), before);
    assert!(engine.can_redo());
    engine.execute("edit.redo", &Value::Null).unwrap();
    assert_eq!(engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()), before + 1);
    engine.execute("edit.undo", &Value::Null).unwrap();
    assert!(engine.can_redo());
    engine.execute("object.create.target", &json!({"body": "earth", "name": "T", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    assert!(!engine.can_redo(), "a new edit clears redo");
    while engine.can_undo() {
        engine.execute("edit.undo", &Value::Null).unwrap();
    }
    assert!(engine.execute("edit.undo", &Value::Null).is_err());
    assert_eq!(engine.undo_len(), 0);
    assert!(engine.can_redo());
}

#[test]
fn undo_stack_is_capped_at_fifty() {
    let mut engine = sample_engine();
    for index in 0..55 {
        engine
            .execute("object.create.target", &json!({"body": "earth", "name": format!("TARGET-{index}"), "lat": 0.0, "lon": 0.0, "height": 0.0}))
            .unwrap();
    }
    assert_eq!(engine.undo_len(), 50);
    for _ in 0..50 {
        engine.execute("edit.undo", &Value::Null).unwrap();
    }
    assert!(engine.execute("edit.undo", &Value::Null).is_err());
}

#[test]
fn v1_load_rejects_and_preserves_file() {
    let dir = temp_dir();
    let v1_path = dir.join("legacy.stkcraft");
    let v2_path = dir.join("migrated.stkcraft");
    let legacy = format!(
        "{{\"schemaVersion\":1,\"name\":\"Legacy\",\"epochTai\":0.0,\"startTai\":0.0,\"stopTai\":60.0,\"satellites\":[{{\"name\":\"LEGACY-SAT\",\"color\":[1,2,3],\"tle\":[\"{}\",\"{}\"]}}]}}",
        L1, L2
    );
    std::fs::write(&v1_path, legacy).unwrap();
    let mut engine = Engine::new();
    let before = std::fs::read(&v1_path).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": v1_path.display().to_string()})).is_err());
    assert_eq!(std::fs::read(&v1_path).unwrap(), before);
    assert!(!v2_path.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn save_load_preserves_all_kinds_and_policy() {
    let dir = temp_dir();
    let path = dir.join("mission.stkcraft");
    let mut engine = with_all_objects();
    let before = engine.execute("object.list", &Value::Null).unwrap();
    let saved = engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(saved.get("policyVersion").and_then(Value::as_u64), Some(u64::from(SCENARIO_POLICY_VERSION)));
    let mut loaded = Engine::new();
    let info = loaded.execute("scenario.load", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(info.get("objectCount"), before.get("count"));
    let list = loaded.execute("object.list", &Value::Null).unwrap();
    assert!(object_value(&list, "STATION").is_some());
    assert!(object_value(&list, "SENSOR-1").is_some());
    assert_eq!(list.get("policyId"), before.get("policyId"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn save_load_reject_hostile_files_and_paths() {
    let dir = temp_dir();
    let mut engine = with_all_objects();
    let path = dir.join("valid.stkcraft");
    engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();

    let unknown_kind = text.replace("\"kind\":\"target\"", "\"kind\":\"ufo\"");
    std::fs::write(dir.join("kind.stkcraft"), unknown_kind).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": dir.join("kind.stkcraft").display().to_string()})).is_err());

    let bad_parent = text.replace("\"parent\":\"STATION\"", "\"parent\":\"NOPE\"");
    std::fs::write(dir.join("parent.stkcraft"), bad_parent).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": dir.join("parent.stkcraft").display().to_string()})).is_err());

    let unknown_version = text.replace("\"schemaVersion\":12", "\"schemaVersion\":99");
    std::fs::write(dir.join("version.stkcraft"), unknown_version).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": dir.join("version.stkcraft").display().to_string()})).is_err());

    let escape = dir.join("..").join("escape.stkcraft");
    assert!(engine.execute("scenario.save", &json!({"path": escape.display().to_string()})).is_err());
    assert!(engine.execute("scenario.load", &json!({"path": escape.display().to_string()})).is_err());

    let huge = dir.join("huge.stkcraft");
    std::fs::File::create(&huge).unwrap().set_len(MAX_SCENARIO_BYTES + 1).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": huge.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unknown_command_and_time_set_still_work() {
    let mut engine = Engine::new();
    assert!(engine.execute("nope.nope", &Value::Null).is_err());
    assert!(engine.execute("satellite.state", &json!({"name": "x"})).is_err());
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let set = engine.execute("time.set", &json!({"minutes": 2.5})).unwrap();
    assert_eq!(set.get("minutes").and_then(Value::as_f64), Some(2.5));
    assert!(engine.execute("time.set", &json!({"minutes": "x"})).is_err());
}

#[test]
fn report_generate_orbit_txt_csv_and_file() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let report =
        engine.execute("report.generate", &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "txt"})).unwrap();
    assert_eq!(report.get("kind").and_then(Value::as_str), Some("orbit"));
    assert_eq!(report.get("format").and_then(Value::as_str), Some("txt"));
    assert_eq!(report.get("count").and_then(Value::as_u64), Some(11));
    let content = report.get("content").and_then(Value::as_str).unwrap();
    assert!(content.contains("minutes"));
    assert!(content.contains("x_km"));

    let csv =
        engine.execute("report.generate", &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "csv"})).unwrap();
    let content = csv.get("content").and_then(Value::as_str).unwrap();
    assert!(
        content
            .strip_prefix("# EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)\n")
            .is_some_and(|rest| rest.starts_with("minutes,")),
        "zero-EOP comment line, then the header: {}",
        content
    );

    let dir = temp_dir();
    let path = dir.join("orbit.csv");
    let written = engine
        .execute(
            "report.generate",
            &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "csv", "path": path.display().to_string()}),
        )
        .unwrap();
    assert!(written.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
    let stored = std::fs::read_to_string(&path).unwrap();
    assert!(
        stored
            .strip_prefix("# EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)\n")
            .is_some_and(|rest| rest.starts_with("minutes,")),
        "zero-EOP comment line, then the header: {}",
        stored
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn command_entry_points_match_the_mission_state_service() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "GS", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    let minutes = 12.5;
    let state = engine.execute("object.state", &json!({"name": name, "frame": "icrf", "minutes": minutes})).unwrap();
    let computed = engine.execute("access.compute", &json!({"from": "GS", "to": name, "startMinutes": 0.0, "stopMinutes": 1440.0})).unwrap();

    let expected = engine.mission_state(&name, Frame::Icrf, minutes).unwrap();
    for (key, value) in [
        ("x", expected.position.x),
        ("y", expected.position.y),
        ("z", expected.position.z),
        ("vx", expected.velocity.x),
        ("vy", expected.velocity.y),
        ("vz", expected.velocity.z),
    ] {
        let actual = state[key].as_f64().unwrap();
        assert!((actual - value).abs() <= 1e-9 * value.abs().max(1.0), "{key}: command {actual} vs mission state {value}");
    }

    let scenario = engine.require_scenario().unwrap();
    let mission = engine.mission_snapshot();
    let request = AccessRequest {
        from: "GS".into(),
        to: name.clone(),
        start_minutes: 0.0,
        stop_minutes: 1440.0,
        step_s: scenario.access.step_seconds,
        tolerance_s: scenario.access.tolerance_seconds,
        constraints: Vec::new(),
    };
    let direct = compute_access_with_resolver(scenario, &request, &|object, frame, at| mission.mission_state(object, frame, at)).unwrap();
    let windows = computed["windows"].as_array().unwrap();
    assert!(!direct.is_empty(), "the sample satellite must pass over the facility within a day");
    assert_eq!(windows.len(), direct.len());
    for (window, reference) in windows.iter().zip(&direct) {
        assert_eq!(window["startMinutes"].as_f64(), Some(reference.start_minutes));
        assert_eq!(window["endMinutes"].as_f64(), Some(reference.stop_minutes));
    }
}

#[test]
fn access_and_orbit_report_never_use_a_saved_tle_for_an_spk_satellite() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-4321);
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"GS", "lat":0.0, "lon":0.0, "height":0.0})).unwrap();
    let access = engine.execute("access.compute", &json!({"from":"GS", "to":name, "startMinutes":0.0, "stopMinutes":1.0})).unwrap_err();
    assert!(access.to_string().contains("SPK"), "{access}");
    let report = engine.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0})).unwrap_err();
    assert!(report.to_string().contains("SPK"), "{report}");
}

#[test]
fn report_generate_access_from_windows_and_compute() {
    let mut engine = sample_engine();
    let report = engine
        .execute(
            "report.generate",
            &json!({"kind": "access", "windows": [{"startMinutes": 1.0, "endMinutes": 3.0}, {"startMinutes": 5.0, "endMinutes": 6.5}]}),
        )
        .unwrap();
    assert_eq!(report.get("count").and_then(Value::as_u64), Some(2));
    let rows = report.get("rows").and_then(Value::as_array).unwrap();
    assert_eq!(rows.first().and_then(|row| row.get(2)).and_then(Value::as_str), Some("2.000"));

    engine.execute("object.create.facility", &json!({"body": "earth", "name": "GS", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    let computed = engine
            .execute(
                "report.generate",
                &json!({"kind": "access", "from": "GS", "to": "ISS (ZARYA)", "fromMinutes": 0.0, "toMinutes": 1440.0, "constraints": [{"type": "elevation", "minElevationDeg": 10.0}]}),
            )
            .unwrap();
    assert!(computed.get("count").and_then(Value::as_u64).unwrap_or(0) > 0, "computed access windows: {computed}");

    let empty = engine.execute("report.generate", &json!({"kind": "access", "windows": []}));
    assert!(empty.is_err());
}

#[test]
fn report_generate_object_and_errors() {
    let mut engine = sample_engine();
    let report = engine.execute("report.generate", &json!({"kind": "object"})).unwrap();
    assert_eq!(report.get("kind").and_then(Value::as_str), Some("object"));
    assert_eq!(report.get("count").and_then(Value::as_u64), Some(2));

    assert!(engine.execute("report.generate", &json!({"kind": "bogus"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind": "orbit"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind": "orbit", "target": "NOPE"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind": "object", "format": "xml"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind": "object", "windows": "x"})).is_err());

    let dir = temp_dir();
    let escape = dir.join("..").join("escape.csv");
    assert!(engine.execute("report.generate", &json!({"kind": "object", "format": "csv", "path": escape.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn report_chart_svg_and_png() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let dir = temp_dir();
    let svg_path = dir.join("orbit.svg");
    let svg = engine
            .execute(
                "report.chart",
                &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "svg", "path": svg_path.display().to_string(), "width": 320, "height": 200}),
            )
            .unwrap();
    assert!(svg.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
    let content = std::fs::read_to_string(&svg_path).unwrap();
    assert!(content.starts_with("<svg"));

    let png_path = dir.join("orbit.png");
    engine
            .execute(
                "report.chart",
                &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "png", "path": png_path.display().to_string(), "width": 320, "height": 200}),
            )
            .unwrap();
    let bytes = std::fs::read(&png_path).unwrap();
    assert_eq!(bytes.get(..8), Some([137, 80, 78, 71, 13, 10, 26, 10].as_slice()));

    assert!(
        engine.execute("report.chart", &json!({"kind": "orbit", "target": name, "format": "jpg", "path": svg_path.display().to_string()})).is_err()
    );
    assert!(
        engine
            .execute("report.chart", &json!({"kind": "orbit", "target": name, "format": "png", "path": png_path.display().to_string(), "width": 0}))
            .is_err()
    );
    assert!(
        engine
            .execute(
                "report.chart",
                &json!({"kind": "orbit", "target": name, "format": "png", "path": png_path.display().to_string(), "width": 5000})
            )
            .is_err()
    );
    assert!(engine.execute("report.chart", &json!({"kind": "object", "format": "svg"})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

fn naif_kernel(name: &str) -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").join(name);
    if path.is_file() { std::fs::canonicalize(&path).ok() } else { None }
}

fn push_i32(bytes: &mut [u8], offset: usize, value: i32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn push_f64(bytes: &mut [u8], offset: usize, value: f64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

/// Minimal SPK type 9 DAF with one segment: target 42 around center 0, et -60..60.
fn synthetic_spk() -> Vec<u8> {
    let mut bytes = vec![0u8; 1024 * 9];
    bytes[0..8].copy_from_slice(b"DAF/SPK ");
    push_i32(&mut bytes, 8, 2);
    push_i32(&mut bytes, 12, 6);
    push_i32(&mut bytes, 76, 2);
    push_f64(&mut bytes, 1024, 0.0);
    push_f64(&mut bytes, 1032, 0.0);
    push_f64(&mut bytes, 1040, 1.0);
    let summary = 1048;
    push_f64(&mut bytes, summary, -60.0);
    push_f64(&mut bytes, summary + 8, 60.0);
    push_i32(&mut bytes, summary + 16, 42);
    push_i32(&mut bytes, summary + 20, 0);
    push_i32(&mut bytes, summary + 24, 1);
    push_i32(&mut bytes, summary + 28, 9);
    push_i32(&mut bytes, summary + 32, 1025);
    push_i32(&mut bytes, summary + 36, 1040);
    let data = 8192;
    let states = [(-60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0), (60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0)];
    let mut word = data;
    for (_, x, y, z, vx, vy, vz) in states {
        for value in [x, y, z, vx, vy, vz] {
            push_f64(&mut bytes, word, value);
            word += 8;
        }
    }
    // NAIF type 9 layout after the states: the epochs, the degree (1) and N (2).
    for value in states.map(|state| state.0).into_iter().chain([1.0, 2.0]) {
        push_f64(&mut bytes, word, value);
        word += 8;
    }
    bytes
}
#[test]
fn kernel_load_list_state_and_orientation() {
    let Some(spk_path) = naif_kernel("de440s.bsp") else {
        return;
    };
    let mut engine = Engine::new();
    let loaded = engine.execute("kernel.load", &fixture_kernel_params((spk_path.display().to_string()).as_ref())).unwrap();
    assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("spk"));
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert_eq!(list.get("count").and_then(Value::as_u64), Some(1));
    let kernel = list.get("kernels").and_then(Value::as_array).and_then(|kernels| kernels.first()).unwrap();
    assert_eq!(kernel.get("kind").and_then(Value::as_str), Some("spk"));
    let segments = kernel.get("segments").and_then(Value::as_array).unwrap();
    assert!(!segments.is_empty());
    assert!(segments.iter().any(|segment| segment.get("target").and_then(Value::as_i64) == Some(3)));

    let Some(pck_path) = naif_kernel("moon_pa_de440_200625.bpc") else {
        return;
    };
    engine.execute("kernel.load", &fixture_kernel_params((pck_path.display().to_string()).as_ref())).unwrap();
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    let kernels = list.get("kernels").and_then(Value::as_array).unwrap();
    let pck = kernels.iter().find(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("pck")).expect("pck kernel");
    let segment = pck.get("segments").and_then(Value::as_array).and_then(|segments| segments.first()).expect("pck segment");
    let body = segment.get("body").and_then(Value::as_i64).expect("body") as i32;
    let frame = segment.get("frame").and_then(Value::as_i64).expect("frame") as i32;
    let start = segment.get("startEt").and_then(Value::as_f64).expect("start");
    let stop = segment.get("stopEt").and_then(Value::as_f64).expect("stop");
    let et = (start + stop) * 0.5;
    let orientation = engine.execute("kernel.orientation", &json!({"body": body, "frame": frame, "et": et})).unwrap();
    assert_eq!(orientation.get("kind").and_then(Value::as_str), Some("pck"));
    let quaternion = orientation.get("quaternion").and_then(Value::as_array).expect("quaternion");
    assert_eq!(quaternion.len(), 4);
    assert!(quaternion.iter().all(|value| value.as_f64().is_some_and(f64::is_finite)));
}

#[test]
fn kernel_state_with_synthetic_spk() {
    let dir = temp_dir();
    let path = dir.join("synthetic.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    let mut engine = Engine::new();
    let loaded = engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("spk"));
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    let segment = list
        .get("kernels")
        .and_then(Value::as_array)
        .and_then(|kernels| kernels.first())
        .and_then(|kernel| kernel.get("segments"))
        .and_then(Value::as_array)
        .and_then(|segments| segments.first())
        .expect("synthetic segment");
    assert_eq!(segment.get("target").and_then(Value::as_i64), Some(42));
    assert_eq!(segment.get("center").and_then(Value::as_i64), Some(0));
    assert_eq!(segment.get("dataType").and_then(Value::as_i64), Some(9));
    let state = engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 0.0})).unwrap();
    let x = state.get("x").and_then(Value::as_f64).expect("x");
    assert!((x - 6950.0).abs() < 1.0, "interpolated x: {x}");
    assert_eq!(state.get("unit").and_then(Value::as_str), Some("km"));
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn kernel_count_limit_rejects_manual_and_prepared_install_atomically() {
    let dir = temp_dir();
    let text_path = dir.join("extra.tls");
    std::fs::write(&text_path, "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
    let spk_path = dir.join("prepared.bsp");
    let bytes = synthetic_spk();
    std::fs::write(&spk_path, &bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let prepared = Engine::prepare_verified_spk(&spk_path, &hash).unwrap();
    let mut engine = Engine::new();
    for index in 0..64 {
        engine.kernels.push(LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: dir.join(format!("existing-{index}")),
            bytes: 1,
            text_sha256: None,
            content_sha256: String::new(),
            data: KernelData::Lsk(Lsk::default()),
        });
    }
    assert!(engine.execute("kernel.load", &json!({"path":text_path})).is_err());
    assert_eq!(engine.kernels.len(), 64);
    assert!(engine.install_verified_spk(prepared).is_err());
    assert_eq!(engine.kernels.len(), 64);
}

#[test]
fn kernel_memory_budget_rejects_overflow_and_leaves_collection_intact() {
    let dir = temp_dir();
    let path = dir.join("extra.tls");
    std::fs::write(&path, "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
    let mut engine = Engine::new();
    engine.kernels.push(LoadedKernel {
        origin: KernelLoadOrigin::Manual,
        path: dir.join("prior"),
        bytes: MAX_KERNEL_RESIDENT_WEIGHT,
        text_sha256: None,
        content_sha256: String::new(),
        data: KernelData::Lsk(Lsk::default()),
    });
    let before = engine.kernels.len();
    let error = engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap_err();
    assert!(error.to_string().contains("memory budget"));
    assert_eq!(engine.kernels.len(), before);
    let overflow = LoadedKernel {
        origin: KernelLoadOrigin::Manual,
        path: dir.join("overflow"),
        bytes: u64::MAX,
        text_sha256: None,
        content_sha256: String::new(),
        data: KernelData::Lsk(Lsk::default()),
    };
    assert!(check_kernel_capacity(&[], &overflow).is_err());
}

#[test]
fn kernel_text_and_meta_files_load() {
    let dir = temp_dir();
    let fk_path = dir.join("frames.tf");
    std::fs::write(&fk_path, "KPL/FK\n\n\\begindata\nFRAME_TEST_FRAME = 99\n").unwrap();
    let lsk_path = dir.join("leapseconds.tls");
    std::fs::write(&lsk_path, "KPL/LSK\n\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
    let mut engine = Engine::new();
    let loaded = engine.execute("kernel.load", &fixture_kernel_params((fk_path.display().to_string()).as_ref())).unwrap();
    assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("fk"));
    let lsk_name = lsk_path.display().to_string();
    let meta_path = dir.join("mission.tm");
    std::fs::write(&meta_path, format!("KPL/MK\n\n\\begindata\nKERNELS_TO_LOAD = ( '{lsk_name}' )\n")).unwrap();
    let loaded = engine.execute("kernel.load", &fixture_kernel_params((meta_path.display().to_string()).as_ref())).unwrap();
    assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("meta"));
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    let kernels = list.get("kernels").and_then(Value::as_array).unwrap();
    assert!(kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("fk")));
    assert!(kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("meta")));
    assert_eq!(loaded["mode"], "metadata-only");
    assert!(!kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("lsk")));
    let count = kernels.len();
    engine.execute("kernel.load", &fixture_kernel_params((lsk_path.display().to_string()).as_ref())).unwrap();
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert_eq!(list.get("count").and_then(Value::as_u64), Some(count as u64 + 1));
    assert!(engine.execute("kernel.load", &json!({"path": lsk_path.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kernel_errors_are_clear() {
    let mut engine = Engine::new();
    let no_spk = engine.execute("kernel.state", &json!({"target": 399, "et": 0.0}));
    assert!(no_spk.is_err());
    assert!(no_spk.unwrap_err().to_string().contains("no SPK kernel loaded"));
    let no_pck = engine.execute("kernel.orientation", &json!({"body": 301, "frame": 1, "et": 0.0}));
    assert!(no_pck.is_err());
    assert!(engine.execute("kernel.orientation", &json!({"frame": 1, "et": 0.0})).is_err());

    let dir = temp_dir();
    let missing = dir.join("missing.bsp");
    assert!(engine.execute("kernel.load", &json!({"path": missing.display().to_string()})).is_err());
    let escape = dir.join("..").join("escape.bsp");
    assert!(engine.execute("kernel.load", &json!({"path": escape.display().to_string()})).is_err());
    assert!(engine.execute("kernel.load", &json!({"path": dir.display().to_string()})).is_err());

    let corrupt = dir.join("corrupt.bsp");
    let mut bytes = b"DAF/SPK ".to_vec();
    bytes.resize(100, 0);
    std::fs::write(&corrupt, bytes).unwrap();
    assert!(engine.execute("kernel.load", &json!({"path": corrupt.display().to_string()})).is_err());
    let text_path = dir.join("notes.txt");
    std::fs::write(&text_path, "not a SPICE kernel\n").unwrap();
    assert!(engine.execute("kernel.load", &json!({"path": text_path.display().to_string()})).is_err());

    let synthetic_path = dir.join("synthetic.bsp");
    std::fs::write(&synthetic_path, synthetic_spk()).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((synthetic_path.display().to_string()).as_ref())).unwrap();
    let unknown = engine.execute("kernel.state", &json!({"target": 999, "center": 0, "et": 0.0}));
    assert!(unknown.is_err());
    assert!(unknown.unwrap_err().to_string().contains("no SPK state"));
    let outside = engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 1.0e12}));
    assert!(outside.is_err());
    assert!(outside.unwrap_err().to_string().contains("outside"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn http_execution_requires_an_explicit_application_service() {
    let mut engine = Engine::new();
    engine.set_ai_enabled(true);
    engine.set_ai_provider(AiProvider::Http);
    engine.set_ai_api_key(Some("fixture-key".into()));
    engine.ai_config_mut().api_key_env = "STKCRAFT_UNSET_SERVICE_TEST_KEY".into();
    engine.ai_config_mut().endpoint = "http://127.0.0.1:1".into();
    let error = engine.execute("ai.ask", &json!({"question":"fixture", "consent":true})).unwrap_err().to_string();
    assert!(error.contains("not installed"), "engine must not construct an HTTP implementation: {error}");
}

#[test]
fn knowledge_commands_are_consistent_with_sources() {
    let mut engine = Engine::new();
    let status = engine.execute("knowledge.status", &Value::Null).unwrap();
    assert_eq!(status.get("schemaVersion").and_then(Value::as_u64), Some(1));
    assert_eq!(status.get("objects").and_then(Value::as_u64), Some(12));
    assert_eq!(status.get("skills").and_then(Value::as_u64), Some(12));
    assert!(status.get("commands").and_then(Value::as_u64).unwrap_or(0) > 20);
    assert!(status.get("formulas").and_then(Value::as_u64).unwrap_or(0) >= 10);
    assert!(status.get("docs").and_then(Value::as_u64).unwrap_or(0) > 10);

    let list = engine.execute("knowledge.list", &Value::Null).unwrap();
    assert_eq!(list.get("objects").and_then(Value::as_array).map(Vec::len), Some(12));
    assert_eq!(list.get("skills").and_then(Value::as_array).map(Vec::len), Some(12));

    let search = engine.execute("knowledge.search", &json!({"query": "satellite", "limit": 5})).unwrap();
    assert!(search.get("total").and_then(Value::as_u64).unwrap_or(0) > 0, "search: {search}");
    assert!(search.get("hits").and_then(Value::as_array).map(|hits| !hits.is_empty()).unwrap_or(false));
    assert!(engine.execute("knowledge.search", &json!({"limit": 5})).is_err());
    assert!(engine.execute("knowledge.search", &json!({"query": "x", "limit": 51})).is_err());

    let skill = engine.execute("knowledge.skill", &json!({"id": "Satellite"})).unwrap();
    assert_eq!(skill.get("objectType").and_then(Value::as_str), Some("Satellite"));
    assert!(skill.get("properties").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
    assert!(skill.get("commands").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
    assert!(skill.get("formulas").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
    assert!(engine.execute("knowledge.skill", &json!({"id": "NOPE"})).is_err());

    let system = engine.execute("knowledge.system", &Value::Null).unwrap();
    assert_eq!(system.get("uri").and_then(Value::as_str), Some("stkcraft://knowledge/system"));
    assert!(system.get("markdown").and_then(Value::as_str).unwrap_or_default().contains("STKCraft system knowledge"));
}

#[test]
fn knowledge_write_and_check_detect_drift() {
    let dir = temp_dir();
    let root = dir.join("knowledge");
    let written = write_knowledge_files(&root).unwrap();
    assert!(written.files > 0);
    assert!(written.bytes > 0);
    assert!(root.join("pack.json").is_file());
    let checked = check_knowledge_files(&root).unwrap();
    assert!(checked.up_to_date, "missing={:?} changed={:?}", checked.missing, checked.changed);

    let pack_path = root.join("pack.json");
    let mut contents = std::fs::read_to_string(&pack_path).unwrap();
    contents.push(' ');
    std::fs::write(&pack_path, contents).unwrap();
    let drifted = check_knowledge_files(&root).unwrap();
    assert!(!drifted.up_to_date);
    assert!(drifted.changed.iter().any(|path| path == "pack.json"));

    std::fs::remove_file(root.join("skills/index.json")).unwrap();
    let missing = check_knowledge_files(&root).unwrap();
    assert!(missing.missing.iter().any(|path| path == "skills/index.json"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scenario_epoch_preserves_subseconds_and_rejects_invalid_leaps() {
    let epoch = parse_scenario_epoch(&json!("2000-01-01T00:00:00.750Z")).unwrap();
    assert_eq!(epoch.tai_nanoseconds(), 750_000_000);
    assert!(parse_scenario_epoch(&json!("2027-12-31T23:59:60Z")).is_err());
}

#[test]
fn scenario_new_creates_an_empty_scenario() {
    let mut engine = sample_engine();
    let info = engine.execute("scenario.new", &json!({"name": "Blank"})).unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some("Blank"));
    let scenario = engine.scenario.as_ref().expect("scenario");
    assert_eq!(scenario.total_objects(), 0);
    assert!(scenario.satellites.is_empty() && scenario.facilities.is_empty() && scenario.targets.is_empty() && scenario.sensors.is_empty());
}

#[test]
fn scenario_set_updates_fields_and_is_undoable() {
    let mut engine = sample_engine();
    let original = engine.execute("scenario.info", &Value::Null).unwrap();
    let original_name = original.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    let info = engine
        .execute(
            "scenario.set",
            &json!({
                "name": "Mission X",
                "epoch": "2026-02-01T00:00:00Z",
                "duration": 120.0,
                "centralBody": "moon",
                "display": {"lengthUnit": "mi", "timeFormat": "utcg"}
            }),
        )
        .unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some("Mission X"));
    assert!(info.get("epoch").and_then(Value::as_str).unwrap_or_default().contains("2026-02-01"));
    assert_eq!(info.get("durationMinutes").and_then(Value::as_f64), Some(120.0));
    assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("moon"));
    assert_eq!(info.get("lengthUnit").and_then(Value::as_str), Some("mi"));
    assert_eq!(info.get("timeFormat").and_then(Value::as_str), Some("utcg"));
    assert_eq!(info.get("minutes").and_then(Value::as_f64), Some(0.0));

    assert_eq!(engine.execute("edit.undo", &Value::Null).unwrap().get("undone").and_then(Value::as_bool), Some(true));
    let undone = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(undone.get("name").and_then(Value::as_str), Some(original_name.as_str()));
    assert_eq!(undone.get("lengthUnit").and_then(Value::as_str), Some("km"));
}

#[test]
fn scenario_set_rejects_invalid_parameters_without_mutating() {
    let mut engine = sample_engine();
    let name = engine.execute("scenario.info", &Value::Null).unwrap().get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    assert!(engine.execute("scenario.set", &json!({})).is_err());
    assert!(engine.execute("scenario.set", &json!({"name": ""})).is_err());
    assert!(engine.execute("scenario.set", &json!({"epoch": "not-a-date"})).is_err());
    assert!(engine.execute("scenario.set", &json!({"duration": -1.0})).is_err());
    assert!(engine.execute("scenario.set", &json!({"centralBody": "phoebe"})).is_err());
    assert!(engine.execute("scenario.set", &json!({"lengthUnit": "parsec"})).is_err());
    assert!(engine.execute("scenario.set", &json!({"timeFormat": "nope"})).is_err());
    assert!(engine.execute("scenario.set", &json!({"display": {"lengthUnit": 5}})).is_err());
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some(name.as_str()), "failed sets must roll back");
}

#[test]
fn object_visibility_can_be_set_queried_and_follows_rename() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let hidden = engine.execute("object.visible", &json!({"name": name, "visible": false})).unwrap();
    assert_eq!(hidden.get("visible").and_then(Value::as_bool), Some(false));
    let queried = engine.execute("object.visible", &json!({"name": name})).unwrap();
    assert_eq!(queried.get("visible").and_then(Value::as_bool), Some(false));

    let list = engine.execute("object.list", &Value::Null).unwrap();
    assert_eq!(object_value(&list, &name).and_then(|object| object.get("visible")).and_then(Value::as_bool), Some(false));
    let info = engine.execute("object.info", &json!({"name": name})).unwrap();
    assert_eq!(info.get("visible").and_then(Value::as_bool), Some(false));

    engine.execute("object.visible", &json!({"name": name, "visible": true})).unwrap();
    assert_eq!(engine.execute("object.visible", &json!({"name": name})).unwrap().get("visible").and_then(Value::as_bool), Some(true));

    assert!(engine.execute("object.visible", &json!({"name": "NOPE"})).is_err());
    assert!(engine.execute("object.visible", &json!({"name": name, "visible": "yes"})).is_err());
    assert!(engine.execute("object.visible", &json!({})).is_err());

    engine.execute("object.visible", &json!({"name": name, "visible": false})).unwrap();
    let new_name = format!("{name}-2");
    engine.execute("object.rename", &json!({"name": name, "newName": new_name})).unwrap();
    assert_eq!(engine.execute("object.visible", &json!({"name": new_name})).unwrap().get("visible").and_then(Value::as_bool), Some(false));
    engine.execute("object.remove", &json!({"name": new_name})).unwrap();
    assert!(engine.execute("object.visible", &json!({"name": new_name})).is_err());
}

#[test]
fn scenario_demo_adds_stations_target_sensor_and_access_settings() {
    let mut engine = sample_engine();
    let sample = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(sample.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
    assert_eq!(sample.get("objectCount").and_then(Value::as_u64), Some(2));

    let demo = engine.execute("scenario.demo", &Value::Null).unwrap();
    assert_eq!(demo.get("name").and_then(Value::as_str), Some("Demo Scenario (historical TLE: 2026-11-08)"));
    assert_eq!(demo.get("objectCount").and_then(Value::as_u64), Some(6));
    let names = demo.get("objects").and_then(Value::as_array).expect("objects");
    for name in ["ISS (ZARYA)", "Goldstone", "Madrid", "Target-A", "Goldstone Sensor"] {
        assert!(names.iter().any(|value| value.as_str() == Some(name)), "demo has {name}");
    }
    assert_eq!(demo.get("canUndo").and_then(Value::as_bool), Some(false));

    let list = engine.execute("object.list", &Value::Null).unwrap();
    let goldstone = object_value(&list, "Goldstone").expect("Goldstone");
    assert_eq!(goldstone.get("kind").and_then(Value::as_str), Some("facility"));
    assert_eq!(goldstone.get("latDeg").and_then(Value::as_f64), Some(35.426));
    assert_eq!(goldstone.get("lonDeg").and_then(Value::as_f64), Some(-116.89));
    let madrid = object_value(&list, "Madrid").expect("Madrid");
    assert_eq!(madrid.get("latDeg").and_then(Value::as_f64), Some(40.537));
    assert_eq!(madrid.get("lonDeg").and_then(Value::as_f64), Some(-4.249));
    let target = object_value(&list, "Target-A").expect("Target-A");
    assert_eq!(target.get("kind").and_then(Value::as_str), Some("target"));
    let sensor = object_value(&list, "Goldstone Sensor").expect("sensor");
    assert_eq!(sensor.get("kind").and_then(Value::as_str), Some("sensor"));
    assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("Goldstone"));
    assert_eq!(sensor.get("fov").and_then(|fov| fov.get("type")).and_then(Value::as_str), Some("cone"));
    assert_eq!(sensor.get("fov").and_then(|fov| fov.get("halfAngleDeg")).and_then(Value::as_f64), Some(45.0));
    assert_eq!(sensor.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
    assert_eq!(sensor.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));

    let access =
        engine.execute("access.compute", &json!({"from": "Goldstone", "to": "ISS (ZARYA)", "startMinutes": 0.0, "stopMinutes": 1.0})).unwrap();
    let settings = engine.execute("access.settings", &Value::Null).unwrap();
    assert_eq!(settings.get("stepSeconds").and_then(Value::as_f64), Some(30.0));
    assert_eq!(settings.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
    assert_eq!(access.get("stepSeconds").and_then(Value::as_f64), Some(30.0));

    let sample_again = engine.execute("scenario.sample", &Value::Null).unwrap();
    assert_eq!(sample_again.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
    assert_eq!(sample_again.get("objectCount").and_then(Value::as_u64), Some(2));
}

#[test]
fn kernel_bodies_lists_each_segment_with_its_source() {
    let mut engine = Engine::new();
    assert!(engine.execute("kernel.bodies", &Value::Null).is_err());
    let dir = temp_dir();
    let first = dir.join("first.bsp");
    let second = dir.join("second.bsp");
    std::fs::write(&first, synthetic_spk()).unwrap();
    std::fs::write(&second, synthetic_spk()).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((first.display().to_string()).as_ref())).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((second.display().to_string()).as_ref())).unwrap();

    let bodies = engine.execute("kernel.bodies", &json!({"et": 0.0})).unwrap();
    assert_eq!(bodies.get("count").and_then(Value::as_u64), Some(2), "each source must remain visible: {bodies}");
    let body = bodies.get("bodies").and_then(Value::as_array).and_then(|bodies| bodies.first()).expect("body");
    assert_eq!(body.get("target").and_then(Value::as_i64), Some(42));
    assert_eq!(body.get("center").and_then(Value::as_i64), Some(0));
    assert_eq!(body.get("dataType").and_then(Value::as_i64), Some(9));
    let x = body.get("x").and_then(Value::as_f64).expect("x");
    assert!((x - 6950.0).abs() < 1.0, "interpolated x: {x}");
    assert_eq!(body.get("unit").and_then(Value::as_str), Some("km"));
    assert!(body.get("kernel").and_then(Value::as_str).unwrap_or_default().ends_with("first.bsp"));
    assert_eq!(body["sha256"], format!("{:x}", Sha256::digest(synthetic_spk())));
    assert_eq!(body["sourceKind"], "user-supplied");
    assert_eq!(body["velocityTimeScale"], "TDB");
    assert_eq!(body["coordinateConvention"], "unverified");

    let without_et = engine.execute("kernel.bodies", &Value::Null).unwrap();
    assert_eq!(without_et.get("count").and_then(Value::as_u64), Some(2));
    let outside = engine.execute("kernel.bodies", &json!({"et": 1000.0}));
    assert!(outside.is_err());
    assert!(outside.unwrap_err().to_string().contains("outside"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn verified_spk_preparation_is_isolated_and_rejects_changed_bytes() {
    let dir = temp_dir();
    let path = dir.join("verified.bsp");
    let data = synthetic_spk();
    std::fs::write(&path, &data).unwrap();
    let expected = format!("{:x}", Sha256::digest(&data));
    let mut engine = Engine::new();
    assert!(Engine::prepare_verified_spk(&path, &"0".repeat(64)).is_err());
    assert_eq!(engine.kernel_generation(), 0);
    let prepared = Engine::prepare_verified_spk(&path, &expected).unwrap();
    assert_eq!(engine.kernel_generation(), 0, "preparation must not mutate the engine");
    engine.install_verified_spk(prepared).unwrap();
    assert_eq!(engine.kernel_generation(), 1);
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert_eq!(list["kernels"][0]["sha256"], expected);
    let state = engine.execute("kernel.state", &json!({"target":42,"center":0,"et":0.0})).unwrap();
    assert!((state["x"].as_f64().unwrap() - 6950.0).abs() < 1.0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manual_spk_background_commit_rejects_stale_and_other_engines() {
    fn is_send<T: Send>() {}
    is_send::<ManualSpkLoad>();
    is_send::<PreparedManualSpk>();
    let dir = temp_dir();
    let path = dir.join("manual.bsp");
    let other = dir.join("managed.bsp");
    let data = synthetic_spk();
    std::fs::write(&path, &data).unwrap();
    std::fs::write(&other, &data).unwrap();
    let hash = format!("{:x}", Sha256::digest(&data));
    let mut engine = Engine::new();
    let ticket = engine.begin_manual_spk_load(&path, &hash).unwrap();
    let prepared = ticket.prepare().unwrap();
    assert_eq!(engine.kernel_generation(), 0);
    let mut foreign = Engine::new();
    assert!(foreign.finish_manual_spk_load(prepared).is_err());
    assert_eq!(foreign.kernel_generation(), 0);
    let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    engine.install_verified_spk(Engine::prepare_verified_spk(&other, &hash).unwrap()).unwrap();
    assert!(matches!(engine.finish_manual_spk_load(prepared), Err(EngineError::StaleKernelLoad)));
    assert_eq!(engine.kernel_generation(), 1);
    let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    let result = engine.finish_manual_spk_load(prepared).unwrap();
    assert_eq!(result["sourceKind"], "user-supplied");
    assert_eq!(result["integrity"], "content-matched");
    assert_eq!(engine.kernel_generation(), 2);
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert_eq!(list["kernels"][1]["loadOrigin"], "user-supplied");
    let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    assert!(engine.finish_manual_spk_load(prepared).is_err());
    assert_eq!(engine.kernel_generation(), 2);
}

#[test]
fn manual_spk_uses_command_transaction_and_rejects_forgery_and_budget() {
    let dir = temp_dir();
    let path = dir.join("manual.bsp");
    let data = synthetic_spk();
    std::fs::write(&path, &data).unwrap();
    let hash = format!("{:x}", Sha256::digest(&data));
    let mut sync = Engine::new();
    let sync_result = sync.execute("kernel.load", &json!({"path": path, "expectedKind":"spk", "sha256": hash})).unwrap();
    let mut background = Engine::new();
    let prepared = background.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    let result = background.finish_manual_spk_load(prepared).unwrap();
    assert_eq!(result, sync_result);
    assert_eq!(background.scenario_revision, sync.scenario_revision);
    let previous = background.scenario_revision;
    assert!(background.execute("kernel.load", &json!({"__preparedManualSpk":true})).is_err());
    let duplicate = background.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    assert!(background.finish_manual_spk_load(duplicate).is_err());
    assert_eq!(background.scenario_revision, previous);
    assert_eq!(background.kernel_generation(), 1);

    let mut full = Engine::new();
    for index in 0..MAX_LOADED_KERNELS {
        full.kernels.push(LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: dir.join(format!("existing-{index}")),
            bytes: 1,
            text_sha256: None,
            content_sha256: String::new(),
            data: KernelData::Lsk(Lsk::default()),
        });
    }
    let prepared = full.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    assert!(full.finish_manual_spk_load(prepared).is_err());
    assert_eq!(full.kernel_generation(), MAX_LOADED_KERNELS);
    assert_eq!(full.scenario_revision, 0);
    assert!(full.prepared_manual_spk.is_none());

    let mut over_budget = Engine::new();
    over_budget.kernels.push(LoadedKernel {
        origin: KernelLoadOrigin::Manual,
        path: dir.join("existing-budget"),
        bytes: MAX_KERNEL_RESIDENT_WEIGHT,
        text_sha256: None,
        content_sha256: String::new(),
        data: KernelData::Lsk(Lsk::default()),
    });
    let prepared = over_budget.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    assert!(over_budget.finish_manual_spk_load(prepared).unwrap_err().to_string().contains("memory budget"));
    assert_eq!(over_budget.kernel_generation(), 1);
    assert_eq!(over_budget.scenario_revision, 0);
    assert!(over_budget.prepared_manual_spk.is_none());
}

#[test]
fn manual_spk_rejects_wrong_bytes_and_type_without_mutation() {
    let dir = temp_dir();
    let path = dir.join("wrong.bsp");
    let bytes = b"KPL/LSK\n";
    std::fs::write(&path, bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(bytes));
    let engine = Engine::new();
    assert!(engine.begin_manual_spk_load(&path, "invalid").is_err());
    assert!(engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().is_err());
    std::fs::write(&path, synthetic_spk()).unwrap();
    assert!(engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().is_err());
    assert_eq!(engine.kernel_generation(), 0);
    assert_eq!(engine.scenario_revision, 0);
}

#[test]
fn managed_duplicate_compares_saved_path_after_file_replacement() {
    let dir = temp_dir();
    let path = dir.join("replaced.bsp");
    let moved = dir.join("original.bsp");
    let bytes = synthetic_spk();
    std::fs::write(&path, &bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let mut engine = Engine::new();
    engine.install_verified_spk(Engine::prepare_verified_spk(&path, &hash).unwrap()).unwrap();
    std::fs::rename(&path, &moved).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let prepared = Engine::prepare_verified_spk(&path, &hash).unwrap();
    assert!(engine.install_verified_spk(prepared).is_err());
    assert_eq!(engine.kernel_generation(), 1);
}

#[test]
fn managed_install_never_overrides_an_existing_manual_spk() {
    let dir = temp_dir();
    let manual = dir.join("a-manual.bsp");
    let managed = dir.join("z-managed.bsp");
    let first = synthetic_spk();
    let mut second = first.clone();
    push_f64(&mut second, 8192, 8000.0);
    push_f64(&mut second, 8192 + 6 * 8, 7900.0);
    std::fs::write(&manual, &first).unwrap();
    std::fs::write(&managed, &second).unwrap();
    let mut engine = Engine::new();
    engine.execute("kernel.load", &fixture_kernel_params(&manual)).unwrap();
    let prepared = Engine::prepare_verified_spk(&managed, &format!("{:x}", Sha256::digest(&second))).unwrap();
    engine.install_verified_spk(prepared).unwrap();
    let state = engine.execute("kernel.state", &json!({"target":42,"center":0,"et":0.0})).unwrap();
    assert!((state["x"].as_f64().unwrap() - 6950.0).abs() < 1.0, "manual must retain priority: {state}");
}

#[test]
fn verified_spk_order_is_independent_of_installation_order() {
    let dir = temp_dir();
    let data = synthetic_spk();
    let digest = format!("{:x}", Sha256::digest(&data));
    let first = dir.join("a.bsp");
    let second = dir.join("b.bsp");
    std::fs::write(&first, &data).unwrap();
    std::fs::write(&second, &data).unwrap();
    let mut engine = Engine::new();
    engine.install_verified_spk(Engine::prepare_verified_spk(&second, &digest).unwrap()).unwrap();
    engine.install_verified_spk(Engine::prepare_verified_spk(&first, &digest).unwrap()).unwrap();
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert!(list["kernels"][0]["path"].as_str().unwrap().ends_with("a.bsp"));
    assert!(list["kernels"][1]["path"].as_str().unwrap().ends_with("b.bsp"));
    assert_eq!(engine.kernel_generation(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn satellite_set_updates_tle_propagation_and_color_then_undoes() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let original = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    let original_line1 = original.orbit_source.tle().unwrap().line1.clone();
    let original_color = original.color;
    let info = engine
        .execute(
            "satellite.set",
            &json!({
                "name": name,
                "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345",
                "propagator": "j2",
                "color": [1, 2, 3]
            }),
        )
        .unwrap();
    assert_eq!(info.get("kind").and_then(Value::as_str), Some("satellite"));
    assert_eq!(info.get("propagator").and_then(Value::as_str), Some("j2"));
    assert_eq!(info.get("colorHex").and_then(Value::as_str), Some("#010203"));
    let satellite = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    assert_eq!(satellite.orbit_source.tle().unwrap().line1, "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999");
    assert_eq!(satellite.orbit_source.tle_model().unwrap().0, Propagator::J2);

    assert_eq!(engine.execute("edit.undo", &Value::Null).unwrap().get("undone").and_then(Value::as_bool), Some(true));
    let undone = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    assert_eq!(undone.orbit_source.tle().unwrap().line1, original_line1);
    assert_eq!(undone.orbit_source.tle_model().unwrap().0, Propagator::Sgp4);
    assert_eq!(undone.color, original_color);
}

#[test]
fn satellite_set_rejects_invalid_input_without_mutating() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let original =
        engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite").orbit_source.tle().unwrap().line1.clone();
    assert!(engine.execute("satellite.set", &json!({})).is_err());
    assert!(engine.execute("satellite.set", &json!({"name": "NOPE"})).is_err());
    assert!(
        engine
            .execute("satellite.set", &json!({"name": name, "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999"}))
            .is_err()
    );
    assert!(
        engine
            .execute("satellite.set", &json!({"name": name, "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345"}))
            .is_err()
    );
    assert!(engine.execute("satellite.set", &json!({"name": name, "tle1": "bad", "tle2": "bad"})).is_err());
    assert!(engine.execute("satellite.set", &json!({"name": name, "propagator": "warp"})).is_err());
    assert!(engine.execute("satellite.set", &json!({"name": name, "color": [300, 0, 0]})).is_err());
    assert!(engine.execute("satellite.set", &json!({"name": name})).is_err());
    let unchanged = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    assert_eq!(unchanged.orbit_source.tle().unwrap().line1, original);
}

#[test]
fn body_constants_use_independent_pck_precedence_and_record_sources() {
    let dir = temp_dir();
    let first = dir.join("first.tpc");
    let second = dir.join("second.tpc");
    std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 398600.5\nBODY399_RADII = ( 3 2 1 )\n").unwrap();
    std::fs::write(&second, "KPL/PCK\n\\begindata\nBODY399_GM = 398601.5\n").unwrap();
    let mut engine = Engine::new();
    engine.execute("kernel.load", &fixture_kernel_params((first.display().to_string()).as_ref())).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((second.display().to_string()).as_ref())).unwrap();
    let constants = engine.body_constants(399).unwrap();
    assert_eq!(constants.radii.as_ref().unwrap().radii_km, [3.0, 2.0, 1.0]);
    assert_eq!(constants.gm.as_ref().unwrap().gm_km3_s2, 398601.5);
    assert_eq!(constants.radii.as_ref().unwrap().source.path, first.canonicalize().unwrap());
    assert_eq!(constants.gm.as_ref().unwrap().source.path, second.canonicalize().unwrap());
    assert_eq!(constants.gm.as_ref().unwrap().source.sha256, "3cce2cae75a3d790c08372be108bed74e3a4cec02411fdbfcd248823fc0d4f64");
    assert_eq!(constants.radii.as_ref().unwrap().source.sha256, "e5c807b973eda1a15dabdb42d06023ab2063da5513700326dd8ec8aea360e9ad");
    let result = engine.execute("kernel.constants", &json!({"body":399})).unwrap();
    assert_eq!(result["gm"]["value"].as_f64(), Some(398601.5));
    assert_eq!(result["radii"]["unit"].as_str(), Some("km"));
    let absent = engine.execute("kernel.constants", &json!({"body":999})).unwrap();
    assert!(absent["radii"].is_null() && absent["gm"].is_null());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn body_constants_reject_bad_high_priority_and_cross_kernel_append() {
    for value in ["(1 2)", "(1 2 -3)", "(1 2 3 4)", "'invalid'"] {
        let dir = temp_dir();
        let valid = dir.join("valid.tpc");
        let path = dir.join("bad.tpc");
        std::fs::write(&valid, "KPL/PCK\n\\begindata\nBODY399_RADII = ( 4 3 2 )\n").unwrap();
        std::fs::write(&path, format!("KPL/PCK\n\\begindata\nBODY399_RADII = {value}\n")).unwrap();
        let mut engine = Engine::new();
        engine.execute("kernel.load", &fixture_kernel_params((valid.display().to_string()).as_ref())).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        assert!(engine.body_constants(399).is_err(), "{value}");
        std::fs::remove_dir_all(dir).unwrap();
    }
    let dir = temp_dir();
    let path = dir.join("append.tpc");
    std::fs::write(&path, "KPL/PCK\n\\begindata\nBODY399_RADII += ( 1 2 3 )\n").unwrap();
    let mut engine = Engine::new();
    assert!(engine.execute("kernel.load", &json!({"path":path.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn body_constants_reject_invalid_gm_and_oversized_text() {
    for value in ["0", "-2", "(1 2)", "'unknown'"] {
        let dir = temp_dir();
        let path = dir.join("bad-gm.tpc");
        std::fs::write(&path, format!("KPL/PCK\n\\begindata\nBODY399_GM = {value}\n")).unwrap();
        let mut engine = Engine::new();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        assert!(engine.body_constants(399).is_err(), "{value}");
        std::fs::remove_dir_all(dir).unwrap();
    }
    let dir = temp_dir();
    let path = dir.join("oversized.tpc");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(MAX_TEXT_KERNEL_BYTES + 1).unwrap();
    drop(file);
    let mut engine = Engine::new();
    assert!(engine.execute("kernel.load", &json!({"path":path.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires external NAIF pck00011.tpc and gm_de440.tpc"]
fn local_body_constants_have_naif_values_and_provenance() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").canonicalize().unwrap();
    let mut engine = Engine::new();
    for file in ["pck00011.tpc", "gm_de440.tpc"] {
        engine.execute("kernel.load", &fixture_kernel_params((root.join(file).display().to_string()).as_ref())).unwrap();
    }
    let earth = engine.body_constants(399).unwrap();
    assert!((earth.gm.as_ref().unwrap().gm_km3_s2 - 398_600.435_507_022_66).abs() < 1e-9);
    assert_eq!(earth.radii.as_ref().unwrap().radii_km, [6378.1366, 6378.1366, 6356.7519]);
    assert_eq!(earth.gm.as_ref().unwrap().source.sha256.len(), 64);
}

#[test]
#[ignore = "requires external NAIF gm_de440.tpc"]
fn local_mars_gm_binding_matches_pinned_naif_bytes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif/gm_de440.tpc");
    let mut engine = sample_engine();
    let result = engine
        .execute(
            "kernel.bind_gm",
            &json!({"path":path,"body":499,
            "sha256":"924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140"}),
        )
        .unwrap();
    assert_eq!(result["variable"], "BODY499_GM");
    assert!((result["gm"].as_f64().unwrap() - 4.282837362069909E+04).abs() < 1e-9);
    assert_eq!(engine.verified_host_gm_with(BodyId::Mars, &engine.mission_snapshot().gm).unwrap().to_bits(), 4.282837362069909E+04_f64.to_bits());
}

#[test]
fn kernel_trajectory_samples_synthetic_spk() {
    let dir = temp_dir();
    let path = dir.join("trajectory.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    let mut engine = Engine::new();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    let trajectory =
        engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0, "stopEt": 60.0, "stepSeconds": 30.0})).unwrap();
    assert_eq!(trajectory.get("count").and_then(Value::as_u64), Some(5));
    assert_eq!(trajectory.get("frame").and_then(Value::as_i64), Some(1));
    assert_eq!(trajectory.get("unit").and_then(Value::as_str), Some("km"));
    let samples = trajectory.get("samples").and_then(Value::as_array).expect("samples");
    assert_eq!(samples.len(), 5);
    assert_eq!(samples.first().and_then(|sample| sample.get("et")).and_then(Value::as_f64), Some(-60.0));
    assert!((samples.first().and_then(|sample| sample.get("x")).and_then(Value::as_f64).unwrap_or(0.0) - 7000.0).abs() < 1e-6);
    assert_eq!(samples.last().and_then(|sample| sample.get("et")).and_then(Value::as_f64), Some(60.0));
    assert!((samples.last().and_then(|sample| sample.get("x")).and_then(Value::as_f64).unwrap_or(0.0) - 6900.0).abs() < 1e-6);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kernel_trajectory_defaults_and_errors() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let dir = temp_dir();
    let path = dir.join("trajectory.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0})).unwrap_err().to_string().contains("outside SPK coverage"));
    let defaults = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0})).unwrap();
    assert_eq!(defaults.get("startEt").and_then(Value::as_f64), Some(-60.0));
    assert_eq!(defaults.get("stopEt").and_then(Value::as_f64), Some(60.0));
    assert_eq!(defaults.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
    assert_eq!(defaults.get("count").and_then(Value::as_u64), Some(3));

    assert!(engine.execute("kernel.trajectory", &json!({"center": 0})).is_err());
    assert!(engine.execute("kernel.trajectory", &json!({"target": 999, "center": 0})).is_err());
    assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "stepSeconds": 0.0})).is_err());
    assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": 10.0, "stopEt": 5.0})).is_err());
    assert!(
        engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0, "stopEt": 60.0, "stepSeconds": 0.001})).is_err()
    );
    let outside = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": 1000.0, "stopEt": 1000.0}));
    assert!(outside.is_err());
    assert!(outside.unwrap_err().to_string().contains("outside"));

    let mut empty = Engine::new();
    assert!(empty.execute("kernel.trajectory", &json!({"target": 42, "center": 0})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kernel_trajectory_default_start_uses_the_scenario_epoch_in_spice_et() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let epoch = engine.kernel_time_model().unwrap().model.epoch_from_et(20.0).unwrap();
    engine.scenario.as_mut().unwrap().epoch = epoch;
    engine.minutes = 0.0;
    let dir = temp_dir();
    let path = dir.join("trajectory-time.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    let trajectory = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "stepSeconds": 10.0})).unwrap();
    let start = trajectory.get("startEt").and_then(Value::as_f64).unwrap();
    assert!((start - 20.0).abs() < 1e-6, "expected ET 20, got {start}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires local kernels/naif/de440s.bsp"]
fn kernel_trajectory_de440s_smoke() {
    let Some(path) = naif_kernel("de440s.bsp") else {
        return;
    };
    let mut engine = Engine::new();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    let trajectory =
        engine.execute("kernel.trajectory", &json!({"target": 3, "center": 0, "startEt": 0.0, "stopEt": 3600.0, "stepSeconds": 600.0})).unwrap();
    assert_eq!(trajectory.get("count").and_then(Value::as_u64), Some(7));
}
fn standards_fixture() -> PathBuf {
    let dir = temp_dir();
    std::fs::write(dir.join("alpha.txt"), "alpha beta gamma standard text about NDM\n").unwrap();
    std::fs::write(dir.join("handbook.md"), "# Handbook\n\nrevised alpha guidance\n").unwrap();
    dir
}

#[test]
fn standards_mount_status_search_and_get() {
    let mut engine = Engine::new();
    let status = engine.execute("standards.status", &Value::Null).unwrap();
    assert_eq!(status.get("mounted").and_then(Value::as_bool), Some(false));
    assert!(engine.execute("standards.search", &json!({"query": "alpha"})).is_err());
    assert!(engine.execute("standards.get", &json!({"path": "alpha.txt"})).is_err());

    let dir = standards_fixture();
    let mounted = engine.execute("standards.mount", &json!({"path": dir.display().to_string()})).unwrap();
    assert_eq!(mounted.get("mounted").and_then(Value::as_bool), Some(true));
    assert_eq!(mounted.get("documents").and_then(Value::as_u64), Some(2));
    let status = engine.execute("standards.status", &Value::Null).unwrap();
    assert_eq!(status.get("mounted").and_then(Value::as_bool), Some(true));
    assert_eq!(status.get("documents").and_then(Value::as_u64), Some(2));

    let search = engine.execute("standards.search", &json!({"query": "alpha", "limit": 5})).unwrap();
    assert!(search.get("count").and_then(Value::as_u64).unwrap_or(0) > 0, "search: {search}");
    let hit = search.get("hits").and_then(Value::as_array).and_then(|hits| hits.first()).expect("hit");
    let relative = hit.get("path").and_then(Value::as_str).expect("path").to_string();
    let sha256 = hit.get("sha256").and_then(Value::as_str).expect("sha").to_string();
    assert_eq!(sha256.len(), 64);

    let document = engine.execute("standards.get", &json!({"path": relative, "page": 3})).unwrap();
    assert_eq!(document.get("format").and_then(Value::as_str), Some("text"));
    assert_eq!(document.get("sha256").and_then(Value::as_str), Some(sha256.as_str()));
    assert!(document.get("textLength").and_then(Value::as_u64).unwrap_or(0) > 0);
    assert_eq!(document.get("citation").and_then(|c| c.get("page")).and_then(Value::as_u64), Some(3));
    let by_sha = engine.execute("standards.get", &json!({"sha256": sha256})).unwrap();
    assert_eq!(by_sha.get("path").and_then(Value::as_str), Some(relative.as_str()));

    assert!(engine.execute("standards.get", &json!({"path": "missing.txt"})).is_err());
    assert!(engine.execute("standards.get", &json!({})).is_err());
    assert!(engine.execute("standards.search", &json!({"query": "alpha", "limit": 0})).is_err());
    let file = dir.join("alpha.txt");
    assert!(engine.execute("standards.mount", &json!({"path": file.display().to_string()})).is_err());
    assert!(engine.execute("standards.mount", &json!({"path": dir.join("missing").display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ai_status_consent_and_mock_ask() {
    let mut engine = Engine::new();
    let status = engine.execute("ai.status", &Value::Null).unwrap();
    assert_eq!(status.get("enabled").and_then(Value::as_bool), Some(false));
    assert_eq!(status.get("provider").and_then(Value::as_str), Some("mock"));
    assert_eq!(status.get("consentRequired").and_then(Value::as_bool), Some(true));
    assert_eq!(status.get("standardsMounted").and_then(Value::as_bool), Some(false));

    let no_consent = engine.execute("ai.ask", &json!({"question": "alpha"}));
    assert!(no_consent.is_err());
    assert!(no_consent.unwrap_err().to_string().contains("consent"));
    let disabled = engine.execute("ai.ask", &json!({"question": "alpha", "consent": true}));
    assert!(disabled.is_err());
    assert!(disabled.unwrap_err().to_string().contains("AI is disabled"));
    assert!(engine.execute("ai.ask", &json!({"consent": true})).is_err());

    let dir = standards_fixture();
    engine.execute("standards.mount", &json!({"path": dir.display().to_string()})).unwrap();
    engine.set_ai_enabled(true);
    let answer = engine.execute("ai.ask", &json!({"question": "alpha", "consent": true})).unwrap();
    assert_eq!(answer.get("provider").and_then(Value::as_str), Some("mock"));
    assert_eq!(answer.get("enabled").and_then(Value::as_bool), Some(true));
    assert!(!answer.get("text").and_then(Value::as_str).unwrap_or_default().is_empty());
    let citations = answer.get("citations").and_then(Value::as_array).expect("citations");
    assert!(!citations.is_empty(), "answer: {answer}");
    assert!(citations.iter().all(|citation| citation.get("sha256").and_then(Value::as_str).map(str::len) == Some(64)));

    let no_evidence = engine.execute("ai.ask", &json!({"question": "zzzznotfound", "consent": true})).unwrap();
    assert_eq!(no_evidence.get("citations").and_then(Value::as_array).map(Vec::len), Some(0));
    assert!(no_evidence.get("text").and_then(Value::as_str).unwrap_or_default().contains("没有找到依据"));
    std::fs::remove_dir_all(dir).unwrap();
}
