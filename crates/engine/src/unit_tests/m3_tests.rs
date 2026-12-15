use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn satellite(engine: &Engine) -> String {
    engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-engine-m3-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn object_value<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
    list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name))
}

#[test]
fn every_propagator_can_be_set_and_produces_state() {
    let mut engine = sample();
    let name = satellite(&engine);
    for propagator in ["sgp4", "twobody", "j2", "j4", "hpop"] {
        let params = if propagator == "hpop" {
            json!({"name": name, "propagator": propagator, "gravityDegree": 4, "drag": true, "srp": true, "thirdBody": true, "stepSeconds": 30.0, "dragCd": 2.5, "srpCr": 1.2, "areaM2": 12.5, "massKg": 750.0})
        } else {
            json!({"name": name, "propagator": propagator})
        };
        let set = engine.execute("propagator.set", &params).unwrap();
        assert_eq!(set.get("propagator").and_then(Value::as_str), Some(propagator));
        if propagator == "hpop" {
            let hpop = set.get("hpop").and_then(Value::as_object).expect("hpop");
            assert_eq!(hpop.get("dragCd").and_then(Value::as_f64), Some(2.5));
            assert_eq!(hpop.get("srpCr").and_then(Value::as_f64), Some(1.2));
            assert_eq!(hpop.get("areaM2").and_then(Value::as_f64), Some(12.5));
            assert_eq!(hpop.get("massKg").and_then(Value::as_f64), Some(750.0));
            assert_eq!(hpop.get("integrator").and_then(Value::as_str), Some("rk4"));
            assert_eq!(hpop.get("relTol").and_then(Value::as_f64), Some(1e-9));
            let list = engine.execute("object.list", &Value::Null).unwrap();
            let object = object_value(&list, &name).expect("satellite");
            let summary = object.get("hpop").and_then(Value::as_object).expect("hpop summary");
            assert!(summary.get("dragCd").and_then(Value::as_f64).is_some());
            let info = engine.execute("scenario.info", &Value::Null).unwrap();
            assert!(info.get("propagators").and_then(Value::as_array).is_some());
        }
        let state = engine.execute("object.state", &json!({"name": name, "minutes": 1.0})).unwrap();
        for key in ["x", "y", "z", "vx", "vy", "vz"] {
            assert!(state.get(key).and_then(Value::as_f64).is_some_and(f64::is_finite), "{propagator} missing {key}");
        }
        let list = engine.execute("object.list", &Value::Null).unwrap();
        let object = object_value(&list, &name).expect("satellite");
        assert_eq!(object.get("propagator").and_then(Value::as_str), Some(propagator));
    }
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    let propagators = info.get("propagators").and_then(Value::as_array).expect("propagators");
    let hpop_entry = propagators.iter().find(|entry| entry.get("propagator").and_then(Value::as_str) == Some("hpop")).expect("hpop entry");
    let hpop = hpop_entry.get("hpop").and_then(Value::as_object).expect("hpop summary");
    assert!(hpop.get("dragCd").and_then(Value::as_f64).is_some());
    assert!(hpop.get("massKg").and_then(Value::as_f64).is_some());
}

#[test]
fn propagator_set_rejects_bad_values() {
    let mut engine = sample();
    let name = satellite(&engine);
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "nope"})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": "NOPE", "propagator": "sgp4"})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "gravityDegree": 9})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "stepSeconds": 0.0})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "stepSeconds": 5_000.0})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "drag": "yes"})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "dragCd": -1.0})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "srpCr": 11.0})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "areaM2": -1.0})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "massKg": 0.0})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "integrator": "nope"})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "integrator": 7})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "relTol": 0.0})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "relTol": 1e-2})).is_err());
    assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "j2", "gravityDegree": "bad"})).is_ok());
}

#[test]
fn subpoint_is_in_range_for_satellite_and_ground_object() {
    let mut engine = sample();
    let name = satellite(&engine);
    let subpoint = engine.execute("object.subpoint", &json!({"name": name, "minutes": 1.0})).unwrap();
    let lat = subpoint.get("latDeg").and_then(Value::as_f64).expect("lat");
    let lon = subpoint.get("lonDeg").and_then(Value::as_f64).expect("lon");
    let alt = subpoint.get("altKm").and_then(Value::as_f64).expect("alt");
    assert!((-90.0..=90.0).contains(&lat));
    assert!((-180.0..=180.0).contains(&lon));
    assert!(alt > 100.0 && alt < 10_000.0);
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
    let facility = engine.execute("object.subpoint", &json!({"name": "FAC"})).unwrap();
    assert_eq!(facility.get("latDeg").and_then(Value::as_f64), Some(10.0));
    assert_eq!(facility.get("lonDeg").and_then(Value::as_f64), Some(20.0));
    assert!(engine.execute("object.subpoint", &json!({"name": "NOPE"})).is_err());
}

#[test]
fn propagator_set_is_undoable() {
    let mut engine = sample();
    let name = satellite(&engine);
    let before = engine.undo_len();
    engine.execute("propagator.set", &json!({"name": name, "propagator": "j4"})).unwrap();
    assert_eq!(engine.undo_len(), before + 1);
    assert_eq!(
        engine
            .scenario
            .as_ref()
            .and_then(|scenario| scenario.satellite(&name).ok())
            .and_then(|satellite| satellite.orbit_source.tle_model().map(|(model, _)| model)),
        Some(Propagator::J4)
    );
    engine.execute("edit.undo", &Value::Null).unwrap();
    assert_eq!(
        engine
            .scenario
            .as_ref()
            .and_then(|scenario| scenario.satellite(&name).ok())
            .and_then(|satellite| satellite.orbit_source.tle_model().map(|(model, _)| model)),
        Some(Propagator::Sgp4)
    );
    engine.execute("edit.redo", &Value::Null).unwrap();
    assert_eq!(
        engine
            .scenario
            .as_ref()
            .and_then(|scenario| scenario.satellite(&name).ok())
            .and_then(|satellite| satellite.orbit_source.tle_model().map(|(model, _)| model)),
        Some(Propagator::J4)
    );
}

#[test]
fn schema_v10_round_trips_and_v3_is_rejected() {
    let dir = temp_dir();
    let path = dir.join("m3.stkcraft");
    let mut engine = sample();
    let name = satellite(&engine);
    engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "gravityDegree": 4, "stepSeconds": 45.0})).unwrap();
    let saved = engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(12));
    let mut loaded = Engine::new();
    loaded.execute("scenario.load", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(
        loaded
            .scenario
            .as_ref()
            .and_then(|scenario| scenario.satellite(&name).ok())
            .and_then(|satellite| satellite.orbit_source.tle_model().map(|(model, _)| model)),
        Some(Propagator::Hpop)
    );

    let text = std::fs::read_to_string(&path).unwrap();
    let mut value: Value = serde_json::from_str(&text).unwrap();
    value["schemaVersion"] = json!(3);
    for object in value["objects"].as_array_mut().unwrap() {
        if let Some(map) = object.as_object_mut() {
            map.remove("propagator");
            map.remove("hpop");
        }
    }
    let v3_path = dir.join("v3.stkcraft");
    std::fs::write(&v3_path, serde_json::to_vec(&value).unwrap()).unwrap();
    let before = std::fs::read(&v3_path).unwrap();
    let mut migrated = Engine::new();
    assert!(migrated.execute("scenario.load", &json!({"path": v3_path.display().to_string()})).is_err());
    assert_eq!(std::fs::read(&v3_path).unwrap(), before);
    std::fs::remove_dir_all(dir).unwrap();
}
