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
    let dir = std::env::temp_dir().join(format!("stkcraft-engine-m2-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn object_state_supports_frames_and_body() {
    let mut engine = sample();
    let name = satellite(&engine);
    let icrf = engine.execute("object.state", &json!({"name": name, "frame": "icrf", "minutes": 0.0})).unwrap();
    assert_eq!(icrf.get("frame").and_then(Value::as_str), Some("icrf"));
    assert_eq!(icrf.get("body").and_then(Value::as_str), Some("earth"));
    let radius = icrf
        .get("x")
        .and_then(Value::as_f64)
        .unwrap()
        .hypot(icrf.get("y").and_then(Value::as_f64).unwrap())
        .hypot(icrf.get("z").and_then(Value::as_f64).unwrap());
    assert!((6_000.0..100_000.0).contains(&radius), "radius {radius}");
    let ecef = engine.execute("object.state", &json!({"name": name, "frame": "ecef"})).unwrap();
    assert_eq!(ecef.get("frame").and_then(Value::as_str), Some("ecef"));
    let teme = engine.execute("object.state", &json!({"name": name, "frame": "teme"})).unwrap();
    assert_eq!(teme.get("frame").and_then(Value::as_str), Some("teme"));
    assert!(engine.execute("object.state", &json!({"name": name, "frame": "nope"})).is_err());
    assert!(engine.execute("object.state", &json!({"name": "NOPE"})).is_err());
}

#[test]
fn frame_and_body_set_are_visible() {
    let mut engine = sample();
    let frame = engine.execute("frame.set", &json!({"frame": "ecef"})).unwrap();
    assert_eq!(frame.get("displayFrame").and_then(Value::as_str), Some("ecef"));
    let body = engine.execute("body.set", &json!({"body": "moon"})).unwrap();
    assert_eq!(body.get("centralBody").and_then(Value::as_str), Some("moon"));
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("moon"));
    assert_eq!(info.get("displayFrame").and_then(Value::as_str), Some("ecef"));
    let list = engine.execute("object.list", &Value::Null).unwrap();
    assert_eq!(list.get("centralBody").and_then(Value::as_str), Some("moon"));
    assert_eq!(list.get("displayFrame").and_then(Value::as_str), Some("ecef"));
    assert!(engine.execute("frame.set", &json!({"frame": "bogus"})).is_err());
    assert!(engine.execute("body.set", &json!({"body": "phoebe"})).is_err());
    assert!(engine.execute("frame.set", &json!({})).is_err());
}

#[test]
fn eop_set_accepts_optional_values_and_rejects_out_of_range() {
    let mut engine = sample();
    let set = engine.execute("eop.set", &json!({"ut1MinusUtcS": 0.2, "xp": 0.1, "yp": -0.1})).unwrap();
    let eop = set.get("eop").expect("eop");
    assert!((eop.get("ut1MinusUtcS").and_then(Value::as_f64).unwrap() - 0.2).abs() < 1e-12);
    assert!((eop.get("xpArcsec").and_then(Value::as_f64).unwrap() - 0.1).abs() < 1e-12);
    assert!(engine.execute("eop.set", &json!({"ut1MinusUtcS": 20.0})).is_err());
    assert!(engine.execute("eop.set", &json!({"xp": 5.0})).is_err());
    assert!(engine.execute("eop.set", &json!({"yp": "bad"})).is_err());
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert!(info.get("eop").and_then(Value::as_object).is_some());
    let name = satellite(&engine);
    assert!(engine.execute("object.state", &json!({"name": name, "frame": "ecef"})).is_ok());
}

#[test]
fn facility_state_round_trips_through_frames() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
    let icrf = engine.execute("object.state", &json!({"name": "FAC", "frame": "icrf"})).unwrap();
    let ecef = engine.execute("object.state", &json!({"name": "FAC", "frame": "ecef"})).unwrap();
    for point in [&icrf, &ecef] {
        assert!(point.get("x").and_then(Value::as_f64).is_some());
        assert!(point.get("y").and_then(Value::as_f64).is_some());
        assert!(point.get("z").and_then(Value::as_f64).is_some());
    }
    let r = ecef
        .get("x")
        .and_then(Value::as_f64)
        .unwrap()
        .hypot(ecef.get("y").and_then(Value::as_f64).unwrap())
        .hypot(ecef.get("z").and_then(Value::as_f64).unwrap());
    assert!((6_300.0..6_500.0).contains(&r), "facility radius {r}");
}

#[test]
fn v2_load_rejects_and_preserves_file() {
    let dir = temp_dir();
    let v3_path = dir.join("v3.stkcraft");
    let v2_path = dir.join("v2.stkcraft");
    let scenario = Scenario::sample();
    let v6 = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
    let mut value: Value = serde_json::from_str(&v6).unwrap();
    value["schemaVersion"] = json!(2);
    if let Some(map) = value.as_object_mut() {
        map.remove("centralBody");
        map.remove("displayFrame");
        map.remove("eop");
        map.remove("access");
    }
    for object in value["objects"].as_array_mut().unwrap() {
        if let Some(map) = object.as_object_mut() {
            map.remove("propagator");
            map.remove("hpop");
        }
    }
    std::fs::write(&v2_path, serde_json::to_vec(&value).unwrap()).unwrap();
    let mut engine = Engine::new();
    let before = std::fs::read(&v2_path).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": v2_path.display().to_string()})).is_err());
    assert_eq!(std::fs::read(&v2_path).unwrap(), before);
    assert!(!v3_path.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sensor_state_inherits_host_and_unknown_is_an_error() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    engine.execute("object.create.sensor", &json!({"name": "SENSOR", "parent": "FAC", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0})).unwrap();
    let sensor = engine.execute("object.state", &json!({"name":"SENSOR"})).unwrap();
    let host = engine.execute("object.state", &json!({"name":"FAC"})).unwrap();
    for field in ["x", "y", "z", "vx", "vy", "vz"] {
        assert_eq!(sensor.get(field), host.get(field), "sensor host field {field}");
    }
    assert!(engine.execute("object.state", &json!({"name": "NOPE"})).is_err());
}
