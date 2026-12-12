//! M1 acceptance: object tree, units/time formats, undo/redo and .stkcraft v2 round-trip.

use serde_json::{Value, json};
use stkcraft_engine::Engine;

fn exec(engine: &mut Engine, id: &str, params: Value) -> Value {
    let __trace = stkcraft_trace::begin("apps::stkcraft::tests::m1_acceptance::exec", || stkcraft_trace::json!({"id":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let result = engine.execute(id, &params);
        assert!(result.is_ok(), "{id} failed: {:?}", result.as_ref().err());
        result.unwrap_or(Value::Null)
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m1_scenario_workflow() {
    let __trace = stkcraft_trace::begin("apps::stkcraft::tests::m1_acceptance::m1_scenario_workflow", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mut engine = Engine::new();
        exec(&mut engine, "scenario.sample", Value::Null);

        exec(&mut engine, "object.create.facility", json!({"name": "GS", "lat": 28.5, "lon": -80.6, "height": 0.02}));
        exec(&mut engine, "object.create.target", json!({"name": "TGT", "lat": 10.0, "lon": 20.0, "height": 0.0}));
        exec(&mut engine, "object.create.sensor", json!({"name": "S1", "parent": "GS", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 90.0}));

        let list = exec(&mut engine, "object.list", Value::Null);
        assert_eq!(list["count"].as_u64(), Some(5));
        let objects = list["objects"].as_array().expect("objects array");
        assert!(objects.iter().any(|o| o["name"] == "S1" && o["kind"] == "sensor" && o["parent"] == "GS"));
        assert_eq!(list["policyId"].as_str(), Some("CGPM-2026"));

        exec(&mut engine, "object.rename", json!({"name": "TGT", "newName": "TGT2"}));
        exec(&mut engine, "edit.undo", Value::Null);
        let names = exec(&mut engine, "object.list", Value::Null)["objects"].as_array().and_then(|a| a.iter().find(|o| o["name"] == "TGT").cloned());
        assert!(names.is_some(), "undo should restore TGT");
        exec(&mut engine, "edit.redo", Value::Null);

        let km = exec(&mut engine, "satellite.state", json!({"name": "ISS (ZARYA)", "minutes": 0.0}));
        exec(&mut engine, "units.set", json!({"lengthUnit": "mi"}));
        let mi = exec(&mut engine, "satellite.state", json!({"name": "ISS (ZARYA)", "minutes": 0.0}));
        let ratio = mi["x"].as_f64().unwrap_or(0.0) / km["x"].as_f64().unwrap_or(1.0);
        assert!((ratio - 0.621_371_192).abs() < 1e-6, "unit conversion ratio {ratio}");

        let jd = exec(&mut engine, "time.format", json!({"format": "jd"}));
        assert!(jd["epoch"].as_str().unwrap_or_default().parse::<f64>().is_ok());

        let mut path = std::env::temp_dir();
        path.push(format!("stkcraft-m1-{}.stkcraft", std::process::id()));
        exec(&mut engine, "scenario.save", json!({"path": path.to_string_lossy()}));
        exec(&mut engine, "scenario.sample", Value::Null);
        exec(&mut engine, "scenario.load", json!({"path": path.to_string_lossy()}));
        let reloaded = exec(&mut engine, "object.list", Value::Null);
        let _ = std::fs::remove_file(&path);
        assert_eq!(reloaded["count"].as_u64(), Some(5));
        assert_eq!(reloaded["policyVersion"].as_u64(), Some(1));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
