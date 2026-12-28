//! Public, GUI-free client checks. The default cases validate control flow.
//! Only the explicit OEM replay below is evidence for ephemeris components.
#![cfg(not(target_arch = "wasm32"))]
use serde_json::{Value, json};
use std::time::Duration;
use stkcraft_engine::{Engine, EngineError, compute::*};

fn request(client: &LocalClient<'_>, request_id: u64, method: &str, params: Value) -> Request {
    Request { protocol_version: PROTOCOL_VERSION, request_id, expected: client.snapshot(), method: method.into(), params }
}

fn start(client: &mut LocalClient<'_>, id: u64, method: &str, params: Value) -> Result<TaskKey, EngineError> {
    let request = request(client, id, method, params);
    match client.submit(request)? {
        Submission::Accepted(key) => Ok(key),
        Submission::Complete(_) => Err(EngineError::AnalysisWorker),
    }
}

fn finish(client: &mut LocalClient<'_>, key: &mut TaskKey) -> Result<Update, EngineError> {
    for _ in 0..6000 {
        let update = client.poll(key)?;
        if !matches!(update.progress.phase, Phase::Running | Phase::CancelRequested) {
            return Ok(update);
        }
        assert!(update.result.is_none());
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(EngineError::AnalysisWorker)
}

#[test]
fn local_client_guards_protocol_permissions_revision_and_replay() {
    let mut engine = Engine::new();
    let mut client = LocalClient::new(&mut engine, Access::Trusted).unwrap();
    let initial = client.snapshot();
    assert!(!initial.has_scenario);
    let mut new = request(&client, 1, "scenario.new", json!({}));
    new.protocol_version += 1;
    assert!(client.submit(new.clone()).is_err());
    new.protocol_version = PROTOCOL_VERSION;
    let mut unknown = serde_json::to_value(&new).unwrap();
    unknown["extra"] = json!(true);
    assert!(serde_json::from_value::<Request>(unknown).is_err());
    let encoded = serde_json::to_vec(&new).unwrap();
    let Submission::Complete(done) = client.submit(serde_json::from_slice(&encoded).unwrap()).unwrap() else { panic!() };
    assert_eq!(done.request_id, 1);
    assert_eq!(done.snapshot, client.snapshot());
    assert!(done.snapshot.has_scenario);
    assert_eq!(done.snapshot.revision, 1);
    assert!(client.submit(request(&client, 1, "scenario.new", json!({}))).is_err());
    new.request_id = 2;
    assert!(matches!(client.submit(new), Err(EngineError::StaleAnalysis)));
    let mut bad = request(&client, 2, "scenario.set", json!({"startMinutes":10,"stopMinutes":20}));
    bad.expected.kernel_set_sha256.clear();
    assert!(matches!(client.submit(bad), Err(EngineError::StaleAnalysis)));
    assert_eq!(client.snapshot(), done.snapshot);
    let prior = request(&client, 3, "scenario.set", json!({"startMinutes":10,"stopMinutes":20}));
    client.execute("time.set", json!({"minutes":1.0})).unwrap();
    assert_eq!(done.snapshot.scenario_revision, client.snapshot().scenario_revision);
    assert!(matches!(client.submit(prior), Err(EngineError::StaleAnalysis)));
    let mut other = Engine::new();
    let mut read = LocalClient::new(&mut other, Access::ReadOnly).unwrap();
    assert_ne!(read.snapshot().session_id, initial.session_id);
    assert!(read.capabilities().commands.iter().all(|c| c.effect == "read_only"));
    assert!(read.execute("scenario.new", json!({})).is_err());
    assert!(read.execute("report.generate", json!({"kind":"object"})).is_err());
    let mut invalid = request(&read, 1, "kernel.list", json!({"summary":true}));
    invalid.expected = initial;
    assert!(matches!(read.submit(invalid), Err(EngineError::StaleAnalysis)));
    assert_eq!(read.execute("kernel.list", json!({"summary":true})).unwrap()["loadedKernelSetSha256"], read.snapshot().kernel_set_sha256);
}

#[test]
fn local_client_bounds_payload_and_traces_only_metadata() {
    use std::sync::{Arc, Mutex};
    #[derive(Default)]
    struct Sink(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Sink {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let mut engine = Engine::new();
    let sink = Arc::new(Sink::default());
    let _guard = stkcraft_trace::install(sink.clone());
    let mut client = LocalClient::new(&mut engine, Access::Trusted).unwrap();
    assert!(!client.capabilities().commands.is_empty());
    let name = "must-not-enter-diagnostics";
    client.execute("scenario.new", json!({"name":name})).unwrap();
    assert!(client.execute(name, Value::Null).is_err());
    let mut deep = Value::Null;
    for _ in 0..MAX_DEPTH {
        deep = Value::Array(vec![deep]);
    }
    for params in [deep, Value::Array(vec![Value::Null; MAX_NODES]), Value::String("x".repeat(MAX_REQUEST_BYTES))] {
        assert!(matches!(client.execute("timeline.compute",params),Err(EngineError::InvalidParams(s)) if s.contains("parameter")));
    }
    let mut key = start(&mut client, 10, "report.preview", json!({"kind":"object"})).unwrap();
    assert_eq!(client.cancel(&mut key).unwrap().phase, Phase::CancelRequested);
    assert_eq!(finish(&mut client, &mut key).unwrap().progress.phase, Phase::Cancelled);
    assert!(client.cancel(&mut key).is_err());
    assert!(client.poll(&mut key).is_err());
    let records = sink.0.lock().unwrap();
    for f in ["new", "capabilities", "snapshot", "execute", "dispatch", "submit", "active_for", "cancel", "poll"] {
        assert!(records.iter().any(|r| r["function"] == format!("engine::LocalClient::{f}")), "{f}");
    }
    for f in ["engine::compute::check_payload", "engine::LocalClient::cancel", "engine::LocalClient::poll", "engine::LocalClient::execute"] {
        for error in [false, true] {
            assert!(records.iter().any(|r| r["function"] == f && r["error"].is_string() == error), "{f} {error}");
        }
    }
    assert!(!serde_json::to_string(&*records).unwrap().contains(name));
}

#[test]
fn local_client_tasks_bind_owner_with_cancel_stale_and_single_consumption() {
    let mut first = Engine::new();
    let mut second = Engine::new();
    let mut client = LocalClient::new(&mut first, Access::Trusted).unwrap();
    let mut foreign = LocalClient::new(&mut second, Access::Trusted).unwrap();
    for c in [&mut client, &mut foreign] {
        c.execute("scenario.new", json!({})).unwrap();
    }
    let preview = json!({"kind":"object"});
    let mut one = start(&mut client, 2, "report.preview", preview.clone()).unwrap();
    let mut two = start(&mut foreign, 2, "report.preview", preview.clone()).unwrap();
    assert!(foreign.poll(&mut one).is_err());
    assert!(foreign.cancel(&mut one).is_err());
    assert!(matches!(client.execute("report.preview", preview.clone()), Err(EngineError::AnalysisBusy)));
    let captured = client.snapshot();
    client.execute("scenario.set", json!({"startMinutes":233,"stopMinutes":251})).unwrap();
    let stale = finish(&mut client, &mut one).unwrap();
    assert_eq!(stale.progress.snapshot, captured);
    assert_eq!(stale.progress.phase, Phase::Stale);
    assert!(stale.result.is_none());
    let cancelled = foreign.cancel(&mut two).unwrap();
    assert_eq!(cancelled.phase, Phase::CancelRequested);
    assert_eq!(foreign.cancel(&mut two).unwrap().phase, Phase::CancelRequested);
    assert_eq!(finish(&mut foreign, &mut two).unwrap().progress.phase, Phase::Cancelled);
    let mut bad = start(&mut client, 5, "propagate.track", json!({})).unwrap();
    let failed = finish(&mut client, &mut bad).unwrap();
    assert_eq!(failed.progress.phase, Phase::Failed);
    assert!(failed.progress.error_class.is_some() && failed.result.is_none());
    client.execute("object.create.facility", json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let mut good = start(&mut client, 7, "report.preview", preview.clone()).unwrap();
    let before = client.snapshot();
    client.execute("time.set", json!({"minutes":234})).unwrap();
    let complete = finish(&mut client, &mut good).unwrap();
    assert_eq!(complete.progress.phase, Phase::Completed);
    assert_eq!(complete.progress.snapshot, before);
    assert_eq!(complete.result.unwrap(), client.execute("report.preview", preview).unwrap());
    assert!(client.poll(&mut good).is_err());
}

#[test]
#[ignore = "requires matching NASA/JSC OEM XML and KVN originals"]
fn local_client_replays_nasa_iss_source_nodes() {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    use stkcraft_formats::ccsds::{MAX_MESSAGE_BYTES, parse_oem};
    use stkcraft_formats::oem::oem_ephemeris;
    let mut kvn = String::new();
    std::fs::File::open(std::env::var_os("STKCRAFT_ISS_OEM_KVN").unwrap())
        .unwrap()
        .take(MAX_MESSAGE_BYTES as u64 + 1)
        .read_to_string(&mut kvn)
        .unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(kvn.as_bytes())), "ffc7214b2db8a0b8560c06094478f857a6eed5d98293e9993070e0b84c17c183");
    let native = parse_oem(&kvn).unwrap();
    assert_eq!(native.segments[0].ref_frame, "EME2000");
    let reference = oem_ephemeris(&native).unwrap();
    let xml = std::env::var("STKCRAFT_ISS_OEM_XML").unwrap();
    let hash = "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad";
    let mut engine = Engine::new();
    let mut c = LocalClient::new(&mut engine, Access::Trusted).unwrap();
    c.execute("scenario.new", json!({})).unwrap();
    c.execute("scenario.set", json!({"epoch":"2026-12-18T12:00:00Z","startMinutes":0,"stopMinutes":240})).unwrap();
    c.execute("object.import.oem", json!({"path":xml,"sha256":hash,"name":"Nodes"})).unwrap();
    assert!(
        matches!(c.execute("propagate.track",json!({"name":"Nodes","frame":"j2000","sampleSeconds":240})), Err(EngineError::InvalidParams(s)) if s.contains("missing_interpolation"))
    );
    // A continuous grid requires a policy. Check every sample's actual support below.
    c.execute("object.import.oem", json!({"path":xml,"sha256":hash,"name":"ISS","missingInterpolation":{"method":"HERMITE","degree":3}})).unwrap();
    let frozen = c.snapshot();
    let mut key = start(&mut c, 6, "propagate.track", json!({"name":"ISS","frame":"j2000","sampleSeconds":240})).unwrap();
    assert_eq!(c.execute("scenario.info", Value::Null).unwrap()["objectCount"], 2);
    let result = finish(&mut c, &mut key).unwrap();
    assert_eq!(result.progress.phase, Phase::Completed, "{:?}", result.progress);
    assert_eq!(result.progress.snapshot, frozen);
    let value = result.result.unwrap();
    assert!(value["stateContext"].to_string().contains(hash));
    assert_eq!(value["stateContext"]["frame"], "j2000");
    let icrf = c.execute("propagate.track", json!({"name":"ISS","frame":"icrf","sampleSeconds":240})).unwrap();
    assert_eq!(icrf["stateContext"]["frame"], "icrf");
    let points = value["points"].as_array().unwrap();
    assert_eq!(points.len(), 61);
    let mut max = [0_f64; 2];
    for (i, row) in points.iter().enumerate() {
        assert_eq!(row["oemSample"]["windowSize"], 1);
        let t = reference.segments[0].epochs[i];
        assert_eq!(row["epochTai"], json!(t));
        // state_at returns transformed ICRF values. Only the original KVN
        // states are EME2000 coordinates for the J2000 output comparison.
        let transformed = reference.state_at(t).unwrap();
        let node = &native.segments[0].states[i];
        for (k, (name, want, normalized)) in
            [("positionKm", node.position, transformed.position_km), ("velocityKmS", node.velocity, transformed.velocity_kms)].into_iter().enumerate()
        {
            for (j, target) in want.iter().enumerate() {
                let inertial = (icrf["points"][i][name][j].as_f64().unwrap() - normalized[j]).abs();
                assert!(inertial <= if k == 0 { 1e-8 } else { 1e-11 });
                let d = (row[name][j].as_f64().unwrap() - target).abs();
                assert!(d.is_finite());
                max[k] = max[k].max(d);
            }
        }
    }
    println!("NASA ISS nodes={} max_position_km={:e} max_velocity_km_s={:e} calls={}", points.len(), max[0], max[1], result.progress.state_calls);
    // EME2000 -> ICRF -> J2000 round-trip regression bounds, not accuracy.
    assert!(max[0] <= 1e-8 && max[1] <= 1e-11);
}

#[test]
fn local_client_and_direct_engine_share_the_analysis_slot() {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({})).unwrap();
    e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let args = json!({"name":"YARL","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37});
    let pending = e.start_analysis("propagate.track", args.clone()).unwrap();
    assert!(e.execute("scenario.info", &Value::Null).is_ok());
    assert!(matches!(e.execute("propagate.track", &args), Err(EngineError::AnalysisBusy)));
    let mut c = LocalClient::new(&mut e, Access::Trusted).unwrap();
    assert!(matches!(c.execute("propagate.track", args), Err(EngineError::AnalysisBusy)));
    drop(pending);
}

#[test]
fn local_client_report_publishes_once_and_never_after_cancel_or_stale_inputs() {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({})).unwrap();
    e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let mut c = LocalClient::new(&mut e, Access::Trusted).unwrap();
    let dir = std::env::temp_dir().join(format!("stkcraft-local-publish-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("inventory.csv");
    let settings = json!({"kind":"object","format":"csv","path":path});
    let frozen = c.snapshot();
    let mut cancelled = start(&mut c, 1, "report.generate", settings.clone()).unwrap();
    assert_eq!(c.cancel(&mut cancelled).unwrap().phase, Phase::CancelRequested);
    assert_eq!(finish(&mut c, &mut cancelled).unwrap().progress.phase, Phase::Cancelled);
    assert_eq!(c.snapshot(), frozen);
    assert!(!path.exists());
    let mut stale = start(&mut c, 2, "report.generate", settings.clone()).unwrap();
    c.execute("scenario.new", json!({})).unwrap();
    assert_eq!(finish(&mut c, &mut stale).unwrap().progress.phase, Phase::Stale);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    c.execute("object.create.facility", json!({"name":"GRZL","body":"earth","lat":47.0671,"lon":15.4933,"height":0.5394})).unwrap();
    let before = c.snapshot();
    let mut valid = start(&mut c, 5, "report.generate", settings).unwrap();
    assert!(!path.exists());
    let done = finish(&mut c, &mut valid).unwrap();
    assert_eq!(done.progress.phase, Phase::Completed);
    assert_eq!(done.progress.snapshot, before);
    assert_eq!(c.snapshot().revision, before.revision + 1);
    assert!(c.poll(&mut valid).is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("GRZL") && !text.contains("YARL"));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
