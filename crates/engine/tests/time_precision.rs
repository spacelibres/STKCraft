#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use chrono::{DateTime, Utc};
use serde_json::json;
use stkcraft_engine::Engine;
use stkcraft_scenario::{SCENARIO_SCHEMA_VERSION, Scenario};
use stkcraft_time::Epoch;

#[test]
fn split_lsk_preserves_time_but_never_reuses_the_other_file_identity() {
    use sha2::{Digest, Sha256};
    use std::{fs, io::Write};
    let original = include_str!("support/time-fixture.tls");
    let split = original.replace(" 37 @2017-JAN-01", ")\n\\begintext\n\\begindata\nDELTET/DELTA_AT += ( 37 @2017-JAN-01");
    let drift = split.replace("@2017-JAN-01", "@2017-JAN-02");
    let epoch = Epoch::from_iso_utc("2016-12-31T23:59:60.123456789Z").unwrap();
    let digest = |text: &str| format!("{:x}", Sha256::digest(text.as_bytes()));
    let mut et = None;
    for (i, source) in [original, &split, &drift].into_iter().enumerate() {
        let path = std::env::temp_dir().join(format!("stkcraft-lsk-replay-{}-{i}.tls", std::process::id()));
        let mut file = fs::File::create_new(&path).unwrap();
        file.write_all(source.as_bytes()).unwrap();
        drop(file);
        let mut engine = Engine::new();
        let mut managed = Engine::new();
        let load = |hash: String| json!({"path":path,"expectedKind":"non-spk","sha256":hash});
        if i != 0 {
            assert_ne!(digest(original), digest(source));
            assert!(engine.execute("kernel.load", &load(digest(original))).is_err());
            assert!(engine.kernel_time_model().is_err());
        }
        let loaded = engine.execute("kernel.load", &load(digest(source)));
        let installed = managed.install_verified_lsk(&path, &digest(source));
        fs::remove_file(&path).unwrap();
        if i == 2 {
            assert!(installed.is_err());
            assert!(managed.kernel_time_model().is_err());
            assert_eq!(managed.kernel_generation(), 0);
            loaded.unwrap();
            assert!(engine.kernel_time_model().is_err());
            assert!(engine.spice_et(epoch).is_err());
        } else {
            loaded.unwrap();
            installed.unwrap();
            assert_eq!(managed.kernel_time_model().unwrap().sha256, digest(source));
            assert_eq!(engine.kernel_time_model().unwrap().sha256, digest(source));
            let actual = engine.spice_et(epoch).unwrap().to_bits();
            assert_eq!(managed.spice_et(epoch).unwrap().to_bits(), actual);
            assert_eq!(*et.get_or_insert(actual), actual);
        }
    }
}

#[test]
fn scenario_command_and_file_preserve_nanoseconds() {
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
}

#[test]
fn orbit_epoch_is_exact_through_command_and_project() {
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
}

#[test]
#[ignore = "requires externally downloaded NAIF naif0012.tls"]
fn loaded_naif_lsk_retains_its_full_model_and_identity() {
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
}
