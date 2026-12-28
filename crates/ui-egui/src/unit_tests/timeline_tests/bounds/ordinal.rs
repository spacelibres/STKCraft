//! The bytes and hashes come from the independent Rust and read-only MCP
//! P2bi replay. Keep these pins separate from the local data directory.
use super::*;

const PINS: [(&str, &str); 20] = [
    ("clip-0.json", "a4f0945f1af29ec5d7c1fa5e8ba0982e5866f99110ddeab8f3faa9316e7128a4"),
    ("clip-1.json", "a23caae61a215068228ed7ea67d3bde893e19a5ecae4ede1994001b4b926da23"),
    ("clip-2.json", "4ac1517e4257b12043e991d58d42ea3f3b44b17a0b1d6f5de247ba50fe149f03"),
    ("clip-3.json", "771265cb329e019831d92277a6330202a56d2bd18dd38b4c3d6e353bae1cfd61"),
    ("plain-0.json", "b0278b197f142b6f36bf35ffb78c1c5cc3a1eb1408cf80041c16423ff7089bb5"),
    ("plain-1.json", "45842874d005537be24d43dfee8a00839a1db8105d684a3fd302c5fad6998bf7"),
    ("plain-2.json", "066def541200d83abba4349f7b0369c2407dd6120942c5cf1e104b054ae3b4ce"),
    ("plain-3.json", "596cd205175cc9928c6314021cc1e2385ba959856611072a1b8b401f8d41cd70"),
    ("first-0.json", "1878b9d9de8b7fee456a1381a377e72f06e7889fc7e8323f3c8e6c90625a99e0"),
    ("first-1.json", "58b5041a03bd7e6db872d2c406e68f02f9f3ad186ad3f21c8d6be4073e5045b1"),
    ("first-2.json", "d7ba36b1ebc8f9df3eccb173a08fc945509a55183a78335bbcb9c47e5c775342"),
    ("first-3.json", "220b9d8580348998223be7bc08922912777f0e218ff7d466b1ea6e0e453ad235"),
    ("europe-0.json", "5de0508e32e11827fcc37872d08577df210f8e2d96ef4500cc91d89934aaf109"),
    ("europe-1.json", "a969f2a5124f1c764b570c5c8c70a7edd9d0f8cfddbcc7195b637edd9d49b7f1"),
    ("europe-2.json", "5182afe3f49ab4b785666a2fc24e00adc5b280ab456158beef3f59c2cb238030"),
    ("europe-3.json", "2e4668996cbca9e6153df0240fff1336ca4d7b766592eff163fa3eb6df0b563d"),
    ("cio-0.json", "663a5498284a0394329705e042d70854a6bf93d1dca0986aec0211f8b1394631"),
    ("cio-1.json", "06b1142d19b2c2ebc5cb05b9783186a8100daffc6b57d84602a53cbbba4ce53c"),
    ("cio-2.json", "cc451e076c03db00f1f230f3a07d6bf19a43b29d8ec5665d768c4a5eedbd5697"),
    ("cio-3.json", "493c4b6dad4e6985eea4f3e35f53d583fe8f7d0dc80b5483035d753b0b2a9775"),
];

fn archive(tag: &str, case: usize) -> Value {
    let name = format!("{tag}-{case}.json");
    let (_, pin) = PINS.iter().find(|(file, _)| *file == name).unwrap();
    let bytes = std::fs::read(PathBuf::from(std::env::var_os("STKCRAFT_P2BI_DIR").unwrap()).join(name)).unwrap();
    assert_eq!(&format!("{:x}", Sha256::digest(&bytes)), pin);
    serde_json::from_slice(&bytes).unwrap()
}

fn visible(f: &Frame) -> Vec<usize> {
    f.text.iter().filter(|(_, p)| p.y > f.track.bottom()).filter_map(|(text, _)| text.strip_prefix('#')?.parse::<usize>().ok()).collect()
}

#[test]
#[ignore = "requires the original P2aw CIO project, IERS data and P2bi Rust/MCP archive"]
fn ordinal_tail_after_duration_keeps_nonconsecutive_cio_ordinals() {
    let (mut app, ctx, data) = capture("cio");
    let reference = archive("cio", 2);
    let index = &reference["intervalReport"]["ordinalSelection"];
    assert_eq!(index["any"]["numbers"], json!([9, 11, 12, 13, 14, 16]));
    assert_eq!(index["gaps"]["numbers"], json!([12, 13, 15, 16, 18, 19]));
    assert_eq!(index["sourceSetSha256"], data["intervalReport"]["sourceSetSha256"]);
    let rows = data["intervalReport"]["any"]["windows"].as_array().unwrap();
    publish(&mut app, data.clone());
    app.run_command("ui.timeline.any");
    app.run_command("ui.timeline.copy_intervals");
    let full = frame(&mut app, &ctx, vec![]).copied.unwrap();
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::NONE);
    frame(&mut app, &ctx, vec![Event::Text("600".into())]);
    mark_key(&mut app, &ctx, egui::Key::End, egui::Modifiers::ALT);
    frame(&mut app, &ctx, vec![Event::Text("6".into())]);
    mark_key(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    let show = |app: &mut StkApp| frame_sized(app, &ctx, vec![], egui::vec2(1152., 920.));
    let actual = show(&mut app);
    assert_eq!(visible(&actual), [9, 11, 12, 13, 14, 16]);
    assert!(actual.has("6/18"));
    app.run_command("ui.timeline.copy_intervals");
    assert_eq!(show(&mut app).copied.as_deref(), Some(full.as_str()));
    let mid = |i: usize| rows[i]["startMinutes"].as_f64().unwrap().midpoint(rows[i]["endMinutes"].as_f64().unwrap());
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":mid(9)})).unwrap();
    assert!(!app.timeline_command("bounds"));
    assert!(!app.range_command("mark_clip"));
    assert!(app.transport_command("ui.timeline.next_edge"));
    assert_eq!(app.engine.lock().unwrap().minutes, rows[10]["startMinutes"].as_f64().unwrap());
    assert!(app.timeline_command("bounds"));
    assert!(show(&mut app).has("Window sources #11"));
    assert!(app.range_command("mark_clip"));
    app.run_command("ui.timeline.goto_out");
    assert_eq!(app.engine.lock().unwrap().minutes, rows[10]["endMinutes"].as_f64().unwrap());
    app.run_command("ui.timeline.gaps");
    assert_eq!(visible(&show(&mut app)), [12, 13, 15, 16, 18, 19]);
    mark_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::SHIFT);
    assert!(!show(&mut app).has("6/19"));
}

fn enter_choice(app: &mut StkApp, ctx: &egui::Context, seconds: &str, last: bool, count: &str) {
    let toolbar = frame(app, ctx, vec![]);
    click(app, ctx, toolbar.position("Filter intervals"));
    frame(app, ctx, vec![]);
    if !seconds.is_empty() {
        frame(app, ctx, vec![Event::Text(seconds.into())]);
    }
    let title = if last { "Last N intervals" } else { "First N intervals" };
    let direction = frame(app, ctx, vec![]).position(title);
    click(app, ctx, direction);
    frame(app, ctx, vec![]);
    frame(app, ctx, vec![Event::Text(count.into())]);
    let apply = frame(app, ctx, vec![]).position("Apply interval filter");
    click(app, ctx, apply);
}

#[test]
#[ignore = "requires the P2aw and P2bi archives, original projects, IERS A and CIO"]
fn ordinal_editor_matches_every_rust_mcp_reply_and_page() {
    for tag in ["clip", "plain", "first", "europe", "cio"] {
        let (mut app, ctx, original) = capture(if tag == "plain" { "clip" } else { tag });
        for (case, (seconds, last, n)) in
            [("", false, "1"), ("0.000000001", true, "2"), ("600", true, "6"), ("", false, "20001")].into_iter().enumerate()
        {
            let archive = archive(tag, case);
            let report = &archive["intervalReport"];
            let expected = &report["ordinalSelection"];
            let key = if last { "lastIntervals" } else { "firstIntervals" };
            assert_eq!(expected[key], n.parse::<usize>().unwrap());
            assert_eq!(expected["sourceSetSha256"], original["intervalReport"]["sourceSetSha256"]);
            assert_eq!(archive["view"], original["view"]);
            assert!(archive["tracks"] == original["tracks"]);
            publish(&mut app, original.clone());
            assert_eq!(app.timeline.view_status, "View recomputed");
            assert!(!frame(&mut app, &ctx, vec![]).has("Clear interval filter"));
            enter_choice(&mut app, &ctx, seconds, last, n);
            let mut totals = [0usize; 5];
            let mut verify = |app: &mut StkApp, label: &str, rows: &[Value], index: &Value| {
                let expected: Vec<usize> = serde_json::from_value(index["numbers"].clone()).unwrap();
                let total = index["totalNs"].as_str().unwrap().parse::<u128>().unwrap();
                let formatted = crate::timeline::duration_label(total as f64 / 60e9);
                let caption = format!("{}/{} window(s) · {formatted}", expected.len(), rows.len());
                totals[0] += 1;
                totals[1] += rows.len();
                totals[2] += expected.len();
                totals[3] += usize::from(expected.is_empty());
                for page in 0..expected.len().div_ceil(6).max(1) {
                    let slice = expected.iter().copied().skip(page * 6).take(6).collect::<Vec<_>>();
                    if let Some(&num) = slice.first() {
                        let row = &rows[num - 1];
                        let mid = row["startMinutes"].as_f64().unwrap().midpoint(row["endMinutes"].as_f64().unwrap());
                        app.engine.lock().unwrap().execute("time.set", &json!({"minutes":mid})).unwrap();
                    }
                    let f = frame_sized(app, &ctx, vec![], egui::vec2(1152., 920.));
                    assert!(f.has(&caption), "{tag} {case} {label} {caption} {:?}", f.text);
                    assert_eq!(visible(&f), slice, "{tag} {case} {label} page {page}");
                    totals[4] += 1;
                }
            };
            let tracks = original["tracks"].as_array().unwrap();
            let first = original["view"]["selected"].as_u64().unwrap() as usize;
            for (i, track) in tracks.iter().cycle().skip(first).take(tracks.len()).enumerate() {
                if i > 0 {
                    app.run_command("ui.timeline.next");
                }
                let digest = &track["stateContext"]["access"]["contextSha256"];
                let index = expected["sources"].as_array().unwrap().iter().find(|v| v["contextSha256"] == *digest).unwrap();
                verify(&mut app, "source", track["windows"].as_array().unwrap(), index);
            }
            for lane in ["any", "all", "gaps", "coincidence"] {
                if expected.get(lane).is_none() {
                    assert_eq!(lane, "coincidence");
                    continue;
                }
                app.run_command(&format!("ui.timeline.{lane}"));
                verify(&mut app, lane, report[lane]["windows"].as_array().unwrap(), &expected[lane]);
            }
            println!(
                "NATIVE {tag} case={case} {key}={n} lanes={} original={} selected={} empty={} pages={}",
                totals[0], totals[1], totals[2], totals[3], totals[4]
            );
        }
    }
}

#[test]
#[ignore = "requires the pinned Europe P2aw and P2bi replies and IERS A"]
fn ordinal_draft_rollback_and_pointer_release_preserve_the_selection_identity() {
    let (mut app, ctx, data) = capture("europe");
    let previous = archive("europe", 1);
    let selected = &previous["intervalReport"]["ordinalSelection"]["any"];
    assert_eq!(selected["numbers"], json!([6, 7]));
    publish(&mut app, data.clone());
    app.run_command("ui.timeline.any");
    enter_choice(&mut app, &ctx, "0.000000001", true, "2");
    let show = |app: &mut StkApp| frame_sized(app, &ctx, vec![], egui::vec2(1152., 920.));
    assert_eq!(visible(&show(&mut app)), [6, 7]);

    // A pasted value with a valid five-digit prefix must not be accepted.
    app.run_command("ui.timeline.first_intervals");
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::A, egui::Modifiers::COMMAND);
    frame(&mut app, &ctx, vec![Event::Paste("20001000".into())]);
    mark_key(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    let bad = show(&mut app);
    assert!(bad.has("Enter a count from 1 to 20001"));
    assert_eq!(visible(&bad), [6, 7]);
    mark_key(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
    let restored = show(&mut app);
    assert!(restored.has("N=2") && !restored.has("Apply interval filter") && !restored.has("Enter a count from 1 to 20001"));
    assert!(app.timeline_command("duration"));
    assert!(app.timeline_command("apply_duration"));
    assert_eq!(visible(&restored), [6, 7]);

    // Change direction only, keeping identical duration bounds and N.
    let before = app.engine.lock().unwrap().minutes;
    let pos = restored.position("#6");
    let mouse = |app: &mut StkApp, down| frame_sized(app, &ctx, vec![Event::PointerMoved(pos), button(pos, down)], egui::vec2(1152., 920.));
    mouse(&mut app, true);
    assert!(app.timeline_command("first_intervals"));
    assert!(app.timeline_command("apply_duration"));
    mouse(&mut app, false);
    assert_eq!(app.engine.lock().unwrap().minutes, before);
    assert_eq!(visible(&show(&mut app)), [1, 2]);

    // Reproduce the same target with a fresh click to rule out a dead hit box.
    let fresh = show(&mut app).position("#1");
    for down in [true, false] {
        frame_sized(&mut app, &ctx, vec![Event::PointerMoved(fresh), button(fresh, down)], egui::vec2(1152., 920.));
    }
    let row = &data["intervalReport"]["any"]["windows"][0];
    assert_eq!(app.engine.lock().unwrap().minutes, row["startMinutes"].as_f64().unwrap().midpoint(row["endMinutes"].as_f64().unwrap()));
    assert!(app.timeline_command("last_intervals"));
    app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":30.})).unwrap();
    assert!(!app.timeline_command("apply_duration"));
    let expired = show(&mut app);
    assert!(!expired.has("Clear interval filter") && !expired.has("Apply interval filter"));
}

#[test]
#[ignore = "requires the original P2aw ISS clip and IERS A"]
fn ordinal_hidden_sources_and_zero_matches_do_not_drive_navigation() {
    let (mut app, ctx, data) = capture("clip");
    let start = data["tracks"][1]["windows"][0]["startMinutes"].as_f64().unwrap();
    assert_eq!(data["view"]["tracks"][1]["visible"], false);
    publish(&mut app, data.clone());
    let begin = data["intervalReport"]["any"]["windows"][0]["startMinutes"].as_f64().unwrap();
    enter_choice(&mut app, &ctx, "41.257781982", true, "1");
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":begin})).unwrap();
    let add_upper = |app: &mut StkApp| {
        mark_key(app, &ctx, egui::Key::F, egui::Modifiers::NONE);
        mark_key(app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
        frame(app, &ctx, vec![Event::Text("41.257781982".into())]);
        mark_key(app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    };
    add_upper(&mut app);
    assert!(!app.transport_command("ui.timeline.next_visible"));
    app.run_command("ui.timeline.show_all");
    assert!(app.transport_command("ui.timeline.next_visible"));
    assert_eq!(app.engine.lock().unwrap().minutes, start);
    app.run_command("ui.timeline.any");
    assert!(frame(&mut app, &ctx, vec![]).has("0/1"));
    assert!(!app.range_command("mark_clip"));
    app.run_command("ui.timeline.all");
    assert!(app.range_command("mark_clip"));
    assert!(app.timeline_command("first_intervals"));
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::SHIFT);
    assert!(!frame(&mut app, &ctx, vec![]).has("Clear interval filter"));
}

#[test]
#[ignore = "requires the pinned P2aw ISS clip and IERS A"]
fn ordinal_narrow_table_preserves_both_instants_and_exact_hit_targets() {
    let (mut app, ctx, data) = capture("clip");
    publish(&mut app, data.clone());
    app.run_command("ui.timeline.all");
    enter_choice(&mut app, &ctx, "41.257781982", false, "20001");
    let row = &data["intervalReport"]["all"]["windows"][0];
    let wide = frame_sized(&mut app, &ctx, vec![], egui::vec2(960., 800.));
    let times = wide
        .text
        .iter()
        .filter(|(s, p)| p.y > wide.track.bottom() && s.starts_with("2026-") && s.ends_with('Z'))
        .map(|(s, _)| s.clone())
        .collect::<Vec<_>>();
    let [start, end] = times.as_slice() else { panic!("{times:?}") };
    assert_ne!(start, end);
    for width in [320., 384., 576., 632., 680., 1080.] {
        let size = egui::vec2(width, 860.);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        frame_sized(&mut app, &ctx, vec![], size);
        let output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |root| {
            egui::CentralPanel::default().show(root, |ui| app.draw_timeline(ui));
        });
        for label in [start.as_str(), end.as_str(), "#1", "41.258", "N=20001"] {
            assert!(
                output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==label
                && screen.contains_rect(t.visual_bounding_rect()) && s.clip_rect.contains_rect(t.visual_bounding_rect()))),
                "missing or clipped {label} at {width}"
            );
        }
        for (label, key) in [(end, "endMinutes"), (start, "startMinutes")] {
            let display = frame_sized(&mut app, &ctx, vec![], size);
            let pos = display.position(label);
            for down in [true, false] {
                frame_sized(&mut app, &ctx, vec![Event::PointerMoved(pos), button(pos, down)], size);
            }
            assert_eq!(app.engine.lock().unwrap().minutes, row[key].as_f64().unwrap());
        }
    }
}
