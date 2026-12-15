//! One GM snapshot per session: headless sessions verify PCK GM synchronously; a GUI session uses
//! only the background verification it publishes and refuses element states until it is current.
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

const PENDING: &str = "pending background PCK verification";
const PCK_BYTES: &[u8] = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";

/// Sample scenario plus an Earth element satellite with a bound, verifiable GM and a facility.
fn engine_with_elements(tag: &str) -> (Engine, std::path::PathBuf, std::path::PathBuf) {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-gm-policy-{tag}-{}", std::process::id()));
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
    engine.execute("object.create.facility", &json!({"name":"GS", "body":"earth", "lat":0.0, "lon":0.0, "height":0.0})).unwrap();
    (engine, dir, pck)
}

fn icrf(engine: &mut Engine, name: &str) -> Result<stkcraft_math::Vec3, String> {
    engine
        .execute("object.state", &json!({"name": name, "frame": "icrf", "minutes": 5.0}))
        .map(|reply| stkcraft_math::Vec3::new(reply["x"].as_f64().unwrap(), reply["y"].as_f64().unwrap(), reply["z"].as_f64().unwrap()))
        .map_err(|error| error.to_string())
}

fn binding_status(engine: &mut Engine) -> String {
    engine.execute("scenario.info", &Value::Null).unwrap()["gmBindings"][0]["status"].as_str().unwrap().to_string()
}

fn orbit_report(engine: &mut Engine) -> Result<Value, EngineError> {
    engine.execute("report.generate", &json!({"kind":"orbit", "target":"ELEMENTS", "fromMinutes":0.0, "toMinutes":1.0, "format":"csv"}))
}

#[test]
fn synchronous_sessions_verify_and_gui_sessions_use_only_the_published_snapshot() {
    let (mut engine, dir, pck) = engine_with_elements("policy");
    // Headless default: every operation verifies the bound PCK itself.
    let synchronous = icrf(&mut engine, "ELEMENTS").unwrap();
    assert!(orbit_report(&mut engine).is_ok());
    assert!(binding_status(&mut engine).starts_with("content matched;"));

    // GUI policy before any verification is published: element states are pending, TLE work is not.
    engine.enable_published_gm();
    let pending = icrf(&mut engine, "ELEMENTS").unwrap_err();
    assert!(pending.contains(PENDING), "{pending}");
    assert!(orbit_report(&mut engine).unwrap_err().to_string().contains(PENDING));
    assert!(icrf(&mut engine, "ISS (ZARYA)").is_ok(), "TLE states need no GM");
    assert!(engine.execute("access.compute", &json!({"from":"GS", "to":"ISS (ZARYA)", "startMinutes":0.0, "stopMinutes":60.0})).is_ok());
    assert!(binding_status(&mut engine).contains(PENDING));

    // Published: the same state as the synchronous verification, without reading the file again.
    engine.publish_gm_validation(Arc::new(engine.prepare_gm_validation().unwrap().validate()));
    let published = icrf(&mut engine, "ELEMENTS").unwrap();
    assert!((published - synchronous).norm() < 1e-9, "{published:?} vs {synchronous:?}");
    assert!(orbit_report(&mut engine).is_ok());
    assert!(binding_status(&mut engine).starts_with("content matched;"));
    std::fs::remove_file(&pck).unwrap();
    assert!(icrf(&mut engine, "ELEMENTS").is_ok(), "a published snapshot reads no PCK file");
    engine.gm_policy = GmSnapshotPolicy::Synchronous;
    assert!(icrf(&mut engine, "ELEMENTS").is_err(), "a synchronous session re-reads the missing file");

    // A scenario edit makes the published verification stale; republishing restores it; clearing
    // withdraws it.
    std::fs::write(&pck, PCK_BYTES).unwrap();
    engine.enable_published_gm();
    engine.publish_gm_validation(Arc::new(engine.prepare_gm_validation().unwrap().validate()));
    assert!(icrf(&mut engine, "ELEMENTS").is_ok());
    engine.execute("object.create.facility", &json!({"name":"GS-2", "body":"earth", "lat":1.0, "lon":2.0, "height":0.0})).unwrap();
    assert!(icrf(&mut engine, "ELEMENTS").unwrap_err().contains(PENDING), "an edit makes the verification stale");
    engine.publish_gm_validation(Arc::new(engine.prepare_gm_validation().unwrap().validate()));
    assert!(icrf(&mut engine, "ELEMENTS").is_ok());
    engine.clear_published_gm();
    assert!(icrf(&mut engine, "ELEMENTS").unwrap_err().contains(PENDING));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn gm_snapshot_source_is_traced_by_class_and_count() {
    let (mut engine, dir, pck) = engine_with_elements("trace");
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    drop(engine.mission_snapshot());
    engine.enable_published_gm();
    drop(engine.mission_snapshot());
    engine.publish_gm_validation(Arc::new(engine.prepare_gm_validation().unwrap().validate()));
    drop(engine.mission_snapshot());
    engine.scenario_revision += 1;
    drop(engine.mission_snapshot());
    drop(guard);
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::gm_snapshot").collect();
    let classes: Vec<&str> = traced.iter().map(|record| record["output"]["class"].as_str().unwrap()).collect();
    assert_eq!(classes, ["synchronous", "pending", "published", "stale"], "{traced:?}");
    let verified: Vec<u64> = traced.iter().map(|record| record["output"]["verified"].as_u64().unwrap()).collect();
    assert_eq!(verified, [1, 0, 1, 0]);
    let path = pck.display().to_string();
    for record in &traced {
        assert_eq!(record["input"]["bindings"], 1);
        let text = record.to_string();
        assert!(!text.contains(&path) && !text.contains("ELEMENTS") && !text.contains("398600"), "path, name or GM in trace: {text}");
    }
    drop(records);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A report whose target state depends on GM verification that is not published yet is refused at
/// the start bound, before any interior sample, through `report.generate`, and succeeds once the
/// verification is published; the trace names the class and minute, never the target.
#[test]
fn orbit_report_names_the_bound_of_a_missing_gm_dependency() {
    let (mut engine, dir, _pck) = engine_with_elements("report-bound");
    engine.enable_published_gm();
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let refused = orbit_report(&mut engine).unwrap_err().to_string();
    drop(guard);
    assert!(refused.contains("report dependency unavailable at the start bound (0 min)"), "{refused}");
    assert!(refused.contains(PENDING), "the cause is kept: {refused}");
    let records = sink.0.lock().unwrap();
    let generated: Vec<&Value> = records.iter().filter(|record| record["function"] == "report::generate_with_resolver").collect();
    assert_eq!(generated.len(), 1, "{generated:?}");
    assert_eq!(generated[0]["error"], "dependency");
    assert_eq!(generated[0]["failed_at_minutes"].as_f64(), Some(0.0));
    let preflight: Vec<&Value> = records.iter().filter(|record| record["function"] == "report::preflight").collect();
    assert_eq!(preflight.len(), 1, "the stop bound is not reached: {preflight:?}");
    for record in records.iter().filter(|record| record["function"].as_str().is_some_and(|name| name.starts_with("report::"))) {
        let text = record.to_string();
        assert!(!text.contains("ELEMENTS") && !text.contains(PENDING), "name or text in trace: {text}");
    }
    drop(records);
    engine.publish_gm_validation(Arc::new(engine.prepare_gm_validation().unwrap().validate()));
    assert!(orbit_report(&mut engine).is_ok());
    std::fs::remove_dir_all(dir).unwrap();
}
