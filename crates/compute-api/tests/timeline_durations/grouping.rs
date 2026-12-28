use super::*;
use stkcraft_compute_api::timeline::durations::{checked_durations, checked_grouping};

// Captures are produced by the Rust library and read-only MCP over the
// P2ay ISS Europe project. Corrupted copies below test rejection only.
fn read_index(name: &str, pin: &str) -> (Vec<u8>, Value) {
    let bytes = fs::read(PathBuf::from(env::var_os("STKCRAFT_P2BM_DIR").unwrap()).join(name)).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), pin);
    let value = serde_json::from_slice(&bytes).unwrap();
    (bytes, value)
}

#[test]
fn empty_bytes_cannot_satisfy_a_grouping_request() {
    assert!(checked_grouping(&[], "", &Value::Null, "").is_none());
}

#[test]
#[ignore = "requires pinned P2ay and P2bm Europe ISS replies"]
fn grouped_reply_requires_the_original_query_and_source_set() {
    let (tag, prior) = PINNED[3];
    let raw = read(tag, prior);
    let source = checked_durations(&raw, prior).unwrap().source_set_sha256;
    let sha = "08cf8d057717a9424468fa48ce1a4afc4b78a43345a8b5d471cb13dfdc1cb573";
    let (bytes, data) = read_index("europe-1-0.json", sha);
    let query = json!({"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true,"minimumDurationNs":"1","lastIntervals":2,"keepGapsAtLeastNs":"5143532409668"});
    let capture = std::sync::Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(capture.clone());
    let got = checked_grouping(&bytes, sha, &query, &source).unwrap();
    assert_eq!(got["contextSha256"], "d9a0aaecb19312caf1ceff394bf24e71dd39ad506e85e8f7093c764f575c97b0");
    assert_eq!(got["any"]["groups"][0]["numbers"], json!([6, 7]));
    assert_eq!(got["any"]["bridgedNs"], "5116111450195");
    assert_eq!(got["any"]["selectedNs"], data.pointer("/intervalReport/ordinalSelection/any/totalNs").unwrap().clone());
    assert!(checked_grouping(&raw, prior, &query, &source).is_none());
    assert!(checked_grouping(&bytes, prior, &query, &source).is_none());
    assert!(checked_grouping(&bytes, sha, &query, prior).is_none());
    for (key, value) in [
        ("name", json!("untrusted_input")),
        ("anchorId", json!(2)),
        ("minimumObjects", json!(1)),
        ("includeTransitions", json!(false)),
        ("minimumDurationNs", json!("0")),
        ("maximumDurationNs", json!("1")),
        ("lastIntervals", json!(3)),
        ("firstIntervals", json!(2)),
        ("keepGapsAtLeastNs", json!("5143532409669")),
        ("untrusted_input", json!(1)),
    ] {
        let mut changed = query.clone();
        changed[key] = value;
        assert!(checked_grouping(&bytes, sha, &changed, &source).is_none(), "{key}");
    }
    let mut missing = query.clone();
    for key in ["lastIntervals", "minimumDurationNs", "keepGapsAtLeastNs", "anchorId", "includeTransitions"] {
        missing.as_object_mut().unwrap().remove(key);
        assert!(checked_grouping(&bytes, sha, &missing, &source).is_none(), "{key}");
        missing = query.clone();
    }
    let t = missing.as_object_mut().unwrap().remove("keepGapsAtLeastNs").unwrap();
    missing["keepGapsAtMostNs"] = t;
    assert!(checked_grouping(&bytes, sha, &missing, &source).is_none());
    let records = capture.0.lock().unwrap();
    for error in [true, false] {
        assert!(records.iter().any(|r| r["function"] == "compute_api::durations::checked_grouping" && r["error"] == error));
    }
    assert!(!serde_json::to_string(&*records).unwrap().contains("untrusted_input"));
}

#[test]
#[ignore = "requires the pinned P2bm Europe ISS reply"]
fn rehashing_modified_members_and_even_equal_totals_cannot_authorize_a_group() {
    let sha = "b2f6af5d4ad5f4d0bb741a0b4b9646bf97a57a98c3f750ff83679e339c004abd";
    let (bytes, data) = read_index("europe-0.json", sha);
    assert!(checked_durations(&bytes, sha).is_some());
    for (path, value) in [
        ("/any/groups/1/numbers/0", json!(1)),
        ("/any/groups/1/startOffsetNs", json!("0")),
        ("/any/groups/1/endOffsetNs", json!("0")),
        ("/any/groups/1/gapsNs/0", json!("0")),
        ("/any/groups/1/selectedNs", json!("0")),
        ("/any/groups/1/bridgedNs", json!("0")),
        ("/any/bridgedNs", json!("0")),
        ("/any/selectedNs", json!("0")),
        ("/sourceSetSha256", json!(sha)),
        ("/sources/0/fromId", json!(0)),
        ("/sources/0/contextSha256", json!(sha)),
        ("/coincidence/contextSha256", json!(sha)),
        ("/order", json!(["grouping", "ordinal", "duration"])),
        ("/affectsCoverage", json!(true)),
        ("/evidence/algorithmStatus", json!("proved")),
        ("/keepGapsAtLeastNs", json!("05143532409668")),
        ("/gaps", Value::Null),
        ("/sources", json!([])),
        ("/all", Value::Null),
    ] {
        let mut altered = data.clone();
        let index = &mut altered["intervalReport"]["gapGrouping"];
        assert_ne!(index.pointer(path).unwrap(), &value);
        *index.pointer_mut(path).unwrap() = value;
        index.as_object_mut().unwrap().remove("contextSha256");
        index.sort_all_objects();
        index["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(&index).unwrap())));
        let encoded = serde_json::to_vec(&altered).unwrap();
        let digest = format!("{:x}", Sha256::digest(&encoded));
        assert!(checked_durations(&encoded, &digest).is_none(), "{path}");
    }
}
