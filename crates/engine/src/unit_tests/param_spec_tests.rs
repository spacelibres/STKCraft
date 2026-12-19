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
    assert_eq!(engine.commands().len(), 60);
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
    assert_eq!(status["describedCommands"], 60);
    let pack = engine.knowledge_pack().unwrap();
    let command = |id: &str| pack.commands.iter().find(|command| command.id == id).unwrap();
    assert_eq!(command("access.compute").required_params, ["from", "to"]);
    assert_eq!(command("kernel.state").required_params, ["target", "et"]);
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
    assert_eq!(lookups[0]["output"], json!({"properties": 11, "required": 2}));
    assert_eq!(lookups[0]["input"]["namespace"], "access");
    assert_eq!(lookups[1]["error_class"], "not_described");
    let generated = records.iter().find(|record| record["function"] == "engine::params::schema_of").unwrap();
    assert_eq!(generated["output"], json!({"properties": 11, "required": 2}));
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
    assert_eq!(attached[0], &json!({"function": "knowledge::CommandInfo::with_param_schema", "input": {"properties": 3}, "output": {"required": 2}}));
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
    assert_eq!((properties, required.len(), empty_properties, empty_required.len()), (3, 2, 0, 0));
    assert!((declared.check)(&json!({"target": 1, "et": 0.0})).is_ok());
    let counts: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::params::property_count").collect();
    assert_eq!(counts[0], &json!({"function": "engine::params::property_count", "input": {"has_properties": true}, "output": {"properties": 3}}));
    assert_eq!(counts[1]["input"]["has_properties"], false);
    let keys: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::params::required_keys").collect();
    assert_eq!(keys[0]["output"]["required"], 2);
    assert_eq!(keys[1]["input"]["has_required"], false);
    let spec = records.iter().find(|record| record["function"] == "engine::params::spec").unwrap();
    assert_eq!(spec["output"]["params_type"], "KernelState");
    assert!(!serde_json::to_string(&records).unwrap().contains("\"target\""), "key names are not traced");
}

/// `knowledge.status` traces the pack version and counts.
#[test]
fn knowledge_status_traces_version_and_counts() {
    let mut engine = Engine::new();
    let (status, records) = traced(|| engine.execute("knowledge.status", &Value::Null).unwrap());
    let record = records.iter().find(|record| record["function"] == "engine::cmd_knowledge_status").unwrap();
    assert_eq!(record["output"]["described"], 60);
    assert_eq!(record["output"]["commands"], status["commands"]);
    assert_eq!(record["output"]["knowledge_version"], status["knowledgeVersion"]);
}
