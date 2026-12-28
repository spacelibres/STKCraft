//! Use the same byte-pinned Rust and read-only MCP responses as the native lanes.
use super::*;
use std::path::PathBuf;

fn europe() -> Value {
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BP_DIR").unwrap());
    let raw = std::fs::read(root.join("europe-1-2.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&raw)), "21d6c01d267a68ab6d439ca411552935a9b270ebc17dc69dad06cc57858b6509");
    serde_json::from_slice(&raw).unwrap()
}

#[test]
#[ignore = "requires the P2bp Europe ISS response"]
fn web_pair_requires_an_exact_request() {
    let data = europe();
    let (mut view, mut req) = duration::setup("europe", &data);
    assert!(view.publish(&req, data.clone(), None, false).is_err(), "unsolicited difference");
    req.params["leftSource"] = json!(2);
    req.params["rightSource"] = json!(1);
    req.params["expectedSourceSetSha256"] = data["intervalReport"]["sourceSetSha256"].clone();
    assert!(view.publish(&req, data, None, false).is_err(), "wrong order");
    assert!(view.model.is_none() && view.bytes.is_empty());
}

fn schema() -> Value {
    json!({"properties":{"includeTransitions":{"type":"boolean"},"leftSource":{"type":"integer"},"rightSource":{"type":"integer"},"expectedSourceSetSha256":{"type":"string"},"keepGapsAtLeastNs":{"type":"string"},"firstIntervals":{"type":"integer"},"lastIntervals":{"type":"integer"},"minimumDurationNs":{"type":"string"}}})
}

#[test]
#[ignore = "requires P2br Europe combined Rust and read-only MCP reply"]
fn web_pair_and_group_recovery_preserves_independent_indexes() {
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BR_DIR").unwrap());
    let raw = std::fs::read(root.join("europe-joined.json")).unwrap();
    let pin = "80090240266618a0102fb99bfc1a2e2d77ab2440a364461469835d0547ff88cc";
    assert_eq!(format!("{:x}", Sha256::digest(&raw)), pin);
    let data: Value = serde_json::from_slice(&raw).unwrap();
    let (mut view, mut req) = duration::setup("europe", &data);
    req.params["leftSource"] = json!(1);
    req.params["rightSource"] = json!(2);
    req.params["expectedSourceSetSha256"] = data["intervalReport"]["sourceSetSha256"].clone();
    req.params["minimumDurationNs"] = json!("1");
    req.params["lastIntervals"] = json!(2);
    req.params["keepGapsAtLeastNs"] = json!("5143532409668");
    view.pending = Some(duration::pending(&req));
    assert!(view.start(false, true));
    view.publish(&req, data.clone(), None, true).unwrap();
    view.pending = None;
    view.busy = false;
    assert_eq!(view.compute_params(&schema(), view.index_fields()), Some(req.params.clone()));
    let name = format!("timeline-{pin}.json");
    for (key, swap) in [("minus", false), ("reverseMinus", true)] {
        if swap {
            assert!(view.pair_action("pairswap"));
        }
        let m = view.model.as_ref().unwrap();
        let w = data["intervalReport"]["difference"][key]["windows"].as_array().unwrap();
        let (filtered, original, total) = m.series(m.selected).unwrap();
        assert_eq!(original, w.len());
        assert_eq!(filtered.iter().map(|s| s.index).collect::<Vec<_>>(), [original - 2, original - 1]);
        let ns = w.iter().rev().take(2).map(|s| s["durationNs"].as_str().unwrap().parse::<u128>().unwrap()).sum::<u128>();
        assert_eq!(total, ns);
        assert_eq!(m.groups(m.selected).unwrap().selected_ns, ns);
        assert_eq!(view.download_name().as_deref(), Some(name.as_str()));
    }
    let board = view.board();
    for k in ["minimumDurationNs", "lastIntervals", "keepGapsAtLeastNs", "leftSource"] {
        let mut bad = req.clone();
        bad.params.as_object_mut().unwrap().remove(k);
        assert!(view.publish(&bad, data.clone(), None, true).is_err());
        assert_eq!(view.board(), board);
    }
    assert!(view.bytes == raw && view.resynced);
}

#[test]
fn web_pair_empty_state_rejects_controls_and_partial_selectors() {
    let mut v = View::default();
    assert!(v.index_fields().is_none());
    for cmd in ["pair", "paira", "pairb", "pairswap"] {
        assert!(!v.pair_action(cmd));
    }
    v.views.push(json!({"name":""}));
    for fields in [json!({"leftSource":1}), json!({"rightSource":2}), json!({"expectedSourceSetSha256":""}), json!({"unknown":1})] {
        assert!(v.compute_params(&schema(), fields.as_object().cloned()).is_none());
    }
}

fn pick(view: &mut View, a: usize, b: usize) {
    let pair = |v: &View| {
        let p = v.model.as_ref().unwrap().pair.as_ref().unwrap();
        (p.left, p.right)
    };
    let n = view.model.as_ref().unwrap().tracks.len();
    if pair(view).1 == a {
        assert!(view.pair_action("pairswap"));
    }
    for _ in 0..n {
        if pair(view).0 != a {
            assert!(view.pair_action("paira"));
        }
    }
    for _ in 0..n {
        if pair(view).1 != b {
            assert!(view.pair_action("pairb"));
        }
    }
    assert_eq!(pair(view), (a, b));
}

fn check_rows(v: &mut View, index: &Value, name: &str, emit: bool) -> [usize; 4] {
    let board = v.board();
    assert_eq!(board.matches("data-series=").count(), 3);
    let mut totals = [0; 4];
    let m = v.model.as_ref().unwrap();
    assert_eq!(m.pair.as_ref().unwrap().digest, index["contextSha256"]);
    let base = m.tracks.len() + m.derived.len() - 3;
    for (offset, key) in ["minus", "reverseMinus", "xor"].iter().enumerate() {
        let row = base + offset;
        let lane = &index[key];
        assert!(board.contains(&format!(r#"data-series="{key}""#)));
        let expected = lane["windows"].as_array().unwrap();
        let m = v.model.as_mut().unwrap();
        assert!(m.select(row, None));
        let (windows, n, ns) = m.series(row).unwrap();
        assert_eq!((windows.len(), n), (expected.len(), expected.len()));
        assert_eq!(ns.to_string(), lane["totalNs"]);
        let pages = n.div_ceil(6).max(1);
        if emit {
            println!("LANE {name} {key} windows={n} pages={pages} ns={}", lane["totalNs"]);
        }
        totals[0] += 1;
        totals[1] += n;
        totals[2] += usize::from(n == 0);
        totals[3] += pages;
        for page in 0..pages {
            v.page = page;
            let detail = v.detail();
            assert_eq!(detail.matches(r#"data-cmd="clip""#).count(), (n - page * 6).min(6));
            assert_eq!(detail.contains(r#"class="empty""#), n == 0);
            for (j, w) in expected.iter().enumerate().skip(page * 6).take(6) {
                assert!(detail.contains(&format!(r#"data-track="{row}" data-index="{j}""#)));
                let m = v.model.as_mut().unwrap();
                let span = &m.windows(row).unwrap()[j];
                let (start, end) = (span.start_minutes, span.end_minutes);
                assert_eq!(span.index, j);
                let tick = |key: &str| m.transitions.change(w[key].as_u64().unwrap() as usize).unwrap().offset_ns;
                assert_eq!(tick("startChange").to_string(), w["startOffsetNs"]);
                assert_eq!(tick("stopChange").to_string(), w["stopOffsetNs"]);
                assert_eq!(span.duration_ns.to_string(), w["durationNs"]);
                assert_eq!(tick("stopChange") - tick("startChange"), i128::try_from(span.duration_ns).unwrap());
                for (edge, t) in [("startChange", start), ("stopChange", end)] {
                    assert_eq!(m.transitions.change(w[edge].as_u64().unwrap() as usize).unwrap().minutes, t);
                }
                assert!(m.select(row, Some(j)));
                assert_eq!(m.cursor, start);
                assert_eq!(m.cursor_row(), Some((page, Some(j))));
                assert!(v.detail().contains(&format!("窗口来源 #{}</span>", j + 1)));
                let m = v.model.as_mut().unwrap();
                m.seek(end, m.zoom);
                assert_ne!(m.cursor_row().unwrap().1, Some(j));
            }
        }
    }
    totals
}

#[test]
#[ignore = "uses all five P2ay ISS originals and 54 P2bp Rust/MCP archives"]
fn web_pair_all_windows_pages_and_local_reprojection() {
    let base = PathBuf::from(std::env::var_os("STKCRAFT_P2AY_DIR").unwrap());
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BP_DIR").unwrap());
    let mut cases = vec![];
    let mut hash = Sha256::new();
    for (tag, digest) in [
        ("clip", "f23b60eb14991b86b7cf5c545961eb19d750acded4884b8b3f4004e41c5faa18"),
        ("plain", "86a0b6274d854296b9d92bf4ad3651e05024a9f3e3ab2bc369216ae970523af1"),
        ("first", "7a89c842dfb64ca1696d1da9f6ea6466277c0392e1fa9eb591421f1168b6e461"),
        ("europe", "715bbfd1b712caefa66d0504900d2eded2df0850e324bd60c8e382cf175f5813"),
        ("cio", "7f08a9c7ab4548cf5d98a91bdf4cd10e0336aabd548ae8ffe4ff277be42a5c08"),
    ] {
        let bytes = std::fs::read(base.join(format!("{tag}.json"))).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), digest);
        let data: Value = serde_json::from_slice(&bytes).unwrap();
        let n = data["tracks"].as_array().unwrap().len();
        let mut responses = vec![];
        for a in 1..=n {
            for b in 1..=n {
                if a == b {
                    continue;
                }
                let name = format!("{tag}-{a}-{b}");
                let file = format!("{name}.json");
                let raw = std::fs::read(root.join(&file)).unwrap();
                hash.update(file.as_bytes());
                hash.update(Sha256::digest(&raw));
                responses.push((name, a, b, raw));
            }
        }
        cases.push((tag, data, bytes, responses));
    }
    assert_eq!(format!("{:x}", hash.finalize()), "f854452b6b518cf0dea01f4dcba37c8e8a222a9e9eb54a2d70a4cb66ff1eba49");
    let mut totals = [0; 7];
    for (tag, data, bytes, responses) in cases {
        let (mut local, req) = duration::setup(tag, &data);
        local.publish(&req, data, None, false).unwrap();
        assert!(local.pair_action("pair"));
        for (name, a, b, raw) in responses {
            let incoming: Value = serde_json::from_slice(&raw).unwrap();
            assert!(incoming["tracks"] == local.data["tracks"]);
            assert_eq!(incoming["view"], local.data["view"]);
            let index = &incoming["intervalReport"]["difference"];
            pick(&mut local, a, b);
            let (mut v, mut req) = duration::setup(tag, &incoming);
            req.params["leftSource"] = json!(a);
            req.params["rightSource"] = json!(b);
            req.params["expectedSourceSetSha256"] = index["sourceSetSha256"].clone();
            assert_eq!(local.compute_params(&schema(), local.index_fields()), Some(req.params.clone()));
            v.publish(&req, incoming.clone(), None, false).unwrap();
            assert_eq!(v.compute_params(&schema(), v.index_fields()), Some(req.params.clone()));
            let m = v.model.as_ref().unwrap();
            let p = m.pair.as_ref().unwrap();
            let [x, y] = p.tracks;
            let src = &index["operands"];
            for (i, track) in p.tracks.iter().enumerate() {
                assert_eq!(m.tracks[*track].context_sha256, src[i]["contextSha256"]);
            }
            totals[0] += 1;
            totals[1] += usize::from(!m.visible[x] || !m.visible[y]);
            totals[2] += usize::from(src[0]["fromId"] == src[1]["fromId"] && src[0]["toId"] == src[1]["toId"]);
            let counts = check_rows(&mut v, index, &name, true);
            assert_eq!(counts, check_rows(&mut local, index, &name, false));
            for (slot, value) in totals[3..].iter_mut().zip(counts) {
                *slot += value;
            }
            let download = v.download_name().unwrap();
            assert!(v.pair_action("pairswap"));
            assert_ne!(v.model.as_ref().unwrap().pair.as_ref().unwrap().digest, index["contextSha256"]);
            assert_eq!(v.download_name(), Some(download));
            assert!(v.pair_action("pair"));
            assert!(v.model.as_ref().unwrap().pair.is_none() && v.index_fields().is_none());
            assert!(v.bytes == raw && local.bytes == bytes);
        }
    }
    assert_eq!(totals, [54, 24, 8, 162, 480, 86, 204]);
}

#[test]
#[ignore = "requires P2bp Europe and P2ay ISS archives"]
fn web_pair_recovery_rejects_rehashed_changes_and_preserves_the_original() {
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

    let data = europe();
    let (mut view, mut req) = duration::setup("europe", &data);
    req.params["leftSource"] = json!(1);
    req.params["rightSource"] = json!(2);
    req.params["expectedSourceSetSha256"] = data["intervalReport"]["sourceSetSha256"].clone();
    assert!(!view.pair_action("pair"));
    assert!(view.index_fields().is_none());
    view.publish(&req, data.clone(), None, false).unwrap();
    let bytes = view.bytes.clone();
    let name = view.download_name().unwrap();
    let original = view.board();
    let m = view.model.as_mut().unwrap();
    assert!(!m.set_pair(Some(&Value::Null), None, None, None));
    assert_eq!(view.board(), original);
    for key in ["leftSource", "rightSource", "expectedSourceSetSha256", "includeTransitions"] {
        let mut bad = req.clone();
        bad.params.as_object_mut().unwrap().remove(key);
        assert!(view.publish(&bad, data.clone(), None, true).is_err());
        let mut schema = schema();
        schema["properties"][key]["type"] = json!("number");
        assert!(view.compute_params(&schema, view.index_fields()).is_none());
    }
    let mut bad = req.clone();
    bad.params["expectedSourceSetSha256"] = json!("149a50d4997bd638d70ef8be7e6ef96b0720dfd0a8a50fbaee3f7741c9485dba");
    assert!(view.publish(&bad, data.clone(), None, true).is_err());
    for path in [
        "/minus/windows/0/startChange",
        "/reverseMinus/totalNs",
        "/xor/windows/0/stopOffsetNs",
        "/operands/0/contextSha256",
        "/sourceSetSha256",
        "/leftSource",
    ] {
        let mut bad = data.clone();
        let index = &mut bad["intervalReport"]["difference"];
        let v = index.pointer_mut(path).unwrap();
        *v = if v.is_number() {
            json!(77)
        } else if path.ends_with("Sha256") {
            json!("0".repeat(64))
        } else {
            json!("99")
        };
        index.as_object_mut().unwrap().remove("contextSha256");
        index.sort_all_objects();
        index["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(index).unwrap())));
        assert!(view.publish(&req, bad, None, true).is_err(), "{path}");
    }
    let mut removed = data.clone();
    removed["intervalReport"].as_object_mut().unwrap().remove("difference");
    assert!(view.publish(&req, removed, None, true).is_err());
    let mut reordered = data.clone();
    reordered["intervalReport"]["sources"].as_array_mut().unwrap().swap(0, 1);
    assert!(view.publish(&req, reordered, None, true).is_err());
    assert_eq!(view.board(), original);
    assert_eq!(view.download_name(), Some(name.clone()));

    let m = view.model.as_mut().unwrap();
    let operands = m.pair.as_ref().unwrap().tracks;
    m.visible[operands[0]] = false;
    m.solo = Some(operands[1]);
    assert!(m.select(m.order[0], None) && m.move_selected(false));
    assert!(view.pair_action("pairswap"));
    assert_eq!(view.model.as_ref().unwrap().pair.as_ref().unwrap().tracks, [operands[1], operands[0]]);
    assert_eq!(view.model.as_ref().unwrap().solo, Some(operands[1]), "swapping operands changed solo");
    assert!(view.detail().contains("原始差集"));
    assert!(view.duration_action("duration"));
    assert!(view.index_fields().is_none());
    assert!(view.duration.input("duration-count", "2"));
    assert!(view.duration.input("duration-gap", "5143.532409668"));
    assert!(view.duration_action("applyduration"));
    let fields = view.compute_params(&schema(), view.index_fields()).unwrap();
    assert_eq!(fields["leftSource"], 2);
    assert_eq!(fields["firstIntervals"], 2);
    assert_eq!(fields["keepGapsAtLeastNs"], "5143532409668");
    assert!(view.pair_action("pairswap"));
    let m = view.model.as_ref().unwrap();
    assert_eq!(m.windows(m.selected).unwrap().len(), 2);
    assert!(m.groups(m.selected).is_some());
    let mut current = req.clone();
    current.request_id += 1;
    assert!(view.start(false, false));
    view.pending = Some(duration::pending(&current));
    assert!(!view.pair_action("paira") && view.index_fields().is_none());
    view.busy = false;
    view.cancel = true;
    assert!(!view.pair_action("pairswap"));
    assert!(view.start(false, true) && !view.cancel);
    assert_eq!(view.pending.as_ref().unwrap().request().params, current.params);
    assert!(view.publish(&req, data.clone(), None, true).is_err());
    assert_eq!(view.download_name(), Some(name));
    assert!(view.bytes == bytes);
    view.publish(&current, data, None, true).unwrap();
    assert!(view.resynced);
    assert_eq!(view.model.as_ref().unwrap().pair.as_ref().unwrap().left, 1);
    view.accepted.as_mut().unwrap().params["leftSource"] = json!(3);
    assert!(view.download_name().is_none() && !view.pair_action("pairb"));
    view.clear();
    assert!(view.bytes.is_empty() && view.model.is_none() && view.accepted.is_none());
    let records = log.0.lock().unwrap();
    for name in ["Timeline::set_pair", "View::index_fields", "View::pair_action", "View::publish", "View::compute_params", "View::download_name"] {
        for error in [true, false] {
            assert!(records.iter().any(|r| r["function"] == format!("web::{name}") && r["error"] == error), "{name} {error}");
        }
    }
    assert!(records.iter().any(|r| r["function"] == "web::View::pair_controls" && r["output"]["toggle"] == true));
}
