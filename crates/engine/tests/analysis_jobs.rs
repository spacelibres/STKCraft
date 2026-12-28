//! Scheduling and publication invariants. No fixture is an accuracy reference.
use serde_json::{Value, json};
use stkcraft_engine::{Engine, EngineError, PendingAnalysis};

fn setup() -> Engine {
    let mut engine = Engine::new();
    assert!(engine.execute("scenario.demo", &Value::Null).is_ok());
    engine
}

fn access() -> Value {
    json!({"from":"Goldstone","to":"ISS (ZARYA)","startMinutes":0,"stopMinutes":30})
}

fn finish(job: &mut PendingAnalysis, engine: &Engine) -> Result<Value, EngineError> {
    for _ in 0..15_000 {
        if let Some(out) = job.try_finish(engine) {
            return out;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Err(EngineError::AnalysisWorker)
}

#[test]
fn only_registered_analyses_run_and_keep_validation_and_results() {
    let mut engine = setup();
    let original = engine.scene_revision();
    assert!(engine.prepare_analysis("scenario.new", json!({})).is_err());
    for (id, params) in
        [("access.compute", access()), ("report.generate", json!({"kind":"orbit","target":"ISS (ZARYA)","fromMinutes":0,"toMinutes":10}))]
    {
        let expected = engine.execute(id, &params).unwrap();
        let mut job = engine.start_analysis(id, params).unwrap();
        assert!(job.is_current(&engine));
        assert!(matches!(engine.prepare_analysis(id, Value::Null), Err(EngineError::AnalysisBusy)));
        assert_eq!(finish(&mut job, &engine).unwrap(), expected);
        assert!(job.state_calls() > 0);
        let bad = json!({"unknown":true});
        let error = engine.execute(id, &bad).unwrap_err();
        assert_eq!(engine.prepare_analysis(id, bad).unwrap().run().publish(&engine).unwrap_err().to_string(), error.to_string());
    }
    assert_eq!(engine.scene_revision(), original);
}

#[test]
fn no_publication_after_cancel_replacement_undo_or_swapping_sessions() {
    let mut engine = setup();
    let mut job = engine.start_analysis("access.compute", access()).unwrap();
    job.cancel();
    assert!(matches!(finish(&mut job, &engine), Err(EngineError::AnalysisCancelled)));
    let job = engine.prepare_analysis("access.compute", access()).unwrap();
    engine.execute("object.create.facility", &json!({"name":"Extra","lat":0.0,"lon":0.0,"height":0.0,"body":"earth"})).unwrap();
    engine.execute("edit.undo", &Value::Null).unwrap();
    assert!(matches!(job.run().publish(&engine), Err(EngineError::StaleAnalysis)));
    let mut job = engine.start_analysis("access.compute", access()).unwrap();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    assert!(!job.is_current(&engine));
    assert!(matches!(finish(&mut job, &engine), Err(EngineError::StaleAnalysis)));
    let empty = Engine::new();
    let job = empty.prepare_analysis("access.compute", access()).unwrap();
    assert!(matches!(job.run().publish(&Engine::new()), Err(EngineError::StaleAnalysis)));
    let job = empty.prepare_analysis("access.compute", access()).unwrap();
    assert!(matches!(job.run().publish(&empty), Err(EngineError::NoScenario)));
}

#[test]
fn embedding_edits_outside_the_command_registry_also_invalidate_completed_results() {
    let mut engine = setup();
    for edit in 0..5 {
        let revision = engine.scene_revision();
        let completed = engine.prepare_analysis("access.compute", access()).unwrap().run();
        let scene = engine.scenario.as_mut().unwrap();
        match edit {
            0 => scene.facilities.first_mut().unwrap().lat_deg += 0.05,
            1 => scene.access.step_seconds += 1.0,
            2 => scene.access.tolerance_seconds *= 0.5,
            3 => scene.stop = scene.time_at(1440.0).unwrap(),
            _ => scene.satellites.first_mut().unwrap().name = "Replaced".into(),
        }
        // Timing now invalidates the displayed timeline immediately. Direct
        // object edits still exercise the full comparison at publication.
        if (1..=3).contains(&edit) {
            assert_ne!(engine.scene_revision(), revision);
        } else {
            assert_eq!(engine.scene_revision(), revision);
        }
        assert!(matches!(completed.publish(&engine), Err(EngineError::StaleAnalysis)));
    }
}

#[test]
fn intervening_save_cannot_be_overwritten_even_at_an_unchanged_scene_revision() {
    let mut engine = setup();
    let dir = std::env::temp_dir().join(format!("stkcraft-interleave-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("result.stkcraft");
    let params = json!({"kind":"orbit","target":"ISS (ZARYA)","fromMinutes":0,"toMinutes":5,"format":"csv","path":path});
    let revision = engine.scene_revision();
    for existing in [false, true] {
        if existing {
            std::fs::write(&path, b"old").unwrap();
        }
        let completed = engine.prepare_analysis("report.generate", params.clone()).unwrap().run();
        engine.execute("scenario.save", &json!({"path":path})).unwrap();
        let saved = std::fs::read(&path).unwrap();
        assert_eq!(engine.scene_revision(), revision);
        assert!(matches!(completed.publish(&engine), Err(EngineError::StaleAnalysis)));
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let pending = engine.prepare_analysis("report.generate", params.clone()).unwrap();
        std::fs::write(&path, b"new file while waiting").unwrap();
        assert!(matches!(pending.run().publish(&engine), Err(EngineError::StaleAnalysis)));
        assert_eq!(std::fs::read(&path).unwrap(), b"new file while waiting");
        std::fs::remove_file(&path).unwrap();
    }
    let done = engine.prepare_analysis("report.generate", params.clone()).unwrap().run();
    done.publish(&engine).unwrap();
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    let missing = engine.prepare_analysis("report.generate", params).unwrap().run();
    assert!(missing.publish(&engine).is_err());
}

#[test]
fn staged_reports_and_charts_preserve_user_file_on_stale_and_publish_once() {
    let mut engine = setup();
    let dir = std::env::temp_dir().join(format!("stkcraft-analysis-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("out");
    for (id, format) in [("report.generate", "csv"), ("report.chart", "svg"), ("report.chart", "png")] {
        let params = json!({"kind":"orbit","target":"ISS (ZARYA)","fromMinutes":0,"toMinutes":10,"format":format,"path":path});
        let expected = engine.execute(id, &params).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, b"original").unwrap();
        let done = engine.prepare_analysis(id, params.clone()).unwrap().run();
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        engine.execute("scenario.demo", &Value::Null).unwrap();
        assert!(matches!(done.publish(&engine), Err(EngineError::StaleAnalysis)));
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        let mut cancelled = engine.start_analysis(id, params.clone()).unwrap();
        cancelled.cancel();
        assert!(matches!(finish(&mut cancelled, &engine), Err(EngineError::AnalysisCancelled)));
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        let done = engine.prepare_analysis(id, params).unwrap().run();
        assert_eq!(done.publish(&engine).unwrap(), expected);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
