//! State, subpoint, access and report replies name the EOP policy behind their Earth-rotation
//! results, so the zero-EOP default is never silent.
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

const PIN: &str = "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961";

fn startup_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!("stkcraft-startup-{}-{:?}", std::process::id(), std::thread::current().id()));
    std::fs::create_dir(&path).unwrap();
    path
}

#[test]
fn native_project_load_is_atomic_and_rejects_unbound_or_wrong_daily_input() {
    let dir = startup_dir();
    let project = dir.join("private-project-name.stkcraft");
    let wrong = dir.join("private-eop-name.all");
    std::fs::write(&wrong, b"not a daily table").unwrap();
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"original"})).unwrap();
    engine.execute("eop.set", &json!({"ut1MinusUtcS":0.1})).unwrap();
    let rev = engine.scene_revision();
    let history = engine.undo_len();
    assert!(history > 0);
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let err = engine.open_native_project(&project, None).unwrap_err();
    assert!(matches!(err, NativeProjectError::Project(_)));
    assert!(!err.to_string().contains("private-"));
    let mut doc: Value = serde_json::from_slice(&Scenario::empty("incoming").to_json_bytes().unwrap()).unwrap();
    std::fs::write(&project, serde_json::to_vec(&doc).unwrap()).unwrap();
    assert_eq!(engine.open_native_project(&project, Some(&wrong)), Err(NativeProjectError::MissingDaily));
    doc["finals2000a"] = json!({"sha256":PIN,"allowPredicted":true});
    std::fs::write(&project, serde_json::to_vec(&doc).unwrap()).unwrap();
    assert!(matches!(engine.open_native_project(&project, Some(&wrong)), Err(NativeProjectError::Daily(_))));
    assert_eq!(engine.scene_revision(), rev);
    assert_eq!(engine.undo_len(), history);
    assert_eq!(engine.require_scenario().unwrap().name, "original");
    assert!(engine.check_source_output(&wrong).is_ok());
    let info = engine.open_native_project(&project, None).unwrap();
    assert_eq!(info["name"], "incoming");
    assert!(!engine.can_undo());
    let (policy, table) = engine.require_scenario().unwrap().daily_eop().unwrap();
    assert!(table.is_none() && policy.allow_predicted);
    drop(guard);
    let records = sink.0.lock().unwrap();
    for (name, outcome) in [("open_native_project", true), ("open_native_project", false), ("restore_project_eop", false)] {
        let event = records
            .iter()
            .find(|v| {
                v["function"] == format!("engine::Engine::{name}")
                    && v["output"][if name == "open_native_project" { "opened" } else { "bound" }] == outcome
            })
            .unwrap();
        assert!(!event.to_string().contains("private-"));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A daily data"]
fn native_project_restoration_has_one_revision_and_protects_changed_files() {
    let dir = startup_dir();
    let project = dir.join("pinned.stkcraft");
    let daily = dir.join("private-daily.all");
    std::fs::copy(std::env::var_os("STKCRAFT_IERS_A").unwrap(), &daily).unwrap();
    let mut doc: Value = serde_json::from_slice(&Scenario::empty("pinned").to_json_bytes().unwrap()).unwrap();
    doc["finals2000a"] = json!({"sha256":PIN,"allowPredicted":true});
    std::fs::write(&project, serde_json::to_vec(&doc).unwrap()).unwrap();
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &json!({})).unwrap();
    let revision = engine.scenario_revision;
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let info = engine.open_native_project(&project, Some(&daily)).unwrap();
    drop(guard);
    assert_eq!(engine.scenario_revision, revision + 1);
    assert_eq!(info, engine.execute("scenario.info", &json!({})).unwrap());
    assert!(!engine.can_undo() && !engine.can_redo());
    let (policy, table) = engine.require_scenario().unwrap().daily_eop().unwrap();
    assert!(policy.allow_predicted && table.is_some());
    let trace = sink.0.lock().unwrap();
    assert!(trace.iter().any(|v| v["function"] == "engine::Engine::restore_project_eop"
        && v["input"]["sha256"] == PIN
        && v["output"]["bound"] == true
        && !v.to_string().contains("private-daily")));
    let identity = engine.scene_revision();
    std::fs::write(&daily, b"changed after startup").unwrap();
    assert!(engine.open_native_project(&project, Some(&daily)).is_err());
    assert_eq!(engine.scene_revision(), identity);
    assert!(engine.check_source_output(&daily).is_err());
    engine.execute("scenario.new", &json!({})).unwrap();
    assert!(engine.check_source_output(&daily).is_ok());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_rotation_policy_cannot_silently_select_the_default() {
    let original = Scenario::empty("Earth");
    let mut file: Value = serde_json::from_slice(&original.to_json_bytes().unwrap()).unwrap();
    assert!(file.get("earthRotation").is_none());
    file["earthRotation"] = json!(stkcraft_frames::CIO_MODEL);
    assert!(Scenario::from_json_bytes(&serde_json::to_vec(&file).unwrap()).is_err());
    file["finals2000a"] = json!({"sha256":PIN,"allowPredicted":false});
    let scene = Scenario::from_json_bytes(&serde_json::to_vec(&file).unwrap()).unwrap();
    assert_eq!(scene.earth_rotation().model(), stkcraft_frames::CIO_MODEL);
    assert!(scene.orientation_at(scene.epoch).is_err());
    for bad in [Value::Null, json!(""), json!("unsupported"), json!(true), json!({})] {
        file["earthRotation"] = bad;
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&file).unwrap()).is_err());
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
#[ignore = "requires STKCRAFT_ISS_PROJECT, STKCRAFT_IERS_A and STKCRAFT_CIO_DIR"]
fn cio_reopen_requires_matching_inputs_and_protects_originals() {
    let path = std::env::var("STKCRAFT_IERS_A").unwrap();
    let dir = std::path::PathBuf::from(std::env::var_os("STKCRAFT_CIO_DIR").unwrap());
    let project = std::env::var("STKCRAFT_ISS_PROJECT").unwrap();
    let mut e = Engine::new();
    e.execute("scenario.load", &json!({"path":project})).unwrap();
    let args = json!({"sha256":PIN,"path":path});
    e.execute("eop.load", &args).unwrap();
    let old = e.require_scenario().unwrap().clone();
    let old_rev = e.scene_revision();
    let select = json!({"sha256":PIN,"path":path,"rotationModel":stkcraft_frames::CIO_MODEL,"replace":true});
    assert!(e.execute("eop.load", &select).is_err());
    assert_eq!(old_rev, e.scene_revision());
    e.bind_cio_directory(&dir).unwrap();
    e.execute("eop.load", &select).unwrap();
    assert!(!old.same_analysis_inputs(e.require_scenario().unwrap()));
    let ep = json!({"minutes":0,"rotation":"mission"});
    let active = e.execute("eop.at", &ep).unwrap();
    assert_eq!(active["earthFixed"]["mission"]["model"], stkcraft_frames::CIO_MODEL);
    assert!(active["earthFixed"].get("comparison").is_none());
    let key = e.scene_revision().unwrap().eop_sha256();
    let bytes = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(file["earthRotation"], stkcraft_frames::CIO_MODEL);
    assert_eq!(file["finals2000a"], json!({"sha256":PIN,"allowPredicted":true}));
    assert!(!String::from_utf8_lossy(&bytes).contains("tab5.2"));
    let temp = startup_dir();
    let saved = temp.join("cio.stkcraft");
    std::fs::write(&saved, &bytes).unwrap();
    let mut startup = Engine::new();
    assert!(startup.open_native_project(&saved, Some(Path::new(&path))).is_err());
    assert!(startup.scenario.is_none());
    startup.bind_cio_directory(&dir).unwrap();
    startup.open_native_project(&saved, Some(Path::new(&path))).unwrap();
    assert_eq!(startup.execute("eop.at", &ep).unwrap(), active);
    assert!(!startup.can_undo());
    std::fs::remove_dir_all(temp).unwrap();
    let mut fresh = Engine::new();
    fresh.scenario = Some(Scenario::from_json_bytes(&bytes).unwrap());
    assert!(fresh.execute("eop.at", &ep).is_err());
    assert!(fresh.execute("eop.load", &args).is_err());
    assert_ne!(key, fresh.scene_revision().unwrap().eop_sha256());
    fresh.bind_cio_directory(&dir).unwrap();
    assert!(fresh.execute("eop.at", &ep).is_err());
    fresh.execute("eop.load", &args).unwrap();
    assert_eq!(key, fresh.scene_revision().unwrap().eop_sha256());
    assert_eq!(fresh.execute("eop.at", &ep).unwrap(), active);
    for (name, _) in stkcraft_frames::CIO_TABLES {
        assert!(fresh.check_source_output(&dir.join(name)).is_err());
    }
    let mut reset = select.clone();
    reset["rotationModel"] = json!(stkcraft_frames::EQUINOX_MODEL);
    fresh.execute("eop.load", &reset).unwrap();
    assert_eq!(fresh.scene_revision().unwrap().eop_sha256(), old_rev.unwrap().eop_sha256());
    assert!(old.same_analysis_inputs(fresh.require_scenario().unwrap()));
}

#[test]
fn earth_attitude_is_explicit_read_only_and_never_invents_a_reference() {
    let mut e = Engine::new();
    let compare = json!({"epoch":"2007-04-05T12:00:00Z","rotation":"compare"});
    assert!(e.execute("eop.at", &compare).is_err());
    e.execute("scenario.new", &json!({"name":"Earth"})).unwrap();
    let rev = e.scene_revision();
    let legacy = e.execute("eop.at", &json!({})).unwrap();
    assert!(legacy.get("earthFixed").is_none());
    for wrong in [json!(""), json!("cie"), json!(true), Value::Null, json!("compare")] {
        assert!(e.execute("eop.at", &json!({"rotation":wrong})).is_err());
    }
    for utc in ["2016-12-31T23:59:60.5Z", "2027-05-19T23:59:59Z", "2027-05-20T00:00:00Z", "2028-01-01T00:00:00Z"] {
        let record = e.execute("eop.at", &json!({"epoch":utc,"rotation":"mission"})).unwrap();
        let earth = &record["earthFixed"];
        assert_eq!(earth["mission"]["icrfToFixed"].as_array().unwrap().len(), 3);
        assert!(earth.get("comparison").is_none());
        assert_eq!(record["eopSource"], "zero_default");
    }
    assert_eq!(e.scene_revision(), rev);
}

#[test]
fn daily_eop_rejects_conflicts_bad_commands_and_unbound_state() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &json!({})).unwrap();
    let rev = engine.scene_revision();
    for args in [json!({}), json!({"sha256":PIN,"path":""}), json!({"sha256":"bad","path":"."}), json!({"sha256":PIN,"path":"."})] {
        assert!(engine.execute("eop.load", &args).is_err());
        assert_eq!(rev, engine.scene_revision());
    }
    assert_eq!(engine.execute("eop.at", &json!({})).unwrap()["eopSource"], "zero_default");
    assert!(engine.execute("eop.at", &json!({"minutes":0.0,"epoch":"2016-12-31T23:59:60Z"})).is_err());
    assert!(engine.execute("eop.set", &json!({"yp":3})).is_err());
    let mut doc: Value = serde_json::from_slice(&engine.require_scenario().unwrap().to_json_bytes().unwrap()).unwrap();
    doc["finals2000a"] = json!({"sha256":PIN,"allowPredicted":false});
    let parse = |value: &Value| Scenario::from_json_bytes(&serde_json::to_vec(value).unwrap());
    let scene = parse(&doc).unwrap();
    assert!(scene.eop_at(scene.epoch).is_err());
    assert!(scene.object_state(SAT, Frame::Itrf, 0.).is_err());
    engine.scenario = Some(scene);
    assert!(engine.execute("eop.at", &json!({})).is_err());
    assert!(engine.execute("eop.set", &json!({"xp":0.})).is_err());
    assert!(engine.execute("eop.load", &json!({"sha256":PIN,"path":".","allowPredicted":true})).unwrap_err().to_string().contains("replace"));
    doc["eop"] = json!({"ut1MinusUtcS":0.0,"xpArcsec":0.0,"ypArcsec":0.0});
    assert!(parse(&doc).is_err());
    doc["eop"] = Value::Null;
    doc["finals2000a"]["sha256"] = json!("invalid");
    assert!(parse(&doc).is_err());
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn daily_eop_source_is_pinned_undoable_and_auditable() {
    let path = std::env::var("STKCRAFT_IERS_A").unwrap();
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &json!({})).unwrap();
    let mut args = json!({"path":path,"sha256":PIN});
    let before = engine.scene_revision();
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let bad = json!({"path":path,"sha256":"f".repeat(64)});
    assert!(engine.execute("eop.load", &bad).unwrap_err().to_string().contains("mismatch"));
    assert_eq!(before, engine.scene_revision());
    let bound = engine.execute("eop.load", &args).unwrap();
    assert_eq!(bound["eop"]["coverage"]["rows"], 20031);
    assert!(engine.check_source_output(Path::new(&path)).is_err());
    let leap = engine.execute("eop.at", &json!({"epoch":"2016-12-31T23:59:60.5Z"})).unwrap();
    assert_eq!(leap["quality"]["polarPredicted"], false);
    assert_eq!(leap["epochUtc"], "2016-12-31T23:59:60.500Z");
    assert!(engine.execute("eop.at", &json!({"minutes":0})).unwrap_err().to_string().contains("allowPredicted"));
    let args_state = json!({"name":SAT,"frame":"itrf","minutes":0});
    assert!(engine.execute("object.state", &args_state).is_err());
    let strict = engine.scene_revision().unwrap();
    let state = engine.require_scenario().unwrap().state_identity(SAT, 0.).unwrap();
    args["allowPredicted"] = json!(true);
    assert!(engine.execute("eop.load", &args).is_err());
    assert_eq!(Some(strict.clone()), engine.scene_revision());
    args["replace"] = json!(true);
    engine.execute("eop.load", &args).unwrap();
    assert_ne!(strict.eop_sha256(), engine.scene_revision().unwrap().eop_sha256());
    assert!(state.check(&engine.require_scenario().unwrap().state_identity(SAT, 0.).unwrap()).is_err());
    let v = engine.execute("object.state", &args_state).unwrap();
    assert_eq!(v["stateContext"]["dailyEop"]["sha256"], PIN);
    assert_eq!(v["stateContext"]["dailyEop"]["ut1Predicted"], true);
    assert!(engine.execute("eop.at", &json!({"epoch":"2027-11-05T00:00:00.000000001Z"})).is_err());
    let bytes = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("finals2000A.all"));
    let scene = Scenario::from_json_bytes(&bytes).unwrap();
    assert!(scene.eop_at(scene.epoch).is_err());
    assert!(!scene.same_analysis_inputs(engine.require_scenario().unwrap()));
    let mut snapshot = Engine::from_project_snapshot(scene, None, Some(Path::new(&path))).unwrap();
    assert_eq!(snapshot.execute("object.state", &args_state).unwrap(), v);
    assert!(!snapshot.can_undo());
    assert!(Engine::from_project_snapshot(snapshot.scenario.take().unwrap(), None, None).is_err());
    let sample = engine.execute("eop.at", &json!({"minutes":0})).unwrap();
    engine.execute("eop.set", &json!({"ut1":sample["ut1MinusUtcS"],"xp":sample["xpArcsec"],"yp":sample["ypArcsec"]})).unwrap();
    let constant = engine.execute("object.state", &args_state).unwrap();
    assert_eq!(position(&constant), position(&v));
    assert_ne!(constant["stateContext"]["eopSha256"], v["stateContext"]["eopSha256"]);
    engine.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(engine.execute("eop.at", &json!({"minutes":0})).unwrap(), sample);
    engine.execute("edit.undo", &json!({})).unwrap();
    assert!(engine.execute("eop.at", &json!({"minutes":0})).is_err());
    engine.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(engine.execute("eop.at", &json!({"minutes":0})).unwrap(), sample);
    drop(guard);
    let traces = sink.0.lock().unwrap();
    for name in [
        "engine::cmd_eop_load",
        "engine::cmd_eop_at",
        "frames::Finals2000A::parse",
        "frames::Finals2000A::sample",
        "scenario::Scenario::daily_sample",
    ] {
        assert!(traces.iter().any(|r| r["function"] == name), "{name}");
    }
    assert!(!serde_json::to_string(&*traces).unwrap().contains("finals2000A.all"));
}

// Approximate GODL and GRZL coordinates from the ILRS replay in P2b.
// No synthetic Earth-orientation rows are used, even in the missing-file case.
fn sites_at_bulletin_boundary() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"ILRS"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2026-10-29T00:00:00Z"})).unwrap();
    for (name, lat, lon, height) in [("GODL", 39.0206, -76.8277, 0.019184), ("GRZL", 47.0671, 15.4933, 0.5394)] {
        engine.execute("object.create.facility", &json!({"name":name,"body":"earth","lat":lat,"lon":lon,"height":height})).unwrap();
    }
    engine
}

#[test]
fn daily_eop_unbound_only_blocks_states_that_need_earth_rotation() {
    let mut engine = sites_at_bulletin_boundary();
    let mut doc: Value = serde_json::from_slice(&engine.require_scenario().unwrap().to_json_bytes().unwrap()).unwrap();
    doc["finals2000a"] = json!({"sha256":PIN,"allowPredicted":false});
    engine.scenario = Some(Scenario::from_json_bytes(&serde_json::to_vec(&doc).unwrap()).unwrap());
    let expected = stkcraft_frames::geodetic_to_ecef(39.0206_f64.to_radians(), (-76.8277_f64).to_radians(), 0.019184);
    for frame in ["ecef", "itrf", "bodyfixed"] {
        let state = engine.execute("object.state", &json!({"name":"GODL","frame":frame,"minutes":0})).unwrap();
        assert_eq!(state["x"], expected.x);
        assert_eq!(state["y"], expected.y);
        assert_eq!(state["z"], expected.z);
        for axis in ["vx", "vy", "vz"] {
            assert_eq!(state[axis], 0.0);
        }
        let daily = &state["stateContext"]["dailyEop"];
        assert_eq!(daily["used"], false);
        assert_eq!(daily["loaded"], false);
        assert!(daily.get("polarPredicted").is_none());
    }
    let pair = json!({"from":"GODL","to":"GRZL","startMinutes":0,"stopMinutes":1,"constraints":["los"]});
    let result = engine.execute("access.compute", &pair).unwrap();
    assert_eq!(result["stateContext"]["dailyEop"]["used"], false);
    assert_eq!(result["count"], 0);
    for frame in ["icrf", "teme", "j2000", "tod"] {
        let err = engine.execute("object.state", &json!({"name":"GODL","frame":frame,"minutes":0})).unwrap_err();
        assert!(err.to_string().contains("eop.load"), "{err}");
    }
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn daily_eop_velocity_flags_include_both_sides_of_the_last_observed_node() {
    let mut engine = sites_at_bulletin_boundary();
    let path = std::env::var("STKCRAFT_IERS_A").unwrap();
    let mut load = json!({"path":path,"sha256":PIN});
    let state = json!({"name":"GODL","frame":"icrf","minutes":0});
    let preview = json!({"kind":"orbit","target":"GODL","fromMinutes":-1,"toMinutes":0,"sampleSeconds":30,"format":"csv"});
    engine.execute("eop.load", &load).unwrap();
    let at = engine.execute("eop.at", &json!({"minutes":0})).unwrap();
    assert_eq!(at["quality"]["lowerMjdUtc"], 61342.);
    assert_eq!(at["quality"]["polarPredicted"], false);
    assert_eq!(at["quality"]["ut1Predicted"], false);
    let later = engine.execute("eop.at", &json!({"epoch":"2026-10-29T00:00:00.500Z"})).unwrap_err();
    assert!(later.to_string().contains("allowPredicted"));
    assert!(engine.execute("object.state", &state).unwrap_err().to_string().contains("allowPredicted"));
    assert!(engine.execute("report.preview", &preview).is_err());
    let earlier = engine.execute("object.state", &json!({"name":"GODL","frame":"icrf","minutes":-0.5/60.0})).unwrap();
    assert_eq!(earlier["stateContext"]["dailyEop"]["ut1Predicted"], false);

    load["replace"] = json!(true);
    load["allowPredicted"] = json!(true);
    engine.execute("eop.load", &load).unwrap();
    let center = engine.execute("object.state", &state).unwrap();
    let support = &center["stateContext"]["dailyEop"];
    assert_eq!(support["ut1Predicted"], true, "the velocity needs the Oct 30 prediction");
    assert_eq!(support["polarPredicted"], true);
    assert_eq!(support["used"], true);
    let t = engine.require_scenario().unwrap().epoch;
    let half = TimeSpan::from_nanoseconds(500_000_000);
    assert_eq!(support["supportStartTai"], json!(t.checked_sub(half).unwrap()));
    assert_eq!(support["supportStopTai"], json!(t.checked_add(half).unwrap()));
    assert_eq!(center["stateContext"]["startTai"], json!(t));
    assert_eq!(center["stateContext"]["stopTai"], json!(t));
    let report = engine.execute("report.preview", &preview).unwrap();
    assert_eq!(report["stateContext"]["dailyEop"]["supportStopTai"], support["supportStopTai"]);
    for format in ["csv", "txt"] {
        let mut product = preview.clone();
        product["format"] = json!(format);
        let reply = engine.execute("report.preview", &product).unwrap();
        let text = reply["content"].as_str().unwrap();
        assert!(text.contains("ut1Predicted=true"));
        let lo = t.checked_sub(TimeSpan::from_nanoseconds(60_500_000_000)).unwrap();
        let hi = t.checked_add(half).unwrap();
        assert!(text.contains(&format!("supportStartTaiSeconds={lo} supportStopTaiSeconds={hi}")));
    }
    let station = engine.execute("object.state", &json!({"name":"GODL","frame":"ecef","minutes":1})).unwrap();
    assert_eq!(station["stateContext"]["dailyEop"]["used"], false);
    assert_eq!(station["vz"], 0.);
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn daily_eop_iss_inertial_states_and_tracking_have_distinct_dependencies() {
    let mut engine = sites_at_bulletin_boundary();
    engine.execute("scenario.set", &json!({"epoch":"2026-12-18T12:00:00Z"})).unwrap();
    let path = std::env::var("STKCRAFT_ISS_OEM_XML").unwrap();
    let sha = "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad";
    engine
        .execute("object.import.oem", &json!({"name":"ISS","path":path,"sha256":sha,"missingInterpolation":{"method":"HERMITE","degree":3}}))
        .unwrap();
    // Geometry test only. The cone is a request parameter, not a measured sensor specification.
    engine
        .execute(
            "object.create.sensor",
            &json!({"name":"Follow","parent":"GODL","boresight":"tracking","target":"ISS","fovType":"cone","halfAngleDeg":10}),
        )
        .unwrap();
    let frames = ["icrf", "j2000", "teme", "gcrf", "mod", "tod"];
    let before: Vec<_> =
        frames.iter().map(|frame| engine.execute("object.state", &json!({"name":"ISS","frame":frame,"minutes":0})).unwrap()).collect();
    let path = std::env::var("STKCRAFT_IERS_A").unwrap();
    let mut load = json!({"path":path,"sha256":PIN});
    engine.execute("eop.load", &load).unwrap();
    let trace = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(trace.clone());
    for (frame, reference) in frames.into_iter().zip(before) {
        let state = engine.execute("object.state", &json!({"name":"ISS","frame":frame,"minutes":0})).unwrap();
        let daily = &state["stateContext"]["dailyEop"];
        assert_eq!(daily["used"], false);
        assert!(daily.get("polarPredicted").is_none() && daily.get("supportStartTai").is_none());
        for key in ["x", "y", "z", "vx", "vy", "vz"] {
            assert_eq!(state[key], reference[key], "{frame} {key}");
        }
    }
    let report = engine.execute("report.preview", &json!({"kind":"orbit","target":"ISS","fromMinutes":0,"toMinutes":1,"format":"csv"})).unwrap();
    assert!(report["content"].as_str().unwrap().contains("used=false"));
    let fixed = engine.execute("object.state", &json!({"name":"Follow","frame":"ecef","minutes":0})).unwrap();
    assert_eq!(fixed["stateContext"]["dailyEop"]["used"], false);
    let pair = json!({"from":"Follow","to":"GRZL","startMinutes":0,"stopMinutes":1,"constraints":["los"]});
    let err = engine.execute("access.compute", &pair).unwrap_err();
    assert!(err.to_string().contains("allowPredicted"), "{err}");
    let state = json!({"name":"ISS","frame":"bodyfixed","minutes":0});
    assert!(engine.execute("object.state", &state).is_err());
    load["allowPredicted"] = json!(true);
    load["replace"] = json!(true);
    engine.execute("eop.load", &load).unwrap();
    let fixed = engine.execute("object.state", &state).unwrap();
    let calc = engine.execute("access.compute", &pair).unwrap();
    for data in [fixed, calc] {
        let daily = &data["stateContext"]["dailyEop"];
        assert_eq!(daily["used"], true);
        assert_eq!(daily["ut1Predicted"], true);
        assert_eq!(daily["polarPredicted"], true);
        assert_eq!(daily["sha256"], PIN);
    }
    drop(guard);
    let records = trace.0.lock().unwrap();
    let relevant: Vec<_> = records.iter().filter(|v| v["function"] == "engine::daily_for_states").collect();
    assert!(relevant.iter().any(|v| v["output"]["required"] == false && v["error"].is_null()));
    assert!(relevant.iter().any(|v| v["output"]["required"] == true && !v["error"].is_null()));
    assert!(relevant.iter().any(|v| v["output"]["ut1_predicted"] == true && v["error"].is_null()));
}

const SAT: &str = "ISS (ZARYA)";
/// The line report files carry without EOP; spelled out so a changed text fails here.
const ZERO_EOP_LINE: &str = "EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)";
const STATION: &str = "EOP-GS";

fn engine_with_station() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    assert!(engine.require_scenario().unwrap().eop.is_none(), "the sample has no EOP");
    engine.execute("object.create.facility", &json!({"name": STATION, "body": "earth", "lat": 10.0, "lon": 20.0, "height": 0.0})).unwrap();
    engine
}

fn replies(engine: &mut Engine, dir: &std::path::Path) -> Vec<(&'static str, Value)> {
    let chart = dir.join("chart.svg").display().to_string();
    let mut run = |command: &'static str, params: Value| (command, engine.execute(command, &params).unwrap());
    vec![
        run("satellite.state", json!({"name": SAT, "minutes": 1.0})),
        run("object.state", json!({"name": SAT, "frame": "ecef", "minutes": 1.0})),
        run("object.subpoint", json!({"name": SAT, "minutes": 1.0})),
        run("access.compute", json!({"from": STATION, "to": SAT, "startMinutes": 0.0, "stopMinutes": 120.0})),
        run("report.generate", json!({"kind": "orbit", "target": SAT, "fromMinutes": 0.0, "toMinutes": 10.0, "format": "csv"})),
        run(
            "report.chart",
            json!({"kind": "orbit", "target": SAT, "fromMinutes": 0.0, "toMinutes": 10.0, "format": "svg", "path": chart, "width": 320, "height": 200}),
        ),
    ]
}

fn position(reply: &Value) -> stkcraft_math::Vec3 {
    stkcraft_math::Vec3::new(reply["x"].as_f64().unwrap(), reply["y"].as_f64().unwrap(), reply["z"].as_f64().unwrap())
}

#[test]
fn replies_name_the_eop_source_their_results_depend_on() {
    let mut engine = engine_with_station();
    let dir = std::env::temp_dir().join(format!("stkcraft-eop-source-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (command, reply) in replies(&mut engine, &dir) {
        assert_eq!(reply["eopSource"], "zero_default", "{command}: {reply}");
    }
    let station_zero = engine.execute("object.state", &json!({"name": STATION, "frame": "icrf", "minutes": 1.0})).unwrap();
    let sat_zero = engine.execute("object.state", &json!({"name": SAT, "frame": "ecef", "minutes": 1.0})).unwrap();
    assert_eq!(station_zero["eopSource"], "zero_default");
    engine.execute("eop.set", &json!({"ut1MinusUtcS": -0.4, "xpArcsec": 0.2, "ypArcsec": 0.35})).unwrap();
    for (command, reply) in replies(&mut engine, &dir) {
        assert_eq!(reply["eopSource"], "provided", "{command}: {reply}");
    }
    let station_provided = engine.execute("object.state", &json!({"name": STATION, "frame": "icrf", "minutes": 1.0})).unwrap();
    let sat_provided = engine.execute("object.state", &json!({"name": SAT, "frame": "ecef", "minutes": 1.0})).unwrap();
    assert_eq!(station_provided["eopSource"], "provided");
    // The label is meaningful: Earth-rotation results move with the EOP it names (km).
    let station_shift = (position(&station_provided) - position(&station_zero)).norm();
    let sat_shift = (position(&sat_provided) - position(&sat_zero)).norm();
    assert!(station_shift > 1e-3, "ground station ICRF position must depend on EOP: {station_shift} km");
    assert!(sat_shift > 1e-3, "Earth-fixed satellite position must depend on EOP: {sat_shift} km");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn eop_source_is_traced_by_class_only() {
    let mut engine = engine_with_station();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    assert_eq!(eop_source(engine.require_scenario().unwrap()), "zero_default");
    engine.execute("eop.set", &json!({"ut1MinusUtcS": -0.4123, "xpArcsec": 0.2, "ypArcsec": 0.35})).unwrap();
    assert_eq!(eop_source(engine.require_scenario().unwrap()), "provided");
    drop(guard);
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::eop_source").collect();
    assert_eq!(traced.len(), 2, "{traced:?}");
    assert_eq!(traced[0]["input"]["has_eop"], false);
    assert_eq!(traced[0]["output"]["source"], "zero_default");
    assert_eq!(traced[1]["input"]["has_eop"], true);
    assert_eq!(traced[1]["output"]["source"], "provided");
    for record in &traced {
        let text = record.to_string();
        assert!(!text.contains("0.4123") && !text.contains(STATION) && !text.contains("ISS"), "value or name in trace: {text}");
    }
}

/// Report files carry the zero-EOP line (TXT under the title, CSV as a leading comment), charts in
/// their title, and `propagate.track` names the class beside its points; all of it disappears once
/// EOP is set.
#[test]
fn report_files_charts_and_tracks_name_the_zero_eop_default() {
    let mut engine = engine_with_station();
    let dir = std::env::temp_dir().join(format!("stkcraft-eop-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let chart = dir.join("chart.svg").display().to_string();
    let report = |engine: &mut Engine, format: &str| {
        engine.execute("report.generate", &json!({"kind": "orbit", "target": SAT, "fromMinutes": 0.0, "toMinutes": 10.0, "format": format})).unwrap()
    };
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let txt = report(&mut engine, "txt");
    let csv = report(&mut engine, "csv");
    drop(guard);
    let txt_content = txt["content"].as_str().unwrap();
    assert_eq!(txt_content.lines().nth(1), Some(ZERO_EOP_LINE), "{txt_content}");
    let csv_content = csv["content"].as_str().unwrap();
    assert_eq!(csv_content.lines().next().unwrap(), format!("# {}", ZERO_EOP_LINE));
    let chart_params =
        json!({"kind": "orbit", "target": SAT, "fromMinutes": 0.0, "toMinutes": 10.0, "format": "svg", "path": chart, "width": 320, "height": 200});
    let chart_reply = engine.execute("report.chart", &chart_params).unwrap();
    assert!(chart_reply["title"].as_str().unwrap().contains("zero_default"), "{chart_reply}");
    let track = engine.execute("propagate.track", &json!({"name": SAT, "minutes": 2.0, "step": 1.0})).unwrap();
    assert_eq!(track["eopSource"], "zero_default");
    assert_eq!(track["points"].as_array().unwrap().len(), 3);
    assert!(track["points"][0]["x"].is_number());
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::report_content_with_eop").collect();
    let formats: Vec<&str> = traced.iter().map(|record| record["input"]["format"].as_str().unwrap()).collect();
    assert_eq!(formats, ["txt", "csv"]);
    assert!(traced.iter().all(|record| record["output"]["eop_line"] == true && record["input"]["eop_source"] == "zero_default"));
    assert!(traced.iter().all(|record| !record.to_string().contains("ISS")), "no names in trace");
    drop(records);

    engine.execute("eop.set", &json!({"ut1MinusUtcS": -0.4, "xpArcsec": 0.2, "ypArcsec": 0.35})).unwrap();
    for format in ["txt", "csv"] {
        let content = report(&mut engine, format)["content"].as_str().unwrap().to_string();
        assert!(!content.contains("EOP:"), "{format}: {content}");
    }
    assert!(!engine.execute("report.chart", &chart_params).unwrap()["title"].as_str().unwrap().contains("EOP"));
    let track = engine.execute("propagate.track", &json!({"name": SAT, "minutes": 2.0, "step": 1.0})).unwrap();
    assert_eq!(track["eopSource"], "provided");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cartesian_track_respects_signed_bounds_units_and_tai_leap_and_traces_errors() {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"YARL"})).unwrap();
    e.execute("scenario.set", &json!({"epoch":"2017-01-01T00:00:00Z","startUtc":"2016-12-31T23:59:59Z","stopUtc":"2017-01-01T00:00:01Z"})).unwrap();
    // ILRS YARL approximate position. A stationary site has zero ECEF derivative.
    e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let site = e.execute("object.state", &json!({"name":"YARL","frame":"ecef"})).unwrap();
    e.execute("units.set", &json!({"lengthUnit":"nmi"})).unwrap();
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let args = json!({"name":"YARL","frame":"ecef","sampleSeconds":1.});
    let request = |e: &mut Engine, v: &Value| e.execute("propagate.track", v);
    let out = request(&mut e, &args).unwrap();
    let points = out["points"].as_array().unwrap();
    assert_eq!(points.len(), 4);
    assert_eq!(points[0]["minutes"], -2. / 60.);
    for (i, row) in points.iter().enumerate() {
        assert_eq!(row["epochTai"]["seconds"].as_i64().unwrap(), points[0]["epochTai"]["seconds"].as_i64().unwrap() + i as i64);
        assert_eq!(row["positionKm"], json!([site["x"], site["y"], site["z"]]));
        assert_eq!(row["velocityKmS"], json!([0., 0., 0.]));
        assert!(row.get("oemSample").is_none());
    }
    assert!(request(&mut e, &json!({"name":"YARL","frame":"ecef","sampleSeconds":0.})).is_err());
    drop(guard);
    let records = sink.0.lock().unwrap();
    for function in ["engine::cmd_propagate_track", "engine::MissionSnapshot::cartesian_track", "report::orbit::grid"] {
        let events: Vec<_> = records.iter().filter(|r| r["function"] == function).collect();
        assert_eq!(events.len(), 2, "{function}");
        assert_eq!(events[0]["input"]["time_scale"], "TAI");
        assert_eq!(events[0]["input"]["sample_s"], 1.);
        assert!(events[0]["output"].is_object() && events[1]["error"].is_string());
        assert!(!events.iter().any(|r| r.to_string().contains("YARL")));
    }
    let mut signed = args.clone();
    signed["fromMinutes"] = json!(-2. / 60.);
    signed["toMinutes"] = json!(1. / 60.);
    assert_eq!(request(&mut e, &signed).unwrap(), out);
    let legacy = request(&mut e, &json!({"name":"YARL","minutes":1,"step":0.6})).unwrap();
    assert_eq!(legacy["points"].as_array().unwrap().len(), 2);
    assert_eq!(legacy["points"][0]["unit"], "nmi");
    assert_eq!(legacy["stateContext"]["track"]["lastSampleMinutes"], 0.6);
    for bad in [
        json!({"frame":"ecef"}),
        json!({"fromMinutes":0,"toMinutes":1}),
        json!({"sampleSeconds":1,"step":1}),
        json!({"sampleSeconds":1,"minutes":1}),
        json!({"sampleSeconds":1,"fromMinutes":0}),
        json!({"sampleSeconds":1,"toMinutes":0}),
        json!({"sampleSeconds":1,"frame":"enu"}),
        json!({"sampleSeconds":1,"frame":"n".repeat(33)}),
        json!({"sampleSeconds":1,"frame":null}),
        json!({"sampleSeconds":null}),
        json!({"sampleSeconds":1,"fromMinutes":1,"toMinutes":0}),
        json!({"sampleSeconds":1,"fromMinutes":0,"toMinutes":1e-15}),
        json!({"sampleSeconds":86401}),
        json!({"sampleSeconds":0.0001}),
        json!({"sampleSeconds":1,"fromMinutes":0,"toMinutes":10081}),
    ] {
        let mut v = bad;
        v["name"] = json!("YARL");
        assert!(request(&mut e, &v).is_err(), "{v}");
    }
    let snapshot = e.mission_snapshot();
    assert!(snapshot.cartesian_track("YARL", Frame::Icrf, None, f64::NAN).is_err());
    assert!(snapshot.cartesian_track("YARL", Frame::Icrf, Some((0., f64::INFINITY)), 1.).is_err());
    assert!(snapshot.cartesian_track("YARL", Frame::Icrf, Some((1e9, 1e9 + 1e-6)), 1e-9).is_err());
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn daily_eop_drag_uses_the_same_orientation_at_low_gravity_degrees() {
    let path = std::env::var("STKCRAFT_IERS_A").unwrap();
    for degree in [0, 2] {
        let mut engine = super::tests::vallado_00005();
        engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":"hpop","gravityDegree":degree,"drag":true})).unwrap();
        engine.execute("eop.load", &json!({"path":path,"sha256":PIN})).unwrap();
        let start = engine.require_scenario().unwrap().epoch;
        let half = stkcraft_frames::ROTATION_HALF_STEP;
        let request = json!({"name":"Vanguard","frame":"teme","minutes":1.});
        let actual = engine.execute("object.state", &request).unwrap();
        assert_eq!(actual["stateContext"]["sources"][0]["dragFrameModel"], stkcraft_astro::HpopConfig::DRAG_FRAME_MODEL);
        let daily = &actual["stateContext"]["dailyEop"];
        assert_eq!(daily["used"], true);
        assert_eq!(daily["supportStartTai"], json!(start.checked_sub(half).unwrap()));
        assert_eq!(daily["supportStopTai"], json!(start.checked_add(TimeSpan::from_seconds_f64(60.).unwrap()).unwrap().checked_add(half).unwrap()));
        let doc = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        engine.scenario = Some(Scenario::from_json_bytes(&doc).unwrap());
        assert!(engine.execute("object.state", &request).unwrap_err().to_string().contains("eop.load"));
    }
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn daily_eop_harmonics_cover_the_force_arc_even_for_teme_output() {
    let mut engine = super::tests::vallado_00005();
    let path = std::env::var("STKCRAFT_IERS_A").unwrap();
    let request = json!({"name":"Vanguard","frame":"teme","minutes":2.});
    engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":"hpop","gravityDegree":8})).unwrap();
    let zero = engine.execute("object.state", &request).unwrap();
    engine.execute("eop.load", &json!({"path":path,"sha256":PIN})).unwrap();
    let t = engine.require_scenario().unwrap().epoch;
    let actual = engine.execute("object.state", &request).unwrap();
    let support = &actual["stateContext"]["dailyEop"];
    assert_eq!(support["used"], true);
    assert_ne!(actual["vx"], zero["vx"]);
    assert_eq!(support["supportStartTai"], json!(t));
    assert_eq!(support["supportStopTai"], json!(t.checked_add(TimeSpan::from_seconds_f64(120.).unwrap()).unwrap()));
    let back = engine.execute("object.state", &json!({"name":"Vanguard","frame":"teme","minutes":-1.})).unwrap();
    let support = &back["stateContext"]["dailyEop"];
    assert_eq!(support["supportStopTai"], json!(t));
    assert_eq!(support["supportStartTai"], json!(t.checked_sub(TimeSpan::from_seconds_f64(60.).unwrap()).unwrap()));
    let doc = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    engine.scenario = Some(Scenario::from_json_bytes(&doc).unwrap());
    assert!(engine.execute("object.state", &request).unwrap_err().to_string().contains("eop.load"));
    engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":"hpop","gravityDegree":2})).unwrap();
    assert_eq!(engine.execute("object.state", &request).unwrap()["stateContext"]["dailyEop"]["used"], false);
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn daily_eop_harmonics_include_a_sensors_tracking_orbit() {
    let mut engine = super::tests::vallado_00005();
    let path = std::env::var("STKCRAFT_IERS_A").unwrap();
    engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":"hpop","gravityDegree":4})).unwrap();
    for (name, lat) in [("Site", 0.), ("Other", 1.)] {
        engine.execute("object.create.facility", &json!({"name":name,"body":"earth","lat":lat,"lon":0.,"height":0.})).unwrap();
    }
    engine
        .execute(
            "object.create.sensor",
            &json!({"name":"Follow","parent":"Site","boresight":"tracking","target":"Vanguard","fovType":"cone","halfAngleDeg":10}),
        )
        .unwrap();
    engine.execute("eop.load", &json!({"path":path,"sha256":PIN})).unwrap();
    let t = engine.require_scenario().unwrap().epoch;
    let pair = json!({"from":"Follow","to":"Other","startMinutes":1,"stopMinutes":2,"constraints":["los"]});
    let access = engine.execute("access.compute", &pair).unwrap();
    let support = &access["stateContext"]["dailyEop"];
    assert_eq!(support["supportStartTai"], json!(t));
    assert_eq!(support["supportStopTai"], json!(t.checked_add(TimeSpan::from_seconds_f64(120.5).unwrap()).unwrap()));
}
