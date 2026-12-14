//! Satellites, facilities and targets are created only with an explicit dynamical owner; there is
//! no implicit Earth default.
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

const L1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
const L2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";
const COMMANDS: [&str; 3] = ["object.create.satellite", "object.create.facility", "object.create.target"];

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

/// Valid parameters for `command`, without any owner key.
fn ownerless(command: &str, name: &str) -> Value {
    if command == "object.create.satellite" {
        json!({"name": name, "tle": [L1, L2]})
    } else {
        json!({"name": name, "lat": 10.0, "lon": 20.0, "height": 0.0})
    }
}

fn owner_of(engine: &Engine, name: &str) -> BodyId {
    let scenario = engine.require_scenario().unwrap();
    scenario
        .satellites
        .iter()
        .find(|object| object.name == name)
        .map(|object| object.body)
        .or_else(|| scenario.facilities.iter().find(|object| object.name == name).map(|object| object.body))
        .or_else(|| scenario.targets.iter().find(|object| object.name == name).map(|object| object.body))
        .unwrap()
}

#[test]
fn create_without_owner_is_refused_and_changes_nothing() {
    for command in COMMANDS {
        let mut engine = sample();
        let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        let objects = engine.require_scenario().unwrap().total_objects();
        let undo = engine.undo_len();
        let error = engine.execute(command, &ownerless(command, "NO-OWNER")).unwrap_err().to_string();
        assert!(error.contains("explicit dynamical owner required"), "{command}: {error}");
        let scenario = engine.require_scenario().unwrap();
        assert_eq!(scenario.total_objects(), objects, "{command}");
        assert_eq!(scenario.to_json_bytes().unwrap(), before, "{command}");
        assert_eq!(engine.undo_len(), undo, "{command}");
    }
}

#[test]
fn body_or_parent_body_alone_names_the_owner() {
    for command in COMMANDS {
        for key in ["body", "parentBody"] {
            let mut engine = sample();
            let mut params = ownerless(command, "OWNED");
            params[key] = json!("earth");
            engine.execute(command, &params).unwrap();
            assert_eq!(owner_of(&engine, "OWNED"), BodyId::Earth, "{command} {key}");
        }
        let mut engine = sample();
        let mut params = ownerless(command, "CONFLICT");
        params["body"] = json!("earth");
        params["parentBody"] = json!("mars");
        let error = engine.execute(command, &params).unwrap_err().to_string();
        assert!(error.contains("different hosts"), "{command}: {error}");
    }
    // A non-Earth owner is honoured where the object kind allows it.
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "lat":1.0, "lon":2.0, "height":0.0})).unwrap();
    assert_eq!(owner_of(&engine, "MARS-BASE"), BodyId::Mars);
}

#[test]
fn tle_satellite_still_requires_an_earth_owner() {
    let mut engine = sample();
    let error = engine.execute("object.create.satellite", &json!({"name":"TLE-MARS", "body":"mars", "tle":[L1, L2]})).unwrap_err().to_string();
    assert!(error.contains("TLE requires Earth host"), "{error}");
    // Element and SPK sources share the general refusal now.
    let error = engine.execute("object.create.satellite", &json!({"name":"NO-HOST", "spkTarget":-42})).unwrap_err().to_string();
    assert!(error.contains("explicit dynamical owner required"), "{error}");
}

#[test]
fn owner_decision_is_traced_without_raw_text() {
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    assert_eq!(object_body_param(&json!({"body":"earth"})).unwrap(), BodyId::Earth);
    assert_eq!(object_body_param(&json!({"parentBody":"mars"})).unwrap(), BodyId::Mars);
    assert!(object_body_param(&json!({"name":"OWNERLESS"})).is_err());
    assert!(object_body_param(&json!({"body":"zz-bogus-owner"})).is_err());
    assert!(object_body_param(&json!({"body":"earth", "parentBody":"mars"})).is_err());
    assert!(object_body_param(&json!({"parentBody":42})).is_err());
    drop(guard);
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::object_body_param").collect();
    assert_eq!(traced.len(), 6, "{traced:?}");
    let has = |body: bool, parent: bool, check: &dyn Fn(&Value) -> bool| {
        traced.iter().any(|record| record["input"]["body_present"] == body && record["input"]["parent_body_present"] == parent && check(record))
    };
    assert!(has(true, false, &|record| record["output"]["naif_id"] == 399));
    assert!(has(false, true, &|record| record["output"]["naif_id"] == 499));
    assert!(has(false, false, &|record| record["refusal"] == "missing"));
    assert!(has(true, false, &|record| record["refusal"] == "unknown"));
    assert!(has(true, true, &|record| record["refusal"] == "conflict"));
    assert!(has(false, true, &|record| record["refusal"] == "not_string"));
    for record in &traced {
        let text = record.to_string();
        assert!(!text.contains("zz-bogus-owner") && !text.contains("OWNERLESS"), "raw text in trace: {text}");
    }
}
