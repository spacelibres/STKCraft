//! P2bm Rust and read-only MCP exports. Check the bytes independently
//! of the reply's own context digest before using any of the intervals.
use super::*;
use std::path::PathBuf;

#[test]
#[ignore = "requires the P2bm Europe archive"]
fn equal_gap_reply_retains_members_and_download() {
    let bytes = std::fs::read(PathBuf::from(std::env::var_os("STKCRAFT_P2BM_DIR").unwrap()).join("europe-0.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "b2f6af5d4ad5f4d0bb741a0b4b9646bf97a57a98c3f750ff83679e339c004abd");
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    let (mut view, mut req) = duration::setup("europe", &data);
    req.params["keepGapsAtLeastNs"] = json!("5143532409668");
    view.publish(&req, data, None, true).unwrap();
    let m = view.model.as_mut().unwrap();
    assert!(m.select(m.tracks.len(), None));
    assert_eq!(m.windows(m.selected).unwrap().len(), 7);
    assert!(view.detail().contains("G × 2"));
    assert!(view.detail().contains("HTTPS 重同步"));
    view.snapshot = None;
    let offline = view.detail();
    assert!(offline.contains("离线重放"));
    assert!(!offline.contains("HTTPS"));
    assert!(!offline.contains("修订 "));
    assert_eq!(view.bytes, bytes);
}

fn schema() -> Value {
    json!({"properties":{
        "includeTransitions":{"type":"boolean"},"firstIntervals":{"type":"integer"},"lastIntervals":{"type":"integer"},
        "minimumDurationNs":{"type":"string"},"maximumDurationNs":{"type":"string"},
        "keepGapsAtLeastNs":{"type":"string"},"keepGapsAtMostNs":{"type":"string"}
    }})
}

#[test]
fn gap_requests_require_exact_schema_and_canonical_values() {
    let page = View { views: vec![json!({"name":"test"})], ..View::default() };
    let fields = |v: Value| v.as_object().cloned();
    for bad in [
        json!({"keepGapsAtLeastNs":1}),
        json!({"keepGapsAtMostNs":"00"}),
        json!({"keepGapsAtLeastNs":"0","keepGapsAtMostNs":"0"}),
        json!({"keepGapsAtMostNs":"340282366920938463463374607431768211456"}),
    ] {
        assert!(page.compute_params(&schema(), fields(bad)).is_none());
    }
    let mut old = schema();
    old["properties"]["keepGapsAtLeastNs"]["type"] = json!("number");
    let query = json!({"keepGapsAtLeastNs":"0"});
    assert!(page.compute_params(&old, fields(query.clone())).is_none());
    let params = page.compute_params(&schema(), fields(query)).unwrap();
    assert_eq!(params["keepGapsAtLeastNs"], "0");
    assert!(page.compute_params(&schema(), None).unwrap().get("keepGapsAtLeastNs").is_none());
}

fn inspect(view: &mut View, index: &Value) -> [usize; 5] {
    use crate::timeline::Kind;
    let mut totals = [0; 5];
    let model = view.model.as_ref().unwrap();
    let sources = model.tracks.len();
    let lanes = sources + model.derived.len();
    for lane in 0..lanes {
        let m = view.model.as_mut().unwrap();
        let expected = if let Some(t) = m.tracks.get(lane) {
            index["sources"].as_array().unwrap().iter().find(|s| s["contextSha256"] == t.context_sha256).unwrap()
        } else {
            &index[match m.derived[lane - sources].kind {
                Kind::All => "all",
                Kind::Any => "any",
                Kind::Gaps => "gaps",
                Kind::Minus | Kind::Reverse | Kind::Xor => panic!("unexpected pair in unpaired archive"),
                Kind::Coincidence { .. } => "coincidence",
            }]
        };
        let set = m.groups(lane).unwrap();
        let (rows, original, selected) = m.series(lane).unwrap();
        assert_eq!(original, set.original_count);
        assert_eq!(selected, set.selected_ns);
        assert_eq!(expected["originalCount"], original);
        assert_eq!(expected["eligibleCount"], set.eligible_count);
        assert_eq!(expected["selectedNs"], selected.to_string());
        assert_eq!(expected["bridgedNs"], set.bridged_ns.to_string());
        let groups = &set.groups;
        assert_eq!(expected["groups"].as_array().unwrap().len(), groups.len());
        let mut members = vec![];
        for (id, g) in groups.iter().enumerate() {
            assert_eq!(
                expected["groups"][id],
                json!({
                    "numbers":g.numbers,"startOffsetNs":g.start_ns.to_string(),"endOffsetNs":g.stop_ns.to_string(),
                    "gapsNs":g.gaps_ns.iter().map(u128::to_string).collect::<Vec<_>>(),
                    "selectedNs":g.selected_ns.to_string(),"bridgedNs":g.bridged_ns.to_string()
                })
            );
            for n in &g.numbers {
                members.push((id, n - 1, g.numbers[0] - 1, members.len()));
            }
        }
        assert!(rows.iter().map(|w| w.index).eq(members.iter().map(|x| x.1)));
        let pages = rows.len().div_ceil(6).max(1);
        let count = groups.len();
        totals[0] += 1;
        totals[1] += usize::from(rows.is_empty());
        totals[2] += groups.len();
        totals[3] += rows.len();
        totals[4] += pages;
        assert!(m.select(lane, None));
        for page in 0..pages {
            view.page = page;
            let html = view.detail();
            assert!(html.contains(&format!("G × {count}")));
            assert!(html.contains(&format!("{}/{} 段", members.len(), original)));
            assert_eq!(html.matches(r#"class="group-badge""#).count(), members.iter().skip(6 * page).take(6).count());
            for (id, member, _, rank) in &members {
                let key = format!(r#"data-cmd="group" data-track="{lane}" data-index="{member}" data-group="{id}""#);
                assert_eq!(html.contains(&key), rank / 6 == page);
            }
        }
        for (id, member, first, rank) in members {
            let m = view.model.as_mut().unwrap();
            assert!(m.select_group(lane, id, member));
            assert_eq!(m.cursor_row().unwrap().1, Some(first));
            let start = m.windows(lane).unwrap().iter().find(|w| w.index == first).unwrap();
            assert_eq!(m.cursor, start.start_minutes.midpoint(start.end_minutes));
            assert!(m.select(lane, Some(member)));
            assert_eq!(m.cursor_row(), Some((rank / 6, Some(member))));
            view.page = rank / 6;
            let n = member + 1;
            let label = if lane < sources { format!("第 {n} 段</span>") } else { format!("窗口来源 #{n}</span>") };
            assert!(view.detail().contains(&label));
        }
    }
    totals
}

#[test]
#[ignore = "requires all P2bm Rust and read-only MCP responses"]
fn all_web_groups_match_the_native_replay_archive() {
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BM_DIR").unwrap());
    let mut hash = Sha256::new();
    let mut cases = vec![];
    for tag in ["clip", "plain", "first", "europe", "europe-1", "duration", "cio", "cio-2"] {
        for i in 0..if tag == "duration" { 2 } else { 6 } {
            let name = format!("{tag}-{i}.json");
            let bytes = std::fs::read(root.join(&name)).unwrap();
            hash.update(name.as_bytes());
            hash.update(Sha256::digest(&bytes));
            cases.push((tag, i, name, bytes));
        }
    }
    // Same name + binary SHA-256 ordering as the P2bn native replay.
    assert_eq!(format!("{:x}", hash.finalize()), "5c246570614b1c0e84e75b5ac678816218f7bb7ecad3aacbeb24ba6412ff4519");
    let mut totals = [0; 5];
    for (tag, i, name, bytes) in cases {
        let data: Value = serde_json::from_slice(&bytes).unwrap();
        let index = &data["intervalReport"]["gapGrouping"];
        let (mut view, mut req) = duration::setup(tag, &data);
        let t = 5_143_532_409_668u128;
        let (small, ns) = if tag == "duration" {
            (i == 1, if i == 0 { u128::MAX } else { 0 })
        } else {
            [(false, t), (true, t), (false, t + 1), (false, t - 1), (true, t - 1), (true, t + 1)][i]
        };
        req.params[if small { "keepGapsAtMostNs" } else { "keepGapsAtLeastNs" }] = json!(ns.to_string());
        match tag {
            "europe-1" => {
                req.params["lastIntervals"] = json!(2);
                req.params["minimumDurationNs"] = json!("1");
            }
            "cio-2" => {
                req.params["lastIntervals"] = json!(6);
                req.params["minimumDurationNs"] = json!("600000000000");
            }
            "duration" => {
                req.params["minimumDurationNs"] = json!("598721008301");
                req.params["maximumDurationNs"] = json!("598721008301");
            }
            _ => {}
        }
        view.publish(&req, data.clone(), None, true).unwrap();
        assert_eq!(view.bytes, bytes);
        assert_eq!(view.compute_params(&schema(), view.duration.indexed_fields()), Some(req.params.clone()));
        assert!(view.detail().contains("含后台分组索引"));
        let observed = inspect(&mut view, index);
        let full_tag = match tag {
            "duration" | "europe-1" => "europe",
            "cio-2" => "cio",
            _ => tag,
        };
        let full = std::fs::read(PathBuf::from(std::env::var_os("STKCRAFT_P2AY_DIR").unwrap()).join(format!("{full_tag}.json"))).unwrap();
        let base: Value = serde_json::from_slice(&full).unwrap();
        let mut parent = data.clone();
        for field in ["durationSelection", "ordinalSelection", "gapGrouping"] {
            parent["intervalReport"].as_object_mut().unwrap().remove(field);
        }
        assert!(parent == base);
        let (mut local, plain) = duration::setup(full_tag, &base);
        local.publish(&plain, base, Some(1), false).unwrap();
        let download = local.download_name();
        assert!(local.duration_action("duration"));
        for (field, key) in [("duration-min", "minimumDurationNs"), ("duration-max", "maximumDurationNs")] {
            if let Some(bound) = req.params.get(key) {
                let n = bound.as_str().unwrap().parse::<u128>().unwrap();
                assert!(local.duration.input(field, &format!("{}.{:09}", n / 1_000_000_000, n % 1_000_000_000)));
            }
        }
        if let Some(last) = req.params.get("lastIntervals") {
            assert!(local.duration_action("lastintervals"));
            assert!(local.duration.input("duration-count", &last.to_string()));
        }
        assert!(local.duration_action(if small { "keepsmall" } else { "keeplarge" }));
        assert!(local.duration.input("duration-gap", &format!("{}.{:09}", ns / 1_000_000_000, ns % 1_000_000_000)));
        assert!(local.duration_action("applyduration"));
        assert_eq!(local.compute_params(&schema(), local.duration.indexed_fields()), Some(req.params.clone()));
        assert_eq!(inspect(&mut local, index), observed);
        assert_eq!(local.bytes, full);
        assert_eq!(local.download_name(), download);
        assert!(local.detail().contains("无筛选索引"));
        assert_eq!(local.board(), view.board());
        assert!(view.duration_action("duration"));
        assert!(!view.duration.draft[3].is_empty());
        assert!(view.duration_action("applyduration"));
        assert_eq!(view.compute_params(&schema(), view.duration.indexed_fields()), Some(req.params.clone()));
        assert!(view.duration_action("clearduration"));
        assert_eq!(view.bytes, bytes);
        assert!(view.detail().contains("含后台分组索引"));
        assert!(!view.detail().contains("group-badge"));
        println!("GROUPS {name} lanes={} empty={} groups={} members={} pages={}", observed[0], observed[1], observed[2], observed[3], observed[4]);
        for (sum, count) in totals.iter_mut().zip(observed) {
            *sum += count;
        }
    }
    assert_eq!(totals, [334, 92, 621, 962, 394]);
    println!("TOTAL {totals:?}");
}

#[test]
#[ignore = "requires P2bm CIO grouped responses and IERS-derived window evidence"]
fn stale_group_or_rehashed_member_never_replaces_the_checked_job() {
    use std::sync::{Arc, Mutex};
    #[derive(Default)]
    struct Log(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Log {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let log = Arc::new(Log::default());
    let _guard = stkcraft_trace::install(log.clone());
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BM_DIR").unwrap());
    let bytes = std::fs::read(root.join("cio-2-0.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "48c11ffb7aa05d275635fcc9599aee6077fb09b8435f1b9eb197217f454529b2");
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    let (mut view, mut req) = duration::setup("cio", &data);
    req.params["keepGapsAtLeastNs"] = json!("5143532409668");
    req.params["minimumDurationNs"] = json!("600000000000");
    req.params["lastIntervals"] = json!(6);
    view.publish(&req, data.clone(), Some(1), false).unwrap();
    let m = view.model.as_mut().unwrap();
    let lane = m.tracks.len();
    assert!(m.groups(usize::MAX).is_none());
    assert!(m.select_group(lane, 1, 13));
    let old = m.cursor;
    assert!(!m.select_group(lane, 1, 8));
    assert!(!m.select_group(lane, 1, usize::MAX));
    assert!(!m.select_group(lane, usize::MAX, 0));
    assert_eq!(m.cursor, old);
    let rows = m.windows(lane).unwrap();
    let end = rows[1].end_minutes;
    let start = rows[2].start_minutes;
    m.seek(end.midpoint(start), 12);
    assert_eq!(m.cursor_row().unwrap().1, None);
    assert!(view.board().contains(r#"class="bridge" style="left:0.000000%;width:100.000000%""#));
    let m = view.model.as_mut().unwrap();
    m.jump(true);
    assert_eq!(m.cursor, start);
    m.seek(start, 0);
    let original = view.board();
    let name = view.download_name();
    assert!(original.contains("组内间隔"));
    for bad in ["+1", "-1", "0.0000000001", "340282366920938463463374607431.7682114559", "private-draft"] {
        assert!(view.duration_action("keepsmall"));
        assert!(view.duration.input("duration-gap", bad));
        assert!(!view.duration_action("applyduration"));
        let invalid = view.board();
        assert!(invalid.contains("间隔须为非负秒数") && !invalid.contains("private-draft"));
        assert!(view.duration_action("duration"));
        assert_eq!(view.board(), original);
    }
    for path in [
        "/sourceSetSha256",
        "/any/groups/1/gapsNs/0",
        "/any/groups/1/numbers/1",
        "/any/groups/1/bridgedNs",
        "/any/groups/1/startOffsetNs",
        "/any/selectedNs",
        "/sources/0/contextSha256",
        "/coincidence/contextSha256",
        "/durationSelectionSha256",
        "/ordinalSelectionSha256",
        "/evidence/rustSourceSha256",
        "/keepGapsAtLeastNs",
    ] {
        let mut bad = data.clone();
        let index = &mut bad["intervalReport"]["gapGrouping"];
        let v = index.pointer_mut(path).unwrap();
        *v = if path.ends_with("Sha256") {
            json!("0".repeat(64))
        } else if v.is_number() {
            json!(42)
        } else {
            json!("1")
        };
        index.as_object_mut().unwrap().remove("contextSha256");
        index.sort_all_objects();
        index["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(index).unwrap())));
        assert!(view.publish(&req, bad, None, true).is_err(), "{path}");
        assert_eq!(view.bytes, bytes);
        assert_eq!(view.board(), original);
    }
    for key in ["durationSelection", "ordinalSelection", "gapGrouping"] {
        let mut bad = data.clone();
        bad["intervalReport"].as_object_mut().unwrap().remove(key);
        assert!(view.publish(&req, bad, None, true).is_err());
    }
    for key in ["minimumDurationNs", "lastIntervals", "keepGapsAtLeastNs"] {
        let mut bad = req.clone();
        bad.params.as_object_mut().unwrap().remove(key);
        assert!(view.publish(&bad, data.clone(), None, true).is_err());
    }

    // Simulate only protocol state. Preserve the exact archived result bytes.
    assert!(view.start(false, false));
    let mut current = req.clone();
    current.request_id += 1;
    view.pending = Some(duration::pending(&current));
    assert!(view.detail().contains(r#"data-cmd="indexed" disabled"#));
    assert!(view.publish(&req, data.clone(), None, true).is_err());
    view.cancel = true;
    view.busy = false;
    assert!(view.duration_action("keepsmall"));
    assert!(view.duration_action("applyduration"));
    assert!(view.start(false, true) && !view.cancel);
    assert_eq!(view.pending.as_ref().unwrap().request().params, current.params);
    let mut changed = current.clone();
    changed.params.as_object_mut().unwrap().remove("keepGapsAtLeastNs");
    changed.params["keepGapsAtMostNs"] = json!("5143532409668");
    let other = std::fs::read(root.join("cio-2-1.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&other)), "5f857ea8e14f56715f308c0b32af73dff67ca21455719c5e4b11f1f06944c0d0");
    assert!(view.publish(&changed, serde_json::from_slice(&other).unwrap(), None, true).is_err());
    assert_eq!(view.download_name(), name);
    assert_eq!(view.bytes, bytes);
    view.publish(&current, data, None, true).unwrap();
    assert!(view.resynced);
    assert_eq!(view.duration.indexed_fields().unwrap()["keepGapsAtLeastNs"], "5143532409668");
    let records = log.0.lock().unwrap();
    for name in ["Timeline::groups", "Timeline::select_group", "View::publish", "View::duration_action"] {
        for error in [true, false] {
            assert!(records.iter().any(|r| r["function"] == format!("web::{name}") && r["error"] == error), "{name} {error}");
        }
    }
    assert!(records.iter().any(|r| r["function"] == "web::duration::Choice::gap_text" && r["output"]["seconds"] == "5143.532409668"));
    assert!(!records.iter().any(|r| r.to_string().contains("private-draft")));
}
