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
fn mission_foundation_sensor_edits_and_reload_are_transactional() {
    let mut engine = sample();
    let site = json!({"body":"earth","name":"P","lat":0.0,"lon":0.0,"height":0.0});
    let target = json!({"body":"earth","name":"T","lat":1.0,"lon":2.0,"height":0.0});
    engine.execute("object.create.facility", &site).unwrap();
    let target_id = engine.execute("object.create.target", &target).unwrap()["objectId"].as_u64().unwrap();
    engine
        .execute(
            "object.create.sensor",
            &json!({"name":"S","parent":"P","fovType":"cone","halfAngleDeg":12.0,
        "boresight":"tracking","target":"T"}),
        )
        .unwrap();
    let bytes = |engine: &Engine| engine.scenario.as_ref().unwrap().to_json_bytes().unwrap();
    let original = bytes(&engine);
    let history = engine.undo_len();
    let invalid = json!({"name":"S","boresight":"tracking","target":"P","fovType":"cone","halfAngleDeg":4.0});
    assert!(engine.execute("sensor.set", &invalid).is_err());
    assert_eq!(bytes(&engine), original);
    assert_eq!(engine.undo_len(), history);
    for (name, new) in [("T", "T2"), ("P", "P2")] {
        engine.execute("object.rename", &json!({"name":name,"newName":new})).unwrap();
    }
    let renamed = bytes(&engine);
    assert_eq!(object(&mut engine, "S")["parent"], "P2");
    assert_eq!(object(&mut engine, "S")["boresight"]["target"], "T2");
    assert_eq!(object(&mut engine, "S")["boresight"]["targetId"], target_id);
    engine.execute("object.remove", &json!({"name":"T2"})).unwrap();
    assert!(engine.execute("object.info", &json!({"name":"S"})).is_err());
    engine.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(bytes(&engine), renamed);
    engine.execute("edit.redo", &json!({})).unwrap();
    let replacement = engine.execute("object.create.target", &json!({"body":"earth","name":"T2","lat":3.0,"lon":4.0,"height":0.0})).unwrap();
    assert!(replacement["objectId"].as_u64().unwrap() > target_id);
    assert!(engine.execute("object.info", &json!({"name":"S"})).is_err());
    let dir = temp_dir();
    let path = dir.join("links.stkcraft");
    std::fs::write(&path, &renamed).unwrap();
    engine.execute("scenario.load", &json!({"path":path})).unwrap();
    assert_eq!(bytes(&engine), renamed);
    let mut broken: Value = serde_json::from_slice(&renamed).unwrap();
    let sensor = broken["objects"].as_array_mut().unwrap().iter_mut().find(|o| o["name"] == "S").unwrap();
    assert_eq!(sensor["parentId"], object(&mut engine, "P2")["objectId"]);
    sensor["boresight"]["targetId"] = sensor["parentId"].clone();
    let corrupt = serde_json::to_vec(&broken).unwrap();
    std::fs::write(&path, &corrupt).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path":path})).is_err());
    assert_eq!(bytes(&engine), renamed);
    assert_eq!(std::fs::read(&path).unwrap(), corrupt);
    std::fs::remove_dir_all(dir).unwrap();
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

#[test]
fn nadir_rejects_ambiguous_laws_and_corrupt_reload_without_mutating_history() {
    // Historical CelesTrak GP in Scenario::sample. Only the editing and
    // source contracts are under test here.
    let mut e = sample();
    let host = e.require_scenario().unwrap().satellites.first().unwrap().name.clone();
    e.execute("object.create.sensor", &json!({"name":"View","parent":host,"fovType":"cone","halfAngleDeg":10.,"boresight":"nadirEci"})).unwrap();
    for (mode, frame) in [("nadirEci", "icrf"), ("nadirEcf", "ecef")] {
        e.execute("sensor.set", &json!({"name":"View","boresight":mode})).unwrap();
        let before = object(&mut e, "View");
        assert_eq!(before["boresight"], json!({"mode":mode,"velocityFrame":frame,"velocityTimeScale":"TAI"}));
        assert!(before.get("azDeg").is_none() && before.get("elDeg").is_none());
        let history = e.undo_len();
        let revision = e.scene_revision();
        let scene = e.require_scenario().unwrap();
        let bytes = scene.to_json_bytes().unwrap();
        let loaded = Scenario::from_json_bytes(&bytes).unwrap();
        assert_eq!(loaded.to_json_bytes().unwrap(), bytes);
        let scene_law = &loaded.sensors.iter().find(|s| s.name == "View").unwrap().boresight;
        assert_eq!(scene_law.mode(), mode);
        assert_eq!(scene_law.axes_model(), stkcraft_frames::NADIR_AXES_MODEL);
        assert!(loaded.nadir_sensor_axes("View", 0., &|_, _, _| Err(ScenarioError::InvalidValue("no state".into()))).is_err());
        assert!(loaded.nadir_sensor_axes(&host, 0., &|_, _, _| panic!("wrong kind must fail before resolution")).is_err());
        for key in ["targetId", "azDeg", "elDeg"] {
            let mut bad: Value = serde_json::from_slice(&bytes).unwrap();
            let sensor = bad["objects"].as_array_mut().unwrap().iter_mut().find(|o| o["name"] == "View").unwrap();
            sensor["boresight"][key] = json!(1);
            assert!(Scenario::from_json_bytes(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
        for key in ["target", "azDeg", "elDeg", "az", "el"] {
            let mut bad = json!({"name":"View","boresight":mode});
            bad[key] = if key == "target" { json!(host) } else { json!(0.) };
            assert!(e.execute("sensor.set", &bad).is_err());
            // A FOV-only edit retains the current law. Extra fields must not
            // silently disappear when that law has no angles or target.
            let mut fov_only = json!({"name":"View","fovType":"cone","halfAngleDeg":9.});
            fov_only[key] = bad[key].clone();
            assert!(e.execute("sensor.set", &fov_only).is_err());
        }
        assert_eq!(e.undo_len(), history);
        assert_eq!(e.scene_revision(), revision);
        assert_eq!(object(&mut e, "View"), before);
    }
    e.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(object(&mut e, "View")["boresight"]["mode"], "nadirEci");
    e.execute("edit.redo", &json!({})).unwrap();
    let edited = e.execute("sensor.set", &json!({"name":"View","fovType":"cone","halfAngleDeg":9.})).unwrap();
    assert_eq!(edited["halfAngleDeg"], 9.);
    assert_eq!(object(&mut e, "View")["boresight"]["mode"], "nadirEcf");
    e.execute("object.create.facility", &json!({"body":"earth","name":"YARL","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    for mode in ["nadirEci", "nadirEcf"] {
        assert!(
            e.execute("object.create.sensor", &json!({"parent":"YARL","name":"Bad","boresight":mode,"fovType":"cone","halfAngleDeg":10.})).is_err()
        );
    }
}
