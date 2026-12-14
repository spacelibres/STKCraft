//! Earth-owned element satellites answer in every geocentric frame by the scenario convention.
use super::*;

#[derive(Default)]
struct TraceCapture(std::sync::Mutex<Vec<Value>>);

impl stkcraft_trace::Sink for TraceCapture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

const NAME: &str = "ELEMENTS";

fn elements(convention: DynamicalConvention, epoch: Epoch) -> stkcraft_scenario::OrbitElements {
    stkcraft_scenario::OrbitElements {
        dynamical_convention: convention,
        epoch_tai: epoch,
        frame: stkcraft_scenario::ElementFrame::Icrf,
        semi_major_axis_km: 7000.0,
        eccentricity: 0.001,
        inclination_deg: 51.6,
        raan_deg: 10.0,
        arg_perigee_deg: 20.0,
        true_anomaly_deg: 30.0,
    }
}

/// Sample scenario plus an Earth element satellite with a bound, verifiable Earth GM.
fn engine_with_elements(tag: &str) -> (Engine, std::path::PathBuf) {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-element-frames-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pck = dir.join("earth-gm.tpc");
    let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
    std::fs::write(&pck, bytes).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399, "path":pck, "sha256":format!("{:x}", Sha256::digest(bytes)), "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":7000.0, "eccentricity":0.001, "inclinationDeg":51.6, "raanDeg":10.0, "argPerigeeDeg":20.0, "trueAnomalyDeg":30.0});
    engine.execute("object.create.satellite", &json!({"name":NAME, "body":"earth", "orbit": orbit})).unwrap();
    (engine, dir)
}

#[test]
fn element_states_in_geocentric_frames_follow_the_scenario_convention() {
    let (engine, dir) = engine_with_elements("frames");
    let scenario = engine.require_scenario().unwrap();
    let eop = scenario.eop.clone().unwrap_or_default();
    let mission = engine.mission_snapshot();
    let minutes = 17.0;
    let tai_at = |at: f64| scenario.epoch.checked_add(TimeSpan::from_seconds_f64(at * 60.0).unwrap()).unwrap();
    let icrf_at = |at: f64| mission.mission_state(NAME, Frame::Icrf, at).unwrap().position;
    for frame in [Frame::Ecef, Frame::Itrf, Frame::J2000, Frame::Gcrf, Frame::Mod, Frame::Tod, Frame::Teme] {
        let expected = |at: f64| stkcraft_frames::transform(Frame::Icrf, frame, icrf_at(at), tai_at(at), &eop).unwrap();
        let state = mission.mission_state(NAME, frame, minutes).unwrap();
        assert!((state.position - expected(minutes)).norm() < 1e-9, "{frame:?} position");
        // Velocity: 1 s TAI central difference in the target frame, as for scenario objects.
        let velocity = expected(minutes + 0.5 / 60.0) - expected(minutes - 0.5 / 60.0);
        assert!((state.velocity - velocity).norm() < 1e-9, "{frame:?} velocity");
        assert_eq!(state.frame, frame);
        assert_eq!(state.parent_body, BodyId::Earth);
        assert!((state.position.norm() - icrf_at(minutes).norm()).abs() < 1e-6, "{frame:?} keeps the geocentric radius");
    }
    drop(mission);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ecef_state_agrees_with_the_bodyfixed_state_and_the_subpoint() {
    let (mut engine, dir) = engine_with_elements("bodyfixed");
    let ecef = engine.execute("object.state", &json!({"name":NAME, "frame":"ecef", "minutes":17.0})).unwrap();
    let fixed = engine.execute("object.state", &json!({"name":NAME, "frame":"bodyfixed", "minutes":17.0})).unwrap();
    for key in ["x", "y", "z", "vx", "vy", "vz"] {
        let (a, b) = (ecef[key].as_f64().unwrap(), fixed[key].as_f64().unwrap());
        assert!((a - b).abs() < 1e-9, "{key}: ecef {a} vs bodyfixed {b}");
    }
    let subpoint = engine.execute("object.subpoint", &json!({"name":NAME, "minutes":17.0})).unwrap();
    let state = engine.mission_state(NAME, Frame::Ecef, 17.0).unwrap();
    let (lat, lon, height) = stkcraft_frames::ecef_to_geodetic(state.position);
    assert!((subpoint["latDeg"].as_f64().unwrap() - lat.to_degrees()).abs() < 1e-9);
    assert!((subpoint["lonDeg"].as_f64().unwrap() - lon.to_degrees()).abs() < 1e-9);
    assert!((subpoint["altKm"].as_f64().unwrap() - height).abs() < 1e-9);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn access_to_an_element_satellite_matches_independent_elevations() {
    let (mut engine, dir) = engine_with_elements("access");
    let (lat_deg, lon_deg) = (28.5_f64, -80.6_f64);
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"GS", "lat":lat_deg, "lon":lon_deg, "height":0.0})).unwrap();
    let min_elevation = 10.0;
    let result = engine
        .execute(
            "access.compute",
            &json!({"from":"GS", "to":NAME, "startMinutes":0.0, "stopMinutes":1440.0,
                "constraints":[{"type":"minElevation", "minElevationDeg":min_elevation}]}),
        )
        .unwrap();
    let windows: Vec<(f64, f64)> = result["windows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|window| (window["startMinutes"].as_f64().unwrap(), window["endMinutes"].as_f64().unwrap()))
        .collect();
    assert!(!windows.is_empty(), "a 620 km, 51.6 deg orbit passes over a 28.5 deg site within a day");
    // Elevation computed independently: geodetic up vector at the site and ECEF positions.
    let (lat, lon) = (lat_deg.to_radians(), lon_deg.to_radians());
    let site = stkcraft_frames::geodetic_to_ecef(lat, lon, 0.0);
    let up = (lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    let elevation = |at: f64| {
        let rel = engine.mission_state(NAME, Frame::Ecef, at).unwrap().position - site;
        ((rel.x * up.0 + rel.y * up.1 + rel.z * up.2) / rel.norm()).asin().to_degrees()
    };
    for (start, end) in &windows {
        let inside = elevation(0.5 * (start + end));
        assert!(inside >= min_elevation - 1e-6, "window {start}-{end}: midpoint elevation {inside}");
    }
    for pair in windows.windows(2) {
        let gap = 0.5 * (pair[0].1 + pair[1].0);
        let outside = elevation(gap);
        assert!(outside < min_elevation, "gap at {gap} min: elevation {outside}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn non_earth_unverified_and_local_frames_stay_refused_and_are_traced() {
    let (mut engine, dir) = engine_with_elements("refusals");
    let scenario = engine.require_scenario_mut().unwrap();
    let epoch = scenario.epoch;
    scenario
        .add_satellite_orbit("MARS-ELEMENTS", BodyId::Mars, Some(elements(DynamicalConvention::BarycentricTdbScaled, epoch)), None, None)
        .unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let mission = engine.mission_snapshot();
    assert!(mission.mission_state(NAME, Frame::Ecef, 5.0).is_ok());
    let mars = mission.mission_state("MARS-ELEMENTS", Frame::Ecef, 5.0).unwrap_err().to_string();
    assert!(mars.contains("only the ICRF frame"), "{mars}");
    assert!(mission.mission_state(NAME, Frame::Ned, 5.0).is_err());
    assert!(mission.mission_state(NAME, Frame::Ecef, f64::NAN).is_err());
    drop(mission);
    drop(guard);
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::element_frame_state").collect();
    assert!(traced.iter().any(|record| record["input"]["frame"] == "ecef"
        && record["input"]["owner_naif_id"] == 399
        && record["input"]["time_scale"] == "TAI"
        && record["output"]["position_km"].as_array().map(Vec::len) == Some(3)));
    assert!(traced.iter().any(|record| record["input"]["owner_naif_id"] == 499 && record["error_class"].is_string()));
    assert!(traced.iter().any(|record| record["input"]["frame"] == "ned" && record["error_class"].is_string()));
    let dir_text = dir.display().to_string();
    for record in &traced {
        let text = record.to_string();
        assert!(!text.contains("ELEMENTS") && !text.contains(&dir_text), "name or path in trace: {text}");
    }
    drop(records);
    // Without a verified GM binding there is no element state in any frame.
    let mut plain = Engine::new();
    plain.execute("scenario.sample", &Value::Null).unwrap();
    let scenario = plain.require_scenario_mut().unwrap();
    let epoch = scenario.epoch;
    scenario.add_satellite_orbit("UNVERIFIED", BodyId::Earth, Some(elements(DynamicalConvention::GeocentricTtScaled, epoch)), None, None).unwrap();
    assert!(plain.mission_state("UNVERIFIED", Frame::Ecef, 0.0).is_err());
    assert!(plain.mission_state("UNVERIFIED", Frame::Icrf, 0.0).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
