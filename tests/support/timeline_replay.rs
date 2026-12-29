//! Historical result pins use earlier proof identities. Verify them as historical
//! data, then solve the same pinned project using the current Rust engine.
//! Only freshly computed, pinned bytes are used to generate Lean claims.
use super::Engine;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{env, fs, io::Read, path::PathBuf};
use stkcraft_compute_api::timeline::durations::checked_durations;
use stkcraft_scenario::Scenario;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Case {
    Clip,
    Europe,
    Tail,
    Groups,
    Difference,
    ClipDifference,
    Offset,
}

pub(super) struct Recomputed {
    pub engine: Engine,
    pub args: Value,
    pub current: Value,
    pub encoded: Vec<u8>,
    pub digest: &'static str,
}

fn location(key: &str) -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os(key).with_context(|| format!("missing {key}"))?))
}

fn fixture(key: &str, file: &str, limit: u64, pin: &str) -> Result<Vec<u8>> {
    let path = location(key)?.join(file);
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_file() && meta.len() <= limit, "invalid archive file");
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == meta.len() && format!("{:x}", Sha256::digest(&bytes)) == pin, "archive changed");
    Ok(bytes)
}

// Both original and new documents are pinned in full. Compare the science
// content too, so refreshing a pin cannot conceal changes to a single tick.
fn same_results(old: &Value, current: &Value) -> bool {
    compare_at(old, current, Some(&["tracks", "stateContext", "access", "geometry"]))
}

// Only allow the reviewed GeoCalc addition at the historical access geometry
// path. Array elements retain the same object path. A mismatch cannot regain
// permission further down the tree.
fn compare_at(old: &Value, current: &Value, geometry_path: Option<&[&str]>) -> bool {
    match (old, current) {
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| compare_at(a, b, geometry_path)),
        (Value::Object(a), Value::Object(b)) => {
            b.keys().all(|key| {
                a.contains_key(key)
                    || (geometry_path == Some(&[][..]) && key == "localHorizontal" && b[key] == stkcraft_modules::horizontal::contract())
                    || (key == "surfaceReference"
                        && b[key]["model"] == "WGS84"
                        && b[key]["algorithmStatus"] == "unproved"
                        && b[key]["forwardFormula"]["id"] == "frames.geodetic.wgs84"
                        && b[key]["forwardFormula"]["inputsSha256"].as_str().is_some_and(stkcraft_scenario::is_canonical_source_digest))
            }) && a.iter().all(|(key, left)| {
                b.get(key).is_some_and(|right| match key.as_str() {
                    "contextSha256" | "inputsSha256" | "sourceSetSha256" | "ordinalSelectionSha256" | "durationSelectionSha256" => {
                        [left, right].iter().all(|v| v.as_str().is_some_and(stkcraft_scenario::is_canonical_source_digest))
                    }
                    _ => compare_at(left, right, geometry_path.and_then(|path| path.strip_prefix(&[key.as_str()]))),
                })
            })
        }
        _ => old == current,
    }
}

#[test]
fn only_the_bound_access_geometry_may_add_a_horizontal_model() {
    let model = stkcraft_modules::horizontal::contract();
    let old = json!({"tracks":[{"stateContext":{"access":{"geometry":{"count":1}}}}]});
    let mut current = old.clone();
    let path = "/tracks/0/stateContext/access/geometry";
    current.pointer_mut(path).unwrap()["localHorizontal"] = model.clone();
    assert!(same_results(&old, &current));
    let mut changed = current.clone();
    changed.pointer_mut(path).unwrap()["localHorizontal"]["azCcw"] = json!(false);
    assert!(!same_results(&old, &changed));
    current.pointer_mut(path).unwrap()["count"] = json!(2);
    assert!(!same_results(&old, &current));
    assert!(!same_results(&json!({}), &json!({"localHorizontal":model})));
}

fn pins(case: Case) -> (&'static str, &'static str, &'static str, &'static str) {
    use Case::*;
    match case {
        Clip => (
            "STKCRAFT_P2AY_DIR",
            "clip.json",
            "f23b60eb14991b86b7cf5c545961eb19d750acded4884b8b3f4004e41c5faa18",
            "0af3bdadd28e4fdf273454512b887269ce4a0babd3def1ffa59ed36e9d3c90c1",
        ),
        Europe => (
            "STKCRAFT_P2AY_DIR",
            "europe.json",
            "715bbfd1b712caefa66d0504900d2eded2df0850e324bd60c8e382cf175f5813",
            "8fe244eab04f9e59850cd4991609720b0869eedbd15163bbf1977fdabb8536cd",
        ),
        Tail => (
            "STKCRAFT_P2BI_DIR",
            "europe-1.json",
            "a969f2a5124f1c764b570c5c8c70a7edd9d0f8cfddbcc7195b637edd9d49b7f1",
            "5d4cacd2b856c521d7ef9b329c6d95672fcae47a96ad43c7b2e673f2c7a582eb",
        ),
        Groups => (
            "STKCRAFT_P2BM_DIR",
            "europe-1-0.json",
            "08cf8d057717a9424468fa48ce1a4afc4b78a43345a8b5d471cb13dfdc1cb573",
            "fbe65f812bb78af36fee35ef255672acd6bf699e39a177fc901c1bf97a3dea3c",
        ),
        Difference => (
            "STKCRAFT_P2BP_DIR",
            "europe-1-2.json",
            "21d6c01d267a68ab6d439ca411552935a9b270ebc17dc69dad06cc57858b6509",
            "eeaad41ad0b3fe3efbbc1093625bb02ac1ad240c1e8e5eea5d3b7ce225972b13",
        ),
        ClipDifference => (
            "STKCRAFT_P2BP_DIR",
            "clip-1-2.json",
            "f1f7c8e1b9f0613a873617fdf21f6f41a7372a62350ad891a5fa1b5cbbe156ff",
            "3856f50064461214f6f49e2de8ca2eca0728d872776e3ac791e04ae3528047d6",
        ),
        Offset => (
            "STKCRAFT_P2BS_DIR",
            "clip-1-1.json",
            "427df9d2586e7779c5d33c61503c75e7d3c07451124b59c2a7220e89bef198e7",
            "1ec327947e896cd97535cba757166c38ed82d00b63aa240a89d6d71d46168b58",
        ),
    }
}

pub(super) fn solve(case: Case) -> Result<Recomputed> {
    use Case::*;
    let (env_key, file, old_digest, digest) = pins(case);
    let old = fixture(env_key, file, stkcraft_compute_api::MAX_RESPONSE_BYTES as u64, old_digest)?;
    assert!(checked_durations(&old, old_digest).is_none(), "stale proof accepted");
    let historic: Value = serde_json::from_slice(&old)?;
    let (project, pin) = if matches!(case, Clip | ClipDifference | Offset) {
        ("clip.stkcraft", "f8ace9112043394c25c5f4c27b64b0d9c358c477b2ff659bc6b3392eb8eb9193")
    } else {
        ("europe.stkcraft", "1469226a987d21d38af2af4f71523118fbfccfd6e2cb62461e36256054eebd9d")
    };
    let bytes = fixture("STKCRAFT_P2AZ_DIR", project, stkcraft_scenario::MAX_SCENARIO_BYTES, pin)?;
    let mut scene = Scenario::from_json_bytes(&bytes)?;
    scene.detach_source_paths()?;
    let mut engine = Engine::from_project_snapshot(scene, Some(&location("STKCRAFT_ISS_OEM_XML")?), Some(&location("STKCRAFT_IERS_A")?))?;
    let mut args = json!({"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true});
    match case {
        Tail | Groups => {
            args["minimumDurationNs"] = json!("1");
            args["lastIntervals"] = json!(2);
            if case == Groups {
                args["keepGapsAtLeastNs"] = json!("5143532409668");
            }
        }
        Difference | ClipDifference | Offset => {
            let parent = engine.execute("timeline.compute", &args)?;
            args["expectedSourceSetSha256"] = parent["intervalReport"]["sourceSetSha256"].clone();
            if case != Offset {
                args["leftSource"] = json!(1);
                args["rightSource"] = json!(2);
            } else {
                args["offsetSource"] = json!(1);
                args["timeOffsetNs"] = json!("-1");
            }
            // A valid archived scope must still be rejected with the current source identities.
            let mut stale = args.clone();
            let prior = &historic["intervalReport"]["sourceSetSha256"];
            ensure!(prior.as_str().is_some_and(stkcraft_scenario::is_canonical_source_digest), "missing historical source set");
            ensure!(prior != &args["expectedSourceSetSha256"], "source set did not change");
            stale["expectedSourceSetSha256"] = prior.clone();
            ensure!(engine.execute("timeline.compute", &stale).is_err(), "accepted stale sources");
        }
        Clip | Europe => {}
    }
    let current = engine.execute("timeline.compute", &args)?;
    let encoded = serde_json::to_vec(&current)?;
    assert_eq!(format!("{:x}", Sha256::digest(&encoded)), digest);
    assert!(checked_durations(&encoded, digest).is_some());
    assert!(same_results(&historic, &current), "historical timeline result changed");
    Ok(Recomputed { engine, args, current, encoded, digest })
}

#[test]
fn each_archive_has_an_independent_original_and_replay_pin() {
    use Case::*;
    let mut names = std::collections::BTreeSet::new();
    let mut digests = std::collections::BTreeSet::new();
    for case in [Clip, Europe, Tail, Groups, Difference, ClipDifference, Offset] {
        let (root, name, old, new) = pins(case);
        assert!(names.insert((root, name)));
        for pin in [old, new] {
            assert!(stkcraft_scenario::is_canonical_source_digest(pin) && digests.insert(pin));
        }
    }
}

#[test]
fn replay_comparison_preserves_ticks_membership_and_provenance() {
    let old = json!({"tracks":[{"id":2,"startOffsetNs":"5","contextSha256":"a".repeat(64)}]});
    let mut next = old.clone();
    next["tracks"][0]["contextSha256"] = json!("b".repeat(64));
    assert!(same_results(&old, &next));
    for (key, value) in [("startOffsetNs", json!("6")), ("id", json!(1)), ("contextSha256", json!("bad")), ("unrecognized", Value::Null)] {
        let mut bad = next.clone();
        bad["tracks"][0][key] = value;
        assert!(!same_results(&old, &bad));
    }
    assert!(!same_results(&old, &json!({"tracks":[]})));
}
