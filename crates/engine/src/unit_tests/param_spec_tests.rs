//! Declared command parameters: every described command publishes an object schema, unknown keys
//! and non-object parameters are refused before the command runs, and everything a command
//! accepted before is still accepted.
use super::*;
use std::sync::{Arc, Mutex};

const ISS: &str = "ISS (ZARYA)";
const GPS: &str = "GPS BIIR-5";
/// Every registered command; all of them declare their parameters.
fn all_ids() -> Vec<&'static str> {
    Engine::new().commands().iter().map(|spec| spec.id).collect()
}

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn fingerprint(engine: &Engine) -> String {
    format!("{:?}|{}|{:?}|{}|{}", engine.scenario, engine.scenario_revision, engine.hidden_objects, engine.undo_stack.len(), engine.kernels.len())
}

#[derive(Default)]
struct Capture(Mutex<Vec<Value>>);

impl stkcraft_trace::Sink for Capture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

fn traced<T>(run: impl FnOnce() -> T) -> (T, Vec<Value>) {
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let value = run();
    drop(guard);
    let records = sink.0.lock().unwrap().clone();
    (value, records)
}

#[test]
fn every_command_is_described_with_a_closed_object_schema() {
    let engine = Engine::new();
    let undescribed: Vec<&str> = engine.commands().iter().filter(|spec| spec.params.is_none()).map(|spec| spec.id).collect();
    assert!(undescribed.is_empty(), "{undescribed:?}");
    assert_eq!(engine.commands().len(), 79);
    let import = engine.param_schema("access.intervals.import").unwrap();
    assert_eq!(params::required_keys(&import), ["text", "endpoint", "action"]);
    assert_eq!(import["properties"]["text"]["maxLength"], 65536);
    let export = engine.param_schema("access.intervals.export").unwrap();
    assert_eq!(params::required_keys(&export), ["windowsMinutes", "format"]);
    assert_eq!(export["properties"]["windowsMinutes"]["maxItems"], 128);
    assert_eq!(export["properties"]["format"]["enum"], json!(["utcg", "epochSeconds"]));
    for id in ["object.create.chain", "chain.set"] {
        let schema = engine.param_schema(id).unwrap();
        assert_eq!(params::required_keys(&schema), ["name", "definition"]);
        assert_eq!(schema["properties"]["definition"]["properties"]["connections"]["maxItems"], 8);
    }
    assert_eq!(params::required_keys(&engine.param_schema("chain.access").unwrap()), ["name"]);
    assert_eq!(engine.param_schema("chain.access").unwrap()["properties"]["durationOrder"]["enum"], json!(["longest", "shortest"]));
    assert_eq!(params::required_keys(&engine.param_schema("object.create.constellation").unwrap()), ["name", "memberIds"]);
    assert_eq!(params::required_keys(&engine.param_schema("constellation.access").unwrap()), ["name", "anchorId", "role", "restriction"]);
    let schema = engine.param_schema("kernel.pointing").unwrap();
    assert_eq!(params::required_keys(&schema), ["expectedSourceSha256"]);
    assert_eq!(schema["oneOf"], json!([{"required":["encodedTicks"]},{"required":["requestEtTdbSeconds"]}]));
    assert_eq!(schema["dependentRequired"]["maxEtOffsetSeconds"], json!(["requestEtTdbSeconds"]));
    assert_eq!(params::required_keys(&engine.param_schema("sensor.pointing").unwrap()), ["name"]);
    assert_eq!(params::required_keys(&engine.param_schema("eop.load").unwrap()), ["path", "sha256"]);
    for id in all_ids() {
        let schema = engine.param_schema(id).unwrap();
        assert_eq!(schema["type"], "object", "{id}");
        assert_eq!(schema["additionalProperties"], false, "{id}");
        assert!(schema.get("$schema").is_none() && schema.get("title").is_none() && schema.get("$defs").is_none(), "{id}: {schema}");
        let properties = schema["properties"].as_object().cloned().unwrap_or_default();
        for key in params::required_keys(&schema) {
            assert!(properties.contains_key(&key), "{id}: required {key} is not a property");
        }
        for (key, property) in &properties {
            assert!(property.get("description").and_then(Value::as_str).is_some_and(|text| !text.is_empty()), "{id}.{key} has no description");
        }
    }
    assert_eq!(params::required_keys(&engine.param_schema("object.info").unwrap()), ["name"]);
    let relative = engine.param_schema("object.relative").unwrap();
    assert_eq!(params::required_keys(&relative), ["from", "to"]);
    assert_eq!(relative["properties"]["timesMinutes"]["maxItems"], 64);
    let elements = engine.param_schema("object.elements").unwrap();
    assert_eq!(params::required_keys(&elements), ["name"]);
    assert_eq!(elements["properties"]["timesMinutes"]["minItems"], 1);
    assert_eq!(elements["properties"]["timesMinutes"]["maxItems"], 64);
    assert!(engine.param_schema("no.such.command").is_none());
    // The engine-internal kernel.load marker is accepted but not published.
    let load = engine.param_schema("kernel.load").unwrap();
    assert!(load["properties"].get("__preparedManualSpk").is_none());
    assert_eq!(params::required_keys(&engine.param_schema("report.chart").unwrap()), ["kind", "format", "path"]);
    assert_eq!(params::required_keys(&engine.param_schema("kernel.bind_gm").unwrap()), ["body", "dynamicalConvention", "path", "sha256"]);
    for id in ["scenario.info", "scenario.demo", "oem.reverify", "edit.undo", "edit.redo"] {
        assert_eq!(params::property_count(&engine.param_schema(id).unwrap()), 0, "{id}");
    }
}

#[test]
fn schemas_list_the_keys_commands_read_with_aliases_marked_deprecated() {
    let engine = Engine::new();
    let access = engine.param_schema("access.compute").unwrap();
    assert_eq!(params::required_keys(&access), ["from", "to"]);
    for key in ["startMinutes", "stopMinutes", "stepSeconds", "toleranceSeconds", "constraints"] {
        assert!(access["properties"][key].is_object(), "{key}");
        assert!(access["properties"][key].get("deprecated").is_none(), "{key}");
    }
    for alias in ["start", "stop", "step", "tolerance"] {
        assert_eq!(access["properties"][alias]["deprecated"], true, "{alias}");
    }
    assert_eq!(access["properties"]["stepSeconds"]["type"], "number");
    for command in ["access.compute", "report.preview", "report.generate", "report.chart"] {
        let schema = engine.param_schema(command).unwrap();
        assert_eq!(schema["properties"]["searchMode"]["enum"], json!(["adaptive", "fixed"]));
    }
    let facility = engine.param_schema("object.create.facility").unwrap();
    assert_eq!(params::required_keys(&facility), ["name", "lat", "lon", "height", "body"]);
    let satellite = engine.param_schema("object.create.satellite").unwrap();
    assert_eq!(params::required_keys(&satellite), ["name", "body"]);
    assert!(satellite["properties"]["rel_tol"]["deprecated"] == true && satellite["properties"]["relTol"].is_object());
    let report = engine.param_schema("report.generate").unwrap();
    assert_eq!(params::required_keys(&report), ["kind"]);
    assert!(report["properties"]["windows"]["type"] == "array");
    let state = engine.param_schema("kernel.state").unwrap();
    assert_eq!(params::required_keys(&state), ["target", "et"]);
    assert_eq!(state["properties"]["target"]["type"], "integer");
    assert_eq!(params::required_keys(&engine.param_schema("ai.ask").unwrap()), ["question"]);
    assert!(params::required_keys(&engine.param_schema("standards.get").unwrap()).is_empty());
}

/// Missing parameters, `null` and `{}` reach the command exactly as before: the check never adds
/// an error of its own for them.
#[test]
fn null_and_empty_parameters_behave_as_before() {
    for id in all_ids() {
        let mut with_null = sample();
        let mut with_empty = sample();
        let null_result = with_null.execute(id, &Value::Null);
        let empty_result = with_empty.execute(id, &json!({}));
        assert_eq!(null_result.as_ref().err().map(error_class), empty_result.as_ref().err().map(error_class), "{id}");
        if let Err(error) = &empty_result {
            assert!(!error.to_string().contains("unknown field") && !error.to_string().contains("expected an object"), "{id}: {error}");
        }
    }
}

/// Canonical keys and every alias form still work.
#[test]
fn documented_keys_and_aliases_are_accepted() {
    let mut engine = sample();
    engine
        .execute("object.create.facility", &json!({"name": "GS1", "latDeg": 10.0, "lonDeg": 20.0, "heightKm": 0.1, "parentBody": "earth"}))
        .unwrap();
    engine
        .execute("object.create.facility", &json!({"name": "GS2", "lat": 10.0, "lon": 20.0, "height": 0.1, "body": "earth", "parentBody": "earth"}))
        .unwrap();
    engine.execute("access.compute", &json!({"from": ISS, "to": GPS, "start": 0.0, "stop": 30.0, "step": 60.0, "tolerance": 1.0})).unwrap();
    engine
        .execute(
            "access.compute",
            &json!({"from": ISS, "to": GPS, "startMinutes": 0.0, "stopMinutes": 30.0, "stepSeconds": 60.0, "toleranceSeconds": 1.0, "constraints": ["los"]}),
        )
        .unwrap();
    engine
        .execute(
            "report.generate",
            &json!({"kind": "access", "windows": [{"startMinutes": 0.0, "endMinutes": 10.0}], "format": "csv", "target": ISS}),
        )
        .unwrap();
    engine.execute("knowledge.search", &json!({"query": "satellite", "limit": 5})).unwrap();
    engine.execute("knowledge.skill", &json!({"id": "Satellite"})).unwrap();
    engine.execute("object.create.target", &json!({"name": "T1", "latDeg": 1.0, "lonDeg": 2.0, "heightKm": 0.0, "parentBody": "earth"})).unwrap();
    engine.execute("target.set", &json!({"name": "T1", "latDeg": 3.0, "elevationMask": 5.0})).unwrap();
    engine.execute("facility.set", &json!({"name": "GS1", "lat": 11.0, "elevationMaskDeg": 5.0, "color": [1, 2, 3]})).unwrap();
    engine.execute("access.settings", &json!({"step": 30.0, "tolerance": 0.5})).unwrap();
    engine.execute("access.settings", &json!({"stepSeconds": 60.0, "toleranceSeconds": 1.0})).unwrap();
    engine.execute("eop.set", &json!({"ut1": 0.1, "xp": 0.01, "yp": 0.02})).unwrap();
    engine.execute("eop.set", &json!({"ut1MinusUtcS": 0.0, "xpArcsec": 0.0, "ypArcsec": 0.0})).unwrap();
    engine.execute("frame.set", &json!({"displayFrame": "ecef"})).unwrap();
    engine.execute("frame.set", &json!({"frame": "icrf"})).unwrap();
    engine.execute("object.state", &json!({"name": ISS, "displayFrame": "icrf", "origin": "geocentric", "minutes": 5.0})).unwrap();
    engine.execute("propagate.track", &json!({"name": ISS, "minutes": 10.0, "step": 2.0})).unwrap();
    engine.execute("object.visible", &json!({"name": ISS, "visible": true})).unwrap();
    engine.execute("scenario.set", &json!({"durationMinutes": 600.0, "display": {"lengthUnit": "km"}, "timeFormat": "iso"})).unwrap();
    engine.execute("units.set", &json!({"lengthUnit": "km"})).unwrap();
    engine.execute("time.format", &json!({"format": "utcg"})).unwrap();
    engine.execute("time.set", &json!({"minutes": 3.0})).unwrap();
    engine.execute("object.rename", &json!({"name": "T1", "newName": "T2"})).unwrap();
    engine.execute("edit.undo", &json!({})).unwrap();
    engine.execute("edit.redo", &Value::Null).unwrap();
    engine.execute("body.set", &json!({"centralBody": "earth"})).unwrap();
    engine.execute("scenario.new", &json!({"name": "Fresh"})).unwrap();
}

/// An unknown key or a non-object is refused before the command runs: the session is unchanged,
/// the message names the key, and no value is echoed.
#[test]
fn unknown_keys_and_non_objects_are_refused_without_side_effects() {
    let mut engine = sample();
    for (id, params) in [
        ("access.compute", json!({"from": ISS, "to": GPS, "bogus": "SECRET-VALUE"})),
        ("knowledge.search", json!({"query": "x", "bogus": "SECRET-VALUE"})),
        ("ai.ask", json!({"question": "q", "consent": true, "bogus": "SECRET-VALUE"})),
        ("scenario.new", json!({"name": "Other", "bogus": "SECRET-VALUE"})),
        ("object.create.facility", json!({"name": "GS", "lat": 0.0, "lon": 0.0, "height": 0.0, "body": "earth", "bogus": "SECRET-VALUE"})),
        ("object.info", json!({"name": ISS, "bogus": "SECRET-VALUE"})),
        ("time.set", json!({"minutes": 5.0, "bogus": "SECRET-VALUE"})),
        ("kernel.trajectory", json!({"target": 399, "start": 0.0, "bogus": "SECRET-VALUE"})),
        ("edit.undo", json!({"bogus": "SECRET-VALUE"})),
        ("units.set", json!({"lengthUnit": "mi", "bogus": "SECRET-VALUE"})),
        ("report.chart", json!({"kind": "object", "format": "svg", "path": "never-written.svg", "bogus": "SECRET-VALUE"})),
        ("scenario.set", json!({"name": "Renamed", "bogus": "SECRET-VALUE"})),
        ("object.delete", json!({"name": GPS, "bogus": "SECRET-VALUE"})),
    ] {
        let before = fingerprint(&engine);
        let error = engine.execute(id, &params).unwrap_err();
        assert_eq!(error_class(&error), "invalid_params", "{id}");
        let message = error.to_string();
        assert!(message.contains("bogus") && !message.contains("SECRET-VALUE"), "{id}: {message}");
        assert_eq!(fingerprint(&engine), before, "{id} changed the session");
    }
    for params in [json!("text"), json!([1, 2]), json!(3), json!(true)] {
        let before = fingerprint(&engine);
        let error = engine.execute("object.list", &params).unwrap_err();
        assert!(error.to_string().contains("params: expected an object"), "{error}");
        assert_eq!(fingerprint(&engine), before);
    }
    // `start` was never a kernel.trajectory key (its range keys are startEt and stopEt).
    let error = engine.execute("kernel.trajectory", &json!({"target": 399, "start": 0.0})).unwrap_err();
    assert!(error.to_string().contains("start"), "{error}");
    assert!(!std::path::Path::new("never-written.svg").exists(), "a refused chart writes nothing");
}

#[test]
fn knowledge_pack_carries_schemas_and_required_parameters() {
    let mut engine = Engine::new();
    let status = engine.execute("knowledge.status", &Value::Null).unwrap();
    assert_eq!(status["describedCommands"], engine.commands().len());
    let pack = engine.knowledge_pack().unwrap();
    let command = |id: &str| pack.commands.iter().find(|command| command.id == id).unwrap();
    assert_eq!(command("access.compute").required_params, ["from", "to"]);
    assert_eq!(command("kernel.state").required_params, ["target", "et"]);
    assert_eq!(command("report.preview").required_params, ["kind"]);
    assert!(command("access.compute").param_schema.as_ref().is_some_and(|schema| schema["additionalProperties"] == false));
    assert_eq!(command("object.info").required_params, ["name"]);
    assert_eq!(command("time.set").required_params, ["minutes"]);
    assert!(pack.commands.iter().all(|command| command.param_schema.is_some()), "every catalog entry carries its schema");
    let skill = engine.execute("knowledge.skill", &json!({"id": "Access"})).unwrap();
    let compute = skill["commands"].as_array().unwrap().iter().find(|entry| entry["id"] == "access.compute").unwrap();
    assert_eq!(compute["requiredParams"], json!(["from", "to"]));
}

#[test]
fn parameter_check_traces_kind_and_class_but_no_key_names() {
    let mut engine = sample();
    let (_, records) = traced(|| {
        engine.execute("object.list", &Value::Null).unwrap();
        engine.execute("knowledge.search", &json!({"query": "x", "bogus": "SECRET-VALUE"})).unwrap_err();
        engine.execute("object.list", &json!("text")).unwrap_err();
        // No registered command is undescribed any more; the undescribed path is checked directly.
        params::validate_params("misc", None, &json!({"name": ISS})).unwrap();
    });
    let checks: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::validate_params").collect();
    assert_eq!(checks.len(), 4, "{checks:?}");
    assert_eq!(checks[0]["output"], "ok");
    assert_eq!(checks[0]["input"], json!({"namespace": "object", "described": true, "params_kind": "null", "keys": 0}));
    assert_eq!(checks[1]["error_class"], "unknown_parameter");
    assert_eq!(checks[1]["input"]["keys"], 2);
    assert_eq!(checks[2]["error_class"], "not_an_object");
    assert_eq!(checks[2]["input"]["params_kind"], "other");
    assert_eq!(checks[3]["input"]["described"], false);
    assert_eq!(checks[3]["output"], "ok");
    let text = serde_json::to_string(&records).unwrap();
    assert!(!text.contains("bogus") && !text.contains("SECRET-VALUE") && !text.contains("ZARYA"));
}

#[test]
fn schema_lookups_trace_counts_or_not_described() {
    let engine = Engine::new();
    let (schema, records) = traced(|| (engine.param_schema("access.compute"), engine.param_schema("no.such.command")));
    assert!(schema.0.is_some() && schema.1.is_none());
    let lookups: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::Engine::param_schema").collect();
    assert_eq!(lookups.len(), 2);
    assert_eq!(lookups[0]["output"], json!({"properties": 12, "required": 2}));
    assert_eq!(lookups[0]["input"]["namespace"], "access");
    assert_eq!(lookups[1]["error_class"], "not_described");
    let generated = records.iter().find(|record| record["function"] == "engine::params::schema_of").unwrap();
    assert_eq!(generated["output"], json!({"properties": 12, "required": 2}));
}

#[test]
fn command_info_takes_required_parameters_from_an_object_schema_only() {
    let schema = Engine::new().param_schema("kernel.state").unwrap();
    let (infos, records) = traced(|| {
        (
            stkcraft_knowledge::CommandInfo::new("kernel.state", "SPK State", "kernel").with_param_schema(schema.clone()),
            stkcraft_knowledge::CommandInfo::new("kernel.state", "SPK State", "kernel").with_param_schema(json!("not a schema")),
        )
    });
    assert_eq!(infos.0.required_params, ["target", "et"]);
    assert_eq!(infos.0.param_schema.as_ref(), Some(&schema));
    assert!(infos.1.required_params.is_empty() && infos.1.param_schema.is_none());
    let attached: Vec<&Value> = records.iter().filter(|record| record["function"] == "knowledge::CommandInfo::with_param_schema").collect();
    assert_eq!(attached[0], &json!({"function": "knowledge::CommandInfo::with_param_schema", "input": {"properties": 4}, "output": {"required": 2}}));
    assert_eq!(attached[1]["error_class"], "not_an_object");
    assert!(!serde_json::to_string(&records).unwrap().contains("SPK State"));
}

/// The schema helpers and the declaration constructor trace counts and the struct name only.
#[test]
fn schema_helpers_and_declarations_trace_counts_only() {
    let schema = Engine::new().param_schema("kernel.state").unwrap();
    let ((properties, required, empty_properties, empty_required, declared), records) = traced(|| {
        (
            params::property_count(&schema),
            params::required_keys(&schema),
            params::property_count(&json!("no schema")),
            params::required_keys(&json!({"type": "object"})),
            params::spec::<params::KernelState>(),
        )
    });
    assert_eq!((properties, required.len(), empty_properties, empty_required.len()), (4, 2, 0, 0));
    assert!((declared.check)(&json!({"target": 1, "et": 0.0})).is_ok());
    let counts: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::params::property_count").collect();
    assert_eq!(counts[0], &json!({"function": "engine::params::property_count", "input": {"has_properties": true}, "output": {"properties": 4}}));
    assert_eq!(counts[1]["input"]["has_properties"], false);
    let keys: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::params::required_keys").collect();
    assert_eq!(keys[0]["output"]["required"], 2);
    assert_eq!(keys[1]["input"]["has_required"], false);
    let spec = records.iter().find(|record| record["function"] == "engine::params::spec").unwrap();
    assert_eq!(spec["output"]["params_type"], "KernelState");
    assert!(!serde_json::to_string(&records).unwrap().contains("\"target\""), "key names are not traced");
}

#[test]
fn interval_timing_traces_record_ticks_and_resolution_failures() {
    use stkcraft_report::intervals::{combine, combine_at_least};
    let (_, logs) = traced(|| {
        let range = (-1., 1.);
        assert!(combine(range, &[&[range]]).is_ok());
        assert!(combine(range, &[&[(0., 1e-15)]]).is_err());
        assert!(stkcraft_report::intervals::Series::from_windows(vec![(1., 1.)]).is_err());
        assert!(combine_at_least(range, &[(9, &[range])], 1).is_ok());
        assert!(combine_at_least(range, &[(9, &[range])], 2).is_err());
    });
    for name in [
        "report::intervals::Series::from_windows",
        "mathlib::access::accumulate_interval_ns",
        "report::intervals::sweep",
        "report::intervals::combine",
        "report::intervals::combine_at_least",
    ] {
        let named = |v: &&Value| v["function"] == name && v["input"]["time_scale"] == "TAI";
        assert!(logs.iter().filter(named).any(|v| v["error"].is_string()), "{name} error");
        assert!(logs.iter().filter(named).any(|v| v["output"].to_string().contains("120000000000")), "{name} ns");
    }
}

#[path = "../../../../tests/support/timeline_replay.rs"]
mod timeline_replay;

fn clipped_timeline() -> (Engine, Vec<u8>) {
    let replay = timeline_replay::solve(timeline_replay::Case::Clip).unwrap();
    (replay.engine, replay.encoded)
}

#[test]
#[ignore = "requires the P2az ISS clip project, XML OEM, P2ay archive and pinned IERS A"]
fn real_gap_extrema_accepts_only_matching_full_lane_requests() {
    use sha2::{Digest, Sha256};
    use stkcraft_compute_api::timeline::durations::{checked_gap_extrema, checked_interval_extrema};
    let (mut engine, bytes) = clipped_timeline();
    let before = fingerprint(&engine);
    let args = json!({"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true,"includeGapExtrema":true});
    let (_, log) = traced(|| {
        let mut result = engine.execute("timeline.compute", &args).unwrap();
        let body = serde_json::to_vec(&result).unwrap();
        let pin = format!("{:x}", Sha256::digest(&body));
        let index = checked_gap_extrema(&body, &pin, &args).unwrap();
        assert_eq!(index["any"]["count"], 0);
        assert_eq!(index["any"]["intervalCount"], 1);
        assert_eq!(index["gaps"]["intervalCount"], 0);
        assert_eq!(index["all"].get("shortest"), Some(&Value::Null));
        assert!(checked_interval_extrema(&body, &pin, &args).is_none());
        let mut off = args.clone();
        off["includeGapExtrema"] = json!(false);
        assert!(checked_gap_extrema(&body, &pin, &off).is_none());
        assert_eq!(result["intervalReport"].as_object_mut().unwrap().remove("gapExtrema"), Some(index));
        assert!(serde_json::to_vec(&result).unwrap() == bytes);
        assert!(serde_json::to_vec(&engine.execute("timeline.compute", &off).unwrap()).unwrap() == bytes);
        for (key, value) in [("includeTransitions", json!(false)), ("includeGapExtrema", json!("private-input")), ("includeGapExtrema", Value::Null)]
        {
            let mut bad = args.clone();
            bad[key] = value;
            assert!(engine.execute("timeline.compute", &bad).is_err());
            assert!(checked_gap_extrema(&body, &pin, &bad).is_none());
        }
    });
    for error in [true, false] {
        assert!(log.iter().any(|v| v["function"] == "compute_api::durations::checked_gap_extrema" && v["error"] == error));
    }
    assert!(log.iter().any(|v| v["function"] == "engine::cmd_timeline_compute" && v["output"]["gap_extrema_sha256"].is_string()));
    assert!(!serde_json::to_string(&log).unwrap().contains("private-input"));
    assert_eq!(before, fingerprint(&engine));
}

#[test]
#[ignore = "requires the P2az ISS clip project, XML OEM, P2ay archive and pinned IERS A"]
fn real_interval_extrema_are_optional_and_bound_to_the_request() {
    use sha2::{Digest, Sha256};
    use stkcraft_compute_api::timeline::durations::{checked_durations, checked_interval_extrema};
    let (mut engine, bytes) = clipped_timeline();
    let before = fingerprint(&engine);
    let args = json!({"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true,"includeIntervalExtrema":true});
    let (_, log) = traced(|| {
        let mut reply = engine.execute("timeline.compute", &args).unwrap();
        let encoded = serde_json::to_vec(&reply).unwrap();
        let pin = format!("{:x}", Sha256::digest(&encoded));
        let stats = checked_interval_extrema(&encoded, &pin, &args).unwrap();
        assert_eq!(stats["all"]["shortest"]["durationNs"], "41257781982");
        assert_eq!(stats["sources"][1]["span"], stats["all"]["span"]);
        assert!(stats["gaps"]["longest"].is_null());
        let mut off = args.clone();
        off["includeIntervalExtrema"] = json!(false);
        assert!(serde_json::to_vec(&engine.execute("timeline.compute", &off).unwrap()).unwrap() == bytes);
        assert!(checked_interval_extrema(&encoded, &pin, &off).is_none());
        assert!(checked_interval_extrema(&bytes, &format!("{:x}", Sha256::digest(&bytes)), &args).is_none());
        for (key, value) in
            [("includeIntervalExtrema", json!("private-input")), ("includeTransitions", json!(false)), ("includeIntervalExtrema", Value::Null)]
        {
            let mut bad = args.clone();
            bad[key] = value;
            assert!(engine.execute("timeline.compute", &bad).is_err());
            assert!(checked_interval_extrema(&encoded, &pin, &bad).is_none());
        }
        for pointer in [
            "/all/longest/number",
            "/sources/1/shortest/durationNs",
            "/gaps/span",
            "/any/interiorGapNs",
            "/coincidence/contextSha256",
            "/evidence/proofSha256",
        ] {
            let mut altered = reply.clone();
            let index = &mut altered["intervalReport"]["intervalExtrema"];
            *index.pointer_mut(pointer).unwrap() = json!("private-input");
            index.as_object_mut().unwrap().remove("contextSha256");
            index.sort_all_objects();
            index["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(index).unwrap())));
            let raw = serde_json::to_vec(&altered).unwrap();
            let digest = format!("{:x}", Sha256::digest(&raw));
            assert!(checked_durations(&raw, &digest).is_none());
            assert!(checked_interval_extrema(&raw, &digest, &args).is_none());
        }
        assert_eq!(reply["intervalReport"].as_object_mut().unwrap().remove("intervalExtrema"), Some(stats));
        assert!(serde_json::to_vec(&reply).unwrap() == bytes);
    });
    for error in [true, false] {
        assert!(log.iter().any(|r| r["function"] == "compute_api::durations::checked_interval_extrema" && r["error"] == error));
    }
    assert!(log.iter().any(|r| r["function"] == "engine::cmd_timeline_compute" && r["output"]["extrema_sha256"].is_string()));
    assert!(!serde_json::to_string(&log).unwrap().contains("private-input"));
    assert_eq!(before, fingerprint(&engine));
}

#[test]
#[ignore = "requires the P2az ISS clip project, XML OEM, P2ay archive and pinned IERS A"]
fn real_fixed_time_offset_keeps_the_original_solve() {
    let (mut engine, bytes) = clipped_timeline();
    let raw: Value = serde_json::from_slice(&bytes).unwrap();
    let before = fingerprint(&engine);
    let args = json!({"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true,
        "expectedSourceSetSha256":raw["intervalReport"]["sourceSetSha256"],"offsetSource":1,"timeOffsetNs":"0"});
    let (_, log) = traced(|| {
        let mut reply = engine.execute("timeline.compute", &args).unwrap();
        let schedule = reply["intervalReport"].as_object_mut().unwrap().remove("fixedTimeOffset").unwrap();
        assert_eq!(schedule["sourceSetSha256"], args["expectedSourceSetSha256"]);
        assert_eq!(schedule["timeOffsetNs"], "0");
        assert_eq!(schedule["scope"], "scheduleOnly");
        assert_eq!(schedule["totalNs"], raw["intervalReport"]["sources"][0]["totalNs"]);
        assert!(serde_json::to_vec(&reply).unwrap() == bytes);
        for (key, v) in [
            ("offsetSource", json!(5)),
            ("timeOffsetNs", json!("+1")),
            ("timeOffsetNs", json!("-0")),
            ("timeOffsetNs", json!(1)),
            ("timeOffsetNs", json!(i128::MAX.to_string())),
            ("includeTransitions", json!(false)),
            ("expectedSourceSetSha256", json!("d30e3d7d0deef6f14ac139eba3079c8e69bff3ad6828125314b4b7ec9f9a48fa")),
        ] {
            let mut bad = args.clone();
            bad[key] = v;
            assert!(engine.execute("timeline.compute", &bad).is_err(), "{key}");
        }
        for key in ["offsetSource", "timeOffsetNs", "includeTransitions", "expectedSourceSetSha256"] {
            let mut bad = args.clone();
            bad.as_object_mut().unwrap().remove(key);
            assert!(engine.execute("timeline.compute", &bad).is_err(), "{key}");
        }
    });
    assert_eq!(before, fingerprint(&engine));
    let traced = |v: &&Value| v["function"] == "engine::cmd_timeline_compute";
    assert!(log.iter().filter(traced).any(|v| v["input"]["offset_source"] == 1 && v["output"]["offset_sha256"].is_string()));
    assert!(log.iter().filter(traced).any(|v| v["error"].is_string()));
}

#[test]
#[ignore = "requires the P2az ISS clip project, XML OEM, IERS A and P2bp response"]
fn real_source_difference_is_independent_of_filtered_lanes() {
    use sha2::{Digest, Sha256};
    let timeline_replay::Recomputed { mut engine, args: request, current, encoded: bytes, digest } =
        timeline_replay::solve(timeline_replay::Case::ClipDifference).unwrap();
    let before = fingerprint(&engine);
    let hash = request["expectedSourceSetSha256"].as_str().unwrap();
    let expected = intervals::checked_difference(&bytes, digest, &request).unwrap();
    assert_eq!(current["intervalReport"]["difference"], expected);
    let mut stale = request.clone();
    stale["expectedSourceSetSha256"] = json!("9ea3265261a78985b6fd8c4f605db069cdd238bb647c6884c691c01daf2ea752");
    assert!(intervals::checked_difference(&bytes, digest, &stale).is_none());
    let (_, log) = traced(|| {
        let mut args = request.clone();
        args["minimumDurationNs"] = json!("60000000000");
        args["lastIntervals"] = json!(1);
        args["keepGapsAtLeastNs"] = json!("5143532409668");
        let data = engine.execute("timeline.compute", &args).unwrap();
        assert_eq!(data["intervalReport"]["difference"], expected);
        let encoded = serde_json::to_vec(&data).unwrap();
        let pin = format!("{:x}", Sha256::digest(&encoded));
        assert_eq!(intervals::checked_difference(&encoded, &pin, &args), Some(expected.clone()));
        assert_eq!(intervals::checked_grouping(&encoded, &pin, &args, hash), Some(data["intervalReport"]["gapGrouping"].clone()));
        assert!(intervals::checked_difference(&encoded, &pin, &request).is_none());
        for (key, value) in [
            ("leftSource", json!(5)),
            ("rightSource", json!(1)),
            ("includeTransitions", json!(false)),
            ("expectedSourceSetSha256", json!("untrusted")),
            ("expectedSourceSetSha256", json!(pin)),
        ] {
            let mut bad = request.clone();
            bad[key] = value;
            assert!(engine.execute("timeline.compute", &bad).is_err());
        }
    });
    assert_eq!(before, fingerprint(&engine));
    let logs = log.iter().filter(|v| v["function"] == "engine::cmd_timeline_compute").collect::<Vec<_>>();
    assert!(logs.iter().any(|v| v["output"]["difference_sha256"] == expected["contextSha256"]));
    assert!(logs.iter().any(|v| v["error"].is_string() && v["input"]["has_source_pin"] == true));
    assert!(!serde_json::to_string(&logs).unwrap().contains("untrusted"));
}

#[test]
fn object_accessors_trace_each_result_without_display_names() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    let scene = engine.require_scenario_mut().unwrap();
    scene.set_constellation("UnloggedNetwork", vec![], true).unwrap();
    let objects = scene.objects();
    let (_, log) = traced(|| {
        assert_eq!(scene.objects().len(), scene.total_objects());
        assert!(scene.object("UnloggedNetwork").is_some());
        assert!(scene.object("UnloggedMissing").is_none());
        for &o in &objects {
            let _ = (o.name(), o.kind(), o.parent(), o.color());
        }
    });
    assert!(log.iter().any(|v| v["function"] == "scenario::Scenario::object" && v["output"]["found"] == false));
    assert!(log.iter().any(|v| v["function"] == "scenario::Scenario::object" && v["output"]["found"] == true));
    for key in ["objects", "total_objects"] {
        assert!(log.iter().any(|v| v["function"] == format!("scenario::Scenario::{key}") && v["output"]["count"] == objects.len()));
    }
    for o in objects {
        for (key, expected) in [
            ("name", json!({"name_bytes":o.name().len()})),
            ("kind", json!({"kind":o.kind().as_str()})),
            ("parent", json!({"has_parent":o.parent().is_some(),"parent_bytes":o.parent().map(str::len)})),
            ("color", json!({"rgb":o.color()})),
        ] {
            let mut events = log.iter().filter(|v| v["function"] == format!("scenario::ObjectRef::{key}") && v["input"]["object_id"] == o.id());
            assert_eq!(events.next().map(|v| &v["output"]), Some(&expected), "{key}");
            assert!(events.next().is_none());
        }
    }
    let text = serde_json::to_string(&log).unwrap();
    for name in ["Unlogged", ISS, GPS, "Goldstone", "Madrid", "Target-A"] {
        assert!(!text.contains(name));
    }
    let group = scene.object("UnloggedNetwork").unwrap();
    let (_, repeated) = traced(|| {
        for _ in 0..=stkcraft_trace::MAX_RECORDS_PER_FUNCTION {
            let _ = (group.name(), group.kind(), group.parent(), group.color());
        }
    });
    for key in ["name", "kind", "parent", "color"] {
        assert_eq!(
            repeated.iter().filter(|v| v["function"] == format!("scenario::ObjectRef::{key}")).count(),
            stkcraft_trace::MAX_RECORDS_PER_FUNCTION as usize
        );
    }
}

#[test]
fn chain_traces_distinguish_failures_without_names() {
    let mut e = sample();
    e.execute("scenario.set", &json!({"startMinutes":96,"stopMinutes":106})).unwrap();
    let s = e.require_scenario().unwrap();
    let (a, b) = (s.object(ISS).unwrap().id(), s.object(GPS).unwrap().id());
    let name = "PrivateRelay";
    let edit = json!({"name":name,"definition":{"startId":a,"endId":b,"connections":[{"fromId":a,"toId":b,"filters":{"los":true}}]}});
    let (_, log) = traced(|| {
        e.execute("object.create.chain", &edit).unwrap();
        assert!(e.execute("object.create.chain", &edit).is_err());
        e.execute("chain.set", &edit).unwrap();
        assert!(e.execute("chain.set", &json!({"name":name,"definition":null})).is_err());
        let mut reply = e.execute("chain.access", &json!({"name":name,"durationOrder":"longest"})).unwrap();
        let mut sampled = e.execute("chain.access", &json!({"name":name,"durationOrder":"longest","sampleStepNs":"60000000000"})).unwrap();
        let ObjectRef::Chain(chain) = e.require_scenario().unwrap().object(name).unwrap() else { panic!("missing chain") };
        use crate::intervals::{DurationOrder, checked_chain_route};
        checked_chain_route(chain, &reply, DurationOrder::Longest).unwrap();
        use crate::intervals::{StrandGrid, checked_chain_analysis};
        let grid = StrandGrid { step_ns: 60_000_000_000, include_edges: false };
        checked_chain_analysis(chain, &sampled, DurationOrder::Longest, Some(grid)).unwrap();
        assert!(checked_chain_route(chain, &sampled, DurationOrder::Longest).is_err());
        assert!(checked_chain_analysis(chain, &sampled, DurationOrder::Longest, Some(StrandGrid { include_edges: true, ..grid })).is_err());
        sampled["chain"]["sampling"]["samples"][0]["segmentNumber"] = json!(999);
        assert!(checked_chain_analysis(chain, &sampled, DurationOrder::Longest, Some(grid)).is_err());
        assert!(checked_chain_analysis(chain, &sampled, DurationOrder::Longest, Some(StrandGrid { step_ns: 0, ..grid })).is_err());
        stkcraft_report::intervals::route_by_duration((0., 1.), &[&[]], DurationOrder::Longest).unwrap();
        assert!(stkcraft_report::intervals::route_by_duration((0., 1.), &[], DurationOrder::Longest).is_err());
        let total = reply["chain"]["routing"]["totalNs"].take();
        reply["chain"]["routing"]["totalNs"] = json!("forged");
        assert!(checked_chain_route(chain, &reply, DurationOrder::Longest).is_err());
        reply["chain"]["routing"]["totalNs"] = total;
        let epoch = reply["intervalReport"]["epochTai"].clone();
        reply["intervalReport"]["epochTai"]["nanoseconds"] = json!(1_000_000_000);
        assert!(checked_chain_route(chain, &reply, DurationOrder::Longest).is_err());
        reply["intervalReport"]["epochTai"] = epoch;
        reply["tracks"] = json!([]);
        assert!(checked_chain_route(chain, &reply, DurationOrder::Longest).is_err());
        assert!(e.execute("chain.access", &json!({"name":name,"includeTransitions":0})).is_err());
    });
    let history: Vec<_> = log.iter().filter(|row| row["function"] == "engine::is_history_mutation").collect();
    assert!(history.iter().any(|row| row["input"]["command"] == "chain.set" && row["output"]["mutation"] == true));
    assert!(history.iter().any(|row| row["input"]["command"].is_null() && row["output"]["mutation"] == false));
    for id in [
        "engine::cmd_create_chain",
        "engine::cmd_set_chain",
        "engine::cmd_chain_access",
        "report::chain::project_chain",
        "engine::intervals::checked_chain_route",
        "engine::intervals::checked_chain_analysis",
        "report::intervals::analyze_duration",
        "report::intervals::sampling::evaluate",
        "report::intervals::route_by_duration",
    ] {
        let events = log.iter().filter(|e| e["function"] == id).collect::<Vec<_>>();
        assert!(events.iter().any(|e| e["error"].is_null()), "{id}");
        assert!(events.iter().any(|e| e["error"].is_string()), "{id}");
        assert!(!serde_json::to_string(&events).unwrap().contains(name));
    }
    assert!(log.iter().any(|v| v["function"] == "report::chain::routing_json" && v["output"]["sha256"].as_str().is_some_and(|s| s.len() == 64)));
    assert!(log.iter().any(|v| v["function"] == "report::chain::sampling_json" && v["output"]["sha256"].as_str().is_some_and(|s| s.len() == 64)));
}

#[test]
fn constellation_traces_keep_names_private_on_success_and_rejection() {
    let mut e = sample();
    let (a, b) = {
        let scene = e.require_scenario().unwrap();
        (scene.object(ISS).unwrap().id(), scene.object(GPS).unwrap().id())
    };
    let group = "UnloggedGroup";
    let (_, log) = traced(|| {
        let create = json!({"name":group,"memberIds":[a]});
        let access = json!({"name":group,"anchorId":b,"role":"to","restriction":"any"});
        e.execute("object.create.constellation", &create).unwrap();
        assert!(e.execute("object.create.constellation", &create).is_err());
        e.execute("constellation.set", &create).unwrap();
        assert!(e.execute("constellation.set", &json!({"name":group,"memberIds":[a,a]})).is_err());
        e.execute("constellation.access", &access).unwrap();
        assert!(e.execute("constellation.access", &json!({"name":group,"anchorId":a,"role":"to","restriction":"all"})).is_err());
    });
    for name in ["engine::cmd_create_constellation", "engine::cmd_set_constellation", "engine::cmd_constellation_access", "engine::compute_timeline"]
    {
        let events = log.iter().filter(|v| v["function"] == name).collect::<Vec<_>>();
        assert!(events.iter().any(|v| v["error"].is_null()), "{name}");
        assert!(events.iter().any(|v| v["error"].is_string()), "{name}");
        assert!(!serde_json::to_string(&events).unwrap().contains(group));
    }
}

#[test]
fn timeline_traces_are_bounded_to_metadata_on_success_and_failure() {
    let mut engine = sample();
    let scene = engine.require_scenario().unwrap();
    let name = "PrivateViewName";
    let row = json!({"fromId":scene.object(ISS).unwrap().id(),"toId":scene.object(GPS).unwrap().id(),
        "filters":{"los":true},"visible":true,"swatch":0});
    let mut v = json!({"name":name,"tracks":[row],"compact":false,"left":0,"zoomPower":0,"selected":0});
    let (_, logs) = traced(|| {
        engine.execute("timeline.set", &json!({"view":v})).unwrap();
        engine.execute("timeline.list", &Value::Null).unwrap();
        v["tracks"][0]["filters"] = json!({"rangeKm":[4,2]});
        assert!(engine.execute("timeline.set", &json!({"view":v})).is_err());
        let anchor = row["fromId"].as_u64().unwrap();
        let reply = engine.execute("timeline.compute", &json!({"name":name,"anchorId":anchor,"minimumObjects":1})).unwrap();
        assert_eq!(reply["intervalReport"]["coincidence"]["anchorRole"], "from");
        assert_eq!(reply["intervalReport"]["coincidence"]["windows"], reply["intervalReport"]["any"]["windows"]);
        assert!(reply["intervalReport"].get("transitions").is_none());
        assert!(reply["intervalReport"].get("durationSelection").is_none());
        assert!(reply["intervalReport"].get("ordinalSelection").is_none());
        // Protocol and state invariants only. Numerical references use pinned ISS archives.
        assert!(reply["intervalReport"].get("gapGrouping").is_none());
        for key in ["keepGapsAtLeastNs", "keepGapsAtMostNs"] {
            let mut grouped = engine.execute("timeline.compute", &json!({"name":name,"anchorId":anchor,"minimumObjects":1,(key):"0"})).unwrap();
            let index = grouped["intervalReport"].as_object_mut().unwrap().remove("gapGrouping").unwrap();
            assert_eq!(index[key], "0");
            assert_eq!(index["sourceSetSha256"], reply["intervalReport"]["sourceSetSha256"]);
            assert_eq!(grouped, reply);
            for bad in [Value::Null, json!(1), json!("01"), json!("340282366920938463463374607431768211456")] {
                assert!(engine.execute("timeline.compute", &json!({"name":name,(key):bad})).is_err());
            }
        }
        assert!(engine.execute("timeline.compute", &json!({"name":name,"keepGapsAtLeastNs":"0","keepGapsAtMostNs":"0"})).is_err());
        for key in ["firstIntervals", "lastIntervals"] {
            let mut sliced = engine.execute("timeline.compute", &json!({"name":name,"anchorId":anchor,"minimumObjects":1,(key):1})).unwrap();
            let index = sliced["intervalReport"].as_object_mut().unwrap().remove("ordinalSelection").unwrap();
            assert_eq!(index[key], 1);
            assert_eq!(index["sourceSetSha256"], reply["intervalReport"]["sourceSetSha256"]);
            assert_eq!(index["coincidence"]["contextSha256"], reply["intervalReport"]["coincidence"]["contextSha256"]);
            assert_eq!(sliced, reply);
        }
        for invalid in [Value::Null, json!(0), json!(20002), json!("2"), json!(1.5), json!(true), json!(-1)] {
            assert!(engine.execute("timeline.compute", &json!({"name":name,"firstIntervals":invalid})).is_err());
        }
        assert!(engine.execute("timeline.compute", &json!({"name":name,"firstIntervals":1,"lastIntervals":1})).is_err());
        let mut selected = engine
            .execute(
                "timeline.compute",
                &json!({"name":name,"anchorId":anchor,"minimumObjects":1,
            "minimumDurationNs":"0","maximumDurationNs":"0"}),
            )
            .unwrap();
        let filtered = selected["intervalReport"].as_object_mut().unwrap().remove("durationSelection").unwrap();
        assert_eq!(selected, reply);
        assert_eq!(filtered["sourceSetSha256"], reply["intervalReport"]["sourceSetSha256"]);
        assert_eq!(filtered["sources"][0]["contextSha256"], reply["tracks"][0]["stateContext"]["access"]["contextSha256"]);
        assert_eq!(filtered["coincidence"]["contextSha256"], reply["intervalReport"]["coincidence"]["contextSha256"]);
        for lane in ["any", "all", "gaps", "coincidence"] {
            assert_eq!(filtered[lane]["numbers"], json!([]));
            assert_eq!(filtered[lane]["totalNs"], "0");
            assert_eq!(filtered[lane]["originalCount"], reply["intervalReport"][lane]["count"]);
        }
        for invalid in [json!(0), json!("00"), Value::Null, json!("-1"), json!("1.0"), json!(" 2"), json!("340282366920938463463374607431768211456")]
        {
            assert!(engine.execute("timeline.compute", &json!({"name":name,"minimumDurationNs":invalid})).is_err());
        }
        assert!(engine.execute("timeline.compute", &json!({"name":name,"minimumDurationNs":"2","maximumDurationNs":"1"})).is_err());
        let mut full =
            engine.execute("timeline.compute", &json!({"name":name,"anchorId":anchor,"minimumObjects":1,"includeTransitions":true})).unwrap();
        let changes = full["intervalReport"].as_object_mut().unwrap().remove("transitions").unwrap();
        assert_eq!(reply, full);
        assert_eq!(changes["sources"][0]["contextSha256"], reply["tracks"][0]["stateContext"]["access"]["contextSha256"]);
        assert!(changes["changes"][0]["before"].is_null());
        assert!(changes["changes"].as_array().unwrap().last().unwrap()["after"].is_null());
        for invalid in [json!(0), json!("true"), Value::Null] {
            assert!(engine.execute("timeline.compute", &json!({"name":name,"includeTransitions":invalid})).is_err());
        }
        assert!(engine.execute("timeline.compute", &json!({"name":name,"anchorId":anchor,"minimumObjects":2})).is_err());
        let ask = json!({"name":name});
        engine.execute("timeline.remove", &ask).unwrap();
        assert!(engine.execute("timeline.compute", &ask).is_err());
        assert!(engine.execute("timeline.remove", &ask).is_err());
    });
    let groups: Vec<_> = logs.iter().filter(|v| v["function"] == "engine::intervals::membership").collect();
    assert!(groups.iter().any(|v| v["output"]["anchor_role"] == "from"));
    assert!(groups.iter().any(|v| v["error"].is_string()));
    for function in [
        "engine::cmd_timeline_set",
        "engine::cmd_timeline_remove",
        "scenario::Scenario::set_timeline_view",
        "scenario::timeline::TimelineView::validate",
    ] {
        let responses: Vec<_> = logs.iter().filter(|v| v["function"] == function).collect();
        assert_eq!(responses.len(), 2, "{function}");
        assert!(responses[0]["error"].is_null() || responses[0]["error"] == false);
        assert!(responses[1]["error"].is_string() || responses[1]["error"] == true);
    }
    assert!(!serde_json::to_string(&logs).unwrap().contains(name));
}

/// `knowledge.status` traces the pack version and counts.
#[test]
fn knowledge_status_traces_version_and_counts() {
    let mut engine = Engine::new();
    let (status, records) = traced(|| engine.execute("knowledge.status", &Value::Null).unwrap());
    let record = records.iter().find(|record| record["function"] == "engine::cmd_knowledge_status").unwrap();
    assert_eq!(record["output"]["described"], status["describedCommands"]);
    assert_eq!(record["output"]["commands"], status["commands"]);
    assert_eq!(record["output"]["knowledge_version"], status["knowledgeVersion"]);
    for function in ["modules::assembly_identity", "engine::knowledge_status"] {
        let entry = records.iter().find(|item| item["function"] == function).unwrap();
        let stamp = if function.starts_with("modules::") { &entry["output"] } else { &entry["output"]["assembly"] };
        assert_eq!(stamp, &status["assembly"]);
        assert_eq!(stamp["workspaceVersion"], env!("CARGO_PKG_VERSION"));
        if function.starts_with("modules::") {
            assert_eq!(entry["error"], false);
        } else {
            assert!(entry["error"].is_null());
        }
    }
}

#[test]
fn range_rate_constraints_reject_ambiguous_units_and_preserve_a_saved_zero_bound() {
    let mut engine = sample();
    let scene = engine.require_scenario().unwrap();
    let row = json!({"fromId":scene.object(ISS).unwrap().id(),"toId":scene.object(GPS).unwrap().id(),
        "filters":{"minRangeRateKmS":-2.,"maxRangeRateKmS":0.},"visible":true,"swatch":0});
    let mut view = json!({"name":"Approach","tracks":[row],"compact":false,"left":0,"zoomPower":0,"selected":0});
    let (_, logs) = traced(|| {
        for bad in [
            json!({"type":"rangeRate"}),
            json!({"type":"rangeRate","minKmS":1.,"maxKmS":0.}),
            json!({"type":"rangeRate","minKmS":null,"maxKmS":0.}),
            json!({"type":"rangeRate","minKm":-2.,"maxKmS":0.}),
            json!({"type":"rangeRate","kind":"range","maxKmS":0.}),
        ] {
            assert!(engine.execute("access.compute", &json!({"from":ISS,"to":GPS,"constraints":[bad]})).is_err());
        }
        engine.execute("timeline.set", &json!({"view":view})).unwrap();
        let before = engine.execute("timeline.list", &json!({})).unwrap();
        view["tracks"][0]["filters"]["minRangeRateKmS"] = json!(2.);
        assert!(engine.execute("timeline.set", &json!({"view":view})).is_err());
        assert_eq!(engine.execute("timeline.list", &json!({})).unwrap(), before);
        let bytes = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        let replay = stkcraft_scenario::Scenario::from_json_bytes(&bytes).unwrap();
        let constraints = replay.timeline_views()[0].tracks[0].filters.constraints();
        assert_eq!(constraints, vec![json!({"type":"rangeRate","minKmS":-2.,"maxKmS":0.})]);
        engine.execute("access.compute", &json!({"from":ISS,"to":GPS,"constraints":constraints,"startMinutes":0.,"stopMinutes":1.})).unwrap();
    });
    let parsed: Vec<_> = logs.iter().filter(|v| v["function"] == "engine::access_constraint").collect();
    assert!(parsed.iter().any(|r| r["error"] == "invalid_params" && r["output"]["parsed"] == false));
    assert!(parsed.iter().any(|r| r["error"].is_null() && r["output"]["range_rate"] == true));
    for ok in [true, false] {
        assert!(logs.iter().any(|r| r["function"] == "scenario::timeline::TrackFilters::valid" && r["output"]["valid"] == ok));
    }
}

#[test]
fn analysis_period_utc_tai_and_signed_minutes_preserve_the_real_leap_second() {
    let mut e = sample();
    let old = e.execute("scenario.info", &json!({})).unwrap();
    let args = json!({"epoch":"2017-01-01T00:00:00Z","startUtc":"2016-12-31T23:59:60.250000001Z","stopUtc":"2017-01-01T00:00:01.250000001Z"});
    let (info, logs) = traced(|| e.execute("scenario.set", &args).unwrap());
    // 6210 calendar days from 2000 UTC plus the five positive steps
    // after that origin (TAI-UTC went from 32 to 37 seconds).
    assert_eq!(info["epochTai"]["seconds"], 6210 * 86400 + 5);
    assert_eq!(info["startTai"], json!({"seconds":536544004,"nanoseconds":250000001}));
    assert_eq!(info["stopTai"], json!({"seconds":536544006,"nanoseconds":250000001}));
    assert_eq!(info["startUtc"], args["startUtc"]);
    assert_eq!(info["stopUtc"], args["stopUtc"]);
    assert_eq!(info["durationMinutes"], 2. / 60.);
    assert_eq!(info["minutes"], info["startMinutes"]);
    assert_eq!(e.current_epoch().unwrap(), e.require_scenario().unwrap().start);
    assert!(logs.iter().any(|r| r["function"] == "engine::cmd_scenario_set" && r["output"]["start_tai"] == info["startTai"] && r["error"].is_null()));
    e.execute("time.set", &json!({"minutes":1.})).unwrap();
    let undo = e.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(undo["info"]["epochTai"], old["epochTai"]);
    assert_eq!(undo["info"]["minutes"], old["startMinutes"]);
    let redo = e.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(redo["info"]["minutes"], info["startMinutes"]);
    for params in [
        json!({"startTai":info["startTai"],"stopTai":info["stopTai"]}),
        json!({"startMinutes":info["startMinutes"],"stopMinutes":info["stopMinutes"]}),
        json!({"startUtc":info["startUtc"],"duration":2./60.}),
    ] {
        let again = e.execute("scenario.set", &params).unwrap();
        assert_eq!(again["startTai"], info["startTai"]);
        assert_eq!(again["stopTai"], info["stopTai"]);
    }
    let scene = e.require_scenario().unwrap();
    let restored = stkcraft_scenario::Scenario::from_json_bytes(&scene.to_json_bytes().unwrap()).unwrap();
    assert_eq!((restored.epoch, restored.start, restored.stop), (scene.epoch, scene.start, scene.stop));
}

#[test]
fn analysis_period_failure_is_atomic_and_keeps_legacy_edits() {
    let mut e = sample();
    let setup = json!({"epoch":"2027-05-20T00:00:00Z","startUtc":"2027-05-19T23:59:59Z","stopUtc":"2027-05-20T00:00:01Z"});
    let info = e.execute("scenario.set", &setup).unwrap();
    assert_eq!(info["durationMinutes"], 2. / 60.);
    assert_eq!(info["startMinutes"], -1. / 60.);
    e.execute("time.set", &json!({"minutes":0.})).unwrap();
    let before = e.execute("scenario.info", &json!({})).unwrap();
    let depths = (e.undo_len(), e.redo_len());
    let revision = e.scene_revision();
    for params in [
        json!({"epoch":"2027-05-20T00:00:00.1234567891Z","startMinutes":0,"stopMinutes":2}),
        json!({"startMinutes":1.}),
        json!({"stopUtc":info["stopUtc"]}),
        json!({"startTai":info["startTai"],"stopMinutes":2.}),
        json!({"startUtc":info["startUtc"],"stopUtc":info["stopUtc"],"durationMinutes":10.}),
        json!({"startMinutes":0,"stopMinutes":1,"startUtc":info["startUtc"]}),
        json!({"startUtc":"2027-05-19T23:59:60Z","stopUtc":info["stopUtc"]}),
        json!({"startUtc":info["startUtc"],"stopUtc":"2027-12-31T23:59:60Z"}),
        json!({"startUtc":"2027-05-19T23:59:59.1234567891Z","stopUtc":info["stopUtc"]}),
        json!({"startUtc":"2027-05-19T23:59:59","stopUtc":info["stopUtc"]}),
        json!({"startTai":0,"stopTai":info["stopTai"]}),
        json!({"startTai":{"seconds":0,"nanoseconds":1_000_000_000},"stopTai":info["stopTai"]}),
        json!({"startMinutes":null,"stopMinutes":2}),
        json!({"startMinutes":"0","stopMinutes":2}),
        json!({"startMinutes":0,"duration":0}),
        json!({"startMinutes":0,"stopMinutes":1e-13}),
        json!({"startMinutes":2,"stopMinutes":1,"name":"PRIVATE","epoch":"2017-01-01T00:00:00Z"}),
        json!({"startMinutes":0,"stopMinutes":1e306}),
        json!({"startMinutes":0,"stopMinutes":0}),
        json!({"epoch":"2000-01-01T00:00:00Z","startUtc":"2027-05-19T23:59:59.000000001Z","stopUtc":info["stopUtc"]}),
    ] {
        let (res, logs) = traced(|| e.execute("scenario.set", &params));
        assert!(res.is_err(), "{params}");
        assert!(logs.iter().any(|r| r["function"] == "engine::cmd_scenario_set" && r["error"].is_string()), "{params}");
        assert!(!format!("{logs:?}").contains("PRIVATE"));
        assert_eq!(e.execute("scenario.info", &json!({})).unwrap(), before);
        assert_eq!(depths, (e.undo_len(), e.redo_len()));
        assert_eq!(e.scene_revision(), revision);
    }
    let moved = e.execute("scenario.set", &json!({"epoch":"2027-05-20T00:01:00Z"})).unwrap();
    assert_eq!(moved["startTai"], info["startTai"]);
    assert_eq!(moved["stopTai"], info["stopTai"]);
    assert_eq!(moved["minutes"], 0.);
    let duration = e.execute("scenario.set", &json!({"duration":0.})).unwrap();
    assert_eq!(duration["startTai"], duration["stopTai"]);
}

#[test]
fn analysis_period_reply_describes_committed_history() {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"Period"})).unwrap();
    for stop in [1., 2.] {
        let reply = e.execute("scenario.set", &json!({"startMinutes":0,"stopMinutes":stop})).unwrap();
        assert_eq!(reply["canUndo"], true);
        assert_eq!(reply["canRedo"], false);
        assert_eq!(reply, e.execute("scenario.info", &json!({})).unwrap());
        e.execute("edit.undo", &json!({})).unwrap();
        assert!(e.can_redo());
    }
}
