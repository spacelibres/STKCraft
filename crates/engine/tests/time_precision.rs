#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use chrono::{DateTime, Utc};
use serde_json::json;
use stkcraft_engine::Engine;
use stkcraft_scenario::{SCENARIO_SCHEMA_VERSION, Scenario};
use stkcraft_time::Epoch;

#[test]
fn scenario_command_and_file_preserve_nanoseconds() {
    let __trace =
        stkcraft_trace::begin("crates::engine::tests::time_precision::scenario_command_and_file_preserve_nanoseconds", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let instant = DateTime::parse_from_rfc3339("2026-11-10T12:34:56.000000037Z").unwrap().with_timezone(&Utc);
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &json!(null)).unwrap();
        engine.execute("scenario.set", &json!({"epoch":"2026-11-10T12:34:56.000000037Z"})).unwrap();
        let scenario = engine.scenario.as_ref().unwrap();
        assert_eq!(scenario.epoch, Epoch::from_utc(instant).unwrap());
        let encoded = scenario.to_json_bytes().unwrap();
        let document: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(document["schemaVersion"], SCENARIO_SCHEMA_VERSION);
        assert_eq!(document["epochTai"]["nanoseconds"], 37);
        let decoded = Scenario::from_json_bytes(&encoded).unwrap();
        assert_eq!(decoded.epoch, scenario.epoch);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn orbit_epoch_is_exact_through_command_and_project() {
    let __trace =
        stkcraft_trace::begin(
            "crates::engine::tests::time_precision::orbit_epoch_is_exact_through_command_and_project",
            || stkcraft_trace::json!({}),
        );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mut engine = Engine::new();
        engine.execute("scenario.new", &json!({"name":"time test"})).unwrap();
        let orbit = json!({"epochTai":"800000000.000000037", "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":7000.0,"eccentricity":0.0,"inclinationDeg":0.0,"raanDeg":0.0,"argPerigeeDeg":0.0,"trueAnomalyDeg":0.0});
        engine.execute("object.create.satellite", &json!({"name":"S", "body":"earth", "orbit":orbit})).unwrap();
        let scenario = engine.scenario.as_ref().unwrap();
        let encoded = scenario.to_json_bytes().unwrap();
        let decoded = Scenario::from_json_bytes(&encoded).unwrap();
        let element = decoded.satellites[0].orbit_source.elements().unwrap();
        assert_eq!(element.epoch_tai.tai_nanoseconds(), 800_000_000_000_000_037);
        let mut invalid = orbit;
        invalid["epochTai"] = json!(800000000.0);
        assert!(engine.execute("object.create.satellite", &json!({"name":"T", "body":"earth", "orbit":invalid})).is_err());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
#[ignore = "requires externally downloaded NAIF naif0012.tls"]
fn loaded_naif_lsk_retains_its_full_model_and_identity() {
    let __trace = stkcraft_trace::begin("crates::engine::tests::time_precision::loaded_naif_lsk_retains_its_full_model_and_identity", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif/naif0012.tls").canonicalize().unwrap();
        let mut engine = Engine::new();
        assert!(engine.execute("kernel.load", &json!({"path":path,"expectedKind":"non-spk"})).is_err());
        assert!(engine.execute("kernel.load", &json!({"path":path,"expectedKind":"non-spk","sha256":"0".repeat(64)})).is_err());
        engine
            .execute(
                "kernel.load",
                &json!({"path":path, "expectedKind":"non-spk", "sha256":"678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b"}),
            )
            .unwrap();
        let sourced = engine.kernel_time_model().unwrap();
        assert_eq!(sourced.sha256.len(), 64);
        assert_eq!(sourced.load_origin, "user-supplied");
        let utc = DateTime::parse_from_rfc3339("2003-12-19T16:48:00Z").unwrap().with_timezone(&Utc);
        let et = sourced.model.et_from_epoch(Epoch::from_utc(utc).unwrap()).unwrap();
        assert!((et - 125_124_544.183_560_61).abs() < 1e-6);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
