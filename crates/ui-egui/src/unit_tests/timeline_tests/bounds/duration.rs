//! Interactions on independently pinned OEM and IERS results from P2aw.
use super::*;

#[test]
#[ignore = "requires the pinned P2aw ISS clip and IERS A"]
fn duration_control_follows_source_and_combined_rows() {
    let (mut app, ctx, data) = capture("clip");
    publish(&mut app, data);
    assert_eq!(app.timeline.view_status, "View recomputed");
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":818.5})).unwrap();
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::NONE);
    let drawer = frame(&mut app, &ctx, vec![]);
    assert!(drawer.has("Apply interval filter"));
    frame(&mut app, &ctx, vec![Event::Text("41.257781982".into())]);
    mark_key(&mut app, &ctx, egui::Key::Tab, egui::Modifiers::NONE);
    frame(&mut app, &ctx, vec![Event::Text("41.257781982".into())]);
    mark_key(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    let filtered = frame(&mut app, &ctx, vec![]);
    assert!(filtered.has("No duration match") && filtered.has("0/1"));
    assert!(!app.timeline_command("bounds") && !app.timeline_command("focus"));
    assert!(!app.range_command("mark_clip"));
    app.run_command("ui.timeline.next");
    assert!(app.timeline_command("bounds"));
    assert!(frame(&mut app, &ctx, vec![]).has("41257781982"));
    app.run_command("ui.timeline.intervals");
    app.run_command("ui.timeline.any");
    assert!(frame(&mut app, &ctx, vec![]).has("0/1"));
    assert!(!app.timeline_command("bounds"));
    app.run_command("ui.timeline.gaps");
    assert!(frame(&mut app, &ctx, vec![]).has("0/0"));
    app.run_command("ui.timeline.all");
    let exact = frame(&mut app, &ctx, vec![]);
    assert!(exact.has("1/1") && exact.has("Window sources #1"));
    let clear = exact.position("Clear interval filter");
    click(&mut app, &ctx, clear);
    app.run_command("ui.timeline.any");
    let reset = frame(&mut app, &ctx, vec![]);
    assert!(reset.has("Window sources #1") && !reset.has("No duration match"));
}

fn select_seconds(app: &mut StkApp, ctx: &egui::Context, lo: &str, hi: &str) {
    let view = frame(app, ctx, vec![]);
    click(app, ctx, view.position("Filter intervals"));
    frame(app, ctx, vec![]);
    if !lo.is_empty() {
        frame(app, ctx, vec![Event::Text(lo.into())]);
    }
    mark_key(app, ctx, egui::Key::Tab, egui::Modifiers::NONE);
    if !hi.is_empty() {
        frame(app, ctx, vec![Event::Text(hi.into())]);
    }
    let apply = frame(app, ctx, vec![]).position("Apply interval filter");
    click(app, ctx, apply);
}

#[test]
#[ignore = "requires P2aw CIO data, the original project and IERS A"]
fn duration_control_paging_boundary_seek_and_copy_follow_the_original_cio_rows() {
    let (mut app, ctx, data) = capture("cio");
    let raw = &data["intervalReport"]["gaps"]["windows"];
    let rows = raw.as_array().unwrap();
    let included = rows
        .iter()
        .filter(|w| {
            let ns = w["durationNs"].as_str().unwrap().parse::<u128>().unwrap();
            (600_000_000_000..=3_600_000_000_000).contains(&ns)
        })
        .collect::<Vec<_>>();
    assert_eq!((included.len(), rows.len()), (12, 19));
    publish(&mut app, data.clone());
    app.run_command("ui.timeline.gaps");
    app.run_command("ui.timeline.copy_intervals");
    let original = frame(&mut app, &ctx, vec![]).copied.unwrap();
    select_seconds(&mut app, &ctx, "600", "3600");
    // A seven-lane comparison plus all six table rows must fit the viewport.
    let frame = |app: &mut StkApp, ctx: &egui::Context, events| frame_sized(app, ctx, events, egui::vec2(1152., 810.));
    let at = |row: &Value| row["startMinutes"].as_f64().unwrap().midpoint(row["endMinutes"].as_f64().unwrap());
    let seek = |row: &Value| json!({"minutes":at(row)});
    app.engine.lock().unwrap().execute("time.set", &seek(included[5])).unwrap();
    let first = frame(&mut app, &ctx, vec![]);
    assert!(first.has("12/19") && first.has("1 / 2"));
    assert!(first.text.iter().any(|(s, _)| s == "#10"));
    assert!(!first.text.iter().any(|(s, _)| s == "#7"));
    let pos = first.position("#10");
    app.engine.lock().unwrap().execute("time.set", &seek(included[0])).unwrap();
    frame(&mut app, &ctx, vec![Event::PointerMoved(pos), button(pos, true)]);
    frame(&mut app, &ctx, vec![button(pos, false)]);
    assert_eq!(app.engine.lock().unwrap().minutes, at(&rows[9]));
    assert!(app.timeline_command("bounds"));
    let detail = frame(&mut app, &ctx, vec![]);
    assert!(detail.has("Window sources #10") && detail.has("1 / 2"));
    assert!(app.timeline_command("bounds"));
    app.engine.lock().unwrap().execute("time.set", &seek(&rows[7])).unwrap();
    assert!(!app.timeline_command("bounds"));
    assert!(app.transport_command("ui.timeline.next_edge"));
    assert_eq!(app.engine.lock().unwrap().minutes, rows[9]["startMinutes"].as_f64().unwrap());
    assert!(app.transport_command("ui.timeline.prev_edge"));
    assert_eq!(app.engine.lock().unwrap().minutes, rows[5]["endMinutes"].as_f64().unwrap());
    app.engine.lock().unwrap().execute("time.set", &seek(included[6])).unwrap();
    let second = frame(&mut app, &ctx, vec![]);
    assert!(second.has("2 / 2") && second.text.iter().any(|(s, _)| s == "#11"));
    app.run_command("ui.timeline.copy_intervals");
    assert_eq!(frame(&mut app, &ctx, vec![]).copied.as_deref(), Some(original.as_str()));
    mark_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::SHIFT);
    let cleared = frame(&mut app, &ctx, vec![]);
    assert!(!cleared.has("12/19") && cleared.has("2 / 4"));
    println!("CIO selected 12/19 gap rows, boundaries skip 7–9, CSV unchanged");
}

#[test]
#[ignore = "requires the original P2aw ISS clip and IERS A"]
fn duration_control_hidden_pin_does_not_supply_visible_edges_or_snap_targets() {
    let (mut app, ctx, data) = capture("clip");
    let w = &data["tracks"][1]["windows"][0];
    let start = w["startMinutes"].as_f64().unwrap();
    assert_eq!(data["view"]["tracks"][1]["visible"], false);
    publish(&mut app, data.clone());
    select_seconds(&mut app, &ctx, "", "41.257781982");
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":818.})).unwrap();
    assert!(!app.transport_command("ui.timeline.next_visible"));
    let tr = frame(&mut app, &ctx, vec![]).track;
    let left = tr.left() + tr.width() * 0.22 + 8.;
    let width = tr.right() - 8. - left;
    let drag = |app: &mut StkApp| {
        let a = egui::pos2(left + width * (start - 818.) as f32 + 2., tr.top() + 9.);
        let b = egui::pos2(left + width * 0.8, tr.top() + 9.);
        frame(
            app,
            &ctx,
            vec![
                Event::PointerMoved(a),
                Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::SHIFT },
            ],
        );
        frame(app, &ctx, vec![Event::PointerMoved(b)]);
        frame(app, &ctx, vec![button(b, false)]);
        app.run_command("ui.timeline.goto_in");
        app.engine.lock().unwrap().minutes
    };
    assert_ne!(drag(&mut app), start);
    app.run_command("ui.timeline.clear_range");
    app.run_command("ui.timeline.show_all");
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":818.})).unwrap();
    assert!(app.transport_command("ui.timeline.next_visible"));
    assert_eq!(app.engine.lock().unwrap().minutes, start);
    assert_eq!(drag(&mut app), start);
    app.run_command("ui.timeline.clear_range");
    app.run_command("ui.timeline.any");
    assert!(!app.transport_command("ui.timeline.next_edge"));
    app.run_command("ui.timeline.all");
    assert!(app.range_command("mark_clip"));
    app.run_command("ui.timeline.goto_in");
    assert_eq!(app.engine.lock().unwrap().minutes, start);
    publish(&mut app, data);
    assert!(!frame(&mut app, &ctx, vec![]).has("Clear interval filter"));
    select_seconds(&mut app, &ctx, "41.257781982", "");
    assert!(frame(&mut app, &ctx, vec![]).has("Clear interval filter"));
    app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":30.})).unwrap();
    assert!(!frame(&mut app, &ctx, vec![]).has("Clear interval filter"));
}

#[test]
#[ignore = "requires P2aw archived ISS inputs and projects, IERS A and CIO"]
fn duration_control_all_lanes_match_the_iss_endpoints_and_command_index() {
    let mut totals = [0; 4];
    for tag in ["clip", "first", "europe", "cio"] {
        let (mut app, ctx, data) = capture(tag);
        let inputs = data["tracks"].as_array().unwrap();
        let report = &data["intervalReport"];
        let first = if report["any"]["count"] == 0 { "gaps" } else { "any" };
        let reference = report[first]["windows"][0]["durationNs"].as_str().unwrap().parse::<u128>().unwrap();
        let lo = reference.to_string();
        let seconds = format!("{}.{:09}", reference / 1_000_000_000, reference % 1_000_000_000);
        let args = json!({"name":app.timeline.view_name,"anchorId":1,"minimumObjects":2,"minimumDurationNs":lo});
        let mut solved = app.engine.lock().unwrap().execute("timeline.compute", &args).unwrap();
        let selected = solved["intervalReport"].as_object_mut().unwrap().remove("durationSelection").unwrap();
        assert!(solved == data);
        publish(&mut app, solved);
        select_seconds(&mut app, &ctx, &seconds, "");
        let mut checked = [0; 4];
        let mut verify = |app: &mut StkApp, rows: &[Value], index: &Value, source: Option<&Value>| {
            let mut expected = Vec::new();
            for (i, w) in rows.iter().enumerate() {
                let width = if let Some(events) = source {
                    let epoch = |edge: &str| {
                        let t = &events[i][edge]["tai"]["estimate"];
                        i128::from(t["seconds"].as_i64().unwrap()) * 1_000_000_000 + i128::from(t["nanoseconds"].as_u64().unwrap())
                    };
                    epoch("stop") - epoch("start")
                } else {
                    let offset = |k: &str| w[k].as_str().unwrap().parse::<i128>().unwrap();
                    offset("endOffsetNs") - offset("startOffsetNs")
                };
                if u128::try_from(width).unwrap() >= reference {
                    expected.push(i + 1);
                }
            }
            assert_eq!(index["numbers"], json!(expected));
            checked[0] += 1;
            checked[1] += rows.len();
            checked[2] += expected.len();
            for page in 0..expected.len().div_ceil(6).max(1) {
                if let Some(&n) = expected.get(page * 6) {
                    let row = &rows[n - 1];
                    let mid = row["startMinutes"].as_f64().unwrap().midpoint(row["endMinutes"].as_f64().unwrap());
                    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":mid})).unwrap();
                }
                let f = frame_sized(app, &ctx, vec![], egui::vec2(1152., 920.));
                assert!(f.has(&format!("{}/{} window(s)", expected.len(), rows.len())), "{tag} {expected:?}");
                let shown = f
                    .text
                    .iter()
                    .filter(|(_, p)| p.y > f.track.bottom())
                    .filter_map(|(text, _)| text.strip_prefix('#')?.parse::<usize>().ok())
                    .collect::<Vec<_>>();
                assert_eq!(shown, expected.iter().copied().skip(6 * page).take(6).collect::<Vec<_>>(), "{tag} page {page}");
                checked[3] += 1;
            }
        };
        let first = data["view"]["selected"].as_u64().unwrap() as usize;
        for (i, track) in inputs.iter().cycle().skip(first).take(inputs.len()).enumerate() {
            if i > 0 {
                app.run_command("ui.timeline.next");
            }
            let access = &track["stateContext"]["access"];
            let index = selected["sources"].as_array().unwrap().iter().find(|s| s["contextSha256"] == access["contextSha256"]).unwrap();
            verify(&mut app, track["windows"].as_array().unwrap(), index, Some(&access["events"]));
        }
        for lane in ["any", "all", "coincidence", "gaps"] {
            app.run_command(&format!("ui.timeline.{lane}"));
            verify(&mut app, report[lane]["windows"].as_array().unwrap(), &selected[lane], None);
        }
        println!("DISPLAY {tag} minimum_ns={reference} lanes={} rows={} selected={} pages={}", checked[0], checked[1], checked[2], checked[3]);
        for (n, k) in totals.iter_mut().zip(checked) {
            *n += k;
        }
    }
    println!("DISPLAY totals {totals:?}");
}

#[test]
#[ignore = "requires P2aw clip project, original response and IERS A"]
fn duration_control_rejects_subnanosecond_edits_and_cancels_stale_clicks() {
    let (mut app, ctx, data) = capture("clip");
    publish(&mut app, data.clone());
    select_seconds(&mut app, &ctx, "", "41.257781981");
    app.run_command("ui.timeline.all");
    let empty = frame(&mut app, &ctx, vec![]);
    assert!(empty.has("No duration match") && empty.has("0/1"));
    mark_key(&mut app, &ctx, egui::Key::F, egui::Modifiers::NONE);
    frame(&mut app, &ctx, vec![Event::Text("41.2577819819".into())]);
    mark_key(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    let invalid = frame(&mut app, &ctx, vec![]);
    assert!(invalid.has("Invalid duration range") && invalid.has("0/1"));
    mark_key(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
    let restored = frame(&mut app, &ctx, vec![]);
    assert!(!restored.has("Invalid duration range") && restored.has("≤ 41.257781981 s"));
    app.run_command("ui.timeline.clear_duration");
    select_seconds(&mut app, &ctx, "", "41.257781982");
    let exact = frame(&mut app, &ctx, vec![]);
    assert!(exact.has("1/1"));
    let pos = exact.position("#1");
    let before = app.engine.lock().unwrap().minutes;
    frame(&mut app, &ctx, vec![Event::PointerMoved(pos), button(pos, true)]);
    app.run_command("ui.timeline.clear_duration");
    frame(&mut app, &ctx, vec![button(pos, false)]);
    assert_eq!(app.engine.lock().unwrap().minutes, before);
    click(&mut app, &ctx, pos);
    let w = &data["intervalReport"]["all"]["windows"][0];
    assert_eq!(app.engine.lock().unwrap().minutes, w["startMinutes"].as_f64().unwrap().midpoint(w["endMinutes"].as_f64().unwrap()));
}
