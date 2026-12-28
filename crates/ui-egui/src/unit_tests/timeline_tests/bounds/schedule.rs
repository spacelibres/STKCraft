//! Replay genuine ISS solves and the digest-bound P2bs Rust/MCP replies.
use super::*;

#[test]
#[ignore = "requires pinned P2aw Europe, STKCRAFT_WEB_CHECK and IERS A"]
fn shared_navigation_projects_pinned_iss_states_through_both_hosts() {
    use stkcraft_render::universe::{Camera3d, CameraButton, CameraInput, EarthViewport, WheelUnit};
    let (mut app, _, data) = capture("europe");
    publish(&mut app, data);
    app.view = View::Globe;
    let raw = std::fs::read(PathBuf::from(std::env::var_os("STKCRAFT_WEB_CHECK").unwrap()).join("europe.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&raw)), "ba3d896b3516aafb0b7f76d6e1948a3c39a521b43ff1b6430da2b153379a7a60");
    let source: Value = serde_json::from_slice(&raw).unwrap();
    let mut pairs = 0;
    let mut max_px = 0.0_f64;
    let mut max_km = 0.0_f64;
    let mut engine = app.engine.lock().unwrap();
    for frame in source["frames"].as_array().unwrap() {
        engine.execute("time.set", &json!({"minutes":frame["minutes"]})).unwrap();
        let world = app.world_for_view(&engine).unwrap();
        let earth = world.body("earth").unwrap();
        let mut native = Camera3d::default();
        native.focus("earth", &world).unwrap();
        native.set_reference(stkcraft_render::DisplayFrame::Itrf, &world).unwrap();
        for state in frame["states"].as_array().unwrap() {
            assert_eq!(state["epochTai"], json!(world.time.parts().unwrap()));
            assert_eq!(state["stateContext"]["dailyEop"]["sha256"], world.orientation.record()["dailyEop"]["sha256"]);
            assert_eq!(state["frame"], "bodyfixed");
            assert_eq!(state["unit"], "km");
            let point = Vec3::new(state["x"].as_f64().unwrap(), state["y"].as_f64().unwrap(), state["z"].as_f64().unwrap());
            let object = world.objects.iter().find(|o| o.id == state["name"].as_str().unwrap()).unwrap();
            let local = native.reference.transpose().mul_vec(object.position - earth.position);
            let diff = (point - local).norm();
            assert!(diff < 1e-6, "{diff} km at {} for {}", frame["minutes"], object.id);
            max_km = max_km.max(diff);
            for (width_pt, height_pt) in [(960, 540), (540, 960)] {
                let mut desktop = native.clone();
                let mut web = Camera3d::default();
                desktop.navigate(CameraInput::Aim { relative_km: local }).unwrap();
                web.navigate(CameraInput::Aim { relative_km: point }).unwrap();
                let drag = |button, dx_pt, dy_pt| CameraInput::Drag { button, dx_pt, dy_pt, width_pt, height_pt };
                for input in [
                    drag(CameraButton::Primary, 18., -21.),
                    drag(CameraButton::Secondary, 0., 80.),
                    drag(CameraButton::Middle, 30., 15.),
                    CameraInput::Wheel { unit: WheelUnit::Point, up: -100. },
                ] {
                    assert!(desktop.navigate(input).unwrap() && web.navigate(input).unwrap());
                    let view = desktop.view(&world, width_pt, height_pt).unwrap();
                    let (x, y, _) = view.project(object.position).unwrap();
                    let (u, v) = EarthViewport::from_fixed(&web, width_pt, height_pt).unwrap().anchor(point).unwrap();
                    let delta = (x - u * f64::from(width_pt)).hypot(y - v * f64::from(height_pt));
                    assert!(delta < 1e-6, "{delta} pixels at {} for {}", frame["minutes"], object.id);
                    max_px = max_px.max(delta);
                    pairs += 1;
                }
            }
        }
    }
    assert_eq!(pairs, 15 * 4 * 2 * 4);
    eprintln!("matched={pairs}, max_delta_px={max_px:e}, max_delta_km={max_km:e}");
}

#[test]
#[ignore = "requires pinned P2aw Europe and IERS A"]
fn shared_navigation_uses_the_iss_canvas_and_preserves_the_clock() {
    use egui::{Modifiers, PointerButton};
    let (mut app, ctx, data) = capture("europe");
    publish(&mut app, data);
    app.view = View::Globe;
    let draw = |app: &mut StkApp, events: Vec<Event>| {
        let rect = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1072., 990.));
        ctx.run_ui(egui::RawInput { screen_rect: Some(rect), events, ..Default::default() }, |ui| app.show(ui)).textures_delta.clear();
        assert_eq!(app.last_scene_rect, Some(rect));
    };
    let start = Pos2::new(552., 350.);
    draw(&mut app, vec![]);
    draw(&mut app, vec![Event::PointerMoved(start)]);
    let initial = app.universe.camera.clone();
    let state = |app: &StkApp| {
        let e = app.engine.lock().unwrap();
        (e.minutes, e.scene_revision().unwrap())
    };
    let before = state(&app);
    let drag = |app: &mut StkApp, button: PointerButton, dx, dy| {
        let press = |pos, pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        let end = start + egui::vec2(dx, dy);
        draw(app, vec![Event::PointerMoved(start), press(start, true)]);
        draw(app, vec![Event::PointerMoved(end)]);
        draw(app, vec![press(end, false)]);
    };
    drag(&mut app, PointerButton::Secondary, 0., 80.);
    assert!(app.universe.camera.distance_km < initial.distance_km, "dragging down must approach the target");
    assert_eq!(app.universe.camera.offset, initial.offset);
    drag(&mut app, PointerButton::Secondary, 0., -80.);
    assert!((app.universe.camera.distance_km - initial.distance_km).abs() < 1e-9);
    drag(&mut app, PointerButton::Primary, 30., -20.);
    assert_ne!(app.universe.camera.yaw, initial.yaw);
    drag(&mut app, PointerButton::Middle, 30., 15.);
    assert_ne!(app.universe.camera.offset, initial.offset);
    draw(&mut app, vec![Event::Key { key: egui::Key::Home, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    let c = &app.universe.camera;
    assert_eq!((c.distance_km, c.offset, c.yaw, c.pitch), (initial.distance_km, initial.offset, initial.yaw, initial.pitch));
    let wheel = |up, modifiers| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0., up),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers,
    };
    draw(&mut app, vec![Event::PointerMoved(start), wheel(100., Modifiers::CTRL)]);
    assert_eq!(app.universe.camera.distance_km, initial.distance_km);
    draw(&mut app, vec![wheel(100., Modifiers::NONE)]);
    let near = app.universe.camera.distance_km;
    assert!(near < initial.distance_km);
    app.run_command("ui.camera.further");
    assert!((app.universe.camera.distance_km - initial.distance_km).abs() < 1e-9);
    app.run_command("ui.camera.home");
    let click = |app: &mut StkApp, y| {
        let p = Pos2::new(1044., y);
        draw(app, vec![Event::PointerMoved(p)]);
        draw(app, vec![button(p, true)]);
        draw(app, vec![button(p, false)]);
    };
    click(&mut app, 457.);
    assert_eq!(app.universe.camera.distance_km, near);
    click(&mut app, 533.);
    assert_eq!(app.universe.camera.distance_km, initial.distance_km);
    app.run_command("ui.window.focus");
    draw(&mut app, vec![]);
    click(&mut app, 457.);
    assert_eq!(app.universe.camera.distance_km, initial.distance_km);
    assert_eq!(state(&app), before);
}

#[test]
#[ignore = "requires pinned P2aw Europe and IERS A"]
fn floating_timeline_drag_preserves_iss_camera_and_surface() {
    use stkcraft_render::workspace::Panel;
    let (mut app, ctx, data) = capture("europe");
    publish(&mut app, data);
    app.view = View::Globe;
    let surface = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1072., 990.));
    let draw = |app: &mut StkApp, events: Vec<Event>| {
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(surface), events, ..Default::default() }, |ui| app.show(ui));
        out.textures_delta.clear();
        assert_eq!(app.last_scene_rect, Some(surface));
        out.shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == "Timeline" => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
            .min_by(|a, b| a.y.total_cmp(&b.y))
    };
    draw(&mut app, vec![]);
    let start = draw(&mut app, vec![]).unwrap();
    let camera = |app: &StkApp| (app.universe.camera.yaw, app.universe.camera.pitch, app.universe.camera.distance_km);
    let before = camera(&app);
    draw(&mut app, vec![Event::PointerMoved(start), button(start, true)]);
    let end = start - egui::vec2(0., 76.);
    draw(&mut app, vec![Event::PointerMoved(end)]);
    draw(&mut app, vec![button(end, false)]);
    let moved = draw(&mut app, vec![]).unwrap();
    assert!((moved.y - end.y).abs() < 1., "{start:?} -> {moved:?}");
    assert_eq!(app.windows.front, Some(Panel::Timeline));
    draw(
        &mut app,
        vec![
            Event::PointerMoved(moved),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0., 3.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert_eq!(before, camera(&app));
    app.run_command("ui.window.focus");
    assert!(draw(&mut app, vec![]).is_none());
    app.run_command("ui.window.focus");
    draw(&mut app, vec![]);
    assert_eq!(draw(&mut app, vec![]), Some(moved));
}

#[test]
#[ignore = "requires pinned P2aw Europe and IERS A"]
fn extrema_tip_preserves_complete_tai_rows() {
    use crate::timeline::interval_tip;
    use stkcraft_engine::intervals::Span;
    let (_, _, data) = capture("europe");
    let mut spans: Vec<_> = data["intervalReport"]["any"]["windows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| Span {
            start_ns: v["startOffsetNs"].as_str().unwrap().parse().unwrap(),
            end_ns: v["endOffsetNs"].as_str().unwrap().parse().unwrap(),
            duration_ns: v["durationNs"].as_str().unwrap().parse().unwrap(),
        })
        .collect();
    let tip = interval_tip(&spans, Language::En).unwrap();
    for token in [
        "Complete list · 7",
        "35310123596191",
        "4748109741210",
        "30562013854981",
        "Longest #5",
        "Shortest #7",
        "434981689453",
        "Longest gap #1–2 · 5143532409668",
        "Shortest gap #5–6 · 5032191467286",
    ] {
        assert!(tip.contains(token), "{token}");
    }
    let zh = interval_tip(&spans, Language::ZhHans).unwrap();
    assert!(zh.contains("完整列表 · 7") && zh.contains("最短 #7") && zh.contains("最长 #5"));
    assert!(zh.contains("最长间隙 #1–2") && zh.contains("最短间隙 #5–6"));
    assert!(!interval_tip(&[], Language::En).unwrap().contains('#'));
    spans.reverse();
    assert!(interval_tip(&spans, Language::En).is_none());
}

#[test]
#[ignore = "requires P2aw Europe and matching IERS A"]
fn schedule_shortcuts_and_replacement() {
    let (mut app, ctx, data) = capture("europe");
    publish(&mut app, data.clone());
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::T, egui::Modifiers::NONE);
    let f = frame(&mut app, &ctx, vec![]);
    assert!(f.has("Apply time offset"), "T must open the fixed offset editor");
    assert!(f.has("Schedule"));
    publish(&mut app, data);
    assert!(!frame(&mut app, &ctx, vec![]).has("Apply time offset"));
}

#[test]
#[ignore = "requires P2aw Europe and matching IERS A"]
fn schedule_traces_success_rejection_and_no_raw_text() {
    #[derive(Default)]
    struct Audit(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Audit {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, v: Value) {
            if v["function"].as_str().is_some_and(|s| s.starts_with("ui::") && s.to_ascii_lowercase().contains("schedule")) {
                self.0.lock().unwrap().push(v);
            }
        }
    }
    let (mut app, ctx, data) = capture("europe");
    publish(&mut app, data);
    let audit = Arc::new(Audit::default());
    let _guard = stkcraft_trace::install(audit.clone());
    assert!(app.schedule_command("schedule"));
    assert!(app.schedule_command("schedule_seek"));
    frame(&mut app, &ctx, vec![]);
    app.timeline.check_invalid_view();
    app.timeline.schedule_draft("non-numeric-draft");
    assert!(!app.schedule_command("schedule_apply"));
    assert!(!app.schedule_command("unregistered-operation"));
    app.timeline.schedule_draft(&i128::MAX.to_string());
    assert!(!app.schedule_command("schedule_apply"));
    app.timeline.schedule_draft(&i128::MIN.to_string());
    assert!(app.schedule_command("schedule_apply"));
    assert!(!app.schedule_command("schedule_seek"));
    let data = audit.0.lock().unwrap();
    for name in [
        "ui::timeline::schedule::parse_offset",
        "ui::timeline::Schedule::derive",
        "ui::timeline::Schedule::paint",
        "ui::timeline::schedule::Item::target",
        "ui::schedule_command",
    ] {
        for error in [true, false] {
            assert!(data.iter().any(|v| v["function"] == name && v["error"] == error), "{name} {error}");
        }
    }
    for name in ["ui::timeline::schedule::Editor::controls", "ui::timeline::schedule::Item::tip", "ui::timeline::schedule::Item::reason"] {
        assert!(data.iter().any(|v| v["function"] == name && v["output"].is_object()));
    }
    let serialized = serde_json::to_string(&*data).unwrap();
    for private in ["non-numeric-draft", "unregistered-operation", "GRZL", "MATM"] {
        assert!(!serialized.contains(private));
    }
}

#[test]
#[ignore = "requires P2aw Europe and matching IERS A"]
fn schedule_rejects_overflow_stale_sources_and_invalid_edits() {
    let (mut app, ctx, data) = capture("europe");
    publish(&mut app, data.clone());
    app.run_command("ui.timeline.any");
    app.run_command("ui.timeline.copy_intervals");
    let csv = frame(&mut app, &ctx, vec![]).copied.unwrap();
    assert!(app.schedule_command("schedule"));
    app.timeline.schedule_draft("+1");
    assert!(app.schedule_command("schedule_apply"));
    let accepted = app.timeline.schedule_selection();
    assert_eq!(accepted.as_ref().unwrap().2, 1);
    for bad in ["", "--1", "1.0", "-0", "1e6", "01", "+0", " 1", &i128::MAX.to_string(), &format!("{}0", i128::MIN)] {
        app.timeline.schedule_draft(bad);
        assert!(!app.schedule_command("schedule_apply"));
        assert_eq!(app.timeline.schedule_selection(), accepted);
        assert!(frame(&mut app, &ctx, vec![]).has("Invalid offset"));
    }
    app.timeline.schedule_draft(&i128::MIN.to_string());
    assert!(app.schedule_command("schedule_apply"));
    assert!(app.schedule_command("schedule_origin_stop"));
    assert!(!app.schedule_command("schedule_seek"));
    assert!(frame(&mut app, &ctx, vec![]).has("Before period"));
    let before = app.timeline.schedule_selection();
    assert!(app.timeline_command("next"));
    assert!(app.timeline_command("visibility"));
    assert!(app.timeline_command("up") || app.timeline_command("down"));
    assert!(app.interval_command("difference"));
    app.run_command("ui.timeline.xor");
    assert!(app.timeline_command("first_intervals"));
    frame_sized(&mut app, &ctx, vec![], egui::vec2(1152., 980.));
    frame(&mut app, &ctx, vec![Event::Text("2".into())]);
    assert!(app.timeline_command("apply_duration"));
    app.run_command("ui.timeline.copy_intervals");
    assert_eq!(frame(&mut app, &ctx, vec![]).copied, Some(csv));
    assert!(app.schedule_command("schedule_apply"));
    assert_eq!(app.timeline.schedule_selection(), before);
    assert!(app.timeline_command("next") && app.timeline_command("remove"));
    assert_eq!(app.timeline.schedule_selection(), None);
    publish(&mut app, data.clone());
    assert!(app.schedule_command("schedule"));
    let w = &data["intervalReport"]["any"]["windows"][0];
    app.engine.lock().unwrap().execute("scenario.set", &json!({"startMinutes":w["startMinutes"],"stopMinutes":w["endMinutes"]})).unwrap();
    assert!(!app.schedule_command("schedule_origin_start"));
    assert!(!frame(&mut app, &ctx, vec![]).has("Apply time offset"));
    assert_eq!(app.timeline.schedule_selection(), None);
}

#[test]
#[ignore = "requires P2aw Europe and matching IERS A"]
fn schedule_controls_use_real_edges_with_one_clock() {
    use egui::{Key, Modifiers};
    let (mut app, ctx, data) = capture("europe");
    publish(&mut app, data.clone());
    let f = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, f.position("Fixed time offset"));
    for width in [320., 384., 410., 480., 520., 640., 800., 916., 1152., 1472.] {
        let size = egui::vec2(width, 1024.);
        let f = frame_sized(&mut app, &ctx, vec![], size);
        let mut buttons = vec![];
        for label in [
            "Next schedule source",
            "Apply time offset",
            "Previous schedule row",
            "Next schedule row",
            "Original start",
            "Original end",
            "Scheduled start",
        ] {
            let (_, r) = f.buttons.iter().find(|(s, _)| s.starts_with(label)).unwrap_or_else(|| panic!("missing {label} at {width}"));
            assert!(r.left() >= 0. && r.right() <= width && r.top() > 0. && r.bottom() <= f.track.top(), "{label} {r:?} {width}");
            assert!(buttons.iter().all(|other| !r.intersects(*other)), "{label} {r:?} {width}");
            buttons.push(*r);
        }
    }
    let time = |app: &StkApp| {
        let engine = app.engine.lock().unwrap();
        engine.current_epoch().unwrap().duration_since(engine.require_scenario().unwrap().epoch).unwrap().as_nanoseconds()
    };
    // Allow the layout to settle after the last width change.
    frame(&mut app, &ctx, vec![]);
    let f = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, f.position("Apply time offset") - egui::vec2(110., 0.));
    assert!(ctx.egui_wants_keyboard_input());
    mark_key(&mut app, &ctx, Key::A, Modifiers { ctrl: true, command: true, ..Default::default() });
    frame(&mut app, &ctx, vec![Event::Text("-1".into())]);
    mark_key(&mut app, &ctx, Key::Enter, Modifiers::NONE);
    assert_eq!(app.timeline.schedule_selection().unwrap().2, -1);
    mark_key(&mut app, &ctx, Key::K, Modifiers::ALT);
    assert_eq!(app.timeline.schedule_selection().unwrap().1, 1);
    mark_key(&mut app, &ctx, Key::I, Modifiers::ALT);
    let start = time(&app);
    mark_key(&mut app, &ctx, Key::O, Modifiers::ALT);
    let stop = time(&app);
    assert!(start < stop);
    mark_key(&mut app, &ctx, Key::T, Modifiers::SHIFT);
    assert_eq!(time(&app), start - 1);
    mark_key(&mut app, &ctx, Key::J, Modifiers::ALT);
    assert_eq!(app.timeline.schedule_selection().unwrap().1, 0);
    let f = frame(&mut app, &ctx, vec![]);
    let (a, b) = app.engine.lock().unwrap().require_scenario().unwrap().analysis_minutes().unwrap();
    let center = stkcraft_time::TimeSpan::from_nanoseconds(start.midpoint(stop) - 1).seconds_f64() / 60.;
    let left = f.track.left() + 188. + 8.;
    let x = left + ((center - a) / (b - a)) as f32 * (f.track.right() - 8. - left);
    let (_, label) = f.text.iter().find(|(s, _)| s.starts_with("Schedule · L")).unwrap();
    click(&mut app, &ctx, egui::pos2(x, label.y));
    assert_eq!(app.timeline.schedule_selection().unwrap().1, 1);
    assert!((start..stop).contains(&time(&app)));
    let pos = frame(&mut app, &ctx, vec![]).position("Scheduled start");
    let old = time(&app);
    frame(&mut app, &ctx, vec![Event::PointerMoved(pos), button(pos, true)]);
    assert!(app.schedule_command("schedule_source"));
    frame(&mut app, &ctx, vec![button(pos, false)]);
    assert_eq!(time(&app), old, "a pending click must not target the new source");
    mark_key(&mut app, &ctx, Key::T, Modifiers::ALT);
    assert_eq!(app.timeline.schedule_selection().unwrap().0, 3);
    mark_key(&mut app, &ctx, Key::T, Modifiers::NONE);
    assert!(app.timeline.schedule_selection().is_none());
}

#[test]
fn no_unbound_schedule_with_missing_scenario() {
    let mut app = StkApp::new(Arc::new(Mutex::new(Engine::new())));
    for op in [
        "schedule",
        "schedule_source",
        "schedule_apply",
        "schedule_prev",
        "schedule_next",
        "schedule_origin_start",
        "schedule_origin_stop",
        "schedule_seek",
    ] {
        assert!(!app.schedule_command(op));
    }
    assert_eq!(app.timeline.schedule_selection(), None);
}

#[test]
#[ignore = "requires 95 P2bs offset responses and the original P2aw ISS projects, IERS A and CIO"]
fn schedule_matches_all_pinned_iss_archives() {
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2BS_DIR").unwrap());
    let mut hash = Sha256::new();
    let mut cases = Vec::new();
    for tag in ["clip", "plain", "first", "europe", "cio"] {
        for n in 1..=if tag == "cio" { 3 } else { 4 } {
            for index in 0..5 {
                let name = format!("{tag}-{n}-{index}.json");
                let bytes = std::fs::read(root.join(&name)).unwrap();
                hash.update(name.as_bytes());
                hash.update(Sha256::digest(&bytes));
                cases.push((tag, n, bytes));
            }
        }
    }
    assert_eq!(format!("{:x}", hash.finalize()), "0c554e5f150c81f8be67d00684c316dca26b9a7ef25f84a047f153b915ef4995");
    let mut totals = [0usize; 5];
    for tag in ["clip", "plain", "first", "europe", "cio"] {
        let (mut app, ctx, base) = capture(if tag == "plain" { "clip" } else { tag });
        publish(&mut app, base.clone());
        assert!(app.schedule_command("schedule"));
        for (_, n, bytes) in cases.iter().filter(|(t, _, _)| *t == tag) {
            let archive: Value = serde_json::from_slice(bytes).unwrap();
            assert!(base["tracks"] == archive["tracks"]);
            assert_eq!(base["view"], archive["view"]);
            let report = &archive["intervalReport"];
            let v = &report["fixedTimeOffset"];
            if app.timeline.schedule_selection().unwrap().0 != *n {
                assert!(app.schedule_command("schedule_source"));
            }
            app.timeline.schedule_draft(v["timeOffsetNs"].as_str().unwrap());
            assert!(app.schedule_command("schedule_apply"), "{tag} {n}");
            app.timeline.verify_schedule(report);
            let f = frame_sized(&mut app, &ctx, vec![], egui::vec2(1152., 1024.));
            assert!(f.has("Schedule"));
            let rows = v["rows"].as_array().unwrap();
            totals[0] += 1;
            totals[1] += usize::from(rows.is_empty());
            if rows.is_empty() {
                assert!(f.has("No source windows"));
                assert!(!app.schedule_command("schedule_seek") && !app.schedule_command("schedule_origin_start"));
            }
            for _ in 0..app.timeline.schedule_selection().unwrap().1 {
                assert!(app.schedule_command("schedule_prev"));
            }
            assert!(!app.schedule_command("schedule_prev"));
            for (k, r) in rows.iter().enumerate() {
                if k > 0 {
                    assert!(app.schedule_command("schedule_next"));
                }
                assert_eq!(app.timeline.schedule_selection().unwrap().1, k);
                totals[2] += 1;
                for (key, op) in [("sourceStartChange", "schedule_origin_start"), ("sourceStopChange", "schedule_origin_stop")] {
                    let index = r[key].as_u64().unwrap() as usize;
                    let expected = &report["transitions"]["changes"][index - 1]["offsetNs"];
                    assert!(app.schedule_command(op));
                    let engine = app.engine.lock().unwrap();
                    let delta = engine.current_epoch().unwrap().duration_since(engine.require_scenario().unwrap().epoch).unwrap().as_nanoseconds();
                    assert_eq!(delta.to_string(), *expected);
                }
                let before = app.engine.lock().unwrap().minutes;
                if r["window"].is_null() {
                    totals[3] += 1;
                    assert!(!app.schedule_command("schedule_seek"));
                    assert_eq!(before, app.engine.lock().unwrap().minutes);
                } else {
                    totals[4] += 1;
                    assert!(app.schedule_command("schedule_seek"));
                    let engine = app.engine.lock().unwrap();
                    let delta = engine.current_epoch().unwrap().duration_since(engine.require_scenario().unwrap().epoch).unwrap().as_nanoseconds();
                    assert_eq!(delta.to_string(), r["window"]["startOffsetNs"]);
                }
            }
            assert!(!app.schedule_command("schedule_next"));
        }
    }
    println!("verified [archives,empty,original,excluded,retained] {totals:?}");
    assert_eq!(totals, [95, 20, 260, 104, 156]);
}
