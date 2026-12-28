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

#[test]
fn gm_verification_cannot_follow_the_same_document_into_a_different_engine() {
    let (mut source, dir, _) = engine_with_elements("move-document");
    let mut first = Engine::new();
    first.scenario = source.scenario.take();
    let checked = first.prepare_gm_validation().unwrap().validate();
    assert!(first.mission_snapshot_from_validation(&checked).is_ok());
    // Moving the document preserves its identity, but host selections are session-local.
    let mut second = Engine::new();
    second.scenario = first.scenario.take();
    assert!(second.mission_snapshot_from_validation(&checked).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scenario_info_uses_one_read_for_a_shared_pck() {
    let (mut native, dir, pck) = engine_with_elements("shared-pck");
    // Synthetic constants exercise identity and file reuse only.
    let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\nBODY301_GM = 1.0\n";
    std::fs::write(&pck, bytes).unwrap();
    let digest = format!("{:x}", Sha256::digest(bytes));
    for (body, scale) in [(399, "geocentricTtScaled"), (301, "barycentricTdbScaled")] {
        native.execute("kernel.bind_gm", &json!({"body":body,"path":pck,"sha256":digest,"dynamicalConvention":scale})).unwrap();
    }
    let mut scene = native.scenario.take().unwrap();
    scene.detach_source_paths().unwrap();
    let mut session =
        ProjectSources { oems: ProjectOems::BySha256(&[]), eop: None, gm_pcks: &[(&digest, &pck)], cio_directory: None }.open(scene).unwrap();
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let info = session.execute("scenario.info", &Value::Null).unwrap();
    drop(guard);
    let items = info["gmBindings"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|b| b["status"].as_str().unwrap().starts_with("content matched;")));
    let records = sink.0.lock().unwrap();
    assert_eq!(records.iter().filter(|r| r["function"] == "engine::read_gm_pck").count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn authorized_pck_is_session_local_and_checked_on_use() {
    let (mut native, dir, pck) = engine_with_elements("provision");
    let reference = icrf(&mut native, "ELEMENTS").unwrap();
    let mut scene = native.scenario.take().unwrap();
    assert!(scene.detach_source_paths().unwrap());
    let saved = scene.to_json_bytes().unwrap();
    let digest = scene.gm_bindings[0].sha256.clone();
    let files = [(digest.as_str(), pck.as_path())];
    let open =
        |gm_pcks: &[(&str, &Path)]| ProjectSources { oems: ProjectOems::BySha256(&[]), eop: None, gm_pcks, cio_directory: None }.open(scene.clone());
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    assert!(open(&[files[0], files[0]]).is_err());
    assert!(open(&[files[0]; stkcraft_scenario::MAX_GM_FILES + 1]).is_err());
    assert!(open(&[(&digest, Path::new("relative"))]).is_err());
    assert!(open(&[("bad", &pck)]).is_err());
    assert!(open(&[(&"a".repeat(64), &pck)]).unwrap().project_files.gm.is_empty());
    let mut session = open(&files).unwrap();
    assert_eq!(icrf(&mut session, "ELEMENTS").unwrap(), reference);
    assert_eq!(session.require_scenario().unwrap().to_json_bytes().unwrap(), saved);
    assert!(!session.execute("scenario.info", &Value::Null).unwrap().to_string().contains("earth-gm.tpc"));
    let params = json!({"kind":"orbit","target":"ELEMENTS","fromMinutes":0.0,"toMinutes":1.0,"format":"csv"});
    let expected = orbit_report(&mut session).unwrap();
    for published in [false, true] {
        if published {
            session.enable_published_gm();
            session.publish_gm_validation(Arc::new(session.prepare_gm_validation().unwrap().validate()));
        }
        let job = session.prepare_analysis("report.generate", params.clone()).unwrap();
        assert_eq!(job.run().publish(&session).unwrap(), expected);
    }
    std::fs::write(&pck, [PCK_BYTES, b"\n"].concat()).unwrap();
    assert!(session.check_session_output(&pck).is_err());
    session.publish_gm_validation(Arc::new(session.prepare_gm_validation().unwrap().validate()));
    assert!(icrf(&mut session, "ELEMENTS").unwrap_err().contains("SHA-256"));
    std::fs::remove_file(&pck).unwrap();
    let mut missing = open(&files).unwrap();
    assert!(icrf(&mut missing, "ELEMENTS").unwrap_err().contains("provisioned PCK unavailable"));
    assert!(icrf(&mut missing, "ISS (ZARYA)").is_ok());
    std::fs::write(&pck, PCK_BYTES).unwrap();
    assert_eq!(icrf(&mut missing, "ELEMENTS").unwrap(), reference);
    missing.require_scenario_mut().unwrap().gm_bindings[0].gm_bits = format!("{:016x}", 1.0_f64.to_bits());
    assert!(icrf(&mut missing, "ELEMENTS").unwrap_err().contains("detached"));
    session.execute("scenario.new", &json!({"name":"clean"})).unwrap();
    assert!(session.project_files.gm.is_empty());
    drop(guard);
    let records = sink.0.lock().unwrap();
    for name in ["engine::ProjectSources::open", "engine::read_gm_pck", "engine::GmValidationTask::validate"] {
        let calls: Vec<_> = records.iter().filter(|v| v["function"] == name).collect();
        for failed in [false, true] {
            assert!(calls.iter().any(|v| (v["error_class"].is_string() || v["error"] == true) == failed), "{name} failure={failed}");
        }
        assert!(calls.iter().all(|v| !v.to_string().contains("earth-gm.tpc")));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn portable_references_never_resolve_pck_from_the_working_directory() {
    let (mut engine, dir, _) = engine_with_elements("portable");
    let binding = engine.require_scenario_mut().unwrap().gm_bindings.first_mut().unwrap();
    binding.path = format!("unbound-gm-{}", binding.sha256);
    assert!(icrf(&mut engine, "ELEMENTS").unwrap_err().contains("detached"));
    engine.enable_published_gm();
    engine.publish_gm_validation(Arc::new(engine.prepare_gm_validation().unwrap().validate()));
    assert!(icrf(&mut engine, "ELEMENTS").unwrap_err().contains("detached"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn elliptic_classical_source_includes_epoch_conversion() {
    let (mut engine, dir, _) = engine_with_elements("elliptic-routing");
    let reply = engine.execute("object.state", &json!({"name":"ELEMENTS","frame":"icrf","minutes":0.})).unwrap();
    let kernel = &reply["stateContext"]["sources"][0]["ellipticKernel"];
    assert_eq!(kernel["scope"], "classicalState");
    let rows = kernel["formulas"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().any(|row| row["id"] == "orbit.twobody.mean" && row["inputsSha256"].is_string()));
    std::fs::remove_dir_all(dir).unwrap();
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
    let pending_revision = engine.scene_revision();
    engine.publish_gm_validation(Arc::new(engine.prepare_gm_validation().unwrap().validate()));
    assert_ne!(engine.scene_revision(), pending_revision);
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
    let verified_revision = engine.scene_revision();
    let cached = engine.mission_state("ELEMENTS", Frame::Icrf, 0.0).unwrap();
    engine.clear_published_gm();
    assert_ne!(engine.scene_revision(), verified_revision);
    assert!(
        stkcraft_scenario::resolve_for_body(
            engine.require_scenario().unwrap(),
            &|_, _, _| Ok(cached.clone()),
            "ELEMENTS",
            Frame::Icrf,
            0.0,
            BodyId::Earth
        )
        .is_err()
    );
    assert!(icrf(&mut engine, "ELEMENTS").unwrap_err().contains(PENDING));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn analysis_rekeys_only_current_gm_and_invalidates_an_equal_id_set_from_another_session() {
    let (mut engine, dir, pck) = engine_with_elements("analysis");
    let params = json!({"kind":"orbit", "target":"ELEMENTS", "fromMinutes":0.0, "toMinutes":1.0, "format":"csv"});
    let expected = orbit_report(&mut engine).unwrap();
    engine.enable_published_gm();
    let pending = engine.prepare_analysis("report.generate", params.clone()).unwrap();
    assert!(pending.run().publish(&engine).unwrap_err().to_string().contains(PENDING));
    let published = Arc::new(engine.prepare_gm_validation().unwrap().validate());
    engine.publish_gm_validation(published.clone());
    let mut another = Engine::new();
    another.scenario = engine.scenario.clone();
    let stale = Arc::new(another.prepare_gm_validation().unwrap().validate());
    std::fs::remove_file(pck).unwrap();
    let job = engine.prepare_analysis("report.generate", params.clone()).unwrap();
    assert_eq!(job.run().publish(&engine).unwrap(), expected);
    let done = engine.prepare_analysis("report.generate", params.clone()).unwrap().run();
    engine.publish_gm_validation(stale);
    assert!(matches!(done.publish(&engine), Err(EngineError::StaleAnalysis)));
    let job = engine.prepare_analysis("report.generate", params).unwrap();
    assert!(job.run().publish(&engine).unwrap_err().to_string().contains(PENDING));
    engine.publish_gm_validation(published);
    assert_eq!(orbit_report(&mut engine).unwrap(), expected);
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn analysis_checks_cancellation_in_the_second_pass_over_host_sources() {
    let (engine, dir, pck) = engine_with_elements("host-interrupt");
    let params = json!({"kind":"orbit","target":"ELEMENTS","fromMinutes":0,"toMinutes":1});
    let mut job = engine.prepare_analysis("report.generate", params).unwrap();
    let rows = orbit_sample_minutes(&report_request(&engine, &json!({"kind":"orbit","target":"ELEMENTS","fromMinutes":0,"toMinutes":1})).unwrap())
        .unwrap()
        .len();
    // Both preflight states now supply the first and last rows. Cancel at
    // the first host-source lookup after all distinct states were resolved.
    job.set_cancel_probe(move |calls| calls == rows);
    assert!(matches!(job.run().publish(&engine), Err(EngineError::AnalysisCancelled)));
    std::fs::remove_file(pck).unwrap();
    std::fs::remove_dir(dir).unwrap();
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
    let generated: Vec<&Value> = records.iter().filter(|record| record["function"] == "report::orbit::sample").collect();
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
