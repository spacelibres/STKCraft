//! Replay the pinned, independent Rust/MCP schedules from P2bs.
use super::*;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
fn archive(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(std::env::var_os("STKCRAFT_P2BS_DIR").unwrap()).join(format!("{name}.json"))).unwrap()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires exact P2ay Europe parent and P2bs response"]
fn web_local_schedule_is_read_only_and_redacts_drafts() {
    #[derive(Default)]
    struct Audit(std::sync::Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Audit {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, v: Value) {
            if v["function"].as_str().is_some_and(|s| s.starts_with("web::")) {
                self.0.lock().unwrap().push(v);
            }
        }
    }
    let log = std::sync::Arc::new(Audit::default());
    let _scope = stkcraft_trace::install(log.clone());
    let (parent, raw) = replay::base("europe");
    let reference = archive("europe-1-1");
    assert_eq!(format!("{:x}", Sha256::digest(&reference)), "c8bfa6e9223b6c001078956cf57a0b0f9b22698fafaaeb758ce9c7aab9f4d35c");
    let (mut expected, _) = replay::solve(&reference);
    let index = expected["intervalReport"].as_object_mut().unwrap().remove("fixedTimeOffset").unwrap();
    assert!(expected == parent);
    let (mut v, req) = duration::setup("europe", &parent);
    assert!(!v.schedule_input("private-draft"));
    v.publish(&req, parent.clone(), None, false).unwrap();
    assert!(v.schedule_action("schedule", None));
    assert!(v.schedule_input(index["timeOffsetNs"].as_str().unwrap()));
    assert!(v.schedule_action("applyoffset", None));
    assert_eq!(v.schedule.as_ref().unwrap().data.digest, index["contextSha256"]);
    assert!(v.schedule_action("offsetnext", None) && v.schedule_action("offsetprev", None));
    assert!(!v.schedule_action("offsetprev", None));
    assert!(v.schedule_action("offsetclip", Some(1)));
    assert!(!v.schedule_action("offsetclip", Some(usize::MAX)));
    assert!(v.pair_action("pair"));
    let m = v.model.as_mut().unwrap();
    m.order.reverse();
    m.visible.fill(false);
    assert!(v.board().contains("data-series=\"schedule\""));
    v.model.as_mut().unwrap().solo = Some(0);
    assert!(!v.board().contains("data-series=\"schedule\""));
    assert!(!v.schedule_action("offsetclip", Some(1)));
    v.model.as_mut().unwrap().solo = None;
    for bad in ["private-draft<script>", &"1".repeat(256), "1e-3", "-0", "01", &i128::MAX.to_string()] {
        assert!(v.schedule_input(bad));
        assert!(!v.schedule_action("applyoffset", None));
        let board = v.board();
        assert!(board.contains("偏移无效") && !board.contains("private-draft"));
        assert_eq!(v.schedule.as_ref().unwrap().data.digest, index["contextSha256"]);
    }
    assert!(v.bytes == raw);
    // Lose the displayed track binding while the original bytes still check.
    // Even a valid displacement must not attach to another visible row.
    let selected = v.schedule.as_ref().unwrap().track;
    // A hidden, unselected track is part of the pinned solve too.
    let other = (selected + 1) % v.model.as_ref().unwrap().tracks.len();
    let old = std::mem::take(&mut v.model.as_mut().unwrap().tracks[other].context_sha256);
    assert!(v.schedule_input("0"));
    assert!(!v.schedule_action("applyoffset", None));
    assert_eq!(v.schedule.as_ref().unwrap().data.digest, index["contextSha256"]);
    v.model.as_mut().unwrap().tracks[other].context_sha256 = old;
    v.model.as_mut().unwrap().tracks[selected].context_sha256.clear();
    assert!(v.schedule_input("0"));
    assert!(!v.schedule_action("applyoffset", None));
    assert_eq!(v.schedule.as_ref().unwrap().data.digest, index["contextSha256"]);
    v.publish(&req, parent, None, false).unwrap();
    assert!(v.schedule.is_none());
    let data = log.0.lock().unwrap();
    for name in ["web::View::schedule_action", "web::View::schedule_input", "web::Schedule::bind"] {
        for err in [true, false] {
            assert!(data.iter().any(|v| v["function"] == name && v["error"] == err), "{name} {err}");
        }
    }
    for name in [
        "web::Schedule::bind",
        "web::Schedule::lane",
        "web::View::schedule_controls",
        "web::schedule::Row::description",
        "web::schedule::Row::reason",
    ] {
        assert!(data.iter().any(|v| v["function"] == name && v["output"].is_object()), "{name}");
    }
    assert!(!serde_json::to_string(&*data).unwrap().contains("private-draft"));
}

fn schema() -> Value {
    json!({"properties":{"includeTransitions":{"type":"boolean"},"offsetSource":{"type":"integer"},"timeOffsetNs":{"type":"string"},"expectedSourceSetSha256":{"type":"string"},"leftSource":{"type":"integer"},"rightSource":{"type":"integer"},"keepGapsAtLeastNs":{"type":"string"},"lastIntervals":{"type":"integer"},"minimumDurationNs":{"type":"string"}}})
}

#[test]
fn no_schedule_or_unbound_selector_without_evidence() {
    let mut v = View::default();
    for cmd in
        ["schedule", "applyoffset", "offsetsource", "offsetnext", "offsetprev", "offsetseek", "offsetstart", "offsetstop", "offsetclip", "unknown"]
    {
        assert!(!v.schedule_action(cmd, None));
    }
    assert!(!v.schedule_input("-1"));
    v.views.push(json!({"name":""}));
    for selector in
        [json!({"offsetSource":1}), json!({"timeOffsetNs":"1"}), json!({"offsetSource":1,"timeOffsetNs":"0","expectedSourceSetSha256":""})]
    {
        assert!(v.compute_params(&schema(), selector.as_object().cloned()).is_none());
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires 95 pinned P2bs ISS archives"]
fn web_schedule_matrix_matches_all_original_and_retained_edges() {
    let mut hash = Sha256::new();
    let mut cases = Vec::new();
    for tag in ["clip", "plain", "first", "europe", "cio"] {
        for source in 1..=if tag == "cio" { 3 } else { 4 } {
            for case in 0..5 {
                let name = format!("{tag}-{source}-{case}");
                let bytes = archive(&name);
                hash.update(format!("{name}.json").as_bytes());
                hash.update(Sha256::digest(&bytes));
                cases.push((tag, source, bytes));
            }
        }
    }
    assert_eq!(format!("{:x}", hash.finalize()), "0c554e5f150c81f8be67d00684c316dca26b9a7ef25f84a047f153b915ef4995");
    let mut totals = [0usize; 5];
    for (tag, source, bytes) in cases {
        let archive: Value = serde_json::from_slice(&bytes).unwrap();
        let (data, bytes) = replay::solve(&bytes);
        let source = replay::source(&archive, &data, source);
        let report = &data["intervalReport"];
        let index = &report["fixedTimeOffset"];
        let rows = index["rows"].as_array().unwrap();
        let (mut v, mut req) = duration::setup(tag, &data);
        req.params["offsetSource"] = json!(source);
        req.params["timeOffsetNs"] = index["timeOffsetNs"].clone();
        req.params["expectedSourceSetSha256"] = report["sourceSetSha256"].clone();
        v.pending = Some(duration::pending(&req));
        assert!(v.start(false, true));
        v.publish(&req, data.clone(), None, true).unwrap();
        v.pending = None;
        v.busy = false;
        assert!(v.resynced);
        assert_eq!(v.compute_params(&schema(), v.index_fields()), Some(req.params.clone()));
        let s = v.schedule.as_ref().unwrap();
        assert_eq!(s.data.digest, index["contextSha256"]);
        assert_eq!(s.data.count, index["count"]);
        assert_eq!(s.data.total_ns.to_string(), index["totalNs"]);
        assert_eq!(s.data.rows.len(), rows.len());
        assert_eq!(v.model.as_ref().unwrap().tracks[s.track].context_sha256, index["source"]["contextSha256"]);
        let html = v.layout();
        assert_eq!(html.matches("data-cmd=\"offsetclip\"").count(), s.data.count);
        assert_eq!(html.matches("id=\"earth\"").count(), 1);
        assert!(html.contains("data-series=\"schedule\"") && html.contains("class=\"dock\""));
        totals[0] += 1;
        totals[1] += usize::from(rows.is_empty());
        if rows.is_empty() {
            assert!(html.contains("来源无窗口"));
            assert!(!v.schedule_action("offsetstart", None) && !v.schedule_action("offsetseek", None));
        }
        let at = |v: &View| v.model.as_ref().unwrap().cursor;
        let ns = |v: &Value| v.as_str().unwrap().parse::<i128>().unwrap();
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                assert!(v.schedule_action("offsetnext", None));
            }
            let item = &v.schedule.as_ref().unwrap().data.rows[i];
            assert_eq!(item.shifted, [ns(&r["shiftedStartNs"]), ns(&r["shiftedStopNs"])]);
            totals[2] += 1;
            for (cmd, field) in [("offsetstart", "sourceStartChange"), ("offsetstop", "sourceStopChange")] {
                let k = r[field].as_u64().unwrap() as usize;
                let expected = ns(&report["transitions"]["changes"][k - 1]["offsetNs"]);
                assert!(v.schedule_action(cmd, None));
                // Original solver minutes can lie between nanosecond ticks.
                // Compare the stored minute and the scene's rounded TAI epoch independently.
                let original = &v.model.as_ref().unwrap().tracks[v.schedule.as_ref().unwrap().track].windows[i];
                assert_eq!(at(&v), if cmd == "offsetstart" { original.start_minutes } else { original.end_minutes });
                assert_eq!(stkcraft_time::TimeSpan::from_seconds_f64(at(&v) * 60.).unwrap().as_nanoseconds(), expected);
            }
            let before = at(&v);
            if r["window"].is_null() {
                assert!(!v.schedule_action("offsetseek", None) && !v.schedule_action("offsetclip", Some(i)));
                assert_eq!(at(&v), before);
                totals[3] += 1;
            } else {
                let (a, b) = (ns(&r["window"]["startOffsetNs"]), ns(&r["window"]["stopOffsetNs"]));
                assert_eq!(v.schedule.as_ref().unwrap().data.rows[i].retained.map(|span| (span.start_ns, span.stop_ns)), Some((a, b)));
                assert!(v.schedule_action("offsetseek", None));
                let minutes = |n| stkcraft_time::TimeSpan::from_nanoseconds(n).seconds_f64() / 60.;
                assert_eq!(stkcraft_time::TimeSpan::from_seconds_f64(at(&v) * 60.).unwrap().as_nanoseconds(), a);
                assert!(v.schedule_action("offsetclip", Some(i)));
                assert_eq!(at(&v), minutes(a).midpoint(minutes(b)));
                totals[4] += 1;
            }
        }
        assert!(!v.schedule_action("offsetnext", None));
        assert!(v.bytes == bytes);
        assert_eq!(v.download_name(), Some(format!("timeline-{:x}.json", Sha256::digest(&bytes))));
    }
    println!("archives, empty, rows, excluded, retained = {totals:?}");
    assert_eq!(totals, [95, 20, 260, 104, 156]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires P2bs combined ISS response"]
fn web_schedule_accepts_only_the_exact_combined_request() {
    let bytes = archive("joined");
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "b337820608c96fb3b6a3ad516e00bc4d97340be9b80009bd4403367845a41a37");
    let (data, bytes) = replay::solve(&bytes);
    let (mut v, mut r) = duration::setup("europe", &data);
    let args = &mut r.params;
    args["leftSource"] = json!(1);
    args["rightSource"] = json!(2);
    args["minimumDurationNs"] = json!("1");
    args["lastIntervals"] = json!(2);
    args["keepGapsAtLeastNs"] = json!("5143532409668");
    args["expectedSourceSetSha256"] = data["intervalReport"]["sourceSetSha256"].clone();
    assert!(v.publish(&r, data.clone(), None, false).is_err());
    r.params["offsetSource"] = json!(2);
    r.params["timeOffsetNs"] = json!("-1");
    v.publish(&r, data.clone(), None, false).unwrap();
    assert_eq!(v.bytes, bytes);
    let download = v.download_name().unwrap();
    assert_eq!(v.compute_params(&schema(), v.index_fields()), Some(r.params.clone()));
    let original = v.board();
    for (key, value) in [
        ("offsetSource", json!(1)),
        ("timeOffsetNs", json!("1")),
        ("timeOffsetNs", json!("-01")),
        ("timeOffsetNs", json!(-1)),
        ("expectedSourceSetSha256", json!(v.digest)),
        ("leftSource", json!(2)),
        ("minimumDurationNs", json!("2")),
    ] {
        let mut bad = r.clone();
        bad.params[key] = value;
        assert!(v.publish(&bad, data.clone(), None, true).is_err(), "{key}");
        assert_eq!(v.board(), original);
    }
    for field in [
        "/source/contextSha256",
        "/rows/0/sourceStopChange",
        "/rows/0/shiftedStartNs",
        "/rows/0/status",
        "/rows/0/window/startOffsetNs",
        "/rows/0/window/durationNs",
        "/count",
        "/totalNs",
        "/scope",
        "/evidence/proofSha256",
        "/contextSha256",
    ] {
        let mut altered = data.clone();
        *altered["intervalReport"]["fixedTimeOffset"].pointer_mut(field).unwrap() = Value::Null;
        assert!(v.publish(&r, altered, None, false).is_err(), "{field}");
        assert!(v.bytes == bytes);
    }
    let mut old_schema = schema();
    old_schema["properties"].as_object_mut().unwrap().remove("timeOffsetNs");
    assert!(v.compute_params(&old_schema, v.index_fields()).is_none());
    let mut partial = v.index_fields().unwrap();
    partial.remove("timeOffsetNs");
    partial.remove("offsetSource");
    assert!(v.compute_params(&schema(), Some(partial)).is_none());
    assert!(v.schedule_action("offsetsource", None));
    assert!(v.pair_action("pairswap"));
    assert!(v.schedule_input("+1") && v.schedule_action("applyoffset", None));
    let local = v.compute_params(&schema(), v.index_fields()).unwrap();
    assert_eq!(local["timeOffsetNs"], "1");
    assert_eq!(local["offsetSource"], 3);
    assert_eq!(local["leftSource"], 2);
    assert_eq!(v.download_name(), Some(download.clone()));
    assert!(v.bytes == bytes);
    assert!(v.schedule_action("schedule", None));
    assert!(v.schedule.is_none());
    assert_eq!(v.download_name(), Some(download.clone()));
    let mut resumed = r.clone();
    resumed.request_id += 1;
    assert!(v.start(false, false));
    v.pending = Some(duration::pending(&resumed));
    assert!(!v.schedule_action("schedule", None) && v.index_fields().is_none());
    v.cancel = true;
    v.busy = false;
    assert!(!v.schedule_action("schedule", None));
    assert!(v.start(false, true) && !v.cancel);
    assert!(v.publish(&r, data.clone(), None, true).is_err());
    assert_eq!(v.download_name(), Some(download));
    assert_eq!(v.pending.as_ref().unwrap().request().params, r.params);
    v.publish(&resumed, data, None, true).unwrap();
    assert!(v.resynced && v.bytes == bytes);
    assert_eq!(v.schedule.as_ref().unwrap().data.offset, -1);
    v.accepted.as_mut().unwrap().params["timeOffsetNs"] = json!("1");
    assert!(v.download_name().is_none());
    v.clear();
    assert!(v.schedule.is_none() && v.download_name().is_none());
}
