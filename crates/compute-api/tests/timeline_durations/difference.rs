//! Independent endpoint oracle over pinned ISS access events. No production
//! transition updates, combination, membership or duration accumulator.
use super::*;
use stkcraft_compute_api::timeline::{
    durations::{checked_difference, selected_difference},
    transitions::difference::SourcePair,
};

#[test]
fn pair_requires_distinct_one_based_sources_and_independent_identity() {
    let hash = PINNED[0].1;
    assert_eq!(SourcePair::from_params(&json!({})), Ok(None));
    let base = json!({"leftSource":1,"rightSource":2,"expectedSourceSetSha256":hash});
    assert!(SourcePair::from_params(&base).unwrap().is_some());
    for k in ["leftSource", "rightSource", "expectedSourceSetSha256"] {
        let mut request = base.clone();
        request.as_object_mut().unwrap().remove(k);
        assert!(SourcePair::from_params(&request).is_err());
    }
    for n in [json!(0), json!(2), json!(-1), json!(1.5), json!("1"), json!(9), json!(u64::MAX), Value::Null] {
        let mut request = base.clone();
        request["leftSource"] = n;
        assert!(SourcePair::from_params(&request).is_err());
    }
    for s in [hash.to_uppercase(), hash[..63].to_owned(), "x".repeat(64), "1".repeat(65)] {
        assert!(SourcePair::new(1, 2, &s).is_none());
    }
    assert!(checked_difference(&[], "", &base).is_none());
}

type Interval = (i128, i128);

pub(super) fn rows(file: &Value, s: &Value) -> Vec<Interval> {
    let epoch = ns(&file["intervalReport"]["epochTai"]);
    let ctx =
        file["tracks"].as_array().unwrap().iter().map(|r| &r["stateContext"]).find(|c| c["access"]["contextSha256"] == s["contextSha256"]).unwrap();
    assert_eq!(ctx["sources"][0]["objectId"], s["fromId"]);
    assert_eq!(ctx["sources"][1]["objectId"], s["toId"]);
    ctx["access"]["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (ns(&e["start"]["tai"]["estimate"]) - epoch, ns(&e["stop"]["tai"]["estimate"]) - epoch))
        .collect()
}

#[test]
#[ignore = "requires the original P2ay ISS archives"]
fn ordered_pairs_match_direct_iss_membership_and_original_changes() {
    let mut pairs = 0;
    for (tag, pin) in PINNED {
        let bytes = read(tag, pin);
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        let r = &file["intervalReport"];
        let source = r["sourceSetSha256"].as_str().unwrap();
        let sources = r["sources"].as_array().unwrap();
        let all = sources.iter().map(|s| rows(&file, s)).collect::<Vec<_>>();
        let ctx = &file["tracks"][0]["stateContext"];
        let epoch = ns(&r["epochTai"]);
        let mut ticks = BTreeSet::from([ns(&ctx["startTai"]) - epoch, ns(&ctx["stopTai"]) - epoch]);
        for &(a, b) in all.iter().flatten() {
            ticks.extend([a, b]);
        }
        let ticks = ticks.into_iter().collect::<Vec<_>>();
        let changes = r["transitions"]["changes"].as_array().unwrap();
        assert_eq!(ticks.len(), changes.len());
        for (t, c) in ticks.iter().zip(changes) {
            assert_eq!(c["offsetNs"], t.to_string());
        }
        let select = |a, b| {
            let pair = SourcePair::new(a, b, source).unwrap();
            selected_difference(&bytes, pin, &pair).unwrap()
        };
        for left in 1..=sources.len() {
            for right in left + 1..=sources.len() {
                let f = select(left, right);
                let rev = select(right, left);
                assert_ne!(f["contextSha256"], rev["contextSha256"]);
                assert_eq!(f["minus"], rev["reverseMinus"]);
                assert_eq!(f["reverseMinus"], rev["minus"]);
                assert_eq!(f["xor"], rev["xor"]);
                let active = |i: usize, t| all[i - 1].iter().any(|&(a, b)| a <= t && t < b);
                let mut totals = [0i128; 3];
                for (kind, key) in ["minus", "reverseMinus", "xor"].into_iter().enumerate() {
                    let mut selected = vec![];
                    let mut run = None;
                    for (i, &t) in ticks.iter().enumerate() {
                        let (a, b) = (active(left, t), active(right, t));
                        let inside = [a && !b, b && !a, a != b][kind];
                        if inside {
                            run.get_or_insert(i);
                        } else if let Some(j) = run.take() {
                            let dt = t - ticks[j];
                            totals[kind] += dt;
                            selected.push(json!({"startOffsetNs":ticks[j].to_string(),"stopOffsetNs":t.to_string(),"durationNs":dt.to_string(),"startChange":j+1,"stopChange":i+1}));
                        }
                    }
                    assert!(run.is_none());
                    assert_eq!(
                        f[key],
                        json!({"count":selected.len(),"windows":selected,"totalNs":totals[kind].to_string()}),
                        "{tag} {left} {right} {key}"
                    );
                }
                assert_eq!(totals[0] + totals[1], totals[2]);
                println!("PAIR {tag} {left} {right} ns={totals:?} direct={} reversed={}", f["contextSha256"], rev["contextSha256"]);
                pairs += 2;
            }
        }
        let missing = SourcePair::new(1, sources.len() + 1, source).unwrap();
        assert!(selected_difference(&bytes, pin, &missing).is_none());
        assert!(selected_difference(&bytes, pin, &SourcePair::new(1, 2, pin).unwrap()).is_none());
        assert!(selected_difference(&bytes, source, &SourcePair::new(1, 2, source).unwrap()).is_none());
    }
    println!("ORDERED {pairs}");
}

#[test]
#[ignore = "requires pinned P2ay and P2bp Europe replies"]
fn checked_reply_rejects_substitutions_even_with_new_digests() {
    use stkcraft_compute_api::timeline::durations::checked_durations;
    let (tag, parent) = PINNED[3];
    let raw = read(tag, parent);
    let bytes = fs::read(PathBuf::from(env::var_os("STKCRAFT_P2BP_DIR").unwrap()).join("europe-1-2.json")).unwrap();
    let pin = "21d6c01d267a68ab6d439ca411552935a9b270ebc17dc69dad06cc57858b6509";
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    let source = checked_durations(&raw, parent).unwrap().source_set_sha256;
    let query = json!({"name":"Europe","includeTransitions":true,"anchorId":1,"minimumObjects":2,
        "leftSource":1,"rightSource":2,"expectedSourceSetSha256":source});
    let capture = std::sync::Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(capture.clone());
    let got = checked_difference(&bytes, pin, &query).unwrap();
    let pair = SourcePair::from_params(&query).unwrap().unwrap();
    assert_eq!(selected_difference(&raw, parent, &pair), Some(got.clone()));
    assert_eq!(selected_difference(&bytes, pin, &pair), Some(got));
    assert!(selected_difference(&bytes, pin, &SourcePair::new(2, 1, &source).unwrap()).is_none());
    assert!(checked_difference(&raw, parent, &query).is_none());
    assert!(checked_difference(&bytes, parent, &query).is_none());
    for (key, value) in [
        ("name", json!("untrusted")),
        ("includeTransitions", json!(false)),
        ("anchorId", json!(2)),
        ("minimumObjects", json!(3)),
        ("leftSource", json!(4)),
        ("rightSource", json!(1)),
        ("expectedSourceSetSha256", json!(pin)),
        ("minimumDurationNs", json!("1")),
        ("firstIntervals", json!(1)),
        ("keepGapsAtMostNs", json!("0")),
        ("extra", json!(true)),
    ] {
        let mut wrong = query.clone();
        wrong[key] = value;
        assert!(checked_difference(&bytes, pin, &wrong).is_none(), "{key}");
    }
    for key in query.as_object().unwrap().keys() {
        let mut missing = query.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(checked_difference(&bytes, pin, &missing).is_none(), "{key}");
    }
    for path in [
        "/leftSource",
        "/rightSource",
        "/sourceSetSha256",
        "/operands/0/contextSha256",
        "/operands/1/toId",
        "/minus/windows/0/startChange",
        "/reverseMinus/windows/0/stopChange",
        "/minus/windows/0/startOffsetNs",
        "/xor/windows/0/stopOffsetNs",
        "/xor/windows/0/durationNs",
        "/reverseMinus/totalNs",
        "/minus/count",
        "/xor/totalNs",
        "/evidence/proofSha256",
        "/evidence/rustSourceSha256",
        "/algorithmStatus",
    ] {
        let mut forged = original.clone();
        let index = &mut forged["intervalReport"]["difference"];
        let value = index.pointer_mut(path).unwrap();
        *value = if value.is_number() {
            json!(8)
        } else if path.ends_with("Sha256") {
            json!(parent)
        } else {
            json!("0")
        };
        index.as_object_mut().unwrap().remove("contextSha256");
        index.sort_all_objects();
        index["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(index).unwrap())));
        let wire = serde_json::to_vec(&forged).unwrap();
        let hash = format!("{:x}", Sha256::digest(&wire));
        assert!(checked_durations(&wire, &hash).is_none(), "{path}");
        assert!(checked_difference(&wire, &hash, &query).is_none(), "{path}");
    }
    let log = capture.0.lock().unwrap();
    for method in ["checked_difference", "selected_difference"] {
        for error in [true, false] {
            assert!(log.iter().any(|r| r["function"] == format!("compute_api::durations::{method}") && r["error"] == error), "{method} {error}");
        }
    }
    assert!(!serde_json::to_string(&*log).unwrap().contains("untrusted"));
}
