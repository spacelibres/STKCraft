use super::*;

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn satellite(engine: &Engine) -> String {
    engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
}

#[test]
fn custom_drag_config_changes_hpop_trajectory() {
    let mut engine = sample();
    let name = satellite(&engine);
    engine
            .execute(
                "propagator.set",
                &json!({"name": name, "propagator": "hpop", "gravityDegree": 0, "drag": true, "stepSeconds": 10.0, "dragCd": 0.0, "areaM2": 20.0, "massKg": 1000.0}),
            )
            .unwrap();
    let baseline = engine.execute("object.state", &json!({"name": name, "minutes": 60.0})).unwrap();
    engine
            .execute(
                "propagator.set",
                &json!({"name": name, "propagator": "hpop", "gravityDegree": 0, "drag": true, "stepSeconds": 10.0, "dragCd": 5.0, "areaM2": 1000000.0, "massKg": 1.0}),
            )
            .unwrap();
    let custom = engine.execute("object.state", &json!({"name": name, "minutes": 60.0})).unwrap();
    let delta = |key: &str| custom.get(key).and_then(Value::as_f64).unwrap_or(0.0) - baseline.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    let distance = delta("x").hypot(delta("y")).hypot(delta("z"));
    assert!(distance > 1e-12, "drag configuration must change the trajectory, delta {distance} km");
}

#[test]
fn custom_config_echoes_and_undoes() {
    let mut engine = sample();
    let name = satellite(&engine);
    let set = engine
            .execute("propagator.set", &json!({"name": name, "propagator": "hpop", "dragCd": 3.0, "srpCr": 1.1, "areaM2": 50.0, "massKg": 500.0, "integrator": "rkf45", "relTol": 1e-10}))
            .unwrap();
    let hpop = set.get("hpop").and_then(Value::as_object).expect("hpop");
    assert_eq!(hpop.get("dragCd").and_then(Value::as_f64), Some(3.0));
    assert_eq!(hpop.get("srpCr").and_then(Value::as_f64), Some(1.1));
    assert_eq!(hpop.get("areaM2").and_then(Value::as_f64), Some(50.0));
    assert_eq!(hpop.get("massKg").and_then(Value::as_f64), Some(500.0));
    assert_eq!(hpop.get("integrator").and_then(Value::as_str), Some("rkf45"));
    assert_eq!(hpop.get("relTol").and_then(Value::as_f64), Some(1e-10));
    assert!(engine.execute("object.state", &json!({"name": name, "minutes": 1.0})).is_ok());
    engine.execute("edit.undo", &Value::Null).unwrap();
    let after = engine
        .scenario
        .as_ref()
        .and_then(|scenario| scenario.satellite(&name).ok())
        .and_then(|satellite| satellite.orbit_source.tle_model().and_then(|(_, hpop)| hpop));
    assert!(after.is_none());
}
