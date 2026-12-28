use super::*;

fn object_value<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
    list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name))
}

fn sample_engine() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

#[test]
fn cross_body_objects_and_global_state() {
    let mut engine = sample_engine();
    let satellite = engine
            .execute(
                "object.create.satellite",
                &json!({"name": "MARS-ORBITER", "body": "mars", "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0, "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 10.0}}),
            )
            .unwrap();
    assert_eq!(satellite.get("body").and_then(Value::as_str), Some("mars"));
    assert_eq!(satellite.get("orbitType").and_then(Value::as_str), Some("elements"));
    engine.execute("object.create.facility", &json!({"name": "MARS-BASE", "body": "mars", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
    engine.execute("object.create.target", &json!({"name": "MARS-TARGET", "body": "mars", "lat": -5.0, "lon": 30.0, "height": 0.0})).unwrap();

    assert!(engine.execute("object.state", &json!({"name":"MARS-ORBITER"})).unwrap_err().to_string().contains("verified host GM is unavailable"));
    let facility_state = engine.execute("object.state", &json!({"name": "MARS-BASE", "minutes": 0.0})).unwrap();
    assert_eq!(facility_state.get("parentBody").and_then(Value::as_str), Some("mars"));
    assert!(engine.execute("object.state", &json!({"name": "MARS-BASE", "frame": "ecef"})).is_err());

    let list = engine.execute("object.list", &Value::Null).unwrap();
    assert_eq!(object_value(&list, "MARS-ORBITER").and_then(|object| object.get("body")).and_then(Value::as_str), Some("mars"));

    let updated = engine
            .execute(
                "satellite.set",
                &json!({"name": "MARS-ORBITER", "orbit": {"semiMajorAxisKm": 9000.0, "eccentricity": 0.01, "inclinationDeg": 10.0, "raanDeg": 0.0, "argPerigeeDeg": 0.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 0.0}}),
            )
            .unwrap();
    assert_eq!(updated.get("body").and_then(Value::as_str), Some("mars"));
    let orbit = updated.get("elements").expect("elements");
    assert_eq!(orbit.get("semiMajorAxisKm").and_then(Value::as_f64), Some(9000.0));
}

#[test]
fn body_and_orbit_validation_is_enforced() {
    let mut engine = sample_engine();
    assert!(engine.execute("object.create.satellite", &json!({"name": "EARTH-ORBIT", "body":"earth", "orbit": {"semiMajorAxisKm": 7000.0, "eccentricity": 0.0, "inclinationDeg": 0.0, "raanDeg": 0.0, "argPerigeeDeg": 0.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 0.0}})).is_ok());
    assert!(engine.execute("object.state", &json!({"name": "EARTH-ORBIT"})).is_err());
    assert!(engine.execute("object.create.satellite", &json!({"name": "MARS-TLE", "body": "mars", "line1": "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999", "line2": "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345"})).is_err());
    assert!(engine.execute("object.create.satellite", &json!({"name": "MARS-NO-ORBIT", "body": "mars"})).is_err());
    assert!(engine.execute("object.create.satellite", &json!({"name": "MARS-BAD-ORBIT", "body": "mars", "orbit": {"semiMajorAxisKm": -1.0, "eccentricity": 0.0, "inclinationDeg": 0.0, "raanDeg": 0.0, "argPerigeeDeg": 0.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 0.0}})).is_err());
    assert!(engine.execute("object.create.facility", &json!({"name": "BAD", "body": "nibiru", "lat": 0.0, "lon": 0.0, "height": 0.0})).is_err());
    let name = engine
        .execute("scenario.sample", &Value::Null)
        .unwrap()
        .get("objects")
        .and_then(Value::as_array)
        .and_then(|objects| objects.first())
        .and_then(Value::as_str)
        .unwrap()
        .to_string();
    assert!(engine.execute("satellite.set", &json!({"name": name, "body": "mars"})).is_err());
}
#[test]
fn satellite_set_switches_between_earth_and_non_earth() {
    let mut engine = sample_engine();
    let name = engine
        .execute("scenario.sample", &Value::Null)
        .unwrap()
        .get("objects")
        .and_then(Value::as_array)
        .and_then(|objects| objects.first())
        .and_then(Value::as_str)
        .unwrap()
        .to_string();
    let mars = engine
            .execute(
                "satellite.set",
                &json!({
                    "name": name,
                    "body": "mars",
                    "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0, "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 10.0}
                }),
            )
            .unwrap();
    assert_eq!(mars.get("body").and_then(Value::as_str), Some("mars"));
    assert_eq!(mars.get("orbitType").and_then(Value::as_str), Some("elements"));
    assert!(mars.get("elements").is_some_and(|elements| !elements.is_null()));

    let earth = engine
        .execute(
            "satellite.set",
            &json!({
                "name": name,
                "body": "earth",
                "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345"
            }),
        )
        .unwrap();
    assert_eq!(earth.get("body").and_then(Value::as_str), Some("earth"));
    assert_eq!(earth.get("orbitType").and_then(Value::as_str), Some("tle"));
    assert!(earth.get("elements").is_none_or(|elements| elements.is_null()));
    assert!(earth.get("spkTarget").is_none_or(|target| target.is_null()));
    let satellite = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    assert_eq!(satellite.body, BodyId::Earth);
    assert!(satellite.orbit_source.elements().is_none());
    assert!(satellite.orbit_source.tle().unwrap().line1.starts_with("1 24876U"));
}
#[test]
fn terrestrial_states_reject_unimplemented_barycentric_conversion() {
    let mut engine = sample_engine();
    let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
    let geo = engine.execute("object.state", &json!({"name": name, "minutes": 0.0})).unwrap();
    assert_eq!(geo.get("origin").and_then(Value::as_str), Some("geocentric"));
    assert!(engine.execute("object.state", &json!({"name": name, "minutes": 0.0, "origin": "heliocentric"})).is_err());
    assert!(engine.execute("object.state", &json!({"name": name, "origin": "ssb"})).is_err());
    assert!(engine.execute("object.state", &json!({"name": name, "origin": "bogus"})).is_err());
    assert!(engine.execute("object.state", &json!({"name": name, "origin": "heliocentric", "frame": "ecef"})).is_err());
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"GROUND","lat":0.0,"lon":0.0,"height":0.0})).unwrap();
    engine.execute("object.create.sensor", &json!({"name":"SENSOR","parent":"GROUND","halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0})).unwrap();
    for object in ["GROUND", "SENSOR"] {
        for origin in ["ssb", "heliocentric"] {
            assert!(engine.execute("object.state", &json!({"name": object, "origin": origin})).is_err());
        }
    }
}
fn push_i32(bytes: &mut [u8], offset: usize, value: i32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn push_f64(bytes: &mut [u8], offset: usize, value: f64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

/// Synthetic SPK type 9 with Earth (399) relative to SSB (0), covering the sample epoch.
fn synthetic_spk_earth_ssb() -> Vec<u8> {
    let mut bytes = vec![0u8; 1024 * 9];
    bytes[0..8].copy_from_slice(b"DAF/SPK ");
    push_i32(&mut bytes, 8, 2);
    push_i32(&mut bytes, 12, 6);
    push_i32(&mut bytes, 76, 2);
    push_f64(&mut bytes, 1024, 0.0);
    push_f64(&mut bytes, 1032, 0.0);
    push_f64(&mut bytes, 1040, 1.0);
    let summary = 1048;
    push_f64(&mut bytes, summary, -1.0e9);
    push_f64(&mut bytes, summary + 8, 1.0e9);
    push_i32(&mut bytes, summary + 16, 399);
    push_i32(&mut bytes, summary + 20, 0);
    push_i32(&mut bytes, summary + 24, 1);
    push_i32(&mut bytes, summary + 28, 9);
    push_i32(&mut bytes, summary + 32, 1025);
    push_i32(&mut bytes, summary + 36, 1040);
    let data = 8192;
    let states = [(-1.0e9, 1.5e8, 0.0, 0.0, 0.0, 29.78, 0.0), (1.0e9, 1.5e8, 0.0, 0.0, 0.0, 29.78, 0.0)];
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

/// Synthetic SPK type 9 edge target->center with broad coverage at the sample epoch.
pub(crate) fn synthetic_spk_edge(target: i32, center: i32, x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut bytes = vec![0u8; 1024 * 9];
    bytes[0..8].copy_from_slice(b"DAF/SPK ");
    push_i32(&mut bytes, 8, 2);
    push_i32(&mut bytes, 12, 6);
    push_i32(&mut bytes, 76, 2);
    push_f64(&mut bytes, 1024, 0.0);
    push_f64(&mut bytes, 1032, 0.0);
    push_f64(&mut bytes, 1040, 1.0);
    let summary = 1048;
    push_f64(&mut bytes, summary, -1.0e9);
    push_f64(&mut bytes, summary + 8, 1.0e9);
    push_i32(&mut bytes, summary + 16, target);
    push_i32(&mut bytes, summary + 20, center);
    push_i32(&mut bytes, summary + 24, 1);
    push_i32(&mut bytes, summary + 28, 9);
    push_i32(&mut bytes, summary + 32, 1025);
    push_i32(&mut bytes, summary + 36, 1040);
    let data = 8192;
    let states = [(-1.0e9, x, y, z, 0.0, 0.0, 0.0), (1.0e9, x, y, z, 0.0, 0.0, 0.0)];
    let mut word = data;
    for (_, px, py, pz, vx, vy, vz) in states {
        for value in [px, py, pz, vx, vy, vz] {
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
fn spk_is_shared_by_object_state_orbit_report_and_access() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let name = engine.require_scenario().unwrap().satellites.first().unwrap().name.clone();
    engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-42);
    let scenario = engine.require_scenario().unwrap();
    let ecef = stkcraft_frames::transform(
        Frame::Icrf,
        Frame::Ecef,
        stkcraft_math::Vec3::new(7000.0, 0.0, 0.0),
        scenario.epoch,
        &scenario.eop.clone().unwrap_or_default(),
    )
    .unwrap();
    let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(ecef);
    engine
        .execute("object.create.facility", &json!({"body": "earth", "name":"GS", "lat":lat.to_degrees(), "lon":lon.to_degrees(), "height":0.0}))
        .unwrap();
    let path = std::env::temp_dir().join(format!("stkcraft-state-service-{}.bsp", std::process::id()));
    let mut kernel = synthetic_spk_edge(-42, 399, 7000.0, 0.0, 0.0);
    let et = engine.spice_et(engine.require_scenario().unwrap().epoch).unwrap();
    // The sample starts only 0.1 s inside coverage; velocity conversion must
    // not require a kernel state before the segment starts.
    push_f64(&mut kernel, 1048, et - 0.1);
    std::fs::write(&path, kernel).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
    let refused = engine.execute("object.state", &json!({"name":name, "frame":"icrf", "origin":"geocentric"})).unwrap_err().to_string();
    assert!(refused.contains(SPK_REFUSAL), "{refused}");
    let state = engine.execute("kernel.state", &json!({"target":-42, "center":399, "et":et})).unwrap();
    assert!((state["x"].as_f64().unwrap() - 7000.0).abs() < 1e-6);
    assert!(engine.execute("satellite.state", &json!({"name":name, "minutes":0.0})).is_err());
    assert!(engine.execute("propagate.track", &json!({"name":name, "minutes":1.0, "step":0.5})).is_err());
    engine.execute("object.create.sensor", &json!({"name":"PAYLOAD", "parent":name, "halfAngleDeg":30.0, "azDeg":0.0, "elDeg":0.0})).unwrap();
    assert!(engine.execute("object.state", &json!({"name":"PAYLOAD", "frame":"icrf", "origin":"geocentric"})).is_err());
    assert!(engine.mission_state(&name, Frame::Ecef, 0.0).is_err());
    assert!(engine.execute("object.state", &json!({"name":name, "frame":"ecef"})).is_err());
    let output_path = std::env::temp_dir().join(format!("stkcraft-spk-export-{}.txt", std::process::id()));
    std::fs::write(&output_path, b"unchanged").unwrap();
    assert!(
        engine.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0,"path":output_path})).is_err()
    );
    assert_eq!(std::fs::read(&output_path).unwrap(), b"unchanged");
    assert!(
        engine
            .execute("report.chart", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0,"format":"svg","path":output_path}))
            .is_err()
    );
    assert_eq!(std::fs::read(&output_path).unwrap(), b"unchanged");
    assert!(engine.execute("access.compute", &json!({"from":"GS", "to":name, "startMinutes":0.0, "stopMinutes":1.0})).is_err());
    let moving_path = std::env::temp_dir().join(format!("stkcraft-moving-service-{}.bsp", std::process::id()));
    let mut moving = synthetic_spk_edge(-44, 399, 7000.0, 0.0, 0.0);
    push_f64(&mut moving, 1048, et - 0.1);
    push_f64(&mut moving, 8192 + 4 * 8, 7.0);
    push_f64(&mut moving, 8192 + 10 * 8, 7.0);
    std::fs::write(&moving_path, moving).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((moving_path).as_ref())).unwrap();
    engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-44);
    assert!(engine.mission_state(&name, Frame::Ecef, 0.0).is_err());
    assert!(engine.execute("object.state", &json!({"name":name, "frame":"icrf"})).unwrap_err().to_string().contains(SPK_REFUSAL));
    let moving_state = engine.execute("kernel.state", &json!({"target":-44, "center":399, "et":et})).unwrap();
    assert_eq!(moving_state["velocityTimeScale"], "TDB");
    assert!((moving_state["vy"].as_f64().unwrap() - 7.0).abs() < 1e-12);
    engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-43);
    assert!(engine.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0})).is_err());
    assert!(engine.execute("access.compute", &json!({"from":"GS", "to":name, "startMinutes":0.0, "stopMinutes":1.0})).is_err());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(moving_path).unwrap();
}

#[test]
fn mission_state_reports_when_no_scenario_is_loaded() {
    let error = Engine::new().mission_state("missing", Frame::Icrf, 0.0).unwrap_err().to_string();
    assert!(error.contains("no scenario"), "{error}");
}

#[test]
fn gm_validation_rejects_unbounded_or_invalid_public_bindings_before_copy() {
    let mut engine = sample_engine();
    let binding = GmBinding {
        dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
        naif_id: 399,
        path: "C:/pck.tpc".into(),
        sha256: "a".repeat(64),
        variable: "BODY399_GM".into(),
        gm_bits: format!("{:016x}", 398600.0_f64.to_bits()),
        source_kind: "user-supplied".into(),
    };
    engine.scenario.as_mut().unwrap().gm_bindings = vec![binding.clone(); 33];
    assert!(engine.prepare_gm_validation().is_err());
    let mut invalid = binding.clone();
    invalid.sha256 = "invalid".into();
    engine.scenario.as_mut().unwrap().gm_bindings = vec![invalid];
    assert!(engine.prepare_gm_validation().is_err());
    let mut paths = Vec::new();
    for (index, id) in [10, 199, 299, 399, 499].into_iter().enumerate() {
        let mut item = binding.clone();
        item.naif_id = id;
        item.variable = format!("BODY{id}_GM");
        item.path = format!("C:/kernel-{index}.tpc");
        paths.push(item);
    }
    engine.scenario.as_mut().unwrap().gm_bindings = paths;
    assert!(engine.prepare_gm_validation().is_err());
}

#[test]
fn gm_validation_rejects_scenario_replacement_with_identical_contents() {
    let mut engine = sample_engine();
    let old = engine.prepare_gm_validation().unwrap().validate();
    assert!(engine.mission_snapshot_from_validation(&old).is_ok());
    engine.scenario = engine.scenario.clone();
    assert!(engine.mission_snapshot_from_validation(&old).is_err());
}

#[test]
fn multiple_hosts_share_one_external_pck_identity() {
    let dir = std::env::temp_dir().join(format!("stkcraft-gm-multiple-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("multi.tpc");
    let bytes = b"KPL/PCK\n\\begindata\nBODY499_GM = 4000\nBODY699_GM = 9000\n";
    std::fs::write(&path, bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(bytes));
    let mut engine = sample_engine();
    for id in [499, 699] {
        engine.execute("kernel.bind_gm", &json!({"body":id,"path":path,"sha256":hash,"dynamicalConvention":"barycentricTdbScaled"})).unwrap();
    }
    let snapshot = engine.mission_snapshot();
    assert_eq!(engine.verified_host_gm_with(BodyId::Mars, &snapshot.gm).unwrap(), 4000.0);
    assert_eq!(engine.verified_host_gm_with(BodyId::Saturn, &snapshot.gm).unwrap(), 9000.0);
}

#[test]
fn gm_binding_requires_explicit_supported_dynamical_convention() {
    let dir = std::env::temp_dir().join(format!("stkcraft-gm-convention-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("gm.tpc");
    let bytes = b"KPL/PCK\n\\begindata\nBODY499_GM = 4000\n";
    std::fs::write(&path, bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(bytes));
    let mut engine = sample_engine();
    for convention in [None, Some("unknown"), Some("geocentricTtScaled")] {
        let mut params = json!({"body":499,"path":path,"sha256":hash});
        if let Some(convention) = convention {
            params["dynamicalConvention"] = json!(convention);
        }
        assert!(engine.execute("kernel.bind_gm", &params).is_err());
        assert!(engine.scenario.as_ref().unwrap().gm_bindings.is_empty());
    }
}

#[test]
fn tdb_element_states_and_exports_fail_closed_even_with_verified_earth_gm() {
    let dir = std::env::temp_dir().join(format!("stkcraft-tdb-scale-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pck = dir.join("gm.tpc");
    let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 4000\n";
    std::fs::write(&pck, bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(bytes));
    let mut engine = sample_engine();
    engine.execute("kernel.bind_gm", &json!({"body":399,"path":pck,"sha256":hash,"dynamicalConvention":"barycentricTdbScaled"})).unwrap();
    engine
        .execute(
            "object.create.satellite",
            &json!({"name":"TDB-PROBE","body":"earth","orbit":{
                "epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":1000.0,
                "eccentricity":0.0,"inclinationDeg":0.0,"raanDeg":0.0,"argPerigeeDeg":0.0,"trueAnomalyDeg":0.0
            }}),
        )
        .unwrap();
    engine.execute("object.create.sensor", &json!({"name":"TDB-SENSOR","parent":"TDB-PROBE","halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0})).unwrap();
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"GROUND","lat":0.0,"lon":0.0,"height":0.0})).unwrap();
    let scenario = engine.require_scenario().unwrap();
    assert!(!scenario.facilities.is_empty());
    assert!(scenario.satellites.iter().any(|satellite| satellite.orbit_source.tle().is_some()));
    for name in ["TDB-PROBE", "TDB-SENSOR"] {
        assert!(engine.mission_state(name, Frame::Icrf, 0.0).is_err());
        assert!(engine.execute("object.state", &json!({"name":name,"frame":"icrf"})).is_err());
    }
    assert!(engine.mission_orbit_period_minutes("TDB-PROBE").is_err());
    let output = dir.join("report.txt");
    std::fs::write(&output, b"unchanged").unwrap();
    assert!(
        engine.execute("report.generate", &json!({"kind":"orbit","target":"TDB-PROBE","fromMinutes":0.0,"toMinutes":1.0,"path":output})).is_err()
    );
    assert_eq!(std::fs::read(&output).unwrap(), b"unchanged");
    assert!(
        engine
            .execute("report.chart", &json!({"kind":"orbit","target":"TDB-PROBE","fromMinutes":0.0,"toMinutes":1.0,"format":"svg","path":output}))
            .is_err()
    );
    assert_eq!(std::fs::read(&output).unwrap(), b"unchanged");
    assert!(engine.execute("propagate.track", &json!({"name":"TDB-PROBE","minutes":1.0,"step":1.0})).is_err());
}

#[test]
fn element_state_rejects_unverified_or_modified_host_spk() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let epoch = engine.require_scenario().unwrap().epoch.tai_seconds_f64();
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    let sat = engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap();
    sat.body = BodyId::Mars;
    sat.orbit_source = OrbitSource::Elements(OrbitElements {
        dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
        epoch_tai: stkcraft_time::Epoch::from_tai_seconds_f64(epoch).unwrap(),
        frame: stkcraft_scenario::ElementFrame::Icrf,
        semi_major_axis_km: 1000.0,
        eccentricity: 0.0,
        inclination_deg: 0.0,
        raan_deg: 0.0,
        arg_perigee_deg: 0.0,
        true_anomaly_deg: 0.0,
    });
    let dir = std::env::temp_dir().join(format!("stkcraft-gm-spk-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pck = dir.join("gm.tpc");
    let pck_bytes = b"KPL/PCK\n\\begindata\nBODY499_GM = 4000\n";
    std::fs::write(&pck, pck_bytes).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":499,"path":pck,"dynamicalConvention":"barycentricTdbScaled","sha256":format!("{:x}", Sha256::digest(pck_bytes))}),
        )
        .unwrap();
    engine.require_scenario_mut().unwrap().add_sensor("PROBE-SENSOR", &name, 5.0, 0.0, 0.0, None).unwrap();
    let spk_path = dir.join("host.bsp");
    let spk_bytes = synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0);
    std::fs::write(&spk_path, &spk_bytes).unwrap();
    let mut unverified = sample_engine();
    unverified.scenario = engine.scenario.clone();
    assert!(unverified.execute("kernel.load", &json!({"path":spk_path})).unwrap_err().to_string().contains("SHA-256"));
    assert_eq!(unverified.execute("kernel.list", &Value::Null).unwrap()["count"], 0);
    let spk = Engine::prepare_verified_spk(&spk_path, &format!("{:x}", Sha256::digest(&spk_bytes))).unwrap();
    engine.install_verified_spk(spk).unwrap();
    assert!(engine.mission_state(&name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("coordinate-scale-aware"));
    assert!(engine.element_host_state(BodyId::Mars, Epoch::from_tai_seconds_f64(epoch).unwrap()).is_ok());
    let mut changed = spk_bytes;
    changed[8192 + 12 * 8] ^= 1;
    std::fs::write(&spk_path, changed).unwrap();
    assert!(engine.mission_state(&name, Frame::Icrf, 0.0).is_err());
    assert!(engine.element_host_state(BodyId::Mars, Epoch::from_tai_seconds_f64(epoch).unwrap()).is_err());
}

#[test]
fn bound_pck_gm_drives_elements_independently_of_kernel_load_order_and_survives_reload() {
    let mut engine = sample_engine();
    let epoch = engine.require_scenario().unwrap().epoch.tai_seconds_f64();
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    let sat = engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap();
    sat.body = BodyId::Earth;
    sat.orbit_source = OrbitSource::Elements(OrbitElements {
        dynamical_convention: DynamicalConvention::GeocentricTtScaled,
        epoch_tai: stkcraft_time::Epoch::from_tai_seconds_f64(epoch).unwrap(),
        frame: stkcraft_scenario::ElementFrame::Icrf,
        semi_major_axis_km: 1000.0,
        eccentricity: 0.0,
        inclination_deg: 0.0,
        raan_deg: 0.0,
        arg_perigee_deg: 0.0,
        true_anomaly_deg: 0.0,
    });
    let dir = std::env::temp_dir().join(format!("stkcraft-gm-binding-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = dir.join("gm-a.tpc");
    let second = dir.join("gm-b.tpc");
    let project = dir.join("bound.stkcraft");
    std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 4000\n").unwrap();
    std::fs::write(&second, "KPL/PCK\n\\begindata\nBODY399_GM = 9000\n").unwrap();
    assert!(engine.mission_state(&name, Frame::Icrf, 0.0).is_err());
    let first_hash = format!("{:x}", Sha256::digest(std::fs::read(&first).unwrap()));
    assert!(engine.execute("kernel.bind_gm", &json!({"body":399,"path":first})).is_err());
    engine.execute("kernel.bind_gm", &json!({"body":399,"path":first,"sha256":first_hash,"dynamicalConvention":"geocentricTtScaled"})).unwrap();
    engine.require_scenario_mut().unwrap().add_sensor("PROBE-SENSOR", &name, 5.0, 0.0, 0.0, None).unwrap();
    let sensor_state = engine.execute("object.state", &json!({"name":"PROBE-SENSOR", "frame":"icrf"})).unwrap();
    assert_eq!(sensor_state["gmSource"]["variable"], "BODY399_GM");
    assert!(engine.execute("propagate.track", &json!({"name":name,"minutes":1.0,"step":1.0})).is_err());
    assert!(engine.interactive_mission_state(&name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("background PCK verification"));
    let bound_before = engine.scenario.as_ref().unwrap().gm_bindings.clone();
    for invalid in [json!(null), json!(7), json!("not-a-hash")] {
        assert!(engine.execute("kernel.bind_gm", &json!({"body":399,"path":first,"sha256":invalid})).is_err());
        assert_eq!(engine.scenario.as_ref().unwrap().gm_bindings, bound_before);
    }
    assert!(
        engine
            .execute("kernel.bind_gm", &json!({"body":399,"path":second,"sha256":"0000000000000000000000000000000000000000000000000000000000000000"}))
            .is_err()
    );
    assert_eq!(engine.scenario.as_ref().unwrap().gm_bindings, bound_before);
    let snapshot = engine.mission_snapshot();
    let before = snapshot.mission_state(&name, Frame::Icrf, 0.0).unwrap();
    std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 5000\n").unwrap();
    let stable = snapshot.mission_state(&name, Frame::Icrf, 0.0).unwrap();
    assert_eq!(before.position, stable.position);
    assert!(engine.mission_state(&name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("SHA-256 mismatch"));
    drop(snapshot);
    let undo = engine.execute("edit.undo", &json!({})).unwrap();
    assert!(undo["info"]["gmBindings"].as_array().unwrap().is_empty());
    let redo = engine.execute("edit.redo", &json!({})).unwrap();
    assert!(redo["info"]["gmBindings"][0]["status"].as_str().unwrap().contains("SHA-256 mismatch"));
    std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 4000\n").unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((second).as_ref())).unwrap();
    let elapsed = 250.0 * std::f64::consts::PI;
    let host = engine.resolved_host_state(BodyId::Earth, Epoch::from_tai_seconds_f64(epoch + elapsed).unwrap(), 0).unwrap().0;
    let state = engine.mission_state(&name, Frame::Icrf, elapsed / 60.0).unwrap();
    let relative = state.position - host.position_km;
    let velocity = state.velocity - host.velocity_km_s;
    assert!((relative - stkcraft_math::Vec3::new(0.0, 1000.0, 0.0)).norm() < 1e-5, "{relative:?}");
    assert!((velocity - stkcraft_math::Vec3::new(-2.0, 0.0, 0.0)).norm() < 1e-8, "{velocity:?}");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let mut reopened = Engine::new();
    reopened.execute("kernel.load", &fixture_kernel_params((second).as_ref())).unwrap();
    reopened.execute("scenario.load", &json!({"path":project})).unwrap();
    let restored = reopened.mission_state(&name, Frame::Icrf, elapsed / 60.0).unwrap();
    assert!((restored.position - state.position).norm() < 1e-6);
    assert!((reopened.mission_orbit_period_minutes(&name).unwrap() - 1000.0 * std::f64::consts::PI / 60.0).abs() < 1e-10);
    let report = reopened.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0,"toMinutes":1.0})).unwrap();
    let state_response = reopened.execute("object.state", &json!({"name":name, "frame":"icrf"})).unwrap();
    assert_eq!(report["gmSource"], state_response["gmSource"]);
    let mounted = reopened.execute("report.preview", &json!({"kind":"orbit","target":"PROBE-SENSOR","fromMinutes":0.,"toMinutes":1.})).unwrap();
    assert_eq!(mounted["gmSource"], report["gmSource"]);
    assert_eq!(mounted["samples"], report["samples"]);
    assert_eq!(mounted["stateContext"]["sources"], sensor_state["stateContext"]["sources"]);
    assert!(
        reopened
            .execute(
                "report.chart",
                &json!({"kind":"orbit","target":"PROBE-SENSOR","fromMinutes":0.,"toMinutes":1.,
        "format":"svg","path":dir.join("sensor.svg")})
            )
            .unwrap_err()
            .to_string()
            .contains("provenance")
    );
    assert!(!dir.join("sensor.svg").exists());
    for output in [&state_response, &sensor_state, &report] {
        assert!(!output.to_string().contains("gm-a.tpc"));
        assert!(!output.to_string().contains("stkcraft-gm-binding"));
    }
    assert_eq!(report["stateContext"]["sources"][0]["gmSha256"], state_response["gmSource"]["sha256"]);
    assert_eq!(report["stateContext"]["sources"], state_response["stateContext"]["sources"]);
    assert!(report["content"].as_str().unwrap().contains(report["gmSource"]["sha256"].as_str().unwrap()));
    assert!(
        reopened
            .execute(
                "report.chart",
                &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0,
            "format":"png", "path":dir.join("chart.png")})
            )
            .unwrap_err()
            .to_string()
            .contains("provenance")
    );
    for origin in ["heliocentric", "ssb"] {
        assert!(reopened.execute("object.state", &json!({"name":name, "frame":"icrf", "origin":origin})).is_err());
    }
    assert!(reopened.execute("access.compute", &json!({"from":"Goldstone","to":name,"startMinutes":0.0,"stopMinutes":1.0})).is_err());
    let mut bad_document: Value = serde_json::from_slice(&std::fs::read(&project).unwrap()).unwrap();
    bad_document["gmBindings"][0]["gmBits"] = json!(format!("{:016x}", 5000.0_f64.to_bits()));
    let mismatch = dir.join("mismatch.stkcraft");
    std::fs::write(&mismatch, serde_json::to_vec(&bad_document).unwrap()).unwrap();
    let mut mismatched = Engine::new();
    let info = mismatched.execute("scenario.load", &json!({"path":mismatch})).unwrap();
    assert!(info["gmBindings"][0]["status"].as_str().unwrap().contains("GM mismatch"));
    assert!(mismatched.mission_state(&name, Frame::Icrf, 0.0).is_err());
    bad_document["gmBindings"][0]["path"] = json!(dir.join("missing.tpc"));
    let missing = dir.join("missing.stkcraft");
    std::fs::write(&missing, serde_json::to_vec(&bad_document).unwrap()).unwrap();
    let mut absent = Engine::new();
    let info = absent.execute("scenario.load", &json!({"path":missing})).unwrap();
    assert!(info["gmBindings"][0]["status"].as_str().unwrap().contains("unavailable"));
    assert!(absent.mission_state(&name, Frame::Icrf, 0.0).is_err());
    std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 5000\n").unwrap();
    let mut tampered = Engine::new();
    let info = tampered.execute("scenario.load", &json!({"path":project})).unwrap();
    assert!(info["gmBindings"][0]["status"].as_str().unwrap().contains("SHA-256 mismatch"));
    assert!(tampered.mission_state(&name, Frame::Icrf, 0.0).is_err());
}

#[test]
fn surface_states_reject_kernel_host_and_elements_require_verified_gm() {
    let mut engine = sample_engine();
    let satellite_name = engine.require_scenario().unwrap().satellites.first().unwrap().name.clone();
    engine
        .execute(
            "satellite.set",
            &json!({"name":&satellite_name, "body":body_slug(BodyId::Mars), "orbit":OrbitElements {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
                    frame: stkcraft_scenario::ElementFrame::Icrf,
                    semi_major_axis_km: 8000.0,
                    eccentricity: 0.0,
                    inclination_deg: 0.0,
                    raan_deg: 0.0,
                    arg_perigee_deg: 0.0,
                    true_anomaly_deg: 0.0,
                } }),
        )
        .unwrap();
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
    assert!(engine.mission_state(&satellite_name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("verified host GM is unavailable"));
    let path = std::env::temp_dir().join(format!("stkcraft-mars-host-{}.bsp", std::process::id()));
    std::fs::write(&path, synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
    for minutes in [0.0, 2.0] {
        assert!(engine.mission_state("MARS-BASE", Frame::Icrf, minutes).is_err());
    }
    assert!(engine.mission_state(&satellite_name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("verified host GM is unavailable"));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn invalid_host_kernel_state_is_not_replaced_by_analytic_data() {
    let mut engine = sample_engine();
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
    let path = std::env::temp_dir().join(format!("stkcraft-mars-invalid-host-{}.bsp", std::process::id()));
    let mut bytes = synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0);
    push_f64(&mut bytes, 8192, f64::NAN);
    std::fs::write(&path, bytes).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
    assert!(engine.mission_state("MARS-BASE", Frame::Icrf, 0.0).is_err());
    assert!(engine.scene_states().is_err(), "invalid kernel data must not silently become an analytic scene");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn missing_child_kernel_does_not_mix_analytic_state_with_kernel_parent() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
    engine
        .execute("object.create.sensor", &json!({"name":"MARS-SENSOR", "parent":"MARS-BASE", "halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0}))
        .unwrap();
    let tai = engine.require_scenario().unwrap().epoch;
    let (earth, earth_source) = engine.resolved_host_state(BodyId::Earth, tai, 0).unwrap();
    assert_eq!(earth.position_km, stkcraft_math::Vec3::ZERO);
    assert_eq!(earth.velocity_km_s, stkcraft_math::Vec3::ZERO);
    assert_eq!(earth_source, "identity");
    let (analytic_mars, source) = engine.resolved_host_state(BodyId::Mars, tai, 0).unwrap();
    assert_eq!(source, "analytic");
    assert_eq!(analytic_mars.position_km, BodyId::Mars.state(Origin::Geocentric, tai).unwrap().position_icrf_km);
    assert!(engine.mission_state("MARS-BASE", Frame::Icrf, 0.0).is_ok());
    assert!(engine.mission_state("MARS-SENSOR", Frame::Icrf, 0.0).is_ok());
    let facility = engine.execute("object.state", &json!({"name":"MARS-BASE", "frame":"icrf"})).unwrap();
    assert_eq!(facility["parentSource"], "analytic");
    assert_eq!(facility["parentAccuracy"], "unverified");
    let earth_satellite = engine.require_scenario().unwrap().satellites[0].name.clone();
    let earth_before = engine.mission_state(&earth_satellite, Frame::Icrf, 0.0).unwrap();

    let dir = std::env::temp_dir().join(format!("stkcraft-host-boundary-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sun = dir.join("sun.bsp");
    std::fs::write(&sun, synthetic_spk_edge(10, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&sun)).unwrap();
    assert!(engine.mission_host_position(BodyId::Mars, 0.0).is_err());
    assert!(engine.mission_state("MARS-BASE", Frame::Icrf, 0.0).is_err());
    assert!(engine.mission_state("MARS-SENSOR", Frame::Icrf, 0.0).is_err());
    assert_eq!(engine.resolved_host_state(BodyId::Earth, tai, 0).unwrap().1, "identity");
    assert_eq!(engine.mission_state(&earth_satellite, Frame::Icrf, 0.0).unwrap().position, earth_before.position);

    let mars = dir.join("mars.bsp");
    std::fs::write(&mars, synthetic_spk_edge(499, 10, 4000.0, 5000.0, 6000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&mars)).unwrap();
    let (resolved, source) = engine.resolved_host_state(BodyId::Mars, tai, 0).unwrap();
    assert_eq!(source, "kernel");
    let et = engine.spice_et(tai).unwrap();
    let native = engine.execute("kernel.state", &json!({"target":499,"center":399,"et":et})).unwrap();
    let expected = stkcraft_math::Vec3::new(native["x"].as_f64().unwrap(), native["y"].as_f64().unwrap(), native["z"].as_f64().unwrap());
    assert!((resolved.position_km - expected).norm() < 1e-9);
}

#[test]
fn host_epoch_outside_a_loaded_spk_is_an_error_not_an_analytic_fallback() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
    let earth_satellite = engine.require_scenario().unwrap().satellites[0].name.clone();
    let tai = engine.require_scenario().unwrap().epoch;
    let et = engine.spice_et(tai).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-host-coverage-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A kernel that does not describe Mars leaves its labelled analytic state available.
    let jupiter = dir.join("jupiter.bsp");
    std::fs::write(&jupiter, synthetic_spk_edge(599, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&jupiter)).unwrap();
    assert_eq!(engine.resolved_host_state(BodyId::Mars, tai, 0).unwrap().1, "analytic");
    // A Mars kernel covering only ET [et + 1000 s, et + 2000 s].
    let mut bytes = synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0);
    push_f64(&mut bytes, 1048, et + 1000.0);
    push_f64(&mut bytes, 1056, et + 2000.0);
    // Give the two type 9 nodes a nonzero X velocity (km per ET second).
    for offset in [8192 + 3 * 8, 8192 + 9 * 8] {
        push_f64(&mut bytes, offset, 1.25);
    }
    let mars = dir.join("mars-window.bsp");
    std::fs::write(&mars, bytes).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&mars)).unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let error = engine.resolved_host_state(BodyId::Mars, tai, 0).unwrap_err().to_string();
    let inside_tai = tai.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(1500.0).unwrap()).unwrap();
    let (inside, inside_source) = engine.resolved_host_state(BodyId::Mars, inside_tai, 0).unwrap();
    drop(guard);
    assert!(error.contains("no loaded SPK chain to Earth") && error.contains("NAIF 499"), "{error}");
    assert_eq!(inside_source, "kernel");
    // SPK states are J2000; compare with the engine's own ICRF kernel query at the same ET.
    let inside_et = engine.spice_et(inside_tai).unwrap();
    let native = engine.execute("kernel.state", &json!({"target":499,"center":399,"et":inside_et})).unwrap();
    let expected = stkcraft_math::Vec3::new(native["x"].as_f64().unwrap(), native["y"].as_f64().unwrap(), native["z"].as_f64().unwrap());
    assert!((inside.position_km - expected).norm() < 1e-9, "{:?} vs {expected:?}", inside.position_km);
    let source = engine.kernel_time_model().unwrap();
    let rate = source.model.rate_from_epoch(inside_tai).unwrap();
    assert_ne!(rate, 1.);
    let native_vx = native["vx"].as_f64().unwrap();
    assert!(native_vx.abs() > 1.);
    assert!((inside.velocity_km_s.x - native_vx * rate).abs() < 1e-14);
    assert!(engine.mission_host_position(BodyId::Mars, 0.0).is_err());
    assert!(engine.mission_host_position(BodyId::Mars, 25.0).is_ok());
    assert!(engine.mission_state("MARS-BASE", Frame::Icrf, 0.0).is_err());
    assert!(engine.execute("object.state", &json!({"name":"MARS-BASE", "frame":"icrf"})).is_err());
    assert!(engine.mission_state(&earth_satellite, Frame::Icrf, 0.0).is_ok(), "Earth objects are unaffected");
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::kernel_host_state").collect();
    // One fixed point per lookup, including the out-of-coverage request.
    assert_eq!(records.iter().filter(|record| record["function"] == "time::SpiceTimeModel::evaluate").count(), 2);
    assert!(traced.iter().any(|entry| entry["input"]["lsk_sha256"] == source.sha256 && entry["input"]["d_et_d_tai"] == rate));
    assert!(
        traced.iter().any(|record| record["input"]["naif_id"] == 499
            && record["error"].as_str().is_some_and(|error| error.contains("no loaded SPK chain to Earth")))
    );
    assert!(traced.iter().any(|record| record["input"]["naif_id"] == 499 && record["output"]["outcome"] == "kernel"));
    drop(records);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scene_states_mark_kernel_described_bodies_without_a_chain_instead_of_omitting_them() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let tai = engine.require_scenario().unwrap().epoch;
    let et = engine.spice_et(tai).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-scene-coverage-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let jupiter = dir.join("jupiter.bsp");
    std::fs::write(&jupiter, synthetic_spk_edge(599, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&jupiter)).unwrap();
    let scene = engine.scene_states().unwrap();
    assert!(scene.kernel_unavailable.is_empty(), "undescribed bodies keep their labelled analytic state: {:?}", scene.kernel_unavailable);
    // A Mars kernel covering only ET [et + 1000 s, et + 2000 s].
    let mut bytes = synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0);
    push_f64(&mut bytes, 1048, et + 1000.0);
    push_f64(&mut bytes, 1056, et + 2000.0);
    let mars = dir.join("mars-window.bsp");
    std::fs::write(&mars, bytes).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&mars)).unwrap();
    let scene = engine.scene_states().unwrap();
    assert!(!scene.body_positions.contains_key("mars"));
    assert_eq!(scene.kernel_unavailable.iter().map(String::as_str).collect::<Vec<_>>(), ["mars"], "only the kernel-described body");
    assert!(engine.mission_host_position(BodyId::Mars, 0.0).is_err(), "the scene agrees with the host resolver");
    // Inside the kernel window the body is a kernel state again.
    engine.minutes = 25.0;
    let inside = engine.scene_states().unwrap();
    assert!(inside.body_positions.contains_key("mars") && inside.kernel_unavailable.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[derive(Default)]
struct TraceCapture(std::sync::Mutex<Vec<serde_json::Value>>);

impl stkcraft_trace::Sink for TraceCapture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: serde_json::Value) {
        self.0.lock().unwrap().push(fields);
    }
}

#[test]
fn host_resolution_uses_the_typed_parent_and_traces_each_level() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let tai = engine.require_scenario().unwrap().epoch;
    let path = std::env::temp_dir().join(format!("stkcraft-typed-parent-{}.bsp", std::process::id()));
    std::fs::write(&path, synthetic_spk_edge(10, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let error = engine.resolved_host_state(BodyId::Mars, tai, 0).unwrap_err();
    let (_, sun_source) = engine.resolved_host_state(BodyId::Sun, tai, 0).unwrap();
    drop(guard);
    assert!(error.to_string().contains("no compatible SPK chain"), "{error}");
    assert_eq!(sun_source, "kernel");
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::resolved_host_state").collect();
    assert!(
        traced.iter().any(|record| record["input"]["naif_id"] == 10 && record["input"]["depth"] == 1 && record["output"]["source"] == "kernel"),
        "Mars's parent check resolves the Sun one level down: {traced:?}"
    );
    assert!(traced.iter().any(|record| record["input"]["naif_id"] == 499
        && record["input"]["depth"] == 0
        && record["error"].as_str().is_some_and(|error| error.contains("no compatible SPK chain"))));
    assert!(traced.iter().all(|record| record["input"]["time_scale"] == "TAI"));
    drop(records);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn untyped_catalogue_owner_is_rejected_as_unsupported() {
    let mut engine = sample_engine();
    let before = engine.require_scenario().unwrap().facilities.len();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    for key in ["body", "parentBody"] {
        let error = engine
            .execute("object.create.facility", &json!({"body": "earth", "name":"PHOEBE-BASE", key:" PHOEBE ", "lat":0.0, "lon":0.0, "height":0.0}))
            .unwrap_err()
            .to_string();
        assert!(error.contains(&format!("{key}: phoebe is in the catalogue but is not supported as a dynamical owner")), "{error}");
    }
    let unknown = engine.execute("object.create.facility", &json!({"name":"NOWHERE", "body":"xyz", "lat":0.0, "lon":0.0, "height":0.0})).unwrap_err();
    assert!(unknown.to_string().contains("body: unknown solar-system body"), "{unknown}");
    engine.execute("object.create.facility", &json!({"name":"TITAN-BASE", "body":"Titan", "lat":0.0, "lon":0.0, "height":0.0})).unwrap();
    drop(guard);
    let scenario = engine.require_scenario().unwrap();
    assert_eq!(scenario.facilities.len(), before + 1, "only the typed owner was created");
    assert!(scenario.facilities.iter().all(|facility| facility.name != "PHOEBE-BASE" && facility.name != "NOWHERE"));
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "scenario::parse_owner_body").collect();
    assert!(traced.iter().any(|record| record["error"] == "unsupported owner" && record["catalog_naif_id"] == 609));
    assert!(traced.iter().any(|record| record["error"] == "unknown body"));
    assert!(traced.iter().any(|record| record["output"]["owner_naif_id"] == 606));
}

#[test]
fn display_body_parameter_is_typed_and_traced() {
    let mut engine = sample_engine();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let set = engine.execute("body.set", &json!({"body":" MOON "})).unwrap();
    assert!(engine.execute("body.set", &json!({"body":"phoebe"})).is_err());
    assert!(engine.execute("body.set", &json!({})).is_err());
    drop(guard);
    assert_eq!(set["centralBody"], "moon");
    assert_eq!(engine.require_scenario().unwrap().central_body, CentralBody::Moon, "failed calls leave the display body unchanged");
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::body_param").collect();
    assert!(traced.iter().any(|record| record["output"]["central_body"] == "moon" && record["output"]["naif_id"] == 301));
    assert!(traced.iter().any(|record| record["input"]["present"] == true && record["error_class"] == "invalid_params"));
    assert!(traced.iter().any(|record| record["input"]["present"] == false && record["error_class"] == "invalid_params"));
    assert!(traced.iter().all(|record| record["error"].is_null() && !record.to_string().contains("phoebe")), "no input or error text");
}

#[test]
fn mission_identity_traces_allow_only_validated_frames_and_origins() {
    let mut engine = sample_engine();
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let state = engine.execute("object.state", &json!({"name":name,"frame":"teme","minutes":0})).unwrap();
    assert!(engine.execute("object.state", &json!({"name":name,"frame":"PRIVATE-FRAME"})).is_err());
    assert!(engine.execute("object.state", &json!({"name":name,"origin":"PRIVATE-ORIGIN"})).is_err());
    let scene = engine.require_scenario().unwrap();
    let first = scene.state_identity(&name, 0.0).unwrap();
    let wrong = scene.state_identity(&name, 1.0).unwrap();
    assert!(state_context(&engine, Frame::Ecef, &first, Some(&wrong), wrong.epoch_tai).is_err());
    let mut unsupported = first.clone();
    unsupported.inputs = stkcraft_scenario::StateInputs::Spk { target: 399 };
    assert!(state_context(&engine, Frame::Icrf, &unsupported, None, first.epoch_tai).is_err());
    let request = ReportRequest { kind: ReportKind::Orbit, target: name.clone(), from_minutes: 0.0, to_minutes: 1.0 };
    assert!(report_context(&engine, None, &request, 0, None).is_err());
    drop(guard);
    let records = sink.0.lock().unwrap();
    for r in records.iter() {
        let text = r.to_string();
        assert!(!text.contains("PRIVATE-") && !text.contains(&name), "unexpected text in {}", r["function"]);
    }
    for function in ["engine::state_source", "engine::state_context", "engine::cmd_object_state_untraced"] {
        let traced = records.iter().filter(|r| r["function"] == function).collect::<Vec<_>>();
        assert!(traced.iter().any(|r| r["error"].is_string()), "{function}");
        assert!(
            traced
                .iter()
                .any(|r| r["output"].is_object() && r["input"]["object_id"] == state["objectId"] || r["output"]["object_id"] == state["objectId"]),
            "{function}"
        );
    }
}

#[test]
fn object_state_body_is_the_owner_on_every_path_and_display_body_is_separate() {
    let mut engine = sample_engine();
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
    let earth_satellite = engine.require_scenario().unwrap().satellites[0].name.clone();
    let before = engine.execute("object.state", &json!({"name":"MARS-BASE", "frame":"icrf"})).unwrap();
    engine.execute("body.set", &json!({"body":"moon"})).unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    for (name, owner) in [("MARS-BASE", "mars"), (earth_satellite.as_str(), "earth")] {
        for frame in ["icrf", "bodyfixed"] {
            let state = engine.execute("object.state", &json!({"name":name, "frame":frame})).unwrap();
            assert_eq!(state["body"], owner, "{name} {frame}");
            assert_eq!(state["parentBody"], owner, "{name} {frame}");
            assert_eq!(state["centralBody"], "moon", "{name} {frame}");
            let mars_fixed = owner == "mars" && frame == "bodyfixed";
            assert_eq!(state["originNaifId"], if mars_fixed { 499 } else { 399 });
            assert_eq!(state["origin"], if mars_fixed { "parent" } else { "geocentric" });
            assert_eq!(state["stateContext"]["originNaifId"], state["originNaifId"]);
            assert_eq!(state["stateContext"]["sources"][0]["ownerNaifId"], if owner == "mars" { 499 } else { 399 });
        }
    }
    assert!(engine.execute("object.state", &json!({"name":"MARS-BASE", "frame":"bodyfixed", "origin":"heliocentric"})).is_err());
    drop(guard);
    let after = engine.execute("object.state", &json!({"name":"MARS-BASE", "frame":"icrf"})).unwrap();
    assert_eq!(after["x"], before["x"], "the display body never changes the mission state");
    assert_eq!(after["body"], before["body"]);
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::cmd_object_state").collect();
    assert!(
        traced
            .iter()
            .any(|record| record["output"]["body"] == "mars" && record["output"]["centralBody"] == "moon" && record["input"]["frame"] == "bodyfixed")
    );
    assert!(
        traced.iter().any(|record| record["outcome"] == "error" && record["error_class"].is_string() && record["input"]["origin"] == "heliocentric")
    );
    assert!(traced.iter().all(|record| !record.to_string().contains("MARS-BASE")), "object names are not traced");
}

#[test]
fn kernel_host_cannot_be_composed_with_unverified_surface_states() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE","body":"mars","latDeg":0.0,"lonDeg":0.0,"heightKm":0.0})).unwrap();
    engine.execute("object.create.target", &json!({"name":"MARS-TARGET","body":"mars","latDeg":1.0,"lonDeg":2.0,"heightKm":0.0})).unwrap();
    engine.execute("object.create.sensor", &json!({"name":"MARS-SENSOR","parent":"MARS-BASE","halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0})).unwrap();
    for name in ["MARS-BASE", "MARS-TARGET", "MARS-SENSOR"] {
        let state = engine.execute("object.state", &json!({"name":name,"frame":"icrf"})).unwrap();
        assert_eq!(state["parentSource"], "analytic");
        assert_eq!(state["parentAccuracy"], "unverified");
    }
    let path = std::env::temp_dir().join(format!("stkcraft-surface-host-{}.bsp", std::process::id()));
    std::fs::write(&path, synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap();
    assert!(engine.mission_host_position(BodyId::Mars, 0.0).is_ok());
    for name in ["MARS-BASE", "MARS-TARGET", "MARS-SENSOR"] {
        assert!(engine.mission_state(name, Frame::Icrf, 0.0).is_err(), "{name} must not mix unverified local and SPK host coordinates");
        assert!(engine.execute("object.state", &json!({"name":name,"frame":"icrf"})).is_err());
    }
    let earth_satellite = engine.require_scenario().unwrap().satellites[0].name.clone();
    assert!(engine.mission_state(&earth_satellite, Frame::Icrf, 0.0).is_ok());
}

#[test]
fn analytic_planet_and_spacecraft_reject_a_kernel_resolved_ancestor() {
    let mut engine = sample_engine();
    let name = engine.require_scenario().unwrap().satellites.first().unwrap().name.clone();
    engine
        .execute(
            "satellite.set",
            &json!({"name":&name, "body":body_slug(BodyId::Mars), "orbit":OrbitElements {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
                    frame: stkcraft_scenario::ElementFrame::Icrf,
                    semi_major_axis_km: 8000.0,
                    eccentricity: 0.0,
                    inclination_deg: 0.0,
                    raan_deg: 0.0,
                    arg_perigee_deg: 0.0,
                    true_anomaly_deg: 0.0,
                } }),
        )
        .unwrap();
    let path = std::env::temp_dir().join(format!("stkcraft-sun-parent-{}.bsp", std::process::id()));
    std::fs::write(&path, synthetic_spk_edge(10, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
    for minutes in [0.0, 2.0] {
        assert!(engine.mission_host_position(BodyId::Mars, minutes).is_err());
        assert!(engine.mission_state(&name, Frame::Icrf, minutes).unwrap_err().to_string().contains("verified host GM is unavailable"));
    }
    let probe_path = std::env::temp_dir().join(format!("stkcraft-sun-parent-probe-{}.bsp", std::process::id()));
    std::fs::write(&probe_path, synthetic_spk_edge(-42, 499, 8000.0, 0.0, 0.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((probe_path).as_ref())).unwrap();
    engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-42);
    for minutes in [0.0, 2.0] {
        assert!(
            engine.execute("object.state", &json!({"name":name, "frame":"icrf", "minutes":minutes})).is_err(),
            "a missing SPK host connection cannot use an analytically fabricated state"
        );
    }
    std::fs::remove_file(probe_path).unwrap();
    std::fs::remove_file(path).unwrap();
}

#[test]
fn kernel_backed_moon_still_requires_verified_gm_for_elements() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let name = engine.require_scenario().unwrap().satellites.first().unwrap().name.clone();
    engine
        .execute(
            "satellite.set",
            &json!({"name":&name, "body":body_slug(BodyId::Phobos), "orbit":OrbitElements {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
                    frame: stkcraft_scenario::ElementFrame::Icrf,
                    semi_major_axis_km: 100.0,
                    eccentricity: 0.0,
                    inclination_deg: 0.0,
                    raan_deg: 0.0,
                    arg_perigee_deg: 0.0,
                    true_anomaly_deg: 0.0,
                } }),
        )
        .unwrap();
    assert!(engine.mission_state(&name, Frame::Icrf, 0.0).is_err(), "a schematic moon position must not be used");
    let path = std::env::temp_dir().join(format!("stkcraft-phobos-host-{}.bsp", std::process::id()));
    std::fs::write(&path, synthetic_spk_edge(401, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
    assert!(engine.mission_state(&name, Frame::Icrf, 0.0).is_err());
    assert!(engine.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0, "format":"csv"})).is_err());
    let scene = engine.scene_states().unwrap();
    assert!((scene.body_positions.get("phobos").unwrap().to_owned() - stkcraft_math::Vec3::new(1000.0, 2000.0, 3000.0)).norm() < 0.001);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn spacecraft_spk_state_uses_one_kernel_graph_and_shared_tdb_epoch() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    assert!(engine.scene_states().unwrap().body_positions.is_empty());
    engine.execute("object.create.satellite", &json!({"name":"PROBE", "body":"mars", "spkTarget":-42})).unwrap();
    let tai = engine.current_epoch().unwrap();
    let et = engine.spice_et(tai).unwrap();
    let mut probe = synthetic_spk_edge(-42, 499, 0.0, 20.0, 30.0);
    // Linear x(t)=ET and vx=1 makes a mistaken TAI-as-ET query observable.
    push_f64(&mut probe, 8192, -1.0e9);
    push_f64(&mut probe, 8192 + 3 * 8, 1.0);
    push_f64(&mut probe, 8192 + 6 * 8, 1.0e9);
    push_f64(&mut probe, 8192 + 9 * 8, 1.0);
    let local = std::env::temp_dir().join(format!("stkcraft-probe-local-{}.bsp", std::process::id()));
    let host = std::env::temp_dir().join(format!("stkcraft-probe-host-{}.bsp", std::process::id()));
    std::fs::write(&local, probe).unwrap();
    std::fs::write(&host, synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((local).as_ref())).unwrap();
    assert!(engine.execute("object.state", &json!({"name":"PROBE"})).is_err(), "missing SPK host chain must not be replaced by analytic data");
    engine.execute("kernel.load", &fixture_kernel_params((host).as_ref())).unwrap();
    let refused = engine.execute("object.state", &json!({"name":"PROBE"})).unwrap_err().to_string();
    assert!(refused.contains(SPK_REFUSAL), "a complete kernel chain does not make an SPK mission state: {refused}");
    let spks: Vec<_> = engine
        .kernels
        .iter()
        .filter_map(|kernel| match &kernel.data {
            KernelData::Spk(spk) => Some(spk),
            _ => None,
        })
        .collect();
    let set = SpkSet::new(&spks);
    let expected = set.state_between(-42, 399, et).unwrap();
    let relative = set.state_between(-42, 499, et).unwrap();
    let host_expected = set.state_between(499, 399, et).unwrap().position_km;
    let native = engine.execute("kernel.state", &json!({"target":-42,"center":399,"et":et})).unwrap();
    assert_eq!(native["velocityTimeScale"], "TDB");
    assert_eq!(native["coordinateConvention"], "unverified");
    assert!((native["x"].as_f64().unwrap() - expected.position_km.x).abs() < 1e-6);
    assert!((native["vx"].as_f64().unwrap() - expected.velocity_km_s.x).abs() < 1e-12);
    let owner_relative = engine.execute("kernel.state", &json!({"target":-42,"center":499,"et":et})).unwrap();
    assert!((owner_relative["x"].as_f64().unwrap() - relative.position_km.x).abs() < 1e-6);
    let before = engine.scenario.as_ref().unwrap().to_json_bytes().unwrap();
    let scene = engine.scene_states().unwrap();
    assert!((scene.body_positions.get("mars").unwrap().to_owned() - host_expected).norm() < 1e-6);
    assert!(engine.mission_state("PROBE", Frame::Icrf, 0.0).is_err());
    assert_eq!(engine.scenario.as_ref().unwrap().to_json_bytes().unwrap(), before);

    assert!(engine.execute("object.state", &json!({"name":"PROBE","origin":"ssb"})).is_err());
    engine.execute("satellite.set", &json!({"name":"PROBE","spkTarget":-43})).unwrap();
    assert!(engine.execute("object.state", &json!({"name":"PROBE"})).is_err());
    assert!(engine.mission_state("PROBE", Frame::Icrf, 0.0).is_err());
    let before = engine.scenario.as_ref().unwrap().to_json_bytes().unwrap();
    assert!(engine.execute("satellite.set", &json!({"name":"PROBE", "body":"mars", "spkTarget":-43, "orbit":{
            "epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":8000.0,"eccentricity":0.0,"inclinationDeg":0.0,"raanDeg":0.0,"argPerigeeDeg":0.0,"trueAnomalyDeg":0.0
        }})).is_err());
    assert_eq!(engine.scenario.as_ref().unwrap().to_json_bytes().unwrap(), before);
    assert!(engine.execute("object.state", &json!({"name":"PROBE","frame":"bodyfixed"})).is_err());
    std::fs::remove_file(local).unwrap();
    std::fs::remove_file(host).unwrap();
}

#[test]
fn scene_trajectory_keeps_epoch_and_coverage_gaps() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-scene-track-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("moon.bsp");
    let mut bytes = synthetic_spk_edge(301, 399, 384_400.0, 0.0, 0.0);
    push_f64(&mut bytes, 1048, et - 100.0);
    push_f64(&mut bytes, 1056, et + 100.0);
    push_f64(&mut bytes, 8192 + 4 * 8, 1.0);
    push_f64(&mut bytes, 8192 + 10 * 8, 1.0);
    std::fs::write(&path, bytes).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    let tracks = engine.scene_body_trajectories("earth").unwrap();
    let moon = tracks.trajectories.iter().find(|track| track.body_id == "moon").unwrap();
    assert_eq!(moon.host_id, "earth");
    assert_eq!(moon.samples.len(), 129);
    assert_eq!(moon.samples[64].et, et);
    assert!(moon.samples[64].position_km.is_some());
    assert!(moon.samples.first().unwrap().position_km.is_none());
    assert!(moon.samples.last().unwrap().position_km.is_none());
    assert_eq!(moon.sources.len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scene_trajectory_uses_latest_covering_kernel() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let dir = std::env::temp_dir().join(format!("stkcraft-scene-priority-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut snapshot = None;
    for (name, radius) in [("early.bsp", 384_400.0), ("late.bsp", 400_000.0)] {
        let path = dir.join(name);
        let mut bytes = synthetic_spk_edge(301, 399, radius, 0.0, 0.0);
        push_f64(&mut bytes, 8192 + 4 * 8, 1.0);
        push_f64(&mut bytes, 8192 + 10 * 8, 1.0);
        std::fs::write(&path, bytes).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        if name == "early.bsp" {
            snapshot = Some(engine.prepare_body_trajectories("earth").unwrap());
        }
    }
    let snapshot = snapshot.unwrap();
    assert_eq!(snapshot.kernel_generation, 2);
    let old = snapshot.sample().unwrap();
    let old_moon = old.trajectories.iter().find(|track| track.body_id == "moon").unwrap();
    assert!((old_moon.samples[64].position_km.unwrap().norm() - 384_400.0).abs() < 1e-6);
    assert_eq!(engine.prepare_body_trajectories("earth").unwrap().kernel_generation, 3);
    let tracks = engine.scene_body_trajectories("earth").unwrap();
    let moon = tracks.trajectories.iter().find(|track| track.body_id == "moon").unwrap();
    assert!((moon.samples[64].position_km.unwrap().norm() - 400_000.0).abs() < 1e-6);
    assert_eq!(moon.sources.len(), 1);
    assert!(moon.sources[0].ends_with("late.bsp"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scene_trajectory_never_bridges_narrow_coverage_gaps() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-narrow-gap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, start, stop) in [("early.bsp", -1.0e9, et + 300.0), ("late.bsp", et + 301.0, 1.0e9)] {
        let path = dir.join(name);
        let mut bytes = synthetic_spk_edge(301, 399, 384_400.0, 0.0, 0.0);
        push_f64(&mut bytes, 1048, start);
        push_f64(&mut bytes, 1056, stop);
        push_f64(&mut bytes, 8192 + 4 * 8, 1.0);
        push_f64(&mut bytes, 8192 + 10 * 8, 1.0);
        std::fs::write(&path, bytes).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    }
    let batch = engine.scene_body_trajectories("earth").unwrap();
    let moon = batch.trajectories.iter().find(|track| track.body_id == "moon").unwrap();
    let current = moon.samples.iter().position(|point| point.et == et).unwrap();
    assert!(moon.samples[current].position_km.is_some());
    assert!(moon.samples[current + 1].position_km.is_none(), "gap must split valid endpoints");
    assert!(moon.samples[current + 2].position_km.is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scene_trajectory_reports_missing_sources_and_invalid_host() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let batch = engine.scene_body_trajectories("earth").unwrap();
    assert!(batch.trajectories.is_empty());
    assert!(batch.unavailable.iter().any(|body| body.body_id == "moon"));
    assert!(engine.scene_body_trajectories("unknown").is_err());
    assert!(Engine::new().scene_body_trajectories("earth").is_err());
}

fn titan_engine() -> Engine {
    let mut engine = sample_engine();
    assert!(engine.spice_et(engine.current_epoch().unwrap()).is_err());
    for name in ["naif0012.tls", "de440s.bsp", "sat441.bsp"] {
        load_naif_kernel(&mut engine, name);
    }
    engine
}

#[test]
#[ignore = "requires external NAIF naif0012.tls, de440s.bsp and sat441.bsp"]
fn scene_trajectory_samples_real_titan_kernel_states() {
    let mut engine = titan_engine();
    let tracks = engine.scene_body_trajectories("saturn").unwrap();
    let titan =
        tracks.trajectories.iter().find(|track| track.body_id == "titan").unwrap_or_else(|| panic!("Titan unavailable: {:?}", tracks.unavailable));
    assert_eq!(titan.samples.len(), 129);
    assert_eq!(titan.samples[64].et, tracks.epoch_et);
    let middle = titan.samples[64].position_km.unwrap();
    let reference = engine.execute("kernel.state", &json!({"target": 606, "center": 699, "et": tracks.epoch_et})).unwrap();
    let position = stkcraft_math::Vec3::new(reference["x"].as_f64().unwrap(), reference["y"].as_f64().unwrap(), reference["z"].as_f64().unwrap());
    assert!((middle - position).norm() < 1e-6);
    assert!((1.0e6..1.5e6).contains(&middle.norm()));
    assert!(titan.sources.iter().any(|source| source.ends_with("sat441.bsp")));
    assert!(titan.samples.iter().all(|sample| sample.position_km.is_some()));
}

#[test]
fn setting_tle_never_changes_host_implicitly() {
    let mut engine = sample_engine();
    engine.execute("object.create.satellite", &json!({"name":"PROBE", "body":"mars", "spkTarget":-42})).unwrap();
    let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    let lines = [
        "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
        "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345",
    ];
    assert!(engine.execute("satellite.set", &json!({"name":"PROBE", "tle":lines})).is_err());
    assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
    engine.execute("satellite.set", &json!({"name":"PROBE", "body":"earth", "tle":lines})).unwrap();
    assert_eq!(engine.require_scenario().unwrap().satellite("PROBE").unwrap().body, BodyId::Earth);
}

#[test]
fn create_tle_applies_requested_propagator() {
    let mut engine = sample_engine();
    let created = engine
        .execute(
            "object.create.satellite",
            &json!({"body": "earth", "name":"J2-SAT", "propagator":"j2", "tle":[
                "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345"
            ]}),
        )
        .unwrap();
    assert_eq!(created["propagator"], "j2");
}

#[test]
fn create_non_tle_rejects_propagator_without_mutating() {
    let mut engine = sample_engine();
    let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    for params in [
        json!({"name":"PROBE", "body":"mars", "spkTarget":-42, "propagator":"j2"}),
        json!({"name":"ELEMENTS", "body":"mars", "propagator":"j2", "orbit": {
            "epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":5000.0,"eccentricity":0.1,
            "inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"trueAnomalyDeg":4.0
        }}),
    ] {
        assert!(engine.execute("object.create.satellite", &params).is_err());
        assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
    }
}

#[test]
fn spk_only_satellite_does_not_expose_fake_orbit_summary() {
    let mut engine = sample_engine();
    engine.execute("object.create.satellite", &json!({"name":"SPK-ONLY", "body":"mars", "spkTarget":-1001})).unwrap();
    let value = engine.execute("object.info", &json!({"name":"SPK-ONLY"})).unwrap();
    assert!(value.get("orbit").is_none_or(Value::is_null), "SPK has no orbit elements: {value}");
    assert!(value.get("propagator").is_none());
    assert!(engine.execute("propagator.set", &json!({"name":"SPK-ONLY", "propagator":"sgp4"})).is_err());
}

#[test]
fn satellite_rejects_conflicting_element_and_spk_sources() {
    let mut engine = sample_engine();
    let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    let result = engine.execute("object.create.satellite", &json!({"name":"CONFLICT", "body":"mars", "spkTarget":-1001, "orbit": {
            "semiMajorAxisKm":5000.0,"eccentricity":0.1,"inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg":4.0
        }}));
    assert!(result.is_err(), "conflicting data sources must be rejected");
    assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    let result = engine.execute("satellite.set", &json!({"name":name, "body":"mars", "spkTarget":-1001, "orbit": {
            "semiMajorAxisKm":5000.0,"eccentricity":0.1,"inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","trueAnomalyDeg":4.0
        }}));
    assert!(result.is_err());
    assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
}

#[test]
fn orbital_element_inputs_reject_unrecognized_units() {
    let mut engine = sample_engine();
    let before = engine.require_scenario().unwrap().total_objects();
    let result = engine.execute(
            "object.create.satellite",
            &json!({
                "name":"AMBIGUOUS", "body":"mars", "orbit":{
                    "epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":5000.0,"eccentricity":0.1,
                    "inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"trueAnomalyDeg":4.0,"units":"m"
                }
            }),
        );
    assert!(result.is_err(), "unknown unit declarations must not be silently ignored");
    assert_eq!(engine.require_scenario().unwrap().total_objects(), before);
}

#[test]
fn non_tle_sources_require_an_explicit_valid_host() {
    let mut engine = sample_engine();
    let before = engine.require_scenario().unwrap().total_objects();
    for params in [
        json!({"name":"NO-HOST","spkTarget":-42}),
        json!({"name":"BAD-HOST","body":42,"spkTarget":-42}),
        json!({"name":"CONFLICT-HOST","body":"earth","parentBody":"mars","spkTarget":-42}),
    ] {
        assert!(engine.execute("object.create.satellite", &params).is_err(), "{params}");
        assert_eq!(engine.require_scenario().unwrap().total_objects(), before);
    }
}

#[test]
fn element_source_requires_and_persists_epoch_and_frame() {
    let mut engine = sample_engine();
    let mut params = json!({"name":"ELEMENTS", "body":"mars", "orbit": {
        "semiMajorAxisKm":5000.0,"eccentricity":0.1,"inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"trueAnomalyDeg":4.0
    }});
    let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    assert!(engine.execute("object.create.satellite", &params).is_err());
    assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
    params["orbit"]["epochTai"] = json!({"seconds":12345,"nanoseconds":500000000});
    params["orbit"]["dynamicalConvention"] = json!("barycentricTdbScaled");
    params["orbit"]["frame"] = json!("ecef");
    assert!(engine.execute("object.create.satellite", &params).is_err());
    params["orbit"]["frame"] = json!("icrf");
    engine.execute("object.create.satellite", &params).unwrap();
    let bytes = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    let loaded = Scenario::from_json_bytes(&bytes).unwrap();
    let source = loaded.satellite("ELEMENTS").unwrap().orbit_source.elements().unwrap();
    assert_eq!(source.epoch_tai, Epoch::from_tai_nanoseconds(12_345_500_000_000));
    assert_eq!(source.frame, stkcraft_scenario::ElementFrame::Icrf);
    assert!(engine.execute("object.state", &json!({"name":"ELEMENTS"})).is_err());
}

#[test]
fn kernel_queries_respect_priority_and_compose_sources() {
    let mut engine = Engine::new();
    let dir = std::env::temp_dir().join(format!("stkcraft-priority-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, target, center, x) in [("old.bsp", 42, 0, 10.0), ("new.bsp", 42, 3, 30.0), ("parent.bsp", 3, 0, 40.0)] {
        let path = dir.join(name);
        std::fs::write(&path, synthetic_spk_edge(target, center, x, 0.0, 0.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    }
    let state = engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 0.0})).unwrap();
    assert!((state["x"].as_f64().unwrap() - 70.0).abs() < 1e-6);
    assert_eq!(state["kernels"].as_array().unwrap().len(), 2);
    for source in state["kernels"].as_array().unwrap() {
        let path = Path::new(source["path"].as_str().unwrap());
        assert_eq!(source["sha256"], format!("{:x}", Sha256::digest(std::fs::read(path).unwrap())));
        assert_eq!(source["loadOrigin"], "user-supplied");
    }
    let trajectory =
        engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": 0.0, "stopEt": 10.0, "stepSeconds": 10.0})).unwrap();
    assert!((trajectory["samples"][0]["x"].as_f64().unwrap() - 70.0).abs() < 1e-6);
    assert_eq!(trajectory["kernels"].as_array().unwrap().len(), 2);
    for sample in trajectory["samples"].as_array().unwrap() {
        assert_eq!(sample["sources"], state["kernels"]);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kernel_trajectory_reports_source_change_at_coverage_boundary() {
    let mut engine = Engine::new();
    let dir = std::env::temp_dir().join(format!("stkcraft-trajectory-provenance-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let managed_path = dir.join("earlier.bsp");
    let manual_path = dir.join("later.bsp");
    let earlier = synthetic_spk_edge(42, 0, 10.0, 0.0, 0.0);
    let mut later = synthetic_spk_edge(42, 0, 20.0, 0.0, 0.0);
    push_f64(&mut later, 1048, 1.0);
    std::fs::write(&managed_path, &earlier).unwrap();
    std::fs::write(&manual_path, &later).unwrap();
    let earlier_hash = format!("{:x}", Sha256::digest(&earlier));
    let later_hash = format!("{:x}", Sha256::digest(&later));
    engine.install_verified_spk(Engine::prepare_verified_spk(&managed_path, &earlier_hash).unwrap()).unwrap();
    engine.execute("kernel.load", &json!({"path":manual_path,"sha256":later_hash})).unwrap();
    let trajectory = engine.execute("kernel.trajectory", &json!({"target":42,"center":0,"startEt":0.0,"stopEt":1.0,"stepSeconds":1.0})).unwrap();
    let samples = trajectory["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 2);
    assert_eq!(samples[0]["et"], 0.0);
    assert_eq!(samples[1]["et"], 1.0);
    assert!((samples[0]["x"].as_f64().unwrap() - 10.0).abs() < 1e-9);
    assert!((samples[1]["x"].as_f64().unwrap() - 20.0).abs() < 1e-9);
    assert_eq!(
        samples[0]["sources"],
        json!([{
            "path":managed_path.canonicalize().unwrap(),
            "sha256":earlier_hash,
            "frame1Axes":"j2000",
            "loadOrigin":"managed-catalog"
        }])
    );
    assert_eq!(
        samples[1]["sources"],
        json!([{
            "path":manual_path.canonicalize().unwrap(),
            "sha256":later_hash,
            "frame1Axes":"j2000",
            "loadOrigin":"user-supplied"
        }])
    );
}

#[test]
#[ignore = "requires external NAIF naif0012.tls, de440s.bsp and sat441.bsp"]
fn local_saturn_titan_state_matches_scene_and_sampled_trajectory() {
    let mut engine = titan_engine();
    let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
    let state = engine.execute("kernel.state", &json!({"target": 606, "center": 699, "et": et})).unwrap();
    let expected = stkcraft_math::Vec3::new(state["x"].as_f64().unwrap(), state["y"].as_f64().unwrap(), state["z"].as_f64().unwrap());
    let scene = engine.scene_states().unwrap();
    let relative = scene.body_positions["titan"] - scene.body_positions["saturn"];
    assert!((relative - expected).norm() < 1e-5);
    assert!((1.0e6..1.5e6).contains(&relative.norm()));
    let track = engine
        .execute("kernel.trajectory", &json!({"target": 606, "center": 699, "startEt": et, "stopEt": et + 3600.0, "stepSeconds": 3600.0}))
        .unwrap();
    assert_eq!(track["count"].as_u64(), Some(2));
    assert!((track["samples"][0]["x"].as_f64().unwrap() - expected.x).abs() < 1e-5);
}

#[test]
fn ssb_kernel_states_compose_across_loaded_kernels_while_object_state_refuses_the_origin() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
    engine.require_scenario_mut().unwrap().satellites[0].orbit_source = OrbitSource::Spk(-42);
    let first = std::env::temp_dir().join(format!("stkcraft-ssb-a-{}.bsp", std::process::id()));
    let second = std::env::temp_dir().join(format!("stkcraft-ssb-b-{}.bsp", std::process::id()));
    let probe = std::env::temp_dir().join(format!("stkcraft-ssb-probe-{}.bsp", std::process::id()));
    std::fs::write(&first, synthetic_spk_edge(399, 301, 1000.0, 0.0, 0.0)).unwrap();
    std::fs::write(&second, synthetic_spk_edge(301, 0, 500.0, 0.0, 0.0)).unwrap();
    std::fs::write(&probe, synthetic_spk_edge(-42, 399, 7000.0, 0.0, 0.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&probe)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((first.display().to_string()).as_ref())).unwrap();
    assert!(engine.execute("object.state", &json!({"name": name, "origin": "ssb"})).is_err());
    engine.execute("kernel.load", &fixture_kernel_params((second.display().to_string()).as_ref())).unwrap();
    let refused = engine.execute("object.state", &json!({"name": name, "origin": "ssb"})).unwrap_err().to_string();
    assert!(refused.contains("global origin conversion unavailable"), "{refused}");
    let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
    let ssb = engine.execute("kernel.state", &json!({"target": -42, "center": 0, "et": et})).unwrap();
    assert!((ssb["x"].as_f64().unwrap() - 8500.0).abs() < 1e-6);
    assert_eq!(ssb["kernels"].as_array().unwrap().len(), 3);
    engine.execute("object.create.sensor", &json!({"name":"SPK-SENSOR","parent":name,"halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0})).unwrap();
    for origin in ["ssb", "heliocentric"] {
        assert!(engine.execute("object.state", &json!({"name":"SPK-SENSOR", "origin":origin})).is_err());
    }
    for frame in ["ecef", "bodyfixed"] {
        assert!(engine.execute("object.state", &json!({"name":"SPK-SENSOR", "frame":frame})).is_err());
    }
    std::fs::remove_file(first).unwrap();
    std::fs::remove_file(second).unwrap();
    std::fs::remove_file(probe).unwrap();
}
#[test]
fn ssb_kernel_state_adds_the_earth_offset_while_object_state_refuses_the_origin() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
    engine.require_scenario_mut().unwrap().satellites[0].orbit_source = OrbitSource::Spk(-42);
    let missing = engine.execute("object.state", &json!({"name": name, "origin": "ssb"}));
    assert!(missing.is_err());
    assert!(missing.unwrap_err().to_string().contains("global origin conversion unavailable"), "no object has a global state");

    let path = std::env::temp_dir().join(format!("stkcraft-ssb-{}.bsp", std::process::id()));
    let probe = std::env::temp_dir().join(format!("stkcraft-ssb-probe-earth-{}.bsp", std::process::id()));
    std::fs::write(&path, synthetic_spk_earth_ssb()).unwrap();
    std::fs::write(&probe, synthetic_spk_edge(-42, 399, 7000.0, 0.0, 0.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&probe)).unwrap();
    assert!(engine.execute("object.state", &json!({"name": name, "minutes": 0.0})).unwrap_err().to_string().contains(SPK_REFUSAL));
    let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
    let geo = engine.execute("kernel.state", &json!({"target": -42, "center": 399, "et": et})).unwrap();
    let ssb = engine.execute("kernel.state", &json!({"target": -42, "center": 0, "et": et})).unwrap();
    let dx = ssb.get("x").and_then(Value::as_f64).unwrap_or(0.0) - geo.get("x").and_then(Value::as_f64).unwrap_or(0.0);
    assert!(dx.abs() > 1.0e6, "SSB state should add the Earth-SSB offset: {dx}");
    assert!(engine.execute("object.state", &json!({"name": name, "origin": "ssb", "frame": "ecef"})).is_err());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(probe).unwrap();
}
#[test]
fn object_state_bodyfixed_matches_render_rotation_for_earth_and_mars() {
    let mut engine = sample_engine();
    let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
    let time = engine.scenario.as_ref().unwrap().epoch;
    let eop = engine.scenario.as_ref().unwrap().eop.clone().unwrap_or_default();
    let geo = engine.scenario.as_ref().unwrap().object_state_in_origin(&name, Frame::Icrf, 0.0, Origin::Geocentric).unwrap();
    let expected = stkcraft_frames::transform(Frame::Icrf, Frame::Itrf, geo.position, time, &eop).unwrap();
    let fixed = engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed"})).unwrap();
    assert_eq!(fixed.get("frame").and_then(Value::as_str), Some("bodyfixed"));
    assert_eq!(fixed.get("body").and_then(Value::as_str), Some("earth"));
    let x = fixed.get("x").and_then(Value::as_f64).unwrap_or(0.0);
    assert!((x - expected.x).abs() < 1e-6, "Earth bodyfixed must match ITRF render path");

    engine.execute("object.create.facility", &json!({"body": "earth", "name": "EARTH-BASE", "lat": 35.0, "lon": -116.0, "height": 1.0})).unwrap();
    let facility = engine.execute("object.state", &json!({"name": "EARTH-BASE", "frame": "bodyfixed"})).unwrap();
    assert_eq!(facility.get("frame").and_then(Value::as_str), Some("bodyfixed"));
    assert_eq!(facility.get("body").and_then(Value::as_str), Some("earth"));

    engine
            .execute(
                "object.create.satellite",
                &json!({"name": "MARS-ORBITER", "body": "mars", "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0, "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 10.0}}),
            )
            .unwrap();
    engine.execute("object.create.facility", &json!({"name": "MARS-BASE", "body": "mars", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
    assert!(engine.execute("object.state", &json!({"name":"MARS-ORBITER", "frame":"bodyfixed"})).is_err());
    let mars_facility = engine.execute("object.state", &json!({"name": "MARS-BASE", "frame": "bodyfixed"})).unwrap();
    assert_eq!(mars_facility.get("body").and_then(Value::as_str), Some("mars"));

    assert!(engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed", "origin": "heliocentric"})).is_err());
    assert!(engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed", "origin": "ssb"})).is_err());
}

/// Refusal every state entry gives an SPK satellite until coordinate-scale-aware states exist.
const SPK_REFUSAL: &str = "SPK mission state unavailable until coordinate-scale-aware source provenance is implemented";

/// Owner decision: `object.state` refuses an SPK satellite and its sensors in every frame and
/// origin, like satellite.state, subpoint, access and reports, even with a complete verified kernel
/// chain; the raw kernel state stays available through `kernel.state`. The trace records only an
/// outcome class, never object names or error text.
#[test]
fn object_state_refuses_spk_satellites_like_every_entry() {
    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    engine.execute("object.create.satellite", &json!({"name":"SPK-PROBE", "body":"earth", "spkTarget":-42})).unwrap();
    engine.execute("object.create.sensor", &json!({"name":"SPK-SENSOR","parent":"SPK-PROBE","halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0})).unwrap();
    engine.execute("object.create.facility", &json!({"body":"earth", "name":"GS", "lat":0.0, "lon":0.0, "height":0.0})).unwrap();
    let path = std::env::temp_dir().join(format!("stkcraft-spk-refusal-{}.bsp", std::process::id()));
    std::fs::write(&path, synthetic_spk_edge(-42, 399, 7000.0, 0.0, 0.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap();
    let before = engine.scenario.as_ref().unwrap().to_json_bytes().unwrap();
    let sink = std::sync::Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    // A sensor keeps its own reason in every frame instead of inheriting the satellite's.
    const SENSOR_REFUSAL: &str = "SPK sensor state unavailable until coordinate-scale-aware source provenance is implemented";
    for (params, expected) in [
        (json!({"name":"SPK-PROBE"}), SPK_REFUSAL),
        (json!({"name":"SPK-PROBE", "frame":"ecef"}), SPK_REFUSAL),
        (json!({"name":"SPK-PROBE", "frame":"bodyfixed"}), SPK_REFUSAL),
        (json!({"name":"SPK-SENSOR"}), SENSOR_REFUSAL),
        (json!({"name":"SPK-SENSOR", "frame":"bodyfixed"}), SENSOR_REFUSAL),
    ] {
        let error = engine.execute("object.state", &params).unwrap_err().to_string();
        assert!(error.contains(expected), "{params}: {error}");
    }
    let origin = engine.execute("object.state", &json!({"name":"SPK-PROBE", "origin":"ssb"})).unwrap_err().to_string();
    assert!(origin.contains("global origin conversion unavailable"), "{origin}");
    let tle = engine.execute("object.state", &json!({"name":"ISS (ZARYA)"}));
    let unknown = engine.execute("object.state", &json!({"name":"NO-SUCH-OBJECT"}));
    drop(guard);
    assert!(tle.is_ok() && unknown.is_err());
    let satellite = engine.execute("satellite.state", &json!({"name":"SPK-PROBE"})).unwrap_err().to_string();
    assert!(satellite.contains(SPK_REFUSAL), "{satellite}");
    assert!(engine.execute("object.subpoint", &json!({"name":"SPK-PROBE"})).is_err());
    assert!(engine.execute("access.compute", &json!({"from":"GS", "to":"SPK-PROBE", "startMinutes":0.0, "stopMinutes":1.0})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind":"orbit", "target":"SPK-PROBE", "fromMinutes":0.0, "toMinutes":1.0})).is_err());
    assert_eq!(engine.scenario.as_ref().unwrap().to_json_bytes().unwrap(), before, "refusals leave the scenario unchanged");
    let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
    let raw = engine.execute("kernel.state", &json!({"target":-42, "center":399, "et":et})).unwrap();
    assert!((raw["x"].as_f64().unwrap() - 7000.0).abs() < 1e-6, "the raw kernel state stays available");
    let records = sink.0.lock().unwrap();
    let outcomes: Vec<String> = records
        .iter()
        .filter(|record| record["function"] == "engine::cmd_object_state")
        .map(|record| record["output"]["outcome"].as_str().or_else(|| record["outcome"].as_str()).unwrap_or("missing").to_string())
        .collect();
    assert_eq!(outcomes, ["refused_spk", "refused_spk", "refused_spk", "refused_spk", "refused_spk", "refused_spk", "state", "error"]);
    for record in records.iter().filter(|record| record["function"] == "engine::cmd_object_state") {
        let text = record.to_string();
        assert!(
            !text.contains("SPK-PROBE") && !text.contains("SPK-SENSOR") && !text.contains("ISS") && !text.contains("NO-SUCH"),
            "name in trace: {text}"
        );
        assert!(record["error"].is_null(), "error text is not traced: {text}");
    }
    drop(records);
    std::fs::remove_file(path).unwrap();
}

/// Debug sink for the 0.1.92 kernel tests.
#[derive(Default)]
struct KernelTraceCapture(std::sync::Mutex<Vec<Value>>);

impl stkcraft_trace::Sink for KernelTraceCapture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

/// `kernel.load` traces each attempt as a class without paths: a missing hash, a wrong hash, an SPK
/// in a non-SPK slot (keeping the text the GUI matches), a non-SPK in an SPK slot, an LSK without a
/// hash, and the two loads. Every SPK the engine then holds, from a file load or a prepared verified
/// install, answers the one verified-SPK rule with its file hash.
#[test]
fn kernel_load_traces_refusal_classes_and_every_held_spk_is_verified() {
    let dir = std::env::temp_dir().join(format!("stkcraft-0192-load-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let spk_path = dir.join("probe-0192.bsp");
    let spk_bytes = synthetic_spk_edge(-42, 399, 7000.0, 0.0, 0.0);
    std::fs::write(&spk_path, &spk_bytes).unwrap();
    let spk_hash = format!("{:x}", Sha256::digest(&spk_bytes));
    let lsk_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/time-fixture.tls");
    let lsk_hash = format!("{:x}", Sha256::digest(std::fs::read(&lsk_path).unwrap()));
    let spk = spk_path.to_str().unwrap();
    let lsk = lsk_path.to_str().unwrap();
    let mut engine = Engine::new();
    let sink = Arc::new(KernelTraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let attempts = [
        json!({"path": spk}),
        json!({"path": spk, "sha256": "0".repeat(64)}),
        json!({"path": spk, "sha256": spk_hash, "expectedKind": "non-spk"}),
        json!({"path": spk, "sha256": spk_hash}),
        json!({"path": lsk, "sha256": lsk_hash, "expectedKind": "spk"}),
        json!({"path": lsk}),
        json!({"path": lsk, "sha256": lsk_hash}),
    ];
    let results: Vec<Result<Value, String>> =
        attempts.iter().map(|params| engine.execute("kernel.load", params).map_err(|error| error.to_string())).collect();
    drop(guard);
    let error = |index: usize| results[index].clone().unwrap_err();
    assert!(error(0).contains(SPK_HASH_REQUIRED), "{}", error(0));
    assert!(error(1).contains("SHA-256 mismatch"), "{}", error(1));
    assert!(error(2).contains(SPK_HASH_REQUIRED), "the GUI matches this text: {}", error(2));
    assert_eq!(results[3].as_ref().unwrap()["kind"], "spk");
    assert!(error(4).contains(EXPECTED_SPK), "{}", error(4));
    assert!(error(5).contains(LSK_HASH_REQUIRED), "{}", error(5));
    assert_eq!(results[6].as_ref().unwrap()["kind"], "lsk");

    let records = sink.0.lock().unwrap();
    let loads: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::read_kernel_file").collect();
    let outcomes: Vec<&str> = loads.iter().map(|record| record["outcome"].as_str().unwrap_or("missing")).collect();
    assert_eq!(
        outcomes,
        [
            "refused_missing_hash",
            "refused_integrity",
            "refused_spk_in_non_spk_slot",
            "loaded_spk",
            "refused_not_spk",
            "refused_missing_hash",
            "loaded_other"
        ]
    );
    let expected: Vec<&str> = loads.iter().map(|record| record["input"]["expected"].as_str().unwrap_or("missing")).collect();
    assert_eq!(expected, ["any", "any", "non_spk", "any", "spk", "any", "any"]);
    let hash_given: Vec<bool> = loads.iter().map(|record| record["input"]["hash_given"].as_bool().unwrap()).collect();
    assert_eq!(hash_given, [false, true, true, true, true, false, true]);
    assert_eq!(loads[3]["output"]["kind"], "spk");
    assert_eq!(loads[3]["output"]["bytes"], spk_bytes.len());
    assert_eq!(loads[6]["output"]["kind"], "lsk");
    let dir_name = dir.file_name().unwrap().to_str().unwrap().to_string();
    for record in
        records.iter().filter(|record| record["function"] == "engine::read_kernel_file" || record["function"] == "engine::verified_spk_hash")
    {
        let text = record.to_string();
        assert!(!text.contains("probe-0192") && !text.contains("time-fixture") && !text.contains(&dir_name), "path in trace: {text}");
        assert!(record["error"].is_null(), "error text is not traced: {text}");
    }
    let verified: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::verified_spk_hash").collect();
    assert!(!verified.is_empty() && verified.iter().all(|record| record["outcome"] == "verified" && record["sha256"] == spk_hash.as_str()));
    drop(records);

    let other_bytes = synthetic_spk_edge(-43, 399, 8000.0, 0.0, 0.0);
    let other_path = dir.join("managed-0192.bsp");
    std::fs::write(&other_path, &other_bytes).unwrap();
    let other_hash = format!("{:x}", Sha256::digest(&other_bytes));
    engine.install_verified_spk(Engine::prepare_verified_spk(&other_path, &other_hash).unwrap()).unwrap();
    let mut held: Vec<String> = engine
        .kernels
        .iter()
        .filter_map(|kernel| match &kernel.data {
            KernelData::Spk(spk) => Some(verified_spk_hash(spk).unwrap().to_string()),
            _ => None,
        })
        .collect();
    held.sort();
    let mut want = vec![spk_hash.clone(), other_hash];
    want.sort();
    assert_eq!(held, want, "every held SPK answers with its own file hash");
    drop(engine);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The verified-SPK guard holds if a future insertion path ever puts an unverified (memory-backed)
/// SPK into the engine: the helper refuses and traces `unverified`, and `kernel.state`, the segment
/// listing and the element host refuse instead of reporting a source without an identity.
#[test]
fn an_unverified_spk_is_refused_by_every_guard_if_one_is_ever_held() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let bytes = synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0);
    let spk = Spk::parse(bytes.clone()).unwrap();
    let sink = Arc::new(KernelTraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let refused = verified_spk_hash(&spk).map(str::to_string);
    drop(guard);
    assert!(refused.unwrap_err().to_string().contains(UNVERIFIED_SPK));
    let records = sink.0.lock().unwrap();
    let helper: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::verified_spk_hash").collect();
    assert_eq!(helper.len(), 1);
    assert_eq!(helper[0]["outcome"], "unverified");
    assert_eq!(helper[0]["error_class"], "kernel_integrity");
    drop(records);

    engine.kernels.push(
        LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: std::env::temp_dir().join("stkcraft-0192-memory.bsp"),
            bytes: bytes.len() as u64,
            text_sha256: None,
            content_sha256: format!("{:x}", Sha256::digest(&bytes)),
            data: KernelData::Spk(spk),
        }
        .into(),
    );
    let tai = engine.current_epoch().unwrap();
    let et = engine.spice_et(tai).unwrap();
    let state = engine.execute("kernel.state", &json!({"target":499, "center":399, "et":et})).unwrap_err().to_string();
    assert!(state.contains(UNVERIFIED_SPK), "{state}");
    let bodies = engine.execute("kernel.bodies", &json!({"et":et})).unwrap_err().to_string();
    assert!(bodies.contains(UNVERIFIED_SPK), "{bodies}");
    let host = engine.element_host_state(BodyId::Mars, tai).unwrap_err().to_string();
    assert!(host.contains("SPK graph contains unverified files"), "{host}");
}

/// Owner decision: `body.set` and `scenario.set centralBody` accept all 32 typed bodies. The display
/// body never changes a mission state's owner, an unknown body leaves the scenario unchanged, and
/// the project file stores the body in the current schema.
#[test]
fn every_typed_body_is_a_display_central_body_saved_in_the_current_schema() {
    let mut engine = sample_engine();
    for body in ["mars", "Titan", "pluto", "charon"] {
        let reply = engine.execute("body.set", &json!({"body": body})).unwrap();
        assert_eq!(reply["centralBody"], body.to_ascii_lowercase());
    }
    let state = engine.execute("object.state", &json!({"name": "ISS (ZARYA)", "frame": "icrf"})).unwrap();
    assert_eq!(state["centralBody"], "charon");
    assert_eq!(state["body"], "earth", "the owner is not the display body");
    engine.execute("scenario.set", &json!({"centralBody": "titan"})).unwrap();
    assert_eq!(engine.require_scenario().unwrap().central_body, CentralBody::Titan);
    let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    let refused = engine.execute("body.set", &json!({"body": "phoebe"})).unwrap_err().to_string();
    assert!(refused.contains("32 typed bodies"), "{refused}");
    assert!(engine.execute("scenario.set", &json!({"centralBody": "phoebe"})).is_err());
    assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before, "refusals leave the scenario unchanged");
    let saved: Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(saved["schemaVersion"], SCENARIO_SCHEMA_VERSION);
    assert_eq!(saved["centralBody"], "titan");
    assert_eq!(Scenario::from_json_bytes(&before).unwrap().central_body, CentralBody::Titan);
}
