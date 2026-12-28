use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

#[path = "../../../../tests/support/trace.rs"]
mod propagation_trace;

#[test]
#[ignore = "requires external DE440s, naif0012.tls and gm_de440.tpc"]
fn lunisolar_mission_pins_constants_axes_and_active_time_kernel() {
    use crate::modules::propagation::lunisolar as model;
    let mut engine = super::tests::vallado_00005();
    engine
        .execute("object.create.sensor", &json!({"name":"View","parent":"Vanguard","fovType":"cone","halfAngleDeg":10.,"boresight":"nadirEci"}))
        .unwrap();
    let settings = json!({"name":"Vanguard","propagator":"hpop","gravityDegree":4,"drag":true,"srp":true,"thirdBody":true,
        "stepSeconds":30.,"dragCd":2.5,"srpCr":1.2,"areaM2":12.5,"massKg":750.});
    engine.execute("propagator.set", &settings).unwrap();
    load_naif_kernel(&mut engine, "de440s.bsp");
    let request = json!({"name":"Vanguard","frame":"teme","minutes":1.});
    let rows = propagation_trace::capture(|| {
        let err = engine.execute("object.state", &request).unwrap_err().to_string();
        assert!(err.contains("naif0012.tls"), "{err}");
        load_naif_kernel(&mut engine, "naif0012.tls");
        let state = engine.execute("object.state", &request).unwrap();
        let source = &state["stateContext"]["sources"][0];
        let forces = &source["lunisolar"];
        assert_eq!(forces["id"], model::ID);
        assert_eq!(forces["spkSha256"], model::SPK_SHA256);
        assert_eq!(forces["lskSha256"], model::LSK_SHA256);
        assert_eq!(forces["gmSha256"], model::GM_SHA256);
        assert_eq!(forces["algorithmStatus"], "unproved");
        assert_eq!(source["harmonicGravity"]["degree"], 4);
        let scene = engine.scenario.as_ref().unwrap();
        let source = engine.lunisolar_source(&scene.satellites[0].orbit_source.resolved_tle_model().unwrap().1.unwrap()).unwrap();
        assert!(scene.object_state_with_ephemeris("Vanguard", Frame::Icrf, 1., Origin::Heliocentric, source).is_err());
        assert!(source.positions(Epoch::from_tai_nanoseconds(i128::MAX), true).is_err());
        for minutes in [-1., 1.] {
            let satellite = engine.mission_state("Vanguard", Frame::Teme, minutes).unwrap();
            let sensor = engine.mission_state("View", Frame::Teme, minutes).unwrap();
            let preview = scene.object_state("Vanguard", Frame::Teme, minutes).unwrap();
            assert_eq!(satellite.position, sensor.position);
            assert_eq!(satellite.velocity, sensor.velocity);
            assert_ne!(satellite.velocity, preview.velocity);
            assert!(engine.mission_state_body_fixed("View", minutes).is_ok());
        }
    });
    for name in ["engine::Engine::lunisolar_source", "scenario::Scenario::object_state_with_ephemeris", "ephem::solar::LunisolarSource::positions"] {
        for failed in [true, false] {
            assert!(rows.iter().any(|r| r["function"] == name && r["error"] == failed), "{name}: {failed}");
        }
    }
    load_naif_kernel(&mut engine, "gm_de440.tpc");
    for (id, expected) in [(10, model::SUN_GM_TDB), (301, model::MOON_GM_TDB)] {
        let gm = engine.body_constants(id).unwrap().gm.unwrap();
        assert_eq!(gm.source.sha256, model::GM_SHA256);
        assert_eq!(gm.gm_km3_s2, expected);
    }
}

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn satellite(engine: &Engine) -> String {
    engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
}

#[test]
fn propagation_contract_reports_the_configuration_used_for_an_implicit_hpop() {
    let mut engine = sample();
    let name = satellite(&engine);
    let scene = engine.scenario.as_mut().unwrap();
    let OrbitSource::Tle { propagator, hpop, .. } = &mut scene.satellites[0].orbit_source else { panic!() };
    *propagator = Propagator::Hpop;
    *hpop = None;
    let saved = scene.to_json_bytes().unwrap();
    *scene = Scenario::from_json_bytes(&saved).unwrap();
    assert_eq!(scene.satellite(&name).unwrap().orbit_source.tle_model(), Some((Propagator::Hpop, None)));
    let expected = json!(HpopOptions::default());
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(info["propagators"][0]["hpop"], expected);
    let list = engine.execute("object.list", &Value::Null).unwrap();
    assert_eq!(object_value(&list, &name).unwrap()["hpop"], expected);
    let rows = propagation_trace::capture(|| {
        let info = engine.execute("object.info", &json!({"name":name})).unwrap();
        assert_eq!(info["hpop"], expected);
    });
    assert!(rows.iter().any(|r| r["function"] == "engine::object_json" && r["output"]["propagator"] == "hpop" && r["output"]["hpop"] == expected));
    assert_eq!(engine.scenario.as_ref().unwrap().to_json_bytes().unwrap(), saved);
    let query = json!({"name":name,"frame":"teme","minutes":1.});
    let implicit = engine.execute("object.state", &query).unwrap();
    let set = engine.execute("propagator.set", &json!({"name":name,"propagator":"hpop"})).unwrap();
    assert_eq!(set["hpop"], expected);
    let explicit = engine.execute("object.state", &query).unwrap();
    for key in ["x", "y", "z", "vx", "vy", "vz", "stateContext"] {
        assert!(explicit.get(key).is_some());
        assert_eq!(implicit[key], explicit[key], "{key}");
    }
}

#[test]
fn propagation_contract_checks_fields_and_traces_without_names() {
    use stkcraft_astro::{HpopConfig, Propagator as Runtime};
    let mut engine = sample();
    let name = satellite(&engine);
    let rows = propagation_trace::capture(|| {
        let defaults = HpopConfig::default();
        assert_eq!(Runtime::parse("hpop").unwrap(), Runtime::Hpop(defaults));
        assert!(Runtime::parse("private-rejected").is_err());
        assert!(Runtime::from_kind(Propagator::J2, Some(defaults)).is_err());
        let settings = json!({"name":name,"propagator":"hpop","stepSeconds":60.125,"gravityDegree":8,
            "cd":1.25,"cr":2.,"area":35.,"mass":123.,"integrator":"rkf45_adaptive","rel_tol":1e-10,"drag":true,"thirdBody":true});
        let set = engine.execute("propagator.set", &settings).unwrap();
        let options: HpopOptions = serde_json::from_value(set["hpop"].clone()).unwrap();
        assert_eq!(options.integrator, HpopIntegrator::Rkf45);
        assert_eq!(options.step_seconds, 60.125);
        let runtime = options.into_astro();
        assert_eq!(json!(runtime), set["hpop"]);
        assert_eq!(
            runtime,
            HpopConfig {
                step_s: 60.125,
                gravity_degree: 8,
                drag_cd: 1.25,
                srp_cr: 2.,
                area_m2: 35.,
                mass_kg: 123.,
                integrator: stkcraft_astro::Integrator::Rkf45,
                rel_tol: 1e-10,
                drag: true,
                third_body: true,
                ..defaults
            }
        );
        let saved = engine.scenario.as_ref().unwrap().to_json_bytes().unwrap();
        let loaded = Scenario::from_json_bytes(&saved).unwrap();
        assert_eq!(loaded.satellite(&name).unwrap().orbit_source.resolved_tle_model(), Some((Propagator::Hpop, Some(options))));
        for field in ["gravityDegree", "stepSeconds", "drag", "srp", "thirdBody"] {
            let mut invalid = set["hpop"].clone();
            invalid.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<HpopOptions>(invalid).is_err());
        }
        let mut invalid = set["hpop"].clone();
        invalid["unknown"] = json!(1);
        assert!(serde_json::from_value::<HpopOptions>(invalid).is_err());
        for (key, bad) in [("integrator", json!("private-rejected")), ("stepSeconds", json!(0.01)), ("massKg", json!(0))] {
            let mut request = settings.clone();
            request[key] = bad;
            assert!(engine.execute("propagator.set", &request).is_err());
            assert_eq!(engine.scenario.as_ref().unwrap().to_json_bytes().unwrap(), saved);
        }
        let small = HpopConfig { step_s: 0.0001, ..defaults };
        assert!(small.validate().is_ok() && small.validate_project().is_err());
        for step_s in [HpopConfig::MIN_PROJECT_STEP_S, HpopConfig::MAX_PROJECT_STEP_S] {
            assert!(HpopConfig { step_s, ..defaults }.validate_project().is_ok());
        }
    });
    for id in [
        "modules::PropagatorKind::parse",
        "modules::Integrator::parse",
        "astro::Propagator::parse",
        "astro::Propagator::from_kind",
        "modules::HpopConfig::validate",
        "modules::HpopConfig::validate_project",
        "scenario::HpopOptions::validate",
        "engine::cmd_propagator_set",
        "engine::hpop_options",
    ] {
        let seen = |error| rows.iter().any(|r| r["function"] == id && (r["error"] != false && !r["error"].is_null()) == error);
        assert!(seen(false) && seen(true), "{id}");
    }
    for id in [
        "modules::HpopConfig::default",
        "scenario::HpopOptions::from",
        "scenario::HpopConfig::from",
        "scenario::HpopOptions::into_astro",
        "scenario::HpopOptions::default",
        "scenario::OrbitSource::resolved_tle_model",
    ] {
        assert!(rows.iter().any(|r| r["function"] == id && r["output"].is_object()), "{id}");
    }
    assert!(!json!(rows).to_string().contains("private-rejected"));
}

#[test]
fn propagation_contract_round_trips_all_model_names() {
    for input in ["sgp4", "two_body", "two-body", " TwoBody ", "J2", "j4", "hpop"] {
        let model = Propagator::parse(input).unwrap();
        assert_eq!(stkcraft_astro::Propagator::parse(input).unwrap().as_str(), model.as_str());
        assert_eq!(json!(model), model.as_str());
    }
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
            json!({"name": name, "propagator": propagator, "gravityDegree": 4, "drag": true, "srp": false, "thirdBody": false, "stepSeconds": 30.0, "dragCd": 2.5, "srpCr": 1.2, "areaM2": 12.5, "massKg": 750.0})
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
fn current_schema_round_trips_and_v3_is_rejected() {
    let dir = temp_dir();
    let path = dir.join("m3.stkcraft");
    let mut engine = sample();
    let name = satellite(&engine);
    engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "gravityDegree": 4, "stepSeconds": 45.0})).unwrap();
    let saved = engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(saved["schemaVersion"], 14);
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
