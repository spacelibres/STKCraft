use super::*;
#[path = "access_angles.rs"]
mod access_angles;
#[path = "access_time.rs"]
mod access_time;
#[path = "lighting.rs"]
mod lighting;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use stkcraft_scenario::{MAX_SCENARIO_BYTES, SCENARIO_POLICY_VERSION};

const L1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
const L2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";
static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

fn sample_engine() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn with_all_objects() -> Engine {
    let mut engine = sample_engine();
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
    engine.execute("object.create.target", &json!({"body": "earth", "name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1})).unwrap();
    engine
        .execute("object.create.sensor", &json!({"name": "SENSOR-1", "parent": "STATION", "halfAngleDeg": 45.0, "azDeg": 10.0, "elDeg": 5.0}))
        .unwrap();
    engine
}

fn first_satellite(engine: &Engine) -> String {
    engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-engine-m1-{}-{}", std::process::id(), TEST_COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn object_value<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
    list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name))
}

#[test]
fn sample_info_and_list_are_compatible() {
    let mut engine = sample_engine();
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert!(info.get("objects").and_then(Value::as_array).is_some());
    assert!(info.get("epoch").and_then(Value::as_str).is_some());
    assert!(info.get("policyId").and_then(Value::as_str).is_some());
    assert!(info.get("objectCount").and_then(Value::as_u64).is_some());
    let list = engine.execute("object.list", &Value::Null).unwrap();
    let objects = list.get("objects").and_then(Value::as_array).expect("objects");
    assert_eq!(list.get("count").and_then(Value::as_u64), Some(objects.len() as u64));
    assert!(objects.iter().any(|object| object.get("kind").and_then(Value::as_str) == Some("satellite")));
    assert!(objects.iter().all(|object| object.get("type").and_then(Value::as_str).is_some()));
    assert!(list.get("policyVersion").and_then(Value::as_u64).is_some());
}

#[test]
fn state_works_in_km_by_default() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let state = engine.execute("satellite.state", &json!({"name": name, "minutes": 1.0})).unwrap();
    assert!(state.get("x").and_then(Value::as_f64).is_some());
    assert_eq!(state.get("unit").and_then(Value::as_str), Some("km"));
}

#[test]
fn create_all_object_kinds_and_reject_bad_input() {
    let mut engine = with_all_objects();
    let list = engine.execute("object.list", &Value::Null).unwrap();
    let station = object_value(&list, "STATION").expect("station");
    assert_eq!(station.get("kind").and_then(Value::as_str), Some("facility"));
    assert_eq!(station.get("latDeg").and_then(Value::as_f64), Some(10.0));
    let sensor = object_value(&list, "SENSOR-1").expect("sensor");
    assert_eq!(sensor.get("kind").and_then(Value::as_str), Some("sensor"));
    assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("STATION"));
    assert_eq!(sensor.get("halfAngleDeg").and_then(Value::as_f64), Some(45.0));

    assert!(engine.execute("object.create.facility", &json!({"body": "earth", "name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0})).is_err());
    assert!(engine.execute("object.create.facility", &json!({"body": "earth", "name": "BAD", "lat": 91.0, "lon": 0.0, "height": 0.0})).is_err());
    assert!(engine.execute("object.create.target", &json!({"body": "earth", "name": "T", "lat": 0.0, "lon": 0.0, "height": "high"})).is_err());
    assert!(
        engine
            .execute("object.create.sensor", &json!({"name": "S", "parent": "TARGET-1", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
            .is_err()
    );
    assert!(
        engine.execute("object.create.sensor", &json!({"name": "S", "parent": "STATION", "halfAngleDeg": 0.0, "azDeg": 0.0, "elDeg": 0.0})).is_err()
    );
    assert!(engine.execute("object.create.satellite", &json!({"body": "earth", "name": "SAT-X", "tle": [L1, L2]})).is_ok());
    assert!(engine.execute("object.create.satellite", &json!({"body": "earth", "name": "SAT-X", "tle": [L1, L2]})).is_err());
}

#[test]
fn rename_updates_sensor_parent_and_rejects_duplicates() {
    let mut engine = with_all_objects();
    engine.execute("object.rename", &json!({"name": "STATION", "newName": "STATION-2"})).unwrap();
    let list = engine.execute("object.list", &Value::Null).unwrap();
    let sensor = object_value(&list, "SENSOR-1").expect("sensor");
    assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("STATION-2"));
    assert!(object_value(&list, "STATION").is_none());
    assert!(engine.execute("object.rename", &json!({"name": "TARGET-1", "newName": "STATION-2"})).is_err());
    assert!(engine.execute("object.rename", &json!({"name": "NOPE", "newName": "X"})).is_err());
    assert!(engine.execute("object.rename", &json!({"name": "STATION-2", "newName": "bad/name"})).is_err());
}

#[test]
fn remove_and_delete_keep_m0_shape() {
    let mut engine = with_all_objects();
    assert!(
        engine
            .execute("object.create.sensor", &json!({"name": "SENSOR-2", "parent": "TARGET-1", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
            .is_err()
    );
    let removed = engine.execute("object.remove", &json!({"name": "STATION"})).unwrap();
    let names = removed.get("removed").and_then(Value::as_array).expect("removed");
    assert!(names.iter().any(|name| name.as_str() == Some("STATION")));
    assert!(names.iter().any(|name| name.as_str() == Some("SENSOR-1")));
    assert!(engine.execute("object.remove", &json!({"name": "STATION"})).is_err());

    let name = first_satellite(&engine);
    engine.execute("object.create.sensor", &json!({"name": "SENSOR-3", "parent": name, "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0})).unwrap();
    let deleted = engine.execute("object.delete", &json!({"name": name})).unwrap();
    assert_eq!(deleted.get("deleted").and_then(Value::as_str), Some(name.as_str()));
    assert!(deleted.get("objectCount").and_then(Value::as_u64).is_some());
    assert!(engine.execute("object.delete", &json!({})).is_err());
}

#[test]
fn units_set_converts_positions_and_heights() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let km_state = engine.execute("satellite.state", &json!({"name": name, "minutes": 0.0})).unwrap();
    let x_km = km_state.get("x").and_then(Value::as_f64).expect("x");
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "STATION", "lat": 1.0, "lon": 2.0, "height": 1.0})).unwrap();
    let set = engine.execute("units.set", &json!({"lengthUnit": "mi"})).unwrap();
    assert_eq!(set.get("lengthUnit").and_then(Value::as_str), Some("mi"));
    let mi_state = engine.execute("satellite.state", &json!({"name": name, "minutes": 0.0})).unwrap();
    let x_mi = mi_state.get("x").and_then(Value::as_f64).expect("x");
    assert!((x_mi - x_km * 0.621_371_192_237_334).abs() < 1e-6);
    assert_eq!(mi_state.get("unit").and_then(Value::as_str), Some("mi"));

    let list = engine.execute("object.list", &Value::Null).unwrap();
    assert_eq!(list.get("lengthUnit").and_then(Value::as_str), Some("mi"));
    let station = object_value(&list, "STATION").expect("station");
    let height = station.get("height").and_then(Value::as_f64).expect("height");
    assert!((height - 0.621_371_192_237_334).abs() < 1e-6);
    assert!(engine.execute("units.set", &json!({"lengthUnit": "parsec"})).is_err());
    assert_eq!(engine.execute("units.set", &json!({"lengthUnit": "nmi"})).unwrap().get("lengthUnit").and_then(Value::as_str), Some("nmi"));
    assert!(engine.execute("units.set", &json!({"lengthUnit": "nm"})).is_err());
}

#[test]
fn julian_time_format_is_exact_and_rejection_preserves_the_previous_display() {
    let mut engine = sample_engine();
    engine.execute("scenario.set", &json!({"epoch":"2016-12-31T23:59:60.123456789Z"})).unwrap();
    let before = engine.execute("scenario.info", &Value::Null).unwrap();
    for key in ["jd", "mjd"] {
        assert!(engine.execute("time.format", &json!({"format":key})).is_err());
        assert_eq!(engine.execute("scenario.info", &Value::Null).unwrap(), before);
    }
    engine.execute("scenario.set", &json!({"epoch":"2000-01-01T00:00:00.000043201Z"})).unwrap();
    for (key, expected) in [("jd", "2451544.500000001"), ("mjd", "51544.000000001")] {
        let result = engine.execute("time.format", &json!({"format":key})).unwrap();
        assert_eq!(result["epoch"], expected);
        assert_eq!(engine.execute("scenario.info", &Value::Null).unwrap()["epoch"], expected);
    }
}

#[test]
fn time_format_changes_info_output() {
    let mut engine = sample_engine();
    let iso = engine.execute("scenario.info", &Value::Null).unwrap();
    let iso_epoch = iso.get("epoch").and_then(Value::as_str).expect("iso epoch");
    assert!(iso_epoch.contains('T'));
    assert!(iso_epoch.ends_with('Z'));

    let utcg = engine.execute("time.format", &json!({"format": "utcg"})).unwrap();
    assert_eq!(utcg.get("timeFormat").and_then(Value::as_str), Some("utcg"));
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    let text = info.get("epoch").and_then(Value::as_str).expect("utcg epoch");
    assert!(text.contains(' ') && !text.contains('T'));

    let jd = engine.execute("time.format", &json!({"format": "jd"})).unwrap();
    let jd_value = jd.get("epoch").and_then(Value::as_str).expect("jd").parse::<f64>().expect("jd number");
    assert!(jd_value > 2_400_000.0 && jd_value < 3_000_000.0);
    let mjd = engine.execute("time.format", &json!({"format": "mjd"})).unwrap();
    let mjd_value = mjd.get("epoch").and_then(Value::as_str).expect("mjd").parse::<f64>().expect("mjd number");
    assert!(mjd_value > 50_000.0 && mjd_value < 100_000.0);
    assert!(engine.execute("time.format", &json!({"format": "nope"})).is_err());
}

#[test]
fn undo_redo_sequence_and_redo_clearing() {
    let mut engine = sample_engine();
    assert!(!engine.can_undo());
    assert!(engine.execute("edit.undo", &Value::Null).is_err());
    assert!(engine.execute("edit.redo", &Value::Null).is_err());
    let before = engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects());
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    assert_eq!(engine.undo_len(), 1);
    let undo = engine.execute("edit.undo", &Value::Null).unwrap();
    assert_eq!(undo.get("undone").and_then(Value::as_bool), Some(true));
    assert_eq!(engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()), before);
    assert!(engine.can_redo());
    engine.execute("edit.redo", &Value::Null).unwrap();
    assert_eq!(engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()), before + 1);
    engine.execute("edit.undo", &Value::Null).unwrap();
    assert!(engine.can_redo());
    engine.execute("object.create.target", &json!({"body": "earth", "name": "T", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    assert!(!engine.can_redo(), "a new edit clears redo");
    while engine.can_undo() {
        engine.execute("edit.undo", &Value::Null).unwrap();
    }
    assert!(engine.execute("edit.undo", &Value::Null).is_err());
    assert_eq!(engine.undo_len(), 0);
    assert!(engine.can_redo());
}

#[test]
fn persistent_object_identity_matches_command_results_and_tracking_edits() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    let list = engine.execute("object.list", &Value::Null).unwrap();
    let mut ids = BTreeSet::new();
    for entry in list["objects"].as_array().unwrap() {
        let id = entry["objectId"].as_u64().unwrap();
        assert!(id > 0 && ids.insert(id));
        let info = engine.execute("object.info", &json!({"name":entry["name"]})).unwrap();
        assert_eq!(&info, entry);
    }
    let sensor = object_value(&list, "Goldstone Sensor").unwrap();
    let parent_id = &object_value(&list, "Goldstone").unwrap()["objectId"];
    let target_id = &object_value(&list, "Target-A").unwrap()["objectId"];
    assert_eq!(&sensor["parentId"], parent_id);
    assert_eq!(sensor["boresight"]["targetId"], object_value(&list, "ISS (ZARYA)").unwrap()["objectId"]);

    let rename = engine.execute("object.rename", &json!({"name":"Goldstone","newName":"Site"})).unwrap();
    assert_eq!(&rename["renamed"]["objectId"], parent_id);
    let edited = engine.execute("sensor.set", &json!({"name":"Goldstone Sensor","boresight":"tracking","target":"Target-A"})).unwrap();
    assert_eq!(edited["objectId"], sensor["objectId"]);
    assert_eq!(edited["parent"], "Site");
    assert_eq!(&edited["parentId"], parent_id);
    assert_eq!(edited["boresight"]["target"], "Target-A");
    assert_eq!(&edited["boresight"]["targetId"], target_id);
    let fixed = engine.execute("sensor.set", &json!({"name":"Goldstone Sensor","boresight":"fixed","azDeg":0,"elDeg":90})).unwrap();
    assert_eq!(fixed["objectId"], sensor["objectId"]);
    assert!(fixed["boresight"].get("targetId").is_none());
    assert!(fixed["boresight"].get("target").is_none());
}

#[test]
fn persistent_object_identity_never_recycles_undone_creations_on_branch_or_reload() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    let create = |engine: &mut Engine, name: &str| {
        let params = json!({"name":name,"parent":"Goldstone","fovType":"cone","halfAngleDeg":45,"boresight":"tracking","target":"ISS (ZARYA)"});
        engine.execute("object.create.sensor", &params).unwrap()["objectId"].as_u64().unwrap()
    };
    let first = create(&mut engine, "First");
    let discarded = create(&mut engine, "Second");
    assert!(discarded > first);
    engine.execute("edit.undo", &Value::Null).unwrap();
    engine.execute("edit.undo", &Value::Null).unwrap();
    engine.execute("edit.redo", &Value::Null).unwrap();
    assert_eq!(engine.execute("object.info", &json!({"name":"First"})).unwrap()["objectId"], first);
    let branch = create(&mut engine, "Second");
    assert!(branch > discarded);
    assert!(!engine.can_redo());

    engine.execute("edit.undo", &Value::Null).unwrap();
    let dir = temp_dir();
    let file = json!({"path":dir.join("branch.stkcraft")});
    engine.execute("scenario.save", &file).unwrap();
    let mut reopened = Engine::new();
    reopened.execute("scenario.load", &file).unwrap();
    assert_eq!(reopened.execute("object.info", &json!({"name":"First"})).unwrap()["objectId"], first);
    assert!(create(&mut reopened, "Second") > branch);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn zonal_gravity_evidence_tracks_the_configured_hpop_degree() {
    let mut engine = vallado_00005();
    for degree in [2, 0, 4, 8] {
        engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":"hpop","gravityDegree":degree})).unwrap();
        let state = engine.execute("object.state", &json!({"name":"Vanguard","frame":"teme","minutes":1.})).unwrap();
        let source = &state["stateContext"]["sources"][0];
        let scene = engine.require_scenario().unwrap();
        let inputs = scene.state_identity("Vanguard", 1.).unwrap().inputs;
        let old = format!("{:x}", Sha256::digest(serde_json::to_vec(&inputs).unwrap()));
        if matches!(degree, 4 | 8) {
            let harmonic = &source["harmonicGravity"];
            assert_eq!(harmonic["id"], crate::modules::propagation::egm96::MODEL_ID);
            assert_eq!(harmonic["degree"], degree);
            assert_eq!(harmonic["order"], degree);
            assert_eq!(harmonic["subsetSha256"], crate::modules::propagation::egm96::SUBSET_SHA256);
            assert_eq!(harmonic["algorithmStatus"], "unproved");
            assert_ne!(source["inputSha256"], old);
        } else {
            assert!(source.get("harmonicGravity").is_none());
            assert_eq!(source["inputSha256"], old);
        }
        if degree != 2 {
            assert!(source.get("zonalGravity").is_none());
            continue;
        }
        let evidence = &source["zonalGravity"];
        assert_eq!(evidence["scope"], "centralAndJ2");
        assert_eq!(evidence["algorithmStatus"], "unproved");
        assert_eq!(evidence["formula"]["id"], "orbit.forces.j2j4");
        let hit = engine.execute("knowledge.search", &json!({"query":"orbit.forces.j2j4"})).unwrap();
        assert_eq!(evidence["formula"]["inputsSha256"].as_str().unwrap().len(), 64);
        assert_eq!(evidence["formula"]["inputsSha256"], hit["formula"]["evidence"]["scopedProof"]["inputsSha256"]);
    }
}

#[test]
fn elliptic_kernel_is_used_only_by_the_intended_propagators() {
    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let mut engine = vallado_00005();
    // Reparse the published TLE through the actual engine and compare the
    // signed solver inputs and outputs, not an independently wrapped phase.
    engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":"twobody"})).unwrap();
    for (minute, mb, xb) in stkcraft_mathlib::evidence::VANGUARD_HOLDOUTS {
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        engine.mission_state("Vanguard", Frame::Teme, f64::from(minute)).unwrap();
        drop(guard);
        let rows = sink.0.lock().unwrap();
        let call = rows.iter().find(|r| r["function"] == "mathlib::orbit::solve_signed").unwrap();
        let e = call["input"]["e"].as_f64().unwrap();
        let m = call["input"]["mean_rad"].as_f64().unwrap();
        let x = call["output"]["eccentric_rad"].as_f64().unwrap();
        assert_eq!((m.to_bits(), x.to_bits()), (mb, xb), "{minute} min");
        assert!(stkcraft_mathlib::evidence::kepler_output(e, m, x, 1e-15).is_some());
    }
    for model in ["twobody", "j2", "j4", "hpop", "sgp4"] {
        engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":model})).unwrap();
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        engine.mission_state("Vanguard", Frame::Teme, 1.).unwrap();
        drop(guard);
        let rows = sink.0.lock().unwrap();
        for function in [
            "astro::propagator::state_from_angles",
            "mathlib::orbit::elements_to_state",
            "mathlib::orbit::solve_signed",
            "mathlib::frames::perifocal_to_inertial",
        ] {
            let calls = rows.iter().filter(|row| row["function"] == function).collect::<Vec<_>>();
            assert_eq!(!calls.is_empty(), model != "sgp4", "{model} {function}");
            assert!(calls.iter().all(|row| row["error"] == false && !row["output"].is_null()));
        }
        assert!(!rows.iter().any(|row| row.to_string().contains("Vanguard")));
        let state = engine.execute("object.state", &json!({"name":"Vanguard","frame":"teme","minutes":1.})).unwrap();
        let zonal = &state["stateContext"]["sources"][0]["zonalGravity"];
        if matches!(model, "j2" | "j4") {
            assert_eq!(zonal["scope"], if model == "j2" { "secularJ2" } else { "j2PartOfTruncatedJ4" });
            assert_eq!(zonal["formula"]["id"], "orbit.j2.secular");
            assert_eq!(zonal["algorithmStatus"], "unproved");
            assert_eq!(zonal["formula"]["inputsSha256"].as_str().unwrap().len(), 64);
        } else {
            assert!(zonal.is_null());
        }
        let kernel = &state["stateContext"]["sources"][0]["ellipticKernel"];
        let init = &state["stateContext"]["sources"][0]["sgp4Initialization"];
        if model == "sgp4" {
            assert!(kernel.is_null());
            assert_eq!(init["scope"], "initl");
            assert_eq!(init["gravity"], "WGS72");
            assert_eq!(init["algorithmStatus"], "unproved");
            assert_eq!(init["formula"]["id"], "orbit.sgp4.initl");
            assert!(rows.iter().any(|r| r["function"] == "astro::Sgp4::from_tle" && r["input"]["formula"] == init["formula"]["id"]));
            let hit = engine.execute("knowledge.search", &json!({"query":init["formula"]["id"]})).unwrap();
            assert_eq!(init["formula"]["inputsSha256"].as_str().unwrap().len(), 64);
            assert_eq!(init["formula"]["inputsSha256"], hit["formula"]["evidence"]["scopedProof"]["inputsSha256"]);
            continue;
        }
        assert!(init.is_null());
        assert_eq!(
            kernel["scope"],
            match model {
                "twobody" => "twoBodyState",
                "hpop" => "initialStateOnly",
                _ => "secularPosition",
            }
        );
        assert_eq!(kernel["algorithmStatus"], "unproved");
        assert_eq!(kernel["formulas"].as_array().unwrap().len(), 3);
        for reference in kernel["formulas"].as_array().unwrap() {
            let hit = engine.execute("knowledge.search", &json!({"query":reference["id"]})).unwrap();
            assert_eq!(reference["inputsSha256"].as_str().unwrap().len(), 64);
            assert_eq!(reference["inputsSha256"], hit["formula"]["evidence"]["scopedProof"]["inputsSha256"]);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML"]
fn elliptic_state_reconstructs_iss_and_matches_independent_central_force_integration() {
    use stkcraft_math::{Vec3, WGS84_MU_KM3_S2 as MU};
    use stkcraft_scenario::{DynamicalConvention, ElementFrame, OrbitElements, orbital_elements_state};
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"ISS check"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2026-12-18T12:00:00Z","durationMinutes":1440})).unwrap();
    let path = std::env::var("STKCRAFT_ISS_OEM_XML").unwrap();
    let sha = "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad";
    engine
        .execute("object.import.oem", &json!({"name":"ISS","path":path,"sha256":sha,"missingInterpolation":{"method":"HERMITE","degree":3}}))
        .unwrap();
    let track = engine.mission_snapshot().cartesian_track("ISS", Frame::Icrf, Some((0., 1440.)), 240.).unwrap();
    assert_eq!(track.points.len(), 361);
    assert_eq!(track.state_context["sources"][0]["contentSha256"], sha);
    assert!(track.state_context["sources"][0].get("ellipticKernel").is_none());
    let mut worst = [0.0_f64; 4];
    // Independent Cartesian integration for a point mass. The OEM supplies the initial
    // conditions. It includes other forces and is not a two-body propagation oracle.
    let gravity = |r: Vec3| r.scale(-MU / r.norm().powi(3));
    for sample in &track.points {
        let [x, y, z] = sample.position_km;
        let [vx, vy, vz] = sample.velocity_km_s;
        let r = Vec3::new(x, y, z);
        let v = Vec3::new(vx, vy, vz);
        let h = r.cross(v).normalized().unwrap();
        let n = Vec3::new(-h.y, h.x, 0.).normalized().unwrap();
        let eccentric = v.cross(r.cross(v)).scale(1. / MU) - r.normalized().unwrap();
        let a = 1. / (2. / r.norm() - v.dot(v) / MU);
        let angle = |u: Vec3, w: Vec3| h.dot(u.cross(w)).atan2(u.dot(w)).to_degrees();
        let elements = OrbitElements {
            epoch_tai: sample.epoch_tai,
            frame: ElementFrame::Icrf,
            dynamical_convention: DynamicalConvention::GeocentricTtScaled,
            semi_major_axis_km: a,
            eccentricity: eccentric.norm(),
            inclination_deg: h.z.acos().to_degrees(),
            raan_deg: n.y.atan2(n.x).to_degrees(),
            arg_perigee_deg: angle(n, eccentric),
            true_anomaly_deg: angle(eccentric, r),
        };
        let (p, u) = orbital_elements_state(&elements, MU, 0.).unwrap();
        worst[0] = worst[0].max((r - p).norm());
        worst[1] = worst[1].max((v - u).norm());
        for dt in [-0.5, 0.5] {
            let (mut pos, mut vel) = (r, v);
            for _ in 0..120 {
                let a1 = gravity(pos);
                let v2 = vel + a1 * (dt / 2.);
                let a2 = gravity(pos + vel * (dt / 2.));
                let v3 = vel + a2 * (dt / 2.);
                let a3 = gravity(pos + v2 * (dt / 2.));
                let v4 = vel + a3 * dt;
                let a4 = gravity(pos + v3 * dt);
                pos = pos + (vel + (v2 + v3) * 2. + v4) * (dt / 6.);
                vel = vel + (a1 + (a2 + a3) * 2. + a4) * (dt / 6.);
            }
            let (p, u) = orbital_elements_state(&elements, MU, 120. * dt).unwrap();
            let (dp, dv) = (pos - p, vel - u);
            assert!([dp.x, dp.y, dp.z, dv.x, dv.y, dv.z].into_iter().all(f64::is_finite));
            worst[2] = worst[2].max(dp.norm());
            worst[3] = worst[3].max(dv.norm());
        }
    }
    println!("361 ISS ICRF states, max epoch position km / velocity km/s and +/-60 s Cartesian RK4 differences: {worst:?}");
    assert!(worst[0] < 1e-8 && worst[1] < 1e-11 && worst[2] < 1e-8 && worst[3] < 1e-11);
}

#[test]
fn persistent_object_identity_removal_reports_cascade_and_retires_hidden_ids() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    let sensor = engine.execute("object.visible", &json!({"name":"Goldstone Sensor","visible":false})).unwrap();
    let host = engine.execute("object.info", &json!({"name":"Goldstone"})).unwrap();
    let removed = engine.execute("object.remove", &json!({"name":"Goldstone"})).unwrap();
    assert_eq!(removed["removed"], json!(["Goldstone", "Goldstone Sensor"]));
    assert_eq!(removed["removedIds"], json!([host["objectId"], sensor["objectId"]]));
    assert!(engine.execute("object.remove", &json!({"name":"Goldstone"})).is_err());
    engine.execute("edit.undo", &Value::Null).unwrap();
    let deleted = engine.execute("object.delete", &json!({"name":"Goldstone Sensor"})).unwrap();
    assert_eq!(deleted["deletedId"], sensor["objectId"]);
    assert_eq!(engine.hidden_objects.len(), 1);
    assert!(engine.execute("object.delete", &json!({"name":"Goldstone Sensor"})).is_err());
    for _ in 0..MAX_UNDO {
        engine.execute("object.rename", &json!({"name":"Goldstone","newName":"Goldstone"})).unwrap();
    }
    assert!(engine.hidden_objects.is_empty());
}

#[test]
fn persistent_object_identity_traces_links_and_history_without_names() {
    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    assert!(engine.execute("edit.undo", &Value::Null).is_err());
    assert!(engine.execute("edit.redo", &Value::Null).is_err());
    engine.execute("object.info", &json!({"name":"Goldstone Sensor"})).unwrap();
    engine.execute("object.remove", &json!({"name":"Goldstone Sensor"})).unwrap();
    engine.execute("edit.undo", &Value::Null).unwrap();
    engine.execute("edit.redo", &Value::Null).unwrap();
    drop(guard);

    let records = sink.0.lock().unwrap();
    let object = records.iter().find(|r| r["function"] == "engine::object_json").unwrap();
    assert_eq!(object["input"]["kind"], "sensor");
    assert_eq!(object["output"], json!({"identified":true,"parent_link":true,"tracking":true}));
    for (function, error, undo, redo) in [("engine::cmd_edit_undo", "nothing_to_undo", 1, 0), ("engine::cmd_edit_redo", "nothing_to_redo", 0, 1)] {
        let events: Vec<_> = records.iter().filter(|r| r["function"] == function).collect();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["error_class"], error);
        assert_eq!(events[1]["input"]["undo_depth"], undo);
        assert_eq!(events[1]["input"]["redo_depth"], redo);
        assert_eq!(events[1]["output"]["undo_depth"], redo);
        assert_eq!(events[1]["output"]["redo_depth"], undo);
    }
    let text = serde_json::to_string(&*records).unwrap();
    assert!(!text.contains("Goldstone") && !text.contains("ISS (ZARYA)"));
}

#[test]
fn undo_stack_is_capped_at_fifty() {
    let mut engine = sample_engine();
    for index in 0..55 {
        engine
            .execute("object.create.target", &json!({"body": "earth", "name": format!("TARGET-{index}"), "lat": 0.0, "lon": 0.0, "height": 0.0}))
            .unwrap();
    }
    assert_eq!(engine.undo_len(), 50);
    for _ in 0..50 {
        engine.execute("edit.undo", &Value::Null).unwrap();
    }
    assert!(engine.execute("edit.undo", &Value::Null).is_err());
}

#[test]
fn v1_load_rejects_and_preserves_file() {
    let dir = temp_dir();
    let v1_path = dir.join("legacy.stkcraft");
    let v2_path = dir.join("migrated.stkcraft");
    let legacy = format!(
        "{{\"schemaVersion\":1,\"name\":\"Legacy\",\"epochTai\":0.0,\"startTai\":0.0,\"stopTai\":60.0,\"satellites\":[{{\"name\":\"LEGACY-SAT\",\"color\":[1,2,3],\"tle\":[\"{}\",\"{}\"]}}]}}",
        L1, L2
    );
    std::fs::write(&v1_path, legacy).unwrap();
    let mut engine = Engine::new();
    let before = std::fs::read(&v1_path).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": v1_path.display().to_string()})).is_err());
    assert_eq!(std::fs::read(&v1_path).unwrap(), before);
    assert!(!v2_path.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn save_load_preserves_all_kinds_and_policy() {
    let dir = temp_dir();
    let path = dir.join("mission.stkcraft");
    let mut engine = with_all_objects();
    let before = engine.execute("object.list", &Value::Null).unwrap();
    let saved = engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(saved.get("policyVersion").and_then(Value::as_u64), Some(u64::from(SCENARIO_POLICY_VERSION)));
    let mut loaded = Engine::new();
    let info = loaded.execute("scenario.load", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(info.get("objectCount"), before.get("count"));
    let list = loaded.execute("object.list", &Value::Null).unwrap();
    assert!(object_value(&list, "STATION").is_some());
    assert!(object_value(&list, "SENSOR-1").is_some());
    assert_eq!(list.get("policyId"), before.get("policyId"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn persistent_object_identity_rejected_edit_preserves_scene_revision_and_playback() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    engine.execute("time.set", &json!({"minutes":3.5})).unwrap();
    let before = engine.scene_revision();
    let bytes = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    for (method, params) in [
        ("sensor.set", json!({"name":"Goldstone Sensor","boresight":"tracking","target":"Goldstone"})),
        ("scenario.set", json!({"epoch":{"seconds":-1_000_000_000,"nanoseconds":0}})),
    ] {
        assert!(engine.execute(method, &params).is_err());
        assert_eq!(engine.scene_revision(), before);
        assert_eq!(engine.minutes, 3.5);
        assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), bytes);
    }
}

#[test]
fn persistent_object_identity_load_is_atomic_even_when_display_time_fails() {
    let dir = temp_dir();
    let path = dir.join("epoch.stkcraft");
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    engine.execute("object.visible", &json!({"name":"Goldstone","visible":false})).unwrap();
    engine.execute("object.rename", &json!({"name":"Goldstone","newName":"Site"})).unwrap();
    engine.execute("object.rename", &json!({"name":"Site","newName":"Site2"})).unwrap();
    engine.execute("edit.undo", &Value::Null).unwrap();
    engine.execute("time.set", &json!({"minutes":3.5})).unwrap();
    let before = engine.scene_revision();
    let current = engine.require_scenario().unwrap().to_json_bytes().unwrap();
    let valid = Scenario::sample().to_json_bytes().unwrap();
    let mut input: Value = serde_json::from_slice(&valid).unwrap();
    // A representable TAI epoch outside the UTC table exercises a late display error.
    input["epochTai"]["seconds"] = json!(-1_000_000_000);
    let bytes = serde_json::to_vec(&input).unwrap();
    assert!(Scenario::from_json_bytes(&bytes).is_ok());
    std::fs::write(&path, &bytes).unwrap();
    let params = json!({"path":path});
    assert!(engine.execute("scenario.load", &params).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(engine.scene_revision(), before);
    assert_eq!(engine.minutes, 3.5);
    assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), current);
    assert_eq!((engine.undo_len(), engine.redo_len()), (1, 1));
    assert_eq!(engine.execute("object.visible", &json!({"name":"Site"})).unwrap()["visible"], false);
    std::fs::write(&path, &valid).unwrap();
    let reply = engine.execute("scenario.load", &params).unwrap();
    assert_eq!(reply["canUndo"], false);
    assert_eq!(reply["canRedo"], false);
    assert_eq!((engine.undo_len(), engine.redo_len()), (0, 0));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn save_load_reject_hostile_files_and_paths() {
    let dir = temp_dir();
    let mut engine = with_all_objects();
    let path = dir.join("valid.stkcraft");
    engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();

    let unknown_kind = text.replace("\"kind\":\"target\"", "\"kind\":\"ufo\"");
    std::fs::write(dir.join("kind.stkcraft"), unknown_kind).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": dir.join("kind.stkcraft").display().to_string()})).is_err());

    let path = dir.join("invalid.stkcraft");
    let history = (engine.undo_len(), engine.redo_len());
    let mut refuse = |document: &Value| {
        let bytes = serde_json::to_vec(document).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let error = engine.execute("scenario.load", &json!({"path":path})).unwrap_err();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), text.as_bytes());
        assert_eq!((engine.undo_len(), engine.redo_len()), history);
        error
    };
    let mut document: Value = serde_json::from_str(&text).unwrap();
    let sensor = document["objects"].as_array().unwrap().iter().position(|object| object["kind"] == "sensor").unwrap();
    let mut invalid = document.clone();
    invalid["objects"][sensor]["parentId"] = document["objects"][sensor]["objectId"].clone();
    refuse(&invalid);
    invalid["objects"][sensor]["parentId"] = json!(u32::MAX);
    invalid["lastObjectId"] = json!(u32::MAX);
    refuse(&invalid);
    let mut duplicate = document.clone();
    duplicate["objects"][sensor]["objectId"] = document["objects"][sensor]["parentId"].clone();
    refuse(&duplicate);
    for version in [11, 12, 13, 15, 99] {
        document["schemaVersion"] = json!(version);
        assert!(matches!(refuse(&document), EngineError::Scenario(ScenarioError::UnsupportedSchema(v)) if v == version));
    }

    let escape = dir.join("..").join("escape.stkcraft");
    assert!(engine.execute("scenario.save", &json!({"path": escape.display().to_string()})).is_err());
    assert!(engine.execute("scenario.load", &json!({"path": escape.display().to_string()})).is_err());

    let huge = dir.join("huge.stkcraft");
    std::fs::File::create(&huge).unwrap().set_len(MAX_SCENARIO_BYTES + 1).unwrap();
    assert!(engine.execute("scenario.load", &json!({"path": huge.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unknown_command_and_time_set_still_work() {
    let mut engine = Engine::new();
    assert!(engine.execute("nope.nope", &Value::Null).is_err());
    assert!(engine.execute("satellite.state", &json!({"name": "x"})).is_err());
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let set = engine.execute("time.set", &json!({"minutes": 2.5})).unwrap();
    assert_eq!(set.get("minutes").and_then(Value::as_f64), Some(2.5));
    assert!(engine.execute("time.set", &json!({"minutes": "x"})).is_err());
}

#[test]
fn report_generate_orbit_txt_csv_and_file() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let report =
        engine.execute("report.generate", &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "txt"})).unwrap();
    assert_eq!(report.get("kind").and_then(Value::as_str), Some("orbit"));
    assert_eq!(report.get("format").and_then(Value::as_str), Some("txt"));
    assert_eq!(report.get("count").and_then(Value::as_u64), Some(11));
    let content = report.get("content").and_then(Value::as_str).unwrap();
    assert!(content.contains("minutes"));
    assert!(content.contains("x_km"));

    let csv =
        engine.execute("report.generate", &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "csv"})).unwrap();
    let content = csv.get("content").and_then(Value::as_str).unwrap();
    assert!(
        content
            .strip_prefix("# EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)\n")
            .is_some_and(|rest| rest.starts_with("minutes,")),
        "zero-EOP comment line, then the header: {}",
        content
    );

    let dir = temp_dir();
    let path = dir.join("orbit.csv");
    let written = engine
        .execute(
            "report.generate",
            &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "csv", "path": path.display().to_string()}),
        )
        .unwrap();
    assert!(written.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
    let stored = std::fs::read_to_string(&path).unwrap();
    assert!(
        stored
            .strip_prefix("# EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)\n")
            .is_some_and(|rest| rest.starts_with("minutes,")),
        "zero-EOP comment line, then the header: {}",
        stored
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn subpoint_contract_uses_vallado_earth_state_and_distinguishes_motion() {
    let mut engine = vallado_00005();
    let state = engine.execute("object.state", &json!({"name":"Vanguard","minutes":0.,"frame":"itrf"})).unwrap();
    let basic = engine.execute("object.subpoint", &json!({"name":"Vanguard","minutes":0.})).unwrap();
    let motion = engine.execute("object.subpoint", &json!({"name":"Vanguard","minutes":0.,"kinematics":true})).unwrap();
    for field in ["latDeg", "lonDeg", "altKm", "epochTai"] {
        assert_eq!(basic[field], motion[field]);
    }
    for (reply, method, count) in [(&basic, "inverse", 1), (&motion, "kinematic", 2)] {
        assert_eq!(reply["longitudeDefined"], true);
        let c = &reply["stateContext"];
        assert_eq!(c["sources"], state["stateContext"]["sources"]);
        assert_eq!(c["accuracy"], "unverified");
        assert_eq!(c["geodetic"]["method"], method);
        assert_eq!(c["geodetic"]["earthRotationRequired"], true);
        assert_eq!(c["geodetic"]["formulas"].as_array().unwrap().len(), count);
        assert_eq!(c["geodetic"]["formulas"][0]["id"], "frames.geodetic.inverse");
    }
}

// Vallado et al., AIAA 2006-6753 Rev 3, appendices D/E, case 00005.
pub(super) fn vallado_00005() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"Vallado"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2000-06-27T18:50:19.733568Z","durationMinutes":720})).unwrap();
    engine
        .execute(
            "object.create.satellite",
            &json!({
                "name":"Vanguard", "body":"earth",
                "line1":"1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753",
                "line2":"2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667"
            }),
        )
        .unwrap();
    engine
}

#[test]
fn satellite_lighting_requires_solar_provenance_and_finds_both_penumbras() {
    let mut engine = vallado_00005();
    engine.execute("scenario.set", &json!({"startMinutes":0,"durationMinutes":720})).unwrap();
    let mut args = json!({"kind":"lighting","target":"Vanguard","stepSeconds":60,"toleranceSeconds":0.01});
    assert!(engine.execute("report.preview", &args).unwrap_err().to_string().contains("DE440s"));
    args["sunSource"] = json!("analyticPreview");
    let response = engine.execute("report.preview", &args).unwrap();
    let rows = response["intervals"].as_array().unwrap();
    assert!(rows.windows(3).any(|w| w[0]["state"] == "penumbra" && w[1]["state"] == "umbra" && w[2]["state"] == "penumbra"));
    assert_eq!(response["stateContext"]["lighting"]["sunSource"], "analyticPreview");
    assert_eq!(response["stateContext"]["accuracy"], "unverified");
    assert_eq!(response["count"], rows.len());
    let sum: u128 = rows.iter().map(|r| r["durationNs"].as_str().unwrap().parse::<u128>().unwrap()).sum();
    assert_eq!(sum, 720 * 60 * 1_000_000_000);
    args["expectedContextSha256"] = response["stateContext"]["lighting"]["contextSha256"].clone();
    assert_eq!(response, engine.execute("report.generate", &args).unwrap());
    args["stepSeconds"] = json!(30);
    assert!(matches!(engine.execute("report.preview", &args), Err(EngineError::StaleAnalysis)));
}

// Compare the published TEME state directly, including velocity.
#[test]
fn mission_identity_vallado_teme_vectors_at_epoch_and_six_hours() {
    let mut engine = vallado_00005();
    for (minutes, expected) in [
        (0.0, [7022.46529266, -1400.08296755, 0.03995155, 1.893841015, 6.405893759, 4.534807250]),
        (360.0, [-7154.03120202, -3783.17682504, -3536.19412294, 4.741887409, -4.151817765, -2.093935425]),
    ] {
        let reply = engine.execute("object.state", &json!({"name":"Vanguard","frame":"teme","minutes":minutes})).unwrap();
        assert_eq!(reply["unit"], "km");
        assert_eq!(reply["velocityUnit"], "km/s");
        for ((key, limit), reference) in [("x", 1e-4), ("y", 1e-4), ("z", 1e-4), ("vx", 1e-7), ("vy", 1e-7), ("vz", 1e-7)].into_iter().zip(expected) {
            let delta = (reply[key].as_f64().unwrap() - reference).abs();
            assert!(delta <= limit, "{key} at {minutes} min differs by {delta}");
        }
    }
}

// Check the derivative of the implemented secular trajectory on the published
// 00005 input. This does not validate the J2/J4 force model against observations.
#[test]
fn mission_identity_secular_velocity_follows_the_moving_orbital_plane() {
    let mut engine = vallado_00005();
    for model in ["j2", "j4"] {
        engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":model})).unwrap();
        let sample = |seconds: f64| engine.mission_state("Vanguard", Frame::Teme, 360.0 + seconds / 60.0).unwrap();
        let h = 0.125;
        let derivative =
            ((sample(h).position - sample(-h).position).scale(8.0) - (sample(2.0 * h).position - sample(-2.0 * h).position)).scale(1.0 / (12.0 * h));
        let difference = (sample(0.0).velocity - derivative).norm();
        assert!(difference < 1e-6, "{model} derivative mismatch {difference} km/s");
    }
}

#[test]
fn mission_identity_shared_by_state_access_and_report() {
    let mut engine = with_all_objects();
    let name = first_satellite(&engine);
    let object = engine.execute("object.state", &json!({"name":name,"frame":"icrf","minutes":0.0})).unwrap();
    let sat = engine.execute("satellite.state", &json!({"name":name,"minutes":0.0})).unwrap();
    let report = engine.execute("report.generate", &json!({"kind":"orbit","target":name,"fromMinutes":0,"toMinutes":1})).unwrap();
    let access = engine.execute("access.compute", &json!({"from":"SENSOR-1","to":name,"startMinutes":0,"stopMinutes":1})).unwrap();
    let scene = engine.require_scenario().unwrap();
    assert_eq!(object["objectId"], scene.object(&name).unwrap().id());
    assert_eq!(object["epochTai"], json!(scene.epoch));
    assert_eq!(object, sat);
    let src = &object["stateContext"]["sources"][0];
    assert_eq!(src["kind"], "tle");
    assert_eq!(src["model"], "sgp4");
    assert_eq!(src["contentSha256"].as_str().unwrap().len(), 64);
    assert_eq!(src["inputSha256"].as_str().unwrap().len(), 64);
    assert_eq!(src, &report["stateContext"]["sources"][0]);
    assert_eq!(src, &access["stateContext"]["sources"][1]);
    let mount = &access["stateContext"]["sources"][0];
    assert_eq!(mount["objectId"], scene.object("SENSOR-1").unwrap().id());
    assert_eq!(mount["positionSourceId"], scene.object("STATION").unwrap().id());
    assert_eq!(report["stateContext"]["startTai"], json!(scene.epoch));
    assert_eq!(report["stateContext"]["stopTai"], access["stateContext"]["stopTai"]);
    assert_eq!(report["stateContext"]["sampleTai"].as_array().unwrap().len(), report["rows"].as_array().unwrap().len());
    assert_eq!(access["stateContext"]["frame"], "ecef");
    assert_eq!(report["stateContext"]["frame"], "icrf");
    assert_eq!(access["stateContext"]["accuracy"], "unverified");
    assert_eq!(object["stateContext"]["eopSha256"], Value::Null);
    let supplied = engine.execute("report.generate", &json!({"kind":"access","windows":[]})).unwrap();
    assert_eq!(supplied["stateContext"], json!({"kind":"suppliedWindows","provenance":"unverified"}));
    assert_eq!(supplied["eopSource"], "unverified");
    assert!(!supplied["content"].as_str().unwrap().contains("zero_default"));
}

#[test]
fn mission_identity_separates_source_model_geometry_and_eop() {
    let mut engine = with_all_objects();
    let name = first_satellite(&engine);
    let sat = engine.require_scenario().unwrap().satellite(&name).unwrap();
    let OrbitSource::Tle { tle, .. } = &sat.orbit_source else { panic!("expected sample TLE") };
    let canonical = format!("{}\n{}\n", tle.line1, tle.line2);
    let state = engine.execute("satellite.state", &json!({"name":name})).unwrap();
    let first = &state["stateContext"]["sources"][0];
    assert_eq!(first["contentSha256"], format!("{:x}", Sha256::digest(canonical)));
    engine.execute("object.rename", &json!({"name":name,"newName":"TRACKED"})).unwrap();
    engine.execute("sensor.set", &json!({"name":"SENSOR-1","boresight":"tracking","target":"TRACKED"})).unwrap();
    let params = json!({"from":"SENSOR-1","to":"TARGET-1","startMinutes":-1,"stopMinutes":1,
        "step":15,"tolerance":0.1,"constraints":[{"type":"elevation","value":5},"los"]});
    let access = engine.execute("access.compute", &params).unwrap();
    let ctx = &access["stateContext"];
    assert_eq!(ctx["access"]["from"]["boresight"]["trackingSource"], *first);
    assert_eq!(ctx["access"]["stepSeconds"], 15.0);
    assert_eq!(ctx["access"]["toleranceSeconds"], 0.1);
    assert_eq!(ctx["access"]["constraints"], json!([{"type":"minElevation","minElevationDeg":5.0},"los"]));
    let report = json!({"kind":"access","from":"SENSOR-1","to":"TARGET-1","fromMinutes":-1,"toMinutes":1,
        "stepSeconds":15,"toleranceSeconds":0.1,"constraints":params["constraints"]});
    assert_eq!(engine.execute("report.generate", &report).unwrap()["stateContext"], *ctx);
    engine.execute("eop.set", &json!({"ut1MinusUtcS":0.2})).unwrap();
    let changed = engine.execute("satellite.state", &json!({"name":"TRACKED"})).unwrap();
    assert_eq!(changed["stateContext"]["sources"][0], *first);
    assert_eq!(changed["stateContext"]["eopSha256"].as_str().unwrap().len(), 64);
    engine.execute("propagator.set", &json!({"name":"TRACKED","propagator":"twobody"})).unwrap();
    let other = engine.execute("satellite.state", &json!({"name":"TRACKED"})).unwrap();
    let second = &other["stateContext"]["sources"][0];
    assert_eq!(second["model"], "twobody");
    assert_eq!(second["objectId"], first["objectId"]);
    assert_eq!(second["contentSha256"], first["contentSha256"]);
    assert_ne!(second["inputSha256"], first["inputSha256"]);
}

#[test]
fn command_entry_points_match_the_mission_state_service() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "GS", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    let minutes = 12.5;
    let state = engine.execute("object.state", &json!({"name": name, "frame": "icrf", "minutes": minutes})).unwrap();
    let computed = engine.execute("access.compute", &json!({"from": "GS", "to": name, "startMinutes": 0.0, "stopMinutes": 1440.0})).unwrap();

    let expected = engine.mission_state(&name, Frame::Icrf, minutes).unwrap();
    for (key, value) in [
        ("x", expected.position.x),
        ("y", expected.position.y),
        ("z", expected.position.z),
        ("vx", expected.velocity.x),
        ("vy", expected.velocity.y),
        ("vz", expected.velocity.z),
    ] {
        let actual = state[key].as_f64().unwrap();
        assert!((actual - value).abs() <= 1e-9 * value.abs().max(1.0), "{key}: command {actual} vs mission state {value}");
    }

    let scenario = engine.require_scenario().unwrap();
    let mission = engine.mission_snapshot();
    let request = AccessRequest {
        from: "GS".into(),
        to: name.clone(),
        start_minutes: 0.0,
        stop_minutes: 1440.0,
        step_s: scenario.access.step_seconds,
        tolerance_s: scenario.access.tolerance_seconds,
        constraints: Vec::new(),
    };
    let direct =
        stkcraft_access::compute_access_with_resolver(scenario, &request, &|object, frame, at| mission.mission_state(object, frame, at)).unwrap();
    let windows = computed["windows"].as_array().unwrap();
    assert!(!direct.is_empty(), "the sample satellite must pass over the facility within a day");
    assert_eq!(windows.len(), direct.len());
    for (window, reference) in windows.iter().zip(&direct) {
        assert_eq!(window["startMinutes"].as_f64(), Some(reference.start_minutes));
        assert_eq!(window["endMinutes"].as_f64(), Some(reference.stop_minutes));
    }
}

#[test]
fn access_and_orbit_report_never_use_a_saved_tle_for_an_spk_satellite() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-4321);
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"GS", "lat":0.0, "lon":0.0, "height":0.0})).unwrap();
    let access = engine.execute("access.compute", &json!({"from":"GS", "to":name, "startMinutes":0.0, "stopMinutes":1.0})).unwrap_err();
    assert!(access.to_string().contains("SPK"), "{access}");
    let report = engine.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0})).unwrap_err();
    assert!(report.to_string().contains("SPK"), "{report}");
}

#[test]
fn report_generate_access_from_windows_and_compute() {
    let mut engine = sample_engine();
    let report = engine
        .execute(
            "report.generate",
            &json!({"kind": "access", "windows": [{"startMinutes": 1.0, "endMinutes": 3.0}, {"startMinutes": 5.0, "endMinutes": 6.5}]}),
        )
        .unwrap();
    assert_eq!(report.get("count").and_then(Value::as_u64), Some(2));
    let rows = report.get("rows").and_then(Value::as_array).unwrap();
    assert_eq!(rows.first().and_then(|row| row.get(2)).and_then(Value::as_str), Some("2.000"));

    engine.execute("object.create.facility", &json!({"body": "earth", "name": "GS", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
    let computed = engine
            .execute(
                "report.generate",
                &json!({"kind": "access", "from": "GS", "to": "ISS (ZARYA)", "fromMinutes": 0.0, "toMinutes": 1440.0, "constraints": [{"type": "elevation", "minElevationDeg": 10.0}]}),
            )
            .unwrap();
    assert!(computed.get("count").and_then(Value::as_u64).unwrap_or(0) > 0, "computed access windows: {computed}");

    let empty = engine.execute("report.generate", &json!({"kind": "access", "windows": []}));
    assert_eq!(empty.unwrap()["count"], 0);
}

#[test]
fn report_generate_object_and_errors() {
    let mut engine = sample_engine();
    let report = engine.execute("report.generate", &json!({"kind": "object"})).unwrap();
    assert_eq!(report.get("kind").and_then(Value::as_str), Some("object"));
    assert_eq!(report.get("count").and_then(Value::as_u64), Some(2));

    assert!(engine.execute("report.generate", &json!({"kind": "bogus"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind": "orbit"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind": "orbit", "target": "NOPE"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind": "object", "format": "xml"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind": "object", "windows": "x"})).is_err());

    let dir = temp_dir();
    let escape = dir.join("..").join("escape.csv");
    assert!(engine.execute("report.generate", &json!({"kind": "object", "format": "csv", "path": escape.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn report_chart_svg_and_png() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let dir = temp_dir();
    let svg_path = dir.join("orbit.svg");
    let svg = engine
            .execute(
                "report.chart",
                &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "svg", "path": svg_path.display().to_string(), "width": 320, "height": 200}),
            )
            .unwrap();
    assert!(svg.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
    let content = std::fs::read_to_string(&svg_path).unwrap();
    assert!(content.starts_with("<svg"));

    let png_path = dir.join("orbit.png");
    engine
            .execute(
                "report.chart",
                &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "png", "path": png_path.display().to_string(), "width": 320, "height": 200}),
            )
            .unwrap();
    let bytes = std::fs::read(&png_path).unwrap();
    assert_eq!(bytes.get(..8), Some([137, 80, 78, 71, 13, 10, 26, 10].as_slice()));

    assert!(
        engine.execute("report.chart", &json!({"kind": "orbit", "target": name, "format": "jpg", "path": svg_path.display().to_string()})).is_err()
    );
    assert!(
        engine
            .execute("report.chart", &json!({"kind": "orbit", "target": name, "format": "png", "path": png_path.display().to_string(), "width": 0}))
            .is_err()
    );
    assert!(
        engine
            .execute(
                "report.chart",
                &json!({"kind": "orbit", "target": name, "format": "png", "path": png_path.display().to_string(), "width": 5000})
            )
            .is_err()
    );
    assert!(engine.execute("report.chart", &json!({"kind": "object", "format": "svg"})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

fn push_i32(bytes: &mut [u8], offset: usize, value: i32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn push_f64(bytes: &mut [u8], offset: usize, value: f64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

/// Minimal SPK type 9 DAF with one segment: target 42 around center 0, et -60..60.
fn synthetic_spk() -> Vec<u8> {
    let mut bytes = vec![0u8; 1024 * 9];
    bytes[0..8].copy_from_slice(b"DAF/SPK ");
    push_i32(&mut bytes, 8, 2);
    push_i32(&mut bytes, 12, 6);
    push_i32(&mut bytes, 76, 2);
    push_f64(&mut bytes, 1024, 0.0);
    push_f64(&mut bytes, 1032, 0.0);
    push_f64(&mut bytes, 1040, 1.0);
    let summary = 1048;
    push_f64(&mut bytes, summary, -60.0);
    push_f64(&mut bytes, summary + 8, 60.0);
    push_i32(&mut bytes, summary + 16, 42);
    push_i32(&mut bytes, summary + 20, 0);
    push_i32(&mut bytes, summary + 24, 1);
    push_i32(&mut bytes, summary + 28, 9);
    push_i32(&mut bytes, summary + 32, 1025);
    push_i32(&mut bytes, summary + 36, 1040);
    let data = 8192;
    let states = [(-60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0), (60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0)];
    let mut word = data;
    for (_, x, y, z, vx, vy, vz) in states {
        for value in [x, y, z, vx, vy, vz] {
            push_f64(&mut bytes, word, value);
            word += 8;
        }
    }
    // NAIF type 9 layout after the states: the epochs, the degree (1) and N (2).
    for value in states.map(|state| state.0).into_iter().chain([1.0, 2.0]) {
        push_f64(&mut bytes, word, value);
        word += 8;
    }
    bytes
}
#[test]
#[ignore = "requires external NAIF de440s.bsp and moon_pa_de440_200625.bpc"]
fn kernel_load_list_state_and_orientation() {
    let mut engine = Engine::new();
    let loaded = load_naif_kernel(&mut engine, "de440s.bsp");
    assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("spk"));
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert_eq!(list.get("count").and_then(Value::as_u64), Some(1));
    let kernel = list.get("kernels").and_then(Value::as_array).and_then(|kernels| kernels.first()).unwrap();
    assert_eq!(kernel.get("kind").and_then(Value::as_str), Some("spk"));
    assert_eq!(kernel["frame1Axes"], "icrf");
    let state = engine.execute("kernel.state", &json!({"target":399,"center":0,"et":0.0})).unwrap();
    assert_eq!(state["kernels"][0]["frame1Axes"], "icrf");

    let segments = kernel.get("segments").and_then(Value::as_array).unwrap();
    assert!(!segments.is_empty());
    assert!(segments.iter().any(|segment| segment.get("target").and_then(Value::as_i64) == Some(3)));

    load_naif_kernel(&mut engine, "moon_pa_de440_200625.bpc");
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    let kernels = list.get("kernels").and_then(Value::as_array).unwrap();
    let pck = kernels.iter().find(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("pck")).expect("pck kernel");
    let segment = pck.get("segments").and_then(Value::as_array).and_then(|segments| segments.first()).expect("pck segment");
    let body = segment.get("body").and_then(Value::as_i64).expect("body") as i32;
    let frame = segment.get("frame").and_then(Value::as_i64).expect("frame") as i32;
    let start = segment.get("startEt").and_then(Value::as_f64).expect("start");
    let stop = segment.get("stopEt").and_then(Value::as_f64).expect("stop");
    let et = (start + stop) * 0.5;
    let orientation = engine.execute("kernel.orientation", &json!({"body": body, "frame": frame, "et": et})).unwrap();
    assert_eq!(orientation.get("kind").and_then(Value::as_str), Some("pck"));
    let quaternion = orientation.get("quaternion").and_then(Value::as_array).expect("quaternion");
    assert_eq!(quaternion.len(), 4);
    assert!(quaternion.iter().all(|value| value.as_f64().is_some_and(f64::is_finite)));
}

#[test]
fn kernel_state_with_synthetic_spk() {
    let dir = temp_dir();
    // Same filename as a catalog entry, different bytes. Never infer axes from the name.
    let path = dir.join("de440s.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    let mut engine = Engine::new();
    let loaded = engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("spk"));
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    let segment = list
        .get("kernels")
        .and_then(Value::as_array)
        .and_then(|kernels| kernels.first())
        .and_then(|kernel| kernel.get("segments"))
        .and_then(Value::as_array)
        .and_then(|segments| segments.first())
        .expect("synthetic segment");
    assert_eq!(segment.get("target").and_then(Value::as_i64), Some(42));
    assert_eq!(segment.get("center").and_then(Value::as_i64), Some(0));
    assert_eq!(segment.get("dataType").and_then(Value::as_i64), Some(9));
    let state = engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 0.0})).unwrap();
    assert_eq!(list["kernels"][0]["frame1Axes"], "j2000");
    assert_eq!(state["kernels"][0]["frame1Axes"], "j2000");
    assert!(spk_source_metadata(&[], &[0]).is_err());
    let x = state.get("x").and_then(Value::as_f64).expect("x");
    assert!((x - 6950.0).abs() < 1.0, "interpolated x: {x}");
    assert_eq!(state.get("unit").and_then(Value::as_str), Some("km"));
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn kernel_count_limit_rejects_manual_and_prepared_install_atomically() {
    let dir = temp_dir();
    let text_path = dir.join("extra.tls");
    std::fs::write(&text_path, "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
    let spk_path = dir.join("prepared.bsp");
    let bytes = synthetic_spk();
    std::fs::write(&spk_path, &bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let prepared = Engine::prepare_verified_spk(&spk_path, &hash).unwrap();
    let mut engine = Engine::new();
    for index in 0..64 {
        engine.kernels.push(
            LoadedKernel {
                origin: KernelLoadOrigin::Manual,
                path: dir.join(format!("existing-{index}")),
                bytes: 1,
                text_sha256: None,
                content_sha256: String::new(),
                data: KernelData::Lsk(Lsk::default()),
            }
            .into(),
        );
    }
    assert!(engine.execute("kernel.load", &json!({"path":text_path})).is_err());
    assert_eq!(engine.kernels.len(), 64);
    assert!(engine.install_verified_spk(prepared).is_err());
    assert_eq!(engine.kernels.len(), 64);
}

#[test]
fn kernel_memory_budget_rejects_overflow_and_leaves_collection_intact() {
    let dir = temp_dir();
    let path = dir.join("extra.tls");
    std::fs::write(&path, "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
    let mut engine = Engine::new();
    engine.kernels.push(
        LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: dir.join("prior"),
            bytes: MAX_KERNEL_RESIDENT_WEIGHT,
            text_sha256: None,
            content_sha256: String::new(),
            data: KernelData::Lsk(Lsk::default()),
        }
        .into(),
    );
    let before = engine.kernels.len();
    let error = engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap_err();
    assert!(error.to_string().contains("memory budget"));
    assert_eq!(engine.kernels.len(), before);
    let overflow = LoadedKernel {
        origin: KernelLoadOrigin::Manual,
        path: dir.join("overflow"),
        bytes: u64::MAX,
        text_sha256: None,
        content_sha256: String::new(),
        data: KernelData::Lsk(Lsk::default()),
    };
    assert!(check_kernel_capacity(&[], &overflow).is_err());
}

#[test]
fn kernel_text_and_meta_files_load() {
    let dir = temp_dir();
    let fk_path = dir.join("frames.tf");
    std::fs::write(&fk_path, "KPL/FK\n\n\\begindata\nFRAME_TEST_FRAME = 99\n").unwrap();
    let lsk_path = dir.join("leapseconds.tls");
    std::fs::write(&lsk_path, "KPL/LSK\n\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
    let mut engine = Engine::new();
    let loaded = engine.execute("kernel.load", &fixture_kernel_params((fk_path.display().to_string()).as_ref())).unwrap();
    assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("fk"));
    let lsk_name = lsk_path.display().to_string();
    let meta_path = dir.join("mission.tm");
    std::fs::write(&meta_path, format!("KPL/MK\n\n\\begindata\nKERNELS_TO_LOAD = ( '{lsk_name}' )\n")).unwrap();
    let loaded = engine.execute("kernel.load", &fixture_kernel_params((meta_path.display().to_string()).as_ref())).unwrap();
    assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("meta"));
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    let kernels = list.get("kernels").and_then(Value::as_array).unwrap();
    assert!(kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("fk")));
    assert!(kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("meta")));
    assert_eq!(loaded["mode"], "metadata-only");
    assert!(!kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("lsk")));
    let count = kernels.len();
    engine.execute("kernel.load", &fixture_kernel_params((lsk_path.display().to_string()).as_ref())).unwrap();
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert_eq!(list.get("count").and_then(Value::as_u64), Some(count as u64 + 1));
    assert!(engine.execute("kernel.load", &json!({"path": lsk_path.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kernel_errors_are_clear() {
    let mut engine = Engine::new();
    let no_spk = engine.execute("kernel.state", &json!({"target": 399, "et": 0.0}));
    assert!(no_spk.is_err());
    assert!(no_spk.unwrap_err().to_string().contains("no SPK kernel loaded"));
    let no_pck = engine.execute("kernel.orientation", &json!({"body": 301, "frame": 1, "et": 0.0}));
    assert!(no_pck.is_err());
    assert!(engine.execute("kernel.orientation", &json!({"frame": 1, "et": 0.0})).is_err());

    let dir = temp_dir();
    let missing = dir.join("missing.bsp");
    assert!(engine.execute("kernel.load", &json!({"path": missing.display().to_string()})).is_err());
    let escape = dir.join("..").join("escape.bsp");
    assert!(engine.execute("kernel.load", &json!({"path": escape.display().to_string()})).is_err());
    assert!(engine.execute("kernel.load", &json!({"path": dir.display().to_string()})).is_err());

    let corrupt = dir.join("corrupt.bsp");
    let mut bytes = b"DAF/SPK ".to_vec();
    bytes.resize(100, 0);
    std::fs::write(&corrupt, bytes).unwrap();
    assert!(engine.execute("kernel.load", &json!({"path": corrupt.display().to_string()})).is_err());
    let text_path = dir.join("notes.txt");
    std::fs::write(&text_path, "not a SPICE kernel\n").unwrap();
    assert!(engine.execute("kernel.load", &json!({"path": text_path.display().to_string()})).is_err());

    let synthetic_path = dir.join("synthetic.bsp");
    std::fs::write(&synthetic_path, synthetic_spk()).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((synthetic_path.display().to_string()).as_ref())).unwrap();
    let unknown = engine.execute("kernel.state", &json!({"target": 999, "center": 0, "et": 0.0}));
    assert!(unknown.is_err());
    assert!(unknown.unwrap_err().to_string().contains("no SPK state"));
    let outside = engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 1.0e12}));
    assert!(outside.is_err());
    assert!(outside.unwrap_err().to_string().contains("outside"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn http_execution_requires_an_explicit_application_service() {
    let mut engine = Engine::new();
    engine.set_ai_enabled(true);
    engine.set_ai_provider(AiProvider::Http);
    engine.set_ai_api_key(Some("fixture-key".into()));
    engine.ai_config_mut().api_key_env = "STKCRAFT_UNSET_SERVICE_TEST_KEY".into();
    engine.ai_config_mut().endpoint = "http://127.0.0.1:1".into();
    let error = engine.execute("ai.ask", &json!({"question":"fixture", "consent":true})).unwrap_err().to_string();
    assert!(error.contains("not installed"), "engine must not construct an HTTP implementation: {error}");
}

#[test]
fn knowledge_status_reports_bindings_without_claiming_authorization_or_liveness() {
    let mut engine = Engine::new();
    let status = engine.execute("knowledge.status", &Value::Null).unwrap();
    let modules = &status["modules"];
    assert_eq!(modules.as_object().map(serde_json::Map::len), Some(6));
    assert_eq!(modules["time"]["binding"], "rust");
    assert_eq!(
        modules["time"]["implicitEt"]["evidence"],
        json!({
            "server":"stkcraft-time","tool":"scientific_evidence","arguments":{"algorithm":"implicit_et"}
        })
    );
    assert_eq!(modules["time"]["implicitEt"]["rate"], "dET/dTAI");
    assert_eq!(modules["time"]["lsk"]["effective"], "UTC midnight");
    assert_eq!(modules["time"]["lsk"]["maxTransitions"], 128);
    assert_eq!(modules["time"]["lsk"]["fileIdentity"], "SHA-256");
    assert_eq!(modules["time"]["lsk"]["proof"], "Stkcraft.module_lsk");
    assert_eq!(modules["time"]["lsk"]["certified"], false);
    assert_eq!(modules["geometry"]["binding"], "rust");
    assert_eq!(modules["geometry"]["surface"]["formula"], "frames.geodetic.spheroid");
    assert_eq!(modules["geometry"]["surface"]["terrain"], false);
    let attitude = &modules["geometry"]["attitude"];
    assert_eq!(attitude["order"], json!(["w", "x", "y", "z"]));
    assert_eq!(attitude["scalar"], "nonnegative");
    assert!(modules["geometry"]["calls"].as_array().unwrap().contains(&json!("matrix_to_quaternion")));
    let axes = &modules["geometry"]["localAxes"];
    assert_eq!(axes["rows"], json!(["east", "north", "up"]));
    assert_eq!(axes["translation"], false);
    for (route, theorem) in [(attitude, "Stkcraft.rotation_quaternion"), (axes, "Stkcraft.local_enu")] {
        assert_eq!(route["certified"], false);
        let record = engine.execute("knowledge.search", &json!({"query":route["formula"]})).unwrap();
        let evidence = &record["formula"]["evidence"];
        assert_eq!(evidence["scopedProof"]["theorem"], theorem);
        assert_eq!(evidence["algorithmStatus"], "unproved");
        assert_eq!(evidence["rustCorrespondence"], "unverified");
    }
    let records = &modules["geometry"]["spkRecords"];
    assert_eq!(records["types"], json!([2, 3, 9, 13]));
    assert_eq!(records["selection"], "spk.records.window_start");
    assert_eq!(records["chebyshevSelection"], "spk.records.ChebyshevSelection");
    assert_eq!(records["coverage"], "closed segment ET");
    assert_eq!(records["segmentPriority"], "host");
    assert_eq!(records["oddTie"], "later");
    assert_eq!(records["evenNode"], "precedingBracket");
    assert_eq!(records["certified"], false);
    assert!(modules["geometry"]["calls"].as_array().unwrap().contains(&json!("spk.records.sampled_window_in_segment")));
    assert_eq!(modules["environment"]["binding"], "externalMcp");
    let samples = &modules["environment"]["samples"];
    assert_eq!(samples["hostEntry"], "Engine::sample_spaceenv");
    assert_eq!(samples["field"]["tool"], "spaceenv_magnetic_field");
    assert_eq!(samples["field"]["output"], "geodetic NED T");
    assert_eq!(samples["spectrum"]["tool"], "spaceenv_radiation_spectrum");
    assert_eq!(samples["spectrum"]["geographicMapping"], false);
    assert_eq!(samples["spectrum"]["missing"], "unavailable_or_below_resolution");
    assert_eq!(samples["certified"], false);
    for field in ["coefficient_inputs", "radiation_inputs", "path", "session", "credentials"] {
        assert!(!samples.to_string().contains(field));
    }
    assert_eq!(modules["environment"]["drag"]["legacy"], "legacyExponential");
    assert_eq!(modules["environment"]["drag"]["hostEntry"], "Engine::hpop_with_spaceenv");
    assert_eq!(modules["environment"]["drag"]["certified"], false);
    assert_eq!(modules["formal"]["binding"], "proofIndex");
    let (_, _, safety_digest) = crate::modules::releases::PUBLIC.into_iter().find(|(domain, _, _)| *domain == "safety").unwrap();
    assert_eq!(
        modules["safety"],
        json!({"binding":"externalService","recipient":"spacesafety","exchange":["state","covariance"],"requiresAuthorization":true,
             "changelog":format!("https://github.com/spacelibres/spacesafety/blob/{}/CHANGELOG.md",crate::modules::releases::SAFETY_REVISION),
             "changelogSha256":safety_digest,
             "revision":crate::modules::releases::SAFETY_REVISION,"referenceOnly":true,"referenceVersion":crate::modules::releases::SAFETY_REFERENCE_VERSION,
             "covarianceCheck":{"formula":"stats.covariance.psd","encoding":"lower21","dimension":6,"regularization":false,
             "opm":{"standard":"CCSDS 502.0-B-3","encodings":["KVN","XML"],"frame":"Opm::covariance_frame",
                "entriesIfPresent":21,"implicitZeros":false,"frameConversion":false,"automaticHandoff":false,
                "review":{"api":"Engine::handoff_spacesafety_pair","source":"PairInput::Opm","version":"3.0","pin":"SHA-256",
                  "requires":["objectId","objectName","stateIdentity","exactEpoch","exactState","psd","pairAuthorization"],
                  "timeSystems":["UTC","TAI","TT","GPS"],"center":"EARTH","frame":"ICRF","frameEpoch":false,"mcpDelivery":false}}}})
    );
    assert_eq!(modules["identity"], json!({"binding":"privateService"}));
    assert!(modules.as_object().unwrap().values().all(|m| m.get("available").is_none()));
    let query = &modules["safety"]["covarianceCheck"]["formula"];
    let record = engine.execute("knowledge.search", &json!({"query":query})).unwrap();
    let evidence = &record["formula"]["evidence"];
    assert_eq!(evidence["scopedProof"]["theorem"], "Stkcraft.covariance_packed64");
    let statement = evidence["scopedProof"]["statement"].as_str().unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(statement.contains("Fin 21 → Fin (2^64)") && statement.contains("packedIndex"));
    assert!(statement.contains("packedVerdict raw = none ↔") && statement.contains("2047"));
    assert!(statement.contains("some true ↔ psd") && statement.contains("some false ↔ ¬ psd"));
    assert!(evidence["scopedProof"]["remaining"].as_str().unwrap().contains("statistical calibration"));
    assert_eq!(evidence["algorithmStatus"], "unproved");
    assert_eq!(evidence["rustCorrespondence"], "unverified");
    assert_eq!(evidence["regression"], "covariance_matches_principal_minors");
}

#[test]
fn knowledge_commands_are_consistent_with_sources() {
    let mut engine = Engine::new();
    let status = engine.execute("knowledge.status", &Value::Null).unwrap();
    assert_eq!(status.get("schemaVersion").and_then(Value::as_u64), Some(1));
    assert_eq!(status.get("objects").and_then(Value::as_u64), Some(12));
    assert_eq!(status.get("skills").and_then(Value::as_u64), Some(12));
    assert!(status.get("commands").and_then(Value::as_u64).unwrap_or(0) > 20);
    assert!(status.get("formulas").and_then(Value::as_u64).unwrap_or(0) >= 10);
    assert!(status.get("docs").and_then(Value::as_u64).unwrap_or(0) > 10);

    let list = engine.execute("knowledge.list", &Value::Null).unwrap();
    assert_eq!(list.get("objects").and_then(Value::as_array).map(Vec::len), Some(12));
    assert_eq!(list.get("skills").and_then(Value::as_array).map(Vec::len), Some(12));

    let search = engine.execute("knowledge.search", &json!({"query": "satellite", "limit": 5})).unwrap();
    assert!(search.get("total").and_then(Value::as_u64).unwrap_or(0) > 0, "search: {search}");
    assert!(search.get("hits").and_then(Value::as_array).map(|hits| !hits.is_empty()).unwrap_or(false));
    assert!(engine.execute("knowledge.search", &json!({"limit": 5})).is_err());
    assert!(engine.execute("knowledge.search", &json!({"query": "x", "limit": 51})).is_err());

    let skill = engine.execute("knowledge.skill", &json!({"id": "Satellite"})).unwrap();
    assert_eq!(skill.get("objectType").and_then(Value::as_str), Some("Satellite"));
    assert!(skill.get("properties").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
    assert!(skill.get("commands").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
    assert!(skill.get("formulas").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
    assert!(engine.execute("knowledge.skill", &json!({"id": "NOPE"})).is_err());

    let system = engine.execute("knowledge.system", &Value::Null).unwrap();
    assert_eq!(system.get("uri").and_then(Value::as_str), Some("stkcraft://knowledge/system"));
    assert!(system.get("markdown").and_then(Value::as_str).unwrap_or_default().contains("STKCraft system knowledge"));
}

#[test]
fn knowledge_write_and_check_detect_drift() {
    let dir = temp_dir();
    let root = dir.join("knowledge");
    let written = write_knowledge_files(&root).unwrap();
    assert!(written.files > 0);
    assert!(written.bytes > 0);
    assert!(root.join("pack.json").is_file());
    let checked = check_knowledge_files(&root).unwrap();
    assert!(checked.up_to_date, "missing={:?} changed={:?}", checked.missing, checked.changed);

    let pack_path = root.join("pack.json");
    let mut contents = std::fs::read_to_string(&pack_path).unwrap();
    contents.push(' ');
    std::fs::write(&pack_path, contents).unwrap();
    let drifted = check_knowledge_files(&root).unwrap();
    assert!(!drifted.up_to_date);
    assert!(drifted.changed.iter().any(|path| path == "pack.json"));

    std::fs::remove_file(root.join("skills/index.json")).unwrap();
    let missing = check_knowledge_files(&root).unwrap();
    assert!(missing.missing.iter().any(|path| path == "skills/index.json"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scenario_epoch_preserves_subseconds_and_rejects_invalid_leaps() {
    let epoch = parse_scenario_epoch(&json!("2000-01-01T00:00:00.750Z")).unwrap();
    assert_eq!(epoch.tai_nanoseconds(), 750_000_000);
    assert!(parse_scenario_epoch(&json!("2027-12-31T23:59:60Z")).is_err());
}

#[test]
fn scenario_new_creates_an_empty_scenario() {
    let mut engine = sample_engine();
    let info = engine.execute("scenario.new", &json!({"name": "Blank"})).unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some("Blank"));
    let scenario = engine.scenario.as_ref().expect("scenario");
    assert_eq!(scenario.total_objects(), 0);
    assert!(scenario.satellites.is_empty() && scenario.facilities.is_empty() && scenario.targets.is_empty() && scenario.sensors.is_empty());
}

#[test]
fn scenario_set_updates_fields_and_is_undoable() {
    let mut engine = sample_engine();
    let original = engine.execute("scenario.info", &Value::Null).unwrap();
    let original_name = original.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    let info = engine
        .execute(
            "scenario.set",
            &json!({
                "name": "Mission X",
                "epoch": "2026-02-01T00:00:00Z",
                "duration": 120.0,
                "centralBody": "moon",
                "display": {"lengthUnit": "mi", "timeFormat": "utcg"}
            }),
        )
        .unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some("Mission X"));
    assert!(info.get("epoch").and_then(Value::as_str).unwrap_or_default().contains("2026-02-01"));
    assert_eq!(info.get("durationMinutes").and_then(Value::as_f64), Some(120.0));
    assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("moon"));
    assert_eq!(info.get("lengthUnit").and_then(Value::as_str), Some("mi"));
    assert_eq!(info.get("timeFormat").and_then(Value::as_str), Some("utcg"));
    assert_eq!(info.get("minutes").and_then(Value::as_f64), Some(0.0));

    assert_eq!(engine.execute("edit.undo", &Value::Null).unwrap().get("undone").and_then(Value::as_bool), Some(true));
    let undone = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(undone.get("name").and_then(Value::as_str), Some(original_name.as_str()));
    assert_eq!(undone.get("lengthUnit").and_then(Value::as_str), Some("km"));
}

#[test]
fn scenario_set_rejects_invalid_parameters_without_mutating() {
    let mut engine = sample_engine();
    let name = engine.execute("scenario.info", &Value::Null).unwrap().get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    assert!(engine.execute("scenario.set", &json!({})).is_err());
    assert!(engine.execute("scenario.set", &json!({"name": ""})).is_err());
    assert!(engine.execute("scenario.set", &json!({"epoch": "not-a-date"})).is_err());
    assert!(engine.execute("scenario.set", &json!({"duration": -1.0})).is_err());
    assert!(engine.execute("scenario.set", &json!({"centralBody": "phoebe"})).is_err());
    assert!(engine.execute("scenario.set", &json!({"lengthUnit": "parsec"})).is_err());
    assert!(engine.execute("scenario.set", &json!({"timeFormat": "nope"})).is_err());
    assert!(engine.execute("scenario.set", &json!({"display": {"lengthUnit": 5}})).is_err());
    let info = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(info.get("name").and_then(Value::as_str), Some(name.as_str()), "failed sets must roll back");
}

#[test]
fn persistent_object_identity_visibility_follows_history_without_leaking_across_projects() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    let visible = |engine: &mut Engine, name: &str| engine.execute("object.visible", &json!({"name":name})).unwrap()["visible"].as_bool().unwrap();
    let sensor = "Goldstone Sensor";
    engine.execute("object.visible", &json!({"name":sensor,"visible":false})).unwrap();
    engine.execute("object.rename", &json!({"name":sensor,"newName":"Tracking"})).unwrap();
    engine.execute("edit.undo", &Value::Null).unwrap();
    assert!(!visible(&mut engine, sensor));
    engine.execute("edit.redo", &Value::Null).unwrap();
    assert!(!visible(&mut engine, "Tracking"));
    engine.execute("object.delete", &json!({"name":"Tracking"})).unwrap();
    engine.execute("object.create.sensor", &json!({"name":"Tracking","parent":"Goldstone","halfAngleDeg":45,"azDeg":0,"elDeg":90})).unwrap();
    assert!(visible(&mut engine, "Tracking"));
    engine.execute("edit.undo", &Value::Null).unwrap();
    engine.execute("edit.undo", &Value::Null).unwrap();
    assert!(!visible(&mut engine, "Tracking"));
    engine.execute("scenario.demo", &Value::Null).unwrap();
    assert!(visible(&mut engine, sensor));
}

#[test]
fn object_visibility_can_be_set_queried_and_follows_rename() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let hidden = engine.execute("object.visible", &json!({"name": name, "visible": false})).unwrap();
    assert_eq!(hidden.get("visible").and_then(Value::as_bool), Some(false));
    let queried = engine.execute("object.visible", &json!({"name": name})).unwrap();
    assert_eq!(queried.get("visible").and_then(Value::as_bool), Some(false));

    let list = engine.execute("object.list", &Value::Null).unwrap();
    assert_eq!(object_value(&list, &name).and_then(|object| object.get("visible")).and_then(Value::as_bool), Some(false));
    let info = engine.execute("object.info", &json!({"name": name})).unwrap();
    assert_eq!(info.get("visible").and_then(Value::as_bool), Some(false));

    engine.execute("object.visible", &json!({"name": name, "visible": true})).unwrap();
    assert_eq!(engine.execute("object.visible", &json!({"name": name})).unwrap().get("visible").and_then(Value::as_bool), Some(true));

    assert!(engine.execute("object.visible", &json!({"name": "NOPE"})).is_err());
    assert!(engine.execute("object.visible", &json!({"name": name, "visible": "yes"})).is_err());
    assert!(engine.execute("object.visible", &json!({})).is_err());

    engine.execute("object.visible", &json!({"name": name, "visible": false})).unwrap();
    let new_name = format!("{name}-2");
    engine.execute("object.rename", &json!({"name": name, "newName": new_name})).unwrap();
    assert_eq!(engine.execute("object.visible", &json!({"name": new_name})).unwrap().get("visible").and_then(Value::as_bool), Some(false));
    engine.execute("object.remove", &json!({"name": new_name})).unwrap();
    assert!(engine.execute("object.visible", &json!({"name": new_name})).is_err());
}

#[test]
fn scenario_demo_adds_stations_target_sensor_and_access_settings() {
    let mut engine = sample_engine();
    let sample = engine.execute("scenario.info", &Value::Null).unwrap();
    assert_eq!(sample.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
    assert_eq!(sample.get("objectCount").and_then(Value::as_u64), Some(2));

    let demo = engine.execute("scenario.demo", &Value::Null).unwrap();
    assert_eq!(demo.get("name").and_then(Value::as_str), Some("Demo Scenario (historical TLE: 2026-11-08)"));
    assert_eq!(demo.get("objectCount").and_then(Value::as_u64), Some(6));
    let names = demo.get("objects").and_then(Value::as_array).expect("objects");
    for name in ["ISS (ZARYA)", "Goldstone", "Madrid", "Target-A", "Goldstone Sensor"] {
        assert!(names.iter().any(|value| value.as_str() == Some(name)), "demo has {name}");
    }
    assert_eq!(demo.get("canUndo").and_then(Value::as_bool), Some(false));

    let list = engine.execute("object.list", &Value::Null).unwrap();
    let goldstone = object_value(&list, "Goldstone").expect("Goldstone");
    assert_eq!(goldstone.get("kind").and_then(Value::as_str), Some("facility"));
    assert_eq!(goldstone.get("latDeg").and_then(Value::as_f64), Some(35.426));
    assert_eq!(goldstone.get("lonDeg").and_then(Value::as_f64), Some(-116.89));
    let madrid = object_value(&list, "Madrid").expect("Madrid");
    assert_eq!(madrid.get("latDeg").and_then(Value::as_f64), Some(40.537));
    assert_eq!(madrid.get("lonDeg").and_then(Value::as_f64), Some(-4.249));
    let target = object_value(&list, "Target-A").expect("Target-A");
    assert_eq!(target.get("kind").and_then(Value::as_str), Some("target"));
    let sensor = object_value(&list, "Goldstone Sensor").expect("sensor");
    assert_eq!(sensor.get("kind").and_then(Value::as_str), Some("sensor"));
    assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("Goldstone"));
    assert_eq!(sensor.get("fov").and_then(|fov| fov.get("type")).and_then(Value::as_str), Some("cone"));
    assert_eq!(sensor.get("fov").and_then(|fov| fov.get("halfAngleDeg")).and_then(Value::as_f64), Some(45.0));
    assert_eq!(sensor.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
    assert_eq!(sensor.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));

    let access =
        engine.execute("access.compute", &json!({"from": "Goldstone", "to": "ISS (ZARYA)", "startMinutes": 0.0, "stopMinutes": 1.0})).unwrap();
    let settings = engine.execute("access.settings", &Value::Null).unwrap();
    assert_eq!(settings.get("stepSeconds").and_then(Value::as_f64), Some(30.0));
    assert_eq!(settings.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
    assert_eq!(access.get("stepSeconds").and_then(Value::as_f64), Some(30.0));

    let sample_again = engine.execute("scenario.sample", &Value::Null).unwrap();
    assert_eq!(sample_again.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
    assert_eq!(sample_again.get("objectCount").and_then(Value::as_u64), Some(2));
}

#[test]
fn kernel_bodies_lists_each_segment_with_its_source() {
    let mut engine = Engine::new();
    assert!(engine.execute("kernel.bodies", &Value::Null).is_err());
    let dir = temp_dir();
    let first = dir.join("first.bsp");
    let second = dir.join("second.bsp");
    std::fs::write(&first, synthetic_spk()).unwrap();
    std::fs::write(&second, synthetic_spk()).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((first.display().to_string()).as_ref())).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((second.display().to_string()).as_ref())).unwrap();

    let bodies = engine.execute("kernel.bodies", &json!({"et": 0.0})).unwrap();
    assert_eq!(bodies.get("count").and_then(Value::as_u64), Some(2), "each source must remain visible: {bodies}");
    let body = bodies.get("bodies").and_then(Value::as_array).and_then(|bodies| bodies.first()).expect("body");
    assert_eq!(body.get("target").and_then(Value::as_i64), Some(42));
    assert_eq!(body.get("center").and_then(Value::as_i64), Some(0));
    assert_eq!(body.get("dataType").and_then(Value::as_i64), Some(9));
    let x = body.get("x").and_then(Value::as_f64).expect("x");
    assert!((x - 6950.0).abs() < 1.0, "interpolated x: {x}");
    assert_eq!(body.get("unit").and_then(Value::as_str), Some("km"));
    assert!(body.get("kernel").and_then(Value::as_str).unwrap_or_default().ends_with("first.bsp"));
    assert_eq!(body["sha256"], format!("{:x}", Sha256::digest(synthetic_spk())));
    assert_eq!(body["sourceKind"], "user-supplied");
    assert_eq!(body["velocityTimeScale"], "TDB");
    assert_eq!(body["coordinateConvention"], "unverified");

    let without_et = engine.execute("kernel.bodies", &Value::Null).unwrap();
    assert_eq!(without_et.get("count").and_then(Value::as_u64), Some(2));
    let outside = engine.execute("kernel.bodies", &json!({"et": 1000.0}));
    assert!(outside.is_err());
    assert!(outside.unwrap_err().to_string().contains("outside"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn verified_spk_preparation_is_isolated_and_rejects_changed_bytes() {
    let dir = temp_dir();
    let path = dir.join("verified.bsp");
    let data = synthetic_spk();
    std::fs::write(&path, &data).unwrap();
    let expected = format!("{:x}", Sha256::digest(&data));
    let mut engine = Engine::new();
    assert!(Engine::prepare_verified_spk(&path, &"0".repeat(64)).is_err());
    assert_eq!(engine.kernel_generation(), 0);
    let prepared = Engine::prepare_verified_spk(&path, &expected).unwrap();
    assert_eq!(engine.kernel_generation(), 0, "preparation must not mutate the engine");
    engine.install_verified_spk(prepared).unwrap();
    assert_eq!(engine.kernel_generation(), 1);
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert_eq!(list["kernels"][0]["sha256"], expected);
    let state = engine.execute("kernel.state", &json!({"target":42,"center":0,"et":0.0})).unwrap();
    assert!((state["x"].as_f64().unwrap() - 6950.0).abs() < 1.0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manual_spk_background_commit_rejects_stale_and_other_engines() {
    fn is_send<T: Send>() {}
    is_send::<ManualSpkLoad>();
    is_send::<PreparedManualSpk>();
    let dir = temp_dir();
    let path = dir.join("manual.bsp");
    let other = dir.join("managed.bsp");
    let data = synthetic_spk();
    std::fs::write(&path, &data).unwrap();
    std::fs::write(&other, &data).unwrap();
    let hash = format!("{:x}", Sha256::digest(&data));
    let mut engine = Engine::new();
    let ticket = engine.begin_manual_spk_load(&path, &hash).unwrap();
    let prepared = ticket.prepare().unwrap();
    assert_eq!(engine.kernel_generation(), 0);
    let mut foreign = Engine::new();
    assert!(foreign.finish_manual_spk_load(prepared).is_err());
    assert_eq!(foreign.kernel_generation(), 0);
    let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    engine.install_verified_spk(Engine::prepare_verified_spk(&other, &hash).unwrap()).unwrap();
    assert!(matches!(engine.finish_manual_spk_load(prepared), Err(EngineError::StaleKernelLoad)));
    assert_eq!(engine.kernel_generation(), 1);
    let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    let result = engine.finish_manual_spk_load(prepared).unwrap();
    assert_eq!(result["sourceKind"], "user-supplied");
    assert_eq!(result["integrity"], "content-matched");
    assert_eq!(engine.kernel_generation(), 2);
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert_eq!(list["kernels"][1]["loadOrigin"], "user-supplied");
    let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    assert!(engine.finish_manual_spk_load(prepared).is_err());
    assert_eq!(engine.kernel_generation(), 2);
}

#[test]
fn manual_spk_uses_command_transaction_and_rejects_forgery_and_budget() {
    let dir = temp_dir();
    let path = dir.join("manual.bsp");
    let data = synthetic_spk();
    std::fs::write(&path, &data).unwrap();
    let hash = format!("{:x}", Sha256::digest(&data));
    let mut sync = Engine::new();
    let sync_result = sync.execute("kernel.load", &json!({"path": path, "expectedKind":"spk", "sha256": hash})).unwrap();
    let mut background = Engine::new();
    let prepared = background.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    let result = background.finish_manual_spk_load(prepared).unwrap();
    assert_eq!(result, sync_result);
    assert_eq!(background.scenario_revision, sync.scenario_revision);
    let previous = background.scenario_revision;
    assert!(background.execute("kernel.load", &json!({"__preparedManualSpk":true})).is_err());
    let duplicate = background.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    assert!(background.finish_manual_spk_load(duplicate).is_err());
    assert_eq!(background.scenario_revision, previous);
    assert_eq!(background.kernel_generation(), 1);

    let mut full = Engine::new();
    for index in 0..MAX_LOADED_KERNELS {
        full.kernels.push(
            LoadedKernel {
                origin: KernelLoadOrigin::Manual,
                path: dir.join(format!("existing-{index}")),
                bytes: 1,
                text_sha256: None,
                content_sha256: String::new(),
                data: KernelData::Lsk(Lsk::default()),
            }
            .into(),
        );
    }
    let prepared = full.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    assert!(full.finish_manual_spk_load(prepared).is_err());
    assert_eq!(full.kernel_generation(), MAX_LOADED_KERNELS);
    assert_eq!(full.scenario_revision, 0);
    assert!(full.prepared_manual_spk.is_none());

    let mut over_budget = Engine::new();
    over_budget.kernels.push(
        LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: dir.join("existing-budget"),
            bytes: MAX_KERNEL_RESIDENT_WEIGHT,
            text_sha256: None,
            content_sha256: String::new(),
            data: KernelData::Lsk(Lsk::default()),
        }
        .into(),
    );
    let prepared = over_budget.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
    assert!(over_budget.finish_manual_spk_load(prepared).unwrap_err().to_string().contains("memory budget"));
    assert_eq!(over_budget.kernel_generation(), 1);
    assert_eq!(over_budget.scenario_revision, 0);
    assert!(over_budget.prepared_manual_spk.is_none());
}

#[test]
fn manual_spk_rejects_wrong_bytes_and_type_without_mutation() {
    let dir = temp_dir();
    let path = dir.join("wrong.bsp");
    let bytes = b"KPL/LSK\n";
    std::fs::write(&path, bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(bytes));
    let engine = Engine::new();
    assert!(engine.begin_manual_spk_load(&path, "invalid").is_err());
    assert!(engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().is_err());
    std::fs::write(&path, synthetic_spk()).unwrap();
    assert!(engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().is_err());
    assert_eq!(engine.kernel_generation(), 0);
    assert_eq!(engine.scenario_revision, 0);
}

#[test]
fn managed_duplicate_compares_saved_path_after_file_replacement() {
    let dir = temp_dir();
    let path = dir.join("replaced.bsp");
    let moved = dir.join("original.bsp");
    let bytes = synthetic_spk();
    std::fs::write(&path, &bytes).unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let mut engine = Engine::new();
    engine.install_verified_spk(Engine::prepare_verified_spk(&path, &hash).unwrap()).unwrap();
    std::fs::rename(&path, &moved).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let prepared = Engine::prepare_verified_spk(&path, &hash).unwrap();
    assert!(engine.install_verified_spk(prepared).is_err());
    assert_eq!(engine.kernel_generation(), 1);
}

#[test]
fn managed_install_never_overrides_an_existing_manual_spk() {
    let dir = temp_dir();
    let manual = dir.join("a-manual.bsp");
    let managed = dir.join("z-managed.bsp");
    let first = synthetic_spk();
    let mut second = first.clone();
    push_f64(&mut second, 8192, 8000.0);
    push_f64(&mut second, 8192 + 6 * 8, 7900.0);
    std::fs::write(&manual, &first).unwrap();
    std::fs::write(&managed, &second).unwrap();
    let mut engine = Engine::new();
    engine.execute("kernel.load", &fixture_kernel_params(&manual)).unwrap();
    let prepared = Engine::prepare_verified_spk(&managed, &format!("{:x}", Sha256::digest(&second))).unwrap();
    engine.install_verified_spk(prepared).unwrap();
    let state = engine.execute("kernel.state", &json!({"target":42,"center":0,"et":0.0})).unwrap();
    assert!((state["x"].as_f64().unwrap() - 6950.0).abs() < 1.0, "manual must retain priority: {state}");
}

#[test]
fn verified_spk_order_is_independent_of_installation_order() {
    let dir = temp_dir();
    let data = synthetic_spk();
    let digest = format!("{:x}", Sha256::digest(&data));
    let first = dir.join("a.bsp");
    let second = dir.join("b.bsp");
    std::fs::write(&first, &data).unwrap();
    std::fs::write(&second, &data).unwrap();
    let mut engine = Engine::new();
    engine.install_verified_spk(Engine::prepare_verified_spk(&second, &digest).unwrap()).unwrap();
    engine.install_verified_spk(Engine::prepare_verified_spk(&first, &digest).unwrap()).unwrap();
    let list = engine.execute("kernel.list", &Value::Null).unwrap();
    assert!(list["kernels"][0]["path"].as_str().unwrap().ends_with("a.bsp"));
    assert!(list["kernels"][1]["path"].as_str().unwrap().ends_with("b.bsp"));
    assert_eq!(engine.kernel_generation(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn satellite_set_updates_tle_propagation_and_color_then_undoes() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let original = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    let original_line1 = original.orbit_source.tle().unwrap().line1.clone();
    let original_color = original.color;
    let info = engine
        .execute(
            "satellite.set",
            &json!({
                "name": name,
                "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345",
                "propagator": "j2",
                "color": [1, 2, 3]
            }),
        )
        .unwrap();
    assert_eq!(info.get("kind").and_then(Value::as_str), Some("satellite"));
    assert_eq!(info.get("propagator").and_then(Value::as_str), Some("j2"));
    assert_eq!(info.get("colorHex").and_then(Value::as_str), Some("#010203"));
    let satellite = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    assert_eq!(satellite.orbit_source.tle().unwrap().line1, "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999");
    assert_eq!(satellite.orbit_source.tle_model().unwrap().0, Propagator::J2);

    assert_eq!(engine.execute("edit.undo", &Value::Null).unwrap().get("undone").and_then(Value::as_bool), Some(true));
    let undone = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    assert_eq!(undone.orbit_source.tle().unwrap().line1, original_line1);
    assert_eq!(undone.orbit_source.tle_model().unwrap().0, Propagator::Sgp4);
    assert_eq!(undone.color, original_color);
}

#[test]
fn satellite_set_rejects_invalid_input_without_mutating() {
    let mut engine = sample_engine();
    let name = first_satellite(&engine);
    let original =
        engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite").orbit_source.tle().unwrap().line1.clone();
    assert!(engine.execute("satellite.set", &json!({})).is_err());
    assert!(engine.execute("satellite.set", &json!({"name": "NOPE"})).is_err());
    assert!(
        engine
            .execute("satellite.set", &json!({"name": name, "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999"}))
            .is_err()
    );
    assert!(
        engine
            .execute("satellite.set", &json!({"name": name, "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345"}))
            .is_err()
    );
    assert!(engine.execute("satellite.set", &json!({"name": name, "tle1": "bad", "tle2": "bad"})).is_err());
    assert!(engine.execute("satellite.set", &json!({"name": name, "propagator": "warp"})).is_err());
    assert!(engine.execute("satellite.set", &json!({"name": name, "color": [300, 0, 0]})).is_err());
    assert!(engine.execute("satellite.set", &json!({"name": name})).is_err());
    let unchanged = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
    assert_eq!(unchanged.orbit_source.tle().unwrap().line1, original);
}

#[test]
fn text_pck_checks_all_two_source_definition_combinations() {
    // Synthetic IDs only. Each field independently takes five states in
    // each source: absent, usable, wrong length, wrong type or non-positive.
    let dir = temp_dir();
    let files = [dir.join("low.tpc"), dir.join("high.tpc")];
    let mut payloads = [String::from("KPL/PCK\n\\begindata\n"), String::from("KPL/PCK\n\\begindata\n")];
    for row in 0..625 {
        for (level, body) in payloads.iter_mut().enumerate() {
            let index = if level == 0 { row % 25 } else { row / 25 };
            let gm = ["", if level == 0 { "2" } else { "7" }, "(1 2)", "'bad'", "0"][index % 5];
            let axes = ["", if level == 0 { "(4 3 2)" } else { "(5 3 2)" }, "(1 2 3 4)", "'bad'", "(1 -1 1)"][index / 5];
            for (suffix, value) in [("GM", gm), ("RADII", axes)] {
                if !value.is_empty() {
                    body.push_str(&format!("BODY{}_{suffix} = {value}\n", 10000 + row));
                }
            }
        }
    }
    let mut e = Engine::new();
    let hashes = payloads.each_ref().map(|body| format!("{:x}", Sha256::digest(body)));
    for (idx, file) in files.iter().enumerate() {
        std::fs::write(file, &payloads[idx]).unwrap();
        e.execute("kernel.load", &json!({"path":file,"expectedKind":"text-pck","sha256":hashes[idx]})).unwrap();
    }
    let standalone = read_gm_pck(&files[1]).unwrap();
    for row in 0..625 {
        let id = 10000 + row;
        // Independent low-to-high overwrite oracle. No search through the engine.
        let resolve = |low, high| match (low, high) {
            (0, 0) => Ok(None),
            (1, 0) => Ok(Some(0usize)),
            (_, 1) => Ok(Some(1usize)),
            _ => Err(()),
        };
        let gm = resolve(row % 5, (row / 25) % 5);
        let axes = resolve((row / 5) % 5, row / 125);
        let bound = gm_from_pck(&standalone, id);
        assert_eq!(bound.ok(), ((row / 25) % 5 == 1).then_some(7.));
        let result = e.body_constants(id);
        if let (Ok(gm), Ok(axes)) = (gm, axes) {
            let c = result.unwrap();
            assert_eq!(c.gm.map(|v| (v.gm_km3_s2, v.source.sha256)), gm.map(|i| ([2., 7.][i], hashes[i].clone())));
            assert_eq!(c.radii.map(|v| (v.radii_km, v.source.sha256)), axes.map(|i| ([[4., 3., 2.], [5., 3., 2.]][i], hashes[i].clone())));
        } else {
            assert!(result.is_err(), "row {row}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn text_pck_requires_reviewed_bytes_and_kind_before_mutation() {
    let dir = temp_dir();
    let path = dir.join("test.tpc");
    let mut e = Engine::new();
    let before = e.kernel_generation();
    for image in [b"KPL/FK\n\\begindata\nFRAME_X=1\n".as_slice(), b"DAF/CK  ", b"DAF/SPK ", b"DAF/PCK ", b"KPL/PCK\n\\begindata\nBODY301_GM+=1"] {
        std::fs::write(&path, image).unwrap();
        let digest = format!("{:x}", Sha256::digest(image));
        assert!(e.execute("kernel.load", &json!({"path":path,"expectedKind":"text-pck","sha256":digest})).is_err());
    }
    std::fs::write(&path, b"KPL/PCK\n\\begindata\nBODY301_GM=1").unwrap();
    for params in [json!({"path":path,"expectedKind":"text-pck"}), json!({"path":path,"expectedKind":"text-pck","sha256":"0".repeat(64)})] {
        assert!(e.execute("kernel.load", &params).is_err());
    }
    assert_eq!(e.kernel_generation(), before);
    assert!(e.kernels.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn text_pck_header_is_not_inferred_from_prose() {
    for label in ["KPL/MK", "KPL/LSK", "KPL/FK"] {
        let data = format!("KPL/PCK\r\nRelated files include {label}\r\n\\begindata\r\nBODY399_GM = 7D0\r\n");
        let parsed = parse_kernel_bytes(data.into_bytes()).unwrap();
        assert!(matches!(parsed, KernelData::TextPck { .. }), "{label}");
    }
}

#[test]
fn text_pck_invalid_sources_never_enter_kernel_order() {
    let dir = temp_dir();
    let path = dir.join("invalid.tpc");
    let mut e = Engine::new();
    for data in [
        "KPL/PCK\nBODY399_GM=1",
        "KPL/PCK\n\\begindata\n\\begintext\nBODY399_GM=1",
        "note mentions KPL/PCK\n\\begindata\nBODY399_GM=1",
        "KPL/PCKjunk\n\\begindata\nBODY399_GM=1",
    ] {
        std::fs::write(&path, data).unwrap();
        let before = e.kernel_generation();
        assert!(e.execute("kernel.load", &json!({"path":path})).is_err(), "{data}");
        assert_eq!(before, e.kernel_generation());
        assert!(e.kernels.is_empty());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn body_constants_compare_one_ordered_set_without_mutating_the_engine() {
    let dir = temp_dir();
    let file = dir.join("private-pck-batch.tpc");
    std::fs::write(&file, "KPL/PCK\n\\begindata\nBODY1_GM=1\nBODY1_RADII=(4 3 2)\nBODY2_GM=2\nBODY3_GM=0\nBODY-7_RADII=(3 2 1)\n").unwrap();
    let mut engine = Engine::new();
    engine.execute("kernel.load", &fixture_kernel_params(&file)).unwrap();
    let before = engine.kernel_generation();
    let pin = engine.execute("kernel.list", &json!({"summary":true})).unwrap()["loadedKernelSetSha256"].clone();
    let args = json!({"body":1,"expectedKernelSetSha256":pin,"compareWith":[-7,2,90]});
    let result = engine.execute("kernel.constants", &args).unwrap();
    assert_eq!(result["body"], 1);
    let comparison = &result["comparison"];
    assert_eq!(comparison["allFieldsPresent"], false);
    let rows = comparison["rows"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| r["body"].as_i64().unwrap()).collect::<Vec<_>>(), [1, -7, 2, 90]);
    assert_eq!(rows[0]["gm"], result["gm"]);
    assert_eq!(rows[0]["radii"]["value"], json!([4., 3., 2.]));
    assert_eq!(rows[0]["missing"], json!([]));
    assert!(result.get("components").is_none());
    assert_eq!(comparison["leanChecked"], false);
    let fields = &rows[0]["components"];
    assert_eq!(fields[0]["binary64"], "3ff0000000000000");
    assert_eq!(fields[0]["tokenSha256"], format!("{:x}", Sha256::digest(b"1")));
    assert!(fields[0]["axis"].is_null());
    assert_eq!(fields[1]["axis"], "x");
    assert_eq!(fields[2]["axis"], "y");
    assert_eq!(fields[3]["axis"], "z");
    assert_eq!(fields[3]["component"], 2);
    assert_eq!(fields[3]["binary64"], "4000000000000000");
    assert_eq!(rows[3]["components"], json!([]));
    assert_eq!(rows[1]["missing"], json!(["gm"]));
    assert_eq!(rows[2]["missing"], json!(["radii"]));
    assert_eq!(rows[3]["missing"], json!(["gm", "radii"]));
    assert!(!result.to_string().contains("private-pck"));
    let mut strict = args.clone();
    strict["requireComplete"] = json!(true);
    assert!(engine.execute("kernel.constants", &strict).is_err());
    for ids in [
        json!(null),
        json!([]),
        json!([1]),
        json!([2, 2]),
        json!([2, 3]),
        json!([1.2]),
        json!(["3"]),
        json!([2147483648_i64]),
        json!((10..42).collect::<Vec<_>>()),
    ] {
        let mut bad = args.clone();
        bad["compareWith"] = ids;
        assert!(engine.execute("kernel.constants", &bad).is_err());
    }
    assert!(engine.execute("kernel.constants", &json!({"body":1,"compareWith":[2]})).is_err());
    assert!(engine.execute("kernel.constants", &json!({"body":1,"requireComplete":true})).is_err());
    let mut edge = args.clone();
    edge["compareWith"] = json!((10..41).collect::<Vec<_>>());
    assert_eq!(engine.execute("kernel.constants", &edge).unwrap()["comparison"]["rows"].as_array().unwrap().len(), 32);
    edge["expectedKernelSetSha256"] = json!("0".repeat(64));
    assert!(matches!(engine.execute("kernel.constants", &edge), Err(EngineError::StaleAnalysis)));
    assert_eq!(engine.kernel_generation(), before);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn body_constants_use_independent_pck_precedence_and_record_sources() {
    let dir = temp_dir();
    let first = dir.join("first.tpc");
    let second = dir.join("second.tpc");
    std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 398600.5\nBODY399_RADII = ( 3 2 1 )\n").unwrap();
    std::fs::write(&second, "KPL/PCK\n\\begindata\nBODY399_GM = 398601.5\n").unwrap();
    let mut engine = Engine::new();
    engine.execute("kernel.load", &fixture_kernel_params((first.display().to_string()).as_ref())).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((second.display().to_string()).as_ref())).unwrap();
    let constants = engine.body_constants(399).unwrap();
    assert_eq!(constants.radii.as_ref().unwrap().radii_km, [3.0, 2.0, 1.0]);
    assert_eq!(constants.gm.as_ref().unwrap().gm_km3_s2, 398601.5);
    assert_eq!(constants.radii.as_ref().unwrap().source.path, first.canonicalize().unwrap());
    assert_eq!(constants.gm.as_ref().unwrap().source.path, second.canonicalize().unwrap());
    assert_eq!(constants.gm.as_ref().unwrap().source.sha256, "3cce2cae75a3d790c08372be108bed74e3a4cec02411fdbfcd248823fc0d4f64");
    assert_eq!(constants.radii.as_ref().unwrap().source.sha256, "e5c807b973eda1a15dabdb42d06023ab2063da5513700326dd8ec8aea360e9ad");
    let result = engine.execute("kernel.constants", &json!({"body":399})).unwrap();
    assert_eq!(result["gm"]["value"].as_f64(), Some(398601.5));
    assert_eq!(result["radii"]["unit"].as_str(), Some("km"));
    let absent = engine.execute("kernel.constants", &json!({"body":999})).unwrap();
    assert!(absent["radii"].is_null() && absent["gm"].is_null());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn body_constants_reject_bad_high_priority_and_cross_kernel_append() {
    for value in ["(1 2)", "(1 2 -3)", "(1 2 3 4)", "'invalid'"] {
        let dir = temp_dir();
        let valid = dir.join("valid.tpc");
        let path = dir.join("bad.tpc");
        std::fs::write(&valid, "KPL/PCK\n\\begindata\nBODY399_RADII = ( 4 3 2 )\n").unwrap();
        std::fs::write(&path, format!("KPL/PCK\n\\begindata\nBODY399_RADII = {value}\n")).unwrap();
        let mut engine = Engine::new();
        engine.execute("kernel.load", &fixture_kernel_params((valid.display().to_string()).as_ref())).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        assert!(engine.body_constants(399).is_err(), "{value}");
        std::fs::remove_dir_all(dir).unwrap();
    }
    let dir = temp_dir();
    let path = dir.join("append.tpc");
    std::fs::write(&path, "KPL/PCK\n\\begindata\nBODY399_RADII += ( 1 2 3 )\n").unwrap();
    let mut engine = Engine::new();
    assert!(engine.execute("kernel.load", &json!({"path":path.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn body_constants_reject_invalid_gm_and_oversized_text() {
    for value in ["0", "-2", "(1 2)", "'unknown'"] {
        let dir = temp_dir();
        let path = dir.join("bad-gm.tpc");
        std::fs::write(&path, format!("KPL/PCK\n\\begindata\nBODY399_GM = {value}\n")).unwrap();
        let mut engine = Engine::new();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        assert!(engine.body_constants(399).is_err(), "{value}");
        std::fs::remove_dir_all(dir).unwrap();
    }
    let dir = temp_dir();
    let path = dir.join("oversized.tpc");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(MAX_TEXT_KERNEL_BYTES + 1).unwrap();
    drop(file);
    let mut engine = Engine::new();
    assert!(engine.execute("kernel.load", &json!({"path":path.display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires external NAIF pck00011.tpc and gm_de440.tpc"]
fn local_body_constants_have_naif_values_and_provenance() {
    let mut engine = Engine::new();
    for file in ["pck00011.tpc", "gm_de440.tpc"] {
        load_naif_kernel(&mut engine, file);
    }
    let earth = engine.body_constants(399).unwrap();
    assert!((earth.gm.as_ref().unwrap().gm_km3_s2 - 398_600.435_507_022_66).abs() < 1e-9);
    assert_eq!(earth.radii.as_ref().unwrap().radii_km, [6378.1366, 6378.1366, 6356.7519]);
    assert_eq!(earth.gm.as_ref().unwrap().source.sha256.len(), 64);
}

#[test]
#[ignore = "requires external NAIF gm_de440.tpc"]
fn local_mars_gm_binding_matches_pinned_naif_bytes() {
    let (path, expected) = naif_test_data::required("gm_de440.tpc");
    let mut engine = sample_engine();
    let mut params = json!({"path":path,"body":499,"sha256":expected});
    assert!(engine.execute("kernel.bind_gm", &params).is_err());
    params["dynamicalConvention"] = json!("barycentricTdbScaled");
    let result = engine.execute("kernel.bind_gm", &params).unwrap();
    assert_eq!(result["dynamicalConvention"], "barycentricTdbScaled");
    assert_eq!(result["sha256"], expected);
    assert_eq!(result["variable"], "BODY499_GM");
    assert!((result["gm"].as_f64().unwrap() - 4.282837362069909E+04).abs() < 1e-9);
    assert_eq!(engine.verified_host_gm_with(BodyId::Mars, &engine.mission_snapshot().gm).unwrap().to_bits(), 4.282837362069909E+04_f64.to_bits());
}

#[test]
fn kernel_trajectory_samples_synthetic_spk() {
    let dir = temp_dir();
    let path = dir.join("trajectory.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    let mut engine = Engine::new();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    let trajectory =
        engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0, "stopEt": 60.0, "stepSeconds": 30.0})).unwrap();
    assert_eq!(trajectory.get("count").and_then(Value::as_u64), Some(5));
    assert_eq!(trajectory.get("frame").and_then(Value::as_i64), Some(1));
    assert_eq!(trajectory.get("unit").and_then(Value::as_str), Some("km"));
    let samples = trajectory.get("samples").and_then(Value::as_array).expect("samples");
    assert_eq!(samples.len(), 5);
    assert_eq!(samples.first().and_then(|sample| sample.get("et")).and_then(Value::as_f64), Some(-60.0));
    assert!((samples.first().and_then(|sample| sample.get("x")).and_then(Value::as_f64).unwrap_or(0.0) - 7000.0).abs() < 1e-6);
    assert_eq!(samples.last().and_then(|sample| sample.get("et")).and_then(Value::as_f64), Some(60.0));
    assert!((samples.last().and_then(|sample| sample.get("x")).and_then(Value::as_f64).unwrap_or(0.0) - 6900.0).abs() < 1e-6);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kernel_trajectory_defaults_and_errors() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let dir = temp_dir();
    let path = dir.join("trajectory.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0})).unwrap_err().to_string().contains("outside SPK coverage"));
    let defaults = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0})).unwrap();
    assert_eq!(defaults.get("startEt").and_then(Value::as_f64), Some(-60.0));
    assert_eq!(defaults.get("stopEt").and_then(Value::as_f64), Some(60.0));
    assert_eq!(defaults.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
    assert_eq!(defaults.get("count").and_then(Value::as_u64), Some(3));

    assert!(engine.execute("kernel.trajectory", &json!({"center": 0})).is_err());
    assert!(engine.execute("kernel.trajectory", &json!({"target": 999, "center": 0})).is_err());
    assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "stepSeconds": 0.0})).is_err());
    assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": 10.0, "stopEt": 5.0})).is_err());
    assert!(
        engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0, "stopEt": 60.0, "stepSeconds": 0.001})).is_err()
    );
    let outside = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": 1000.0, "stopEt": 1000.0}));
    assert!(outside.is_err());
    assert!(outside.unwrap_err().to_string().contains("outside"));

    let mut empty = Engine::new();
    assert!(empty.execute("kernel.trajectory", &json!({"target": 42, "center": 0})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kernel_trajectory_default_start_uses_the_scenario_epoch_in_spice_et() {
    let mut engine = sample_engine();
    crate::time_fixture::load(&mut engine);
    let epoch = engine.kernel_time_model().unwrap().model.epoch_from_et(20.0).unwrap();
    engine.scenario.as_mut().unwrap().epoch = epoch;
    engine.minutes = 0.0;
    let dir = temp_dir();
    let path = dir.join("trajectory-time.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
    let trajectory = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "stepSeconds": 10.0})).unwrap();
    let start = trajectory.get("startEt").and_then(Value::as_f64).unwrap();
    assert!((start - 20.0).abs() < 1e-6, "expected ET 20, got {start}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires local kernels/naif/de440s.bsp"]
fn kernel_trajectory_de440s_smoke() {
    let mut engine = Engine::new();
    load_naif_kernel(&mut engine, "de440s.bsp");
    let trajectory =
        engine.execute("kernel.trajectory", &json!({"target": 3, "center": 0, "startEt": 0.0, "stopEt": 3600.0, "stepSeconds": 600.0})).unwrap();
    assert_eq!(trajectory.get("count").and_then(Value::as_u64), Some(7));
    for sample in trajectory["samples"].as_array().unwrap() {
        assert_eq!(sample["sources"][0]["frame1Axes"], "icrf");
    }
}
fn standards_fixture() -> PathBuf {
    let dir = temp_dir();
    std::fs::write(dir.join("alpha.txt"), "alpha beta gamma standard text about NDM\n").unwrap();
    std::fs::write(dir.join("handbook.md"), "# Handbook\n\nrevised alpha guidance\n").unwrap();
    dir
}

#[test]
fn references_schemas_match_query_page_and_send_bounds() {
    let get = (params::spec::<params::StandardsGet>().schema)();
    let search = (params::spec::<params::StandardsSearch>().schema)();
    let ask = (params::spec::<params::AiAsk>().schema)();
    let mount = (params::spec::<params::StandardsMount>().schema)();
    assert_eq!(get["properties"]["page"]["minimum"].as_f64(), Some(1.0));
    assert_eq!(search["properties"]["limit"]["minimum"].as_f64(), Some(1.0));
    assert_eq!(search["properties"]["limit"]["maximum"].as_f64(), Some(100.0));
    for ids in [&ask["properties"]["standardsSha256"], &mount["properties"]["redistributableSha256"]] {
        assert_eq!(ids["minItems"], 1);
        assert_eq!(ids["maxItems"], 5);
    }
}

#[test]
fn references_reject_unverified_pages_and_mismatched_identity() {
    let dir = standards_fixture();
    let mut engine = Engine::new();
    engine.execute("standards.mount", &json!({"path":dir})).unwrap();
    let first = engine.execute("standards.get", &json!({"path":"alpha.txt"})).unwrap();
    let second = engine.execute("standards.get", &json!({"path":"handbook.md"})).unwrap();
    let pin = &first["sha256"];
    for bad in [
        json!({"path":"alpha.txt","page":0}),
        json!({"path":"alpha.txt","page":1}),
        json!({"path":"alpha.txt","sha256":second["sha256"]}),
        json!({"path":null,"sha256":pin}),
    ] {
        assert!(matches!(engine.execute("standards.get", &bad), Err(EngineError::InvalidParams(_))));
    }
    assert_eq!(engine.execute("standards.get", &json!({"path":"alpha.txt","sha256":pin})).unwrap(), first);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn references_mount_protects_source_and_new_outputs() {
    let dir = standards_fixture();
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine.execute("standards.mount", &json!({"path":dir})).unwrap();
    let file = dir.join("alpha.txt");
    let before = std::fs::read(&file).unwrap();
    let sibling = temp_dir();
    let alias = sibling.join("outside.txt");
    std::fs::hard_link(&file, &alias).unwrap();
    for dest in [file.clone(), dir.join("new.txt"), dir.join("new").join("nested.png"), alias] {
        assert!(engine.check_source_output(&dest).is_err());
        assert!(engine.execute("report.generate", &json!({"path":dest,"kind":"object"})).is_err());
    }
    let project = dir.join("new.stkcraft");
    assert!(engine.execute("scenario.save", &json!({"path":project})).is_err());
    assert!(!project.exists());
    let params = json!({"path":file,"kind":"object"});
    assert!(engine.prepare_analysis("report.generate", params).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    engine.execute("report.generate", &json!({"path":sibling.join("out.csv"),"kind":"object"})).unwrap();
    std::fs::remove_dir_all(sibling).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn references_mount_prevents_pending_report_publication() {
    let dir = standards_fixture();
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let dest = dir.join("results.csv");
    let job = engine.prepare_analysis("report.generate", json!({"path":dest,"kind":"object"})).unwrap();
    let done = job.run();
    engine.execute("standards.mount", &json!({"path":dir})).unwrap();
    assert!(done.publish(&engine).is_err());
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let job = engine.prepare_analysis("report.generate", json!({"path":dest,"kind":"object"})).unwrap();
    engine.execute("standards.mount", &json!({"path":dir})).unwrap();
    let rejected = job.run();
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    assert!(rejected.publish(&engine).is_err());
    assert!(!dest.exists());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn standards_mount_status_search_and_get() {
    let mut engine = Engine::new();
    let status = engine.execute("standards.status", &Value::Null).unwrap();
    assert_eq!(status.get("mounted").and_then(Value::as_bool), Some(false));
    assert!(engine.execute("standards.search", &json!({"query": "alpha"})).is_err());
    assert!(engine.execute("standards.get", &json!({"path": "alpha.txt"})).is_err());

    let dir = standards_fixture();
    let mounted = engine.execute("standards.mount", &json!({"path": dir.display().to_string()})).unwrap();
    assert_eq!(mounted.get("mounted").and_then(Value::as_bool), Some(true));
    assert_eq!(mounted.get("documents").and_then(Value::as_u64), Some(2));
    let status = engine.execute("standards.status", &Value::Null).unwrap();
    assert_eq!(status.get("mounted").and_then(Value::as_bool), Some(true));
    assert_eq!(status.get("documents").and_then(Value::as_u64), Some(2));

    let search = engine.execute("standards.search", &json!({"query": "alpha", "limit": 5})).unwrap();
    assert!(search.get("count").and_then(Value::as_u64).unwrap_or(0) > 0, "search: {search}");
    let hit = search.get("hits").and_then(Value::as_array).and_then(|hits| hits.first()).expect("hit");
    let relative = hit.get("path").and_then(Value::as_str).expect("path").to_string();
    let sha256 = hit.get("sha256").and_then(Value::as_str).expect("sha").to_string();
    assert_eq!(sha256.len(), 64);

    let document = engine.execute("standards.get", &json!({"path": relative})).unwrap();
    assert_eq!(document.get("format").and_then(Value::as_str), Some("text"));
    assert_eq!(document.get("sha256").and_then(Value::as_str), Some(sha256.as_str()));
    assert!(document.get("textLength").and_then(Value::as_u64).unwrap_or(0) > 0);
    assert!(document["citation"]["page"].is_null());
    let by_sha = engine.execute("standards.get", &json!({"sha256": sha256})).unwrap();
    assert_eq!(by_sha.get("path").and_then(Value::as_str), Some(relative.as_str()));

    assert!(engine.execute("standards.get", &json!({"path": "missing.txt"})).is_err());
    assert!(engine.execute("standards.get", &json!({})).is_err());
    assert!(engine.execute("standards.search", &json!({"query": "alpha", "limit": 0})).is_err());
    let file = dir.join("alpha.txt");
    assert!(engine.execute("standards.mount", &json!({"path": file.display().to_string()})).is_err());
    assert!(engine.execute("standards.mount", &json!({"path": dir.join("missing").display().to_string()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ai_status_consent_and_mock_ask() {
    let mut engine = Engine::new();
    let status = engine.execute("ai.status", &Value::Null).unwrap();
    assert_eq!(status.get("enabled").and_then(Value::as_bool), Some(false));
    assert_eq!(status.get("provider").and_then(Value::as_str), Some("mock"));
    assert_eq!(status.get("consentRequired").and_then(Value::as_bool), Some(true));
    assert_eq!(status.get("standardsMounted").and_then(Value::as_bool), Some(false));

    let no_consent = engine.execute("ai.ask", &json!({"question": "alpha"}));
    assert!(no_consent.is_err());
    assert!(no_consent.unwrap_err().to_string().contains("consent"));
    let disabled = engine.execute("ai.ask", &json!({"question": "alpha", "consent": true}));
    assert!(disabled.is_err());
    assert!(disabled.unwrap_err().to_string().contains("AI is disabled"));
    assert!(engine.execute("ai.ask", &json!({"consent": true})).is_err());

    let dir = standards_fixture();
    engine.execute("standards.mount", &json!({"path": dir.display().to_string()})).unwrap();
    engine.set_ai_enabled(true);
    let answer = engine.execute("ai.ask", &json!({"question": "alpha", "consent": true})).unwrap();
    assert_eq!(answer.get("provider").and_then(Value::as_str), Some("mock"));
    assert_eq!(answer.get("enabled").and_then(Value::as_bool), Some(true));
    assert!(!answer.get("text").and_then(Value::as_str).unwrap_or_default().is_empty());
    let citations = answer.get("citations").and_then(Value::as_array).expect("citations");
    assert!(!citations.is_empty(), "answer: {answer}");
    assert!(citations.iter().all(|citation| citation.get("sha256").and_then(Value::as_str).map(str::len) == Some(64)));

    let no_evidence = engine.execute("ai.ask", &json!({"question": "zzzznotfound", "consent": true})).unwrap();
    assert_eq!(no_evidence.get("citations").and_then(Value::as_array).map(Vec::len), Some(0));
    assert!(no_evidence.get("text").and_then(Value::as_str).unwrap_or_default().contains("没有找到依据"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lunisolar_mission_requires_bound_sources_for_each_force() {
    let mut engine = vallado_00005();
    for (srp, third) in [(true, false), (false, true), (true, true)] {
        engine.execute("propagator.set", &json!({"name":"Vanguard","propagator":"hpop","srp":srp,"thirdBody":third})).unwrap();
        let request = json!({"name":"Vanguard","frame":"teme","minutes":1.});
        let err = engine.execute("object.state", &request).unwrap_err().to_string();
        assert!(err.contains("DE440s"), "{err}");
        assert!(engine.mission_state("Vanguard", Frame::Icrf, 1.).is_err());
        assert!(engine.mission_state_body_fixed("Vanguard", 1.).is_err());
    }
}
