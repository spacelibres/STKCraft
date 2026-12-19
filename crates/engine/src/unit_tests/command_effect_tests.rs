//! Every command declares its effect; read-only commands leave the session as they found it, and
//! the knowledge pack reports exactly the declared effects.
use super::*;
use std::sync::{Arc, Mutex};

const ISS: &str = "ISS (ZARYA)";
const GPS: &str = "GPS BIIR-5";

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

/// Everything a read-only command must leave unchanged.
fn fingerprint(engine: &Engine) -> String {
    format!(
        "{:?}|{}|{:?}|{:?}|{}|{}|{}|{}",
        engine.scenario,
        engine.scenario_revision,
        engine.minutes,
        engine.hidden_objects,
        engine.undo_stack.len(),
        engine.redo_stack.len(),
        engine.kernels.len(),
        engine.standards.is_some()
    )
}

fn spec(engine: &Engine, id: &str) -> CommandSpec {
    engine.commands().iter().find(|spec| spec.id == id).cloned().unwrap_or_else(|| panic!("no command {id}"))
}

#[test]
fn every_command_has_a_unique_id_and_every_effect_is_used() {
    let engine = Engine::new();
    let ids: BTreeSet<&str> = engine.commands().iter().map(|spec| spec.id).collect();
    assert_eq!(ids.len(), engine.commands().len(), "duplicate command ids");
    for effect in [Effect::ReadOnly, Effect::Mutating, Effect::Destructive, Effect::External] {
        assert!(engine.commands().iter().any(|spec| spec.effect == effect), "{effect:?} unused");
        assert_eq!(effect.is_read_only(), effect == Effect::ReadOnly);
    }
    let names: BTreeSet<&str> = [Effect::ReadOnly, Effect::Mutating, Effect::Destructive, Effect::External].map(Effect::as_str).into_iter().collect();
    assert_eq!(names, BTreeSet::from(["read_only", "mutating", "destructive", "external"]));
}

/// Ten commands the old hand-kept list reported as read-only although they change the session,
/// write a file or send data out.
#[test]
fn commands_that_change_or_send_are_never_read_only() {
    let engine = Engine::new();
    for id in [
        "scenario.save",
        "ai.ask",
        "report.generate",
        "report.chart",
        "scenario.demo",
        "scenario.set",
        "satellite.set",
        "object.visible",
        "kernel.bind_gm",
        "oem.reverify",
    ] {
        assert!(!spec(&engine, id).effect.is_read_only(), "{id} must need confirmation");
    }
    assert_eq!(spec(&engine, "ai.ask").effect, Effect::External);
    assert_eq!(spec(&engine, "object.delete").effect, Effect::Destructive);
}

fn representative_params(id: &str) -> Value {
    match id {
        "propagate.track" => json!({"name": ISS, "minutes": 30.0}),
        "satellite.state" | "object.state" | "object.subpoint" => json!({"name": ISS, "minutes": 10.0}),
        "object.info" => json!({"name": ISS}),
        "access.compute" => json!({"from": ISS, "to": GPS, "stopMinutes": 120.0}),
        "kernel.constants" => json!({"body": 399}),
        "kernel.state" => json!({"target": 399, "center": 0, "et": 0.0}),
        "kernel.trajectory" => json!({"target": 399, "center": 0, "startEt": 0.0, "stopEt": 60.0, "stepSeconds": 60.0}),
        "kernel.orientation" => json!({"body": 399, "et": 0.0}),
        "standards.search" => json!({"query": "orbit"}),
        "standards.get" => json!({"path": "missing.txt"}),
        "knowledge.search" => json!({"query": "satellite", "limit": 5}),
        "knowledge.skill" => json!({"id": "Satellite"}),
        _ => json!({}),
    }
}

/// Each read-only command, with no parameters and with representative ones, leaves the scenario,
/// revision, time, visibility, history, kernels and standards mount unchanged, whether it succeeds
/// or is refused; enough calls succeed that the check is not vacuous.
#[test]
fn read_only_commands_leave_the_session_unchanged() {
    let mut engine = sample();
    let read_only: Vec<&'static str> = engine.commands().iter().filter(|spec| spec.effect.is_read_only()).map(|spec| spec.id).collect();
    assert!(read_only.len() >= 20, "{read_only:?}");
    let mut succeeded = 0usize;
    for id in read_only {
        for params in [Value::Null, representative_params(id)] {
            let before = fingerprint(&engine);
            if engine.execute(id, &params).is_ok() {
                succeeded += 1;
            }
            assert_eq!(fingerprint(&engine), before, "{id} with {params} changed the session");
        }
    }
    assert!(succeeded >= 16, "only {succeeded} read-only calls succeeded");
}

/// Skills read back through `knowledge.skill` carry each command's declared effect.
#[test]
fn knowledge_skills_report_the_declared_effect() {
    let mut engine = Engine::new();
    let mut checked = 0usize;
    for object in ["Scenario", "Satellite", "Facility", "Target", "Sensor", "Access"] {
        let skill = engine.execute("knowledge.skill", &json!({"id": object})).unwrap();
        for command in skill["commands"].as_array().unwrap() {
            let id = command["id"].as_str().unwrap();
            let declared = spec(&engine, id).effect;
            assert_eq!(command["readOnly"].as_bool(), Some(declared.is_read_only()), "{object} {id}");
            assert_eq!(command["effect"].as_str(), Some(declared.as_str()), "{object} {id}");
            checked += 1;
        }
    }
    assert!(checked >= 20, "checked {checked}");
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

#[test]
fn knowledge_catalog_traces_counts_per_declared_effect() {
    let mut engine = Engine::new();
    let count = |engine: &Engine, effect: Effect| engine.commands().iter().filter(|spec| spec.effect == effect).count();
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    engine.execute("knowledge.status", &Value::Null).unwrap();
    drop(guard);
    let records = sink.0.lock().unwrap().clone();
    let catalog: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::knowledge_commands").collect();
    assert!(!catalog.is_empty(), "no engine::knowledge_commands record");
    let record = catalog[0];
    assert_eq!(record["input"]["commands"].as_u64(), Some(engine.commands().len() as u64));
    for effect in [Effect::ReadOnly, Effect::Mutating, Effect::Destructive, Effect::External] {
        assert_eq!(record["output"][effect.as_str()].as_u64(), Some(count(&engine, effect) as u64), "{effect:?}");
    }
    // The trace keeps at most MAX_RECORDS_PER_FUNCTION results per function and scope, then reports
    // the rest once as `suppressed`; together they cover every command.
    let limit = stkcraft_trace::MAX_RECORDS_PER_FUNCTION as usize;
    let set: Vec<&Value> = records.iter().filter(|record| record["function"] == "knowledge::CommandInfo::with_effect").collect();
    assert_eq!(set.len(), engine.commands().len().min(limit));
    let suppressed = records.iter().find_map(|record| record["suppressed"]["knowledge::CommandInfo::with_effect"].as_u64()).unwrap_or(0);
    assert_eq!(set.len() as u64 + suppressed, engine.commands().len() as u64);
    assert!(set.iter().all(|record| record["output"]["read_only"] == (record["input"]["effect"] == "read_only")));
    assert!(records.iter().all(|record| !record.to_string().contains("Ask AI")), "labels are not traced");
}

/// `with_effect` traces the effect name in and the read-only flag out, for both outcomes.
#[test]
fn with_effect_traces_read_only_and_confirmation_outcomes() {
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let external = stkcraft_knowledge::CommandInfo::new("ai.ask", "Ask AI", "ai").with_effect(Effect::External.as_str());
    let read_only = stkcraft_knowledge::CommandInfo::new("time.now", "Now", "time").with_effect(Effect::ReadOnly.as_str());
    drop(guard);
    assert!(!external.read_only);
    assert!(read_only.read_only);
    let records = sink.0.lock().unwrap().clone();
    let set: Vec<&Value> = records.iter().filter(|record| record["function"] == "knowledge::CommandInfo::with_effect").collect();
    assert_eq!(set.len(), 2);
    assert_eq!(set[0]["input"]["effect"], "external");
    assert_eq!(set[0]["output"]["read_only"], false);
    assert_eq!(set[1]["input"]["effect"], "read_only");
    assert_eq!(set[1]["output"]["read_only"], true);
    assert!(
        records.iter().all(|record| !record.to_string().contains("Ask AI") && !record.to_string().contains("ai.ask")),
        "ids and labels are not traced"
    );
}

/// `Engine::new` traces the registered command count and the count per declared effect.
#[test]
fn engine_new_traces_command_counts_per_effect() {
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let engine = Engine::new();
    drop(guard);
    let records = sink.0.lock().unwrap().clone();
    let record = records.iter().find(|record| record["function"] == "engine::Engine::new").expect("no engine::Engine::new record");
    assert_eq!(record["output"]["commands"].as_u64(), Some(engine.commands().len() as u64));
    for effect in [Effect::ReadOnly, Effect::Mutating, Effect::Destructive, Effect::External] {
        let expected = engine.commands().iter().filter(|spec| spec.effect == effect).count() as u64;
        assert_eq!(record["output"][effect.as_str()].as_u64(), Some(expected), "{effect:?}");
    }
}

/// Pack generation traces counts on success and only the error class on rejection.
#[test]
fn knowledge_pack_generation_traces_counts_or_error_class() {
    let mut engine = Engine::new();
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    engine.execute("knowledge.status", &Value::Null).unwrap();
    let duplicate = stkcraft_knowledge::CommandInfo::new("secret.cmd", "Secret Label", "secret");
    let zero = stkcraft_knowledge::KnowledgePack::generate(&[], &[], &[], 0).unwrap_err();
    let twice = stkcraft_knowledge::KnowledgePack::generate(&[duplicate.clone(), duplicate], &[], &[], 1).unwrap_err();
    drop(guard);
    assert_eq!((zero.class(), twice.class()), ("invalid_version", "duplicate_command"));
    let records = sink.0.lock().unwrap().clone();
    let generated: Vec<&Value> = records.iter().filter(|record| record["function"] == "knowledge::KnowledgePack::generate_with").collect();
    assert_eq!(generated.len(), 3, "{generated:?}");
    let success = generated.iter().find(|record| record.get("output").is_some()).expect("no successful generation");
    assert_eq!(success["output"]["skills"].as_u64(), Some(12));
    assert_eq!(success["output"]["commands"].as_u64(), Some(engine.commands().len() as u64));
    let read_only = engine.commands().iter().filter(|spec| spec.effect.is_read_only()).count() as u64;
    assert_eq!(success["output"]["read_only_commands"].as_u64(), Some(read_only));
    let classes: Vec<&str> = generated.iter().filter_map(|record| record["error_class"].as_str()).collect();
    assert_eq!(classes, ["invalid_version", "duplicate_command"]);
    assert!(
        generated.iter().all(|record| !record.to_string().contains("secret") && !record.to_string().contains("Secret")),
        "ids and labels are not traced"
    );
}
