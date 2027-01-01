//! Pointer events drive the same widgets and command registry as the desktop.
use super::*;
use egui::{Event, Pos2};

#[cfg(not(target_arch = "wasm32"))]
#[path = "timeline_tests/bounds.rs"]
mod bounds;

#[test]
#[cfg(not(target_arch = "wasm32"))]
#[ignore = "requires pinned STKCRAFT_ISS_PROJECT, STKCRAFT_IERS_A and STKCRAFT_CIO_DIR"]
fn oem_orbit_identity_and_projected_labels_are_legible() {
    let mut engine = Engine::new();
    let project = std::env::var("STKCRAFT_ISS_PROJECT").unwrap();
    engine.execute("scenario.load", &json!({"path":project})).unwrap();
    engine
        .execute(
            "eop.load",
            &json!({"path":std::env::var("STKCRAFT_IERS_A").unwrap(),"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961"}),
        )
        .unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    app.view = View::Orbit2d;
    let ctx = egui::Context::default();
    install_appearance(&ctx);
    {
        let e = shared.lock().unwrap();
        let scene = e.scenario.as_ref().unwrap();
        app.remember_object(scene, scene.object("ISS").unwrap());
    }
    let props = panel(&mut app, &ctx, StkApp::draw_properties, vec![]);
    assert!(props.has("OEM") && !props.has("TLE"));
    assert!(props.has("d520a15e974a"));
    app.refresh_spice_positions();
    let mut out = ctx
        .run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(768., 320.))), ..Default::default() }, |ui| {
            app.draw_orbit2d_canvas(ui)
        });
    out.textures_delta.clear();
    let labels = out
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            egui::Shape::Text(t) if ["ISS", "YARL", "GRZL", "GODL", "Earth", "Moon"].contains(&t.galley.text()) => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(labels.len(), 6);
    for (i, l) in labels.iter().enumerate() {
        assert!(labels.iter().skip(i + 1).all(|r| !l.intersects(*r)));
    }
}

#[test]
fn workspace_floats_the_clock_and_tree_over_the_full_canvas() {
    for (width, height, lang) in [(960., 684., Language::En), (1472., 912., Language::ZhHans)] {
        let (mut app, ctx) = fixture();
        app.language = lang;
        app.view = View::Orbit2d;
        app.windows.tree = true;
        install_appearance(&ctx);
        ctx.enable_accesskit();
        for pass in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(width, height))), ..Default::default() },
                |root| app.show(root),
            );
            output.textures_delta.clear();
            if pass < 2 {
                continue;
            }
            let labels = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((t.galley.text(), egui::Rect::from_min_size(t.pos, t.galley.size()))),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let find = |s: &str| labels.iter().find(|(text, _)| *text == s).unwrap_or_else(|| panic!("missing {s}: {labels:?}")).1;
            let clock = find(lang.t("Timeline"));
            assert!(
                !labels.iter().any(|(text, _)| *text == lang.t("Reset time") || *text == lang.t("Play backward") || *text == lang.t("Fit timeline")),
                "toolbar labels still occupy space"
            );
            let access =
                icons::named_buttons(&output.platform_output).into_iter().find(|(s, b)| s == lang.t("Access") && b.top() > clock.bottom()).unwrap().1;
            assert!(access.top() > clock.bottom(), "clock and actions on same line at {width}");
            assert!(clock.top() > height * 0.50, "empty timeline crowds out the canvas");
            let tree = find(lang.t("Scenario tree"));
            let canvas = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.fill == Tokens::get().canvas => Some(r.rect),
                    _ => None,
                })
                .max_by(|a, b| a.area().total_cmp(&b.area()))
                .unwrap();
            assert_eq!(canvas, egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(width, height)));
            assert!(canvas.contains_rect(tree) && canvas.contains_rect(clock));
            assert!(tree.bottom() < clock.top(), "window titles must remain reachable");
        }
    }
}

struct Frame {
    buttons: Vec<(String, egui::Rect)>,
    points: Vec<Pos2>,
    copied: Option<String>,
    text: Vec<(String, Pos2)>,
    track: egui::Rect,
    canvas: egui::Rect,
}

impl Frame {
    fn position(&self, label: &str) -> Pos2 {
        self.text
            .iter()
            .rev()
            .find(|(s, _)| s == label)
            .map(|(_, p)| *p)
            .or_else(|| self.buttons.iter().find(|(s, _)| s == label || s.starts_with(&format!("{label} · "))).map(|(_, b)| b.center()))
            .unwrap_or_else(|| panic!("missing {label}, buttons {:?}", self.buttons))
    }

    fn has(&self, fragment: &str) -> bool {
        self.text.iter().any(|(s, _)| s.contains(fragment)) || self.buttons.iter().any(|(s, _)| s.contains(fragment))
    }
}

fn frame(app: &mut StkApp, ctx: &egui::Context, events: Vec<Event>) -> Frame {
    frame_sized(app, ctx, events, egui::vec2(850., 600.))
}

fn frame_sized(app: &mut StkApp, ctx: &egui::Context, events: Vec<Event>, size: egui::Vec2) -> Frame {
    ctx.enable_accesskit();
    let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, size));
    let mut output = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |root| {
        egui::CentralPanel::default().show(root, |ui| app.draw_timeline(ui));
    });
    output.textures_delta.clear();
    let buttons = icons::named_buttons(&output.platform_output);
    let copied = output.platform_output.commands.into_iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(text) => Some(text),
        _ => None,
    });
    let mut data = Frame { buttons, points: vec![], copied, text: vec![], track: egui::Rect::NOTHING, canvas: egui::Rect::NOTHING };
    for shape in output.shapes {
        match shape.shape {
            egui::Shape::Circle(c) => data.points.push(c.center),
            egui::Shape::Text(t) => data.text.push((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5)),
            egui::Shape::Rect(r) if r.fill == Tokens::get().track && r.rect.height() >= 77.0 => data.track = r.rect,
            _ => {}
        }
    }
    data
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

fn click(app: &mut StkApp, ctx: &egui::Context, pos: Pos2) {
    frame(app, ctx, vec![Event::PointerMoved(pos), button(pos, true)]);
    frame(app, ctx, vec![button(pos, false)]);
}

fn fixture() -> (StkApp, egui::Context) {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &json!({})).unwrap();
    let scenario = engine.require_scenario_mut().unwrap();
    scenario.start = scenario.time_at(-0.125).unwrap();
    scenario.stop = scenario.time_at(0.125).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared);
    app.language = Language::En;
    app.access_from = Some("Goldstone".into());
    app.access_to = Some("ISS (ZARYA)".into());
    app.windows.timeline = true;
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    (app, ctx)
}

// Software fixtures only. No numerical accuracy claim is based on these short intervals.
fn install(app: &mut StkApp, windows: &[(f64, f64)]) {
    let revision = app.engine.lock().unwrap().scene_revision().unwrap();
    let rows: Vec<_> = windows.iter().map(|&(a, b)| json!({"startMinutes":a,"endMinutes":b})).collect();
    app.finish_access(
        app.access_from.clone().unwrap(),
        app.access_to.clone().unwrap(),
        app.access_constraints(),
        Ok((json!({"windows":rows}), revision)),
    );
}

// This short signed clock is an interaction fixture only. The ignored ISS
// replay below checks the same actions against digest-pinned OEM results.
fn mark_key(app: &mut StkApp, ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers) {
    for pressed in [true, false] {
        frame(app, ctx, vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
    }
}

#[test]
fn daily_eop_station_report_is_usable_without_the_table() {
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"ILRS"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2026-10-29T00:00:00Z"})).unwrap();
    for (name, lat, lon, height) in [("GODL", 39.0206, -76.8277, 0.019184), ("GRZL", 47.0671, 15.4933, 0.5394)] {
        engine.execute("object.create.facility", &json!({"name":name,"body":"earth","lat":lat,"lon":lon,"height":height})).unwrap();
    }
    let scene = engine.require_scenario_mut().unwrap();
    scene.start = scene.epoch;
    scene.stop = scene.time_at(1.).unwrap();
    let mut doc: serde_json::Value = serde_json::from_slice(&scene.to_json_bytes().unwrap()).unwrap();
    doc["finals2000a"] = json!({"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":false});
    engine.scenario = Some(Scenario::from_json_bytes(&serde_json::to_vec(&doc).unwrap()).unwrap());
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.language = Language::En;
    app.report_kind = "access".into();
    app.report_use_access = false;
    app.report_format = "csv".into();
    app.report_target = "GODL".into();
    app.report_access_to = "GRZL".into();
    app.generate_report();
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.contains("used=false"), "{}", app.report_status);
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| app.draw_access_report_rows(ui));
    });
    output.textures_delta.clear();
    assert!(output.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("EOP · Not used"))));
    let mut reply = app.engine.lock().unwrap().execute("report.preview", &json!({"kind":"access","from":"GODL","to":"GRZL","format":"csv"})).unwrap();
    let (result, revision) = {
        let mut engine = app.engine.lock().unwrap();
        let value = engine.execute("access.compute", &json!({"from":"GODL","to":"GRZL","constraints":["los"]})).unwrap();
        (value, engine.scene_revision().unwrap())
    };
    let filters = stkcraft_scenario::timeline::TrackFilters { los: true, ..Default::default() };
    let run = AccessRun::from_result("GODL".into(), "GRZL".into(), filters, revision, result).unwrap();
    assert!(run.overlay.windows.is_empty());
    assert_eq!(run.duration_minutes.to_bits(), 0.0_f64.to_bits());
    // A missing table cannot support an affirmative claim of EOP usage.
    reply["stateContext"]["dailyEop"]["used"] = json!(true);
    assert!(crate::analysis::AccessPreview::read(&mut reply).is_none());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
#[ignore = "requires pinned STKCRAFT_ISS_PROJECT, STKCRAFT_IERS_A and STKCRAFT_CIO_DIR"]
fn rotation_selector_marks_policy_edits_and_updates_the_reference_lane() {
    let mut engine = Engine::new();
    let project = std::env::var("STKCRAFT_ISS_PROJECT").unwrap();
    engine.execute("scenario.load", &json!({"path":project})).unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.language = Language::En;
    app.windows.timeline = true;
    let ctx = egui::Context::default();
    let panel = |app: &mut StkApp, events: Vec<Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(320., 560.))), events, ..Default::default() },
            |root| {
                egui::CentralPanel::default().show(root, |ui| app.draw_daily_eop(ui));
            },
        );
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .find_map(|s| match s.shape {
                egui::Shape::Text(t) if t.galley.text() == "IERS 2010 · CIO" => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
            .unwrap()
    };
    let p = panel(&mut app, vec![]);
    panel(&mut app, vec![Event::PointerMoved(p), button(p, true)]);
    panel(&mut app, vec![button(p, false)]);
    assert!(!app.eop_input.cio);
    let dir = std::path::PathBuf::from(std::env::var_os("STKCRAFT_CIO_DIR").unwrap());
    app.engine.lock().unwrap().bind_cio_directory(&dir).unwrap();
    let p = panel(&mut app, vec![]);
    panel(&mut app, vec![Event::PointerMoved(p), button(p, true)]);
    panel(&mut app, vec![button(p, false)]);
    assert!(app.eop_input.cio);
    app.eop_input.path = std::env::var("STKCRAFT_IERS_A").unwrap();
    app.dirty = false;
    app.apply_daily_eop();
    assert!(!app.dirty);
    app.eop_input.replace = true;
    app.apply_daily_eop();
    assert!(app.dirty);
    assert!(frame(&mut app, &ctx, vec![]).has("IERS A  ·  CIO"));
    app.sync_engine_display();
    assert!(app.eop_summary.contains("IERS A · CIO"));
    app.engine.lock().unwrap().execute("edit.undo", &json!({})).unwrap();
    assert!(!frame(&mut app, &ctx, vec![]).has("IERS A  ·  CIO"));
    app.sync_engine_display();
    assert!(!app.eop_summary.contains("CIO"));
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn timeline_daily_eop_reference_follows_real_prediction_boundary() {
    let (mut app, ctx) = fixture();
    let mut args =
        json!({"path":std::env::var("STKCRAFT_IERS_A").unwrap(),"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961"});
    {
        let mut engine = app.engine.lock().unwrap();
        engine.execute("scenario.set", &json!({"epoch":"2026-10-29T00:00:00Z"})).unwrap();
        let scene = engine.require_scenario_mut().unwrap();
        scene.start = scene.time_at(-1440.).unwrap();
        scene.stop = scene.time_at(1440.).unwrap();
        engine.execute("eop.load", &args).unwrap();
        let scene = engine.require_scenario().unwrap();
        let at = scene.orientation_at(scene.epoch).unwrap();
        assert!(export_scene_labels(Language::En, &[], "provided", Some(&at))[0].contains("2026-10-29 00:00:00 UTC  |  xp/yp + UT1  I · Bulletin A"));
        assert!(scene.orientation_at(scene.time_at(0.5 / 60.).unwrap()).is_err());
    }
    app.sync_engine_display();
    assert!(app.eop_summary.contains("IERS A"));
    let screen = frame(&mut app, &ctx, vec![]);
    assert!(screen.has("IERS A") && screen.has("I · Bulletin A") && screen.has("P · Blocked"));
    let i = screen.position("I · Bulletin A");
    let p = screen.position("P · Blocked");
    assert!(i.x < p.x && i.y == p.y && i.y > screen.position("Scenario").y);
    args["replace"] = json!(true);
    args["allowPredicted"] = json!(true);
    app.engine.lock().unwrap().execute("eop.load", &args).unwrap();
    let allowed = frame(&mut app, &ctx, vec![]);
    assert!(allowed.has("P · Predicted") && !allowed.has("P · Blocked"));
    click(&mut app, &ctx, allowed.position("P · Predicted"));
    assert!(app.engine.lock().unwrap().minutes > 0.);
    {
        let mut engine = app.engine.lock().unwrap();
        let scene = engine.require_scenario().unwrap();
        let point = scene.orientation_at(scene.time_at(0.5 / 60.).unwrap()).unwrap();
        let prediction = export_scene_labels(Language::ZhHans, &[], "provided", Some(&point));
        assert!(prediction[0].contains("00:00:00.500 UTC") && prediction[0].contains(Language::ZhHans.t("P · Predicted")));
        let bytes = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        engine.scenario = Some(Scenario::from_json_bytes(&bytes).unwrap());
    }
    assert!(frame(&mut app, &ctx, vec![]).has("EOP · Rebind file"));
    app.dirty = false;
    app.apply_daily_eop();
    assert!(!app.dirty);
    let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| app.draw_kernels(ui));
    });
    output.textures_delta.clear();
    app.eop_input.revision = app.engine.lock().unwrap().scene_revision();
    app.eop_input.path = args["path"].as_str().unwrap().into();
    app.eop_input.predictions = true;
    app.eop_input.digest = "0".repeat(64);
    app.apply_daily_eop();
    assert!(!app.dirty);
    app.eop_input.digest = args["sha256"].as_str().unwrap().into();
    app.apply_daily_eop();
    assert!(!app.dirty && app.eop_input.path.is_empty());
    assert!(frame(&mut app, &ctx, vec![]).has("P · Predicted"));
}

#[test]
fn timeline_marks_resize_preserves_opposite_edge_and_does_not_change_time() {
    let (mut app, ctx) = fixture();
    let span = (-0.06251234567, 0.06251234567);
    install(&mut app, &[span]);
    frame(&mut app, &ctx, vec![]);
    app.run_command("ui.timeline.mark_clip");
    let screen = frame(&mut app, &ctx, vec![]);
    let x0 = screen.track.left() + screen.track.width() * 0.22 + 8.;
    let point = |f: f32| egui::pos2(x0 + (screen.track.right() - 8. - x0) * f, screen.track.top() + 22.);
    let (a, b) = (point(0.75), point(0.625));
    frame(&mut app, &ctx, vec![Event::PointerMoved(a), button(a, true)]);
    frame(&mut app, &ctx, vec![Event::PointerMoved(b)]);
    frame(&mut app, &ctx, vec![button(b, false)]);
    assert_eq!(app.engine.lock().unwrap().minutes, 0.);
    app.run_command("ui.timeline.goto_in");
    assert_eq!(app.engine.lock().unwrap().minutes, span.0);
    app.run_command("ui.timeline.goto_out");
    assert!((app.engine.lock().unwrap().minutes - 0.03125).abs() < 1e-7);
    let row = app.access_run.as_ref().unwrap();
    assert_eq!(row.overlay.windows, [span]);
}

#[test]
fn timeline_marks_rejects_collapsed_epochs_and_modified_shortcuts() {
    let (mut app, ctx) = fixture();
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::I, egui::Modifiers::CTRL);
    assert!(!app.range_command("goto_in"));
    assert!(app.range_command("mark_in"));
    app.engine.lock().unwrap().minutes = 1e-13;
    assert!(!app.range_command("mark_out"));
    assert!(!app.range_command("loop_range"));
    app.engine.lock().unwrap().minutes = 0.25;
    assert!(!app.range_command("mark_out"));
    app.engine.lock().unwrap().minutes = 0.125;
    assert!(app.range_command("mark_out"));
    assert!(app.range_command("loop_range"));
    app.advance(f64::NAN);
    assert_eq!(app.engine.lock().unwrap().minutes, 0.);
    assert!(!app.playing);
}

#[test]
fn timeline_marks_text_focus_and_replaced_inputs_do_not_capture_shortcuts() {
    let (mut app, ctx) = fixture();
    frame(&mut app, &ctx, vec![]);
    app.run_command("ui.timeline.views");
    app.timeline.view_name = "Editing".into();
    let editor = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, editor.position("Editing"));
    assert!(ctx.egui_wants_keyboard_input());
    mark_key(&mut app, &ctx, egui::Key::I, egui::Modifiers::NONE);
    assert!(!app.range_command("goto_in"));
    app.engine.lock().unwrap().execute("scenario.demo", &json!({})).unwrap();
    // A release against an older rendered scene must not mark the new clock.
    assert!(!app.range_command("mark_in"));
    frame(&mut app, &ctx, vec![]);
    assert!(!app.range_command("goto_in"));
}

#[test]
fn timeline_marks_keyboard_restricts_playback_and_restores_scenario() {
    let (mut app, ctx) = fixture();
    frame(&mut app, &ctx, vec![]);
    let shared = app.engine.clone();
    let before = shared.lock().unwrap().scene_revision();
    let at = |m: f64| {
        shared.lock().unwrap().execute("time.set", &json!({"minutes":m})).unwrap();
    };
    let time = || shared.lock().unwrap().minutes;
    at(-0.0625);
    mark_key(&mut app, &ctx, egui::Key::I, egui::Modifiers::NONE);
    at(0.03125);
    mark_key(&mut app, &ctx, egui::Key::O, egui::Modifiers::NONE);
    app.run_command("ui.timeline.loop_range");
    assert!(app.playing);
    assert_eq!(time(), -0.0625);
    app.speed = 1.0;
    app.advance(6.0);
    assert!((time() + 0.05625).abs() < 1e-15);
    mark_key(&mut app, &ctx, egui::Key::O, egui::Modifiers::SHIFT);
    assert_eq!(time(), 0.03125);
    assert!(!app.playing);
    at(0.0625);
    app.run_command("ui.timeline.mark_in");
    mark_key(&mut app, &ctx, egui::Key::I, egui::Modifiers::SHIFT);
    assert_eq!(time(), -0.0625, "invalid order must retain the last good marks");
    app.run_command("ui.timeline.fit_range");
    assert!(frame(&mut app, &ctx, vec![]).has("2×"));
    app.run_command("ui.timeline.clear_range");
    app.advance(6.0);
    assert!((time() - 0.0375).abs() < 1e-15);
    assert_eq!(before, shared.lock().unwrap().scene_revision());
}

#[test]
fn timeline_marks_clip_copies_original_endpoints_across_track_changes() {
    let (mut app, ctx) = fixture();
    let span = (-0.03823456789, 0.0765432198);
    install(&mut app, &[span]);
    frame(&mut app, &ctx, vec![]);
    app.run_command("ui.timeline.pin");
    mark_key(&mut app, &ctx, egui::Key::X, egui::Modifiers::NONE);
    // Hiding a track must not discard its marked endpoints.
    app.run_command("ui.timeline.visibility");
    app.run_command("ui.timeline.goto_in");
    assert_eq!(app.engine.lock().unwrap().minutes, span.0);
    app.run_command("ui.timeline.goto_out");
    assert_eq!(app.engine.lock().unwrap().minutes, span.1);
    app.run_command("ui.timeline.loop_range");
    assert!(app.playing);
    app.run_command("ui.window.time");
    assert!(!app.playing);
    app.run_command("ui.window.time");
    app.run_command("ui.timeline.loop_range");
    assert!(app.playing);
    app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":22.})).unwrap();
    let before = app.engine.lock().unwrap().minutes;
    app.advance(1.0);
    assert_eq!(app.engine.lock().unwrap().minutes, before);
    assert!(!app.playing);
    frame(&mut app, &ctx, vec![]);
    app.run_command("ui.timeline.goto_out");
    assert_eq!(app.engine.lock().unwrap().minutes, before);
}

#[test]
fn timeline_marks_drag_snaps_without_scrubbing_and_rejects_replacement() {
    let (mut app, ctx) = fixture();
    let span = (-0.06251234567, 0.06251234567);
    install(&mut app, &[span]);
    let screen = frame(&mut app, &ctx, vec![]);
    let x0 = screen.track.left() + screen.track.width() * 0.22 + 8.;
    let point = |f: f32| egui::pos2(x0 + (screen.track.right() - 8. - x0) * f, screen.track.top() + 10.);
    let down = |p| Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::SHIFT };
    let (a, b) = (point(0.75), point(0.25));
    frame(&mut app, &ctx, vec![Event::PointerMoved(a), down(a)]);
    frame(&mut app, &ctx, vec![Event::PointerMoved(b)]);
    frame(&mut app, &ctx, vec![button(b, false)]);
    assert_eq!(app.engine.lock().unwrap().minutes, 0.);
    for (id, want) in [("ui.timeline.goto_in", span.0), ("ui.timeline.goto_out", span.1)] {
        app.run_command(id);
        assert_eq!(app.engine.lock().unwrap().minutes, want);
    }
    frame(&mut app, &ctx, vec![Event::PointerMoved(a), down(a)]);
    frame(&mut app, &ctx, vec![Event::PointerMoved(b)]);
    app.engine.lock().unwrap().execute("scenario.demo", &json!({})).unwrap();
    let before = app.engine.lock().unwrap().minutes;
    frame(&mut app, &ctx, vec![button(b, false)]);
    app.run_command("ui.timeline.goto_in");
    assert_eq!(app.engine.lock().unwrap().minutes, before);
    assert!(!app.playing);
}

#[test]
fn timeline_distinguishes_absent_empty_and_expired_across_remote_edits() {
    let (mut app, ctx) = fixture();
    assert!(frame(&mut app, &ctx, vec![]).has("Access: not computed"));
    install(&mut app, &[]);
    let empty = frame(&mut app, &ctx, vec![]);
    assert!(empty.has("No access intervals"));
    assert!(!empty.has("Window bounds") && !app.timeline_command("bounds"));
    assert!(empty.has("Goldstone"));
    app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":22.0})).unwrap();
    let stale = frame(&mut app, &ctx, vec![]);
    assert!(!stale.has("Goldstone"));
    assert!(stale.has("Recompute"));
    app.poll_analysis(&ctx);
    assert!(app.access_run.is_none());
    let stale = frame(&mut app, &ctx, vec![]);
    assert!(stale.has("Recompute"));
    assert!(!stale.has("No access intervals"));
    let pos = stale.position("Access");
    click(&mut app, &ctx, pos);
    assert!(app.windows.inspector && app.active_tab == RightTab::Access);
    assert!(app.filtered_commands().iter().any(|(id, _, _)| id == "ui.window.access"));
    app.engine.lock().unwrap().scenario = None;
    assert!(frame(&mut app, &ctx, vec![]).has("No scenario"));
}

#[test]
fn timeline_subpixel_windows_have_independent_click_targets_even_on_the_same_pixel() {
    let (mut app, ctx) = fixture();
    let rows = [(-0.0625, -0.0624999), (-0.0624998, -0.0624997)];
    install(&mut app, &rows);
    frame(&mut app, &ctx, vec![]);
    let before = frame(&mut app, &ctx, vec![]);
    assert!(before.track.is_positive());
    let header = before.track.width() * 0.22;
    let x = before.track.left() + header + 8.0 + 0.25 * (before.track.width() - header - 16.0);
    app.playing = true;
    click(&mut app, &ctx, egui::pos2(x, before.track.top() + 79.0));
    assert!(!app.playing);
    let mid = |(a, b): (f64, f64)| a + (b - a) * 0.5;
    assert_eq!(app.engine.lock().unwrap().minutes, mid(rows[0]));
    let row = frame(&mut app, &ctx, vec![]);
    assert!(row.has("Boundary cause unavailable"));
    assert!(!row.has("Window bounds") && !app.timeline_command("bounds"));
    click(&mut app, &ctx, row.position("#2"));
    assert_eq!(app.engine.lock().unwrap().minutes, mid(rows[1]));
    assert_eq!(app.access_run.as_ref().unwrap().overlay.windows, rows);
}

#[test]
fn timeline_follows_remote_time_and_keeps_the_last_page_selectable() {
    let (mut app, ctx) = fixture();
    let rows: Vec<_> = (0..8).map(|i| (-0.125 + 0.025 * f64::from(i), -0.12 + 0.025 * f64::from(i))).collect();
    install(&mut app, &rows);
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":rows[7].0})).unwrap();
    frame(&mut app, &ctx, vec![]);
    let last = frame(&mut app, &ctx, vec![]);
    assert!(last.has("#8"));
    assert!(!last.has("#1"));
    click(&mut app, &ctx, last.position("Previous page"));
    let first = frame(&mut app, &ctx, vec![]);
    assert!(first.has("#1"));
    assert!(!first.has("#8"));
    assert_eq!(app.engine.lock().unwrap().minutes, rows[7].0);
    click(&mut app, &ctx, first.position("Next page"));
    assert!(frame(&mut app, &ctx, vec![]).has("#8"));
}

#[test]
fn timeline_drag_pauses_and_a_late_release_cannot_move_a_replacement_scene() {
    let (mut app, ctx) = fixture();
    let screen = frame(&mut app, &ctx, vec![]);
    let mut bar = screen.track.shrink2(egui::vec2(8.0, 0.0));
    bar.min.x += screen.track.width() * 0.22;
    let pos = |f| egui::pos2(bar.left() + f * bar.width(), bar.top() + 34.0);
    app.playing = true;
    frame(&mut app, &ctx, vec![Event::PointerMoved(pos(0.5)), button(pos(0.5), true)]);
    frame(&mut app, &ctx, vec![Event::PointerMoved(pos(0.25))]);
    assert!(!app.playing);
    assert!((app.engine.lock().unwrap().minutes + 0.0625).abs() < 1e-7);
    {
        let mut engine = app.engine.lock().unwrap();
        engine.scenario = Some(engine.require_scenario().unwrap().clone());
        engine.minutes = 0.007;
    }
    app.playing = true;
    frame(&mut app, &ctx, vec![Event::PointerMoved(pos(0.75)), button(pos(0.75), false)]);
    assert_eq!(app.engine.lock().unwrap().minutes, 0.007);
    assert!(app.playing);
    click(&mut app, &ctx, pos(1.0));
    assert_eq!(app.engine.lock().unwrap().minutes, 0.125);
    assert!(!app.playing);
}

#[test]
fn timeline_preserves_the_defined_clock_formats_and_refuses_unmatched_causes() {
    let (mut app, ctx) = fixture();
    for format in [TimeFormat::Jd, TimeFormat::Mjd, TimeFormat::Iso, TimeFormat::UtcG] {
        let expected = {
            let mut engine = app.engine.lock().unwrap();
            let scenario = engine.require_scenario_mut().unwrap();
            scenario.display.time_format = format;
            format_clock(scenario, scenario.time_at(-0.0625).unwrap())
        };
        install(&mut app, &[(-0.0625, 0.0625)]);
        let run = app.access_run.as_mut().unwrap();
        run.events = Arc::new(vec![json!({"start":{"cause":"analysisStart","lowerMinutes":0.0,"upperMinutes":0.1},
            "stop":{"cause":"constraints","lowerMinutes":0.06,"upperMinutes":0.07,"failedConditions":["toMask"],"constraintIndices":[0]}})]);
        let data = frame(&mut app, &ctx, vec![]);
        assert!(data.has(&expected));
        assert!(data.has("Boundary cause unavailable"));
        assert!(data.has("Destination elevation mask, min elevation"));
    }
}

fn panel(app: &mut StkApp, ctx: &egui::Context, draw: fn(&mut StkApp, &mut egui::Ui), events: Vec<Event>) -> Frame {
    let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 900.0)));
    ctx.enable_accesskit();
    let mut out = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |ui| draw(app, ui));
    out.textures_delta.clear();
    let mut data = Frame {
        buttons: icons::named_buttons(&out.platform_output),
        points: vec![],
        copied: None,
        text: Vec::new(),
        track: egui::Rect::NOTHING,
        canvas: egui::Rect::NOTHING,
    };
    for s in out.shapes {
        match s.shape {
            egui::Shape::Text(t) => data.text.push((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5)),
            egui::Shape::Rect(r) if r.fill == Tokens::get().canvas && (!data.canvas.is_positive() || r.rect.area() > data.canvas.area()) => {
                data.canvas = r.rect
            }
            _ => {}
        }
    }
    data
}

fn choose(app: &mut StkApp, ctx: &egui::Context, draw: fn(&mut StkApp, &mut egui::Ui), label: &str) {
    let pos = panel(app, ctx, draw, vec![]).position(label);
    panel(app, ctx, draw, vec![Event::PointerMoved(pos), button(pos, true)]);
    panel(app, ctx, draw, vec![button(pos, false)]);
}

#[test]
fn timeline_tree_legend_properties_and_keyboard_share_an_ordered_pair() {
    let (mut app, ctx) = fixture();
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    let e = app.engine.clone();
    let rev = e.lock().unwrap().scene_revision();
    let pair = |app: &StkApp| app.displayed_access(&e.lock().unwrap(), false).map(|r| r.overlay.from.clone());
    let screen = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, egui::pos2(screen.track.left() + 60.0, screen.track.top() + 79.0));
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
    assert!(panel(&mut app, &ctx, StkApp::draw_properties, vec![]).has("Goldstone"));
    choose(&mut app, &ctx, StkApp::draw_tree, "Madrid");
    assert_eq!(pair(&app).as_deref(), Some("Madrid"));
    assert_eq!(app.view_scene_options(&e.lock().unwrap(), None).selected.as_deref(), Some("Madrid"));
    assert!(panel(&mut app, &ctx, StkApp::draw_properties, vec![]).has("Madrid"));
    app.run_command("ui.timeline.destination");
    assert_eq!(app.selected.as_deref(), Some("ISS (ZARYA)"));
    assert_eq!(pair(&app).as_deref(), Some("Madrid"));
    app.run_command("ui.timeline.report");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(!app.report_content.is_empty());
    choose(&mut app, &ctx, StkApp::draw_legend, "GPS BIIR-5");
    assert!(pair(&app).is_none());
    assert!(app.clear_stale_preview());
    app.active_tab = RightTab::Properties;
    app.run_command("ui.timeline.report");
    assert!(app.panel_analysis.is_none() && app.report_content.is_empty());
    assert_eq!(app.active_tab, RightTab::Properties);
    choose(&mut app, &ctx, StkApp::draw_legend, "ISS (ZARYA)");
    assert!(pair(&app).is_none(), "two candidate sites require an explicit choice");
    assert!(frame(&mut app, &ctx, vec![]).has("Choose a track"));
    frame(
        &mut app,
        &ctx,
        vec![Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::ALT }],
    );
    assert_eq!(pair(&app).as_deref(), Some("Goldstone"));
    app.run_command("ui.timeline.next");
    assert_eq!(app.selected.as_deref(), Some("Madrid"));
    app.run_command("ui.timeline.previous");
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
    assert_eq!(e.lock().unwrap().minutes, 0.0);
    assert_eq!(e.lock().unwrap().scene_revision(), rev);
    assert!(!app.dirty);
    assert!(app.timeline_command("remove"));
    assert!(pair(&app).is_none(), "removing Goldstone must not silently switch to Madrid");
}

#[test]
fn timeline_map_selects_a_visible_station_but_not_hidden_positions_or_stale_presses() {
    let (mut app, ctx) = fixture();
    app.view = View::Map;
    let e = app.engine.clone();
    let pos = {
        let engine = e.lock().unwrap();
        let s = engine.require_scenario().unwrap();
        let (x, y) =
            map_object_position(s, "Madrid", engine.minutes, 900, 900, &|name, frame, t| engine.interactive_mission_state(name, frame, t)).unwrap();
        egui::pos2(x, y)
    };
    let press = |app: &mut StkApp| {
        panel(app, &ctx, StkApp::draw_map_canvas, vec![Event::PointerMoved(pos), button(pos, true)]);
    };
    let release = |app: &mut StkApp| {
        panel(app, &ctx, StkApp::draw_map_canvas, vec![button(pos, false)]);
    };
    panel(&mut app, &ctx, StkApp::draw_map_canvas, vec![]);
    press(&mut app);
    release(&mut app);
    assert_eq!(app.selected.as_deref(), Some("Madrid"));
    choose(&mut app, &ctx, StkApp::draw_legend, "Goldstone");
    app.hidden.insert("Madrid".into());
    press(&mut app);
    release(&mut app);
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
    app.hidden.clear();
    press(&mut app);
    e.lock().unwrap().execute("scenario.demo", &json!({})).unwrap();
    release(&mut app);
    assert_ne!(app.selected.as_deref(), Some("Madrid"));
}

#[test]
fn timeline_workspace_shows_mission_rows_and_properties_above_the_ruler() {
    let (mut app, ctx) = fixture();
    app.view = View::Map;
    app.windows.tree = true;
    app.windows.inspector = true;
    app.active_tab = RightTab::Properties;
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    app.run_command("ui.window.height");
    assert!(app.windows.expanded);
    for (width, height, scale) in [(1280.0, 800.0, 1.0), (900.0, 700.0, 1.5), (1280.0, 800.0, 1.5)] {
        ctx.set_pixels_per_point(scale);
        let mut titles = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(width, height))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| app.show(ui));
            output.textures_delta.clear();
            titles.clear();
            for shape in output.shapes {
                if let egui::Shape::Text(t) = shape.shape
                    && shape.clip_rect.contains(t.pos + t.galley.size() * 0.5)
                {
                    titles.push((t.galley.text().to_string(), t.pos));
                }
            }
        }
        let has = |s: &str| titles.iter().any(|(text, _)| text.contains(s));
        assert!(has("Goldstone → ISS") && has("Madrid → ISS"), "{width} {titles:?}");
        if width > 1000.0 {
            assert!(titles.iter().any(|(s, p)| s == "Goldstone" && p.x < 260.0 && p.y < 330.0), "{titles:?}");
            let name = titles.iter().find(|(s, p)| s == "Madrid" && p.x > 850. && p.y < 330.).unwrap().1;
            assert!(titles.iter().any(|(s, p)| s == "Facility" && p.x > name.x && (p.y - name.y).abs() <= 3.), "{titles:?}");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the pinned external STKCRAFT_ISS_OEM_XML"]
fn timeline_orbit_iss_cadence_and_exact_profile_seeks() {
    let path = std::env::var_os("STKCRAFT_ISS_OEM_XML").expect("set STKCRAFT_ISS_OEM_XML");
    let hash = "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad";
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"ISS"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2026-12-18T12:00:00Z"})).unwrap();
    let scene = engine.require_scenario_mut().unwrap();
    scene.start = scene.epoch;
    scene.stop = scene.time_at(1440.).unwrap();
    let imp = engine
        .execute(
            "object.import.oem",
            &json!({"path":std::path::PathBuf::from(path),"sha256":hash,"name":"ISS",
        "missingInterpolation":{"method":"HERMITE","degree":3}}),
        )
        .unwrap();
    assert_eq!(imp["sha256"], hash);
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    app.report_format = "csv".into();
    app.windows.timeline = true;
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.);
    let button_pos = frame(&mut app, &ctx, vec![]).position("ICRF");
    click(&mut app, &ctx, button_pos);
    crate::tests::finish_panel_analysis(&mut app);
    let draft = &app.report_preview.as_ref().unwrap().1;
    assert_eq!(draft.sample_s, 60.);
    let rows = draft.orbit.clone().unwrap();
    assert_eq!(rows.len(), 1441);
    let mut lines = app.report_content.lines().filter(|s| !s.starts_with('#')).skip(1);
    for (i, row) in rows.iter().enumerate() {
        let m = i as f64;
        assert_eq!(row.minutes, m);
        let values: Vec<_> = lines.next().unwrap().split(',').map(|s| s.parse::<f64>().unwrap()).collect();
        assert_eq!(values, [&[m][..], &row.position_km[..], &row.velocity_km_s[..]].concat());
    }
    assert!(lines.next().is_none());
    let table = panel(&mut app, &ctx, StkApp::draw_report, vec![]);
    let label = table.text.iter().find(|(s, _)| s.trim_start().starts_with("1.000 ")).unwrap().0.clone();
    choose(&mut app, &ctx, StkApp::draw_report, &label);
    assert_eq!(shared.lock().unwrap().minutes, 1.);
    let mut hits = vec![];
    for (velocity, title, index) in [(false, "X km", 137), (true, "VX km/s", 247)] {
        let screen = frame(&mut app, &ctx, vec![]);
        if velocity {
            let before = shared.lock().unwrap().minutes;
            click(&mut app, &ctx, screen.position("Velocity"));
            assert_eq!(shared.lock().unwrap().minutes, before);
        }
        let screen = frame(&mut app, &ctx, vec![]);
        assert!(screen.has(title));
        assert!(Arc::ptr_eq(&rows, app.report_preview.as_ref().unwrap().1.orbit.as_ref().unwrap()));
        assert_eq!(screen.points.len(), 3 * rows.len());
        click(&mut app, &ctx, screen.points[index]);
        let m = shared.lock().unwrap().minutes;
        assert_eq!(m, rows[index].minutes);
        hits.push(m);
    }
    println!("P2G_ISS {}", json!({"sha256":hash,"samples":rows.as_ref(),"profileClicks":hits,"tableClick":1.0}));
    app.orbit_sample_s = Some(0.01);
    assert!(app.clear_stale_preview());
    app.generate_report();
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_preview.is_none() && app.report_status.contains("row limit"));
}

#[test]
fn timeline_orbit_does_not_guess_between_satellites_or_draw_bad_samples() {
    let (mut app, ctx) = fixture();
    // Startup selects the first satellite in the tree. Clear it to exercise
    // the ambiguity guard with two candidates and no displayed access.
    assert_eq!(app.orbit_target(&app.engine.lock().unwrap()), Some("ISS (ZARYA)"));
    app.selected = None;
    assert!(!frame(&mut app, &ctx, vec![]).has("X km"));
    app.run_command("ui.timeline.orbit");
    assert!(app.panel_analysis.is_none());
    app.selected = Some("ISS (ZARYA)".into());
    app.run_command("ui.timeline.orbit");
    crate::tests::finish_panel_analysis(&mut app);
    let (revision, mut draft) = app.report_preview.take().unwrap();
    draft.orbit = None;
    app.report_content.clear();
    app.finish_report(draft, crate::analysis::ReportOutput::Preview, Ok((json!({"count":1,"samples":[],"content":"partial"}), revision)));
    assert!(app.report_preview.is_none() && app.report_status.contains("Report failed"));
    app.report_kind = "aer".into();
    assert!(!app.timeline_command("velocity"));
}

#[test]
fn timeline_orbit_keeps_small_nonzero_scale_labels_visible() {
    // This latitude exercises the display threshold, not a measured site.
    let (mut app, ctx) = fixture();
    app.engine
        .lock()
        .unwrap()
        .execute("object.create.facility", &json!({"name":"AxisTest","lat":89.99,"lon":0.0,"height":0.0,"body":"earth"}))
        .unwrap();
    app.report_kind = "orbit".into();
    app.report_target = "AxisTest".into();
    app.generate_report();
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.timeline_command("velocity"));
    let rows = app.report_preview.as_ref().unwrap().1.orbit.as_ref().unwrap();
    let peak = stkcraft_engine::OrbitSample::extent(rows, true).unwrap();
    assert!(peak > 0. && peak < 0.0005);
    let screen = frame(&mut app, &ctx, vec![]);
    assert!(screen.has(&format!("±{peak:.3e}")));
}

#[test]
fn timeline_orbit_command_opens_the_selected_satellite_and_expires_after_edits() {
    let (mut app, ctx) = fixture();
    app.selected = Some("ISS (ZARYA)".to_string());
    app.run_command("ui.timeline.orbit");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.contains("vx_km_s"), "{}", app.report_status);
    let screen = frame(&mut app, &ctx, vec![]);
    assert!(screen.has("X km") && screen.has("Y km") && screen.has("Z km"));
    assert!(app.timeline_command("velocity"));
    assert!(frame(&mut app, &ctx, vec![]).has("VX km/s"));
    assert!(app.timeline_command("position"));
    assert!(frame(&mut app, &ctx, vec![]).has("X km"));
    app.report_target = "GPS BIIR-5".into();
    assert!(app.clear_stale_preview());
    assert!(app.report_content.is_empty());
    assert!(!frame(&mut app, &ctx, vec![]).has("X km"));
}

#[test]
fn timeline_aer_rejects_incomplete_or_invalid_preview_results() {
    let (mut app, _) = fixture();
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    for value in [
        json!({"count":0,"samples":[]}),
        json!({"content":"incomplete","count":1,"samples":[]}),
        json!({"content":"invalid","count":1,"samples":[{"window":1,"minutes":0.,"azimuthDeg":null,"elevationDeg":91.,"rangeKm":1.}]}),
    ] {
        app.run_command("ui.timeline.aer");
        crate::tests::finish_panel_analysis(&mut app);
        let (revision, mut draft) = app.report_preview.take().unwrap();
        draft.aer = None;
        app.report_content.clear();
        app.finish_report(draft, crate::analysis::ReportOutput::Preview, Ok((value, revision)));
        assert!(app.report_preview.is_none() && app.report_content.is_empty());
        assert!(app.report_status.contains("Report failed"));
    }
}

#[test]
fn timeline_aer_follows_exact_seeks_to_an_offscreen_sample() {
    let (mut app, ctx) = fixture();
    {
        let mut engine = app.engine.lock().unwrap();
        let scene = engine.require_scenario_mut().unwrap();
        scene.start = scene.epoch;
        scene.stop = scene.time_at(360.).unwrap();
    }
    app.report_kind = "aer".into();
    app.report_use_access = false;
    app.report_target = "Madrid".into();
    app.report_access_to = "ISS (ZARYA)".into();
    app.report_sample_s = 10.;
    app.run_command("ui.report.aer_rates");
    app.generate_report();
    crate::tests::finish_panel_analysis(&mut app);
    let samples = app.report_preview.as_ref().unwrap().1.rates.as_ref().unwrap();
    assert!(samples.len() > 20);
    let t = samples[samples.len() - 4].minutes;
    let label = format!("{t:.4}");
    assert!(!panel(&mut app, &ctx, StkApp::draw_report, vec![]).text.iter().any(|(s, _)| s.contains(&label)));
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":t})).unwrap();
    for _ in 0..2 {
        assert!(panel(&mut app, &ctx, StkApp::draw_report, vec![]).text.iter().any(|(s, _)| s.contains(&label)));
    }
}

#[test]
fn timeline_aer_uses_the_selected_track_and_expires_on_switch() {
    let (mut app, ctx) = fixture();
    assert!(!app.timeline_command("focus"));
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    let screen = frame(&mut app, &ctx, vec![]);
    assert!(screen.has("AER"));
    click(&mut app, &ctx, screen.position("AER"));
    assert_eq!(app.report_kind, "aer");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.contains("azimuthDeg"), "{}", app.report_status);
    app.report_sample_s = 30.0;
    assert!(app.clear_stale_preview());
    assert!(app.report_content.is_empty());
    app.run_command("ui.timeline.aer");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.contains("sampleSeconds=30"), "{}", app.report_content);
    let rates = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, rates.position("AER rates"));
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.contains("rangeRateKmS") && !app.report_content.contains("azimuthDeg"));
    app.run_command("ui.report.aer_rates");
    assert!(app.report_content.is_empty());
    app.run_command("ui.timeline.aer_rates");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.contains("rangeRateKmS"));
    app.run_command("ui.timeline.next");
    app.clear_stale_preview();
    assert!(app.report_content.is_empty());
    app.run_command("ui.timeline.gaps");
    app.run_command("ui.timeline.aer");
    assert!(app.panel_analysis.is_none());
}

#[test]
fn timeline_derived_lanes_need_complete_pins_and_follow_changes() {
    let (mut app, ctx) = fixture();
    app.run_command("ui.timeline.intervals");
    assert!(!frame(&mut app, &ctx, vec![]).has("Access gaps"));
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    app.run_command("ui.timeline.intervals");
    let screen = frame(&mut app, &ctx, vec![]);
    assert!(screen.has("Any track") && screen.has("All tracks") && screen.has("Access gaps"));
    assert!(screen.has("Copy CSV"));
    let t = app.engine.lock().unwrap().minutes;
    click(&mut app, &ctx, screen.position("All tracks"));
    assert!(frame(&mut app, &ctx, vec![]).text.iter().filter(|(s, _)| s == "All tracks").count() >= 2);
    app.run_command("ui.timeline.next");
    app.run_command("ui.timeline.visibility");
    assert!(frame(&mut app, &ctx, vec![]).has("Access gaps"));
    assert_eq!(app.engine.lock().unwrap().minutes, t);
    assert!(!app.dirty);
    app.run_command("ui.timeline.remove");
    assert!(!frame(&mut app, &ctx, vec![]).has("Access gaps"));
    app.run_command("ui.timeline.intervals");
    assert!(frame(&mut app, &ctx, vec![]).has("Access gaps"));
    app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":15})).unwrap();
    assert!(!frame(&mut app, &ctx, vec![]).has("Copy CSV"));
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn timeline_iss_coincidence_switches_threshold_and_exports_exact_windows() {
    let mut e = pinned_iss_mount_scene();
    e.execute("scenario.set", &json!({"startMinutes":905.,"stopMinutes":930.})).unwrap();
    for (name, lat, lon, height) in [("GRZL", 47.0671, 15.4933, 0.5394), ("ZIML", 46.8772, 7.4652, 0.9512), ("MATM", 40.6486, 16.7046, 0.5369)] {
        e.execute("object.create.facility", &json!({"name":name,"body":"earth","lat":lat,"lon":lon,"height":height})).unwrap();
    }
    let id = |n| e.require_scenario().unwrap().object(n).unwrap().id();
    let iss = id("ISS");
    let tracks: Vec<_> = ["GRZL", "ZIML", "MATM", "MATM"]
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            let filters = if i == 3 { json!({"los":true,"minElevationDeg":5.}) } else { json!({"los":true}) };
            json!({"fromId":id(n),"toId":iss,"swatch":i,"visible":i!=1,"filters":filters})
        })
        .collect();
    e.execute("timeline.set", &json!({"view":{"name":"Europe","tracks":tracks,"selected":0,"compact":true,"left":0.,"zoomPower":0}})).unwrap();
    let reply = e.execute("timeline.compute", &json!({"name":"Europe"})).unwrap();
    let rev = e.scene_revision().unwrap();
    let ctx = egui::Context::default();
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    app.windows.timeline = true;
    app.timeline.view_name = "Europe".into();
    app.finish_timeline_view(Ok((reply, rev.clone())), None);
    app.run_command("ui.timeline.intervals");
    let pos = frame(&mut app, &ctx, vec![]).position("Concurrent ≥ 2/3");
    click(&mut app, &ctx, pos);
    for (n, next) in [(2, "Increase minimum objects"), (3, "Decrease minimum objects"), (2, "Decrease minimum objects"), (1, "")] {
        let screen = frame(&mut app, &ctx, vec![]);
        assert!(screen.has(&format!("Concurrent ≥ {n}/3")));
        let machine = shared.lock().unwrap().execute("timeline.compute", &json!({"name":"Europe","anchorId":iss,"minimumObjects":n})).unwrap();
        let c = &machine["intervalReport"]["coincidence"];
        assert_eq!(c["count"], 1);
        if n == 2 {
            // A new workspace must show the first derived duration in full,
            // without scrolling the four pins behind it out of view.
            for (width, height, lang) in [(1472., 960., Language::En), (1600., 1000., Language::ZhHans)] {
                let ctx = egui::Context::default();
                install_appearance(&ctx);
                app.language = lang;
                let label = format!("{:.3}", c["windows"][0]["durationSeconds"].as_f64().unwrap());
                for pass in 0..3 {
                    let mut out = ctx.run_ui(
                        egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(width, height))), ..Default::default() },
                        |root| app.show(root),
                    );
                    out.textures_delta.clear();
                    if pass == 2 {
                        assert!(
                            out.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()==label
                            && shape.clip_rect.contains_rect(text.visual_bounding_rect())
                            && text.visual_bounding_rect().bottom()<=height)),
                            "clipped interval duration {label} at {width}"
                        );
                    }
                }
            }
            app.language = Language::En;
        }
        let a = c["windows"][0]["startMinutes"].as_f64().unwrap();
        let b = c["windows"][0]["endMinutes"].as_f64().unwrap();
        let copy = screen.position("Copy CSV");
        frame(&mut app, &ctx, vec![Event::PointerMoved(copy), button(copy, true)]);
        let csv = frame(&mut app, &ctx, vec![button(copy, false)]).copied.unwrap();
        let cells = csv.lines().nth(1).unwrap().split(',').collect::<Vec<_>>();
        assert_eq!(cells.len(), 28);
        assert_eq!(cells[24], c["windows"][0]["durationNs"]);
        assert_eq!(cells[25], c["totalNs"]);
        assert_eq!(cells[26], machine["intervalReport"]["spanNs"]);
        assert_eq!(cells[27], machine["intervalReport"]["timing"]["formula"]["inputsSha256"]);
        assert_eq!(cells[0], "coincidence");
        assert_eq!(cells[2].parse::<f64>().unwrap(), a);
        assert_eq!(cells[3].parse::<f64>().unwrap(), b);
        assert_eq!(cells[7].parse::<usize>().unwrap(), n);
        assert_eq!(cells[19], c["contextSha256"]);
        let page = frame(&mut app, &ctx, vec![]);
        let middle = page.text.iter().find(|(s, p)| s == "#1" && p.y > page.track.bottom()).unwrap().1;
        click(&mut app, &ctx, middle);
        assert_eq!(shared.lock().unwrap().minutes, a.midpoint(b));
        app.run_command("ui.timeline.mark_clip");
        for (action, boundary) in [("goto_in", a), ("goto_out", b), ("prev_edge", a), ("next_edge", b)] {
            app.run_command(&format!("ui.timeline.{action}"));
            assert_eq!(shared.lock().unwrap().minutes, boundary);
        }
        app.run_command("ui.timeline.clear_range");
        let page = frame(&mut app, &ctx, vec![]);
        if n == 1 {
            assert!(!app.interval_command("fewer"));
            break;
        }
        if n == 3 {
            assert!(!app.interval_command("more"));
        }
        click(&mut app, &ctx, page.position(next));
    }
    assert_eq!(shared.lock().unwrap().scene_revision(), Some(rev));
    assert!(!app.dirty);
}

#[test]
fn timeline_combination_rejects_unverified_pins_and_stale_gestures() {
    let (mut app, ctx) = fixture();
    install(&mut app, &[]);
    app.run_command("ui.timeline.pin");
    assert!(!app.interval_command("gaps"));
    assert!(!frame(&mut app, &ctx, vec![]).has("Access gaps"));
    let (mut app, ctx) = fixture();
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.interval_command("gaps"));
    let screen = frame(&mut app, &ctx, vec![]);
    let copy = screen.position("Copy CSV");
    frame(&mut app, &ctx, vec![Event::PointerMoved(copy), button(copy, true)]);
    app.run_command("ui.timeline.intervals");
    app.run_command("ui.timeline.gaps");
    assert!(frame(&mut app, &ctx, vec![button(copy, false)]).copied.is_none());
    assert!(!app.timeline_command("remove"), "a derived row must not remove the previously selected pin");
    assert!(app.interval_command("copy_intervals"));
    app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":11})).unwrap();
    assert!(frame(&mut app, &ctx, vec![]).copied.is_none());
}

#[test]
fn timeline_selection_wins_over_pending_replay_and_report() {
    let (mut app, ctx) = fixture();
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    app.timeline.view_name = "Ground".into();
    app.run_command("ui.timeline.save");
    app.run_command("ui.timeline.replay");
    assert!(app.panel_analysis.is_some());
    choose(&mut app, &ctx, StkApp::draw_legend, "Goldstone");
    crate::tests::finish_panel_analysis(&mut app);
    assert_eq!(app.timeline.view_status, "Inputs changed. Run again.");
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
    app.run_command("ui.timeline.report");
    assert!(app.panel_analysis.is_some());
    choose(&mut app, &ctx, StkApp::draw_legend, "Madrid");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_preview.is_none() && app.report_content.is_empty());
    let (mut app, ctx) = fixture();
    app.run_command("ui.timeline.stations");
    assert!(app.panel_analysis.is_some());
    choose(&mut app, &ctx, StkApp::draw_legend, "GPS BIIR-5");
    crate::tests::finish_panel_analysis(&mut app);
    assert_eq!(app.selected.as_deref(), Some("GPS BIIR-5"));
    assert!(app.timeline.batch.is_none());
}

#[test]
fn timeline_object_dialogs_reject_same_name_replacements() {
    for deleting in [true, false] {
        let (mut app, ctx) = fixture();
        choose(&mut app, &ctx, StkApp::draw_tree, "Goldstone");
        let name = "Goldstone".to_owned();
        app.apply_object_action(if deleting { ObjectAction::Delete(name) } else { ObjectAction::Rename(name) });
        let e = app.engine.clone();
        e.lock().unwrap().execute("object.remove", &json!({"name":"Goldstone"})).unwrap();
        e.lock().unwrap().execute("object.rename", &json!({"name":"Madrid","newName":"Goldstone"})).unwrap();
        let rev = e.lock().unwrap().scene_revision();
        if deleting {
            app.confirm_delete_object();
        } else {
            app.rename_new_name = "Other".into();
            app.apply_rename();
        }
        assert_eq!(app.status, "Inputs changed. Run again.");
        assert_eq!(rev, e.lock().unwrap().scene_revision());
        assert!(!app.dirty);
    }
}

#[test]
fn timeline_property_draft_cannot_write_to_a_replacement_with_the_same_name() {
    let (mut app, ctx) = fixture();
    choose(&mut app, &ctx, StkApp::draw_legend, "Goldstone");
    choose(&mut app, &ctx, StkApp::draw_properties, "Apply facility");
    let edit = app.pending_edit.take().unwrap();
    let e = app.engine.clone();
    e.lock().unwrap().execute("object.remove", &json!({"name":"Goldstone"})).unwrap();
    e.lock().unwrap().execute("object.rename", &json!({"name":"Madrid","newName":"Goldstone"})).unwrap();
    let before = e.lock().unwrap().scene_revision();
    app.apply_edit(edit);
    assert_eq!(app.status, "Inputs changed. Run again.");
    assert_eq!(before, e.lock().unwrap().scene_revision());
    assert!(!app.dirty);
}

#[test]
fn light_theme_keeps_the_model_notice_on_a_contrasting_surface() {
    let (mut app, ctx) = fixture();
    app.view = View::Globe;
    let original = crate::theme::active();
    crate::theme::apply(&ctx, crate::theme::ThemePref::Light);
    app.refresh_spice_positions();
    let mut draw = |time| {
        ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 900.))),
                ..Default::default()
            },
            |ui| app.draw_universe_canvas(ui),
        )
    };
    // Allow the floating area's fade-in to finish before checking opacity.
    draw(0.).textures_delta.clear();
    let mut screen = draw(1.);
    screen.textures_delta.clear();
    crate::theme::set_active(original);
    let note = screen
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains("EOP") => Some(t.pos + t.galley.size() * 0.5),
            _ => None,
        })
        .expect("EOP model warning");
    let surfaces: Vec<_> = screen
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.contains(note) => Some((r.fill, r.rect)),
            _ => None,
        })
        .collect();
    assert!(surfaces.iter().any(|(fill, r)| *fill == Tokens::LIGHT.panel && r.height() < 48.), "{surfaces:?} at {note:?}");
}

#[test]
fn timeline_globe_picks_a_visible_mission_anchor() {
    let (mut app, ctx) = fixture();
    app.view = View::Globe;
    app.refresh_spice_positions();
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    // Let the overlay finish its first sizing pass. The EOP notice remains on the scene.
    panel(&mut app, &ctx, StkApp::draw_universe_canvas, vec![]);
    let screen = panel(&mut app, &ctx, StkApp::draw_universe_canvas, vec![]);
    assert_eq!(screen.canvas, egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 900.)));
    assert!(screen.text.iter().any(|(s, p)| s.contains("EOP") && screen.canvas.contains(*p)), "{:?}", screen.text);
    let world = app.world_for_view(&app.engine.lock().unwrap()).unwrap();
    app.universe.camera.focus("Goldstone", &world).unwrap();
    let frame = universe::prepare(
        &world,
        &app.universe.camera,
        screen.canvas.width().ceil() as u32,
        screen.canvas.height().ceil() as u32,
        app.selected.as_deref(),
    )
    .unwrap();
    let a = frame.anchors.iter().find(|a| a.id == "Goldstone").unwrap();
    let pos = screen.canvas.min + egui::vec2(a.x, a.y);
    assert_eq!(frame.pick(a.x, a.y).unwrap().id, "Goldstone");
    panel(&mut app, &ctx, StkApp::draw_universe_canvas, vec![Event::PointerMoved(pos), button(pos, true)]);
    panel(&mut app, &ctx, StkApp::draw_universe_canvas, vec![button(pos, false)]);
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
    assert_eq!(app.displayed_access(&app.engine.lock().unwrap(), false).unwrap().overlay.from, "Goldstone");
    assert!(panel(&mut app, &ctx, StkApp::draw_properties, vec![]).has("Goldstone"));
}

#[test]
fn timeline_selection_survives_rename_but_never_follows_a_reused_name_or_another_project() {
    let (mut app, ctx) = fixture();
    choose(&mut app, &ctx, StkApp::draw_legend, "Goldstone");
    let e = app.engine.clone();
    e.lock().unwrap().execute("object.rename", &json!({"name":"Goldstone","newName":"Site"})).unwrap();
    app.forget_missing_selection();
    assert_eq!(app.selected.as_deref(), Some("Site"));
    app.undo();
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
    app.redo();
    assert_eq!(app.selected.as_deref(), Some("Site"));
    e.lock().unwrap().execute("object.remove", &json!({"name":"Site"})).unwrap();
    e.lock().unwrap().execute("object.rename", &json!({"name":"Madrid","newName":"Site"})).unwrap();
    app.forget_missing_selection();
    assert!(app.selected.is_none());
    choose(&mut app, &ctx, StkApp::draw_legend, "ISS (ZARYA)");
    e.lock().unwrap().execute("scenario.demo", &json!({})).unwrap();
    app.forget_missing_selection();
    assert!(app.selected.is_none());
}

#[test]
fn timeline_palette_opens_the_editor_instead_of_submitting_empty_parameters() {
    let (mut app, ctx) = fixture();
    let status = app.status.clone();
    for id in ["timeline.list", "timeline.set", "timeline.remove", "timeline.compute"] {
        app.windows.timeline = false;
        app.timeline.views_open = false;
        app.run_command(id);
        assert!(app.windows.timeline && app.timeline.views_open, "{id}");
        assert!(frame(&mut app, &ctx, vec![]).has("Save view"));
        assert_eq!(app.status, status);
        assert!(!app.dirty && app.panel_analysis.is_none());
    }
}

#[test]
fn chain_canvas_does_not_substitute_the_selected_leg_for_the_routed_path() {
    let (mut app, ctx) = fixture();
    let shared = app.engine.clone();
    {
        let mut e = shared.lock().unwrap();
        e.execute("scenario.sample", &serde_json::Value::Null).unwrap();
        for (name, lon) in [("West", 10.), ("East", 11.)] {
            e.execute("object.create.facility", &json!({"name":name,"body":"earth","lat":30.,"lon":lon,"height":0.})).unwrap();
        }
        e.execute("scenario.set", &json!({"startMinutes":96.,"stopMinutes":210.})).unwrap();
        let id = |name| e.require_scenario().unwrap().object(name).unwrap().id();
        let (a, b, c, d) = (id("West"), id("ISS (ZARYA)"), id("East"), id("GPS BIIR-5"));
        let links = [(a, b), (b, c), (a, d), (d, c)].map(|(from, to)| json!({"fromId":from,"toId":to,"filters":{"los":true}}));
        e.execute("object.create.chain", &json!({"name":"Relay","definition":{"startId":a,"endId":c,"connections":links}})).unwrap();
        e.minutes = 96.;
    }
    use stkcraft_engine::intervals::{DurationOrder, StrandGrid};
    let grid = StrandGrid { step_ns: 300_000_000_000, include_edges: false };
    assert!(app.open_chain_with_grid("Relay", DurationOrder::Longest, Some(grid)));
    crate::tests::finish_panel_analysis(&mut app);
    let e = shared.lock().unwrap();
    assert_eq!(app.selected.as_deref(), Some("Relay"));
    assert!(app.active_access(&e).is_none(), "the pinned ISS leg is not the selected GPS path");
    drop(e);
    let check = |app: &StkApp, minutes: f64, expected: &[(&str, &str)]| {
        let mut e = shared.lock().unwrap();
        e.minutes = minutes;
        let s = e.require_scenario().unwrap();
        let options = app.view_scene_options(&e, None);
        let mut world = app.export_world(&e, None, s, &options).unwrap();
        let before = world.paths.len();
        assert_eq!(app.apply_chain_3d(&e, &mut world), expected.len(), "offset {minutes}");
        let live = app.world_for_view(&e).unwrap();
        assert_eq!(live.paths.len(), world.paths.len());
        let map = app.export_map_scene(&e, None, s, &options, (960, 480));
        let anchor = |name| {
            let id = s.object(name).unwrap().id();
            let p = map.map_anchors.iter().find(|p| p.object_id == id).unwrap();
            (p.x, p.y)
        };
        for (i, &(a, b)) in expected.iter().enumerate() {
            let point = |id| world.objects.iter().find(|o| o.id == id).unwrap().position;
            let points = [point(a), point(b)];
            assert_eq!(world.paths[before + i].points, points);
            assert_eq!(live.paths[before + i].points, points);
            assert!(map.lines.iter().any(|line| line.points == [anchor(a), anchor(b)]));
        }
    };
    let gps = [("West", "GPS BIIR-5"), ("GPS BIIR-5", "East")];
    let iss = [("West", "ISS (ZARYA)"), ("ISS (ZARYA)", "East")];
    check(&app, 96., &gps);
    // Click the actual derived lane header. The cursor and graph order stay fixed.
    let area = frame(&mut app, &ctx, vec![]);
    let pos = area.position("Chain · Relay");
    click(&mut app, &ctx, pos);
    assert_eq!(shared.lock().unwrap().minutes, 96.);
    check(&app, 96., &[iss[0], iss[1], gps[0], gps[1]]);
    app.run_command("ui.timeline.down");
    app.run_command("ui.timeline.visibility");
    check(&app, 96., &[iss[1], gps[0], gps[1]]);
    app.run_command("ui.timeline.visibility");
    app.hidden.insert("GPS BIIR-5".to_owned());
    check(&app, 96., &iss);
    app.hidden.clear();
    app.run_command("ui.timeline.chain_all");
    check(&app, 96., &[]);
    app.run_command("ui.timeline.chain_sampled");
    assert!(app.open_chain_with_grid("Relay", DurationOrder::Shortest, Some(grid)));
    crate::tests::finish_panel_analysis(&mut app);
    app.windows.timeline = false;
    check(&app, 96., &iss);
    check(&app, 105., &[]);
    app.run_command("ui.timeline.chain_live");
    check(&app, 105., &gps);
    check(&app, 210., &[]);
    shared.lock().unwrap().execute("object.rename", &json!({"name":"West","newName":"West2"})).unwrap();
    check(&app, 105., &[]);
}

#[test]
fn chain_editor_submits_the_saved_graph_and_reuses_the_actual_timeline() {
    let (mut app, ctx) = fixture();
    assert!(!app.open_chain("missing"));
    let create = {
        let mut e = app.engine.lock().unwrap();
        let s = e.require_scenario().unwrap();
        let id = |n| s.object(n).unwrap().id();
        let (a, b, c) = (id("Goldstone"), id("ISS (ZARYA)"), id("Madrid"));
        let create = json!({"name":"Relay","definition":{"startId":a,"endId":c,"connections":[
            {"fromId":a,"toId":b,"filters":{"los":true}},
            {"fromId":b,"toId":c,"filters":{"los":true}}]}});
        e.execute("object.create.chain", &create).unwrap();
        create
    };
    assert!(app.open_chain("Relay"));
    assert!(!app.open_chain("missing"));
    crate::tests::finish_panel_analysis(&mut app);
    assert_eq!(app.selected.as_deref(), Some("Relay"), "{}", app.timeline.view_status);
    assert!(app.windows.timeline && app.windows.inspector);
    assert!(app.windows.expanded && frame(&mut app, &ctx, vec![]).has("Chain · Relay"));
    assert!(frame(&mut app, &ctx, vec![]).has("Longest remaining path"));
    app.run_command("ui.timeline.chain_shortest");
    assert!(!app.open_chain_with_order("Relay", DurationOrder::Longest));
    crate::tests::finish_panel_analysis(&mut app);
    assert!(frame(&mut app, &ctx, vec![]).has("Shortest remaining path"));
    let (reply, rev) = {
        let mut engine = app.engine.lock().unwrap();
        let result = engine.execute("chain.access", &json!({"name":"Relay","durationOrder":"longest"})).unwrap();
        (result, engine.scene_revision().unwrap())
    };
    let mut corrupted = reply.clone();
    corrupted["chain"]["routing"]["handoverCount"] = json!(777);
    use stkcraft_engine::intervals::DurationOrder;
    app.finish_timeline_view(Ok((corrupted, rev.clone())), Some((DurationOrder::Longest, None)));
    assert!(!app.timeline.view_status.is_empty());
    app.finish_timeline_view(Ok((reply.clone(), rev.clone())), Some((DurationOrder::Shortest, None)));
    assert!(!app.timeline.view_status.is_empty());
    assert!(frame(&mut app, &ctx, vec![]).has("Shortest remaining path"));
    let props = panel(&mut app, &ctx, StkApp::draw_properties, vec![]);
    assert!(props.has("Goldstone") && props.has("Madrid"));
    use stkcraft_engine::intervals::StrandGrid;
    let grid = StrandGrid { step_ns: 60_000_000_000, include_edges: false };
    assert!(!app.open_chain_with_grid("Relay", DurationOrder::Longest, Some(StrandGrid { step_ns: 5, ..grid })));
    app.run_command("ui.timeline.chain_grid");
    crate::tests::finish_panel_analysis(&mut app);
    assert_eq!(app.timeline.route_grid, Some(grid));
    assert!(frame(&mut app, &ctx, vec![]).has("Sampled path · 60 s"), "{}", app.timeline.view_status);
    assert!(frame(&mut app, &ctx, vec![]).has("Shortest remaining path"));
    app.finish_timeline_view(Ok((reply, rev)), Some((DurationOrder::Longest, None)));
    assert!(!app.timeline.view_status.is_empty());
    app.run_command("ui.timeline.chain_edges");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.timeline.route_grid.unwrap().include_edges);
    assert!(frame(&mut app, &ctx, vec![]).has("Missed 0.000 s"));
    app.run_command("ui.timeline.chain_grid");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.timeline.route_grid.is_none());
    assert!(!frame(&mut app, &ctx, vec![]).has("Sampled path · 60 s"));
    app.timeline.view_name = "Rebuilt".into();
    app.run_command("ui.timeline.chain_save");
    let mut e = app.engine.lock().unwrap();
    let copy = e.execute("object.info", &json!({"name":"Rebuilt"})).unwrap();
    assert_eq!(copy["definition"], create["definition"]);
    assert!(e.require_scenario().unwrap().timeline_views().is_empty());
}

#[test]
fn timeline_named_views_replay_atomically_and_do_not_reuse_a_stale_selection() {
    let (mut app, ctx) = fixture();
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    let before = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, before.position("Views (0)"));
    app.timeline.view_name = "Ground".into();
    let editor = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, editor.position("Save view"));
    assert!(app.dirty);
    let initial = app.displayed_access(&app.engine.lock().unwrap(), false).unwrap().events.clone();
    let (mut incomplete, rev) = {
        let mut e = app.engine.lock().unwrap();
        (e.execute("timeline.compute", &json!({"name":"Ground"})).unwrap(), e.scene_revision().unwrap())
    };
    assert!(app.range_command("mark_in"));
    // A malformed final row must leave the entire previous stack intact.
    incomplete["tracks"][1]["windows"] = json!([{"startMinutes":1,"endMinutes":0}]);
    app.finish_timeline_view(Ok((incomplete, rev)), None);
    assert!(Arc::ptr_eq(&initial, &app.displayed_access(&app.engine.lock().unwrap(), false).unwrap().events));
    app.run_command("ui.timeline.replay");
    assert!(app.panel_analysis.is_some());
    app.run_command("ui.analysis.cancel");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(frame(&mut app, &ctx, vec![]).has("Analysis cancelled"));
    assert!(app.range_command("goto_in"));
    assert!(Arc::ptr_eq(&initial, &app.displayed_access(&app.engine.lock().unwrap(), false).unwrap().events));
    app.run_command("ui.timeline.replay");
    app.engine.lock().unwrap().execute("timeline.remove", &json!({"name":"Ground"})).unwrap();
    crate::tests::finish_panel_analysis(&mut app);
    assert!(frame(&mut app, &ctx, vec![]).has("Inputs changed. Run again."));
    assert!(Arc::ptr_eq(&initial, &app.displayed_access(&app.engine.lock().unwrap(), false).unwrap().events));
    app.run_command("ui.timeline.save");
    app.run_command("ui.timeline.replay");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(!Arc::ptr_eq(&initial, &app.displayed_access(&app.engine.lock().unwrap(), false).unwrap().events));
    assert!(!app.range_command("goto_in"));
    app.run_command("ui.timeline.delete");
    assert!(app.engine.lock().unwrap().require_scenario().unwrap().timeline_views().is_empty());
    app.timeline.view_name = "Ground".into();
    app.engine.lock().unwrap().execute("scenario.demo", &json!({})).unwrap();
    frame(&mut app, &ctx, vec![]);
    assert!(app.timeline.view_name.is_empty() && app.timeline.view_status.is_empty());
}

#[test]
fn timeline_station_tracks_keep_order_seek_and_visibility_independent() {
    let (mut app, ctx) = fixture();
    app.run_command("ui.timeline.stations");
    assert!(app.panel_analysis.is_some());
    crate::tests::finish_panel_analysis(&mut app);
    let first = frame(&mut app, &ctx, vec![]);
    let a = "Goldstone → ISS (ZARYA)";
    let b = "Madrid → ISS (ZARYA)";
    assert!(first.has(a) && first.has(b), "{:?}", first.text);
    let head = |data: &Frame, name: &str, offset| {
        let y = data.text.iter().find(|(s, p)| s == name && p.y < data.track.bottom()).unwrap().1.y;
        egui::pos2(data.track.left() + offset, y)
    };
    assert!(head(&first, a, 44.0).y < head(&first, b, 44.0).y);
    click(&mut app, &ctx, head(&first, a, 44.0));
    let selected = frame(&mut app, &ctx, vec![]);
    assert_eq!(selected.text.iter().filter(|(s, _)| s == a).count(), 2);
    click(&mut app, &ctx, selected.position("Move track down"));
    let second = frame(&mut app, &ctx, vec![]);
    assert!(head(&second, a, 44.0).y > head(&second, b, 44.0).y);
    click(&mut app, &ctx, head(&second, b, 15.0));
    let third = frame(&mut app, &ctx, vec![]);
    assert_eq!(third.text.iter().filter(|(s, _)| s == "No access intervals").count(), 2);
    click(&mut app, &ctx, third.position("Zoom +"));
    let zoomed = frame(&mut app, &ctx, vec![]);
    assert!(zoomed.has("2×"));
    let pos = egui::pos2(zoomed.track.right() - 9.0, zoomed.track.bottom() - 8.0);
    click(&mut app, &ctx, pos);
    assert_eq!(app.engine.lock().unwrap().minutes, 0.0);
    let panned = frame(&mut app, &ctx, vec![]);
    assert!(panned.has("0.0000") && panned.has("0.1250"));
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":-0.125})).unwrap();
    let follow = frame(&mut app, &ctx, vec![]);
    assert!(follow.has("-0.1250") && follow.text.iter().all(|(s, _)| s != "0.1250"));
    app.run_command("ui.timeline.fit");
    app.run_command("ui.timeline.height");
    let compact = frame(&mut app, &ctx, vec![]);
    assert!(compact.has("1×") && compact.track.height() < first.track.height());
    assert!(app.timeline_command("remove"));
    app.run_command("ui.window.time");
    app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":11.0})).unwrap();
    app.run_command("ui.window.time");
    let replaced = frame(&mut app, &ctx, vec![]);
    assert!(!replaced.has(a) && !replaced.has(b));
}

#[test]
fn station_preset_selects_concurrency_only_after_a_complete_batch() {
    let (mut app, ctx) = fixture();
    app.timeline.startup_intervals = Some("ui.timeline.coincidence");
    app.run_command("ui.timeline.stations");
    assert!(app.timeline.startup_intervals.is_none());
    assert!(!app.interval_command("coincidence"));
    crate::tests::finish_panel_analysis(&mut app);
    let screen = frame(&mut app, &ctx, vec![]);
    assert!(screen.has("Copy CSV") && screen.has("Decrease minimum objects") && screen.has("Increase minimum objects"));
    app.run_command("ui.timeline.intervals");
    assert!(!frame(&mut app, &ctx, vec![]).has("Copy CSV"));
}

#[test]
fn timeline_station_batch_stops_on_cancel_or_edit_and_refuses_overflow() {
    let (mut app, ctx) = fixture();
    for cancel in [true, false] {
        app.run_command("ui.timeline.stations");
        assert!(app.panel_analysis.is_some());
        if cancel {
            assert!(app.cancel_analysis());
        } else {
            app.access_los = !app.access_los;
        }
        crate::tests::finish_panel_analysis(&mut app);
        let data = frame(&mut app, &ctx, vec![]);
        assert!(!data.has("Madrid") && !data.has("Goldstone"));
        assert!(app.access_run.is_none());
    }
    for i in 0..8 {
        app.engine.lock().unwrap().require_scenario_mut().unwrap().add_facility(&format!("Capacity{i}"), 0.0, 0.0, 0.0, None).unwrap();
    }
    app.run_command("ui.timeline.stations");
    assert!(app.panel_analysis.is_none());
    assert!(frame(&mut app, &ctx, vec![]).has("Track limit"));
}

#[test]
fn timeline_drag_reorders_pins_and_linked_reports_follow_the_selected_result() {
    let (mut app, ctx) = fixture();
    let first = [(-0.0625, 0.0)];
    let second = [(0.0, 0.0625)];
    install(&mut app, &first);
    assert!(app.timeline_command("pin"));
    app.access_from = Some("Madrid".into());
    install(&mut app, &second);
    assert!(app.timeline_command("pin"));
    let start = frame(&mut app, &ctx, vec![]);
    let point = |y| egui::pos2(start.track.left() + 60.0, start.track.top() + y);
    click(&mut app, &ctx, point(79.0));
    assert_eq!(app.access_overlay(&app.engine.lock().unwrap()).unwrap().windows, first);
    app.report_format = "csv".into();
    let report = frame(&mut app, &ctx, vec![]).position("Report");
    click(&mut app, &ctx, report);
    assert!(app.windows.inspector && app.active_tab == RightTab::Report);
    crate::tests::finish_panel_analysis(&mut app);
    assert!(!app.report_content.is_empty());
    click(&mut app, &ctx, point(113.0));
    assert!(app.clear_stale_preview());
    assert!(app.report_content.is_empty());
    app.generate_report();
    click(&mut app, &ctx, point(79.0));
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.is_empty());
    frame(&mut app, &ctx, vec![Event::PointerMoved(point(79.0)), button(point(79.0), true)]);
    frame(&mut app, &ctx, vec![Event::PointerMoved(point(113.0))]);
    frame(&mut app, &ctx, vec![button(point(113.0), false)]);
    let after = frame(&mut app, &ctx, vec![]);
    let order: Vec<_> = after.text.iter().filter(|(s, p)| after.track.contains(*p) && s.contains("→ ISS")).map(|(s, _)| s.as_str()).collect();
    assert_eq!(order, ["Madrid → ISS (ZARYA)", "Goldstone → ISS (ZARYA)"]);
    assert_eq!(app.engine.lock().unwrap().minutes, 0.0);
    assert!(app.timeline_command("visibility"));
    assert!(app.access_overlay(&app.engine.lock().unwrap()).is_none());
    app.run_command("ui.window.time");
    assert_eq!(app.access_overlay(&app.engine.lock().unwrap()).unwrap().windows, second);
}

#[test]
fn timeline_access_report_seeks_original_edges_and_rejects_partial_tables() {
    let (mut app, ctx) = fixture();
    let bounds = (-0.100000018, 0.078912345);
    install(&mut app, &[bounds]);
    app.run_command("ui.timeline.report");
    crate::tests::finish_panel_analysis(&mut app);
    let screen = panel(&mut app, &ctx, StkApp::draw_report, vec![]);
    assert!(screen.has("Access gaps") && screen.has("Unverified"));
    for m in [bounds.0, bounds.1] {
        app.playing = true;
        choose(&mut app, &ctx, StkApp::draw_report, &format!("{m:.5}"));
        assert_eq!(app.engine.lock().unwrap().minutes, m);
        assert!(!app.playing);
    }
    for invalid in [json!({"count":1,"samples":[]}), json!({"count":0,"content":"partial","samples":[]})] {
        let (revision, draft) = app.report_preview.take().unwrap();
        app.report_content.clear();
        app.finish_report(draft, crate::analysis::ReportOutput::Preview, Ok((invalid, revision)));
        assert!(app.report_preview.is_none() && app.report_content.is_empty() && app.report_status.contains("Report failed"));
        app.run_command("ui.timeline.report");
        crate::tests::finish_panel_analysis(&mut app);
    }
}

#[test]
fn timeline_access_never_downgrades_damaged_solve_evidence_to_raw_windows() {
    let (mut app, _) = fixture();
    let mut e = app.engine.lock().unwrap();
    let request = json!({"from":"Goldstone","to":"ISS (ZARYA)","constraints":app.access_constraints()});
    let row = e.execute("access.compute", &request).unwrap();
    let revision = e.scene_revision().unwrap();
    drop(e);
    for remove in ["context", "digest", "events"] {
        let mut malformed = row.clone();
        match remove {
            "context" => {
                malformed.as_object_mut().unwrap().remove("stateContext");
            }
            "digest" => {
                malformed["stateContext"]["access"]["contextSha256"] = json!("bad");
            }
            _ => {
                malformed["stateContext"]["access"]["events"] = json!(null);
            }
        }
        app.finish_access("Goldstone".into(), "ISS (ZARYA)".into(), app.access_constraints(), Ok((malformed, revision.clone())));
        assert!(app.access_run.is_none(), "{remove}");
    }
    app.finish_access("Goldstone".into(), "ISS (ZARYA)".into(), app.access_constraints(), Ok((row, revision)));
    assert!(app.access_run.as_ref().unwrap().evidence.is_some());
}

#[test]
fn timeline_access_report_checks_the_solved_track_before_publication() {
    let (mut app, _) = fixture();
    app.compute_access("Goldstone", "ISS (ZARYA)");
    crate::tests::finish_panel_analysis(&mut app);
    let digest = app.access_run.as_ref().unwrap().evidence.as_ref().unwrap().context_sha256().to_string();
    app.run_command("ui.timeline.report");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.contains(&digest));
    // Perturb the clip independently of its evidence. The report worker must
    // never publish earlier or altered rows under a matching source hash.
    app.access_run.as_mut().unwrap().overlay.windows = vec![(-0.04, 0.04)];
    app.run_command("ui.timeline.report");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_preview.is_none() && app.report_content.is_empty() && app.report_status.contains("Inputs changed"), "{}", app.report_status);
}

#[test]
fn timeline_repeating_a_pinned_job_keeps_the_matching_linked_report() {
    let (mut app, ctx) = fixture();
    let rows = [(-0.04, 0.04)];
    install(&mut app, &rows);
    assert!(app.timeline_command("pin"));
    app.timeline.begin_run();
    install(&mut app, &rows);
    app.report_kind = "access".into();
    app.report_use_access = true;
    app.generate_report();
    let screen = frame(&mut app, &ctx, vec![]);
    assert_eq!(screen.text.iter().filter(|(s, _)| s == "Goldstone → ISS (ZARYA)").count(), 2);
    crate::tests::finish_panel_analysis(&mut app);
    assert!(!app.report_content.is_empty());
}

#[test]
fn timeline_real_clip_hit_precedes_an_adjacent_short_clips_padding() {
    let (mut app, ctx) = fixture();
    install(&mut app, &[(-0.125, 0.0), (0.00025, 0.0005)]);
    let data = frame(&mut app, &ctx, vec![]);
    let x = data.track.left() + data.track.width() * 0.61 - 0.75;
    click(&mut app, &ctx, egui::pos2(x, data.track.top() + 79.0));
    assert_eq!(app.engine.lock().unwrap().minutes, -0.0625);
}

#[test]
fn timeline_batch_prefers_the_tree_when_access_has_no_destination() {
    let (mut app, ctx) = fixture();
    app.access_to = None;
    app.selected = Some("GPS BIIR-5".into());
    let screen = frame(&mut app, &ctx, vec![]);
    assert!(screen.has("All stations → GPS BIIR-5"));
    app.run_command("ui.timeline.stations");
    assert_eq!(app.access_to.as_deref(), Some("GPS BIIR-5"));
    assert!(app.cancel_analysis());
    crate::tests::finish_panel_analysis(&mut app);
}

#[test]
fn timeline_pins_and_live_windows_expire_when_embedded_clocks_change_in_place() {
    let (mut app, ctx) = fixture();
    for shift_epoch in [true, false] {
        install(&mut app, &[(-0.04, 0.04)]);
        assert!(app.timeline_command("pin"));
        {
            let mut e = app.engine.lock().unwrap();
            let scene = e.require_scenario_mut().unwrap();
            if shift_epoch {
                scene.start = scene.time_at(1439.875).unwrap();
                scene.stop = scene.time_at(1440.125).unwrap();
                scene.epoch = scene.time_at(1440.0).unwrap();
            } else {
                scene.access.step_seconds += 1.0;
            }
        }
        assert!(app.access_overlay(&app.engine.lock().unwrap()).is_none());
        assert!(app.current_access(&app.engine.lock().unwrap()).is_none());
        assert!(!frame(&mut app, &ctx, vec![]).has("Goldstone"));
    }
}

#[test]
fn timeline_a_newly_pinned_result_cannot_inherit_a_press_on_another_track() {
    for label in ["Unpin track", "#1"] {
        let (mut app, ctx) = fixture();
        install(&mut app, &[(-0.04, 0.0)]);
        assert!(app.timeline_command("pin"));
        let before = frame(&mut app, &ctx, vec![]);
        let pos = before.position(label);
        frame(&mut app, &ctx, vec![Event::PointerMoved(pos), button(pos, true)]);
        app.access_from = Some("Madrid".into());
        install(&mut app, &[(0.0, 0.04)]);
        assert!(app.timeline_command("pin"));
        frame(&mut app, &ctx, vec![button(pos, false)]);
        assert_eq!(app.engine.lock().unwrap().minutes, 0.0);
        assert!(!app.timeline_command("pin"));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn interval_preview_validates_exact_ticks_instead_of_subtracting_minute_fields() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &json!({})).unwrap();
    let mut report = engine
        .execute(
            "report.preview",
            &json!({"kind":"access","format":"csv","fromMinutes":-1.,"toMinutes":1.,
        "windows":[{"start":-1.4e-9/60.,"end":1.4e-9/60.}]}),
        )
        .unwrap();
    assert_eq!(report["intervalSummary"]["accessNs"], "2");
    assert!(crate::analysis::AccessPreview::read(&mut report.clone()).is_some());
    for (path, bad) in [
        ("/intervalSummary/spanNs", json!("1")),
        ("/intervalSummary/gapNs", json!("0")),
        ("/samples/0/durationMinutes", json!(2.8e-9 / 60.)),
        ("/intervalSummary/algorithm", json!("access-intervals-v1")),
    ] {
        let mut edited = report.clone();
        *edited.pointer_mut(path).unwrap() = bad;
        assert!(crate::analysis::AccessPreview::read(&mut edited).is_none(), "{path}");
    }
    let from_run = |v| AccessRun::from_result("a".into(), "b".into(), Default::default(), engine.scene_revision().unwrap(), v);
    let run = from_run(json!({"windows":[{"startMinutes":-1.4e-9/60.,"endMinutes":1.4e-9/60.}]})).unwrap();
    assert_eq!(run.duration_minutes, 2. / 60e9);
    assert_eq!(run.spans[0].duration_ns, 2);
    assert!(from_run(json!({"windows":[{"startMinutes":0.,"endMinutes":1e-15}]})).is_none());
    report["intervalSummary"]["accessNs"] = json!("3");
    assert!(crate::analysis::AccessPreview::read(&mut report).is_none());
}

/// Independent reference for the small ISS cases. Merge by start time,
/// intersect by pairs and walk the uncovered spans with a cursor.
#[cfg(not(target_arch = "wasm32"))]
fn check_iss_interval_sets(reply: &serde_json::Value) {
    let spans = |group: &serde_json::Value| {
        group["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| (w["startMinutes"].as_f64().unwrap(), w["endMinutes"].as_f64().unwrap()))
            .collect::<Vec<_>>()
    };
    let inputs: Vec<_> = reply["tracks"].as_array().unwrap().iter().map(spans).collect();
    let merge = |mut windows: Vec<(f64, f64)>| {
        windows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut result: Vec<(f64, f64)> = Vec::new();
        for (a, b) in windows {
            if let Some(prev) = result.last_mut().filter(|p| p.1 >= a) {
                prev.1 = prev.1.max(b);
            } else {
                result.push((a, b));
            }
        }
        result
    };
    let any = merge(inputs.iter().flatten().copied().collect());
    let mut all = vec![(0.0_f64, 1440.0_f64)];
    for row in &inputs {
        let mut pairs = Vec::new();
        for &(a, b) in &all {
            for &(c, d) in row {
                if a.max(c) < b.min(d) {
                    pairs.push((a.max(c), b.min(d)));
                }
            }
        }
        all = merge(pairs);
    }
    let mut cursor = 0.0;
    let mut gaps = Vec::new();
    for &(a, b) in &any {
        if a > cursor {
            gaps.push((cursor, a));
        }
        cursor = b;
    }
    if cursor < 1440.0 {
        gaps.push((cursor, 1440.0));
    }
    let report = &reply["intervalReport"];
    assert_eq!(report["trackCount"], inputs.len());
    assert_eq!(report["startMinutes"], 0.0);
    assert_eq!(report["stopMinutes"], 1440.0);
    for (key, expected) in [("any", any), ("all", all), ("gaps", gaps)] {
        assert_eq!(spans(&report[key]), expected, "{key}");
        let ns = |m: f64| stkcraft_time::TimeSpan::from_seconds_f64(m * 60.).unwrap().as_nanoseconds();
        let total: i128 = expected.iter().map(|&(a, b)| ns(b) - ns(a)).sum();
        assert_eq!(report[key]["totalNs"], total.to_string());
        assert_eq!(report[key]["totalSeconds"], total as f64 / 1e9);
    }
}

/// End-to-end interaction on a pinned NASA ISS OEM. This measures agreement
/// between software paths, not trajectory accuracy or parity with another tool.
// The same digest-pinned run supplies solver windows to the UI, while
// an independent ordered list determines what each arrow should visit.
#[cfg(not(target_arch = "wasm32"))]
fn check_iss_navigation(app: &mut StkApp, ctx: &egui::Context, scope: &str, edges: &[(f64, &str)], visible: bool) {
    let shared = app.engine.clone();
    let revision = shared.lock().unwrap().scene_revision();
    let original = shared.lock().unwrap().minutes;
    let mut sorted = edges.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (start, key, reverse) in [(0., egui::Key::ArrowDown, false), (1440., egui::Key::ArrowUp, true)] {
        shared.lock().unwrap().execute("time.set", &json!({"minutes":start})).unwrap();
        if reverse {
            sorted.reverse();
        }
        let mut route = Vec::new();
        let modifiers = if visible { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
        for &(want, site) in sorted.iter().filter(|(at, _)| *at != start) {
            mark_key(app, ctx, key, modifiers);
            let got = shared.lock().unwrap().minutes;
            assert_eq!(got, want, "{scope} {reverse} {site}");
            assert!(!app.playing);
            let source = app.displayed_access(&shared.lock().unwrap(), false).map(|r| r.overlay.from.as_str());
            if visible {
                assert_eq!(app.selected.as_deref(), Some(site));
            }
            assert_eq!(source, (!site.is_empty()).then_some(site));
            route.push((got, source.map(str::to_owned)));
        }
        let final_time = shared.lock().unwrap().minutes;
        mark_key(app, ctx, key, modifiers);
        assert_eq!(shared.lock().unwrap().minutes, final_time);
        println!("P2J_ROUTE {}", json!({"scope":scope,"reverse":reverse,"fromMinutes":start,"route":route,"endMinutes":final_time}));
    }
    shared.lock().unwrap().execute("time.set", &json!({"minutes":original})).unwrap();
    assert_eq!(revision, shared.lock().unwrap().scene_revision());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the pinned external STKCRAFT_ISS_OEM_XML"]
fn timeline_iss_checks_every_row_against_access_and_csv() {
    let source = std::env::var_os("STKCRAFT_ISS_OEM_XML").expect("set STKCRAFT_ISS_OEM_XML");
    let hash = "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad";
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"ISS"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2026-12-18T12:00:00Z"})).unwrap();
    let scenario = engine.require_scenario_mut().unwrap();
    scenario.start = scenario.epoch;
    scenario.stop = scenario.time_at(1440.0).unwrap();
    engine.execute("access.settings", &json!({"stepSeconds":5,"toleranceSeconds":0.1})).unwrap();
    // Only the private test copy is removed to exercise missing-source replay.
    let folder = std::env::temp_dir().join(format!("stkcraft-iss-views-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join("source.xml");
    std::fs::copy(source, &path).unwrap();
    engine.execute("object.import.oem", &json!({"path":path,"sha256":hash,"name":"Nodes"})).unwrap();
    let loaded = engine
        .execute(
            "object.import.oem",
            &json!({"path":path,"sha256":hash,"name":"Cubic",
        "missingInterpolation":{"method":"HERMITE","degree":3}}),
        )
        .unwrap();
    assert_eq!(loaded["sha256"], hash);
    // ILRS approximate positions. Heights converted from metres to km,
    // with no datum correction. See the P2b evidence for the three sources.
    let stations = [("YARL", -29.0464, 115.3467, 0.244), ("GRZL", 47.0671, 15.4933, 0.5394), ("GODL", 39.0206, -76.82770, 0.019184)];
    for (station, lat, lon, height) in stations {
        engine.execute("object.create.facility", &json!({"name":station,"body":"earth","lat":lat,"lon":lon,"height":height})).unwrap();
    }
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    app.access_from = Some("YARL".into());
    app.access_to = Some("Cubic".into());
    app.access_min_elevation_on = false;
    app.access_los = true;
    app.windows.timeline = true;
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let screen = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, screen.position("All stations → Cubic"));
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.timeline.batch.is_none());
    let mut tracks = Vec::new();
    let mut all_edges = Vec::new();
    for (station, lat, lon, height) in stations {
        let screen = frame(&mut app, &ctx, vec![]);
        let name = format!("{station} → Cubic");
        let y = screen.text.iter().find(|(s, p)| *s == name && p.y < screen.track.bottom()).unwrap().1.y;
        click(&mut app, &ctx, egui::pos2(screen.track.left() + 55.0, y));
        let selected = app.displayed_access(&shared.lock().unwrap(), false).unwrap();
        assert_eq!(selected.overlay.from, station);
        let rows = selected.overlay.windows.clone();
        assert_eq!(selected.events.len(), rows.len());
        let fixed = shared
            .lock()
            .unwrap()
            .execute("access.compute", &json!({"from":station,"to":"Cubic","searchMode":"fixed","constraints":["los"]}))
            .unwrap();
        assert_eq!(fixed["eopSource"], "zero_default");
        let intervals = fixed["windows"].as_array().unwrap();
        assert!(!intervals.is_empty());
        let control = shared
            .lock()
            .unwrap()
            .execute(
                "report.generate",
                &json!({"kind":"access","format":"csv","from":station,"to":"Cubic",
        "searchMode":"fixed","constraints":["los"]}),
            )
            .unwrap();
        let expected_csv = control["content"].as_str().unwrap();
        assert_eq!(rows.len(), intervals.len());
        let mut record = Vec::new();
        for (i, &(a, b)) in rows.iter().enumerate() {
            // Compare raw interval boundaries before using presentation labels.
            assert_eq!(intervals[i]["startMinutes"].as_f64(), Some(a));
            assert_eq!(intervals[i]["endMinutes"].as_f64(), Some(b));
            if i > 0 && i % 6 == 0 {
                let next = frame(&mut app, &ctx, vec![]).position("Next page");
                click(&mut app, &ctx, next);
            }
            let labels = {
                let locked = shared.lock().unwrap();
                let scene = locked.require_scenario().unwrap();
                [clock_expected(scene, a), format!("#{}", i + 1), clock_expected(scene, b)]
            };
            let mut clicks = vec![];
            for (label, instant) in labels.iter().zip([a, a + (b - a) * 0.5, b]) {
                let screen = frame(&mut app, &ctx, vec![]);
                let pos = screen.position(label);
                app.playing = true;
                #[allow(clippy::disallowed_methods, reason = "This opt-in timing probe is compiled only for native test builds")]
                let started = std::time::Instant::now();
                click(&mut app, &ctx, pos);
                let elapsed = started.elapsed().as_micros();
                let actual = shared.lock().unwrap().minutes;
                assert_eq!(actual, instant);
                assert!(!app.playing);
                let after = frame(&mut app, &ctx, vec![]);
                assert!(after.has("Source elevation mask"));
                assert!(!after.has("Boundary cause unavailable"));
                assert_eq!(app.active_access(&shared.lock().unwrap()).unwrap().0, station);
                clicks.push(json!({"timeMinutes":actual,"pressReleaseUs":elapsed}));
            }
            record.push(json!({"startMinutes":a,"endMinutes":b,"clicks":clicks}));
        }
        app.report_kind = "access".into();
        app.report_format = "csv".into();
        app.generate_report();
        crate::tests::finish_panel_analysis(&mut app);
        // The fixed and adaptive grids may have different context hashes.
        // Compare their raw rows, then bind the preview to the selected solve.
        let warning = expected_csv.lines().next().unwrap();
        assert!(warning.starts_with("# EOP: zero_default") && warning.contains("unverified"));
        assert_eq!(app.report_content.lines().next(), Some(warning));
        assert!(app.report_content.lines().filter(|s| !s.starts_with('#')).eq(expected_csv.lines().filter(|s| !s.starts_with('#'))));
        let digest = app.displayed_access(&shared.lock().unwrap(), false).unwrap().evidence.as_ref().unwrap().context_sha256().to_string();
        assert!(app.report_content.contains(&digest), "{}", app.report_status);
        let mut seeks = Vec::new();
        for &(start, end) in &rows {
            for m in [start, end] {
                app.playing = true;
                choose(&mut app, &ctx, StkApp::draw_report, &format!("{m:.5}"));
                assert!(!app.playing);
                let got = shared.lock().unwrap().minutes;
                assert_eq!(got, m);
                seeks.push(got);
            }
        }
        let revision = shared.lock().unwrap().scene_revision();
        let original_csv = app.report_content.clone();
        let mut playback = Vec::new();
        let saved_speed = app.speed;
        app.speed = 1.;
        for &(a, b) in &rows {
            let set = |m: f64| shared.lock().unwrap().execute("time.set", &json!({"minutes":m})).unwrap();
            let now = || shared.lock().unwrap().minutes;
            set(a.midpoint(b));
            let before = now();
            mark_key(&mut app, &ctx, egui::Key::X, egui::Modifiers::NONE);
            assert_eq!(now(), before);
            mark_key(&mut app, &ctx, egui::Key::I, egui::Modifiers::SHIFT);
            let left = now();
            mark_key(&mut app, &ctx, egui::Key::O, egui::Modifiers::SHIFT);
            let right = now();
            assert_eq!((left, right), (a, b));
            let screen = frame(&mut app, &ctx, vec![]);
            click(&mut app, &ctx, screen.position("Loop range"));
            assert!(app.playing);
            assert_eq!(now(), a);
            // One quarter of a second after the stop, after two full periods.
            let dt = (b - a) * 120. + 0.25;
            app.advance(dt);
            let wrapped = now();
            assert!((a..b).contains(&wrapped));
            assert!(((wrapped - a) * 60. - 0.25).abs() < 1e-8);
            app.run_command("ui.timeline.clear_range");
            assert!(!app.playing);
            assert_eq!(now(), wrapped);
            playback.push(json!({"midMinutes":before,"inMinutes":left,"outMinutes":right,"dtSeconds":dt,"wrappedMinutes":wrapped}));
        }
        let edges = rows.iter().flat_map(|&(a, b)| [(a, station), (b, station)]).collect::<Vec<_>>();
        check_iss_navigation(&mut app, &ctx, station, &edges, false);
        all_edges.extend(edges);
        let mut reverse_rows = Vec::new();
        app.run_command("ui.timeline.rate_10");
        for &(a, b) in &rows {
            shared.lock().unwrap().execute("time.set", &json!({"minutes":a.midpoint(b)})).unwrap();
            app.run_command("ui.timeline.mark_clip");
            app.run_command("ui.timeline.loop_range");
            let now = || shared.lock().unwrap().minutes;
            assert_eq!(now(), a);
            let origin = shared.lock().unwrap().current_epoch().unwrap();
            mark_key(&mut app, &ctx, egui::Key::ArrowRight, egui::Modifiers::NONE);
            let plus = now();
            let increment = shared.lock().unwrap().current_epoch().unwrap().duration_since(origin).unwrap().as_nanoseconds();
            assert_eq!(increment, 1_000_000_000);
            mark_key(&mut app, &ctx, egui::Key::ArrowLeft, egui::Modifiers::NONE);
            let restored = now();
            assert_eq!(shared.lock().unwrap().current_epoch().unwrap(), origin);
            mark_key(&mut app, &ctx, egui::Key::J, egui::Modifiers::NONE);
            assert!(app.playing && app.speed == -10.);
            let dt = ((b - a) * 120. + 0.25) / 10.;
            app.advance(dt);
            let reversed = now();
            assert!(((b - reversed) * 60. - 0.25).abs() < 1e-8);
            mark_key(&mut app, &ctx, egui::Key::K, egui::Modifiers::NONE);
            assert!(!app.playing);
            app.run_command("ui.timeline.clear_range");
            reverse_rows.push(json!({"inMinutes":a,"outMinutes":b,"plusMinutes":plus,"restoredMinutes":restored,"speed":app.speed,"dtSeconds":dt,"reversedMinutes":reversed}));
            mark_key(&mut app, &ctx, egui::Key::L, egui::Modifiers::NONE);
            assert!(app.playing && app.speed == 10.);
            app.run_command("ui.timeline.pause");
        }
        println!("P2J_ISS {}", json!({"station":station,"contextSha256":digest,"checks":reverse_rows}));
        app.speed = saved_speed;
        assert_eq!(shared.lock().unwrap().scene_revision(), revision);
        assert_eq!(app.displayed_access(&shared.lock().unwrap(), false).unwrap().overlay.windows, rows);
        assert_eq!(app.report_content, original_csv);
        assert!(app.report_preview.is_some());
        println!("P2I_ISS {}", json!({"station":station,"contextSha256":digest,"speed":1.0,"marks":playback}));
        println!("P2H_ISS {}", json!({"station":station,"contextSha256":digest,"csv":app.report_content,"seeks":seeks}));
        tracks.push(json!({"station":station,"lat":lat,"lon":lon,"heightKm":height,"windows":record,"csv":app.report_content,
        "computedWarning":warning,"fixedEvaluations":fixed.pointer("/stateContext/access/search/evaluations")}));
    }
    check_iss_navigation(&mut app, &ctx, "visible", &all_edges, true);
    choose(&mut app, &ctx, StkApp::draw_tree, "GODL");
    assert_eq!(app.displayed_access(&shared.lock().unwrap(), false).unwrap().overlay.from, "GODL");
    let original = shared.lock().unwrap().execute("access.compute", &json!({"from":"GODL","to":"Cubic","constraints":["los"]})).unwrap();
    app.run_command("ui.timeline.up");
    app.run_command("ui.timeline.visibility");
    app.run_command("ui.timeline.in");
    app.run_command("ui.timeline.height");
    app.run_command("ui.timeline.views");
    app.timeline.view_name = "Daily".into();
    // A temporary solo must never become the persistent visibility mask.
    app.run_command("ui.timeline.solo");
    assert_eq!(app.access_overlay(&shared.lock().unwrap()).unwrap().from, "GODL");
    let editor = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, editor.position("Save view"));
    let project = json!({"path":folder.join("daily.stkcraft")});
    let listed = shared.lock().unwrap().execute("timeline.list", &json!({})).unwrap();
    let definition = &listed["views"][0];
    assert_eq!(definition["selected"], 1);
    assert_eq!(definition["tracks"][1]["visible"], false);
    assert_eq!(definition["zoomPower"], 1);
    assert_eq!(definition["compact"], true);
    shared.lock().unwrap().execute("scenario.save", &project).unwrap();
    let mut fresh = Engine::new();
    fresh.execute("scenario.load", &project).unwrap();
    assert_eq!(fresh.execute("timeline.list", &json!({})).unwrap(), listed);
    let mut reopened = StkApp::new(Arc::new(Mutex::new(fresh)));
    reopened.language = Language::En;
    reopened.run_command("ui.timeline.views");
    let first = frame(&mut reopened, &ctx, vec![]);
    assert!(reopened.panel_analysis.is_none() && !first.has("GODL → Cubic"));
    click(&mut reopened, &ctx, first.position("Recompute view"));
    crate::tests::finish_panel_analysis(&mut reopened);
    let ready = frame(&mut reopened, &ctx, vec![]);
    assert!(ready.has("View recomputed") && ready.has("2×"), "{:?}", ready.text);
    assert!(reopened.access_overlay(&reopened.engine.lock().unwrap()).is_none());
    let active = reopened.displayed_access(&reopened.engine.lock().unwrap(), false).unwrap();
    assert_eq!(active.overlay.from, "GODL");
    assert_eq!(original.pointer("/stateContext/access/events").unwrap().as_array().unwrap(), active.events.as_ref());
    let shared = reopened.engine.clone();
    let initial_minutes = shared.lock().unwrap().minutes;
    let initial_revision = shared.lock().unwrap().scene_revision();
    let solo_edges = all_edges.iter().copied().filter(|(_, name)| *name == "GODL").collect::<Vec<_>>();
    let original_windows = active.overlay.windows.clone();
    mark_key(&mut reopened, &ctx, egui::Key::S, egui::Modifiers::NONE);
    assert_eq!(reopened.access_overlay(&shared.lock().unwrap()).unwrap().windows, original_windows);
    check_iss_navigation(&mut reopened, &ctx, "solo_GODL", &solo_edges, true);
    reopened.run_command("ui.timeline.solo");
    assert!(reopened.access_overlay(&shared.lock().unwrap()).is_none());
    assert_eq!(shared.lock().unwrap().execute("timeline.list", &json!({})).unwrap(), listed);
    assert_eq!(shared.lock().unwrap().minutes, initial_minutes);
    let mut selection_checks = Vec::new();
    let mut aer_checks = Vec::new();
    reopened.view = View::Map;
    let mut last_y = 0.0;
    for station in ["YARL", "GODL", "GRZL"] {
        let data = tracks.iter().find(|row| row["station"] == station).unwrap();
        let screen = frame(&mut reopened, &ctx, vec![]);
        let y = screen.text.iter().find(|(s, p)| *s == format!("{station} → Cubic") && p.y < screen.track.bottom()).unwrap().1.y;
        assert!(y > last_y);
        last_y = y;
        click(&mut reopened, &ctx, egui::pos2(screen.track.left() + 55.0, y));
        assert_eq!(reopened.selected.as_deref(), Some(station));
        let mut methods = Vec::new();
        for method in ["tree", "legend", "map"] {
            reopened.run_command("ui.timeline.next");
            assert_ne!(reopened.selected.as_deref(), Some(station));
            match method {
                "tree" => choose(&mut reopened, &ctx, StkApp::draw_tree, station),
                "legend" => choose(&mut reopened, &ctx, StkApp::draw_legend, station),
                _ => {
                    let pos = {
                        let e = shared.lock().unwrap();
                        let (x, y) = map_object_position(e.require_scenario().unwrap(), station, e.minutes, 900, 900, &|name, frame, t| {
                            e.interactive_mission_state(name, frame, t)
                        })
                        .unwrap();
                        egui::pos2(x, y)
                    };
                    panel(&mut reopened, &ctx, StkApp::draw_map_canvas, vec![]);
                    panel(&mut reopened, &ctx, StkApp::draw_map_canvas, vec![Event::PointerMoved(pos), button(pos, true)]);
                    panel(&mut reopened, &ctx, StkApp::draw_map_canvas, vec![button(pos, false)]);
                }
            }
            assert_eq!(reopened.selected.as_deref(), Some(station), "{method}");
            assert!(panel(&mut reopened, &ctx, StkApp::draw_properties, vec![]).has(station));
            let e = shared.lock().unwrap();
            assert_eq!(reopened.view_scene_options(&e, None).selected.as_deref(), Some(station));
            let pair = &reopened.displayed_access(&e, false).unwrap().overlay;
            assert_eq!((pair.from.as_str(), pair.to.as_str()), (station, "Cubic"));
            assert_eq!(e.minutes, initial_minutes);
            assert_eq!(e.scene_revision(), initial_revision);
            methods.push(json!({"method":method,"from":pair.from,"to":pair.to,"minutes":e.minutes}));
        }
        let selected = reopened.displayed_access(&reopened.engine.lock().unwrap(), false).unwrap();
        assert_eq!(selected.overlay.from, station);
        let rows = data["windows"].as_array().unwrap();
        assert_eq!(selected.overlay.windows.len(), rows.len());
        for (&(a, b), entry) in selected.overlay.windows.iter().zip(rows) {
            assert_eq!(entry["startMinutes"], a);
            assert_eq!(entry["endMinutes"], b);
        }
        reopened.report_format = "csv".into();
        reopened.run_command("ui.timeline.report");
        crate::tests::finish_panel_analysis(&mut reopened);
        assert_eq!(data["csv"], reopened.report_content);
        selection_checks.push(json!({"station":station,"picks":methods,"csvMatches":true}));
        reopened.run_command("ui.timeline.aer");
        crate::tests::finish_panel_analysis(&mut reopened);
        let samples = reopened.report_preview.as_ref().unwrap().1.aer.clone().unwrap();
        let (lat, lon) = (data["lat"].as_f64().unwrap().to_radians(), data["lon"].as_f64().unwrap().to_radians());
        // Form a local tangent basis by cross products with the Earth's pole.
        // Use the angle to north and the vertical projection independently
        // of the application's ENU rotation and atan2 implementation.
        let up = Vec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
        let east = Vec3::new(0., 0., 1.).cross(up).normalized().unwrap();
        let north = up.cross(east);
        {
            let engine = shared.lock().unwrap();
            let mission = engine.mission_snapshot();
            let mut seen = 0;
            for (i, w) in rows.iter().enumerate() {
                let part = samples.iter().filter(|r| r.window == i + 1).collect::<Vec<_>>();
                assert_eq!(part[0].minutes, w["startMinutes"]);
                assert_eq!(part.last().unwrap().minutes, w["endMinutes"]);
                for r in part {
                    let state = |name| mission.mission_state(name, stkcraft_scenario::Frame::Ecef, r.minutes).unwrap().position;
                    let d = state("Cubic") - state(station);
                    let h = d - up.scale(d.dot(up));
                    let cos = h.normalized().unwrap().dot(north).clamp(-1., 1.);
                    let az = (cos.acos().to_degrees() * d.dot(east).signum()).rem_euclid(360.);
                    let el = d.normalized().unwrap().dot(up).asin().to_degrees();
                    let difference = (az - r.azimuth_deg.unwrap()).abs();
                    assert!(difference.min(360. - difference) < 1e-8);
                    assert!((el - r.elevation_deg).abs() < 1e-9);
                    assert!((d.norm() - r.range_km).abs() < 1e-9);
                    seen += 1;
                }
            }
            assert_eq!(seen, samples.len());
        }
        let csv = reopened.report_content.clone();
        let screen = panel(&mut reopened, &ctx, StkApp::draw_report, vec![]);
        let first = samples[0];
        let start_label = screen.text.iter().find(|(s, _)| s.contains(&format!("{:.4}", first.minutes))).unwrap().0.clone();
        choose(&mut reopened, &ctx, StkApp::draw_report, &start_label);
        assert_eq!(shared.lock().unwrap().minutes, first.minutes);
        let timeline = frame(&mut reopened, &ctx, vec![]);
        assert!(timeline.has("Az °") && timeline.has("El °") && timeline.has("R km"));
        click(&mut reopened, &ctx, timeline.position("Focus interval"));
        let focused = frame(&mut reopened, &ctx, vec![]);
        assert!(focused.has("128×") || focused.has("64×"), "{:?}", focused.text);
        let az_y = focused.position("Az °").y;
        let p = focused.points.iter().filter(|pt| (pt.y - az_y).abs() <= 12.).nth(1).copied().unwrap();
        click(&mut reopened, &ctx, p);
        let hit = shared.lock().unwrap().minutes;
        assert_eq!(hit, samples[1].minutes);
        aer_checks.push(json!({"station":station,"samples":samples.as_ref(),"csv":csv,"tableClick":first.minutes,"profileClick":hit}));
        // AER and rates share the exact solver grid. Check both the row and
        // plotted points. Replacing the preview mid-click invalidates the gesture.
        let open_rates = frame(&mut reopened, &ctx, vec![]).position("AER rates");
        click(&mut reopened, &ctx, open_rates);
        crate::tests::finish_panel_analysis(&mut reopened);
        let rates = reopened.report_preview.as_ref().unwrap().1.rates.clone().unwrap();
        assert_eq!(rates.len(), samples.len());
        assert!(rates.iter().zip(samples.iter()).all(|(d, s)| d.window == s.window && d.minutes == s.minutes));
        let view = panel(&mut reopened, &ctx, StkApp::draw_report, vec![]);
        let label = view.text.iter().find(|(s, _)| s.contains(&format!("{:.4}", first.minutes))).unwrap().0.clone();
        choose(&mut reopened, &ctx, StkApp::draw_report, &label);
        assert_eq!(shared.lock().unwrap().minutes, first.minutes);
        let view = frame(&mut reopened, &ctx, vec![]);
        assert!(view.has("Az °/s") && view.has("El °/s") && view.has("R km/s"));
        let y = view.position("R km/s").y;
        let point = view.points.iter().filter(|pt| (pt.y - y).abs() <= 12.).nth(1).copied().unwrap();
        click(&mut reopened, &ctx, point);
        assert_eq!(shared.lock().unwrap().minutes, rates[1].minutes);
        let prior = shared.lock().unwrap().minutes;
        let first_point = view.points.iter().find(|pt| (pt.y - y).abs() <= 12.).copied().unwrap();
        frame(&mut reopened, &ctx, vec![Event::PointerMoved(first_point), button(first_point, true)]);
        reopened.run_command("ui.timeline.aer_rates");
        crate::tests::finish_panel_analysis(&mut reopened);
        frame(&mut reopened, &ctx, vec![button(first_point, false)]);
        assert_eq!(shared.lock().unwrap().minutes, prior);
        let view = frame(&mut reopened, &ctx, vec![]);
        click(&mut reopened, &ctx, view.position("AER summary"));
        crate::tests::finish_panel_analysis(&mut reopened);
        let summary = reopened.report_preview.as_ref().unwrap().1.summary.clone().unwrap();
        assert_eq!(summary.len(), rows.len());
        for (r, w) in summary.iter().zip(rows.iter()) {
            assert_eq!(r.start_minutes, w["startMinutes"]);
            assert_eq!(r.stop_minutes, w["endMinutes"]);
        }
        let row = summary[0];
        for (label, t) in [
            ("R min km", row.min_range_minutes),
            ("El max °", row.max_elevation_minutes),
            ("R max km", row.max_range_minutes),
            ("El min °", row.min_elevation_minutes),
        ] {
            let view = frame(&mut reopened, &ctx, vec![]);
            let y = view.position(label).y;
            let pt = view.points.iter().find(|p| (p.y - y).abs() < 2.).copied().unwrap();
            click(&mut reopened, &ctx, pt);
            assert_eq!(shared.lock().unwrap().minutes, t, "{label} {station}");
        }
        let view = panel(&mut reopened, &ctx, StkApp::draw_report, vec![]);
        let label =
            view.text.iter().find(|(s, _)| s.starts_with("El max °") && s.contains(&format!("{:.5}", row.max_elevation_minutes))).unwrap().0.clone();
        choose(&mut reopened, &ctx, StkApp::draw_report, &label);
        assert_eq!(shared.lock().unwrap().minutes, row.max_elevation_minutes);
        let view = frame(&mut reopened, &ctx, vec![]);
        let y = view.position("R min km").y;
        let pt = view.points.iter().find(|p| (p.y - y).abs() < 2.).copied().unwrap();
        frame(&mut reopened, &ctx, vec![Event::PointerMoved(pt), button(pt, true)]);
        reopened.run_command("ui.timeline.aer_summary");
        crate::tests::finish_panel_analysis(&mut reopened);
        frame(&mut reopened, &ctx, vec![button(pt, false)]);
        assert_eq!(shared.lock().unwrap().minutes, row.max_elevation_minutes);
        reopened.run_command("ui.timeline.fit");
        shared.lock().unwrap().execute("time.set", &json!({"minutes":initial_minutes})).unwrap();
    }
    let combine = frame(&mut reopened, &ctx, vec![]).position("Combine tracks");
    click(&mut reopened, &ctx, combine);
    let combined = frame(&mut reopened, &ctx, vec![]);
    assert!(combined.has("Access gaps") && combined.has("Any track") && combined.has("All tracks"));
    assert!(reopened.displayed_access(&shared.lock().unwrap(), false).is_none());
    let copy = combined.position("Copy CSV");
    frame(&mut reopened, &ctx, vec![Event::PointerMoved(copy), button(copy, true)]);
    let interval_csv = frame(&mut reopened, &ctx, vec![button(copy, false)]).copied.unwrap();
    let machine = shared.lock().unwrap().execute("timeline.compute", &json!({"name":"Daily"})).unwrap();
    check_iss_interval_sets(&machine);
    let report = &machine["intervalReport"];
    let mut lines = interval_csv.lines().skip(1);
    for kind in ["any", "all", "gaps"] {
        for row in report[kind]["windows"].as_array().unwrap() {
            let cells = lines.next().unwrap().split(',').collect::<Vec<_>>();
            assert_eq!(cells[0], kind);
            assert_eq!(cells[1].parse::<u64>().unwrap(), row["number"]);
            for (i, key) in [(2, "startMinutes"), (3, "endMinutes"), (4, "durationSeconds")] {
                assert_eq!(cells[i].parse::<f64>().unwrap(), row[key]);
            }
            assert_eq!(cells[13], report["sourceSetSha256"]);
            assert_eq!(cells[17], row["durationNs"]);
            assert_eq!(cells[18], report[kind]["totalNs"]);
            assert_eq!(cells[19], report["spanNs"]);
            assert_eq!(cells[20], report["timing"]["formula"]["inputsSha256"]);
        }
    }
    assert!(lines.next().is_none());
    assert_eq!(shared.lock().unwrap().minutes, initial_minutes);
    let first = &report["gaps"]["windows"][0];
    let left = first["startMinutes"].as_f64().unwrap();
    let right = first["endMinutes"].as_f64().unwrap();
    let mut gap_clicks = Vec::new();
    let stamp = |m| clock_expected(shared.lock().unwrap().require_scenario().unwrap(), m);
    for (label, want) in [("#1".to_owned(), left + (right - left) * 0.5), (stamp(right), right), (stamp(left), left)] {
        let page = frame(&mut reopened, &ctx, vec![]);
        let pos = page.text.iter().find(|(text, point)| *text == label && point.y > page.track.bottom()).unwrap().1;
        click(&mut reopened, &ctx, pos);
        let actual = shared.lock().unwrap().minutes;
        assert_eq!(actual, want);
        gap_clicks.push(actual);
    }
    // The first actual network gap is the complement of the merged station windows.
    let mut gap_marks = Vec::new();
    for gap in report["gaps"]["windows"].as_array().unwrap() {
        let a = gap["startMinutes"].as_f64().unwrap();
        let b = gap["endMinutes"].as_f64().unwrap();
        shared.lock().unwrap().execute("time.set", &json!({"minutes":a.midpoint(b)})).unwrap();
        mark_key(&mut reopened, &ctx, egui::Key::X, egui::Modifiers::NONE);
        reopened.run_command("ui.timeline.goto_in");
        let inside = shared.lock().unwrap().minutes;
        reopened.run_command("ui.timeline.goto_out");
        let outside = shared.lock().unwrap().minutes;
        assert_eq!((inside, outside), (a, b));
        gap_marks.push([inside, outside]);
        reopened.run_command("ui.timeline.clear_range");
    }
    println!("P2I_GAP {}", json!({"rangeMinutes":[0.,1440.],"marks":gap_marks}));
    let gap_edges = gap_marks.iter().flat_map(|&[a, b]| [(a, ""), (b, "")]).collect::<Vec<_>>();
    check_iss_navigation(&mut reopened, &ctx, "gaps", &gap_edges, false);
    let restore_edges = all_edges.clone();
    all_edges.retain(|(_, site)| *site != "GODL");
    check_iss_navigation(&mut reopened, &ctx, "hidden_GODL", &all_edges, true);
    reopened.run_command("ui.timeline.show_all");
    check_iss_navigation(&mut reopened, &ctx, "restore_all", &restore_edges, true);
    assert_eq!(shared.lock().unwrap().execute("timeline.list", &json!({})).unwrap(), listed);
    choose(&mut reopened, &ctx, StkApp::draw_tree, "GODL");
    reopened.run_command("ui.timeline.visibility");
    reopened.run_command("ui.timeline.gaps");
    shared.lock().unwrap().execute("time.set", &json!({"minutes":left})).unwrap();
    assert_eq!(shared.lock().unwrap().scene_revision(), initial_revision);
    let png = folder.join("map.png");
    reopened.export_png_to(png.to_str().unwrap(), 800, 400);
    assert!(std::fs::read(&png).is_ok_and(|bytes| bytes.starts_with(b"\x89PNG\r\n\x1a\n")), "{}", reopened.status);
    std::fs::remove_file(png).unwrap();
    assert!(!reopened.dirty);
    // The three sites have no common interval here. Exercise a nonempty
    // intersection on the same OEM, with an explicit test threshold at GODL.
    let mut comparison = Engine::new();
    comparison.execute("scenario.load", &project).unwrap();
    let mut pair = definition.clone();
    let godl = &definition["tracks"][1];
    let mut filtered = godl.clone();
    filtered["swatch"] = json!(0);
    filtered["filters"]["minElevationDeg"] = json!(10.0);
    pair["tracks"] = json!([godl, filtered]);
    comparison.execute("timeline.set", &json!({"view":pair})).unwrap();
    let alternative = comparison.execute("timeline.compute", &json!({"name":"Daily"})).unwrap();
    let rows = alternative["tracks"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row["from"] == "GODL" && row["to"] == "Cubic"));
    assert_eq!(rows[0]["windows"], original["windows"]);
    let span = |k: &str| alternative["intervalReport"][k]["totalSeconds"].as_f64().unwrap();
    assert!(span("all") > 0.0 && span("all") < span("any"));
    check_iss_interval_sets(&alternative);
    drop(comparison);
    std::fs::remove_file(&path).unwrap();
    let mut missing = Engine::new();
    missing.execute("scenario.load", &project).unwrap();
    assert_eq!(missing.execute("timeline.list", &json!({})).unwrap(), listed);
    let error = missing.execute("timeline.compute", &json!({"name":"Daily"})).unwrap_err();
    assert!(error.to_string().to_ascii_lowercase().contains("oem"), "{error}");
    let error = missing.execute("report.generate", &json!({"kind":"aer","from":"GODL","to":"Cubic","constraints":["los"]})).unwrap_err();
    assert!(error.to_string().to_ascii_lowercase().contains("oem"), "{error}");
    std::fs::remove_file(folder.join("daily.stkcraft")).unwrap();
    std::fs::remove_dir(folder).unwrap();
    println!(
        "P2B_ISS {}",
        json!({"source":hash,"tracks":tracks,"reopened":definition,"missingSourceRejected":true,
        "intervalReport":report,"intervalCsv":interval_csv,"gapClicks":gap_clicks,
        "selectionChecks":selection_checks,"aerChecks":aer_checks,"mapPng":true,"initialMinutes":initial_minutes})
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn clock_expected(scene: &Scenario, minutes: f64) -> String {
    format_clock(scene, scene.time_at(minutes).unwrap())
}

#[test]
fn timeline_solo_restores_hidden_state_across_reorder_and_visible_navigation() {
    let (mut app, ctx) = fixture();
    let e = app.engine.clone();
    assert!(!app.timeline_command("solo"));
    assert!(!app.timeline_command("show_all"));
    install(&mut app, &[(-0.06, 0.02)]);
    app.run_command("ui.timeline.pin");
    app.access_from = Some("Madrid".into());
    install(&mut app, &[(-0.06, 0.07)]);
    app.run_command("ui.timeline.pin");
    app.run_command("ui.timeline.visibility");
    let revision = e.lock().unwrap().scene_revision();
    let overlay = |app: &StkApp| app.access_overlay(&e.lock().unwrap()).map(|o| o.from.clone());
    assert!(overlay(&app).is_none());
    let screen = frame(&mut app, &ctx, vec![]);
    let solo = egui::pos2(screen.track.left() + 35., screen.track.top() + 113.);
    click(&mut app, &ctx, solo);
    let result = frame(&mut app, &ctx, vec![]);
    assert_eq!(result.text.iter().filter(|(label, _)| label == "Hidden by solo").count(), 1);
    assert_eq!(overlay(&app).as_deref(), Some("Madrid"));
    assert_eq!(e.lock().unwrap().minutes, 0.);
    e.lock().unwrap().execute("time.set", &json!({"minutes":-0.11})).unwrap();
    let near_left = frame(&mut app, &ctx, vec![]);
    let left = near_left.track.left() + near_left.track.width() * 0.22 + 8.;
    let playhead = left + 0.06 * (near_left.track.right() - 8. - left);
    assert!(near_left.position("Hidden by solo").x > playhead + 28.);
    e.lock().unwrap().execute("time.set", &json!({"minutes":0.})).unwrap();
    app.run_command("ui.timeline.up");
    app.run_command("ui.timeline.next_visible");
    assert_eq!(e.lock().unwrap().minutes, 0.07);
    assert_eq!(overlay(&app).as_deref(), Some("Madrid"));
    mark_key(&mut app, &ctx, egui::Key::S, egui::Modifiers::NONE);
    assert!(overlay(&app).is_none());
    app.run_command("ui.timeline.prev_visible");
    assert_eq!(e.lock().unwrap().minutes, 0.02);
    assert_eq!(overlay(&app).as_deref(), Some("Goldstone"));
    let screen = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, screen.position("Show all tracks"));
    app.run_command("ui.timeline.next_visible");
    assert_eq!(e.lock().unwrap().minutes, 0.07);
    assert_eq!(overlay(&app).as_deref(), Some("Madrid"));
    assert_eq!(e.lock().unwrap().scene_revision(), revision);
}

#[test]
fn timeline_solo_follows_selection_and_ends_on_removal_and_new_result() {
    let (mut app, ctx) = fixture();
    let e = app.engine.clone();
    for id in ["ui.timeline.solo", "ui.timeline.show_all"] {
        assert_eq!(app.filtered_commands().iter().filter(|row| row.0 == id).count(), 1);
    }
    install(&mut app, &[(-0.10, 0.02)]);
    app.run_command("ui.timeline.pin");
    app.run_command("ui.timeline.visibility");
    app.access_from = Some("Madrid".into());
    app.timeline.begin_run();
    install(&mut app, &[(-0.06, 0.04)]);
    app.run_command("ui.timeline.visibility");
    assert!(app.timeline_command("solo"));
    let overlay = |app: &StkApp| app.access_overlay(&e.lock().unwrap()).map(|o| o.from.clone());
    assert_eq!(overlay(&app).as_deref(), Some("Madrid"));
    app.run_command("ui.timeline.previous");
    assert_eq!(overlay(&app).as_deref(), Some("Goldstone"));
    app.run_command("ui.timeline.next");
    assert_eq!(overlay(&app).as_deref(), Some("Madrid"));
    app.timeline.begin_run();
    install(&mut app, &[(-0.08, 0.08)]);
    app.run_command("ui.timeline.previous");
    assert!(overlay(&app).is_none());
    app.run_command("ui.timeline.solo");
    assert!(overlay(&app).is_some());
    app.run_command("ui.timeline.remove");
    assert!(!frame(&mut app, &ctx, vec![]).has("End solo"));
}

#[test]
fn timeline_transport_moves_between_distinct_tai_edges_and_stops_at_the_ends() {
    use egui::{Key::*, Modifiers as M};
    let (mut app, ctx) = fixture();
    let e = app.engine.clone();
    let at = || e.lock().unwrap().minutes;
    let windows = [(-0.11025, -0.062512345678), (1e-13, 0.0123456789012), (0.0625, 0.125)];
    install(&mut app, &windows);
    frame(&mut app, &ctx, vec![]);
    app.playing = true;
    // The positive offset at 1e-13 min aliases the epoch in integer TAI.
    mark_key(&mut app, &ctx, ArrowDown, M::NONE);
    assert_eq!(at(), windows[1].1);
    assert!(!app.playing);
    mark_key(&mut app, &ctx, ArrowUp, M::NONE);
    assert_eq!(at(), windows[1].0);
    app.run_command("ui.timeline.prev_edge");
    assert_eq!(at(), windows[0].1);
    let prior = frame(&mut app, &ctx, vec![]).position("Previous boundary");
    click(&mut app, &ctx, prior);
    assert_eq!(at(), windows[0].0);
    app.run_command("ui.timeline.prev_edge");
    assert_eq!(at(), windows[0].0);
    mark_key(&mut app, &ctx, ArrowDown, M::CTRL);
    assert_eq!(at(), windows[0].0);
    for want in [windows[0].1, windows[1].0, windows[1].1, windows[2].0, windows[2].1, windows[2].1] {
        app.run_command("ui.timeline.next_edge");
        assert_eq!(at(), want);
    }
    assert_eq!(app.access_run.as_ref().unwrap().overlay.windows, windows);
}

#[test]
fn timeline_transport_visible_sources_selects_object_breaks_ties_and_excludes_hidden_duplicate() {
    use egui::{Key::*, Modifiers as M};
    let (mut app, ctx) = fixture();
    let e = app.engine.clone();
    let at = || e.lock().unwrap().minutes;
    install(&mut app, &[(-0.05, 0.04), (0.08, 0.11)]);
    app.run_command("ui.timeline.pin");
    app.access_from = Some("Madrid".into());
    install(&mut app, &[(-0.06, 0.02), (0.08, 0.10)]);
    app.run_command("ui.timeline.pin");
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, ArrowDown, M::SHIFT);
    assert_eq!(at(), 0.02);
    assert_eq!(app.selected.as_deref(), Some("Madrid"));
    app.run_command("ui.timeline.visibility");
    mark_key(&mut app, &ctx, ArrowDown, M::SHIFT);
    assert_eq!(at(), 0.04);
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
    app.run_command("ui.timeline.next");
    app.run_command("ui.timeline.visibility");
    mark_key(&mut app, &ctx, ArrowDown, M::SHIFT);
    assert_eq!(at(), 0.08);
    assert_eq!(app.selected.as_deref(), Some("Madrid"));
    mark_key(&mut app, &ctx, ArrowUp, M::SHIFT);
    assert_eq!(at(), 0.04);
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
    app.run_command("ui.timeline.next");
    app.run_command("ui.timeline.visibility");
    mark_key(&mut app, &ctx, ArrowUp, M::SHIFT);
    assert_eq!(at(), -0.05);
    assert_eq!(app.selected.as_deref(), Some("Goldstone"));
}

#[test]
fn timeline_transport_steps_signed_clock_and_reverses_within_marks() {
    use egui::{Key::*, Modifiers as M};
    let (mut app, ctx) = fixture();
    let e = app.engine.clone();
    let at = || e.lock().unwrap().minutes;
    install(&mut app, &[(-0.09, -0.02), (0., 0.04), (0.05, 0.06)]);
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, ArrowLeft, M::NONE);
    assert_eq!(at(), -1. / 60.);
    mark_key(&mut app, &ctx, ArrowRight, M::NONE);
    assert_eq!(at(), 0.);
    app.run_command("ui.timeline.mark_clip");
    app.run_command("ui.timeline.loop_range");
    app.run_command("ui.timeline.rate_1");
    mark_key(&mut app, &ctx, J, M::NONE);
    assert!(app.playing && app.speed == -1.);
    app.advance(5.3);
    assert!((at() - 1.9 / 60.).abs() < 1e-15);
    mark_key(&mut app, &ctx, K, M::NONE);
    assert!(!app.playing);
    mark_key(&mut app, &ctx, L, M::NONE);
    assert!(app.playing && app.speed == 1.);
    app.run_command("ui.timeline.step_10");
    app.run_command("ui.timeline.step_forward");
    assert_eq!(at(), 0.04);
    assert!(!app.playing);
    app.run_command("ui.timeline.next_edge");
    assert_eq!(at(), 0.04);
    app.run_command("ui.timeline.step_back");
    assert_eq!(at(), 0.);
    app.run_command("ui.timeline.step_100ms");
    for _ in 0..23 {
        app.run_command("ui.timeline.step_forward");
    }
    let epoch = e.lock().unwrap().require_scenario().unwrap().epoch;
    assert_eq!(e.lock().unwrap().current_epoch().unwrap().duration_since(epoch).unwrap().as_nanoseconds(), 2_300_000_000);
    app.run_command("ui.timeline.clear_range");
    app.run_command("ui.timeline.step_60");
    app.run_command("ui.timeline.step_back");
    assert_eq!(at(), -0.125);
    app.run_command("ui.timeline.step_forward");
    assert_eq!(at(), 0.125);
}

#[test]
fn timeline_transport_uses_tai_through_historical_leap_second() {
    let (mut app, ctx) = fixture();
    let e = app.engine.clone();
    {
        let mut engine = e.lock().unwrap();
        let scene = engine.require_scenario_mut().unwrap();
        scene.epoch = stkcraft_time::Epoch::from_utc("2017-01-01T00:00:00Z".parse().unwrap()).unwrap();
        scene.start = scene.time_at(-0.125).unwrap();
        scene.stop = scene.time_at(0.125).unwrap();
    }
    frame(&mut app, &ctx, vec![]);
    for (id, want) in [
        ("step_back", "2016-12-31T23:59:60Z"),
        ("step_back", "2016-12-31T23:59:59Z"),
        ("step_forward", "2016-12-31T23:59:60Z"),
        ("step_forward", "2017-01-01T00:00:00Z"),
    ] {
        app.run_command(&format!("ui.timeline.{id}"));
        let got = e.lock().unwrap().current_epoch().unwrap();
        assert_eq!(got, stkcraft_time::Epoch::from_utc(want.parse().unwrap()).unwrap());
    }
}

#[test]
fn timeline_transport_protects_text_focus_and_stale_requests() {
    use egui::{Key::*, Modifiers as M};
    let (mut app, ctx) = fixture();
    let e = app.engine.clone();
    install(&mut app, &[(-0.1, 0.1)]);
    frame(&mut app, &ctx, vec![]);
    app.run_command("ui.timeline.views");
    app.timeline.view_name = "Private".into();
    let edit = frame(&mut app, &ctx, vec![]).position("Private");
    click(&mut app, &ctx, edit);
    assert!(ctx.egui_wants_keyboard_input());
    for key in [ArrowLeft, ArrowDown, J, L, S] {
        mark_key(&mut app, &ctx, key, M::NONE);
        assert!(!app.playing);
        assert_eq!(e.lock().unwrap().minutes, 0.);
    }
    assert!(!frame(&mut app, &ctx, vec![]).has("End solo"));
    e.lock().unwrap().execute("access.settings", &json!({"stepSeconds":7})).unwrap();
    for id in ["ui.timeline.step_forward", "ui.timeline.next_visible", "ui.timeline.reverse", "private-unregistered"] {
        assert!(!app.transport_command(id));
    }
    assert!(!app.playing);
    assert_eq!(e.lock().unwrap().minutes, 0.);
}

#[test]
fn timeline_transport_respects_exact_steps_and_refuses_unrepresentable_targets() {
    let (mut app, ctx) = fixture();
    let e = app.engine.clone();
    {
        let mut engine = e.lock().unwrap();
        let scene = engine.require_scenario_mut().unwrap();
        scene.stop = scene.time_at(100_000_010.).unwrap();
        engine.minutes = 100_000_000.;
    }
    frame(&mut app, &ctx, vec![]);
    assert!(app.transport_command("ui.timeline.step_100ms"));
    // At six billion seconds an f64 second cannot represent +0.1 s to one nanosecond.
    assert!(!app.transport_command("ui.timeline.step_forward"));
    assert_eq!(e.lock().unwrap().minutes, 100_000_000.);
    assert!(app.transport_command("ui.timeline.step_60"));
    assert!(app.transport_command("ui.timeline.step_forward"));
    assert_eq!(e.lock().unwrap().minutes, 100_000_001.);
    assert!(app.transport_command("ui.timeline.reverse"));
    assert!(app.transport_command("ui.timeline.rate_quarter"));
    assert_eq!(app.speed, -0.25);
    app.run_command("ui.timeline.pause");
    assert!(frame(&mut app, &ctx, vec![]).has("-0.25×"));
}

#[test]
fn timeline_transport_exposes_actions_and_runs_pointer_commands() {
    let (mut app, ctx) = fixture();
    let menu = app.filtered_commands();
    for id in menus::TRANSPORT.iter().map(|v| v.0).chain(menus::STEPS_MS.iter().map(|v| v.0)).chain(menus::RATES.iter().map(|v| v.0)) {
        assert_eq!(menu.iter().filter(|v| v.0 == id).count(), 1);
    }
    let press = |app: &mut StkApp, s: &str| {
        let at = frame(app, &ctx, vec![]).position(s);
        click(app, &ctx, at);
    };
    press(&mut app, "Play backward");
    assert!(app.playing && app.speed == -60.);
    press(&mut app, "Pause playback");
    assert!(!app.playing);
    press(&mut app, "Play forward");
    assert!(app.playing && app.speed == 60.);
    press(&mut app, "Step forward");
    assert!(!app.playing);
    assert_eq!(app.engine.lock().unwrap().minutes, 1. / 60.);
    press(&mut app, "1 s");
    press(&mut app, "0.1 s");
    assert!(frame(&mut app, &ctx, vec![]).has("0.1 s"));
    press(&mut app, "60×");
    press(&mut app, "10×");
    assert_eq!(app.speed, 10.);
}

#[test]
fn timeline_transport_debug_traces_complete_actions_and_rejections_without_names() {
    #[derive(Default)]
    struct Audit(Mutex<Vec<serde_json::Value>>);
    impl stkcraft_trace::Sink for Audit {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: serde_json::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let (mut app, ctx) = fixture();
    install(&mut app, &[(-0.025, 0.01)]);
    let sink = Arc::new(Audit::default());
    let scope = stkcraft_trace::install(sink.clone());
    frame(&mut app, &ctx, vec![]);
    assert!(app.transport_command("ui.timeline.next_visible"));
    assert!(!app.transport_command("ui.timeline.next_edge"));
    assert!(app.transport_command("ui.timeline.step_60"));
    assert!(app.transport_command("ui.timeline.step_forward"));
    assert!(!app.transport_command("ui.timeline.step_forward"));
    assert!(!app.transport_command("private-unregistered"));
    drop(scope);
    let records = sink.0.lock().unwrap();
    for name in ["ui::timeline::adjacent", "ui::timeline::Layers::boundary_target", "ui::timeline::step_target", "ui::transport_command"] {
        for failed in [false, true] {
            assert!(
                records.iter().any(|row| row["function"] == name && row["input"]["time_scale"] == "TAI" && row["error"] == failed),
                "{name} failed={failed}"
            );
        }
    }
    assert!(records.iter().any(|row| row["function"] == "ui::timeline::transport_controls" && row["input"]["step_ms"] == 1000));
    assert_eq!(records.iter().filter(|r| r["function"] == "engine::Engine::execute" && r["input"]["command"] == "time.set").count(), 2);
    for row in records.iter().filter(|r| r["function"] == "ui::transport_command") {
        assert!(!row.to_string().contains("private-unregistered") && !row.to_string().contains("Goldstone"));
    }
}

#[test]
fn timeline_summary_rejects_mismatched_linked_evidence() {
    let (mut app, _) = fixture();
    {
        let mut engine = app.engine.lock().unwrap();
        let scene = engine.require_scenario_mut().unwrap();
        scene.start = scene.epoch;
        scene.stop = scene.time_at(360.).unwrap();
    }
    app.access_min_elevation_on = false;
    app.access_los = true;
    app.access_from = Some("Madrid".into());
    app.compute_access("Madrid", "ISS (ZARYA)");
    crate::tests::finish_panel_analysis(&mut app);
    let value = {
        let mut engine = app.engine.lock().unwrap();
        let run = app.displayed_access(&engine, false).unwrap();
        let params = json!({"kind":"aer","series":"summary","from":"Madrid","to":"ISS (ZARYA)",
            "constraints":run.constraints,"expectedContextSha256":run.evidence.as_ref().unwrap().context_sha256()});
        engine.execute("report.preview", &params).unwrap()
    };
    assert!(!value["summaries"].as_array().unwrap().is_empty());
    for corrupt_digest in [false, true] {
        app.run_command("ui.timeline.aer_summary");
        crate::tests::finish_panel_analysis(&mut app);
        let (revision, mut draft) = app.report_preview.take().unwrap();
        draft.summary = None;
        app.report_content.clear();
        let mut invalid = value.clone();
        if corrupt_digest {
            invalid["stateContext"]["access"]["contextSha256"] = json!("0".repeat(64));
        } else {
            let begin = invalid["summaries"][0]["startMinutes"].as_f64().unwrap();
            invalid["summaries"][0]["startMinutes"] = json!(begin - 1e-5);
        }
        app.finish_report(draft, crate::analysis::ReportOutput::Preview, Ok((invalid, revision)));
        assert!(app.report_preview.is_none() && app.report_content.is_empty());
    }
}

#[test]
fn timeline_summary_replaces_rates_and_expires_on_switch() {
    let (mut app, ctx) = fixture();
    app.run_command("ui.timeline.stations");
    crate::tests::finish_panel_analysis(&mut app);
    app.run_command("ui.timeline.aer_rates");
    crate::tests::finish_panel_analysis(&mut app);
    let screen = frame(&mut app, &ctx, vec![]);
    assert!(screen.has("AER summary"));
    click(&mut app, &ctx, screen.position("AER summary"));
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_content.contains("meanElevationDeg") && !app.report_content.contains("rangeRateKmS"), "{}", app.report_status);
    app.run_command("ui.timeline.next");
    app.clear_stale_preview();
    assert!(app.report_content.is_empty());
}

fn pinned_iss_mount_scene() -> Engine {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"ISS"})).unwrap();
    e.execute("scenario.set", &json!({"epoch":"2026-12-18T12:00:00Z"})).unwrap();
    let scene = e.require_scenario_mut().unwrap();
    scene.start = scene.time_at(140.).unwrap();
    scene.stop = scene.time_at(150.).unwrap();
    e.execute(
        "object.import.oem",
        &json!({"name":"ISS","path":std::env::var("STKCRAFT_ISS_OEM_XML").unwrap(),
        "sha256":"d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad",
        "missingInterpolation":{"method":"HERMITE","degree":3}}),
    )
    .unwrap();
    e.execute(
        "eop.load",
        &json!({"path":std::env::var("STKCRAFT_IERS_A").unwrap(),
        "sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}),
    )
    .unwrap();
    e.execute("access.settings", &json!({"stepSeconds":60,"toleranceSeconds":0.001})).unwrap();
    e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    e
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_timeline_orbit_selects_the_sensor_and_preserves_mount_identity() {
    let mut e = pinned_iss_mount_scene();
    e.execute(
        "object.create.sensor",
        &json!({"name":"Look","parent":"ISS","fovType":"cone","halfAngleDeg":1.,"boresight":"tracking","target":"YARL"}),
    )
    .unwrap();
    let parent = e.execute("report.preview", &json!({"kind":"orbit","target":"ISS","fromMinutes":140.,"toMinutes":150.,"sampleSeconds":60})).unwrap();
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.selected = Some("Look".to_owned());
    assert_eq!(app.orbit_target(&shared.lock().unwrap()), Some("Look"));
    app.run_command("ui.timeline.orbit");
    crate::tests::finish_panel_analysis(&mut app);
    assert_eq!(app.report_target, "Look");
    let (_, draft) = app.report_preview.as_ref().unwrap();
    assert_eq!(serde_json::to_value(draft.orbit.as_deref().unwrap()).unwrap(), parent["samples"]);
    let screen = frame(&mut app, &egui::Context::default(), vec![]);
    assert!(screen.has("X km") && screen.has("Look"));
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_nadir_uses_the_geodetic_vertical_in_the_scene() {
    let mut e = pinned_iss_mount_scene();
    e.execute("object.create.sensor", &json!({"name":"Nadir","parent":"ISS","halfAngleDeg":1.,"azDeg":0.,"elDeg":-90.})).unwrap();
    let shared = Arc::new(Mutex::new(e));
    let app = StkApp::new(Arc::clone(&shared));
    let mut e = shared.lock().unwrap();
    for t in [140., 145.0469207763672, 150.] {
        e.execute("time.set", &json!({"minutes":t})).unwrap();
        let world = app.world_for_view(&e).unwrap();
        let point = |id: &str| world.objects.iter().find(|o| o.id == id).unwrap().position;
        let p = point("ISS");
        assert_eq!(p, point("Nadir"));
        let earth = world.body("earth").unwrap();
        let rotation = earth.body_to_icrf.unwrap().transpose();
        let fixed = rotation.mul_vec(p - earth.position);
        let path = world.paths.iter().find(|path| path.points.len() == 2 && path.points.first() == Some(&p)).unwrap();
        let ray = rotation.mul_vec(path.points[1] - p).normalized().unwrap();
        let down = independent_down(fixed);
        let residual = (ray - down).norm();
        println!("P2U_VERTICAL t_min={t} chord={residual}");
        assert!(residual < 1e-11);
    }
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn timeline_repeated_pair_preserves_thresholds_and_track_numbers() {
    let mut e = pinned_iss_mount_scene();
    let id = |n| e.require_scenario().unwrap().object(n).unwrap().id();
    let rows: Vec<_> = [10.69433, 10.6943, 10.6942]
        .into_iter()
        .enumerate()
        .map(|(i, el)| json!({"fromId":id("YARL"),"toId":id("ISS"),"swatch":i,"visible":true,"filters":{"minElevationDeg":el}}))
        .collect();
    e.execute("timeline.set", &json!({"view":{"name":"Peak","tracks":rows,"selected":0,"compact":false,"zoomPower":0,"left":0.}})).unwrap();
    let reply = e.execute("timeline.compute", &json!({"name":"Peak"})).unwrap();
    assert!(reply["tracks"].as_array().unwrap().iter().all(|r| r["count"] == 1));
    let rev = e.scene_revision().unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(e)));
    app.timeline.view_name = "Peak".into();
    app.windows.timeline = true;
    let ctx = egui::Context::default();
    app.finish_timeline_view(Ok((reply, rev)), None);
    let initial = frame(&mut app, &ctx, vec![]);
    assert!(initial.position("El ≥ 10.69433°").y < initial.position("El ≥ 10.6943°").y);
    assert!(initial.has("El ≥ 10.6942°"));
    app.run_command("ui.timeline.down");
    let moved = frame(&mut app, &ctx, vec![]);
    assert!(moved.position("El ≥ 10.69433°").y > moved.position("El ≥ 10.6943°").y);
    assert!(moved.position("L1  YARL → ISS").y > moved.position("L2  YARL → ISS").y);
    assert!(app.timeline_command("height"));
    let compact = frame(&mut app, &ctx, vec![]);
    assert!(compact.position("L1  YARL → ISS").y > compact.position("L2  YARL → ISS").y);
    assert!(!compact.has("El ≥ 10.69433°"));
}

fn independent_down(fixed: stkcraft_math::Vec3) -> stkcraft_math::Vec3 {
    // Solve for geodetic latitude by independent bisection of the
    // WGS84 ellipsoid normal equation using this mission position.
    let (a, f) = (stkcraft_math::WGS84_A_KM, stkcraft_math::WGS84_F);
    let e2 = f * (2. - f);
    let r = fixed.x.hypot(fixed.y);
    let (mut lo, mut hi) = (-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
    for _ in 0..60 {
        let phi = lo.midpoint(hi);
        let n = a / (1. - e2 * phi.sin().powi(2)).sqrt();
        if r * phi.tan() - e2 * n * phi.sin() < fixed.z {
            lo = phi;
        } else {
            hi = phi;
        }
    }
    let (s, c) = lo.midpoint(hi).sin_cos();
    stkcraft_math::Vec3::new(-fixed.x / r * c, -fixed.y / r * c, -s)
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_rectangular_rims_follow_fixed_azimuth_without_aperture_clipping() {
    let mut e = pinned_iss_mount_scene();
    e.execute("time.set", &json!({"minutes":242.})).unwrap();
    let shared = Arc::new(Mutex::new(e));
    let app = StkApp::new(Arc::clone(&shared));
    let mut e = shared.lock().unwrap();
    for (i, (az, w, h)) in [(0., 62., 38.), (90., 62., 38.), (35., 85., 17.)].into_iter().enumerate() {
        let mut q = json!({"name":"Strip","fovType":"rect","halfWidthDeg":w,"halfHeightDeg":h,
            "boresight":"fixed","azDeg":az,"elDeg":-90.});
        if i == 0 {
            q["parent"] = json!("ISS");
            e.execute("object.create.sensor", &q).unwrap();
        } else {
            e.execute("sensor.set", &q).unwrap();
        }
        let world = app.world_for_view(&e).unwrap();
        let p = world.objects.iter().find(|o| o.id == "ISS").unwrap().position;
        let earth = world.body("earth").unwrap();
        let rotation = earth.body_to_icrf.unwrap().transpose();
        let fixed = rotation.mul_vec(p - earth.position);
        let up = independent_down(fixed) * (-1.);
        let east = stkcraft_math::Vec3::new(-fixed.y, fixed.x, 0.).normalized().unwrap();
        let north = up.cross(east);
        let rim = world.paths.iter().find(|p| p.points.len() == 5 && p.points.first() == p.points.last()).unwrap();
        for vertex in &rim.points {
            let direction = rotation.mul_vec(*vertex - p);
            let ray = stkcraft_math::Vec3::new(direction.dot(east), direction.dot(north), direction.dot(up));
            let (s, c) = f64::to_radians(az).sin_cos();
            let width = (ray.x * c - ray.y * s).abs().atan2(-ray.z).to_degrees();
            let height = (ray.y * c + ray.x * s).abs().atan2(-ray.z).to_degrees();
            println!("P2V_RIM az={az} width={width} height={height}");
            assert!((width - w).abs() < 1e-9 && (height - h).abs() < 1e-9);
        }
    }
    e.execute("sensor.set", &json!({"name":"Strip","fovType":"cone","halfAngleDeg":110.})).unwrap();
    let world = app.world_for_view(&e).unwrap();
    let p = world.objects.iter().find(|o| o.id == "ISS").unwrap().position;
    let line = world.paths.iter().find(|path| path.points.len() == 2 && path.points.first() == Some(&p)).unwrap();
    let f = (line.points[1] - p).normalized().unwrap();
    let ring = world.paths.iter().find(|p| p.points.len() == 33).unwrap();
    for v in &ring.points {
        let angle = (*v - p).normalized().unwrap().dot(f).acos().to_degrees();
        assert!((angle - 110.).abs() < 1e-9);
    }
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_tracking_visibility_hides_the_rim_without_changing_the_solution() {
    let mut engine = pinned_iss_mount_scene();
    engine.execute("time.set", &json!({"minutes":145.})).unwrap();
    engine
        .execute(
            "object.create.sensor",
            &json!({"name":"Strip","parent":"ISS","fovType":"rect","halfWidthDeg":32.,"halfHeightDeg":11.,"boresight":"tracking","target":"YARL"}),
        )
        .unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let mut engine = shared.lock().unwrap();
    let pointing = engine.execute("sensor.pointing", &json!({"name":"Strip"})).unwrap();
    let vector =
        |k: &str| stkcraft_math::Vec3::new(pointing[k][0].as_f64().unwrap(), pointing[k][1].as_f64().unwrap(), pointing[k][2].as_f64().unwrap());
    for hidden in [false, true, false] {
        if hidden {
            app.hidden.insert("YARL".into());
        } else {
            app.hidden.remove("YARL");
        }
        let world = app.world_for_view(&engine).unwrap();
        assert_eq!(engine.execute("sensor.pointing", &json!({"name":"Strip"})).unwrap(), pointing);
        assert_eq!(world.objects.iter().any(|o| o.id == "YARL"), !hidden);
        if hidden {
            assert!(!world.objects.iter().any(|o| o.id == "Strip"));
            assert!(!world.paths.iter().any(|p| p.points.len() == 5 && p.points.first() == p.points.last()));
            continue;
        }
        let p = world.objects.iter().find(|o| o.id == "Strip").unwrap().position;
        let rotation = world.body("earth").unwrap().body_to_icrf.unwrap().transpose();
        let rim = world.paths.iter().find(|p| p.points.len() == 5 && p.points.first() == p.points.last()).unwrap();
        for vertex in &rim.points {
            let ray = rotation.mul_vec(*vertex - p);
            let forward = ray.dot(vector("boresight"));
            for (field, expected) in [("width", 32.), ("height", 11.)] {
                assert!((ray.dot(vector(field)).abs().atan2(forward).to_degrees() - expected).abs() < 1e-9);
            }
        }
    }
    engine.execute("sensor.set", &json!({"name":"Strip","fovType":"rect","halfWidthDeg":90.,"halfHeightDeg":11.})).unwrap();
    let world = app.world_for_view(&engine).unwrap();
    assert!(world.notes.iter().any(|s| s.contains("boresight only")));
    assert!(!world.paths.iter().any(|p| p.points.len() == 5 && p.points.first() == p.points.last()));
    app.hidden.insert("ISS".into());
    let world = app.world_for_view(&engine).unwrap();
    assert!(!world.objects.iter().any(|o| o.id == "Strip"));
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn nadir_inspector_switches_the_three_dimensional_rim_and_access_context() {
    let mut e = pinned_iss_mount_scene();
    e.execute("time.set", &json!({"minutes":145.})).unwrap();
    e.execute(
        "object.create.sensor",
        &json!({"name":"Strip","parent":"ISS","fovType":"rect","halfWidthDeg":32.,"halfHeightDeg":11.,"boresight":"tracking","target":"YARL"}),
    )
    .unwrap();
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    app.selected = Some("Strip".into());
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.);
    let mut contexts = Vec::new();
    for (button, mode) in [("Nadir · ECI", "nadirEci"), ("Nadir · ECF", "nadirEcf")] {
        choose(&mut app, &ctx, StkApp::draw_properties, button);
        choose(&mut app, &ctx, StkApp::draw_properties, "Apply sensor");
        let edit = app.pending_edit.take().unwrap();
        app.apply_edit(edit);
        let mut e = shared.lock().unwrap();
        let axes = e.execute("sensor.pointing", &json!({"name":"Strip"})).unwrap();
        assert_eq!(axes["stateContext"]["pointing"]["boresight"]["mode"], mode);
        let world = app.world_for_view(&e).unwrap();
        let rotation = world.body("earth").unwrap().body_to_icrf.unwrap().transpose();
        let p = world.objects.iter().find(|o| o.id == "Strip").unwrap().position;
        let rim = world.paths.iter().find(|p| p.points.len() == 5 && p.points.first() == p.points.last()).unwrap();
        let vector = |k: &str| stkcraft_math::Vec3::new(axes[k][0].as_f64().unwrap(), axes[k][1].as_f64().unwrap(), axes[k][2].as_f64().unwrap());
        for vertex in &rim.points {
            let ray = rotation.mul_vec(*vertex - p);
            for (k, angle) in [("width", 32.), ("height", 11.)] {
                assert!((ray.dot(vector(k)).abs().atan2(ray.dot(vector("boresight"))).to_degrees() - angle).abs() < 1e-9);
            }
        }
        let run = e
            .execute(
                "access.compute",
                &json!({"from":"Strip","to":"YARL","constraints":["los",{"type":"rect","halfWidthDeg":32.,"halfHeightDeg":11.}]}),
            )
            .unwrap();
        let ctx = &run["stateContext"]["access"];
        assert_eq!(ctx["from"], axes["stateContext"]["pointing"]);
        assert_eq!(ctx["constraints"][1]["axesModel"], axes["axesModel"]);
        contexts.push(ctx["contextSha256"].clone());
    }
    assert_ne!(contexts[0], contexts[1]);
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn timeline_active_iss_layers_keep_colors_and_full_durations() {
    let mut e = pinned_iss_mount_scene();
    let scene = e.require_scenario_mut().unwrap();
    scene.start = scene.time_at(233.).unwrap();
    scene.stop = scene.time_at(251.).unwrap();
    for (name, az) in [("EastWidth", 0.), ("NorthWidth", 90.)] {
        e.execute(
            "object.create.sensor",
            &json!({"name":name,"parent":"ISS","boresight":"fixed","azDeg":az,"elDeg":-90.,
             "fovType":"rect","halfWidthDeg":62.,"halfHeightDeg":38.}),
        )
        .unwrap();
    }
    e.execute("time.set", &json!({"minutes":242.})).unwrap();
    let id = |n| e.require_scenario().unwrap().object(n).unwrap().id();
    let tracks: Vec<_> = ["ISS", "EastWidth", "NorthWidth"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| json!({"fromId":id(name),"toId":id("YARL"),"swatch":i,"visible":true,"filters":{"los":true}}))
        .collect();
    e.execute("timeline.set", &json!({"view":{"name":"Strip","tracks":tracks,"selected":1,"compact":false,"left":0.,"zoomPower":0}})).unwrap();
    let reply = e.execute("timeline.compute", &json!({"name":"Strip"})).unwrap();
    let rev = e.scene_revision().unwrap();
    let windows = reply["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let w = &r["windows"][0];
            (w["startMinutes"].as_f64().unwrap(), w["endMinutes"].as_f64().unwrap())
        })
        .collect::<Vec<_>>();
    assert!(windows.iter().all(|w| w.0 < 242. && w.1 > 242.));
    let ctx = egui::Context::default();
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.windows.timeline = true;
    app.timeline.view_name = "Strip".into();
    app.finish_timeline_view(Ok((reply, rev.clone())), None);
    let paint = |app: &mut StkApp| {
        let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1950., 840.)));
        let mut out = ctx.run_ui(egui::RawInput { screen_rect, ..Default::default() }, |root| {
            egui::CentralPanel::default().show(root, |ui| app.draw_timeline(ui));
        });
        out.textures_delta.clear();
        let palette = Tokens::get().tracks;
        let mut fills = vec![];
        let mut labels = vec![];
        for shape in out.shapes {
            match shape.shape {
                egui::Shape::Rect(r) if r.rect.width() > 90. && palette.contains(&r.fill) => fills.push((r.rect.center().y, r.fill)),
                egui::Shape::Text(t) => labels.push(t.galley.text().to_owned()),
                _ => {}
            }
        }
        fills.sort_by(|a, b| a.0.total_cmp(&b.0));
        (fills.into_iter().map(|f| f.1).collect::<Vec<_>>(), labels)
    };
    let colors = Tokens::get().tracks;
    let (fills, labels) = paint(&mut app);
    assert_eq!(fills, colors[..3]);
    for (a, b) in windows {
        assert!(labels.contains(&format!("{:.1} s", (b - a) * 60.)));
    }
    app.run_command("ui.timeline.down");
    assert!(app.timeline_command("height"));
    assert_eq!(paint(&mut app).0, [colors[0], colors[2], colors[1]]);
    let engine = shared.lock().unwrap();
    assert_eq!(engine.minutes, 242.);
    assert_eq!(engine.scene_revision(), Some(rev));
    assert_eq!(app.displayed_access(&engine, false).unwrap().overlay.from, "EastWidth");
}

#[test]
fn range_rate_short_durations_are_not_rounded_to_zero() {
    use crate::timeline::duration_label;
    assert_eq!(duration_label(0.01 / 60.), "10.000 ms");
    assert_eq!(duration_label(0.0001 / 60.), "1.000e-4 s");
    assert_eq!(duration_label(1.), "1.000 min");
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn range_rate_access_editor_pins_distinct_approach_and_recession_layers() {
    let mut e = pinned_iss_mount_scene();
    let scene = e.require_scenario_mut().unwrap();
    scene.start = scene.time_at(233.).unwrap();
    scene.stop = scene.time_at(251.).unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(e)));
    app.language = Language::En;
    app.windows.timeline = true;
    app.access_from = Some("YARL".into());
    app.access_to = Some("ISS".into());
    app.access_min_elevation_on = false;
    app.access_los = true;
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.);
    let editor = StkApp::draw_access;
    choose(&mut app, &ctx, editor, "Upper bound");
    assert_eq!(app.track_filters().constraints(), vec![json!({"type":"rangeRate","maxKmS":0.}), json!("los")]);
    choose(&mut app, &ctx, editor, "Compute access");
    crate::tests::finish_panel_analysis(&mut app);
    app.run_command("ui.timeline.pin");
    choose(&mut app, &ctx, editor, "Upper bound");
    choose(&mut app, &ctx, editor, "Lower bound");
    assert_eq!(app.track_filters().constraints(), vec![json!({"type":"rangeRate","minKmS":0.}), json!("los")]);
    choose(&mut app, &ctx, editor, "Compute access");
    crate::tests::finish_panel_analysis(&mut app);
    app.run_command("ui.timeline.pin");
    let tracks = frame(&mut app, &ctx, vec![]);
    assert!(tracks.has("dR/dt ≤ 0 km/s") && tracks.has("dR/dt ≥ 0 km/s"));
    choose(&mut app, &ctx, editor, "Upper bound");
    app.rate_min_km_s = 2.;
    app.rate_max_km_s = 2.001;
    choose(&mut app, &ctx, editor, "Compute access");
    crate::tests::finish_panel_analysis(&mut app);
    let minutes = app.access_run.as_ref().unwrap().duration_minutes;
    assert!(minutes > 0. && minutes * 60. < 1.);
    app.report_kind = "access".into();
    app.report_use_access = true;
    let duration = crate::timeline::duration_label(minutes);
    assert!(duration.ends_with(" ms"));
    let report = panel(&mut app, &ctx, StkApp::draw_report, vec![]);
    assert!(report.has(&duration), "{:?}", report.text);
    app.rate_max_km_s = 0.;
    app.rate_min_km_s = 1.;
    assert!(panel(&mut app, &ctx, editor, vec![]).has("Lower bound exceeds upper bound"));
    choose(&mut app, &ctx, editor, "Compute access");
    assert!(app.panel_analysis.is_none());
}

#[test]
fn analysis_period_marks_preview_cancel_and_reject_stale_edits() {
    let mut engine = Engine::new();
    assert!(ScenarioEditDraft::read(&engine, None).is_none());
    engine.execute("scenario.new", &json!({"name":"Leap"})).unwrap();
    let original = engine.execute("scenario.set", &json!({"epoch":"2017-01-01T00:00:00Z","startMinutes":-1.,"stopMinutes":1.})).unwrap();
    assert!(ScenarioEditDraft::read(&engine, Some((0., -1.))).is_none());
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    app.windows.timeline = true;
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.);
    assert!(!app.range_command("edit_period"));
    for (action, minute) in [("mark_in", -1. / 60.), ("mark_out", 1. / 60.)] {
        shared.lock().unwrap().execute("time.set", &json!({"minutes":minute})).unwrap();
        assert!(app.range_command(action));
    }
    let before = frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, before.position("Use marks for analysis"));
    let draft = app.scenario_edit.as_ref().unwrap();
    assert_eq!(draft.start_utc, "2016-12-31T23:59:60.000000000Z");
    assert_eq!(draft.stop_utc, "2017-01-01T00:00:01.000000000Z");
    assert_eq!(draft.duration_minutes, 2. / 60.);
    let editor = |app: &mut StkApp, events| {
        let mut output = ctx.run_ui(
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(850., 600.))), events, ..Default::default() },
            |_| app.draw_scenario_edit(&ctx),
        );
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos + t.galley.size() * 0.5)),
                _ => None,
            })
            .chain(icons::named_buttons(&output.platform_output).into_iter().map(|(label, rect)| (label, rect.center())))
            .collect::<Vec<_>>()
    };
    editor(&mut app, vec![]);
    let drawn = editor(&mut app, vec![]);
    assert!(drawn.iter().any(|(s, _)| s == "Analysis period"));
    let at = drawn.iter().find(|(s, _)| s == "Cancel").unwrap().1;
    editor(&mut app, vec![Event::PointerMoved(at), button(at, true)]);
    editor(&mut app, vec![button(at, false)]);
    assert!(app.scenario_edit.is_none() && !app.dirty);
    assert_eq!(shared.lock().unwrap().execute("scenario.info", &json!({})).unwrap()["startTai"], original["startTai"]);
    app.run_command("ui.timeline.edit_period");
    app.save_scenario_edit();
    let updated = shared.lock().unwrap().execute("scenario.info", &json!({})).unwrap();
    assert!(app.dirty && app.scenario_edit.is_none());
    assert_eq!(updated["minutes"], -1. / 60.);
    assert_eq!(updated["durationMinutes"], 2. / 60.);
    assert_eq!(updated["epochTai"], original["epochTai"]);
    assert!(!app.range_command("edit_period"));
    app.dirty = false;
    app.run_command("scenario.set");
    assert!(app.scenario_edit.is_some());
    let changed = shared.lock().unwrap().execute("scenario.set", &json!({"startMinutes":-0.25,"stopMinutes":0.25})).unwrap();
    app.save_scenario_edit();
    assert!(!app.dirty);
    assert!(app.scenario_edit.as_ref().unwrap().error.contains("Scenario changed"));
    assert_eq!(shared.lock().unwrap().execute("scenario.info", &json!({})).unwrap()["startTai"], changed["startTai"]);
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn analysis_period_from_real_access_invalidates_old_reports_and_replays_saved_layers() {
    let mut e = pinned_iss_mount_scene();
    e.execute("scenario.set", &json!({"startMinutes":233.,"stopMinutes":251.})).unwrap();
    let scene = e.require_scenario().unwrap();
    let track = json!({"fromId":scene.object("YARL").unwrap().id(),"toId":scene.object("ISS").unwrap().id(),"swatch":0,"visible":true,"filters":{"los":true,"minRangeRateKmS":2.,"maxRangeRateKmS":2.001}});
    e.execute("timeline.set", &json!({"view":{"name":"Rate","tracks":[track],"selected":0,"compact":false,"left":0.,"zoomPower":0}})).unwrap();
    let reply = e.execute("timeline.compute", &json!({"name":"Rate"})).unwrap();
    let row = &reply["tracks"][0];
    let ctx = &row["stateContext"]["access"];
    let bounds = &row["windows"][0];
    let start = bounds["startMinutes"].as_f64().unwrap();
    let stop = bounds["endMinutes"].as_f64().unwrap();
    let (a, b) = (e.require_scenario().unwrap().time_at(start).unwrap(), e.require_scenario().unwrap().time_at(stop).unwrap());
    let revision = e.scene_revision().unwrap();
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(shared.clone());
    app.windows.timeline = true;
    app.timeline.view_name = "Rate".into();
    app.finish_timeline_view(Ok((reply.clone(), revision)), None);
    shared.lock().unwrap().execute("time.set", &json!({"minutes":start.midpoint(stop)})).unwrap();
    assert!(app.range_command("mark_clip"));
    assert!(app.range_command("edit_period"));
    app.save_scenario_edit();
    assert!(app.scenario_edit.is_none(), "{}", app.status);
    let mut e = shared.lock().unwrap();
    let scene = e.require_scenario().unwrap();
    assert_eq!((scene.start, scene.stop), (a, b));
    assert_eq!(e.current_epoch().unwrap(), a);
    assert!(app.displayed_access(&e, false).is_none());
    let old =
        json!({"from":"YARL","to":"ISS","kind":"aer","series":"rates","constraints":ctx["constraints"],"expectedContextSha256":ctx["contextSha256"]});
    let error = e.execute("report.preview", &old).unwrap_err();
    assert_eq!(stkcraft_engine::error_class(&error), "stale_analysis");
    let now = e.execute("timeline.compute", &json!({"name":"Rate"})).unwrap();
    assert_eq!(now["tracks"][0]["count"], 1);
    assert_ne!(now["tracks"][0]["stateContext"]["access"]["contextSha256"], ctx["contextSha256"]);
    e.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(e.execute("timeline.compute", &json!({"name":"Rate"})).unwrap(), reply);
}

#[test]
fn lla_preview_switches_svg_views_seeks_and_invalidates_at_new_cadence() {
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"YARL"})).unwrap();
    let scene = engine.require_scenario_mut().unwrap();
    scene.start = scene.epoch;
    scene.stop = scene.time_at(1440.).unwrap();
    // ILRS YARL coordinates, same site as the ISS run.
    engine.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    app.report_kind = "lla".into();
    app.report_format = "csv".into();
    app.report_target = "YARL".into();
    app.orbit_sample_s = Some(240.);
    app.generate_report();
    crate::tests::finish_panel_analysis(&mut app);
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.);
    let view = |app: &mut StkApp| panel(app, &ctx, StkApp::draw_report, vec![]);
    assert!(view(&mut app).has("Lat °"), "{}", app.report_status);
    let original = app.report_content.clone();
    let draft = &app.report_preview.as_ref().unwrap().1;
    let raw = shared.lock().unwrap().execute("report.preview", &json!({"kind":"lla","target":"YARL","format":"csv","sampleSeconds":240.})).unwrap();
    for (key, bad) in [
        ("/stateContext/lla/height", json!("msl")),
        ("/samples/1/epochTai", raw["samples"][2]["epochTai"].clone()),
        ("/samples/1/minutes", raw["samples"][2]["minutes"].clone()),
        ("/stateContext/lla/speedUnit", json!("m/s")),
    ] {
        let mut altered = raw.clone();
        *altered.pointer_mut(key).unwrap() = bad;
        assert!(crate::analysis::LlaPreview::read(&mut altered, draft).is_none(), "{key}");
    }
    for (label, head) in [
        ("LLA rates", "Lat °/s"),
        ("Velocity heading", "Az °"),
        ("Speed magnitudes", "Sub km/s"),
        ("Geocentric subpoint", "Rsub km"),
        ("LLA position", "Lat °"),
    ] {
        choose(&mut app, &ctx, StkApp::draw_report, label);
        assert!(view(&mut app).has(head), "{label}");
        assert_eq!(app.report_content, original);
        assert!(app.panel_analysis.is_none());
        assert!(frame(&mut app, &ctx, vec![]).has(head));
    }
    app.run_command("ui.report.lla_heading");
    let lines = view(&mut app);
    let (row, _) = lines.text.iter().find(|(s, _)| s.trim_start().starts_with("4.000 ") && s.contains('—')).unwrap();
    choose(&mut app, &ctx, StkApp::draw_report, row);
    assert_eq!(shared.lock().unwrap().minutes, 4.);
    app.orbit_sample_s = Some(60.);
    assert!(app.clear_stale_preview());
    assert!(!frame(&mut app, &ctx, vec![]).has("Az °"));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
#[ignore = "requires STKCRAFT_ISS_PROJECT, STKCRAFT_IERS_A and STKCRAFT_CIO_DIR"]
fn lla_iss_cio_profile_views_and_report_layout() {
    let mut e = Engine::new();
    e.bind_cio_directory(std::path::Path::new(&std::env::var_os("STKCRAFT_CIO_DIR").unwrap())).unwrap();
    e.execute("scenario.load", &json!({"path":std::env::var("STKCRAFT_ISS_PROJECT").unwrap()})).unwrap();
    e.execute(
        "eop.load",
        &json!({"path":std::env::var("STKCRAFT_IERS_A").unwrap(),"replace":true,
        "rotationModel":"iers2010-5.2abd-v1","sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961"}),
    )
    .unwrap();
    let expected = e.execute("report.preview", &json!({"kind":"lla","target":"ISS","sampleSeconds":240.,"format":"csv"})).unwrap();
    assert_eq!(expected["stateContext"]["sources"][0]["contentSha256"], "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad");
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    app.windows.timeline = true;
    app.report_kind = "lla".into();
    app.report_target = "ISS".into();
    app.report_format = "csv".into();
    app.orbit_sample_s = Some(240.);
    app.generate_report();
    crate::tests::finish_panel_analysis(&mut app);
    assert_eq!(app.report_content, expected["content"]);
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.);
    let ln = expected["samples"].as_array().unwrap();
    assert_eq!(ln.len(), 361);
    for (k, (id, ..)) in crate::menus::LLA_VIEWS.iter().enumerate() {
        app.run_command(id);
        let screen = frame(&mut app, &ctx, vec![]);
        assert_eq!(screen.points.len(), 3 * ln.len());
        let j = 29 + k * 67;
        click(&mut app, &ctx, screen.points[(k % 3) * ln.len() + j]);
        assert_eq!(shared.lock().unwrap().minutes, ln[j]["minutes"].as_f64().unwrap());
    }
    // Never let the release half of a click seek in a different profile.
    let pointer = frame(&mut app, &ctx, vec![]).points[125];
    let before = shared.lock().unwrap().minutes;
    frame(&mut app, &ctx, vec![Event::PointerMoved(pointer), button(pointer, true)]);
    app.run_command("ui.report.lla_rates");
    frame(&mut app, &ctx, vec![button(pointer, false)]);
    assert_eq!(shared.lock().unwrap().minutes, before);
    app.view = View::Globe;
    app.refresh_spice_positions();
    let display = panel(&mut app, &ctx, StkApp::draw_universe_canvas, vec![]);
    assert!(display.has("IERS A"));
    assert!(!display.has("orbit preview incomplete") && !display.has("Analytic ephemerides"));
    let rect = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(326., 360.));
    let view = ctx.run_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ui| app.draw_report(ui));
    // Centered text is anchored at the centre of the galley.
    // Use actual glyph bounds, including the negative local x offset.
    for label in [app.report_status.as_str(), "P · Predicted", "Lat °/s"] {
        assert!(
            view.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(label)
          && rect.contains_rect(t.visual_bounding_rect()) && s.clip_rect.contains_rect(t.visual_bounding_rect()))),
            "missing or clipped {label}"
        );
    }
}

#[test]
fn lighting_playback_requires_explicit_source_and_invalidates_on_edit() {
    let mut e = Engine::new();
    e.execute("scenario.sample", &json!({})).unwrap();
    e.execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":210.})).unwrap();
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    assert!(!app.open_lighting("missing", stkcraft_engine::SunSource::AnalyticPreview));
    assert!(app.open_lighting("ISS (ZARYA)", stkcraft_engine::SunSource::De440s));
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.report_preview.is_none());
    assert!(app.windows.inspector && matches!(app.active_tab, RightTab::Report));
    assert!(app.report_status.contains("Report failed"));
    app.windows.inspector = false;
    assert!(app.open_lighting("ISS (ZARYA)", stkcraft_engine::SunSource::AnalyticPreview));
    crate::tests::finish_panel_analysis(&mut app);
    let ctx = egui::Context::default();
    let display = frame(&mut app, &ctx, vec![]);
    for label in ["Sunlight", "Penumbra", "Umbra"] {
        assert!(display.has(label), "{label} {}", app.report_status)
    }
    let play = app.report_preview.as_ref().unwrap().1.lighting.clone().unwrap();
    let first = play.clips.iter().find(|c| c.state == stkcraft_engine::LightingPhase::Umbra).unwrap();
    let y = display.position("Umbra").y;
    let left = display.track.left() + (display.track.width() * 0.22).clamp(110., 245.) + 8.;
    let x = left + (display.track.right() - 8. - left) * (first.center() / 210.) as f32;
    click(&mut app, &ctx, egui::pos2(x, y));
    assert_eq!(shared.lock().unwrap().minutes, first.center());
    assert!(app.windows.timeline);
    app.run_command("ui.timeline.lighting_close");
    assert!(!frame(&mut app, &ctx, vec![]).has("Umbra"));
    assert!(app.open_lighting("ISS (ZARYA)", stkcraft_engine::SunSource::AnalyticPreview));
    crate::tests::finish_panel_analysis(&mut app);
    shared.lock().unwrap().execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":90.})).unwrap();
    assert!(!frame(&mut app, &ctx, vec![]).has("Sunlight"));
    assert!(app.clear_stale_preview());
}

#[test]
fn lighting_constraint_editor_preserves_endpoints_and_access_evidence() {
    use stkcraft_scenario::timeline::{LightingCondition, SunSource};
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &json!({})).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.access_to = Some("ISS (ZARYA)".into());
    app.access_min_elevation_on = false;
    app.access_los = false;
    app.active_tab = RightTab::Access;
    app.windows.inspector = true;
    let ctx = egui::Context::default();
    let draw = |app: &mut StkApp| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| app.draw_access(ui));
        });
        out.textures_delta.clear();
    };
    draw(&mut app);
    assert_eq!(app.access_from.as_deref(), Some("GPS BIIR-5"));
    assert!(app.track_filters().lighting.is_none());
    app.access_lighting.sun_source = SunSource::AnalyticPreview;
    app.access_lighting.to = Some(LightingCondition::Penumbra);
    let filters = app.track_filters();
    draw(&mut app);
    let constraints = app.access_constraints();
    assert_eq!(constraints, vec![json!({"type":"lighting","condition":"penumbra","endpoint":"to","sunSource":"analyticPreview"})]);
    let mut engine = shared.lock().unwrap();
    let result = engine
        .execute("access.compute", &json!({"from":"GPS BIIR-5","to":"ISS (ZARYA)","startMinutes":0.,"stopMinutes":180.,"constraints":constraints}))
        .unwrap();
    let revision = engine.scene_revision().unwrap();
    let read = |f| AccessRun::from_result("GPS BIIR-5".into(), "ISS (ZARYA)".into(), f, revision.clone(), result.clone());
    let run = read(filters).unwrap();
    assert!(!run.events.is_empty());
    app.access_lighting.from = Some(LightingCondition::Umbra);
    assert!(read(app.track_filters()).is_none());
    app.access_lighting = Default::default();
    assert!(read(app.track_filters()).is_none());
}

#[test]
fn access_angles_editor_keeps_directed_angles_and_rejects_stale_results() {
    use stkcraft_scenario::timeline::SunSource;
    let mut e = Engine::new();
    e.execute("scenario.sample", &serde_json::Value::Null).unwrap();
    e.execute("object.create.facility", &json!({"name":"Site","body":"earth","lat":47.,"lon":15.,"height":0.})).unwrap();
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(shared.clone());
    app.access_from = Some("Site".into());
    app.access_to = Some("ISS (ZARYA)".into());
    app.access_min_elevation_on = false;
    app.access_los = false;
    app.from_azimuth_deg = Some([315., 45.]);
    app.to_azimuth_deg = Some([20., 180.]);
    app.access_lighting.from_ground_elevation_deg = Some([-12., 90.]);
    app.access_lighting.sun_source = SunSource::AnalyticPreview;
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| app.draw_access(ui));
    });
    out.textures_delta.clear();
    let constraints = app.access_constraints();
    assert_eq!(constraints.len(), 3);
    assert_eq!(constraints[0]["endpoint"], "from");
    assert_eq!(constraints[1]["endpoint"], "to");
    assert_eq!(constraints[2]["type"], "sunGroundElevation");
    let mut e = shared.lock().unwrap();
    let result = e
        .execute("access.compute", &json!({"from":"Site","to":"ISS (ZARYA)","startMinutes":0.,"stopMinutes":10.,"constraints":constraints}))
        .unwrap();
    let read = |filters| AccessRun::from_result("Site".into(), "ISS (ZARYA)".into(), filters, e.scene_revision().unwrap(), result.clone());
    assert!(read(app.track_filters()).is_some());
    app.to_azimuth_deg = None;
    assert!(read(app.track_filters()).is_none());
}

#[test]
fn access_time_editor_keeps_exact_transitions_and_invalidates_changed_tracks() {
    let mut e = Engine::new();
    e.execute("scenario.sample", &serde_json::Value::Null).unwrap();
    let shared = Arc::new(Mutex::new(e));
    let mut app = StkApp::new(shared.clone());
    app.access_from = Some("ISS (ZARYA)".into());
    app.access_to = Some("GPS BIIR-5".into());
    app.access_min_elevation_on = false;
    app.access_los = false;
    let filters = json!([{"type":"intervals","endpoint":"to","action":"exclude","windowsMinutes":[[0.25,0.251]]},{"type":"duration","endpoint":"from","minSeconds":1.}]);
    app.access_temporal = serde_json::from_value(filters.clone()).unwrap();
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| app.draw_access(ui));
    });
    out.textures_delta.clear();
    assert_eq!(json!(app.access_constraints()), filters);
    let mut e = shared.lock().unwrap();
    let result = e
        .execute("access.compute", &json!({"from":"ISS (ZARYA)","to":"GPS BIIR-5","startMinutes":0.,"stopMinutes":1.,"constraints":filters}))
        .unwrap();
    let read = |filters| AccessRun::from_result("ISS (ZARYA)".into(), "GPS BIIR-5".into(), filters, e.scene_revision().unwrap(), result.clone());
    assert_eq!(read(app.track_filters()).unwrap().events.len(), 2);
    app.access_temporal.pop();
    assert!(read(app.track_filters()).is_none());
}
