use super::*;
#[cfg(not(target_arch = "wasm32"))]
use stkcraft_compute_api::Request;
use stkcraft_compute_api::timeline::durations::{DurationFilter, parse_duration_seconds};

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn setup(tag: &str, data: &Value) -> (View, Request) {
    let r = &data["intervalReport"];
    let ctx = &data["tracks"][0]["stateContext"];
    let scene = json!({"epochTai":r["epochTai"],"startMinutes":r["startMinutes"],"stopMinutes":r["stopMinutes"],"eop":ctx["dailyEop"]});
    let snapshot = Snapshot {
        session_id: 1,
        revision: 0,
        scenario_revision: 0,
        has_scenario: true,
        kernel_set_sha256: ctx["loadedKernelSetSha256"].as_str().unwrap().into(),
        eop_sha256: Some(ctx["eopSha256"].as_str().unwrap().into()),
    };
    let minimum = (tag != "plain").then_some(2);
    let page =
        View { scene, views: vec![data["view"].clone()], snapshot: Some(snapshot.clone()), minimum: minimum.unwrap_or_default(), ..View::default() };
    let mut request = stkcraft_compute_api::Request {
        protocol_version: stkcraft_compute_api::PROTOCOL_VERSION,
        request_id: 1,
        expected: snapshot,
        method: "timeline.compute".into(),
        params: json!({"name":data["view"]["name"],"includeTransitions":true}),
    };
    if let Some(k) = minimum {
        request.params["anchorId"] = json!(common(&data["view"]).unwrap().0);
        request.params["minimumObjects"] = json!(k);
    }

    (page, request)
}

#[test]
fn seconds_round_trip_extremes_and_reject_untrusted_drafts() {
    for n in [0, 1, 10, 1_000_000_000, 41_257_781_982, u128::MAX] {
        let [lo, hi] = DurationFilter::new(Some(n), None).unwrap().seconds_text();
        assert_eq!(parse_duration_seconds(&lo), Ok(Some(n)));
        assert_eq!(parse_duration_seconds(&hi), Ok(None));
    }
    let mut v = View::default();
    v.duration.open = true;
    assert!(!v.duration.input("position", "0"));
    assert!(v.duration.input("duration-min", &"0".repeat(1024)));
    assert_eq!(v.duration.draft[0].len(), 41);
    assert!(parse_duration_seconds(&v.duration.draft[0]).is_err());
}

#[cfg(not(target_arch = "wasm32"))]
fn widths(data: &Value) -> Vec<Vec<u128>> {
    // Source estimates are absolute split TAI timestamps. Recompute widths
    // directly, without the display's minutes or the reported duration.
    let tick = |t: &Value| i128::from(t["seconds"].as_i64().unwrap()) * 1_000_000_000 + i128::from(t["nanoseconds"].as_u64().unwrap());
    let mut rows = Vec::new();
    for t in data["tracks"].as_array().unwrap() {
        rows.push(
            t["stateContext"]["access"]["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| u128::try_from(tick(&w["stop"]["tai"]["estimate"]) - tick(&w["start"]["tai"]["estimate"])).unwrap())
                .collect(),
        );
    }
    for name in ["any", "all", "coincidence", "gaps"] {
        if let Some(lane) = data["intervalReport"].get(name) {
            rows.push(
                lane["windows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|w| {
                        let offset = |k: &str| w[k].as_str().unwrap().parse::<i128>().unwrap();
                        u128::try_from(offset("endOffsetNs") - offset("startOffsetNs")).unwrap()
                    })
                    .collect(),
            );
        }
    }
    rows
}

#[cfg(not(target_arch = "wasm32"))]
fn apply(v: &mut View, lo: Option<u128>, hi: Option<u128>) {
    let text = |n: Option<u128>| n.map(|n| format!("{}.{:09}", n / 1_000_000_000, n % 1_000_000_000)).unwrap_or_default();
    assert!(v.duration_action("duration"));
    assert!(v.duration.input("duration-min", &text(lo)));
    assert!(v.duration.input("duration-max", &text(hi)));
    assert!(v.duration_action("applyduration"));
    assert!(!v.duration.open);
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn verify(tag: &str, v: &mut View, request: &Request, data: &Value, raw: &[u8]) {
    v.publish(request, data.clone(), Some(1), false).unwrap();
    let rows = widths(data);
    let unique = rows.iter().flatten().copied().collect::<std::collections::BTreeSet<_>>();
    let digest = v.digest.clone();
    let mut inspected = 0;
    for &n in &unique {
        for (lo, hi) in [(Some(n), Some(n)), (Some(n), None), (None, Some(n)), (Some(n + 1), None), (None, Some(n - 1))] {
            apply(v, lo, hi);
            let m = v.model.as_mut().unwrap();
            for (id, widths) in rows.iter().enumerate() {
                let (windows, count, total) = m.series(id).unwrap();
                let expected =
                    widths.iter().copied().enumerate().filter(|(_, w)| lo.is_none_or(|n| *w >= n) && hi.is_none_or(|n| *w <= n)).collect::<Vec<_>>();
                assert_eq!(count, widths.len());
                assert_eq!(total, expected.iter().map(|p| p.1).sum::<u128>());
                assert_eq!(windows.iter().map(|w| (w.index, w.duration_ns)).collect::<Vec<_>>(), expected);
                inspected += 1;
            }
        }
    }
    eprintln!("WEB {tag} lanes={} widths={} bounds={} comparisons={inspected}", rows.len(), unique.len(), unique.len() * 5);

    // Check all pages, original ordinals and the bound source evidence.
    let probe = rows[v.model.as_ref().unwrap().tracks.len()].first().or_else(|| rows.last()?.first()).copied().unwrap();
    apply(v, Some(probe), None);
    let mut hits = 0;
    let mut pages = 0;
    for id in 0..rows.len() {
        let m = v.model.as_mut().unwrap();
        assert!(m.select(id, None));
        let indices = m.windows(id).unwrap().iter().map(|w| w.index).collect::<Vec<_>>();
        hits += indices.len();
        pages += indices.len().div_ceil(6).max(1);
        if indices.is_empty() {
            let why = if m.series(id).unwrap().1 == 0 { "此时段内无匹配区间" } else { "无符合时长的区间" };
            assert!(v.detail().contains(why));
        }
        for (rank, index) in indices.into_iter().enumerate() {
            let m = v.model.as_mut().unwrap();
            assert!(m.select(id, Some(index)));
            assert_eq!(m.cursor_row(), Some((rank / 6, Some(index))));
            if id < m.tracks.len() {
                assert_eq!(m.interior(Some(index)), None);
            } else {
                let w = &m.windows(id).unwrap()[rank];
                let edges = m.transitions.window(w.start_minutes, w.end_minutes).unwrap();
                let changes = edges.iter().skip(1).take(edges.len() - 2).map(|p| p.minutes).collect::<Vec<_>>();
                for (n, t) in changes.into_iter().enumerate() {
                    m.seek(t, m.zoom);
                    assert_eq!(m.interior(Some(index)), Some(n + 1));
                }
            }
            v.page = rank / 6;
            let label = if id < m.tracks.len() { format!("第 {} 段</span>", index + 1) } else { format!("窗口来源 #{}</span>", index + 1) };
            let html = v.detail();
            assert!(html.contains(&label), "{tag} row {id}, {label}");
            assert!(html.contains(&format!(r#"<tr class="current" data-cmd="clip" data-track="{id}" data-index="{index}""#)));
        }
    }
    eprintln!("PAGES {tag} original={} hits={hits} pages={pages}", rows.iter().map(Vec::len).sum::<usize>());
    if tag == "cio" {
        apply(v, Some(600_000_000_000), Some(3_600_000_000_000));
        let m = v.model.as_mut().unwrap();
        let id = rows.len() - 1;
        assert!(m.select(id, Some(9)));
        assert_eq!(m.cursor_row(), Some((0, Some(9))));
        assert!(!m.select(id, Some(0)));
        m.jump(false);
        assert_eq!(m.cursor_row(), Some((0, Some(5))));
        m.jump(true);
        assert_eq!(m.cursor_row(), Some((0, Some(9))));
        assert_eq!(m.windows(id).unwrap().len(), 12);
        let lane = (0..m.tracks.len()).find(|&i| !m.windows(i).unwrap().is_empty()).unwrap();
        assert!(m.select(lane, None));
        m.solo = Some(lane);
        let at = m.windows(lane).unwrap()[0].start_minutes;
        m.seek(m.start, 0);
        m.jump(true);
        assert_eq!(m.cursor, at);
    }
    if tag == "clip" {
        apply(v, Some(41_257_781_982), Some(41_257_781_982));
        let m = v.model.as_mut().unwrap();
        let hidden = m.tracks.iter().position(|t| t.from == "ZIML").unwrap();
        assert!(!m.shown(hidden));
        assert!(m.select(hidden, None) && m.move_selected(true));
        assert_eq!(m.windows(m.tracks.len() + 1).unwrap().len(), 1);
        assert!(m.windows(m.tracks.len()).unwrap().is_empty());
        assert!(m.windows(rows.len() - 1).unwrap().is_empty());
        assert_eq!(v.board().matches(r#"class="clip""#).count(), 1);
    }
    assert_eq!(v.model.as_ref().unwrap().transitions.as_json(), data["intervalReport"]["transitions"]);
    assert_eq!(v.bytes, raw);
    assert_eq!(v.digest, digest);
    assert!(v.duration_action("clearduration"));
    assert_eq!(v.model.as_ref().unwrap().windows(rows.len() - 1).unwrap().len(), rows.last().unwrap().len());
    v.clear();
    assert!(v.board().contains("尚无计算结果") && !v.duration.open);
}

// The handshake exercises protocol state only. Scientific values come
// from the independently pinned replies below.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn pending(request: &Request) -> stkcraft_compute_api::remote::Recovery {
    use stkcraft_compute_api::*;
    let hello = Handshake {
        capabilities: Capabilities {
            protocol_version: PROTOCOL_VERSION,
            backend_id: "offline".into(),
            software_version: env!("CARGO_PKG_VERSION").into(),
            read_only: true,
            max_in_flight: 1,
            max_request_bytes: MAX_REQUEST_BYTES,
            max_depth: MAX_DEPTH,
            max_nodes: MAX_NODES,
            persistent_tasks: false,
            commands: vec![Command { id: request.method.clone(), effect: "read".into(), task: true, input_schema: Value::Null }],
        },
        snapshot: request.expected.clone(),
        last_request_id: 0,
        retained_task: None,
        task_retention: TaskRetention::UntilNextAcceptedTaskOrExit,
        max_response_bytes: MAX_RESPONSE_BYTES,
        max_request_id: MAX_REMOTE_ID,
    };
    remote::Recovery::new(&hello, request.clone()).unwrap()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires five original P2bf Rust and MCP duration exports"]
fn selected_download_and_stale_reply_guards() {
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2BF_DIR").unwrap());
    for (tag, pin, width) in [
        ("clip", "aea37575654f71c4a58d6184c3f706db34ef0506859f307c33c03d017d513a61", 41257781982u128),
        ("plain", "c60cc1b4555ae8bfde0c6a209635e20f369a871197c8acc81edd4971092f5e35", 41257781982u128),
        ("first", "e946f62d9107e8f92ea910b90ec2521a67bf78f10e5e2b29ae251f359b935aad", 3600000000000u128),
        ("europe", "7e34349370d84308bd3d1be2685d5412380e3df67bb304e060cbc3ed3e842a4d", 598721008301u128),
        ("cio", "c3fb7cc38e6f719b2cdf0b8f42c6496ee98b404b4040b33e4cd41d492c4b595a", 547806396485u128),
    ] {
        let bytes = std::fs::read(root.join(format!("selected-{tag}.json"))).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), pin);
        let (data, bytes) = replay::solve(&bytes);
        let (mut v, mut request) = setup(tag, &data);
        for key in ["minimumDurationNs", "maximumDurationNs"] {
            request.params[key] = json!(width.to_string());
        }
        v.publish(&request, data.clone(), Some(1), false).unwrap();
        let m = v.model.as_ref().unwrap();
        let wire = &data["intervalReport"]["durationSelection"];
        for i in 0..m.tracks.len() + m.derived.len() {
            use crate::timeline::Kind;
            let hit = if let Some(t) = m.tracks.get(i) {
                wire["sources"].as_array().unwrap().iter().find(|s| s["contextSha256"] == t.context_sha256).unwrap()
            } else {
                let key = match m.derived[i - m.tracks.len()].kind {
                    Kind::All => "all",
                    Kind::Any => "any",
                    Kind::Coincidence { .. } => "coincidence",
                    Kind::Gaps => "gaps",
                    Kind::Minus | Kind::Reverse | Kind::Xor => panic!("unexpected pair in unpaired archive"),
                };
                &wire[key]
            };
            let (rows, _, total) = m.series(i).unwrap();
            assert_eq!(json!(rows.iter().map(|w| w.index + 1).collect::<Vec<_>>()), hit["numbers"]);
            assert_eq!(total.to_string(), hit["totalNs"]);
        }
        let before = v.board();
        debug_contract(&mut v);
        assert_eq!(v.board(), before);
        assert!(v.duration_action("duration"));
        assert!(v.duration.input("duration-min", "<private-draft>"));
        assert!(!v.duration_action("applyduration"));
        assert!(v.board().contains("role=\"alert\"") && !v.board().contains("private-draft"));
        assert!(v.duration_action("duration"));
        assert_eq!(v.board(), before);
        assert!(v.duration_action("clearduration"));
        assert!(!v.board().contains("时长筛选 · 含隐藏轨"));
        apply(&mut v, None, Some(0));
        let previous = v.board();
        assert!(v.start(false, false));
        let mut newer = request.clone();
        newer.request_id += 1;
        v.pending = Some(pending(&newer));
        v.cancel = true;
        assert!(!v.start(false, true));
        assert!(v.publish(&request, data.clone(), None, true).is_err());
        v.busy = false;
        assert!(v.start(false, true));
        assert!(!v.cancel);
        assert_eq!(v.board(), locked_board(&previous));
        assert_eq!(v.bytes, bytes);
        assert_eq!(v.digest, format!("{:x}", Sha256::digest(&bytes)));
        v.publish(&newer, data, None, true).unwrap();
        assert_eq!(v.board(), locked_board(&before));
        assert_eq!(v.bytes, bytes);
        assert!(v.resynced);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn debug_contract(v: &mut View) {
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
    assert!(v.duration_action("duration"));
    assert!(v.duration.input("duration-min", "sensitive-input"));
    assert!(!v.duration.input("unknown", "secret"));
    assert!(!v.duration_action("applyduration"));
    assert!(v.duration_action("duration"));
    let m = v.model.as_mut().unwrap();
    assert!(m.series(0).is_some() && m.series(usize::MAX).is_none());
    let filter = DurationFilter::new(None, Some(0));
    // Duplicate an archived interval only to exercise rejection and rollback.
    let index = m.derived.iter().position(|d| !d.windows.is_empty()).unwrap();
    let restore = m.derived[index].windows[0].clone();
    let current = m.windows(index + m.tracks.len()).unwrap().len();
    m.derived[index].windows.push(restore);
    assert!(!m.project_duration(filter, None, None));
    m.derived[index].windows.pop();
    assert_eq!(m.windows(index + m.tracks.len()).unwrap().len(), current);
    let original = v.board();
    assert!(v.duration_action("duration"));
    assert!(v.duration_action("applyduration"));
    assert_eq!(v.board(), original);
    let debug = log.0.lock().unwrap();
    for name in ["duration::Editor::input", "View::duration_action", "Timeline::series", "Timeline::project_duration"] {
        for error in [false, true] {
            assert!(debug.iter().any(|r| r["function"] == format!("web::{name}") && r["error"] == error), "{name} error={error}");
        }
    }
    assert!(!debug.iter().any(|r| r.to_string().contains("sensitive-input")));
}
