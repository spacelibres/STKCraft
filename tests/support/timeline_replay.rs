//! Historical result pins use earlier proof identities. Verify them as historical
//! data, then solve the same pinned project using the current Rust engine.
//! Only freshly computed, pinned bytes are used to generate Lean claims.
use super::Engine;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_compute_api::timeline::durations::checked_durations;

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

#[path = "timeline_inputs.rs"]
mod timeline_inputs;
use timeline_inputs::{fixture, location, project};

#[path = "timeline_order.rs"]
mod timeline_order;
use timeline_order::same_results;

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
            "99f0931f55e5bb9966c70bda8bfa1d7a84fd3374e0411b44865ecea749d4defe",
        ),
        Europe => (
            "STKCRAFT_P2AY_DIR",
            "europe.json",
            "715bbfd1b712caefa66d0504900d2eded2df0850e324bd60c8e382cf175f5813",
            "0f8cbe4e491aa94f02a3aa82c0473265077de402945683961974d6f1daf4ac85",
        ),
        Tail => (
            "STKCRAFT_P2BI_DIR",
            "europe-1.json",
            "a969f2a5124f1c764b570c5c8c70a7edd9d0f8cfddbcc7195b637edd9d49b7f1",
            "5919009b270e2bcc318ba3eb12f01a4cc0db1fac490f012c4fc5bbddacd21ede",
        ),
        Groups => (
            "STKCRAFT_P2BM_DIR",
            "europe-1-0.json",
            "08cf8d057717a9424468fa48ce1a4afc4b78a43345a8b5d471cb13dfdc1cb573",
            "8f9ad84e4ef444e157df4b05d167d555d12fa8934985d7714d7084dab236eb0f",
        ),
        Difference => (
            "STKCRAFT_P2BP_DIR",
            "europe-1-2.json",
            "21d6c01d267a68ab6d439ca411552935a9b270ebc17dc69dad06cc57858b6509",
            "486c1f877d76db0094db60ce7fae4994c5b72a177837987f7ff76524f51bc243",
        ),
        ClipDifference => (
            "STKCRAFT_P2BP_DIR",
            "clip-1-2.json",
            "f1f7c8e1b9f0613a873617fdf21f6f41a7372a62350ad891a5fa1b5cbbe156ff",
            "3c2de9ca162fe0c9f1b23ce3d7b4022f106774fd5fa57b98c163b336d0cad020",
        ),
        Offset => (
            "STKCRAFT_P2BS_DIR",
            "clip-1-1.json",
            "427df9d2586e7779c5d33c61503c75e7d3c07451124b59c2a7220e89bef198e7",
            "35efe92431b72229c70784947ac6d4d1e19865e00e0730eb1f26efe80c80ccfc",
        ),
    }
}

pub(super) fn solve(case: Case) -> Result<Recomputed> {
    use Case::*;
    let (env_key, file, old_digest, digest) = pins(case);
    let old = fixture(env_key, file, stkcraft_compute_api::MAX_RESPONSE_BYTES as u64, old_digest)?;
    assert!(checked_durations(&old, old_digest).is_none(), "stale proof accepted");
    let historic: Value = serde_json::from_slice(&old)?;
    let scene = project(if matches!(case, Clip | ClipDifference | Offset) { "clip" } else { "europe" })?;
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
fn replay_matches_the_track_even_when_equal_endpoints_change_source_order() {
    let track = |digest: &str| json!({"stateContext":{"access":{"contextSha256":digest}}});
    let source = |digest: &str, ns: &str| json!({"fromId":4,"toId":1,"contextSha256":digest,"totalNs":ns});
    let view = json!({"tracks":[{"fromId":4,"toId":1,"filters":{"los":true}},{"fromId":4,"toId":1,"filters":{"los":true,"minElevationDeg":5}}]});
    let (a, b, c, d) = ("a".repeat(64), "b".repeat(64), "c".repeat(64), "d".repeat(64));
    let old = json!({"view":view,"tracks":[track(&a),track(&b)],"intervalReport":{
        "sources":[source(&a,"10"),source(&b,"4")],
        "transitions":{"sources":[source(&a,"10"),source(&b,"4")],"changes":[{"edges":[{"source":1,"window":1}]}]}
    }});
    let current = json!({"view":view,"tracks":[track(&d),track(&c)],"intervalReport":{
        "sources":[source(&c,"4"),source(&d,"10")],
        "transitions":{"sources":[source(&c,"4"),source(&d,"10")],"changes":[{"edges":[{"source":2,"window":1}]}]}
    }});
    assert!(same_results(&old, &current));
    for (path, replacement) in [
        ("/view/tracks/1/filters/minElevationDeg", json!(6)),
        ("/intervalReport/sources/1/totalNs", json!("11")),
        ("/intervalReport/sources/1/contextSha256", json!(c)),
        ("/tracks/0/stateContext/access/contextSha256", json!(c)),
        ("/intervalReport/transitions/sources/0/contextSha256", json!(d)),
        ("/intervalReport/transitions/changes/0/edges/0/source", json!(1)),
        ("/intervalReport/transitions/changes/0/edges/0/source", json!(3)),
        ("/intervalReport/transitions/changes/0/edges/0/window", json!(2)),
    ] {
        let mut bad = current.clone();
        *bad.pointer_mut(path).unwrap() = replacement;
        assert!(!same_results(&old, &bad), "{path}");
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
