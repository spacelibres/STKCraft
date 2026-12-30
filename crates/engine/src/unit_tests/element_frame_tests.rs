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

#[test]
fn osculating_elements_use_the_bound_state_and_one_epoch_grid() {
    let (mut engine, dir) = engine_with_elements("osculating");
    let epoch = Epoch::from_tai_nanoseconds(0);
    engine.require_scenario_mut().unwrap().epoch = epoch;
    let orbit = elements(DynamicalConvention::GeocentricTtScaled, epoch);
    let offset = 0.0;
    let input = json!({"name":NAME,"timesMinutes":[offset,offset+10.0]});
    let output = engine.execute("object.elements", &input).unwrap();
    let rows = output["samples"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let first = &rows[0];
    let near = |k: &str, v: f64, eps: f64| assert!((first[k].as_f64().unwrap() - v).abs() < eps, "{k} {}", first[k]);
    near("semiMajorAxisKm", orbit.semi_major_axis_km, 1e-7);
    near("eccentricity", orbit.eccentricity, 1e-12);
    near("inclinationRad", orbit.inclination_deg.to_radians(), 1e-12);
    near("raanRad", orbit.raan_deg.to_radians(), 1e-12);
    near("argumentOfPeriapsisRad", orbit.arg_perigee_deg.to_radians(), 1e-10);
    near("trueAnomalyRad", orbit.true_anomaly_deg.to_radians(), 1e-10);
    near("periapsisRadiusKm", 6993.0, 1e-7);
    assert_eq!(first["conic"], "elliptic");
    assert_ne!(first["trueAnomalyRad"], rows[1]["trueAnomalyRad"]);
    assert_eq!(output["gmSource"]["variable"], "BODY399_GM");
    assert!(!output.to_string().contains("earth-gm.tpc"));
    assert_eq!(output["frame"], "icrf");
    assert_eq!(output["originNaifId"], 399);
    assert_eq!(output["proof"]["certified"], false);
    let one = engine.execute("object.elements", &json!({"name":NAME,"minutes":offset})).unwrap();
    assert_eq!(one["samples"][0], *first);
    std::fs::remove_dir_all(dir).unwrap();
    assert!(engine.execute("object.elements", &input).is_err());
}

#[test]
fn osculating_inputs_require_a_satellite_inertial_axes_and_distinct_tai_epochs() {
    let (mut engine, dir) = engine_with_elements("osc-guards");
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let before = engine.minutes;
    for frame in ["icrf", "j2000", "gcrf"] {
        let request = json!({"name":"ISS (ZARYA)","frame":frame,"minutes":0.0});
        let state = engine.execute("object.state", &request).unwrap();
        let osc = engine.execute("object.elements", &request).unwrap();
        assert_eq!(osc["frame"], frame);
        let row = &osc["samples"][0];
        assert_eq!(row["epochTai"], state["epochTai"]);
        assert_eq!(row["stateContext"], state["stateContext"]);
        for (i, k) in ["x", "y", "z"].iter().enumerate() {
            assert_eq!(row["positionKm"][i], state[*k]);
            assert_eq!(row["velocityKmS"][i], state[format!("v{k}")]);
        }
        assert_eq!(osc["gmSource"]["dynamicalConvention"], "geocentricTtScaled");
        assert!(row["periodSeconds"].as_f64().unwrap() > 0.);
    }
    for bad in [
        json!({"name":"GODL"}),
        json!({"name":NAME,"frame":"itrf"}),
        json!({"name":NAME,"frame":"teme"}),
        json!({"name":NAME,"gm":1}),
        json!({"name":NAME,"minutes":0,"timesMinutes":[0]}),
        json!({"name":NAME,"timesMinutes":[]}),
        json!({"name":NAME,"timesMinutes":null}),
        json!({"name":NAME,"timesMinutes":[0,null]}),
        json!({"name":NAME,"timesMinutes":[1,0]}),
        json!({"name":NAME,"timesMinutes":[0,1e-14]}),
        json!({"name":NAME,"timesMinutes":[0,1e300]}),
        json!({"name":NAME,"timesMinutes":(0..65).collect::<Vec<_>>()}),
    ] {
        assert!(engine.execute("object.elements", &bad).is_err(), "{bad}");
    }
    assert_eq!(engine.minutes, before);
    let request = json!({"name":"ISS (ZARYA)"});
    let scenario = engine.require_scenario_mut().unwrap();
    scenario
        .add_satellite_orbit("MARS-OSC", BodyId::Mars, Some(elements(DynamicalConvention::BarycentricTdbScaled, scenario.epoch)), None, None)
        .unwrap();
    assert!(engine.execute("object.elements", &json!({"name":"MARS-OSC"})).is_err());
    engine.require_scenario_mut().unwrap().gm_bindings[0].dynamical_convention = DynamicalConvention::BarycentricTdbScaled;
    assert!(engine.execute("object.elements", &request).is_err());
    engine.require_scenario_mut().unwrap().gm_bindings.clear();
    assert!(engine.execute("object.elements", &request).is_err());
    drop(guard);
    let events = sink.0.lock().unwrap();
    for failed in [false, true] {
        assert!(events.iter().any(|e| e["function"] == "engine::cmd_object_elements" && e["error"].is_string() == failed));
    }
    assert!(!events.iter().filter(|e| e["function"] == "engine::cmd_object_elements").any(|e| e.to_string().contains("earth-gm.tpc")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn orbital_frames_distinguish_projected_velocities_and_sampled_rotating_rates() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let (a, b) = ("GPS BIIR-5", "ISS (ZARYA)");
    let opt = json!({"from":a,"to":b,"orbitalFrames":true,"timesMinutes":[0.,1.,3.]});
    let data = engine.execute("object.relative", &opt).unwrap();
    let rows = data["samples"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(data["orbitalFrames"]["primaryId"], data["fromId"]);
    for j in 0..3 {
        let o = &rows[j]["orbital"];
        let rates = &o["sampledRates"];
        assert_eq!(rates["method"], ["forward", "centered", "backward"][j]);
        for frame in ["ric", "ntc"] {
            let pos = |i: usize, k: usize| rows[i]["orbital"][frame]["positionKm"][k].as_f64().unwrap();
            let mut different = false;
            for k in 0..3 {
                let f = (pos(1, k) - pos(0, k)) / 60.;
                let g = (pos(2, k) - pos(1, k)) / 120.;
                let expected = [f, (2. * f + g) / 3., g][j];
                let rate = rates[format!("{frame}KmS")][k].as_f64().unwrap();
                assert!((rate - expected).abs() < 1e-12);
                different |= (rate - o[frame]["inertialVelocityDiffKmS"][k].as_f64().unwrap()).abs() > 1e-6;
            }
            assert!(different);
        }
        let one = engine.execute("object.relative", &json!({"from":a,"to":b,"minutes":([0.,1.,3.][j]),"orbitalFrames":true})).unwrap();
        assert_eq!(one["samples"][0]["orbital"]["ric"], o["ric"]);
        assert!(one["samples"][0]["orbital"]["sampledRates"].is_null());
    }
    for bad in [json!({"from":a,"to":b,"orbitalFrames":1}), json!({"from":a,"to":b,"orbitalFrames":null})] {
        assert!(engine.execute("object.relative", &bad).is_err());
    }
}

#[test]
fn relative_states_match_each_inertial_endpoint_and_reject_incompatible_inputs() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let cursor = engine.minutes;
    let (a, b) = ("GPS BIIR-5", "ISS (ZARYA)");
    for frame in ["icrf", "gcrf", "j2000"] {
        let pair = |a, b| json!({"from":a,"to":b,"frame":frame,"timesMinutes":[0.,1.5]});
        let out = engine.execute("object.relative", &pair(a, b)).unwrap();
        let inv = engine.execute("object.relative", &pair(b, a)).unwrap();
        assert_ne!(out["fromId"], out["toId"]);
        assert_eq!(out["proof"]["certified"], false);
        assert_eq!(out["frame"], frame);
        assert_eq!(out["samples"].as_array().unwrap().len(), 2);
        for (j, t) in [0., 1.5].into_iter().enumerate() {
            let s = &out["samples"][j];
            let r = &inv["samples"][j];
            let query = |name| json!({"name":name,"frame":frame,"minutes":t});
            let p = engine.execute("object.state", &query(a)).unwrap();
            let q = engine.execute("object.state", &query(b)).unwrap();
            assert_eq!(s["epochTai"], p["epochTai"]);
            assert_eq!(s["epochTai"], q["epochTai"]);
            assert_eq!(s["stateContext"]["sources"][0], p["stateContext"]["sources"][0]);
            assert_eq!(s["stateContext"]["sources"][1], q["stateContext"]["sources"][0]);
            for (i, k) in ["x", "y", "z"].iter().enumerate() {
                for (field, axis) in [("positionKm", k.to_string()), ("velocityKmS", format!("v{k}"))] {
                    let val = q[&axis].as_f64().unwrap() - p[&axis].as_f64().unwrap();
                    assert_eq!(s[field][i].as_f64(), Some(val));
                    assert_eq!(r[field][i].as_f64(), Some(-val));
                }
            }
            for k in ["rangeKm", "rangeRateKmS", "relativeSpeedKmS"] {
                assert!(s[k].is_number());
                assert_eq!(s[k], r[k]);
            }
            let one = engine.execute("object.relative", &json!({"from":a,"to":b,"frame":frame,"minutes":t})).unwrap();
            assert_eq!(&one["samples"][0], s);
        }
    }
    for bad in [
        json!({"from":a,"to":a}),
        json!({"from":"unknown","to":a}),
        json!({"from":a,"to":b,"frame":"itrf"}),
        json!({"from":a,"to":b,"frame":"teme"}),
        json!({"from":a,"to":b,"timesMinutes":[0.,1e-14]}),
        json!({"from":a,"to":b,"timesMinutes":[1.,0.]}),
        json!({"from":a,"to":b,"timesMinutes":[]}),
        json!({"from":a,"to":b,"timesMinutes":[0,1e300]}),
        json!({"from":a,"to":b,"timesMinutes":[0],"minutes":0}),
        json!({"from":a,"to":b,"timesMinutes":(0..65).collect::<Vec<_>>()}),
        json!({"from":a,"to":b,"correction":"LT"}),
    ] {
        assert!(engine.execute("object.relative", &bad).is_err(), "{bad}");
    }
    assert_eq!(engine.minutes, cursor);
    drop(guard);
    let traces = sink.0.lock().unwrap();
    for f in ["engine::cmd_object_relative", "engine::inertial_grid"] {
        for failed in [false, true] {
            assert!(traces.iter().any(|x| x["function"] == f && x["error"].is_string() == failed), "{f} {failed}");
        }
    }
}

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
