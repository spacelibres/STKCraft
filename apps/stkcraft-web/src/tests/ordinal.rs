use super::*;

#[test]
#[ignore = "requires the P2bi Rust and read-only MCP CIO archive"]
fn ordinal_bound_reply_preserves_full_download() {
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2BI_DIR").unwrap());
    let bytes = std::fs::read(root.join("cio-2.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "cc451e076c03db00f1f230f3a07d6bf19a43b29d8ec5665d768c4a5eedbd5697");
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    let (mut v, mut req) = duration::setup("cio", &data);
    req.params["lastIntervals"] = json!(6);
    req.params["minimumDurationNs"] = json!("600000000000");
    v.publish(&req, data, Some(1), false).unwrap();
    let m = v.model.as_ref().unwrap();
    assert_eq!(m.windows(m.tracks.len()).unwrap().iter().map(|w| w.index + 1).collect::<Vec<_>>(), [9, 11, 12, 13, 14, 16]);
    assert_eq!(v.bytes, bytes);
}

// The schema below is only for the protocol negotiation tests. The scientific
// rows and expected selections all come from independently pinned archives.
fn schema() -> Value {
    json!({"properties":{
        "includeTransitions":{"type":"boolean"},
        "minimumDurationNs":{"type":"string"},"maximumDurationNs":{"type":"string"},
        "firstIntervals":{"type":"integer"},"lastIntervals":{"type":"integer"}
    }})
}

#[test]
fn indexed_requests_never_downgrade_or_borrow_extra_fields() {
    let mut v = View::default();
    assert!(v.compute_params(&schema(), None).is_none());
    v.views.push(json!({"name":"test"}));
    assert_eq!(v.compute_params(&Value::Null, None), Some(json!({"name":"test"})));
    assert!(v.duration.indexed_fields().is_none());
    let fields = |value: Value| value.as_object().cloned();
    for bad in [
        json!({}),
        json!({"name":"other"}),
        json!({"firstIntervals":1,"lastIntervals":1}),
        json!({"lastIntervals":20002}),
        json!({"firstIntervals":"1"}),
        json!({"firstIntervals":0}),
        json!({"lastIntervals":null}),
        json!({"minimumDurationNs":"2","maximumDurationNs":"1"}),
    ] {
        assert!(v.compute_params(&schema(), fields(bad)).is_none());
    }
    let query = json!({"maximumDurationNs":"0","lastIntervals":20001});
    assert!(v.compute_params(&Value::Null, fields(query.clone())).is_none());
    let mut bad = schema();
    bad["properties"]["lastIntervals"]["type"] = json!("number");
    assert!(v.compute_params(&bad, fields(query.clone())).is_none());
    assert_eq!(
        v.compute_params(&schema(), fields(query)),
        Some(json!({"name":"test","includeTransitions":true,"maximumDurationNs":"0","lastIntervals":20001}))
    );
}

fn inspect(v: &mut View, index: &Value) -> [usize; 5] {
    use crate::timeline::Kind;
    let mut totals = [0usize; 5];
    let model = v.model.as_ref().unwrap();
    let sources = model.tracks.len();
    let count = sources + model.derived.len();
    for lane in 0..count {
        let m = v.model.as_mut().unwrap();
        let hit = if let Some(t) = m.tracks.get(lane) {
            index["sources"].as_array().unwrap().iter().find(|s| s["contextSha256"] == t.context_sha256).unwrap()
        } else {
            &index[match m.derived[lane - sources].kind {
                Kind::All => "all",
                Kind::Any => "any",
                Kind::Coincidence { .. } => "coincidence",
                Kind::Gaps => "gaps",
                Kind::Minus | Kind::Reverse | Kind::Xor => panic!("unexpected pair in unpaired archive"),
            }]
        };
        let expected: Vec<usize> = serde_json::from_value(hit["numbers"].clone()).unwrap();
        let (rows, original, total) = m.series(lane).unwrap();
        assert_eq!(json!(original), hit["originalCount"]);
        assert_eq!(total.to_string(), hit["totalNs"]);
        assert!(rows.iter().map(|w| w.index + 1).eq(expected.iter().copied()));
        totals[0] += 1;
        totals[1] += original;
        totals[2] += expected.len();
        totals[3] += usize::from(expected.is_empty());
        assert!(m.select(lane, None));
        for page in 0..expected.len().div_ceil(6).max(1) {
            totals[4] += 1;
            v.page = page;
            let html = v.detail();
            assert!(html.contains(&format!("{}/{} 段", expected.len(), original)));
            if expected.is_empty() {
                assert!(html.contains(if original == 0 { "此时段内无匹配区间" } else { "无符合时长的区间" }));
            }
            for (rank, n) in expected.iter().enumerate() {
                let i = n - 1;
                let key = format!(r#"data-cmd="clip" data-track="{lane}" data-index="{i}""#);
                assert_eq!(html.contains(&key), rank / 6 == page);
                if rank / 6 != page {
                    continue;
                }
                let m = v.model.as_mut().unwrap();
                assert!(m.select(lane, Some(i)));
                assert_eq!(m.cursor_row(), Some((page, Some(i))));
                let label = if lane < sources { format!("第 {n} 段</span>") } else { format!("窗口来源 #{n}</span>") };
                assert!(v.detail().contains(&label));
            }
        }
    }
    totals
}

#[test]
#[ignore = "requires original P2ay complete replies and 20 P2bi Rust/MCP exports"]
fn local_and_bound_selections_agree_on_every_archive_and_page() {
    let root = |key: &str| std::path::PathBuf::from(std::env::var_os(key).unwrap());
    // SHA256 of the four concatenated 32-byte digests in case order.
    for (tag, pin) in [
        ("clip", "97998b175f7a46f6441dd139190e2b7ad52a611d6277fdece5286ed9f82e5e74"),
        ("plain", "cd669bca852616026d02328f09ccd4f4789eec2831d74cd3b7903f517f56c577"),
        ("first", "604b201f74d544b29c0488295e2ec060c85d70d522c5c71433c31a3156b3527b"),
        ("europe", "e98764370bd1e23d3944a5dc833009acf41e030cee48ba134e4af5ceba0e5a4d"),
        ("cio", "fac8602c0db4f1903495383947bdf37b763db0d86fdbd6e645be99a5884328a4"),
    ] {
        let original = std::fs::read(root("STKCRAFT_P2AY_DIR").join(format!("{tag}.json"))).unwrap();
        let base: Value = serde_json::from_slice(&original).unwrap();
        let mut hash = Sha256::new();
        for (case, (seconds, last, n)) in [("", false, 1), ("0.000000001", true, 2), ("600", true, 6), ("", false, 20001)].into_iter().enumerate() {
            let raw = std::fs::read(root("STKCRAFT_P2BI_DIR").join(format!("{tag}-{case}.json"))).unwrap();
            hash.update(Sha256::digest(&raw));
            let data: Value = serde_json::from_slice(&raw).unwrap();
            let index = &data["intervalReport"]["ordinalSelection"];
            let mut parent = data.clone();
            let report = parent["intervalReport"].as_object_mut().unwrap();
            report.remove("durationSelection");
            report.remove("ordinalSelection");
            assert!(parent == base);
            let (mut v, mut request) = duration::setup(tag, &base);
            assert_eq!(v.compute_params(&schema(), None), Some(request.params.clone()));
            v.publish(&request, base.clone(), None, false).unwrap();
            assert!(v.duration_action("duration"));
            assert!(v.duration.input("duration-min", seconds));
            assert!(v.duration_action(if last { "lastintervals" } else { "firstintervals" }));
            assert!(v.duration.input("duration-count", &n.to_string()));
            assert!(v.duration_action("applyduration"));
            let fields = v.duration.indexed_fields().unwrap();
            let key = if last { "lastIntervals" } else { "firstIntervals" };
            assert_eq!(fields.get(key), Some(&json!(n)));
            assert_eq!(v.bytes, original);
            assert!(v.detail().contains("无筛选索引"));
            let name = v.download_name().unwrap();
            assert_eq!(name, format!("timeline-{:x}.json", Sha256::digest(&original)));
            let local = inspect(&mut v, index);
            if tag == "clip" {
                let m = v.model.as_mut().unwrap();
                let hidden = m.tracks.iter().position(|t| t.from == "ZIML").unwrap();
                assert!(!m.shown(hidden));
                assert!(m.select(hidden, None) && m.move_selected(true));
                assert_eq!(inspect(&mut v, index), local);
            }
            // A local edit made during a handshake cannot change the frozen job.
            assert!(v.duration_action("clearduration"));
            request.params = v.compute_params(&schema(), Some(fields.clone())).unwrap();
            assert_eq!(v.bytes, original);
            v.publish(&request, data.clone(), Some(1), false).unwrap();
            assert_eq!(v.duration.indexed_fields(), Some(fields));
            assert!(v.detail().contains("含后台首尾索引"));
            assert_eq!(inspect(&mut v, index), local);
            assert!(v.duration_action("clearduration"));
            assert_eq!(v.bytes, raw);
            assert_eq!(v.digest, format!("{:x}", Sha256::digest(&raw)));
            assert_ne!(v.download_name(), Some(name));
            assert_eq!(v.download_name(), Some(format!("timeline-{}.json", v.digest)));
            let [lanes, original, selected, empty, pages] = local;
            eprintln!("WASM_MODEL {tag} case={case} {key}={n} lanes={lanes} original={original} selected={selected} empty={empty} pages={pages}");
        }
        assert_eq!(format!("{:x}", hash.finalize()), pin);
    }
}

#[test]
#[ignore = "requires the P2bi Rust/MCP CIO archive"]
fn invalid_cuts_stale_jobs_and_rehashed_rows_never_replace_verified_data() {
    use std::sync::{Arc, Mutex};
    #[derive(Default)]
    struct Log(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Log {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            if fields["function"].as_str().is_some_and(|s| s.starts_with("web::")) {
                self.0.lock().unwrap().push(fields);
            }
        }
    }
    let log = Arc::new(Log::default());
    let _guard = stkcraft_trace::install(log.clone());
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2BI_DIR").unwrap());
    let bytes = std::fs::read(root.join("cio-2.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "cc451e076c03db00f1f230f3a07d6bf19a43b29d8ec5665d768c4a5eedbd5697");
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    let (mut v, mut req) = duration::setup("cio", &data);
    req.params["lastIntervals"] = json!(6);
    req.params["minimumDurationNs"] = json!("600000000000");
    v.publish(&req, data.clone(), Some(1), false).unwrap();
    let original = v.board();
    let digest = v.digest.clone();
    assert!(v.download_name().is_some());
    v.digest = "privat".into();
    assert!(v.download_name().is_none());
    v.digest.clone_from(&digest);
    for bad in ["0", "0001", "-1", "+1", "1.5", "1e1", " 1", "20002", "10000001", "private-draft"] {
        assert!(v.duration_action("duration"));
        assert_eq!(v.duration.draft, ["600", "", "6", ""]);
        assert!(v.duration_action("firstintervals"));
        assert!(v.duration.input("duration-count", bad));
        assert!(v.duration.draft[2].chars().count() <= 6);
        assert!(!v.duration_action("applyduration"));
        assert!(v.duration.indexed_fields().is_none());
        assert!(v.board().contains("role=\"alert\"") && !v.board().contains("privat"));
        assert_eq!(v.board().matches(r#"aria-invalid="true""#).count(), 1);
        assert!(v.duration_action("duration"));
        assert_eq!(v.board(), original);
    }
    for (lo, hi, count, errors) in [("", "", "", 4), ("1.", "", "1", 1), ("", "1.", "1", 1), ("3", "2", "1", 2)] {
        assert!(v.duration_action("duration"));
        for (key, value) in [("duration-min", lo), ("duration-max", hi), ("duration-count", count)] {
            assert!(v.duration.input(key, value));
        }
        assert!(!v.duration_action("applyduration"));
        assert_eq!(v.board().matches(r#"aria-invalid="true""#).count(), errors);
        assert!(v.duration_action("duration"));
        assert_eq!(v.board(), original);
    }
    for key in ["firstIntervals", "lastIntervals", "minimumDurationNs"] {
        let mut bad = req.clone();
        if key == "firstIntervals" {
            bad.params.as_object_mut().unwrap().remove("lastIntervals");
        }
        bad.params[key] = if key == "minimumDurationNs" {
            json!("600000000001")
        } else if key == "firstIntervals" {
            json!(6)
        } else {
            json!(5)
        };
        assert!(v.publish(&bad, data.clone(), None, true).is_err());
    }
    for key in ["ordinalSelection", "durationSelection"] {
        let mut bad = data.clone();
        bad["intervalReport"].as_object_mut().unwrap().remove(key);
        assert!(v.publish(&req, bad, None, true).is_err());
    }
    for path in ["/any/numbers/0", "/gaps/eligibleCount", "/sources/0/totalNs", "/sourceSetSha256", "/coincidence/contextSha256", "/contextSha256"] {
        let mut bad = data.clone();
        let index = &mut bad["intervalReport"]["ordinalSelection"];
        *index.pointer_mut(path).unwrap() = if path.ends_with("Sha256") {
            json!("0".repeat(64))
        } else if path.ends_with("Ns") {
            json!("0")
        } else {
            json!(1)
        };
        if path != "/contextSha256" {
            index.as_object_mut().unwrap().remove("contextSha256");
            index.sort_all_objects();
            index["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(&index).unwrap())));
        }
        assert!(v.publish(&req, bad, None, true).is_err(), "{path}");
        assert_eq!(v.board(), original);
        assert_eq!(v.digest, digest);
        assert_eq!(v.bytes, bytes);
    }
    let fields = v.duration.indexed_fields().unwrap();
    assert!(v.compute_params(&Value::Null, Some(fields.clone())).is_none());
    assert_eq!(v.compute_params(&schema(), Some(fields)), Some(req.params.clone()));
    assert!(v.start(false, false));
    let mut current = req.clone();
    current.request_id += 1;
    v.pending = Some(duration::pending(&current));
    assert!(v.detail().contains(r#"data-cmd="indexed" disabled"#));
    assert!(v.header().contains(r#"data-cmd="cancel""#));
    v.cancel = true;
    assert!(!v.start(false, true));
    assert!(v.publish(&req, data.clone(), None, false).is_err());
    assert_eq!(v.bytes, bytes);
    v.busy = false;
    assert!(v.header().contains(r#"data-cmd="resume""#));
    assert!(v.duration_action("clearduration"));
    assert!(v.start(false, true) && !v.cancel);
    assert_eq!(v.pending.as_ref().unwrap().request().params, current.params);
    let mut stale = current.clone();
    stale.params["lastIntervals"] = json!(5);
    assert!(v.publish(&stale, data.clone(), None, true).is_err());
    assert_eq!(v.bytes, bytes);
    assert!(v.duration.indexed_fields().is_none());
    v.publish(&current, data, None, true).unwrap();
    assert_eq!(v.board(), locked_board(&original));
    assert!(v.resynced && v.bytes == bytes);
    let records = log.0.lock().unwrap();
    for name in [
        "duration::Choice::checked",
        "duration::Editor::indexed_fields",
        "View::compute_params",
        "View::download_name",
        "View::publish",
        "View::duration_action",
    ] {
        for error in [false, true] {
            assert!(records.iter().any(|r| r["function"] == format!("web::{name}") && r["error"] == error), "{name} {error}");
        }
    }
    assert!(!records.iter().any(|r| r.to_string().contains("privat")));
}
