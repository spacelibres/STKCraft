//! Every command declares its effect; read-only commands leave the session as they found it, and
//! the knowledge pack reports exactly the declared effects.
use super::*;
use std::sync::{Arc, Mutex};

const ISS: &str = "ISS (ZARYA)";
const GPS: &str = "GPS BIIR-5";

#[test]
fn exact_formula_search_distinguishes_scoped_evidence_from_algorithm_status() {
    let mut engine = Engine::new();
    let status = engine.execute("knowledge.status", &Value::Null).unwrap();
    assert_eq!(
        status["verification"],
        json!({"scopedTheorems":stkcraft_mathlib::formulas::catalog_len(),"certifiedOutputs":6,"provedAlgorithms":0,"inventoryComplete":false})
    );
    let records = stkcraft_mathlib::evidence::records().unwrap();
    for record in &records {
        let data = engine.execute("knowledge.search", &json!({"query":record.formula_id,"limit":1})).unwrap();
        assert_eq!(data["formula"]["id"], record.formula_id);
        let evidence = &data["formula"]["evidence"];
        assert_eq!(evidence["algorithmStatus"], "unproved");
        assert_eq!(evidence["scopedProof"], json!(record));
        if record.formula_id == "access.interval.accumulate" {
            let machine = &evidence["fixedWidthModel"];
            assert_eq!(machine["theorem"], "Stkcraft.interval_u128");
            assert_eq!(machine["formulaInputsSha256"], record.inputs_sha256);
            assert_eq!(machine["rustCorrespondence"], "unverified");
            assert_eq!(machine["modelStatus"], "proved");
            assert_eq!(machine["algorithmStatus"], "unproved");
            assert_eq!(machine["leanVersion"], record.lean_version);
            assert_eq!(machine["mathlibRev"], record.mathlib_rev);
            assert_eq!(machine["proofSha256"].as_str().unwrap().len(), 64);
            assert_eq!(machine["rustSourceSha256"].as_str().unwrap().len(), 64);
            let audit = &evidence["timelineAudit"];
            let gaps = &audit["gapExtrema"];
            assert_eq!(gaps["theorem"], "Stkcraft.gap_extrema");
            assert_eq!(gaps["proofSha256"], stkcraft_compute_api::timeline::GAP_EXTREMA_PROOF_SHA256);
            assert_eq!(gaps["rustSourceSha256"], stkcraft_compute_api::timeline::GAP_EXTREMA_RUST_SHA256);
            assert_eq!(gaps["includesScenarioMargins"], false);
            assert_eq!(gaps["positiveOnly"], true);
            let extrema = &audit["intervalExtrema"];
            assert_eq!(extrema["theorem"], "Stkcraft.interval_extrema");
            assert_eq!(extrema["proofSha256"], stkcraft_compute_api::timeline::EXTREMA_PROOF_SHA256);
            assert_eq!(extrema["rustSourceSha256"], stkcraft_compute_api::timeline::EXTREMA_RUST_SHA256);
            assert_eq!(extrema["tieBreak"], "first");
            assert_eq!(extrema["usesDisplayFilters"], false);
            let schedule = &audit["fixedTimeOffset"];
            assert_eq!(schedule["theorem"], "Stkcraft.fixed_time_offset");
            assert_eq!(schedule["proofSha256"], stkcraft_compute_api::timeline::OFFSET_PROOF_SHA256);
            assert_eq!(schedule["rustSourceSha256"], stkcraft_compute_api::timeline::OFFSET_RUST_SHA256);
            assert_eq!(schedule["scope"], "scheduleOnly");
            assert_eq!(schedule["affectsCoverage"], false);
            assert_eq!(schedule["operands"], json!(["offsetSource", "timeOffsetNs", "expectedSourceSetSha256"]));
            let pair = &audit["difference"];
            assert_eq!(pair["theorem"], "Stkcraft.pair_difference");
            assert_eq!(pair["proofSha256"], stkcraft_compute_api::timeline::PAIR_PROOF_SHA256);
            assert_eq!(pair["rustSourceSha256"], stkcraft_compute_api::timeline::PAIR_RUST_SHA256);
            assert_eq!(pair["mathlibRev"], record.mathlib_rev);
            assert_eq!(pair["returnPath"], "intervalReport.difference");
            assert_eq!(pair["operands"], json!(["leftSource", "rightSource", "expectedSourceSetSha256"]));
            assert_eq!(pair["scope"], "reportedIntegerSourceWindowsOnly");
            assert_eq!(pair["algorithmStatus"], "unproved");
            assert_eq!(pair["rustCorrespondence"], "unverified");
            let gaps = &audit["gapGrouping"];
            assert_eq!(gaps["theorem"], "Stkcraft.gap_groups");
            assert_eq!(gaps["proofSha256"], stkcraft_compute_api::timeline::GAP_GROUP_PROOF_SHA256);
            assert_eq!(gaps["rustSourceSha256"], stkcraft_compute_api::timeline::GAP_GROUP_RUST_SHA256);
            assert_eq!(gaps["mathlibRev"], record.mathlib_rev);
            assert_eq!(gaps["scope"], "reportedIntervalsAndGapGroups");
            assert_eq!(gaps["order"], json!(["duration", "ordinal", "grouping"]));
            assert_eq!(gaps["retainBoundary"], json!({"at-least":"gap >= threshold","at-most":"gap <= threshold"}));
            assert_eq!(gaps["ordinalHoles"], "separate");
            assert_eq!(gaps["affectsCoverage"], false);
            assert_eq!(gaps["algorithmStatus"], "unproved");
            assert_eq!(gaps["rustCorrespondence"], "unverified");
            assert_eq!(gaps["exclusiveParameters"], json!(["keepGapsAtLeastNs", "keepGapsAtMostNs"]));
            assert_eq!(gaps["returnPath"], "intervalReport.gapGrouping");
            assert_eq!(gaps["algorithm"], stkcraft_compute_api::timeline::transitions::grouping::ALGORITHM);
            assert!(gaps["offline"].as_str().unwrap().starts_with("cargo xtask lean --groups "));
            let cut = &audit["ordinalSelection"];
            assert_eq!(cut["theorem"], "Stkcraft.ordinal_selection");
            assert_eq!(cut["proofSha256"], stkcraft_compute_api::timeline::ORDINAL_PROOF_SHA256);
            assert_eq!(cut["rustSourceSha256"], stkcraft_compute_api::timeline::ORDINAL_RUST_SHA256);
            assert_eq!(cut["algorithmStatus"], "unproved");
            assert_eq!(cut["rustCorrespondence"], "unverified");
            let filter = &audit["durationSelection"];
            assert_eq!(filter["theorem"], "Stkcraft.duration_selection");
            assert_eq!(filter["proofSha256"], stkcraft_compute_api::timeline::DURATION_PROOF_SHA256);
            assert_eq!(filter["rustSourceSha256"], stkcraft_compute_api::timeline::DURATION_RUST_SHA256);
            assert_eq!(filter["inclusive"], true);
            assert_eq!(filter["algorithmStatus"], "unproved");
            assert_eq!(filter["rustCorrespondence"], "unverified");
            let partition = &audit["partition"];
            assert_eq!(partition["theorem"], "Stkcraft.timeline_partition");
            assert_eq!(partition["boundary"], "[start,stop)");
            assert_eq!(partition["scope"], "reportedAnyAndGapsOnly");
            assert_eq!(partition["proofSha256"].as_str().unwrap().len(), 64);
            assert_eq!(partition["rustSourceSha256"].as_str().unwrap().len(), 64);
            assert_eq!(partition["algorithmStatus"], "unproved");
            assert_eq!(partition["rustCorrespondence"], "unverified");
            assert_eq!(partition["formulaInputsSha256"], record.inputs_sha256);
            assert_eq!(audit["finiteSetLemma"]["proofSha256"], stkcraft_mathlib::TRANSITION_PROOF_SHA256);
            assert_eq!(audit["finiteSetLemma"]["theorem"], "Stkcraft.timeline_group");
            assert_eq!(audit["scope"], "reportedIntegerDurationsOnly");
            assert_eq!(audit["requiresTransitions"], true);
            assert_eq!(audit["registration"], "onDemandOnly");
            assert_eq!(audit["algorithmStatus"], "unproved");
            assert_eq!(audit["rust"], "stkcraft_compute_api::timeline::durations::checked_durations");
        } else {
            assert!(evidence.get("timelineAudit").is_none());
            assert!(evidence.get("fixedWidthModel").is_none());
        }
        let single = &evidence["scopedProof"]["certifiedOutput"];
        if record.formula_id == "orbit.twobody.kepler" {
            let [e, m, x] = stkcraft_mathlib::evidence::VANGUARD_BITS.map(f64::from_bits);
            assert_eq!(*single, json!(stkcraft_mathlib::evidence::kepler_output(e, m, x, 1e-15).unwrap()));
            let extras = evidence["scopedProof"]["additionalOutputs"].as_array().unwrap();
            assert_eq!(extras.len(), stkcraft_mathlib::evidence::VANGUARD_HOLDOUTS.len());
            for (c, (_, mb, xb)) in extras.iter().zip(stkcraft_mathlib::evidence::VANGUARD_HOLDOUTS) {
                assert_eq!(*c, json!(stkcraft_mathlib::evidence::kepler_output(e, f64::from_bits(mb), f64::from_bits(xb), 1e-15).unwrap()));
            }
            assert_eq!(evidence["numericalAccuracy"], "unverified");
        } else {
            assert!(single.is_null());
        }
        assert_eq!(evidence["rustCorrespondence"], "unverified");
        let (name, criterion) = stkcraft_mathlib::evidence::test_contract(&record.formula_id).unwrap();
        assert_eq!(evidence["regression"], name);
        assert_eq!(evidence["testReferences"][0]["tolerance"], criterion);
    }
    for query in ["orbit", "orbit.unregistered.method", "satellite"] {
        assert!(engine.execute("knowledge.search", &json!({"query":query})).unwrap().get("formula").is_none());
    }
    assert!(engine.execute("knowledge.search", &json!({"query":"orbit","limit":51})).is_err());
}

#[test]
fn scientific_skills_match_executable_methods_and_units() {
    let mut engine = Engine::new();
    let editable = ["Satellite", "Facility", "Target", "Sensor"];
    let objects = stkcraft_knowledge::default_objects();
    assert_eq!(objects.len(), 12);
    for kind in objects.iter().map(|o| o.object_type.as_str()) {
        let card = engine.execute("knowledge.skill", &json!({"id":kind,"includeSchemas":true})).unwrap();
        let methods = card["commands"].as_array().unwrap();
        let active = editable.contains(&kind) || matches!(kind, "Access" | "Scenario" | "Constellation" | "Chain");
        assert_eq!(card["status"] == "available", active, "{kind}");
        assert_eq!(!methods.is_empty(), active, "{kind}");
        let has = |id: &str| methods.iter().any(|m| m["id"] == id);
        for unrelated in ["knowledge.skill", "standards.mount", "ai.ask", "kernel.list", "edit.undo"] {
            assert!(!has(unrelated), "{kind} incorrectly advertises {unrelated}");
        }
        for id in ["object.rename", "object.remove", "object.delete", "object.info"] {
            assert_eq!(has(id), editable.contains(&kind) || matches!(kind, "Constellation" | "Chain"), "{kind} {id}");
        }
        for id in ["object.create.chain", "chain.set", "chain.access"] {
            assert_eq!(has(id), kind == "Chain", "{kind} {id}");
        }
        for id in ["object.create.constellation", "constellation.set", "constellation.access"] {
            assert_eq!(has(id), kind == "Constellation", "{kind} {id}");
        }
        for id in ["object.visible", "object.state", "propagate.track"] {
            assert_eq!(has(id), editable.contains(&kind), "{kind} {id}");
        }
        assert_eq!(has("object.subpoint"), editable.contains(&kind));
        assert_eq!(has("access.compute"), kind == "Access" || editable.contains(&kind));
        assert_eq!(has("satellite.set"), kind == "Satellite");
        assert_eq!(has("facility.set"), kind == "Facility");
        assert_eq!(has("target.set"), kind == "Target");
        assert_eq!(has("sensor.set"), kind == "Sensor");
        for method in methods {
            let id = method["id"].as_str().unwrap();
            assert_eq!(method["inputSchema"], engine.param_schema(id).unwrap(), "{kind} {id}");
        }
        if active {
            for property in card["properties"].as_array().unwrap() {
                let key = property["key"].as_str().unwrap();
                assert!(methods.iter().any(|m| m["inputSchema"]["properties"].get(key).is_some()), "{kind} {key}");
                if matches!(property["valueType"].as_str(), Some("angle" | "length" | "duration" | "mass" | "area")) {
                    assert!(property["unit"].is_string(), "{kind} {key}");
                }
            }
        }
        let summary = engine.execute("knowledge.skill", &json!({"id":kind})).unwrap();
        assert!(summary["commands"].as_array().unwrap().iter().all(|m| m.get("inputSchema").is_none()));
    }
    for bad in [json!({"id":"Unknown"}), json!({"id":"Scenario","includeSchemas":"true"}), json!({"id":"Sensor","includeSchemas":null})] {
        assert!(engine.execute("knowledge.skill", &bad).is_err());
    }
}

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

#[test]
fn preview_is_path_free_and_equivalent_to_an_in_memory_report() {
    let mut engine = sample();
    let before = fingerprint(&engine);
    let params = json!({"kind":"object","format":"csv"});
    let expected = engine.execute("report.generate", &params).unwrap();
    let sink = Arc::new(Capture::default());
    let scope = stkcraft_trace::install(sink.clone());
    let cmd = spec(&engine, "report.preview");
    assert!(cmd.effect.is_read_only());
    let mut schema = engine.param_schema("report.generate").unwrap();
    schema["properties"].as_object_mut().unwrap().remove("path").unwrap();
    assert_eq!(engine.param_schema(cmd.id).unwrap()["properties"], schema["properties"]);
    assert_eq!(engine.execute(cmd.id, &params).unwrap(), expected);
    assert_eq!(engine.prepare_analysis(cmd.id, params).unwrap().run().publish(&engine).unwrap(), expected);
    for path in [Value::Null, json!("")] {
        let invalid = json!({"kind":"object","path":path});
        assert!(matches!(engine.execute(cmd.id, &invalid), Err(EngineError::InvalidParams(_))));
        assert!(matches!((cmd.run)(&mut engine, &invalid), Err(EngineError::InvalidParams(_))));
    }
    drop(scope);
    let logs = sink.0.lock().unwrap();
    let traces: Vec<_> = logs.iter().filter(|v| v["function"] == "engine::cmd_report_preview").collect();
    assert!(traces.iter().any(|v| v["input"]["destination"] == false && v["error"].is_null()));
    assert!(traces.iter().any(|v| v["input"]["destination"] == true && v["error"] == "invalid_params"));
    assert_eq!(fingerprint(&engine), before);
}

fn representative_params(id: &str) -> Value {
    match id {
        "report.preview" => json!({"kind":"object"}),
        "propagate.track" => json!({"name": ISS, "minutes": 30.0}),
        "satellite.state" | "object.state" | "object.subpoint" => json!({"name": ISS, "minutes": 10.0}),
        "object.info" => json!({"name": ISS}),
        "access.compute" => json!({"from": ISS, "to": GPS, "stopMinutes": 120.0}),
        "kernel.constants" => json!({"body": 399}),
        "kernel.state" => json!({"target": 399, "center": 0, "et": 0.0}),
        "kernel.trajectory" => json!({"target": 399, "center": 0, "startEt": 0.0, "stopEt": 60.0, "stepSeconds": 60.0}),
        "kernel.orientation" => json!({"body": 399, "et": 0.0}),
        "kernel.pointing" => json!({"expectedSourceSha256":"0".repeat(64),"encodedTicks":4.0}),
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
    // Exercise the preview before the per-function diagnostic cap is reached.
    let preview = engine.commands().iter().position(|spec| spec.id == "report.preview").unwrap();
    engine.commands.swap(0, preview);
    let count = |engine: &Engine, effect: Effect| engine.commands().iter().filter(|spec| spec.effect == effect).count();
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    engine.execute("knowledge.status", &Value::Null).unwrap();
    drop(guard);
    let records = sink.0.lock().unwrap().clone();
    let mapping = records.iter().find(|record| record["function"] == "engine::command_applies_to" && record["input"]["preview"] == true).unwrap();
    assert_eq!(mapping["output"]["object_types"], 5);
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
