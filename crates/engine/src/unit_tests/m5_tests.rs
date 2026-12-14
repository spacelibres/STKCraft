use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-engine-m5-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn facility_under_iss(engine: &mut Engine) {
    let subpoint = engine.execute("object.subpoint", &json!({"name": "ISS (ZARYA)", "minutes": 0.0})).unwrap();
    let lat = subpoint.get("latDeg").and_then(Value::as_f64).expect("lat");
    let lon = subpoint.get("lonDeg").and_then(Value::as_f64).expect("lon");
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "GS", "lat": lat, "lon": lon, "height": 0.0})).unwrap();
}

#[test]
fn access_settings_read_modify_and_validate() {
    let mut engine = sample();
    let defaults = engine.execute("access.settings", &Value::Null).unwrap();
    assert_eq!(defaults.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
    assert_eq!(defaults.get("toleranceSeconds").and_then(Value::as_f64), Some(1.0));
    let changed = engine.execute("access.settings", &json!({"stepSeconds": 10.0, "toleranceSeconds": 0.5})).unwrap();
    assert_eq!(changed.get("stepSeconds").and_then(Value::as_f64), Some(10.0));
    assert_eq!(changed.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
    assert!(engine.execute("access.settings", &json!({"stepSeconds": 0.0})).is_err());
    assert!(engine.execute("access.settings", &json!({"stepSeconds": 60.0, "toleranceSeconds": 61.0})).is_err());
    engine.execute("edit.undo", &Value::Null).unwrap();
    let after = engine.execute("access.settings", &Value::Null).unwrap();
    assert_eq!(after.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
}

#[test]
fn access_compute_finds_window_and_is_deterministic() {
    let mut engine = sample();
    facility_under_iss(&mut engine);
    let request = json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -2.0, "stopMinutes": 2.0, "constraints": [{"type": "minElevation", "minElevationDeg": 5.0}]});
    let first = engine.execute("access.compute", &request).unwrap();
    let second = engine.execute("access.compute", &request).unwrap();
    assert_eq!(first, second);
    assert!(first.get("count").and_then(Value::as_u64).unwrap_or(0) > 0);
    let windows = first.get("windows").and_then(Value::as_array).expect("windows");
    assert!(!windows.is_empty());
    assert!(windows[0].get("startMinutes").and_then(Value::as_f64).is_some());
    assert!(windows[0].get("endMinutes").and_then(Value::as_f64).is_some());
}

#[test]
fn access_compute_empty_window_and_constraint_variants() {
    let mut engine = sample();
    facility_under_iss(&mut engine);
    let empty = engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -2.0, "stopMinutes": 2.0, "constraints": [{"type": "range", "minKm": 0.0, "maxKm": 0.001}]})).unwrap();
    assert_eq!(empty.get("count").and_then(Value::as_u64), Some(0));
    let variants = json!([
        {"type": "los"},
        {"type": "cone", "halfAngleDeg": 180.0},
        {"type": "rect", "halfWidthDeg": 180.0, "halfHeightDeg": 180.0},
        {"type": "tracking"},
        {"type": "range", "minKm": 0.0, "maxKm": 100000.0},
        {"type": "minElevation", "minElevationDeg": -90.0}
    ]);
    assert!(
        engine
            .execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -1.0, "stopMinutes": 1.0, "constraints": variants}))
            .is_ok()
    );
    assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "GS", "startMinutes": -1.0, "stopMinutes": 1.0})).is_err());
    assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "NOPE", "startMinutes": -1.0, "stopMinutes": 1.0})).is_err());
    assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "constraints": [{"type": "unknown"}]})).is_err());
    assert!(
        engine
            .execute(
                "access.compute",
                &json!({"from": "GS", "to": "ISS (ZARYA)", "constraints": [{"type": "minElevation", "minElevationDeg": 91.0}]})
            )
            .is_err()
    );
    assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": 2.0, "stopMinutes": 1.0})).is_err());
}

#[test]
fn unloaded_scenario_access_is_an_error() {
    let mut engine = Engine::new();
    assert!(engine.execute("access.settings", &Value::Null).is_err());
    assert!(engine.execute("access.compute", &json!({"from": "A", "to": "B"})).is_err());
}

#[test]
fn v5_file_is_rejected() {
    let dir = temp_dir();
    let path = dir.join("v6.stkcraft");
    let v5_path = dir.join("v5.stkcraft");
    let mut engine = sample();
    engine.execute("access.settings", &json!({"stepSeconds": 15.0, "toleranceSeconds": 0.5})).unwrap();
    engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["schemaVersion"] = json!(5);
    if let Some(map) = value.as_object_mut() {
        map.remove("access");
    }
    std::fs::write(&v5_path, serde_json::to_vec(&value).unwrap()).unwrap();
    let before = std::fs::read(&v5_path).unwrap();
    let mut loaded = Engine::new();
    assert!(loaded.execute("scenario.load", &json!({"path": v5_path.display().to_string()})).is_err());
    assert_eq!(std::fs::read(&v5_path).unwrap(), before);
    std::fs::remove_dir_all(dir).unwrap();
}
