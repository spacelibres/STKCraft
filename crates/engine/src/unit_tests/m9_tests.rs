use super::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const TLE1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
const TLE2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";

fn fixture(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-engine-sc-{}-{}-{label}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}

fn clean_fixture(label: &str) -> PathBuf {
    let dir = fixture(label);
    write(
        &dir,
        "Demo.sc",
        "stk.v.12.0\nBEGIN Scenario\n Name \"Imported Demo\"\n BeginTime \"1 Jan 2026 00:00:00.000\"\n EndTime \"1 Jan 2026 01:00:00.000\"\nEND Scenario\n",
    );
    write(
        &dir,
        "Sat1.sat",
        &format!("stk.v.12.0\nBEGIN Satellite\n Name \"Sat1\"\n Propagator \"SGP4\"\n TLE1 \"{TLE1}\"\n TLE2 \"{TLE2}\"\nEND Satellite\n"),
    );
    write(&dir, "Gs.fac", "stk.v.12.0\nBEGIN Facility\n Name \"Gs\"\n Latitude 10.0\n Longitude 20.0\n Height 0.2\nEND Facility\n");
    write(&dir, "Tgt.tgt", "stk.v.12.0\nBEGIN Target\n Name \"Tgt\"\n Latitude -5.0\n Longitude 30.0\nEND Target\n");
    write(
        &dir,
        "Sensor1.sen",
        "stk.v.12.0\nBEGIN Sensor\n Name \"Sensor1\"\n Parent \"Sat1\"\n HalfAngle 12.0\n Azimuth 10.0\n Elevation 5.0\nEND Sensor\n",
    );
    write(&dir, "Workbook.wb", "recorded only\n");
    dir
}

#[test]
fn report_only_scan_does_not_replace_scenario() {
    let dir = clean_fixture("report");
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let report = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string()})).unwrap();
    assert_eq!(report.get("fidelity").and_then(Value::as_str), Some("A"));
    assert_eq!(report.get("imported").and_then(Value::as_bool), Some(false));
    assert_eq!(report.get("counts").and_then(|counts| counts.get("objects")).and_then(Value::as_u64), Some(4));
    let objects = report.get("objects").and_then(Value::as_array).unwrap();
    let satellite = objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("Sat1")).unwrap();
    assert_eq!(satellite.get("kind").and_then(Value::as_str), Some("satellite"));
    assert_eq!(satellite.get("importable").and_then(Value::as_bool), Some(true));
    let sensor = objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("Sensor1")).unwrap();
    assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("Sat1"));
    assert!(
        report.get("unknownItems").and_then(Value::as_array).unwrap().iter().any(|item| item.get("kind").and_then(Value::as_str) == Some("workbook"))
    );
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn import_replaces_scenario_with_object_tree() {
    let dir = clean_fixture("import");
    let mut engine = Engine::new();
    let report = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string(), "import": true})).unwrap();
    assert_eq!(report.get("imported").and_then(Value::as_bool), Some(true));
    assert_eq!(report.get("importedObjects").and_then(Value::as_u64), Some(4));
    assert_eq!(report.get("fidelity").and_then(Value::as_str), Some("A"));
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some("Imported Demo"));
    assert_eq!(info.get("objectCount").and_then(Value::as_u64), Some(4));
    let objects = engine.execute("object.list", &Value::Null).unwrap();
    assert_eq!(objects.get("count").and_then(Value::as_u64), Some(4));
    let state = engine.execute("satellite.state", &json!({"name": "Sat1", "minutes": 0.0})).unwrap();
    assert!(state.get("x").and_then(Value::as_f64).is_some());
    assert!(!engine.can_undo(), "import starts a fresh history");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn import_errors_are_clean_and_do_not_mutate() {
    let dir = fixture("errors");
    write(
        &dir,
        "Empty.sc",
        "stk.v.12.0\nBEGIN Scenario\n Name \"Empty\"\n BeginTime \"2026-01-01T00:00:00Z\"\n EndTime \"2026-01-01T01:00:00Z\"\nEND Scenario\n",
    );
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    assert!(engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string(), "import": true})).is_err());
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
    assert!(engine.execute("scenario.import.sc", &json!({"path": dir.join("missing").display().to_string()})).is_err());
    assert!(engine.execute("scenario.import.sc", &json!({})).is_err());
    let report = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string()})).unwrap();
    assert_eq!(report.get("fidelity").and_then(Value::as_str), Some("C"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn degraded_fixture_reports_unknowns_and_imports_what_it_can() {
    let dir = clean_fixture("degraded");
    write(&dir, "Notes.txt", "unstructured notes\n");
    write(&dir, "Partial.sat", "stk.v.12.0\nBEGIN Satellite\n Name \"Partial\"\nEND Satellite\n");
    let mut engine = Engine::new();
    let report = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string()})).unwrap();
    assert_eq!(report.get("fidelity").and_then(Value::as_str), Some("B"));
    assert!(
        report
            .get("unknownItems")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .any(|item| item.get("kind").and_then(Value::as_str) == Some("unknownFile"))
    );
    let imported = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string(), "import": true})).unwrap();
    assert_eq!(imported.get("importedObjects").and_then(Value::as_u64), Some(4));
    assert!(
        imported
            .get("importIssues")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .any(|issue| issue.as_str().is_some_and(|issue| issue.contains("Partial")))
    );
    let _ = fs::remove_dir_all(dir);
}

fn timed_fixture(label: &str, begin: &str, end: &str) -> PathBuf {
    let dir = fixture(label);
    write(&dir, "Timed.sc", &format!("stk.v.12.0\nBEGIN Scenario\n Name \"Timed\"\n BeginTime \"{begin}\"\n EndTime \"{end}\"\nEND Scenario\n"));
    write(&dir, "Gs.fac", "stk.v.12.0\nBEGIN Facility\n Name \"Gs\"\n Latitude 10.0\n Longitude 20.0\n Height 0.2\nEND Facility\n");
    dir
}

#[test]
fn mission_pair_import_starts_at_begin_time_when_epoch_is_earlier() {
    let dir = timed_fixture("earlier", "2026-01-01T00:01:00Z", "2026-01-01T01:00:00Z");
    write(
        &dir,
        "Timed.sc",
        "stk.v.12.0\nBEGIN Scenario\n Name \"Offset\"\n Epoch \"2026-01-01T00:00:00Z\"\n BeginTime \"2026-01-01T00:01:00Z\"\n EndTime \"2026-01-01T01:00:00Z\"\nEND Scenario\n",
    );
    let mut engine = Engine::new();
    engine.execute("scenario.import.sc", &json!({"path":dir,"import":true})).unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(engine.minutes, 1.0);
    assert_eq!(engine.current_epoch().unwrap(), engine.require_scenario().unwrap().start);
}

#[test]
fn import_keeps_exact_nanosecond_times_and_rejects_reversed_times() {
    let dir = timed_fixture("exact", "2026-01-01T00:00:00.000000037Z", "2026-01-01T01:00:00.000000001Z");
    let mut engine = Engine::new();
    engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string(), "import": true})).unwrap();
    // 2026-01-01T00:00:00 UTC is 820540800 UTC seconds after the epoch origin, with TAI-UTC = 37 s (32 s at the origin).
    let start = Epoch::from_tai_seconds_decimal("820540805.000000037").unwrap();
    let scenario = engine.require_scenario().unwrap();
    assert_eq!(scenario.start, start);
    assert_eq!(scenario.epoch, start);
    assert_eq!(scenario.stop.duration_since(start).unwrap().as_nanoseconds(), 3_599_999_999_964);
    let _ = fs::remove_dir_all(dir);

    let reversed = timed_fixture("reversed", "2026-01-01T01:00:00Z", "2026-01-01T00:00:00Z");
    let error = engine.execute("scenario.import.sc", &json!({"path": reversed.display().to_string(), "import": true})).unwrap_err();
    assert!(error.to_string().contains("stop time must be after start time"), "{error}");
    assert_eq!(engine.require_scenario().unwrap().start, start, "a failed import leaves the scenario unchanged");
    let _ = fs::remove_dir_all(reversed);
}
