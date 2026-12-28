//! Real pinned ISS runs, comparing the native timeline with the Rust/MCP archive.
use super::*;

#[test]
fn native_pair_cannot_run_without_sources() {
    let mut app = StkApp::new(Arc::new(Mutex::new(Engine::new())));
    for action in ["difference", "next_a", "next_b", "swap_sources", "minus", "reverse_minus", "xor"] {
        assert!(!app.interval_command(action));
        assert_eq!(app.timeline.ordered_pair(), None);
    }
}

#[test]
#[ignore = "requires P2aw Europe and IERS A"]
fn native_pair_buttons_width_replacement_and_revision() {
    let (mut app, ctx, data) = capture("europe");
    publish(&mut app, data.clone());
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::D, egui::Modifiers::NONE);
    for width in [320., 384., 480., 520., 640., 800., 916., 1152., 1472.] {
        let size = egui::vec2(width, 960.);
        let screen = egui::Rect::from_min_size(Pos2::ZERO, size);
        let f = frame_sized(&mut app, &ctx, vec![], size);
        let mut buttons = vec![];
        for label in ["Compare two tracks", "Next source A", "Swap sources", "Next source B"] {
            let rect = f.buttons.iter().find(|(s, _)| s.starts_with(label)).unwrap().1;
            assert!(screen.contains_rect(rect) && rect.bottom() <= f.track.top(), "{label} {width} {rect:?}");
            assert!(!buttons.iter().any(|r| rect.intersects(*r)), "{label} overlaps at {width}");
            buttons.push(rect);
        }
        assert!(f.has("A · L1") && f.has("B · L2") && f.has("A #1 · B #2"));
    }
    // A medium-width header must leave room after the eye and solo
    // controls for the directed endpoint names and the swatch number.
    let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(640., 920.));
    let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |root| {
        egui::CentralPanel::default().show(root, |ui| app.draw_timeline(ui));
    });
    output.textures_delta.clear();
    for label in ["L1  GRZL → ISS", "L2  ZIML → ISS", "L3  MATM → ISS", "L4  MATM → ISS"] {
        assert!(
            output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==label
            && s.clip_rect.expand(1.).contains_rect(t.visual_bounding_rect()))),
            "{label} clipped"
        );
    }
    for (button, pair) in [("Next source A", (3, 2)), ("Next source B", (3, 4)), ("Swap sources", (4, 3))] {
        let pos = frame(&mut app, &ctx, vec![]).position(button);
        click(&mut app, &ctx, pos);
        assert_eq!(app.timeline.ordered_pair(), Some(pair));
    }
    // Press and release straddle a direction change, with the same
    // comparison Arc, operation and scenario. The release must be dropped.
    pick(&mut app, 1, 2);
    let size = egui::vec2(1152., 980.);
    let pos = frame_sized(&mut app, &ctx, vec![], size).position("#1");
    let before = app.engine.lock().unwrap().minutes;
    frame_sized(&mut app, &ctx, vec![Event::PointerMoved(pos), button(pos, true)], size);
    assert!(app.interval_command("swap_sources"));
    frame_sized(&mut app, &ctx, vec![button(pos, false)], size);
    assert_eq!(app.engine.lock().unwrap().minutes, before);
    assert_eq!(app.timeline.ordered_pair(), Some((2, 1)));
    // Compare the same endpoints under both archived elevation constraints.
    pick(&mut app, 3, 4);
    let f = frame_sized(&mut app, &ctx, vec![], size);
    assert!(f.has("A #3 · B #4"));
    app.run_command("ui.timeline.intervals");
    assert!(app.timeline.ordered_pair().is_none());
    assert!(frame_sized(&mut app, &ctx, vec![], size).has("Access gaps"));
    app.run_command("ui.timeline.difference");
    assert_eq!(app.timeline.ordered_pair(), Some((1, 2)));
    let w = &data["intervalReport"]["any"]["windows"][0];
    app.engine.lock().unwrap().execute("scenario.set", &json!({"startMinutes":w["startMinutes"],"stopMinutes":w["endMinutes"]})).unwrap();
    assert!(!app.interval_command("next_a"));
    let f = frame_sized(&mut app, &ctx, vec![], size);
    assert!(!f.has("Swap sources"));
    assert!(app.timeline.ordered_pair().is_none());
}

#[test]
#[ignore = "needs the P2aw Europe ISS project and IERS A"]
fn native_pair_switch_and_stale_gestures() {
    let (mut app, ctx, original) = capture("europe");
    publish(&mut app, original.clone());
    let f = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, f.position("Compare two tracks"));
    let f = frame(&mut app, &ctx, vec![]);
    assert!(f.has("A − B") && f.has("B − A") && f.has("A ⊕ B"));
    let pos = f.position("Swap sources");
    frame(&mut app, &ctx, vec![Event::PointerMoved(pos), button(pos, true)]);
    publish(&mut app, original);
    frame(&mut app, &ctx, vec![button(pos, false)]);
    assert!(!frame(&mut app, &ctx, vec![]).has("Swap sources"));
    assert!(!app.interval_command("swap_sources"));
}

fn pick(app: &mut StkApp, a: usize, b: usize) {
    for _ in 0..16 {
        let (left, right) = app.timeline.ordered_pair().unwrap();
        if (left, right) == (a, b) {
            return;
        }
        app.run_command(if right == a {
            "ui.timeline.swap_sources"
        } else if left != a {
            "ui.timeline.next_a"
        } else {
            "ui.timeline.next_b"
        });
    }
    panic!("cannot reach sources {a} and {b}");
}

fn rows(frame: &Frame) -> Vec<usize> {
    frame.text.iter().filter(|(_, pos)| pos.y > frame.track.bottom()).filter_map(|(s, _)| s.strip_prefix('#')?.parse().ok()).collect()
}

#[test]
#[ignore = "requires the pinned P2aw and P2bp ISS projects, IERS A and CIO series"]
fn native_pair_rust_mcp_archive_all_windows_and_pages() {
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BP_DIR").unwrap());
    let mut cases = Vec::new();
    let mut hash = Sha256::new();
    for tag in ["clip", "plain", "first", "europe", "cio"] {
        let n = if tag == "cio" { 3 } else { 4 };
        for a in 1..=n {
            for b in 1..=n {
                if a == b {
                    continue;
                }
                let name = format!("{tag}-{a}-{b}.json");
                let bytes = std::fs::read(root.join(&name)).unwrap();
                hash.update(name.as_bytes());
                hash.update(Sha256::digest(&bytes));
                cases.push((tag, a, b, bytes));
            }
        }
    }
    assert_eq!(format!("{:x}", hash.finalize()), "f854452b6b518cf0dea01f4dcba37c8e8a222a9e9eb54a2d70a4cb66ff1eba49");
    let mut totals = [0; 7];
    for (tag, a, b, bytes) in cases {
        let (mut app, ctx, original) = capture(if tag == "plain" { "clip" } else { tag });
        let reference: Value = serde_json::from_slice(&bytes).unwrap();
        let report = &reference["intervalReport"];
        assert!(original["tracks"] == reference["tracks"]);
        assert_eq!(original["view"], reference["view"]);
        let operands = report["difference"]["operands"].as_array().unwrap();
        let tracks = original["tracks"].as_array().unwrap();
        let hidden = operands.iter().any(|s| {
            let i = tracks.iter().position(|t| t["stateContext"]["access"]["contextSha256"] == s["contextSha256"]).unwrap();
            original["view"]["tracks"][i]["visible"] == false
        });
        let repeated = operands[0]["fromId"] == operands[1]["fromId"] && operands[0]["toId"] == operands[1]["toId"];
        publish(&mut app, original);
        assert!(app.interval_command("difference"));
        pick(&mut app, a, b);
        totals[0] += 1;
        totals[1] += usize::from(hidden);
        totals[2] += usize::from(repeated);
        for (action, key) in [("minus", "minus"), ("reverse_minus", "reverseMinus"), ("xor", "xor")] {
            app.run_command(&format!("ui.timeline.{action}"));
            let windows = app.timeline.verify_pair_lane(report, key);
            totals[3] += 1;
            totals[4] += windows.len();
            totals[5] += usize::from(windows.is_empty());
            let pages = windows.len().div_ceil(6).max(1);
            totals[6] += pages;
            for page in 0..pages {
                if let Some(&(x, y)) = windows.get(page * 6) {
                    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":x.midpoint(y)})).unwrap();
                }
                let f = frame_sized(&mut app, &ctx, vec![], egui::vec2(1152., 920.));
                assert!(f.has("A − B") && f.has("B − A") && f.has("A ⊕ B"));
                assert_eq!(rows(&f), (1..=windows.len()).skip(page * 6).take(6).collect::<Vec<_>>(), "{tag}-{a}-{b} {key}");
                if windows.is_empty() {
                    assert!(f.has("No matching intervals"));
                }
            }
            println!("LANE {tag}-{a}-{b} {key} windows={} pages={pages} ns={}", windows.len(), report["difference"][key]["totalNs"]);
        }
    }
    println!("pairs, hidden, repeated, lanes, windows, empty, pages = {totals:?}");
    assert_eq!(totals, [54, 24, 8, 162, 480, 86, 204]);
}

#[test]
#[ignore = "requires P2aw and P2bp Europe and IERS A"]
fn native_pair_keyboard_export_order_hidden_bounds_and_paging() {
    let (mut app, ctx, original) = capture("europe");
    publish(&mut app, original.clone());
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BP_DIR").unwrap());
    let reference: Value = serde_json::from_slice(&std::fs::read(root.join("europe-1-2.json")).unwrap()).unwrap();
    let report = &reference["intervalReport"];
    let show = |app: &mut StkApp| frame_sized(app, &ctx, vec![], egui::vec2(1152., 980.));
    app.run_command("ui.timeline.any");
    app.run_command("ui.timeline.copy_intervals");
    let csv = show(&mut app).copied.unwrap();
    use egui::{Key, Modifiers};
    mark_key(&mut app, &ctx, Key::D, Modifiers::NONE);
    assert_eq!(app.timeline.ordered_pair(), Some((1, 2)));
    mark_key(&mut app, &ctx, Key::D, Modifiers::SHIFT);
    assert_eq!(app.timeline.ordered_pair(), Some((2, 1)));
    mark_key(&mut app, &ctx, Key::A, Modifiers::ALT);
    mark_key(&mut app, &ctx, Key::B, Modifiers::ALT);
    assert_eq!(app.timeline.ordered_pair(), Some((3, 2)));
    pick(&mut app, 1, 2);
    app.timeline.check_pair_traces(app.engine.lock().unwrap().scenario.as_ref().unwrap());
    assert!(app.timeline_command("next"));
    assert!(app.timeline_command("visibility"));
    assert!(app.timeline_command("down") || app.timeline_command("up"));
    app.run_command("ui.timeline.xor");
    let windows = app.timeline.verify_pair_lane(report, "xor");
    let (a, b) = windows[6];
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":a.midpoint(b)})).unwrap();
    assert_eq!(rows(&show(&mut app)), [7, 8, 9, 10, 11, 12]);
    assert!(app.range_command("mark_clip"));
    app.run_command("ui.timeline.goto_in");
    assert_eq!(app.engine.lock().unwrap().minutes, a);
    assert!(app.timeline_command("bounds"));
    let f = show(&mut app);
    for key in ["startOffsetNs", "stopOffsetNs"] {
        let tick = report["difference"]["xor"]["windows"][6][key].as_str().unwrap();
        assert!(f.has(&format!("{tick} ns")));
    }
    assert!(app.transport_command("ui.timeline.next_edge"));
    assert_eq!(app.engine.lock().unwrap().minutes, b);
    assert!(!app.range_command("mark_clip"));
    assert!(app.timeline_command("first_intervals"));
    show(&mut app);
    frame(&mut app, &ctx, vec![Event::Text("2".into())]);
    assert!(app.timeline_command("apply_duration"));
    app.run_command("ui.timeline.copy_intervals");
    let f = show(&mut app);
    assert_eq!(rows(&f), [1, 2]);
    assert_eq!(f.copied, Some(csv));
    assert_eq!(app.timeline.verify_pair_lane(report, "xor"), windows);
    assert!(app.timeline_command("next") && app.timeline_command("remove"));
    assert_eq!(app.timeline.ordered_pair(), None);
    assert!(!app.interval_command("swap_sources"));
    publish(&mut app, original);
    assert_eq!(app.timeline.ordered_pair(), None);
}
