//! P2aw project and full solves against the independently archived P2bm
//! public Rust and read-only MCP responses. No generated substitute inputs.
use super::*;

fn visible(f: &Frame, prefix: char) -> Vec<usize> {
    f.text.iter().filter(|(_, p)| p.y > f.track.bottom()).filter_map(|(text, _)| text.strip_prefix(prefix)?.parse::<usize>().ok()).collect()
}

fn select(app: &mut StkApp, ctx: &egui::Context, tag: &str, small: bool, threshold: &str) {
    let key = |app: &mut StkApp, k| mark_key(app, ctx, k, egui::Modifiers::ALT);
    let text = |app: &mut StkApp, s: &str| {
        frame(app, ctx, vec![Event::Text(s.into())]);
    };
    frame(app, ctx, vec![]);
    mark_key(app, ctx, egui::Key::F, egui::Modifiers::NONE);
    match tag {
        "duration" => {
            text(app, "598.721008301");
            mark_key(app, ctx, egui::Key::Tab, egui::Modifiers::NONE);
            text(app, "598.721008301");
        }
        "cio-2" | "europe-1" => {
            let cio = tag == "cio-2";
            text(app, if cio { "600" } else { "0.000000001" });
            key(app, egui::Key::End);
            text(app, if cio { "6" } else { "2" });
        }
        _ => {}
    }
    key(app, if small { egui::Key::PageDown } else { egui::Key::PageUp });
    text(app, threshold);
    mark_key(app, ctx, egui::Key::Enter, egui::Modifiers::NONE);
    let f = frame(app, ctx, vec![]);
    assert!(f.has("G × ") && !f.has("Apply interval filter"), "{tag} {threshold} {:?}", f.text);
}

#[test]
#[ignore = "requires the original P2aw projects, IERS A, CIO and P2bm Rust/MCP files"]
fn gap_editor_matches_pinned_rust_mcp_groups_and_pages() {
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BM_DIR").unwrap());
    let mut hash = Sha256::new();
    let mut cases = vec![];
    for tag in ["clip", "plain", "first", "europe", "europe-1", "duration", "cio", "cio-2"] {
        for i in 0..if tag == "duration" { 2 } else { 6 } {
            let name = format!("{tag}-{i}.json");
            let bytes = std::fs::read(root.join(&name)).unwrap();
            hash.update(name.as_bytes());
            hash.update(Sha256::digest(&bytes));
            cases.push((tag, name, bytes));
        }
    }
    // Hash in P2bm replay order, including filenames. Reject a replaced
    // reference before decoding any of the responses.
    assert_eq!(format!("{:x}", hash.finalize()), "5c246570614b1c0e84e75b5ac678816218f7bb7ecad3aacbeb24ba6412ff4519");
    let mut totals = [0usize; 5];
    for (tag, name, bytes) in cases {
        let (mut app, ctx, original) = capture(match tag {
            "plain" => "clip",
            "duration" | "europe-1" => "europe",
            "cio-2" => "cio",
            other => other,
        });
        let reference: Value = serde_json::from_slice(&bytes).unwrap();
        let report = &reference["intervalReport"];
        let grouped = &report["gapGrouping"];
        assert_eq!(grouped["sourceSetSha256"], original["intervalReport"]["sourceSetSha256"]);
        assert_eq!(reference["view"], original["view"]);
        assert!(reference["tracks"] == original["tracks"]);
        let small = grouped.get("keepGapsAtMostNs").is_some();
        let ns = grouped[if small { "keepGapsAtMostNs" } else { "keepGapsAtLeastNs" }].as_str().unwrap().parse::<u128>().unwrap();
        let s = format!("{}.{:09}", ns / 1_000_000_000, ns % 1_000_000_000);
        publish(&mut app, original.clone());
        assert_eq!(app.timeline.view_status, "View recomputed");
        select(&mut app, &ctx, tag, small, &s);
        let mut verify = |app: &mut StkApp, label: &str, rows: &[Value], index: &Value| {
            app.timeline.check_group_projection(index);
            let groups = index["groups"].as_array().unwrap();
            let mut members = vec![];
            for (id, g) in groups.iter().enumerate() {
                for n in g["numbers"].as_array().unwrap() {
                    members.push((id + 1, n.as_u64().unwrap() as usize));
                }
            }
            let pages = members.len().div_ceil(6).max(1);
            totals[0] += 1;
            totals[1] += usize::from(members.is_empty());
            totals[2] += groups.len();
            totals[3] += members.len();
            totals[4] += pages;
            for page in 0..pages {
                let (ids, numbers): (Vec<_>, Vec<_>) = members.iter().copied().skip(page * 6).take(6).unzip();
                if let Some(&n) = numbers.first() {
                    let row = &rows[n - 1];
                    let mid = row["startMinutes"].as_f64().unwrap().midpoint(row["endMinutes"].as_f64().unwrap());
                    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":mid})).unwrap();
                }
                let f = frame_sized(app, &ctx, vec![], egui::vec2(1152., 920.));
                assert!(f.has(&format!("G × {}", groups.len())));
                assert!(f.has(&format!("{}/{} window(s)", members.len(), rows.len())));
                assert_eq!(visible(&f, '#'), numbers, "{name} {label} page {page}");
                assert_eq!(visible(&f, 'G'), ids, "{name} {label} page {page}");
            }
            println!(
                "GROUPS {name} {label} selected={} groups={} pages={pages} selected_ns={} gap_ns={}",
                members.len(),
                groups.len(),
                index["selectedNs"],
                index["bridgedNs"]
            );
        };
        let tracks = original["tracks"].as_array().unwrap();
        let first = original["view"]["selected"].as_u64().unwrap() as usize;
        for (i, track) in tracks.iter().cycle().skip(first).take(tracks.len()).enumerate() {
            if i > 0 {
                app.run_command("ui.timeline.next");
            }
            let digest = &track["stateContext"]["access"]["contextSha256"];
            let index = grouped["sources"].as_array().unwrap().iter().find(|v| v["contextSha256"] == *digest).unwrap();
            verify(&mut app, &format!("source-{}", index["source"]), track["windows"].as_array().unwrap(), index);
        }
        for lane in ["any", "all", "gaps", "coincidence"] {
            if grouped.get(lane).is_none() {
                assert_eq!(lane, "coincidence");
                continue;
            }
            app.run_command(&format!("ui.timeline.{lane}"));
            verify(&mut app, lane, report[lane]["windows"].as_array().unwrap(), &grouped[lane]);
        }
    }
    println!("TOTAL lanes={} empty={} groups={} selected={} pages={}", totals[0], totals[1], totals[2], totals[3], totals[4]);
    assert_eq!(totals, [334, 92, 621, 962, 394]);
}

#[test]
#[ignore = "requires Europe P2aw and IERS A"]
fn gap_interaction_cross_page_jump_and_stale_press() {
    let (mut app, ctx, data) = capture("europe");
    publish(&mut app, data.clone());
    let rows = data["intervalReport"]["any"]["windows"].as_array().unwrap();
    let mid = |i: usize| rows[i]["startMinutes"].as_f64().unwrap().midpoint(rows[i]["endMinutes"].as_f64().unwrap());
    let seek = |app: &mut StkApp, m| {
        app.engine.lock().unwrap().execute("time.set", &json!({"minutes":m})).unwrap();
    };
    let show = |app: &mut StkApp| frame_sized(app, &ctx, vec![], egui::vec2(1152., 920.));
    let press = |app: &mut StkApp, pos, down| {
        frame_sized(app, &ctx, vec![Event::PointerMoved(pos), button(pos, down)], egui::vec2(1152., 920.));
    };
    app.run_command("ui.timeline.any");
    app.run_command("ui.timeline.copy_intervals");
    let csv = show(&mut app).copied.unwrap();
    select(&mut app, &ctx, "europe", false, "5143.532409669");
    let end = rows[0]["endMinutes"].as_f64().unwrap();
    let start = rows[1]["startMinutes"].as_f64().unwrap();
    let gap = end.midpoint(start);
    seek(&mut app, gap);
    assert!(!app.timeline_command("bounds"));
    assert!(!app.range_command("mark_clip"));
    assert!(app.transport_command("ui.timeline.next_edge"));
    assert_eq!(app.engine.lock().unwrap().minutes, start);
    assert!(app.range_command("mark_clip"));
    app.run_command("ui.timeline.goto_out");
    assert_eq!(app.engine.lock().unwrap().minutes, rows[1]["endMinutes"].as_f64().unwrap());
    app.run_command("ui.timeline.copy_intervals");
    assert_eq!(show(&mut app).copied, Some(csv));
    seek(&mut app, mid(6));
    let last = show(&mut app);
    assert_eq!(visible(&last, '#'), [7]);
    let point = last.position("G1");
    press(&mut app, point, true);
    assert!(app.timeline_command("keep_gaps_at_most"));
    assert!(app.timeline_command("apply_duration"));
    press(&mut app, point, false);
    assert_eq!(app.engine.lock().unwrap().minutes, mid(6));
    assert_eq!(visible(&show(&mut app), 'G'), [7]);
    assert!(app.timeline_command("keep_gaps_at_least"));
    assert!(app.timeline_command("apply_duration"));
    for expected in ["G1", "Next page", "G1"] {
        let frame = show(&mut app);
        let pos = frame.position(expected);
        press(&mut app, pos, true);
        press(&mut app, pos, false);
        assert_eq!(app.engine.lock().unwrap().minutes, mid(0));
        let page = visible(&show(&mut app), '#');
        if expected == "Next page" {
            assert_eq!(page, [7]);
        } else {
            assert_eq!(page, [1, 2, 3, 4, 5, 6]);
        }
    }
    assert!(app.timeline_command("bounds"));
    assert!(show(&mut app).has("Window sources #1"));
}

#[test]
#[ignore = "requires the pinned P2aw ISS clip and IERS A"]
fn gap_interaction_narrow_inputs_cancellation_hidden_and_reset() {
    let (mut app, ctx, data) = capture("clip");
    publish(&mut app, data.clone());
    app.run_command("ui.timeline.all");
    let filter = frame(&mut app, &ctx, vec![]).position("Filter intervals");
    click(&mut app, &ctx, filter);
    let button = frame(&mut app, &ctx, vec![]).position("Keep gaps ≤ threshold");
    click(&mut app, &ctx, button);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("5143.532409668".into())]);
    for w in [320., 384., 460., 510., 576., 700., 800., 1152.] {
        let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(w, 920.));
        let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |root| {
            egui::CentralPanel::default().show(root, |ui| app.draw_timeline(ui));
        });
        output.textures_delta.clear();
        assert!(
            output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="5143.532409668"
                && screen.contains_rect(t.visual_bounding_rect()) && s.clip_rect.contains_rect(t.visual_bounding_rect()))),
            "threshold clipped at {w}"
        );
        for title in ["Keep gaps ≥ threshold", "Keep gaps ≤ threshold", "Clear interval filter", "Apply interval filter"] {
            assert!(
                icons::named_buttons(&output.platform_output).iter().any(|(name, r)| name.starts_with(title) && screen.contains_rect(*r)),
                "{title} outside {w}"
            );
        }
    }
    mark_key(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    assert!(frame(&mut app, &ctx, vec![]).has("G × 1"));
    app.run_command("ui.timeline.keep_gaps_at_least");
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::A, egui::Modifiers::COMMAND);
    frame(&mut app, &ctx, vec![Event::Paste("340282366920938463463374607431.7682114551".into())]);
    mark_key(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    let invalid = frame(&mut app, &ctx, vec![]);
    assert!(invalid.has("Invalid gap in seconds") && invalid.has("G × 1"));
    mark_key(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(frame(&mut app, &ctx, vec![]).has("≤ 5143.532409668 s"));
    let begin = data["intervalReport"]["any"]["windows"][0]["startMinutes"].as_f64().unwrap();
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":begin})).unwrap();
    assert_eq!(data["view"]["tracks"][1]["visible"], false);
    // The three visible sources all end together. The hidden source
    // begins earlier than that stop, so showing it changes the next edge.
    assert!(app.transport_command("ui.timeline.next_visible"));
    assert_eq!(app.engine.lock().unwrap().minutes, data["intervalReport"]["any"]["windows"][0]["endMinutes"].as_f64().unwrap());
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":begin})).unwrap();
    app.run_command("ui.timeline.show_all");
    assert!(app.transport_command("ui.timeline.next_visible"));
    assert_eq!(app.engine.lock().unwrap().minutes, data["tracks"][1]["windows"][0]["startMinutes"].as_f64().unwrap());
    mark_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::SHIFT);
    assert!(!frame(&mut app, &ctx, vec![]).has("G × "));
    select(&mut app, &ctx, "clip", false, "0");
    publish(&mut app, data);
    assert!(!frame(&mut app, &ctx, vec![]).has("G × "));
}
