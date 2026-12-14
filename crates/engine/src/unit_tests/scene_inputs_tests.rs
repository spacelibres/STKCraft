//! Scene inputs come from one engine function for every view, export and screenshot: its orbit
//! data follow one rule (a mission snapshot, or TLE periods only without one) and both functions
//! trace counts and classes only.
use super::*;
use std::sync::Arc;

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

const PCK_BYTES: &[u8] = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";

/// Sample scenario plus an Earth element satellite with a bound, verifiable GM.
fn engine_with_elements(tag: &str) -> (Engine, std::path::PathBuf) {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-scene-inputs-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pck = dir.join("earth-gm.tpc");
    std::fs::write(&pck, PCK_BYTES).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399, "path":pck, "sha256":format!("{:x}", Sha256::digest(PCK_BYTES)), "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":7000.0, "eccentricity":0.001, "inclinationDeg":51.6, "raanDeg":10.0, "argPerigeeDeg":20.0, "trueAnomalyDeg":30.0});
    engine.execute("object.create.satellite", &json!({"name":"ELEMENTS", "body":"earth", "orbit": orbit})).unwrap();
    (engine, dir)
}

#[test]
fn scene_orbit_data_follow_one_rule_and_are_traced_by_class() {
    let (engine, dir) = engine_with_elements("rule");
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let plain = engine.scene_inputs(None, &["earth"]).unwrap();
    let mission = engine.mission_snapshot();
    let verified = engine.scene_inputs(Some(&mission), &[]).unwrap();
    let refused = Engine::new().scene_inputs(None, &[]);
    drop(guard);
    // No kernels: no positions and no trajectories even with a host given.
    assert!(plain.body_positions.is_empty() && plain.kernel_unavailable_bodies.is_empty() && plain.body_trajectories.is_empty());
    // Without a snapshot: TLE periods only and no GM sources.
    assert_eq!(plain.orbit_periods_minutes, engine.interactive_orbit_periods());
    assert!(plain.orbit_periods_minutes.contains_key("ISS (ZARYA)") && !plain.orbit_periods_minutes.contains_key("ELEMENTS"));
    assert!(plain.orbit_gm_sources.is_empty());
    // With one: exactly the snapshot's periods and GM sources.
    assert_eq!(verified.orbit_periods_minutes, mission.orbit_periods());
    assert_eq!(verified.orbit_gm_sources, mission.orbit_gm_bindings());
    assert!(verified.orbit_periods_minutes.contains_key("ELEMENTS") && verified.orbit_gm_sources.contains_key("ELEMENTS"));
    assert_eq!(engine.scene_orbit_inputs(None), (plain.orbit_periods_minutes.clone(), HashMap::new()));
    assert!(matches!(refused, Err(EngineError::NoScenario)), "{refused:?}");

    let records = sink.0.lock().unwrap();
    let scene: Vec<_> = records.iter().filter(|record| record["function"] == "engine::scene_inputs").collect();
    assert_eq!(scene.len(), 3, "{scene:?}");
    assert_eq!(scene[0]["input"]["gm_source"], "interactive");
    assert_eq!(scene[0]["input"]["hosts"], 1);
    assert_eq!(scene[0]["input"]["time_scale"], "TAI");
    assert_eq!(scene[0]["output"]["periods"], plain.orbit_periods_minutes.len());
    assert_eq!(scene[0]["output"]["gm_bindings"], 0);
    assert_eq!(scene[0]["output"]["trajectories"], 0);
    assert_eq!(scene[1]["input"]["gm_source"], "snapshot");
    assert_eq!(scene[1]["output"]["periods"], verified.orbit_periods_minutes.len());
    assert_eq!(scene[1]["output"]["gm_bindings"], 1);
    assert_eq!(scene[2]["error_class"], "no_scenario");
    let orbit: Vec<&str> = records
        .iter()
        .filter(|record| record["function"] == "engine::scene_orbit_inputs")
        .map(|record| record["input"]["gm_source"].as_str().unwrap())
        .collect();
    assert_eq!(orbit, ["interactive", "snapshot"]);
    let path = dir.display().to_string();
    for record in records.iter().filter(|record| record["function"].as_str().is_some_and(|name| name.starts_with("engine::scene_"))) {
        let text = record.to_string();
        assert!(!text.contains("ELEMENTS") && !text.contains("ISS") && !text.contains(&path), "name or path in trace: {text}");
    }
    drop(records);
    drop(mission);
    std::fs::remove_dir_all(dir).unwrap();
}
