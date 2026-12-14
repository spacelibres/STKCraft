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
    let dir = std::env::temp_dir().join(format!("stkcraft-engine-m4-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn object(engine: &mut Engine, name: &str) -> Value {
    engine.execute("object.info", &json!({"name": name})).unwrap()
}

#[test]
fn facility_and_target_setters_and_info() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
    let info = object(&mut engine, "FAC");
    assert_eq!(info.get("kind").and_then(Value::as_str), Some("facility"));
    assert_eq!(info.get("latDeg").and_then(Value::as_f64), Some(10.0));
    assert_eq!(info.get("elevationMaskDeg").and_then(Value::as_f64), Some(0.0));

    engine.execute("facility.set", &json!({"name": "FAC", "lat": 11.0, "elevationMaskDeg": 10.0, "color": [9, 8, 7]})).unwrap();
    let info = object(&mut engine, "FAC");
    assert_eq!(info.get("latDeg").and_then(Value::as_f64), Some(11.0));
    assert_eq!(info.get("elevationMaskDeg").and_then(Value::as_f64), Some(10.0));
    assert_eq!(info.get("color").and_then(Value::as_array).map(Vec::len), Some(3));
    assert!(engine.execute("facility.set", &json!({"name": "FAC", "elevationMaskDeg": 91.0})).is_err());
    assert!(engine.execute("facility.set", &json!({"name": "FAC", "color": [1, 2]})).is_err());
    assert!(engine.execute("facility.set", &json!({"name": "FAC", "color": [1, 2, 300]})).is_err());

    engine.execute("object.create.target", &json!({"body": "earth", "name": "TGT", "lat": 1.0, "lon": 2.0, "height": 0.1})).unwrap();
    engine.execute("target.set", &json!({"name": "TGT", "lon": 3.0, "elevationMaskDeg": 5.0})).unwrap();
    let info = object(&mut engine, "TGT");
    assert_eq!(info.get("lonDeg").and_then(Value::as_f64), Some(3.0));
    assert_eq!(info.get("elevationMaskDeg").and_then(Value::as_f64), Some(5.0));
}

#[test]
fn sensor_set_fov_and_boresight() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
    engine.execute("object.create.target", &json!({"body": "earth", "name": "TGT", "lat": 1.0, "lon": 2.0, "height": 0.1})).unwrap();
    engine
            .execute(
                "object.create.sensor",
                &json!({"name": "SENSOR", "parent": "FAC", "fovType": "rect", "halfWidthDeg": 20.0, "halfHeightDeg": 10.0, "boresight": "tracking", "target": "TGT"}),
            )
            .unwrap();
    let info = object(&mut engine, "SENSOR");
    assert_eq!(info.get("kind").and_then(Value::as_str), Some("sensor"));
    assert_eq!(info.get("fov").and_then(|fov| fov.get("type")).and_then(Value::as_str), Some("rect"));
    assert_eq!(info.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
    assert_eq!(info.get("halfAngleDeg").and_then(Value::as_f64), Some(20.0));

    engine
        .execute(
            "sensor.set",
            &json!({"name": "SENSOR", "fovType": "cone", "halfAngleDeg": 30.0, "boresight": "fixed", "azDeg": 45.0, "elDeg": 10.0}),
        )
        .unwrap();
    let info = object(&mut engine, "SENSOR");
    assert_eq!(info.get("fov").and_then(|fov| fov.get("type")).and_then(Value::as_str), Some("cone"));
    assert_eq!(info.get("fov").and_then(|fov| fov.get("halfAngleDeg")).and_then(Value::as_f64), Some(30.0));
    assert_eq!(info.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("fixed"));
    assert_eq!(info.get("azDeg").and_then(Value::as_f64), Some(45.0));

    assert!(engine.execute("sensor.set", &json!({"name": "SENSOR", "fovType": "rect", "halfWidthDeg": 1.0})).is_err());
    assert!(engine.execute("sensor.set", &json!({"name": "SENSOR", "boresight": "tracking", "target": "NOPE"})).is_err());
    assert!(engine.execute("sensor.set", &json!({"name": "SENSOR", "boresight": "tracking", "target": "SENSOR"})).is_err());
    assert!(engine.execute("sensor.set", &json!({"name": "SENSOR"})).is_err());
    assert!(engine.execute("sensor.set", &json!({"name": "NOPE", "fovType": "cone", "halfAngleDeg": 10.0})).is_err());
}

#[test]
fn sensor_set_is_undoable() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    engine.execute("object.create.sensor", &json!({"name": "SENSOR", "parent": "FAC", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0})).unwrap();
    engine.execute("sensor.set", &json!({"name": "SENSOR", "fovType": "cone", "halfAngleDeg": 30.0})).unwrap();
    assert_eq!(object(&mut engine, "SENSOR").get("halfAngleDeg").and_then(Value::as_f64), Some(30.0));
    engine.execute("edit.undo", &Value::Null).unwrap();
    assert_eq!(object(&mut engine, "SENSOR").get("halfAngleDeg").and_then(Value::as_f64), Some(10.0));
}

#[test]
fn v4_legacy_sensor_is_rejected() {
    let dir = temp_dir();
    let path = dir.join("v5.stkcraft");
    let v4_path = dir.join("v4.stkcraft");
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    engine.execute("object.create.sensor", &json!({"name": "SENSOR", "parent": "FAC", "halfAngleDeg": 25.0, "azDeg": 10.0, "elDeg": 5.0})).unwrap();
    engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["schemaVersion"] = json!(4);
    for object in value["objects"].as_array_mut().unwrap() {
        if object.get("kind").and_then(Value::as_str) == Some("sensor") {
            object["halfAngleDeg"] = json!(25.0);
            object["azDeg"] = json!(10.0);
            object["elDeg"] = json!(5.0);
            if let Some(map) = object.as_object_mut() {
                map.remove("fov");
                map.remove("boresight");
            }
        }
        if let Some(map) = object.as_object_mut() {
            map.remove("elevationMaskDeg");
        }
    }
    std::fs::write(&v4_path, serde_json::to_vec(&value).unwrap()).unwrap();
    let before = std::fs::read(&v4_path).unwrap();
    let mut loaded = Engine::new();
    assert!(loaded.execute("scenario.load", &json!({"path": v4_path.display().to_string()})).is_err());
    assert_eq!(std::fs::read(&v4_path).unwrap(), before);
    std::fs::remove_dir_all(dir).unwrap();
}
