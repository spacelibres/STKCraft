#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::panel::{View, escape};
use crate::timeline::{Timeline, common};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_compute_api::Snapshot;

mod difference;
mod duration;
#[cfg(not(target_arch = "wasm32"))]
mod extrema;
mod grouping;
mod ordinal;
// The archived tests reopen OEM and IERS files with the native engine.
// Keep the browser's own tests buildable without that dependency.
#[cfg(not(target_arch = "wasm32"))]
mod chain;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod replay;
mod schedule;
mod workspace;

/// Jobs lock the pair toggle. All other controls, clips and labels must
/// still match the accepted board byte for byte while recovering.
#[cfg(not(target_arch = "wasm32"))]
fn locked_board(board: &str) -> String {
    let enabled = r#"aria-keyshortcuts="D" >"#;
    assert_eq!(board.matches(enabled).count(), 1);
    board.replace(enabled, r#"aria-keyshortcuts="D" disabled>"#).replace(r#"aria-keyshortcuts="T" >"#, r#"aria-keyshortcuts="T" disabled>"#)
}

#[test]
fn no_scenario_no_statistics_or_executable_markup() {
    let mut page = View::default();
    assert!(page.board().is_empty() && page.detail().is_empty());
    assert!(!page.cancel);
    assert!(!page.duration_action("duration"));
    assert!(!page.duration.input("duration-min", "1"));
    assert!(page.header().contains("未连接"));
    assert!(page.header().contains("<svg") && page.header().contains("aria-label=\"刷新会话\""));
    assert!(common(&Value::Null).is_none());
    assert_eq!(escape("<script>&'\""), "&lt;script&gt;&amp;&#39;&quot;");
    page.status = "<img src=x>".into();
    assert!(!page.header().contains("<img"));
    page.clear();
    assert!(page.bytes.is_empty() && page.model.is_none());
    assert!(!page.start(false, true));
    assert!(page.start(true, false));
    assert!(!page.start(true, false));
}

#[test]
fn europe_preview_exposes_both_matm_filters_before_calculation() {
    // Two saved TrackSpecs from P2at tracks.json. No computed result is loaded.
    let mut page = View {
        views: vec![json!({"tracks":[
            {"filters":{"los":true},"fromId":4,"swatch":2,"toId":1,"visible":true},
            {"filters":{"los":true,"minElevationDeg":5.0},"fromId":4,"swatch":3,"toId":1,"visible":true}
        ]})],
        names: [(4, "MATM".into()), (1, "ISS".into())].into(),
        ..View::default()
    };
    let html = page.board();
    assert_eq!(html.matches("MATM → ISS").count(), 2);
    assert_eq!(html.matches("tabindex=\"0\"").count(), 2);
    assert!(html.contains("地球视线无遮挡 · 最低仰角 5°"));
    assert!(!html.contains("data-series") && !html.contains("data-cmd=\"clip\""));
    page.views[0]["tracks"][1]["filters"] = Value::Null;
    let bad = page.board();
    assert!(!bad.contains("最低仰角") && bad.contains("筛选条件不可用"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires P2at ISS OEM, ILRS and IERS A timeline exports"]
fn pinned_reports_follow_source_identity_and_reject_altered_times() {
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2AT_DIR").unwrap());
    for (file, hash) in [
        ("tracks.json", "f1ce68a79e7212fbf5394ec1daa3f25f627a90cae41070bad1972784fb5c7f8f"),
        ("timeline.compute.json", "a51b51ee6f2d0066f1c68ac065c8547d118a480d52a5721f1cecd47064beeedf"),
    ] {
        let raw = std::fs::read(root.join(file)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&raw)), hash);
        let (data, _) = replay::solve(&raw);
        let r = &data["intervalReport"];
        let ctx = &data["tracks"][0]["stateContext"];
        let scene = json!({"epochTai":r["epochTai"],"startMinutes":r["startMinutes"],"stopMinutes":r["stopMinutes"],"eop":ctx["dailyEop"]});
        let snapshot = Snapshot {
            session_id: 1,
            revision: 0,
            scenario_revision: 0,
            has_scenario: true,
            kernel_set_sha256: ctx["loadedKernelSetSha256"].as_str().unwrap().to_owned(),
            eop_sha256: Some(ctx["eopSha256"].as_str().unwrap().to_owned()),
        };
        let parse = |v: &Value| Timeline::parse(v, &data["view"], &scene, &snapshot, Some(2));
        let model = parse(&data).expect("unchanged v2 response with sorted sources");
        let mut live = parse(&data).unwrap();
        let first = live.tracks.len();
        assert_eq!(live.derived.len(), 4);
        assert!(live.move_selected(live.selected > 0));
        live.solo = Some(0);
        live.visible.fill(false);
        for (offset, key) in ["any", "all", "coincidence", "gaps"].into_iter().enumerate() {
            let index = first + offset;
            let report = &r[key];
            let lane = &live.derived[offset];
            assert_eq!(lane.total_ns.to_string(), report["totalNs"]);
            assert_eq!(lane.windows.len(), report["count"].as_u64().unwrap() as usize);
            for (w, record) in lane.windows.iter().zip(report["windows"].as_array().unwrap()) {
                assert_eq!(w.start_minutes, record["startMinutes"]);
                assert_eq!(w.end_minutes, record["endMinutes"]);
                assert_eq!(w.duration_ns.to_string(), record["durationNs"]);
            }
            assert!(live.select(index, None));
            assert!(!live.move_selected(true));
            assert!(!live.select(index, Some(usize::MAX)));
            assert!(!live.select(usize::MAX, None));
            assert_eq!(live.selected, index);
            let before = live.cursor;
            if live.windows(index).unwrap().is_empty() {
                live.jump(true);
                assert_eq!((live.cursor, live.selected), (before, index));
                assert_eq!(live.cursor_row(), Some((0, None)));
            } else {
                let n = live.windows(index).unwrap().len() - 1;
                assert!(live.select(index, Some(n)));
                assert_eq!(live.cursor_row(), Some((n / 6, Some(n))));
                if n > 0 {
                    let last = live.cursor;
                    live.jump(false);
                    assert_eq!(live.cursor, live.windows(index).unwrap()[n - 1].start_minutes);
                    let gap = (live.windows(index).unwrap()[n - 1].end_minutes + last) / 2.;
                    live.seek(gap, 0);
                    assert_eq!(live.cursor_row(), Some((n / 6, None)));
                    live.jump(true);
                    assert_eq!((live.cursor, live.selected), (last, index));
                }
            }
        }
        live.selected = usize::MAX;
        assert!(live.cursor_row().is_none());
        assert!(live.windows(live.selected).is_none());
        assert!(live.select(first + 2, None));
        let mut replay = View { model: Some(live), data: data.clone(), bytes: serde_json::to_vec(&data).unwrap(), page: 1, ..View::default() };
        let detail = replay.detail();
        assert!(detail.contains("同时 ≥ 2/3") && detail.contains("含隐藏轨"));
        assert_eq!(detail.contains("此时段内无匹配区间"), file != "tracks.json");
        assert_eq!(detail.contains("定位第 7 段"), file == "tracks.json");
        assert_eq!(replay.bytes, serde_json::to_vec(&data).unwrap());
        replay.clear();
        assert!(replay.model.is_none() && replay.bytes.is_empty());
        if file == "tracks.json" {
            assert_eq!(model.visible, [true, false, true, true]);
            assert_eq!(model.tracks[2].from, model.tracks[3].from);
            let page = View { model: parse(&data), data: data.clone(), minimum: 2, views: vec![data["view"].clone()], ..View::default() };
            let board = page.board();
            assert!(board.contains("最低仰角 5°"), "MATM second mask is missing");
            for (key, count) in [("any", 7), ("all", 6), ("coincidence", 7), ("gaps", 8)] {
                let marker = format!("data-series=\"{key}\"");
                let lane = board.split_once(&marker).expect("missing derived row").1.split_once("</div></div>").unwrap().0;
                assert_eq!(lane.matches("class=\"clip\"").count(), count, "{key}");
            }
            let mut selected = parse(&data).unwrap();
            assert!(selected.select(0, Some(0)));
            let mut inspected = View { model: Some(selected), data: data.clone(), ..View::default() };
            let detail = inspected.detail();
            assert!(
                detail.contains("457764 ns") && detail.contains("475871887207") && detail.contains("475873718261"),
                "missing first GRZL event bounds"
            );
            assert!(detail.contains(data["tracks"][0]["stateContext"]["access"]["contextSha256"].as_str().unwrap()));
            let m = inspected.model.as_mut().unwrap();
            assert!(m.select(first, Some(0)));
            assert!(!inspected.detail().contains("457764 ns"));
            let mut swapped = data.clone();
            swapped["tracks"].as_array_mut().unwrap().swap(2, 3);
            assert!(parse(&swapped).is_none(), "same site but different filters");
            // Both lists come from the pinned Europe response. Replacing the
            // distinct-object result with the full intersection preserves its
            // query hash and passes a total-only range check.
            let mut wrong = data.clone();
            for key in ["windows", "count", "totalNs", "totalSeconds", "longestNumber"] {
                wrong["intervalReport"]["coincidence"][key] = r["all"][key].clone();
            }
            assert!(parse(&wrong).is_none(), "accepted the intersection as the two-object result");
            // A new proof digest can change the ordering of the two MATM
            // sources. Exercise both orders, including the non-positional one.
            assert_ne!(r["sources"][2]["contextSha256"], r["sources"][3]["contextSha256"]);
            let mut swapped = data.clone();
            swapped["intervalReport"]["sources"].as_array_mut().unwrap().swap(2, 3);
            assert!(parse(&swapped).is_some());
            for i in [2, 3] {
                swapped["intervalReport"]["sources"][i]["totalNs"] = r["sources"][i]["totalNs"].clone();
            }
            assert!(parse(&swapped).is_none(), "accepted a total belonging to the other MATM filter");
        }
        let mut reordered = data.clone();
        reordered["intervalReport"]["sources"].as_array_mut().unwrap().reverse();
        assert!(parse(&reordered).is_some());
        for (path, bad) in [
            ("/intervalReport/algorithm", json!("interval-set-v1")),
            ("/intervalReport/any/totalSeconds", json!(0.)),
            ("/intervalReport/any/totalNs", json!("1")),
            ("/intervalReport/any/windows/0/durationNs", json!("1")),
            ("/intervalReport/any/windows/0/startOffsetNs", json!("0")),
            ("/intervalReport/any/windows/0/durationSeconds", json!(0.)),
            ("/intervalReport/any/longestNumber", Value::Null),
            ("/intervalReport/spanNs", json!("86400000000001")),
            ("/intervalReport/gaps/totalNs", Value::Null),
            ("/intervalReport/coincidence/memberIds/0", json!(0)),
            ("/intervalReport/coincidence/algorithm", json!("distinct-counterparts-v1")),
            ("/intervalReport/coincidence/contextSha256", r["sourceSetSha256"].clone()),
            ("/intervalReport/timing/formula/inputsSha256", r["sourceSetSha256"].clone()),
            ("/intervalReport/sources/1", r["sources"][0].clone()),
            ("/intervalReport/sources/0/totalNs", json!("0")),
            ("/intervalReport/sourceSetSha256", r["coincidence"]["contextSha256"].clone()),
            ("/tracks/0/windows/0/startMinutes", json!(0.)),
            ("/tracks/0/stateContext/access/events/0/duration/estimateNs", json!("0")),
            ("/tracks/0/stateContext/access/events/0/start/tai/widthNs", json!("1")),
        ] {
            let mut changed = data.clone();
            *changed.pointer_mut(path).unwrap() = bad;
            assert!(parse(&changed).is_none(), "accepted altered {path}");
        }
        let mut other = scene.clone();
        other["epochTai"]["seconds"] = json!(0);
        let mut changed = data.clone();
        changed["intervalReport"]["epochTai"] = other["epochTai"].clone();
        assert!(Timeline::parse(&changed, &data["view"], &other, &snapshot, Some(2)).is_none());
        let mut empty = snapshot.clone();
        empty.has_scenario = false;
        assert!(Timeline::parse(&data, &data["view"], &scene, &empty, Some(2)).is_none());
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the P2aw 818..819 minute and first-hour ISS captures"]
fn partial_clip_full_clip_and_empty_sources_follow_the_selected_window() {
    use stkcraft_compute_api::timeline::{access_digest, evidence::checked_access_events};
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2AW_DIR").unwrap());
    for (file, digest) in [
        ("clip.json", "794b41af9924aee1b6b939274d4a30a446426915c460f5f94dd40cd56b235f96"),
        ("first.json", "62a7d2e6d5846edf7c5a987a85c9ec5ee3b5b4349cafbbbdc659665d0fd1806e"),
    ] {
        let raw = std::fs::read(root.join(file)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&raw)), digest);
        let (data, _) = replay::solve(&raw);
        let r = &data["intervalReport"];
        let ctx = &data["tracks"][0]["stateContext"];
        let scene = json!({"epochTai":r["epochTai"],"startMinutes":r["startMinutes"],"stopMinutes":r["stopMinutes"],"eop":ctx["dailyEop"]});
        let snapshot = Snapshot {
            session_id: 1,
            revision: 0,
            scenario_revision: 0,
            has_scenario: true,
            kernel_set_sha256: ctx["loadedKernelSetSha256"].as_str().unwrap().to_owned(),
            eop_sha256: Some(ctx["eopSha256"].as_str().unwrap().to_owned()),
        };
        let m = Timeline::parse(&data, &data["view"], &scene, &snapshot, Some(2)).unwrap();
        let epoch = m.epoch;
        let domain = (m.start, m.stop);
        let mut page = View { model: Some(m), data: data.clone(), ..View::default() };
        if file == "first.json" {
            assert!(page.model.as_ref().unwrap().tracks.iter().all(|t| t.events.is_empty()));
            assert!(!page.detail().contains("class=\"event\""));
            assert!(page.model.as_mut().unwrap().select(7, Some(0)));
            let gap = page.detail();
            assert!(gap.contains("开始 · 分析起点") && gap.contains("结束 · 分析终点") && gap.contains("3600000000000 ns"));
            assert!(!gap.contains("搜索半径") && !gap.contains("→ ISS"));
            continue;
        }
        let both = page.detail();
        assert!(both.contains("开始 · 裁剪") && both.contains("结束 · 裁剪") && !both.contains("搜索半径"));
        assert!(page.model.as_mut().unwrap().select(1, Some(0)));
        let one = page.detail();
        assert!(one.contains("开始 · 交越") && one.contains("结束 · 裁剪") && one.contains("41257324219") && one.contains("41258239746"));
        assert!(one.contains("起端仰角遮罩") && one.contains("搜索半径 457764 ns") && !one.contains("搜索半径 0 ns"));
        assert!(page.model.as_mut().unwrap().select(2, Some(0)));
        assert!(!page.detail().contains("搜索半径 457764 ns"));
        let other = data["tracks"][3]["stateContext"]["access"]["contextSha256"].as_str().unwrap();
        assert!(checked_access_events(&data["tracks"][2]["stateContext"], epoch, domain, other).is_none());
        let mut bad = ctx.clone();
        bad["access"]["events"][0]["start"]["tai"]["radiusNs"] = json!("0");
        let changed = access_digest(&bad).unwrap();
        bad["access"]["contextSha256"] = json!(changed);
        assert!(checked_access_events(&bad, epoch, domain, &changed).is_none());
        let model = page.model.as_mut().unwrap();
        model.solo = Some(2);
        assert!(model.move_selected(true));
        assert!(model.select(6, Some(0)));
        let detail = page.detail();
        for s in
            ["窗口来源 #1", "3 轨 · 2 对象", "4 轨 · 3 对象", "段内变化 1/1", "49098742218018 ns", "02 ZIML", "03 MATM", "04 MATM", "最低仰角 5°"]
        {
            assert!(detail.contains(s), "{s}");
        }
        assert!(!detail.contains("搜索半径"));
        page.model.as_mut().unwrap().seek(819., 0);
        assert!(!page.detail().contains("窗口来源 #1"));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires P2ay Rust and read-only MCP exports with includeTransitions"]
fn transitions_match_each_adjacent_span_and_reject_unbound_changes() {
    use std::collections::{BTreeMap, BTreeSet};
    for (tag, n) in [("clip", 3), ("first", 2), ("europe", 54), ("cio", 38), ("plain", 3)] {
        let (data, raw) = replay::base(tag);
        let digest = format!("{:x}", Sha256::digest(&raw));
        let r = &data["intervalReport"];
        let (mut page, mut request) = duration::setup(tag, &data);
        let minimum = (tag != "plain").then_some(2);
        let ctx = &data["tracks"][0]["stateContext"];
        let scene = page.scene.clone();
        let snapshot = request.expected.clone();
        let parse = |v: &Value| Timeline::parse(v, &data["view"], &scene, &snapshot, minimum);
        let model = parse(&data).unwrap();
        let wire = &r["transitions"];
        assert_eq!(model.transitions.as_json(), *wire);
        duration::verify(tag, &mut page, &request, &data, &raw);
        for key in ["ordinalSelection", "gapGrouping", "fixedTimeOffset"] {
            let mut unsolicited = data.clone();
            unsolicited["intervalReport"][key] = json!({});
            assert!(page.publish(&request, unsolicited, None, false).is_err());
        }
        for key in ["keepGapsAtLeastNs", "keepGapsAtMostNs", "offsetSource", "timeOffsetNs"] {
            let mut unsupported = request.clone();
            unsupported.params[key] = json!("0");
            assert!(page.publish(&unsupported, data.clone(), None, false).is_err());
        }
        let mut unsupported = request.clone();
        unsupported.params["firstIntervals"] = json!(1);
        assert!(page.publish(&unsupported, data.clone(), None, false).is_err());
        let mut filtered_request = request.clone();
        filtered_request.params["maximumDurationNs"] = json!("0");
        let mut filtered = data.clone();
        let zero = stkcraft_compute_api::timeline::durations::DurationFilter::new(None, Some(0)).unwrap();
        filtered["intervalReport"]["durationSelection"] = stkcraft_compute_api::timeline::durations::selected_durations(&raw, &digest, zero).unwrap();
        assert!(page.publish(&request, filtered.clone(), None, true).is_err());
        assert!(page.publish(&filtered_request, data.clone(), None, true).is_err());
        page.publish(&filtered_request, filtered.clone(), Some(1), false).unwrap();
        assert!(!page.board().contains("class=\"clip\""), "a zero maximum must hide every positive interval");
        let before = page.digest.clone();
        filtered["intervalReport"]["durationSelection"]["any"]["numbers"] = json!([1]);
        assert!(page.publish(&filtered_request, filtered, None, true).is_err());
        assert_eq!(page.digest, before);
        page.publish(&request, data.clone(), Some(1), false).unwrap();
        let board = page.board();
        assert!(page.start(false, false));
        assert!(!page.start(false, false));
        assert!(page.model.is_some() && page.bytes == raw && page.digest == digest, "recompute dropped the checked {tag} result");
        let mut wrong = request.clone();
        wrong.params["anchorId"] = data["view"]["tracks"][0]["fromId"].clone();
        assert!(page.publish(&wrong, data.clone(), None, true).is_err());
        let mut missing = data.clone();
        missing["intervalReport"].as_object_mut().unwrap().remove("transitions");
        assert!(page.publish(&request, missing.clone(), None, true).is_err());
        assert!(
            page.bytes == raw
                && page.digest == digest
                && page.board() == locked_board(&board)
                && page.streamed
                && !page.resynced
                && page.sequence == 1
        );
        request.params.as_object_mut().unwrap().remove("includeTransitions");
        page.publish(&request, missing, None, true).unwrap();
        assert!(!page.streamed && page.resynced && page.sequence == 0 && page.digest != digest);
        let points = wire["changes"].as_array().unwrap();
        assert_eq!(points.len(), n);
        // Direct containment on both sides of each TAI tick. No sweep,
        // mutable active set, display coordinates or threshold result used.
        let ns = |v: &Value| i128::from(v["seconds"].as_i64().unwrap()) * 1_000_000_000 + i128::from(v["nanoseconds"].as_u64().unwrap());
        let origin = ns(&r["epochTai"]);
        let start = ns(&ctx["startTai"]) - origin;
        let stop = ns(&ctx["stopTai"]) - origin;
        let mut by_time = BTreeMap::from([(start, BTreeSet::new()), (stop, BTreeSet::new())]);
        let mut spans = Vec::new();
        for t in data["tracks"].as_array().unwrap() {
            let ctx = &t["stateContext"];
            let id = ctx["sources"][0]["objectId"].as_u64().unwrap();
            let hash = &ctx["access"]["contextSha256"];
            let source =
                wire["sources"].as_array().unwrap().iter().position(|s| s["contextSha256"] == *hash && s["fromId"] == id && s["toId"] == 1).unwrap()
                    + 1;
            for (i, w) in ctx["access"]["events"].as_array().unwrap().iter().enumerate() {
                let [a, b] = ["start", "stop"].map(|side| {
                    let tick = ns(&w[side]["tai"]["estimate"]) - origin;
                    by_time.entry(tick).or_default().insert((source, i + 1, side, w[side]["tai"]["radiusNs"].is_null()));
                    tick
                });
                spans.push((a, b, id));
            }
        }
        assert_eq!(points.len(), by_time.len());
        for (p, (&tick, expected)) in points.iter().zip(&by_time) {
            assert_eq!(p["offsetNs"], tick.to_string());
            let edges = p["edges"].as_array().unwrap();
            assert_eq!(edges.len(), expected.len());
            for edge in edges {
                assert!(expected.contains(&(
                    edge["source"].as_u64().unwrap() as usize,
                    edge["window"].as_u64().unwrap() as usize,
                    edge["side"].as_str().unwrap(),
                    edge["clipped"].as_bool().unwrap()
                )));
            }
            for side in ["before", "after"] {
                let left = side == "before";
                if (left && tick == start) || (!left && tick == stop) {
                    assert!(p[side].is_null());
                    continue;
                }
                let active: Vec<_> = spans.iter().filter(|&&(a, b, _)| if left { a < tick && tick <= b } else { a <= tick && tick < b }).collect();
                let ids: BTreeSet<_> = active.iter().map(|w| w.2).collect();
                assert_eq!(p[side]["trackCount"], active.len());
                assert_eq!(p[side]["memberIds"], json!(minimum.map(|_| ids)));
            }
        }
        for key in ["offsetNs", "opens", "closes", "edges", "after"] {
            let mut changed = data.clone();
            changed["intervalReport"]["transitions"]["changes"][0][key] = Value::Null;
            assert!(parse(&changed).is_none(), "{tag} {key}");
        }
    }
}

#[test]
#[ignore = "requires the archived real ISS / ILRS / IERS 24 h timeline.compute response"]
fn old_archive_requires_recomputation() {
    let raw = std::fs::read(std::env::var_os("STKCRAFT_ISS_TIMELINE").unwrap()).unwrap();
    let digest = format!("{:x}", Sha256::digest(&raw));
    assert_eq!(digest, "0c851a21010457c92f07be6aa830c6898bcbef8157448ab4469b7cfbfee5b820");
    let data: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(data["intervalReport"]["algorithm"], "interval-set-v1");
    let report = &data["intervalReport"];
    let ctx = &data["tracks"][0]["stateContext"];
    let scene =
        json!({"epochTai":report["epochTai"],"startMinutes":report["startMinutes"],"stopMinutes":report["stopMinutes"],"eop":ctx["dailyEop"]});
    let snapshot = Snapshot {
        session_id: 1,
        revision: 0,
        scenario_revision: 0,
        has_scenario: true,
        kernel_set_sha256: ctx["loadedKernelSetSha256"].as_str().unwrap().to_owned(),
        eop_sha256: Some(ctx["eopSha256"].as_str().unwrap().to_owned()),
    };
    assert!(Timeline::parse(&data, &data["view"], &scene, &snapshot, Some(2)).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires P2at real ISS / ILRS / IERS 24 h timeline.compute response"]
fn archived_timeline_roundtrip_and_corruption_guards() {
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2AT_DIR").unwrap());
    let raw = std::fs::read(root.join("timeline.compute.json")).unwrap();
    let digest = format!("{:x}", Sha256::digest(&raw));
    assert_eq!(digest, "a51b51ee6f2d0066f1c68ac065c8547d118a480d52a5721f1cecd47064beeedf");
    let (data, raw) = replay::solve(&raw);
    let digest = format!("{:x}", Sha256::digest(&raw));
    assert_eq!(serde_json::to_vec(&data).unwrap(), raw);
    let saved = &data["view"];
    let r = &data["intervalReport"];
    let ctx = &data["tracks"][0]["stateContext"];
    let scene = json!({"epochTai":r["epochTai"],"startMinutes":r["startMinutes"],"stopMinutes":r["stopMinutes"],"eop":ctx["dailyEop"]});
    // Reconstruct only the input identities checked by the display adapter.
    let snapshot = Snapshot {
        session_id: 1,
        revision: 0,
        scenario_revision: 0,
        has_scenario: true,
        kernel_set_sha256: ctx["loadedKernelSetSha256"].as_str().unwrap().to_owned(),
        eop_sha256: Some(ctx["eopSha256"].as_str().unwrap().to_owned()),
    };
    let parse = |v: &Value| Timeline::parse(v, saved, &scene, &snapshot, Some(2));
    let mut model = parse(&data).expect("verified report");
    assert_eq!(common(saved), Some((1, 3)));
    assert_eq!(model.span(), 1440.0);
    assert_eq!(model.colors.len(), 3);
    assert_eq!(model.tracks.iter().map(|t| t.count).sum::<usize>(), 18);
    assert!(!model.compact);
    assert_eq!(model.order, [0, 1, 2]);
    assert!(!model.move_selected(false));
    assert!(model.move_selected(true));
    assert_eq!(model.order, [0, 2, 1]);
    assert_eq!(model.tracks[model.selected].from, "GODL");
    assert!(model.move_selected(false));
    model.solo = Some(0);
    assert!(!model.shown(2));
    model.jump(true);
    assert_eq!(model.cursor, model.tracks[0].windows[0].start_minutes);
    model.seek(model.stop, 12);
    assert_eq!(model.left + model.span(), model.stop);
    model.seek(f64::NAN, 0);
    assert_eq!(model.cursor, model.stop);
    model.jump(false);
    assert_eq!(model.cursor, model.tracks[0].windows[5].start_minutes);
    for path in [
        "/tracks/0/windows/0/startMinutes",
        "/tracks/0/count",
        "/tracks/0/stateContext/eopSha256",
        "/tracks/0/stateContext/dailyEop/sha256",
        "/intervalReport/sources/1/contextSha256",
        "/intervalReport/coincidence/anchorId",
        "/intervalReport/coincidence/count",
        "/intervalReport/timeScale",
        "/intervalReport/any/totalSeconds",
        "/intervalReport/stepSeconds",
        "/tracks/0/stateContext/sources/0/objectId",
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(path).unwrap() = Value::Null;
        assert!(parse(&bad).is_none(), "accepted malformed {path}");
    }
    assert!(Timeline::parse(&data, saved, &scene, &snapshot, None).is_none());
    let mut page =
        View { model: Some(model), minimum: 2, views: vec![saved.clone()], snapshot: Some(snapshot), data, scene, digest, ..View::default() };
    assert!(page.header().contains("ISS · ILRS"));
    let html = format!("{}{}{}", page.header(), page.board(), page.detail());
    let mut controls = 0;
    for tag in html.split("<button ").skip(1) {
        let (head, body) = tag.split_once('>').unwrap();
        if !head.contains("data-cmd=") || head.contains("class=\"track\"") || head.contains("class=\"clip\"") {
            continue;
        }
        assert!(body.split_once("</button>").unwrap().0.contains("<svg"), "{head}");
        assert!(head.contains("title=") && head.contains("aria-label="), "{head}");
        controls += 1;
    }
    assert_eq!(controls, 3 + 11 + 6 + 3);
    assert!(page.board().contains("aria-label=\"播放预览\""));
    page.playing = true;
    assert!(page.board().contains("aria-label=\"暂停预览\""));
    page.playing = false;
    assert!(page.board().contains("同时可见　0 段"));
    assert!(page.board().contains("data-series=\"coincidence\""), "empty coincidence must remain selectable");
    assert!(page.detail().contains("含预测值"));
    assert!(page.detail().contains("HTTPS 轮询"));
    page.resynced = true;
    assert!(page.detail().contains("HTTPS 重同步"));
    page.streamed = true;
    page.sequence = 1;
    assert!(page.detail().contains("WSS · 序号 1"));
    page.clear();
    assert!(page.detail().is_empty());
}
