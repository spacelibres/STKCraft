//! Scene orbit periods have one GM-independent interactive rule (TLE satellites only); element
//! periods come only from a verified mission snapshot, and SPK satellites have none.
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

const EARTH_GM: f64 = 398600.4418;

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

/// Sample scenario (two TLE satellites) plus an Earth element satellite with a verifiable bound GM,
/// an SPK satellite and a Mars element satellite without any GM binding.
fn engine_with_sources(tag: &str) -> (Engine, std::path::PathBuf) {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-interactive-orbits-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pck = dir.join("earth-gm.tpc");
    let bytes = format!("KPL/PCK\n\\begindata\nBODY399_GM = {EARTH_GM}\n");
    std::fs::write(&pck, bytes.as_bytes()).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399, "path":pck, "sha256":format!("{:x}", Sha256::digest(bytes.as_bytes())), "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":7000.0, "eccentricity":0.001, "inclinationDeg":51.6, "raanDeg":10.0, "argPerigeeDeg":20.0, "trueAnomalyDeg":30.0});
    engine.execute("object.create.satellite", &json!({"name":"ELEMENTS", "body":"earth", "orbit": orbit})).unwrap();
    let scenario = engine.require_scenario_mut().unwrap();
    let epoch = scenario.epoch;
    scenario.add_satellite_orbit("SPK-SAT", BodyId::Earth, None, Some(-42), None).unwrap();
    scenario.add_satellite_orbit("UNBOUND", BodyId::Mars, Some(elements(DynamicalConvention::BarycentricTdbScaled, epoch)), None, None).unwrap();
    (engine, dir)
}

#[test]
fn interactive_periods_are_tle_only_and_verified_periods_add_bound_elements() {
    let (mut engine, dir) = engine_with_sources("periods");
    let listed = engine.execute("object.list", &Value::Null).unwrap();
    let interactive = engine.interactive_orbit_periods();
    let tle: Vec<&Value> = listed["objects"].as_array().unwrap().iter().filter(|object| object["orbitType"] == "tle").collect();
    assert_eq!(tle.len(), 2, "{listed}");
    assert_eq!(interactive.len(), 2, "{interactive:?}");
    for object in tle {
        let name = object["name"].as_str().unwrap();
        // Independent of the propagator: one revolution of the published mean motion.
        let expected = 1440.0 / object["orbit"]["meanMotionRevPerDay"].as_f64().unwrap();
        assert!((interactive[name] - expected).abs() < 1e-9, "{name}: {} vs {expected}", interactive[name]);
    }
    for excluded in ["ELEMENTS", "SPK-SAT", "UNBOUND"] {
        assert!(!interactive.contains_key(excluded), "{excluded} has no GM-independent period");
    }
    let mission = engine.mission_snapshot();
    let verified = mission.orbit_periods();
    let expected = std::f64::consts::TAU * (7000.0_f64.powi(3) / EARTH_GM).sqrt() / 60.0;
    assert!((verified["ELEMENTS"] - expected).abs() < 1e-9, "{} vs {expected}", verified["ELEMENTS"]);
    for (name, period) in &interactive {
        assert_eq!(verified.get(name), Some(period), "{name}: the TLE rule is shared");
    }
    assert!(!verified.contains_key("SPK-SAT") && !verified.contains_key("UNBOUND"), "{verified:?}");
    let bindings = mission.orbit_gm_bindings();
    assert_eq!(bindings.len(), 1, "{bindings:?}");
    assert_eq!(bindings["ELEMENTS"].naif_id, 399);
    drop(mission);
    assert!(Engine::new().interactive_orbit_periods().is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn interactive_period_rule_is_traced_with_counts_only() {
    let (engine, dir) = engine_with_sources("trace");
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let periods = engine.interactive_orbit_periods();
    let empty = Engine::new().interactive_orbit_periods();
    drop(guard);
    assert_eq!(periods.len(), 2);
    assert!(empty.is_empty());
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::interactive_orbit_periods").collect();
    assert_eq!(traced.len(), 2, "{traced:?}");
    let first = traced[0];
    assert_eq!(first["input"]["satellite_count"], 5);
    assert_eq!(first["input"]["time_scale"], "TAI");
    assert_eq!(first["output"]["tle_periods"], 2);
    assert_eq!(first["output"]["excluded_elements"], 2);
    assert_eq!(first["output"]["excluded_spk"], 1);
    assert_eq!(first["output"]["invalid_periods"], 0);
    let second = traced[1];
    assert_eq!(second["input"]["satellite_count"], 0);
    assert_eq!(second["output"]["tle_periods"], 0);
    for record in &traced {
        let text = record.to_string();
        for name in ["ISS", "GPS", "ELEMENTS", "SPK-SAT", "UNBOUND"] {
            assert!(!text.contains(name), "object name in trace: {text}");
        }
    }
    drop(records);
    std::fs::remove_dir_all(dir).unwrap();
}
