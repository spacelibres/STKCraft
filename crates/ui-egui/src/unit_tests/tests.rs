use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

fn engine_with_objects() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    if let Some(scenario) = engine.scenario.as_mut() {
        scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
        scenario.add_target("TARGET-1", 35.0, -120.0, 0.0, None).unwrap();
        scenario.add_sensor("STATION-SENSOR", "STATION", 30.0, 45.0, 10.0, None).unwrap();
    }
    engine
}

pub(super) fn finish_panel_analysis(app: &mut StkApp) {
    let ctx = egui::Context::default();
    for _ in 0..15_000 {
        if app.panel_analysis.is_none() {
            return;
        }
        app.poll_analysis(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(app.panel_analysis.is_none(), "analysis worker did not finish");
}

#[test]
fn panel_analysis_cancel_before_publication_preserves_the_file() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    app.report_kind = "object".into();
    let dir = std::env::temp_dir().join(format!("stkcraft-pending-save-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("keep.txt");
    let wait_for_files = |expected| {
        for _ in 0..2_000 {
            if std::fs::read_dir(&dir).unwrap().count() == expected {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("expected {expected} files in the staging directory");
    };
    std::fs::write(&path, b"existing").unwrap();
    app.report_save_path = path.to_string_lossy().into_owned();
    app.save_report();
    assert!(app.panel_analysis.is_some());
    wait_for_files(2);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "existing");
    assert!(app.filtered_commands().iter().any(|(id, label, _)| id == "ui.analysis.cancel" && label == "Cancel analysis"));
    app.run_command("ui.analysis.cancel");
    assert_eq!(app.report_status, "Cancellation requested");
    assert!(app.panel_analysis.is_some());
    assert!(!app.cancel_analysis());
    assert!(matches!(
        shared.lock().unwrap().start_analysis("report.generate", json!({"kind":"object"})),
        Err(stkcraft_engine::EngineError::AnalysisBusy)
    ));
    finish_panel_analysis(&mut app);
    assert_eq!(app.report_status, "Analysis cancelled");
    assert!(app.panel_analysis.is_none());
    wait_for_files(1);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "existing");
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(!app.report_content.is_empty());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn panel_analysis_displays_real_work_and_cancels_outside_the_originating_panel() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(shared);
    app.language = Language::En;
    app.access_from = Some("STATION".into());
    app.access_to = Some("ISS (ZARYA)".into());
    app.compute_access("STATION", "ISS (ZARYA)");
    app.windows.inspector = false;
    let job = &app.panel_analysis.as_ref().unwrap().job;
    for _ in 0..2_000 {
        if job.state_calls() > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let calls = job.state_calls();
    assert!(calls > 0);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut frame = |events| {
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 300.0)));
        let mut output = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |ui| app.draw_analysis(ui, false));
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::Text(text) => Some((text.galley.text().to_string(), text.pos + text.galley.size() * 0.5)),
                _ => None,
            })
            .chain(icons::named_buttons(&output.platform_output).into_iter().map(|(label, rect)| (label, rect.center())))
            .collect::<Vec<_>>()
    };
    frame(vec![]);
    let labels = frame(vec![]);
    assert!(labels.iter().any(|(label, _)| label == "State evaluations"));
    assert!(labels.iter().any(|(label, _)| label.parse::<usize>().is_ok_and(|count| count >= calls)));
    let pos = labels.iter().find(|(label, _)| label == "Cancel analysis").unwrap().1;
    let click = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    frame(vec![egui::Event::PointerMoved(pos), click(true)]);
    frame(vec![click(false)]);
    assert_eq!(app.access_status, "Cancellation requested");
    finish_panel_analysis(&mut app);
    assert!(app.panel_analysis.is_none());
    assert!(app.access_run.is_none());
    assert_eq!(app.access_status, "Analysis cancelled");
    assert!(!app.cancel_analysis());
    app.startup_analysis = Some(RightTab::Report);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw_analysis(ui, true));
    output.textures_delta.clear();
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()=="Waiting for kernels")));
    assert!(app.cancel_analysis());
    assert!(app.startup_analysis.is_none());
    assert_eq!(app.report_status, "Analysis cancelled");
}

#[test]
fn panel_analysis_rejects_edited_report_outputs_before_publication() {
    let path = std::env::temp_dir().join(format!("stkcraft-pending-edit-{}.svg", std::process::id()));
    std::fs::write(&path, b"existing").unwrap();
    for change in ["save-path", "chart-size", "chart-format", "report-input", "scene"] {
        let shared = Arc::new(Mutex::new(engine_with_objects()));
        let mut app = StkApp::new(shared.clone());
        app.language = Language::En;
        app.report_target = "ISS (ZARYA)".into();
        app.report_save_path = path.to_string_lossy().into_owned();
        if change.starts_with("chart") {
            app.export_chart_to(&path.to_string_lossy(), app.report_width, app.report_height);
        } else {
            app.save_report();
        }
        assert!(app.panel_analysis.is_some(), "{}", app.report_status);
        match change {
            "save-path" => app.report_save_path.clear(),
            "chart-size" => app.report_width += 1,
            "chart-format" => app.report_chart_format = "png".into(),
            "report-input" => app.report_target = "GPS BIIR-5".into(),
            _ => {
                shared.lock().unwrap().execute("scenario.sample", &json!({})).unwrap();
            }
        }
        finish_panel_analysis(&mut app);
        assert_eq!(app.report_status, "Inputs changed. Run again.", "{change}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "existing", "{change}");
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn panel_analysis_rejects_changed_access_or_linked_report_inputs() {
    for change in ["pair", "constraint", "sampling", "linked", "undo"] {
        let shared = Arc::new(Mutex::new(engine_with_objects()));
        let mut app = StkApp::new(shared.clone());
        app.language = Language::En;
        app.access_from = Some("STATION".into());
        app.access_to = Some("ISS (ZARYA)".into());
        app.compute_access("STATION", "ISS (ZARYA)");
        assert!(app.panel_analysis.is_some() && app.access_run.is_none());
        match change {
            "pair" => app.access_to = Some("GPS BIIR-5".into()),
            "constraint" => app.access_min_elevation = 45.0,
            "sampling" => {
                let engine = shared.lock().unwrap();
                let mut draft = engine.scenario.as_ref().unwrap().access;
                draft.step_seconds *= 2.0;
                app.access_draft = Some((engine.scene_revision().unwrap(), draft));
            }
            "linked" => {
                finish_panel_analysis(&mut app);
                app.report_kind = "access".into();
                app.generate_report();
                assert!(app.panel_analysis.is_some());
                app.access_min_elevation = 45.0;
                finish_panel_analysis(&mut app);
                assert!(app.report_content.is_empty());
                assert_eq!(app.report_status, "Inputs changed. Run again.");
                continue;
            }
            _ => {
                let mut engine = shared.lock().unwrap();
                engine.execute("access.settings", &json!({"stepSeconds":37.0})).unwrap();
                engine.execute("edit.undo", &json!({})).unwrap();
            }
        }
        finish_panel_analysis(&mut app);
        assert!(app.access_run.is_none(), "{change}");
        assert_eq!(app.access_status, "Inputs changed. Run again.", "{change}");
    }
}

#[test]
fn panel_analysis_manual_preview_expires_after_replacing_the_scenario() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(shared.clone());
    app.report_kind = "object".into();
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(!app.report_content.is_empty());
    shared.lock().unwrap().execute("scenario.sample", &json!({})).unwrap();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| app.draw_report(ui)).textures_delta.clear();
    assert!(app.report_content.is_empty());
}

#[test]
fn panel_analysis_manual_access_sampling_expires_preview_and_protects_export() {
    let mut engine = engine_with_objects();
    engine.execute("scenario.set", &json!({"durationMinutes":10.0})).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    app.report_kind = "access".into();
    app.report_use_access = false;
    app.report_target = "STATION".into();
    app.report_access_to = "ISS (ZARYA)".into();
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(!app.report_content.is_empty(), "{}", app.report_status);
    let path = std::env::temp_dir().join(format!("stkcraft-manual-access-{}.txt", std::process::id()));
    std::fs::write(&path, "keep").unwrap();
    app.report_save_path = path.to_string_lossy().into_owned();
    app.save_report();
    assert!(app.panel_analysis.is_some());
    let (revision, mut sampling) = {
        let e = shared.lock().unwrap();
        (e.scene_revision().unwrap(), e.scenario.as_ref().unwrap().access)
    };
    sampling.tolerance_seconds /= 2.0;
    app.access_draft = Some((revision, sampling));
    finish_panel_analysis(&mut app);
    assert!(app.report_content.is_empty());
    assert_eq!(app.report_status, "Inputs changed. Run again.");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep");
    std::fs::remove_file(path).unwrap();

    for kind in ["object", "orbit"] {
        app.report_kind = kind.into();
        app.report_target = "ISS (ZARYA)".into();
        app.generate_report();
        app.access_draft = None;
        finish_panel_analysis(&mut app);
        assert!(!app.report_content.is_empty(), "{kind}: {}", app.report_status);
        app.access_draft = Some((shared.lock().unwrap().scene_revision().unwrap(), sampling));
        app.poll_analysis(&egui::Context::default());
        assert!(!app.report_content.is_empty(), "{kind}: {}", app.report_status);
    }
}

#[test]
fn panel_analysis_paused_results_schedule_refresh_and_repaint_after_late_edits() {
    use std::time::Duration;
    for (tab, linked) in [(RightTab::Access, false), (RightTab::Report, false), (RightTab::Report, true)] {
        let mut engine = engine_with_objects();
        engine.execute("scenario.set", &json!({"durationMinutes":10.0})).unwrap();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(shared.clone());
        app.language = Language::En;
        app.playing = false;
        app.windows.inspector = true;
        app.active_tab = tab;
        let notice = if tab == RightTab::Report && !linked {
            app.report_kind = "object".into();
            app.generate_report();
            "Inputs changed. Run again."
        } else {
            app.access_from = Some("STATION".into());
            app.access_to = Some("ISS (ZARYA)".into());
            if linked {
                app.access_min_elevation_on = true;
                app.access_min_elevation = 90.0;
                app.report_kind = "access".into();
                app.report_use_access = true;
            }
            app.compute_access("STATION", "ISS (ZARYA)");
            "Access changed. Recompute."
        };
        finish_panel_analysis(&mut app);
        if linked {
            assert!(app.access_run.as_ref().unwrap().overlay.windows.is_empty());
            assert!(app.report_preview.is_none());
        }
        let ctx = egui::Context::default();
        let delays = Arc::new(Mutex::new(Vec::new()));
        let observed = delays.clone();
        ctx.set_repaint_observer(move |request| observed.lock().unwrap().push(request.delay));
        let paint = |app: &mut StkApp| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                if tab == RightTab::Report {
                    app.draw_report(ui);
                } else {
                    app.draw_access(ui);
                }
            });
            output.textures_delta.clear();
            output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()==notice))
        };
        assert!(!paint(&mut app));
        delays.lock().unwrap().clear();
        app.poll_analysis(&ctx);
        assert_eq!(delays.lock().unwrap().as_slice(), &[Duration::from_millis(250)]);
        // The control connection replaces the scenario after the panel has
        // drawn, but before the idle end-of-frame poll.
        assert!(!paint(&mut app));
        shared.lock().unwrap().execute("scenario.sample", &json!({})).unwrap();
        delays.lock().unwrap().clear();
        app.poll_analysis(&ctx);
        assert!(delays.lock().unwrap().contains(&Duration::ZERO));
        assert!(app.access_run.is_none() && app.report_content.is_empty());
        assert!(paint(&mut app));
        delays.lock().unwrap().clear();
        app.poll_analysis(&ctx);
        assert!(delays.lock().unwrap().is_empty());
    }
}

#[test]
fn mission_pair_sampling_editor_applies_one_undoable_command() {
    use egui::{Event, Pos2};
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(shared.clone());
    app.language = Language::En;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx.global_style_mut(|style| style.animation_time = 0.0);
    let mut frame = |events: Vec<Event>| {
        let input =
            egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 800.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| app.draw_access(ui));
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5)),
                _ => None,
            })
            .chain(icons::named_buttons(&output.platform_output).into_iter().map(|(label, rect)| (label, rect.center())))
            .collect::<Vec<_>>()
    };
    let pointer = |pos: Pos2, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let locate = |items: &[(String, Pos2)], label: &str| {
        items.iter().find(|(text, _)| text.starts_with(label)).unwrap_or_else(|| panic!("missing {label} in {items:?}")).1
    };
    frame(vec![]);
    let header = locate(&frame(vec![]), "Step ");
    frame(vec![Event::PointerMoved(header), pointer(header, true)]);
    frame(vec![pointer(header, false)]);
    let fields = frame(vec![]);
    let step = locate(&fields, "60");
    let moved = step + egui::vec2(30.0, 0.0);
    frame(vec![Event::PointerMoved(step), pointer(step, true)]);
    frame(vec![Event::PointerMoved(moved)]);
    frame(vec![pointer(moved, false)]);
    let read = || shared.lock().unwrap().scenario.as_ref().unwrap().access;
    let before = read();
    assert_eq!(before.step_seconds, 60.0);
    let apply = locate(&frame(vec![]), "Apply sampling");
    frame(vec![Event::PointerMoved(apply), pointer(apply, true)]);
    frame(vec![pointer(apply, false)]);
    assert!(read().step_seconds > before.step_seconds);
    assert_eq!(read().tolerance_seconds, before.tolerance_seconds);
    shared.lock().unwrap().execute("edit.undo", &json!({})).unwrap();
    let restored = frame(vec![]);
    locate(&restored, "Step 60 s");
    assert_eq!(read(), before);
}

#[test]
fn mission_pair_playback_uses_signed_offsets_and_short_windows() {
    let mut scenario = Scenario::sample();
    scenario.start = scenario.epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(-12.0).unwrap()).unwrap();
    scenario.stop = scenario.epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(6.0).unwrap()).unwrap();
    let range = time_range(&scenario);
    assert_eq!(range, (-0.2, 0.1));
    assert!((advance_minutes(0.0, 12.0, 1.0, range) + 0.1).abs() < 1e-12);
    assert_eq!(advance_minutes(0.0, 12.0, 1.0, (2.0, 2.0)), 2.0);
}

#[test]
fn mission_pair_ui_honors_saved_settings_and_does_not_relabel_old_windows() {
    let mut engine = engine_with_objects();
    engine.execute("access.settings", &json!({"stepSeconds": 37.0, "toleranceSeconds": 0.01})).unwrap();
    engine.execute("scenario.set", &json!({"durationMinutes":2880.0})).unwrap();
    let direct = engine
        .execute(
            "access.compute",
            &json!({"from":"STATION","to":"ISS (ZARYA)", "stopMinutes":2880.0,
        "constraints":[{"type":"minElevation","minElevationDeg":10.0}]}),
        )
        .unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.access_from = Some("STATION".into());
    app.access_to = Some("ISS (ZARYA)".into());
    app.compute_access("STATION", "ISS (ZARYA)");
    finish_panel_analysis(&mut app);
    let expected: Vec<_> =
        direct["windows"].as_array().unwrap().iter().map(|w| (w["startMinutes"].as_f64().unwrap(), w["endMinutes"].as_f64().unwrap())).collect();
    assert!(!expected.is_empty());
    assert_eq!(app.access_run.as_ref().unwrap().overlay.windows, expected);
    app.report_kind = "access".into();
    app.report_format = "csv".into();
    app.language = Language::En;
    app.generate_report();
    finish_panel_analysis(&mut app);
    let report = shared
        .lock()
        .unwrap()
        .execute(
            "report.generate",
            &json!({"kind":"access","format":"csv","from":"STATION","to":"ISS (ZARYA)",
        "constraints":[{"type":"minElevation","minElevationDeg":10.0}]}),
        )
        .unwrap();
    assert_eq!(report["stateContext"], direct["stateContext"]);
    assert_eq!(app.report_content, report["content"]);
    let dir = std::env::temp_dir().join(format!("stkcraft-access-links-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("report.csv");
    let chart = dir.join("report.svg");
    app.report_save_path = path.to_string_lossy().to_string();
    app.save_report();
    finish_panel_analysis(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), app.report_content);
    app.export_chart_to(&chart.to_string_lossy(), 800, 500);
    finish_panel_analysis(&mut app);
    assert_eq!(std::fs::read_to_string(&chart).unwrap().matches("data-lane=\"access\"").count(), expected.len());
    shared.lock().unwrap().execute("time.set", &json!({"minutes":expected[0].0})).unwrap();
    assert!(app.active_access(&shared.lock().unwrap()).is_some());
    app.access_min_elevation = 30.0;
    assert!(app.access_overlay(&shared.lock().unwrap()).is_none());
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(app.report_content.is_empty());
    app.access_min_elevation = 10.0;
    app.access_to = Some("TARGET-1".into());
    assert!(app.access_overlay(&shared.lock().unwrap()).is_none());
    app.access_to = Some("ISS (ZARYA)".into());
    shared.lock().unwrap().execute("access.settings", &json!({"stepSeconds":30.0})).unwrap();
    assert!(app.access_overlay(&shared.lock().unwrap()).is_none());
    for file in [&path, &chart] {
        std::fs::write(file, "keep").unwrap();
    }
    app.save_report();
    finish_panel_analysis(&mut app);
    app.export_chart_to(&chart.to_string_lossy(), 800, 500);
    finish_panel_analysis(&mut app);
    for file in [&path, &chart] {
        assert_eq!(std::fs::read_to_string(file).unwrap(), "keep");
    }
    std::fs::remove_dir_all(dir).unwrap();
    app.access_range_on = true;
    app.access_range_max = 0.01;
    app.compute_access("STATION", "ISS (ZARYA)");
    finish_panel_analysis(&mut app);
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(app.report_content.contains("start_minutes"));
    assert_eq!(app.access_run.as_ref().unwrap().overlay.windows.len(), 0);
    app.compute_access("STATION", "MISSING");
    finish_panel_analysis(&mut app);
    assert!(app.access_run.is_none());
}

#[test]
fn time_range_is_seven_days_for_sample() {
    let s = Scenario::sample();
    let (start, stop) = time_range(&s);
    assert!((start - 0.0).abs() < f64::EPSILON);
    assert!((stop - 10_080.0).abs() < 1.0);
}

#[test]
fn solar_empty_workspace_does_not_create_a_mission() {
    let engine = Arc::new(Mutex::new(Engine::new()));
    let mut app = StkApp::new(engine.clone());
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert!(!output.shapes.is_empty());
    assert!(engine.lock().unwrap().scenario.is_none());
    output.textures_delta.clear();
    app.run_command("view.focus.earth");
    let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert!(!app.notes.iter().any(|note| note.contains("orbit tracks: analytic preview")));
    assert!(engine.lock().unwrap().scenario.is_none());
}

#[test]
fn earth_fixed_camera_keeps_facility_projection_over_six_hours() {
    let mut scenario = Scenario::sample();
    scenario.add_facility("REFERENCE-SITE", 18.0, 42.0, 0.0, None).unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(Engine::new())));
    app.display_frame = DisplayFrame::Itrf;
    let mut projections = Vec::new();
    for minutes in [0.0, 360.0] {
        let world = WorldSnapshot::build_with_resolvers(
            &scenario,
            minutes,
            &SceneOptions::new(),
            &|name, frame, t| scenario.object_state(name, frame, t),
            &|body, t| scenario.body_origin_icrf(body, t),
        )
        .unwrap();
        app.universe.camera.set_reference(app.display_frame, &world).unwrap();
        let site = world.objects.iter().find(|object| object.id == "REFERENCE-SITE").unwrap();
        let point = app.universe.camera.view(&world, 800, 600).unwrap().project(site.position).unwrap();
        projections.push(point);
    }
    let first = projections.first().unwrap();
    let last = projections.last().unwrap();
    assert!((first.0 - last.0).abs() < 1e-6, "fixed-site horizontal projection moved");
    assert!((first.1 - last.1).abs() < 1e-6, "fixed-site vertical projection moved");
}

#[test]
fn focus_on_missing_satellite_waits_for_its_ephemeris() {
    let mut app = StkApp::new(Arc::new(Mutex::new(engine_with_objects())));
    app.set_focus("titan");
    assert_eq!(app.pending_body_focus.as_deref(), Some("titan"));
    app.set_focus("earth");
    assert!(app.pending_body_focus.is_none(), "a new focus cancels the pending one");
}

#[test]
fn focus_reports_incompatible_coordinate_scale_instead_of_generic_missing_body() {
    let mut app = StkApp::new(Arc::new(Mutex::new(engine_with_objects())));
    app.language = Language::En;
    app.spice_positions.insert("earth".into(), Vec3::new(1000.0, 2000.0, 3000.0));
    assert!(!app.focus_universe("moon"));
    assert!(app.status.contains("analytic coordinates cannot be combined"), "{}", app.status);
    assert!(app.status.contains("moon") && app.status.contains("earth"), "{}", app.status);
}

#[test]
fn structured_scale_notice_precedes_other_notes_in_both_views() {
    let scenario = Scenario::sample();
    let options = SceneOptions::new().with_body_position("earth", Vec3::new(1000.0, 2000.0, 3000.0));
    let world = WorldSnapshot::build_with_resolvers(
        &scenario,
        0.0,
        &options,
        &|name, frame, minutes| scenario.object_state(name, frame, minutes),
        &|body, minutes| scenario.body_origin_icrf(body, minutes),
    )
    .unwrap();
    let scene = stkcraft_render::orbit2d::build(&world, "earth", 800, 400, 1.0).unwrap();
    let frame = universe::prepare(&world, &universe::Camera3d::default(), 800, 400, None).unwrap();
    let notes = (0..8).map(|i| format!("ordinary note {i}")).collect::<Vec<_>>();
    for notices in [&scene.notices, &frame.notices] {
        let shown = prioritized_scene_notes(Language::En, notices, &[], "", None, &notes, "earth");
        assert!(shown.first().unwrap().contains("analytic coordinates cannot be combined"), "{shown:?}");
        assert!(shown.first().unwrap().contains("moon") && shown.first().unwrap().contains("earth"), "{shown:?}");
    }
    let other = stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id: "titan", kernel_parent_id: "saturn" };
    let moon = stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id: "moon", kernel_parent_id: "earth" };
    let mut many = vec![other; 7];
    many.push(moon);
    assert!(prioritized_scene_notes(Language::En, &many, &[], "", None, &notes, "earth")[0].contains("moon"));
}

#[test]
fn local_scene_notices_exclude_unrelated_bodies_and_global_summary_retains_all() {
    use stkcraft_render::SceneNotice::IncompatibleAnalyticBody as Notice;
    let notices = [
        Notice { body_id: "moon", kernel_parent_id: "earth" },
        Notice { body_id: "mars", kernel_parent_id: "sun" },
        Notice { body_id: "titan", kernel_parent_id: "saturn" },
        Notice { body_id: "jupiter", kernel_parent_id: "sun" },
        Notice { body_id: "uranus", kernel_parent_id: "sun" },
        Notice { body_id: "neptune", kernel_parent_id: "sun" },
    ];
    let notes = vec!["Saturn orbit trajectory".to_string()];
    let saturn = prioritized_scene_notes(Language::En, &notices, &[], "", None, &notes, "saturn");
    assert!(saturn.iter().any(|line| line.contains("titan")));
    assert!(saturn.iter().all(|line| !line.contains("mars") && !line.contains("jupiter") && !line.contains("uranus") && !line.contains("neptune")));
    assert!(saturn.contains(&notes[0]));
    for focus in ["earth", "moon"] {
        let lines = prioritized_scene_notes(Language::En, &notices, &[], "", None, &notes, focus);
        assert!(lines.iter().any(|line| line.contains("moon") && line.contains("earth")));
        assert!(lines.iter().all(|line| !line.contains("titan") && !line.contains("mars")));
        assert!(lines.contains(&notes[0]));
    }
    for focus in ["solar-system", "milky-way"] {
        let lines = prioritized_scene_notes(Language::En, &notices, &[], "", None, &notes, focus);
        let summary = lines.join(" ");
        for body in ["moon", "mars", "titan", "jupiter", "uranus", "neptune"] {
            assert!(summary.contains(body), "{focus} missing {body}: {summary}");
        }
        assert!(lines.contains(&notes[0]));
    }
    let many = vec![Notice { body_id: "moon", kernel_parent_id: "earth" }; 100];
    let lines = prioritized_scene_notes(Language::En, &many, &[], "", None, &notes, "solar-system");
    assert!(lines[0].contains("Additional hidden bodies: 88"), "{lines:?}");
    assert!(lines[0].len() < 500, "summary must be bounded");
    assert!(lines.contains(&notes[0]));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn export_rejects_unpresented_structured_notice_before_overwriting() {
    const HASH: &str = "2989b5bc64ad91b37a7fe6759c0690b316d06d927ffb17717cd3560d2360385b";
    let mut engine = engine_with_objects();
    crate::time_fixture::load(&mut engine);
    let source = manual_spk_fixture("notice-export");
    engine.execute("kernel.load", &json!({"path":source,"sha256":HASH})).unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.language = Language::En;
    let destination = std::env::temp_dir().join(format!("stkcraft-notice-export-{}.png", std::process::id()));
    let original = b"existing image";
    std::fs::write(&destination, original).unwrap();
    for view in [View::Globe, View::SolarSystem, View::Orbit2d, View::Map] {
        app.view = view;
        app.export_png_to(&destination.to_string_lossy(), 320, 200);
        assert!(std::fs::read(&destination).unwrap() == original, "{view:?} overwrote an existing file");
        assert!(app.status.contains("analytic coordinates cannot be combined"), "{view:?}: {}", app.status);
    }
}

#[test]
fn hierarchy_navigation_preserves_mission_body_and_frame() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let before = shared.lock().unwrap().scenario.clone().unwrap();
    let mut app = StkApp::new(Arc::clone(&shared));
    for body in [CentralBody::Moon, CentralBody::Sun, CentralBody::Earth] {
        app.select_body(body);
        let guard = shared.lock().unwrap();
        let after = guard.scenario.as_ref().unwrap();
        assert_eq!(after.central_body, before.central_body, "camera focus changed mission body");
        assert_eq!(after.display_frame, before.display_frame, "camera focus changed mission frame");
    }
}

/// Everything camera navigation must leave untouched: saved project bytes (owners, units, orbits),
/// scene revision, undo history, engine clock and the published states of a terrestrial and a Mars object.
fn mission_fingerprint(engine: &Engine) -> (Vec<u8>, Option<stkcraft_engine::SceneRevision>, bool, f64, Vec<serde_json::Value>) {
    let bytes = engine.scenario.as_ref().unwrap().to_json_bytes().unwrap();
    let mut probe = Engine::new();
    probe.scenario = engine.scenario.clone();
    probe.minutes = engine.minutes;
    let states = ["ISS (ZARYA)", "MARS-BASE", "STATION"]
        .iter()
        .map(|name| probe.execute("object.state", &json!({"name": name, "frame": "icrf"})).unwrap())
        .collect();
    (bytes, engine.scene_revision(), engine.can_undo(), engine.minutes, states)
}

#[test]
fn camera_focus_and_body_selection_never_change_owners_units_or_saved_orbits() {
    let mut engine = engine_with_objects();
    engine.execute("object.create.facility", &json!({"name": "MARS-BASE", "body": "mars", "lat": 1.0, "lon": 2.0, "height": 0.0})).unwrap();
    engine.execute("scenario.set", &json!({"lengthUnit": "nmi"})).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let before = mission_fingerprint(&shared.lock().unwrap());
    assert_eq!(before.4[1]["parentBody"], "mars");
    assert_eq!(before.4[0]["unit"], "nmi");
    let mut app = StkApp::new(Arc::clone(&shared));
    for body in CentralBody::ALL {
        app.select_body(body);
    }
    for id in ["mars", "titan", "sun", "STATION", "earth"] {
        app.set_focus(id);
    }
    for command in ["view.solar_inner", "view.solar_system", "view.galaxy", "view.focus.moon", "view.focus.jupiter"] {
        app.run_command(command);
    }
    app.reset_universe_camera();
    let after = mission_fingerprint(&shared.lock().unwrap());
    assert!(after.0 == before.0, "camera navigation changed the saved project (owners, units or orbits)");
    assert_eq!(after.1, before.1, "camera navigation changed the scene revision");
    assert_eq!(after.2, before.2, "camera navigation added undo history");
    assert_eq!(after.3, before.3, "camera navigation moved the engine clock");
    assert_eq!(after.4, before.4, "camera navigation changed a published object state");
}

#[test]
fn welcome_is_default_and_solar_navigation_preserves_mission_body() {
    let engine = Arc::new(Mutex::new(engine_with_objects()));
    let before = engine.lock().unwrap().scenario.as_ref().unwrap().central_body;
    let mut app = StkApp::new(engine.clone());
    assert_eq!(app.view, View::Globe);
    app.run_command("view.solar_inner");
    assert!(app.camera.zoom > 10.0);
    app.run_command("view.solar_system");
    assert_eq!(app.camera.zoom, 1.0);
    app.run_command("view.focus.sun");
    assert_eq!(app.view, View::Globe);
    assert_eq!(app.central_body, CentralBody::Sun);
    app.run_command("view.solar_system");
    assert_eq!(engine.lock().unwrap().scenario.as_ref().unwrap().central_body, before);
    app.palette_query = "solar".to_string();
    assert!(app.filtered_commands().iter().any(|(id, _, _)| id == "view.solar_system"));
}

#[test]
fn advance_wraps_within_range() {
    let range = (0.0, 100.0);
    assert!((advance_minutes(0.0, 60.0, 1.0, range) - 1.0).abs() < 1e-9);
    assert!((advance_minutes(99.0, 120.0, 1.0, range) - 1.0).abs() < 1e-9);
    assert_eq!(advance_minutes(f64::NAN, 60.0, 1.0, range), 0.0);
}

#[test]
fn camera_drag_updates_orientation() {
    let mut camera = Camera::default();
    let before = camera.yaw;
    camera.drag(10.0, 0.0);
    assert!((camera.yaw - before).abs() > 0.0);
}

#[test]
fn object_tree_groups_and_nests_sensors() {
    let engine = engine_with_objects();
    let scenario = engine.scenario.as_ref().unwrap();
    let rows = object_tree(scenario);
    let satellites: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Satellite).collect();
    let facilities: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Facility).collect();
    let targets: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Target).collect();
    let sensors: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Sensor).collect();
    assert_eq!(satellites.len(), 2);
    assert!(satellites.iter().all(|row| row.propagator == Some(Propagator::Sgp4)));
    assert_eq!(facilities.len(), 1);
    assert_eq!(targets.len(), 1);
    assert_eq!(sensors.len(), 1);
    assert_eq!(sensors[0].depth, 1);
    let facility_index = rows.iter().position(|row| row.name == "STATION").unwrap();
    assert_eq!(rows[facility_index + 1].name, "STATION-SENSOR");
}

#[test]
fn display_unit_and_time_format_are_used() {
    let engine = engine_with_objects();
    let mut scenario = engine.scenario.as_ref().unwrap().clone();
    scenario.display.length_unit = LengthUnit::Mi;
    assert!(format_length(&scenario, 100.0).contains("mi"));
    scenario.display.length_unit = LengthUnit::Km;
    assert!(format_length(&scenario, 100.0).contains("km"));
    scenario.display.time_format = TimeFormat::Jd;
    let jd = format_clock(&scenario, scenario.epoch);
    scenario.display.time_format = TimeFormat::Iso;
    let iso = format_clock(&scenario, scenario.epoch);
    assert!(jd.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-'));
    assert!(iso.contains('T') && iso.ends_with('Z'));
}

#[test]
fn save_and_load_round_trip() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let dir = std::env::temp_dir().join("stkcraft-ui-save-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("scenario.stkcraft");
    let mut app = StkApp::new(shared);
    app.save_to_path(&path);
    assert!(path.exists(), "{}", app.status);
    app.open_path(&path);
    assert!(app.status.contains(&app.language.t("Open…").to_string()), "{}", app.status);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn display_refresh_does_not_log_background_scenario_queries() {
    let dir = std::env::temp_dir().join(format!("stkcraft-ui-poll-log-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut engine = Engine::new();
    engine.set_diagnostics(stkcraft_engine::diagnostics::Diagnostics::open(&dir).unwrap());
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    for _ in 0..10 {
        app.sync_engine_display();
    }
    shared.lock().unwrap().execute("scenario.sample", &Default::default()).unwrap();
    for _ in 0..10 {
        app.sync_engine_display();
    }
    let mut content = String::new();
    for level in ["debug", "info", "warn", "error"] {
        for entry in std::fs::read_dir(dir.join(level)).unwrap() {
            content.push_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap());
        }
    }
    assert!(!content.contains("scenario.info"), "background reads must not masquerade as user commands");
    assert!(content.contains("scenario.sample"));
}

#[test]
fn selectors_update_engine_state() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.display_frame = DisplayFrame::Itrf;
    app.central_body = CentralBody::Sun;
    app.access_from = Some("STATION".to_string());
    app.access_to = Some("ISS (ZARYA)".to_string());

    app.language = Language::ZhHans;
    app.palette_open = true;
    app.about_open = true;
    app.apply_engine_display();
    assert!(app.status.starts_with("Display frame:"), "{}", app.status);
    app.sync_engine_display();
    assert_eq!(app.engine_display_frame.as_deref(), Some("itrf"));
    assert_eq!(app.engine_central_body.as_deref(), Some("earth"));
    assert!(app.eop_summary.starts_with("EOP:"));
}

#[test]
fn display_state_parses_and_defaults() {
    let engine = engine_with_objects();
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    assert_eq!(app.display_frame, DisplayFrame::Icrf);
    assert_eq!(app.central_body, CentralBody::Earth);
    assert!(app.eop_summary.starts_with("EOP:"));
    app.display_frame = DisplayFrame::Teme;
    app.central_body = CentralBody::Moon;
    assert_eq!(parse_display_frame("itrf"), Some(DisplayFrame::Itrf));
    assert_eq!(parse_display_frame("teme"), Some(DisplayFrame::Teme));
    assert_eq!(parse_display_frame("fixed"), Some(DisplayFrame::Itrf));
    assert_eq!(parse_central_body("sun"), Some(CentralBody::Sun));
    assert_eq!(parse_central_body("earth"), Some(CentralBody::Earth));
    assert_eq!(parse_central_body("mars"), Some(CentralBody::Mars));
    assert_eq!(parse_central_body("phoebe"), None);
    assert_eq!(parse_central_body("MOON"), Some(CentralBody::Moon));
    for display in stkcraft_scenario::CentralBody::ALL {
        assert_eq!(parse_central_body(display.as_str()).map(|body| body.typed_body()), Some(display.body_id()));
    }
}

#[test]
fn propagator_selection_updates_engine() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let sink = Arc::new(RecentTrace::default());
    let guard = stkcraft_trace::install(sink.clone());
    app.set_propagator("absent-private-name", Propagator::Hpop);
    assert!(!app.dirty);
    app.set_propagator("ISS (ZARYA)", Propagator::Hpop);
    assert!(app.status.contains("hpop"), "{}", app.status);
    drop(guard);
    let rows = sink.0.lock().unwrap();
    let actions: Vec<_> = rows.iter().filter(|r| r["function"] == "ui::StkApp::set_propagator").collect();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0]["error"], true);
    assert_eq!(actions[1]["output"]["hpop"], json!(stkcraft_scenario::HpopOptions::default()));
    assert!(!json!(actions).to_string().contains("absent-private-name"));
    let engine = shared.lock().unwrap();
    let satellite = engine.scenario.as_ref().unwrap().satellite("ISS (ZARYA)").unwrap();
    assert_eq!(satellite.orbit_source.tle_model().unwrap().0, Propagator::Hpop);
    assert_eq!(satellite.orbit_source.tle_model().unwrap().1, Some(stkcraft_scenario::HpopOptions::default()));
}

#[test]
fn hpop_properties_use_effective_steps_and_integrators() {
    use stkcraft_scenario::{HpopIntegrator, HpopOptions, OrbitSource};
    for (configured, integrator, step) in [
        (None, "RK4", "10 s"),
        (Some(HpopOptions { integrator: HpopIntegrator::Rkf45, step_seconds: 60.125, gravity_degree: 8, ..Default::default() }), "RKF45", "60.125 s"),
    ] {
        let mut engine = engine_with_objects();
        let scene = engine.scenario.as_mut().unwrap();
        let OrbitSource::Tle { propagator, hpop, .. } = &mut scene.satellites[0].orbit_source else { panic!() };
        *propagator = Propagator::Hpop;
        *hpop = configured;
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        {
            let guard = shared.lock().unwrap();
            let scene = guard.scenario.as_ref().unwrap();
            app.remember_object(scene, ObjectRef::Satellite(&scene.satellites[0]));
        }
        let ctx = egui::Context::default();
        let sink = Arc::new(RecentTrace::default());
        let guard = stkcraft_trace::install(sink.clone());
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320., 640.))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.draw_properties(ui));
        });
        out.textures_delta.clear();
        drop(guard);
        let labels: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        assert!(labels.contains(&integrator) && labels.contains(&step), "{labels:?}");
        let rows = sink.0.lock().unwrap();
        assert!(rows.iter().any(|r| r["function"] == "ui::draw_properties::tle" && r["output"]["hpop"] == json!(configured.unwrap_or_default())));
    }
}

#[test]
fn sensor_edit_updates_engine() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let revision = shared.lock().unwrap().scene_revision().unwrap();
    app.apply_edit((
        revision,
        PendingEdit::Sensor {
            name: "STATION-SENSOR".to_string(),
            rect: true,
            half: 30.0,
            half_w: 12.0,
            half_h: 6.0,
            pointing: PointingMode::Tracking,
            target: "TARGET-1".to_string(),
            az: 0.0,
            el: 0.0,
        },
    ));
    assert!(app.status.contains("sensor.set"), "{}", app.status);
    let engine = shared.lock().unwrap();
    let scenario = engine.scenario.as_ref().unwrap();
    let sensor = scenario.sensors.iter().find(|sensor| sensor.name == "STATION-SENSOR").unwrap();
    match sensor.fov {
        SensorFov::Rectangular { half_width_deg, half_height_deg } => {
            assert!((half_width_deg - 12.0).abs() < 1e-9);
            assert!((half_height_deg - 6.0).abs() < 1e-9);
        }
        _ => panic!("expected rectangular fov"),
    }
    assert!(matches!(&sensor.boresight, Boresight::Tracking { target } if target == "TARGET-1"));
}

#[test]
fn facility_edit_updates_engine() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let revision = shared.lock().unwrap().scene_revision().unwrap();
    app.apply_edit((revision, PendingEdit::Facility { name: "STATION".to_string(), lat: 10.5, lon: 20.5, height: 0.5, mask: 5.0 }));
    assert!(app.status.contains("facility.set"), "{}", app.status);
    let engine = shared.lock().unwrap();
    let facility = engine.scenario.as_ref().unwrap().facilities.iter().find(|facility| facility.name == "STATION").unwrap();
    assert!((facility.lat_deg - 10.5).abs() < 1e-12);
    assert!((facility.elevation_mask_deg - 5.0).abs() < 1e-12);
}

#[test]
fn access_panel_computes_windows() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.access_from = Some("STATION".to_string());
    app.access_to = Some("ISS (ZARYA)".to_string());
    app.access_min_elevation_on = true;
    app.access_min_elevation = 0.0;
    app.compute_access("STATION", "ISS (ZARYA)");
    finish_panel_analysis(&mut app);
    assert!(app.access_status.starts_with("Access:"), "{}", app.access_status);
    assert!(app.access_overlay(&shared.lock().unwrap()).is_some());
}

#[test]
fn view_presets_zoom_and_png_export() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.apply_preset(ViewPreset::EarthFixed);
    assert_eq!(app.display_frame, DisplayFrame::Itrf);
    assert!(app.status.contains("Earth-fixed"), "{}", app.status);
    app.camera.zoom_by(0.5);
    assert!(app.camera.zoom > 1.0);
    app.camera.pan_by(10.0, -5.0);
    assert!((app.camera.pan_x - 10.0).abs() < 1e-6);
    app.apply_preset(ViewPreset::TopDown);
    assert!(app.camera.pitch > 1.0);
    let path = std::env::temp_dir().join("stkcraft_m6_export_test.png");
    let text = path.to_string_lossy().to_string();
    app.export_png_to(&text, 320, 200);
    assert!(app.status.contains("Exported"), "{}", app.status);
    assert!(path.exists());
    app.view = View::Map;
    app.export_png_to(&text, 320, 200);
    assert!(app.status.contains("Exported"), "{}", app.status);
    let map = image::open(&path).unwrap().to_rgba8();
    assert_eq!(map.dimensions(), (320, 200));
    assert!(map.pixels().any(|pixel| pixel.0[2] > pixel.0[0]), "Earth map image is present");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn interactive_export_rejects_unavailable_element_state() {
    let mut engine = engine_with_objects();
    let scenario = engine.scenario.as_mut().unwrap();
    let epoch = scenario.epoch.tai_seconds_f64();
    scenario
        .add_satellite_orbit(
            "Probe",
            stkcraft_scenario::BodyId::Mars,
            Some(stkcraft_scenario::OrbitElements {
                dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
                epoch_tai: stkcraft_time::Epoch::from_tai_seconds_f64(epoch).unwrap(),
                frame: stkcraft_scenario::ElementFrame::Icrf,
                semi_major_axis_km: 4000.0,
                eccentricity: 0.0,
                inclination_deg: 0.0,
                raan_deg: 0.0,
                arg_perigee_deg: 0.0,
                true_anomaly_deg: 0.0,
            }),
            None,
            None,
        )
        .unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    let path = std::env::temp_dir().join(format!("stkcraft-unavailable-export-{}.png", std::process::id()));
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    assert!(app.status.contains(app.language.t("Interactive element export unavailable pending background PCK verification")));
    assert!(!path.exists());
}

#[test]
fn interactive_export_rejects_spk_satellite_and_sensor_without_overwriting() {
    let mut engine = engine_with_objects();
    let scenario = engine.scenario.as_mut().unwrap();
    scenario.add_satellite_orbit("SPK-PROBE", BodyId::Earth, None, Some(42), None).unwrap();
    scenario.add_sensor("SPK-SENSOR", "SPK-PROBE", 30.0, 45.0, 10.0, None).unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.language = Language::En;
    let path = std::env::temp_dir().join(format!("stkcraft-spk-export-{}.png", std::process::id()));
    let original = b"existing image contents";
    std::fs::write(&path, original).unwrap();
    for view in [View::Globe, View::SolarSystem, View::Map, View::Orbit2d] {
        app.view = view;
        app.export_png_to(&path.to_string_lossy(), 320, 200);
        assert!(std::fs::read(&path).unwrap() == original, "{view:?} overwrote an existing file");
        assert!(
            app.status.contains("SPK mission object export unavailable until coordinate-scale-aware states are implemented"),
            "{view:?}: {}",
            app.status
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn verified_element_orbit_appears_after_background_validation() {
    let mut engine = engine_with_objects();
    let scenario = engine.scenario.as_mut().unwrap();
    let epoch = scenario.epoch.tai_seconds_f64();
    scenario
        .add_satellite_orbit(
            "Probe",
            stkcraft_scenario::BodyId::Earth,
            Some(stkcraft_scenario::OrbitElements {
                dynamical_convention: DynamicalConvention::GeocentricTtScaled,
                epoch_tai: stkcraft_time::Epoch::from_tai_seconds_f64(epoch).unwrap(),
                frame: stkcraft_scenario::ElementFrame::Icrf,
                semi_major_axis_km: 4000.0,
                eccentricity: 0.0,
                inclination_deg: 0.0,
                raan_deg: 0.0,
                arg_perigee_deg: 0.0,
                true_anomaly_deg: 0.0,
            }),
            None,
            None,
        )
        .unwrap();
    let path = std::env::temp_dir().join(format!("stkcraft-ui-gm-{}.tpc", std::process::id()));
    std::fs::write(&path, b"KPL/PCK\n\\begindata\nBODY399_GM = 4000\n").unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &serde_json::json!({"body":399,"path":path,
            "sha256":"7688ef7b857c3e97aa5f75fa191ca215279d5c85b947a122f61cb480a2c0ad51","dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let context = egui::Context::default();
    let mut visible = false;
    for _ in 0..500 {
        let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        let engine = shared.lock().unwrap();
        if let Ok(world) = app.world_for_view(&engine) {
            visible = world.objects.iter().any(|object| object.id == "Probe")
                && world.paths.iter().any(|path| path.object_id.as_deref() == Some("Probe"))
                && stkcraft_render::orbit2d::build(&world, "earth", 800, 400, 1.0)
                    .is_ok_and(|scene| scene.labels.iter().any(|label| label.text == "Probe"));
        }
        if visible {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(visible, "a validated user-supplied GM should produce the element state and track");
    assert!(app.focus_universe("Probe"));
}

#[test]
fn report_panel_generates_previews_exports_and_reports_errors() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.report_kind = "orbit".to_string();
    app.report_target = "ISS (ZARYA)".to_string();
    app.report_format = "txt".to_string();
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(app.report_status.starts_with("Report:"), "{}", app.report_status);
    assert!(!app.report_content.is_empty());
    assert!(app.report_content.contains("ISS"));
    app.report_format = "csv".to_string();
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(app.report_content.contains(','), "{}", app.report_content);
    app.report_target = "MISSING".to_string();
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(app.report_status.starts_with("Report failed:"), "{}", app.report_status);
    app.report_target = "ISS (ZARYA)".to_string();
    let report_path = std::env::temp_dir().join("stkcraft_m7_report.txt");
    app.report_save_path = report_path.to_string_lossy().to_string();
    app.save_report();
    finish_panel_analysis(&mut app);
    assert!(app.report_status.starts_with("Report saved:"), "{}", app.report_status);
    assert!(report_path.exists());
    let chart_path = std::env::temp_dir().join("stkcraft_m7_report.svg");
    app.report_chart_format = "svg".to_string();
    app.export_chart_to(&chart_path.to_string_lossy(), 320, 200);
    finish_panel_analysis(&mut app);
    assert!(app.report_status.starts_with("Chart exported:"), "{}", app.report_status);
    assert!(chart_path.exists());
    let _ = std::fs::remove_file(&report_path);
    let _ = std::fs::remove_file(&chart_path);
}

#[test]
fn stk_import_scan_import_and_error_report() {
    let stamp = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("stkcraft-ui-sc-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
            dir.join("Demo.sc"),
            "stk.v.12.0\nBEGIN Scenario\n Name \"Imported Demo\"\n BeginTime \"1 Jan 2026 00:00:00.000\"\n EndTime \"1 Jan 2026 01:00:00.000\"\nEND Scenario\n",
        )
        .unwrap();
    std::fs::write(
            dir.join("Sat1.sat"),
            "stk.v.12.0\nBEGIN Satellite\n Name \"Sat1\"\n Propagator \"SGP4\"\n TLE1 \"1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999\"\n TLE2 \"2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345\"\nEND Satellite\n",
        )
        .unwrap();
    std::fs::write(dir.join("Gs.fac"), "stk.v.12.0\nBEGIN Facility\n Name \"Gs\"\n Latitude 10.0\n Longitude 20.0\n Height 0.2\nEND Facility\n")
        .unwrap();
    std::fs::write(dir.join("Tgt.tgt"), "stk.v.12.0\nBEGIN Target\n Name \"Tgt\"\n Latitude -5.0\n Longitude 30.0\nEND Target\n").unwrap();
    std::fs::write(
        dir.join("Sensor1.sen"),
        "stk.v.12.0\nBEGIN Sensor\n Name \"Sensor1\"\n Parent \"Sat1\"\n HalfAngle 12.0\n Azimuth 10.0\n Elevation 5.0\nEND Sensor\n",
    )
    .unwrap();
    std::fs::write(dir.join("Workbook.wb"), "recorded only\n").unwrap();

    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.stk_import_path = dir.to_string_lossy().to_string();
    app.scan_stk_import(false);
    assert!(app.stk_import_status.starts_with("STK import:"), "{}", app.stk_import_status);
    assert!(app.stk_import_report.contains("Imported Demo"));
    assert!(app.stk_import_report.contains("fidelity: A"));
    assert!(app.stk_import_report.contains("Sat1"));
    assert!(app.stk_import_report.contains("workbook"));
    app.scan_stk_import(true);
    assert!(app.stk_import_status.contains("imported"), "{}", app.stk_import_status);
    {
        let engine = shared.lock().unwrap();
        assert_eq!(engine.scenario.as_ref().unwrap().name, "Imported Demo");
    }
    app.stk_import_path = dir.join("missing").to_string_lossy().to_string();
    app.scan_stk_import(false);
    assert!(app.stk_import_status.contains("failed"), "{}", app.stk_import_status);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn kernel_panel_lists_and_reports_errors() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.refresh_kernels();
    assert_eq!(app.kernel_list_text, "No kernels loaded");
    assert!(app.kernel_status.contains('0'), "{}", app.kernel_status);
    app.kernel_path = std::env::temp_dir().join("stkcraft_missing_kernel.bsp").to_string_lossy().to_string();
    app.load_kernel();
    assert!(app.kernel_status.contains("failed"), "{}", app.kernel_status);
    app.query_kernel();
    assert!(app.kernel_status.contains("failed"), "{}", app.kernel_status);
    let path = std::env::temp_dir().join(format!("stkcraft-panel-{}.tpc", std::process::id()));
    std::fs::write(&path, "KPL/PCK\n\\begindata\nBODY499_GM = 4000\n").unwrap();
    app.kernel_path = path.to_string_lossy().into_owned();
    app.load_kernel();
    assert!(app.kernel_list_text.contains("pck") && app.kernel_list_text.contains("stkcraft-panel-"), "{}", app.kernel_list_text);
    let renamed_spk = std::env::temp_dir().join(format!("stkcraft-panel-renamed-{}.dat", std::process::id()));
    std::fs::write(&renamed_spk, b"DAF/SPK ").unwrap();
    app.kernel_path = renamed_spk.to_string_lossy().into_owned();
    app.load_kernel();
    assert_eq!(app.kernel_status, app.language.t("Use the manual SPK fields and expected SHA-256"));
    assert_eq!(shared.lock().unwrap().kernel_generation(), 1);
    assert!(app.kernel_state_text.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn kernel_state_panel_displays_actual_source_and_scale_metadata() {
    const HASH: &str = "2989b5bc64ad91b37a7fe6759c0690b316d06d927ffb17717cd3560d2360385b";
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let managed = manual_spk_fixture("query-unused-managed");
    let prepared = Engine::prepare_verified_spk(&managed, HASH).unwrap();
    shared.lock().unwrap().install_verified_spk(prepared).unwrap();
    let path = manual_spk_fixture("query-source");
    shared.lock().unwrap().execute("kernel.load", &json!({"path":path,"sha256":HASH})).unwrap();
    let mut app = StkApp::new(shared);
    app.language = Language::En;
    app.kernel_target = 42;
    app.kernel_center = 0;
    app.query_kernel();
    assert!(app.kernel_state_text.contains("query-source"), "{}", app.kernel_state_text);
    assert!(app.kernel_state_text.contains(HASH), "{}", app.kernel_state_text);
    assert!(app.kernel_state_text.contains("user-supplied"), "{}", app.kernel_state_text);
    assert!(app.kernel_state_text.contains("TDB"), "{}", app.kernel_state_text);
    assert!(app.kernel_state_text.contains("unverified"), "{}", app.kernel_state_text);
    assert!(!app.kernel_state_text.contains("query-unused-managed"), "{}", app.kernel_state_text);
}

#[test]
fn kernel_load_command_opens_the_manual_kernel_panel() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(shared);
    app.windows.inspector = false;
    app.active_tab = RightTab::Properties;
    app.run_command("kernel.load");
    assert!(app.windows.inspector && app.active_tab == RightTab::Tools && app.tools_tab == ToolsTab::Kernels);
}

#[cfg(not(target_arch = "wasm32"))]
fn manual_spk_fixture(label: &str) -> std::path::PathBuf {
    let mut bytes = vec![0_u8; 9 * 1024];
    bytes[..8].copy_from_slice(b"DAF/SPK ");
    for (offset, value) in [(8, 2_i32), (12, 6), (76, 2), (1064, 42), (1068, 0), (1072, 1), (1076, 9), (1080, 1025), (1084, 1040)] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, value) in [(1040, 1.0_f64), (1048, -60.0), (1056, 60.0)] {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    for (index, value) in [7000.0_f64, 0.0, 0.0, 0.0, 7.5, 0.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0, -60.0, 60.0, 1.0, 2.0].into_iter().enumerate() {
        let offset = 8192 + index * 8;
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    let path =
        std::env::temp_dir().join(format!("stkcraft-manual-{label}-{}-{}.bsp", std::process::id(), TEST_COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[cfg(not(target_arch = "wasm32"))]
fn finish_manual_spk_test(app: &mut StkApp, ctx: &egui::Context) {
    for _ in 0..500 {
        {
            let mut engine = app.engine.lock().unwrap();
            app.manual_spk_loader.update(&mut engine, ctx);
        }
        if !app.manual_spk_loader.is_pending() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("manual SPK worker did not finish within bounded test interval");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn manual_spk_wrong_hash_does_not_block_or_modify_engine() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let ctx = egui::Context::default();
    app.manual_spk_path = manual_spk_fixture("bad-hash").to_string_lossy().into_owned();
    app.manual_spk_sha256 = "0".repeat(64);
    app.start_manual_spk(&ctx);
    assert!(app.manual_spk_loader.is_pending());
    assert_eq!(shared.try_lock().unwrap().kernel_generation(), 0);
    app.run_command("ui.window.tree");
    assert!(app.manual_spk_loader.is_pending());
    app.start_manual_spk(&ctx);
    finish_manual_spk_test(&mut app, &ctx);
    assert!(matches!(app.manual_spk_loader.status, manual_spk::Status::Failed(_)));
    assert_eq!(shared.lock().unwrap().kernel_generation(), 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn manual_spk_rejects_stale_completion_after_another_load() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let ctx = egui::Context::default();
    app.manual_spk_path = manual_spk_fixture("stale").to_string_lossy().into_owned();
    app.manual_spk_sha256 = "2989b5bc64ad91b37a7fe6759c0690b316d06d927ffb17717cd3560d2360385b".into();
    app.start_manual_spk(&ctx);
    let pck = std::env::temp_dir().join(format!("stkcraft-spk-stale-{}.tpc", std::process::id()));
    std::fs::write(&pck, "KPL/PCK\n\\begindata\nBODY499_GM = 4000\n").unwrap();
    shared.lock().unwrap().execute("kernel.load", &serde_json::json!({"path":pck,"expectedKind":"non-spk"})).unwrap();
    finish_manual_spk_test(&mut app, &ctx);
    assert!(matches!(app.manual_spk_loader.status, manual_spk::Status::Stale));
    assert_eq!(shared.lock().unwrap().kernel_generation(), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn manual_spk_installs_after_managed_and_uses_captured_inputs() {
    const HASH: &str = "2989b5bc64ad91b37a7fe6759c0690b316d06d927ffb17717cd3560d2360385b";
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let managed = manual_spk_fixture("managed");
    let prepared = Engine::prepare_verified_spk(&managed, HASH).unwrap();
    shared.lock().unwrap().install_verified_spk(prepared).unwrap();
    let previous_snapshot = shared.lock().unwrap().prepare_gm_validation().unwrap().validate();
    let mut app = StkApp::new(Arc::clone(&shared));
    let ctx = egui::Context::default();
    let selected = manual_spk_fixture("selected");
    app.manual_spk_path = selected.to_string_lossy().into_owned();
    app.manual_spk_sha256 = HASH.into();
    app.start_manual_spk(&ctx);
    app.manual_spk_path = "changed-after-submit".into();
    app.manual_spk_sha256 = "0".repeat(64);
    app.start_manual_spk(&ctx);
    assert!(app.manual_spk_loader.is_pending());
    finish_manual_spk_test(&mut app, &ctx);
    match &app.manual_spk_loader.status {
        manual_spk::Status::Loaded { path, sha256 } => {
            assert!(path.contains("selected") && !path.contains("changed-after-submit"));
            assert_eq!(sha256, HASH);
        }
        other => panic!("unexpected manual SPK status: {other:?}"),
    }
    let list = shared.lock().unwrap().execute("kernel.list", &serde_json::Value::Null).unwrap();
    assert_eq!(list["kernels"][0]["loadOrigin"], "managed-catalog");
    assert_eq!(list["kernels"][1]["loadOrigin"], "user-supplied");
    assert!(list["kernels"][1]["path"].as_str().unwrap().contains("selected"));
    assert!(shared.lock().unwrap().mission_snapshot_from_validation(&previous_snapshot).is_err());
    app.refresh_kernels_if_changed();
    assert!(app.kernel_list_text.contains("selected"));
}

#[test]
fn manual_spk_messages_exist_in_all_external_language_catalogs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/i18n");
    let keys = [
        "Manual SPK file",
        "Expected SPK SHA-256",
        "SHA-256 confirms content identity, not the source's authority",
        "Verify and load SPK",
        "Verifying user-provided SPK in background",
        "User-provided SPK loaded; SHA-256 confirms content, not source",
        "Loaded kernels changed during verification; retry SPK loading",
        "SPK load failed",
        "Manual SPK loading is unavailable on web",
        "Use the manual SPK fields and expected SHA-256",
        "Verified SPK path",
        "The path may later point to changed content",
        "Kernel path",
        "Kernel load origin",
        "Managed catalog",
        "Coordinate convention",
        "Velocity time scale",
        "No contributing kernels",
        "Kernel source metadata unavailable",
        "Unverified",
        "SPK mission object export unavailable until coordinate-scale-aware states are implemented",
        "Body hidden: analytic coordinates cannot be combined with the kernel parent coordinate scale",
        "Bodies hidden: analytic coordinates cannot be combined with kernel parent coordinate scales",
        "Additional hidden bodies",
        "Body hidden: a loaded kernel describes this body but has no state at this epoch",
        "Bodies hidden: loaded kernels describe these bodies but have no state at this epoch",
        "Analytic ephemeris, accuracy unverified",
        "Additional analytic bodies",
        "EOP: zero default (UT1-UTC = 0, no polar motion; accuracy unverified); set with eop.set",
    ];
    for language in ["en", "zh", "ko", "ja", "de", "es", "fr", "ru"] {
        let text = std::fs::read_to_string(root.join(format!("{language}.tsv"))).unwrap();
        for key in keys {
            let values: Vec<_> = text
                .lines()
                .filter_map(|line| {
                    let mut cols = line.split('\t');
                    let _context = cols.next()?;
                    let source = cols.next()?;
                    let translated = cols.next()?;
                    (source == key).then_some(translated)
                })
                .collect();
            assert_eq!(values.len(), 1, "{language}: missing or duplicate {key}");
            assert!(!values[0].trim().is_empty(), "{language}: empty {key}");
        }
    }
}

#[test]
fn dynamical_convention_messages_exist_in_all_external_language_catalogs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/i18n");
    let keys = [
        "Dynamical convention",
        "Choose a dynamical convention",
        "TT time and TT-scaled geocentric coordinates/GM (Earth only)",
        "TDB time and TDB-scaled barycentric coordinates/GM",
        "User-declared convention; source authority is not verified",
        "Full GCRS/BCRS relativistic conversion is not implemented",
        "TDB element states and trajectories are currently unavailable",
        "TT dynamical convention requires an Earth host",
    ];
    for language in ["en", "zh", "ko", "ja", "de", "es", "fr", "ru"] {
        let text = std::fs::read_to_string(root.join(format!("{language}.tsv"))).unwrap();
        for key in keys {
            let values: Vec<_> = text
                .lines()
                .filter_map(|line| {
                    let mut columns = line.split('\t');
                    let _context = columns.next()?;
                    let source = columns.next()?;
                    let translated = columns.next()?;
                    (source == key).then_some(translated)
                })
                .collect();
            assert_eq!(values.len(), 1, "{language}: missing or duplicate {key}");
            assert!(!values[0].trim().is_empty(), "{language}: empty {key}");
        }
    }
}

#[test]
fn kernel_panel_tracks_managed_kernel_installation() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let context = egui::Context::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert_eq!(app.kernel_list_text, app.language.t("No kernels loaded"));
    let mut bytes = vec![0_u8; 9 * 1024];
    bytes[..8].copy_from_slice(b"DAF/SPK ");
    for (offset, value) in [(8, 2_i32), (12, 6), (76, 2), (1064, 42), (1068, 0), (1072, 1), (1076, 9), (1080, 1025), (1084, 1040)] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, value) in [(1040, 1.0_f64), (1048, -60.0), (1056, 60.0)] {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    for (index, value) in [7000.0_f64, 0.0, 0.0, 0.0, 7.5, 0.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0, -60.0, 60.0, 1.0, 2.0].into_iter().enumerate() {
        let offset = 8192 + index * 8;
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    let path = std::env::temp_dir().join(format!("stkcraft-managed-panel-{}.bsp", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let prepared = Engine::prepare_verified_spk(&path, "2989b5bc64ad91b37a7fe6759c0690b316d06d927ffb17717cd3560d2360385b").unwrap();
    shared.lock().unwrap().install_verified_spk(prepared).unwrap();
    let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert!(app.kernel_list_text.contains("stkcraft-managed-panel-"), "{}", app.kernel_list_text);
    assert!(app.kernel_status.contains('1'), "{}", app.kernel_status);
}

#[test]
fn language_table_switches_between_english_and_chinese() {
    assert_eq!(Language::En.t("Play"), "Play");
    assert_eq!(Language::ZhHans.t("Play"), "播放");
    assert_eq!(Language::En.t("About"), "About");
    assert_eq!(Language::ZhHans.t("About"), "关于");
    assert_eq!(Language::ZhHans.t("Clock"), "时钟");
    assert_eq!(
        Language::ZhHans.t("Left drag to orbit · middle drag to pan · right drag or wheel to zoom · Home to reset"),
        "左键旋转 · 中键平移 · 右键上下拖动或滚轮缩放 · Home 重置"
    );
    assert_eq!(Language::ZhHans.t("Satellites"), "卫星");
    assert_eq!(Language::En.t("unknown_key"), "unknown_key");
    assert_ne!(Language::En.as_str(), Language::ZhHans.as_str());
}

#[test]
fn command_palette_filters_and_executes() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.palette_query = "sample".to_string();
    let commands = app.filtered_commands();
    assert!(commands.iter().any(|(id, label, _)| id == "scenario.sample" && label == "Load Sample"));
    app.run_command("scenario.sample");
    assert!(app.status.contains("Load Sample"), "{}", app.status);
    assert!(shared.lock().unwrap().scenario.is_some());
    app.palette_query = "definitely-no-such-command".to_string();
    assert!(app.filtered_commands().is_empty());
    app.run_command("not.a.command");
    assert!(app.status.contains("failed"), "{}", app.status);
}

#[test]
fn about_lines_include_version_build_and_command_count() {
    let engine = engine_with_objects();
    let app = StkApp::new(Arc::new(Mutex::new(engine)));
    let lines = app.about_lines();
    assert!(lines.first().is_some_and(|line| line.starts_with("STKCraft ")));
    assert!(lines.iter().any(|line| line.starts_with("Commit:")));
    assert!(lines.iter().any(|line| line.starts_with("Build date:")));
    assert!(lines.iter().any(|line| line.starts_with("Commands:")));
}

#[test]
fn ai_panel_requires_consent_and_can_use_mock_provider() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.refresh_ai_status();
    assert!(app.ai_status.contains("enabled=false"), "{}", app.ai_status);
    app.ai_question = "What is in the standards library?".to_string();
    app.ai_consent = false;
    app.ask_ai();
    assert!(app.ai_status.contains("consent"), "{}", app.ai_status);
    app.ai_consent = true;
    app.ask_ai();
    assert!(app.ai_status.contains("failed"), "{}", app.ai_status);
    app.enable_ai();
    assert!(!app.ai_consent);
    app.ai_consent = true;
    app.ask_ai();
    assert!(app.ai_status.contains("AI:") && app.ai_status.contains("citations"), "{}", app.ai_status);
    assert!(!app.ai_answer.is_empty());
}

#[test]
fn standards_panel_mounts_searches_and_gets_documents() {
    let stamp = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("stkcraft-ui-standards-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "orbit determination and access analysis notes").unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "# Orbit
Orbit determination reference text",
    )
    .unwrap();

    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.search_standards();
    assert!(app.standards_status.contains("failed"), "{}", app.standards_status);
    app.standards_path = dir.to_string_lossy().to_string();
    app.mount_standards();
    assert!(app.standards_status.contains("Standards"), "{}", app.standards_status);
    app.enable_ai();
    app.ai_question = "orbit".into();
    app.ai_consent = true;
    app.ask_ai();
    assert!(!app.ai_consent);
    assert!(app.ai_citations.contains("notes.txt") && app.ai_citations.contains("sha256"));
    app.standards_query = "orbit".to_string();
    app.search_standards();
    assert!(!app.standards_hits.is_empty(), "{}", app.standards_status);
    app.get_standard();
    assert!(app.standards_result.contains("Citation:"), "{}", app.standards_result);
    assert!(app.standards_result.contains("Excerpt:"), "{}", app.standards_result);
    let mut observer = StkApp::new(Arc::clone(&shared));
    observer.sync_standards();
    assert!(observer.standards_status.ends_with(": 2"));
    app.ai_consent = true;
    shared.lock().unwrap().execute("standards.mount", &serde_json::json!({"path":dir})).unwrap();
    app.sync_standards();
    assert!(app.standards_hits.is_empty() && app.standards_result.is_empty() && app.standards_selected.is_none());
    assert!(!app.ai_consent && app.ai_answer.is_empty() && app.ai_citations.is_empty());
    app.ai_consent = true;
    shared.lock().unwrap().execute("standards.mount", &serde_json::json!({"path":dir})).unwrap();
    app.ask_ai();
    assert!(!app.ai_consent && app.ai_answer.is_empty());
    app.standards_path = dir.join("missing").to_string_lossy().to_string();
    app.mount_standards();
    assert!(app.standards_status.contains("failed"), "{}", app.standards_status);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn knowledge_panel_status_search_and_skill_detail() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.refresh_knowledge();
    assert!(app.knowledge_status.contains("Knowledge:"), "{}", app.knowledge_status);
    assert!(app.knowledge_status.contains("Commands"), "{}", app.knowledge_status);
    app.knowledge_query = "satellite".to_string();
    app.search_knowledge();
    assert!(app.knowledge_status.contains("hit"), "{}", app.knowledge_status);
    assert!(!app.knowledge_hits.is_empty(), "{}", app.knowledge_status);
    assert!(!app.knowledge_detail.is_empty(), "expected auto-loaded skill detail");
    assert!(app.knowledge_detail.contains("Commands:"), "{}", app.knowledge_detail);
    assert!(app.knowledge_detail.contains("Properties:"), "{}", app.knowledge_detail);
    assert!(app.knowledge_detail.contains("Constraints:"), "{}", app.knowledge_detail);
    assert!(app.knowledge_detail.contains("Formulas:"), "{}", app.knowledge_detail);
    app.load_knowledge_skill("NOPE");
    assert!(app.knowledge_status.contains("failed"), "{}", app.knowledge_status);
}

#[test]
fn welcome_state_loads_sample_and_requests_new() {
    let shared = Arc::new(Mutex::new(Engine::new()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(input.clone(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert!(shared.lock().unwrap().scenario.is_none());
    app.pending_file = Some(PendingFile::Sample);
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert!(shared.lock().unwrap().scenario.is_some());
    assert_eq!(app.selected.as_deref(), Some("ISS (ZARYA)"));
}

#[test]
fn constellation_dialog_and_members_use_scene_identity_without_a_body() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.create_dialog = Some(CreateDialog { name: "Network".into(), ..CreateDialog::new(CreateKind::Constellation) });
    app.apply_create_dialog();
    assert!(app.windows.inspector);
    assert_eq!(app.selected.as_deref(), Some("Network"));
    let (revision, id) = {
        let e = shared.lock().unwrap();
        let scene = e.require_scenario().unwrap();
        let rows = object_tree(scene);
        let row = rows.iter().find(|r| r.name == "Network").unwrap();
        assert_eq!(row.kind, ObjectKind::Constellation);
        assert!(row.body.is_none());
        (e.scene_revision().unwrap(), scene.object("ISS (ZARYA)").unwrap().id())
    };
    app.apply_edit((revision.clone(), PendingEdit::Constellation { name: "Network".into(), member_ids: vec![id] }));
    app.apply_edit((revision, PendingEdit::Constellation { name: "Network".into(), member_ids: vec![] }));
    let info = shared.lock().unwrap().execute("object.info", &json!({"name":"Network"})).unwrap();
    assert_eq!(info["memberIds"], json!([id]));
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.draw_tree(ui);
            app.draw_properties(ui);
        });
    });
    assert!(!output.shapes.is_empty());
    output.textures_delta.clear();
    assert_eq!(app.selected.as_deref(), Some("Network"));
}

#[test]
fn create_mars_satellite_facility_and_group_tree_by_body() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.create_dialog = Some(CreateDialog {
        kind: CreateKind::Satellite,
        name: "MARS-ORBITER".to_string(),
        body: BodyId::Mars,
        use_tle: false,
        elements: ElementDraft {
            dynamical_convention: Some(DynamicalConvention::BarycentricTdbScaled),
            epoch_tai: "0".into(),
            sma_km: "5000".into(),
            ecc: "0.01".into(),
            inc_deg: "25".into(),
            raan_deg: "40".into(),
            argp_deg: "10".into(),
            ta_deg: "5".into(),
        },
        ..CreateDialog::new(CreateKind::Satellite)
    });
    app.apply_create_dialog();
    {
        let engine = shared.lock().unwrap();
        let satellite = engine.scenario.as_ref().unwrap().satellites.iter().find(|satellite| satellite.name == "MARS-ORBITER").unwrap();
        assert_eq!(satellite.body, BodyId::Mars);
        assert!(satellite.orbit_source.elements().is_some());
    }
    app.create_dialog = Some(CreateDialog {
        kind: CreateKind::Facility,
        name: "MARS-BASE".to_string(),
        body: BodyId::Mars,
        lat: 4.5,
        lon: 137.0,
        height: 0.0,
        ..CreateDialog::new(CreateKind::Facility)
    });
    app.apply_create_dialog();
    let engine = shared.lock().unwrap();
    let scenario = engine.scenario.as_ref().unwrap();
    let facility = scenario.facilities.iter().find(|facility| facility.name == "MARS-BASE").unwrap();
    assert_eq!(facility.body, BodyId::Mars);
    let rows = object_tree(scenario);
    let mars_satellite = rows.iter().find(|row| row.name == "MARS-ORBITER").unwrap();
    assert_eq!(mars_satellite.body, Some(BodyId::Mars));
    assert_eq!(mars_satellite.depth, 0);
    let mars_facility = rows.iter().find(|row| row.name == "MARS-BASE").unwrap();
    assert_eq!(mars_facility.body, Some(BodyId::Mars));
}

#[test]
fn satellite_edit_switches_body_and_requires_tle_for_earth() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.create_dialog = Some(CreateDialog {
        kind: CreateKind::Satellite,
        name: "MARS-ORBITER".to_string(),
        body: BodyId::Mars,
        use_tle: false,
        elements: ElementDraft {
            dynamical_convention: Some(DynamicalConvention::BarycentricTdbScaled),
            epoch_tai: "0".into(),
            sma_km: "5000".into(),
            ecc: "0.01".into(),
            inc_deg: "25".into(),
            raan_deg: "40".into(),
            argp_deg: "10".into(),
            ta_deg: "5".into(),
        },
        ..CreateDialog::new(CreateKind::Satellite)
    });
    app.apply_create_dialog();
    app.selected = Some("MARS-ORBITER".to_string());
    app.open_satellite_edit();
    assert_eq!(app.satellite_edit.as_ref().unwrap().body, BodyId::Mars);
    app.satellite_edit.as_mut().unwrap().elements.inc_deg = "30".into();
    app.save_satellite_edit();
    {
        let engine = shared.lock().unwrap();
        let satellite = engine.scenario.as_ref().unwrap().satellites.iter().find(|satellite| satellite.name == "MARS-ORBITER").unwrap();
        assert_eq!(satellite.body, BodyId::Mars);
        assert!((satellite.orbit_source.elements().unwrap().inclination_deg - 30.0).abs() < 1e-9);
    }
    app.open_satellite_edit();
    let draft = app.satellite_edit.as_mut().unwrap();
    draft.body = BodyId::Earth;
    draft.use_tle = true;
    draft.tle1 = "not a tle".to_string();
    draft.tle2 = "not a tle".to_string();
    app.save_satellite_edit();
    assert!(app.satellite_edit.as_ref().is_some_and(|draft| !draft.error.is_empty()));
}

#[test]
fn element_draft_requires_each_field_and_preserves_explicit_zeros() {
    let complete = ElementDraft {
        dynamical_convention: Some(DynamicalConvention::BarycentricTdbScaled),
        epoch_tai: "0".into(),
        sma_km: "5000".into(),
        ecc: "0".into(),
        inc_deg: "0".into(),
        raan_deg: "0".into(),
        argp_deg: "0".into(),
        ta_deg: "0".into(),
    };
    assert!(complete.parse(Language::En).is_ok());
    for missing in 0..7 {
        let mut draft = complete.clone();
        match missing {
            0 => draft.epoch_tai.clear(),
            1 => draft.sma_km.clear(),
            2 => draft.ecc.clear(),
            3 => draft.inc_deg.clear(),
            4 => draft.raan_deg.clear(),
            5 => draft.argp_deg.clear(),
            _ => draft.ta_deg.clear(),
        }
        assert!(draft.parse(Language::En).is_err(), "field {missing} must be entered");
    }
}

#[test]
fn explicit_dynamical_convention_is_required_for_elements_and_gm_binding() {
    let mut draft = ElementDraft {
        epoch_tai: "0".into(),
        sma_km: "7000".into(),
        ecc: "0".into(),
        inc_deg: "0".into(),
        raan_deg: "0".into(),
        argp_deg: "0".into(),
        ta_deg: "0".into(),
        ..ElementDraft::default()
    };
    assert!(draft.parse(Language::En).unwrap_err().contains("dynamical convention"));
    draft.dynamical_convention = Some(DynamicalConvention::GeocentricTtScaled);
    assert!(draft.parse_for_body(Language::En, BodyId::Mars).is_err());
    let elements = draft.parse_for_body(Language::En, BodyId::Earth).unwrap();
    assert_eq!(ElementDraft::from_elements(Some(elements)).dynamical_convention, draft.dynamical_convention);
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    let before = shared.lock().unwrap().scenario.as_ref().unwrap().gm_bindings.clone();
    app.bind_kernel_gm();
    assert!(app.kernel_status.contains("dynamical convention"));
    assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().gm_bindings, before);
    app.kernel_gm_body = 499;
    app.kernel_gm_convention = Some(DynamicalConvention::GeocentricTtScaled);
    app.bind_kernel_gm();
    assert!(app.kernel_status.contains("Earth host"));
    assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().gm_bindings, before);
}

#[test]
fn gm_binding_sends_the_users_explicit_convention() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let path = std::env::temp_dir().join(format!("stkcraft-ui-explicit-gm-{}.tpc", std::process::id()));
    let bytes = b"KPL/PCK\n\\begindata\nBODY499_GM = 4000\n";
    std::fs::write(&path, bytes).unwrap();
    app.kernel_path = path.to_string_lossy().into_owned();
    app.kernel_gm_body = 499;
    app.kernel_gm_sha256 = "4094f625fbb0b86fc43cd8f8436666dcbc435d11ede14c7923552c7ee1cd17ac".into();
    app.kernel_gm_convention = Some(DynamicalConvention::BarycentricTdbScaled);
    app.bind_kernel_gm();
    let engine = shared.lock().unwrap();
    let binding = engine.scenario.as_ref().unwrap().gm_bindings.iter().find(|binding| binding.naif_id == 499).unwrap();
    assert_eq!(binding.dynamical_convention, DynamicalConvention::BarycentricTdbScaled);
}

#[test]
fn create_elements_requires_all_six_inputs() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let before = shared.lock().unwrap().scenario.as_ref().unwrap().to_json_bytes().unwrap();
    app.create_dialog = Some(CreateDialog {
        kind: CreateKind::Satellite,
        name: "MISSING-ELEMENTS".into(),
        body: BodyId::Mars,
        use_tle: false,
        elements: ElementDraft { epoch_tai: "0".into(), sma_km: "5000".into(), ..ElementDraft::default() },
        ..CreateDialog::new(CreateKind::Satellite)
    });
    app.apply_create_dialog();
    assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().to_json_bytes().unwrap(), before);
}

#[test]
fn changing_tle_to_elements_requires_all_six_inputs() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let name = shared.lock().unwrap().scenario.as_ref().unwrap().satellites[0].name.clone();
    let before = shared.lock().unwrap().scenario.as_ref().unwrap().to_json_bytes().unwrap();
    app.selected = Some(name);
    app.open_satellite_edit();
    let draft = app.satellite_edit.as_mut().unwrap();
    draft.use_tle = false;
    draft.use_spk = false;
    draft.elements.epoch_tai = "0".into();
    draft.elements.sma_km = "5000".into();
    app.save_satellite_edit();
    assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().to_json_bytes().unwrap(), before);
}

#[test]
fn earth_spk_creation_and_edit_keep_the_explicit_source() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.create_dialog = Some(CreateDialog {
        kind: CreateKind::Satellite,
        name: "SPK-EARTH".to_string(),
        body: BodyId::Earth,
        use_tle: false,
        use_spk: true,
        spk_target: "-12345".to_string(),
        ..CreateDialog::new(CreateKind::Satellite)
    });
    app.apply_create_dialog();
    app.selected = Some("SPK-EARTH".to_string());
    app.open_satellite_edit();
    let draft = app.satellite_edit.as_mut().unwrap();
    assert!(draft.use_spk && !draft.use_tle);
    draft.spk_target = "-12346".to_string();
    app.save_satellite_edit();
    assert!(app.satellite_edit.is_none());
    let engine = shared.lock().unwrap();
    let satellite = engine.scenario.as_ref().unwrap().satellite("SPK-EARTH").unwrap();
    assert_eq!(satellite.orbit_source.spk_target(), Some(-12346));
    assert!(satellite.orbit_summary().is_none());
}

#[test]
fn camera_body_switch_preserves_explicit_display_frame() {
    assert!(DisplayFrame::ALL.contains(&DisplayFrame::BodyFixed));
    assert_eq!(parse_display_frame("bodyfixed"), Some(DisplayFrame::BodyFixed));
    assert_eq!(parse_display_frame("body-fixed"), Some(DisplayFrame::BodyFixed));
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.display_frame = DisplayFrame::Itrf;
    app.select_body(CentralBody::Mars);
    assert_eq!(app.display_frame, DisplayFrame::Itrf);
    assert_eq!(app.central_body, CentralBody::Mars);
    app.select_body(CentralBody::Moon);
    assert_eq!(app.display_frame, DisplayFrame::Itrf);
    app.display_frame = DisplayFrame::BodyFixed;
    app.apply_engine_display();
    assert_eq!(app.display_frame, DisplayFrame::BodyFixed);
    assert!(app.status.contains("frame"), "{}", app.status);
    assert_eq!(frame_label(Language::ZhHans, DisplayFrame::BodyFixed), "天体固连");
    assert_eq!(frame_label(Language::De, DisplayFrame::BodyFixed), "Körperfest");
}

#[test]
fn create_dialog_and_file_menu_use_human_localized_labels() {
    let min_width = CREATE_DIALOG_MIN_WIDTH;
    assert!(min_width >= 640.0);
    assert_eq!(Language::En.t("New"), "New");
    assert_eq!(Language::En.t("Open…"), "Open…");
    assert_eq!(Language::En.t("Save"), "Save");
    assert_eq!(Language::En.t("Save As"), "Save As");
    assert_eq!(Language::En.t("Load sample"), "Load sample");
    assert_eq!(Language::ZhHans.t("Save As"), "另存为");
    assert_eq!(Language::De.t("Save As"), "Speichern unter");
    assert_eq!(Language::Es.t("Save As"), "Guardar como");
    assert_eq!(Language::Fr.t("Save As"), "Enregistrer sous");
    assert_eq!(Language::Ja.t("Save As"), "名前を付けて保存");
    assert_eq!(Language::Ko.t("Save As"), "다른 이름으로 저장");
    assert_eq!(Language::Ru.t("Save As"), "Сохранить как");
    let dialog = CreateDialog::new(CreateKind::Satellite);
    assert!(dialog.tle1.is_empty(), "a new satellite must not acquire invented orbital data");
    assert!(dialog.tle2.is_empty(), "a new satellite must not acquire invented orbital data");
}

#[test]
fn new_earth_satellite_requires_an_explicit_tle() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.create_dialog = Some(CreateDialog { name: "NO-DATA".into(), ..CreateDialog::new(CreateKind::Satellite) });
    app.apply_create_dialog();
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NO-DATA").is_none());
}

#[test]
fn object_create_rename_delete_actions_update_engine() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.create_dialog = Some(CreateDialog {
        kind: CreateKind::Facility,
        name: "NEWFAC".to_string(),
        lat: 1.0,
        lon: 2.0,
        height: 0.1,
        tle1: String::new(),
        tle2: String::new(),
        parent: String::new(),
        half: 30.0,
        az: 0.0,
        el: 0.0,
        ..CreateDialog::new(CreateKind::Facility)
    });
    app.apply_create_dialog();
    assert!(app.dirty, "{}", app.status);
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC").is_some());
    app.apply_object_action(ObjectAction::Rename("NEWFAC".to_string()));
    app.rename_new_name = "NEWFAC2".to_string();
    app.apply_rename();
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC2").is_some());
    app.apply_object_action(ObjectAction::Delete("NEWFAC2".to_string()));
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC2").is_some());
    assert_eq!(app.confirm_delete.as_ref().map(|v| v.0.as_str()), Some("NEWFAC2"));
    app.confirm_delete_object();
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC2").is_none());
}

#[test]
fn delete_confirm_modal_is_centered_sized_and_keeps_object() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.apply_object_action(ObjectAction::Delete("ISS (ZARYA)".to_string()));
    let ctx = egui::Context::default();
    let screen = egui::vec2(900.0, 650.0);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), ..Default::default() };
    for _ in 0..3 {
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
    }
    let rect = app.delete_modal_rect.expect("modal rect");
    assert!((rect.center().x - screen.x * 0.5).abs() < 2.0, "{rect:?}");
    assert!((rect.center().y - screen.y * 0.5).abs() < 2.0, "{rect:?}");
    assert!(rect.width() >= DELETE_CONFIRM_WIDTH - 2.0, "{rect:?}");
    assert!(rect.min.x >= 0.0 && rect.max.x <= screen.x, "{rect:?}");
    assert!(rect.min.y >= 0.0 && rect.max.y <= screen.y, "{rect:?}");
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("ISS (ZARYA)").is_some());
}

#[test]
fn all_menus_use_human_localized_labels_and_render() {
    assert_eq!(ForceMenu::ALL.len(), 6);
    let keys = [
        "New",
        "Open…",
        "Save",
        "Save As",
        "Load sample",
        "Import STK .sc",
        "Export PNG",
        "Exit",
        "Undo",
        "Redo",
        "Rename",
        "Delete",
        "Command palette",
        "Solar System",
        "Inner Solar System",
        "3D Globe",
        "2D Map",
        "Inertial",
        "Earth-fixed",
        "Top-down",
        "Reset camera",
        "Frame selected",
        "Zoom +",
        "Zoom -",
        "Theme",
        "System",
        "Light",
        "Dark",
        "New satellite",
        "New facility",
        "New target",
        "New sensor",
        "Scenario properties",
        "Edit scenario",
        "Access",
        "Report",
        "Tools",
        "SPICE Kernels",
        "AI Assistant",
        "Standards Library",
        "Knowledge",
        "Units",
        "Time",
        "Keyboard shortcuts",
        "About",
    ];
    for key in keys {
        for language in Language::ALL {
            let label = language.t(key);
            assert!(!label.trim().is_empty(), "empty {key} for {}", language.code());
            assert!(!label.contains('_'), "internal id in {key}: {label}");
        }
    }
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
    for menu in ForceMenu::ALL {
        app.force_menu = Some(menu);
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        assert_eq!(app.force_menu, Some(menu));
    }
}

#[test]
fn right_panel_scroll_area_renders_access_before_and_after_scroll() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
    app.active_tab = RightTab::Access;
    app.windows.inspector = true;
    let (from, to) = {
        let engine = shared.lock().unwrap();
        let scenario = engine.scenario.as_ref().unwrap();
        (scenario.facilities[0].name.clone(), scenario.satellites[0].name.clone())
    };
    app.access_from = Some(from);
    app.access_to = Some(to);
    app.startup_analysis = Some(RightTab::Access);
    for _ in 0..2 {
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
    }
    finish_panel_analysis(&mut app);
    assert!(!app.access_run.as_ref().unwrap().overlay.windows.is_empty());
    app.right_scroll_offset = Some(700.0);
    for _ in 0..2 {
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
    }
    finish_panel_analysis(&mut app);
    assert!(!app.access_run.as_ref().unwrap().overlay.windows.is_empty());
}

#[test]
fn narrow_camera_toolbar_wraps_and_all_scene_commands_are_registered() {
    let commands = crate::menus::navigation_commands(Language::ZhHans);
    for (id, label, _) in stkcraft_render::workspace::CAMERA_TOOLS {
        assert_eq!(commands.iter().filter(|(k, title, _)| k == id && title == Language::ZhHans.t(label)).count(), 1);
    }
    let mut app = StkApp::new(Arc::new(Mutex::new(Engine::new())));
    app.view = View::Globe;
    app.run_command("ui.camera.closer");
    let distance = app.universe.camera.distance_km;
    app.view = View::Map;
    let zoom = app.camera.zoom;
    app.run_command("ui.camera.closer");
    assert!(app.camera.zoom > zoom);
    app.run_command("ui.camera.home");
    assert_eq!(app.universe.camera.distance_km, distance);
    for (width, wraps) in [(528., true), (1024., false)] {
        let ctx = egui::Context::default();
        let surface = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 900.));
        ctx.run_ui(egui::RawInput { screen_rect: Some(surface), ..Default::default() }, |ui| {
            let mut last = egui::Rect::NOTHING;
            theme::tool_row(ui, "workspace-tools", |ui| {
                for _ in 0..24 {
                    last = ui.allocate_exact_size(egui::vec2(26., 26.), egui::Sense::click()).0;
                }
            });
            assert!(surface.contains_rect(last), "{last:?}");
            assert_eq!(last.top() >= 26., wraps);
        })
        .textures_delta
        .clear();
    }
}

#[test]
fn auxiliary_windows_start_closed_and_are_independently_toggleable() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(shared);
    assert!(!app.windows.tree);
    assert!(!app.windows.inspector);
    assert!(!app.windows.timeline);
    app.run_command("ui.window.tree");
    app.run_command("ui.window.tools");
    app.run_command("ui.window.time");
    assert!(app.windows.tree && app.windows.inspector && app.windows.timeline);
    let ctx = egui::Context::default();
    let surface = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1072., 990.));
    for action in ["", "ui.window.focus", "ui.window.focus"] {
        if !action.is_empty() {
            app.run_command(action);
        }
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(surface), ..Default::default() }, |ui| app.show(ui));
            output.textures_delta.clear();
            assert_eq!(app.last_scene_rect, Some(surface));
        }
        assert!(app.windows.tree && app.windows.inspector && app.windows.timeline);
    }
    assert!(!app.windows.maximized);
    app.run_command("ui.window.tree");
    assert!(!app.windows.tree && app.windows.inspector && app.windows.timeline);
}

#[test]
fn audit_states_render_and_expose_key_controls() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
    app.select_first_satellite();
    app.open_satellite_edit();
    let draft = app.satellite_edit.as_ref().expect("edit satellite dialog");
    assert_eq!(draft.body, BodyId::Earth);
    assert!(draft.tle1.chars().count() > 60);
    let mut output = ctx.run_ui(input.clone(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();

    app.satellite_edit = None;
    app.active_tab = RightTab::Access;
    app.windows.inspector = true;
    let (from, to) = {
        let engine = shared.lock().unwrap();
        let scenario = engine.scenario.as_ref().unwrap();
        (scenario.facilities[0].name.clone(), scenario.satellites[0].name.clone())
    };
    app.access_from = Some(from);
    app.access_to = Some(to);
    app.startup_analysis = Some(RightTab::Access);
    for _ in 0..2 {
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
    }
    finish_panel_analysis(&mut app);
    assert!(!app.access_run.as_ref().unwrap().overlay.windows.is_empty(), "{}", app.access_status);
    assert!(app.access_status.contains(":"), "{}", app.access_status);

    app.active_tab = RightTab::Report;
    app.report_kind = "orbit".to_string();
    app.report_target = "ISS (ZARYA)".to_string();
    app.report_format = "txt".to_string();
    app.generate_report();
    finish_panel_analysis(&mut app);
    assert!(!app.report_content.is_empty(), "{}", app.report_status);
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
}

#[test]
fn empty_scenario_guidance_buttons_open_create_dialogs() {
    let shared = Arc::new(Mutex::new(Engine::new()));
    {
        let mut engine = shared.lock().unwrap();
        engine.execute("scenario.new", &serde_json::json!({"name": "Empty Scenario"})).unwrap();
        let names = engine.scenario.as_ref().unwrap().object_names();
        for name in names {
            engine.execute("object.delete", &serde_json::json!({"name": name})).unwrap();
        }
        assert!(scenario_has_no_objects(engine.scenario.as_ref().unwrap()));
    }
    let mut app = StkApp::new(Arc::clone(&shared));
    app.view = View::Globe;
    for (kind, expected) in [
        (CreateKind::Satellite, CreateKind::Satellite),
        (CreateKind::Facility, CreateKind::Facility),
        (CreateKind::Target, CreateKind::Target),
        (CreateKind::Sensor, CreateKind::Sensor),
    ] {
        app.begin_create(kind);
        assert_eq!(app.create_dialog.as_ref().map(|dialog| dialog.kind), Some(expected));
        app.create_dialog = None;
    }
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 650.0))), ..Default::default() };
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    app.create_dialog = Some(CreateDialog {
        kind: CreateKind::Facility,
        name: "FIRST-FAC".to_string(),
        lat: 10.0,
        lon: 20.0,
        height: 0.0,
        ..CreateDialog::new(CreateKind::Facility)
    });
    app.apply_create_dialog();
    assert!(!scenario_has_no_objects(shared.lock().unwrap().scenario.as_ref().unwrap()));
}

#[test]
fn tools_subtabs_switch_and_preserve_panel_state() {
    assert_eq!(ToolsTab::ALL.len(), 5);
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.stk_import_path = "C:/imports/demo".to_string();
    app.kernel_path = "C:/kernels/naif".to_string();
    app.ai_question = "What is SPICE?".to_string();
    app.standards_query = "access".to_string();
    app.knowledge_query = "satellite".to_string();
    app.active_tab = RightTab::Tools;
    app.windows.inspector = true;
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
    for tab in ToolsTab::ALL {
        app.tools_tab = tab;
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        assert_eq!(app.tools_tab, tab);
    }
    assert_eq!(app.stk_import_path, "C:/imports/demo");
    assert_eq!(app.kernel_path, "C:/kernels/naif");
    assert_eq!(app.ai_question, "What is SPICE?");
    assert_eq!(app.standards_query, "access");
    assert_eq!(app.knowledge_query, "satellite");
}

#[test]
fn workflow_create_edit_delete_cancel_save_open_and_recent() {
    let stamp = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("stkcraft-workflow-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path1 = dir.join("workflow.stkcraft");
    let path2 = dir.join("save-as.stkcraft");
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    let tle = shared.lock().unwrap().scenario.as_ref().unwrap().satellites[0].orbit_source.tle().unwrap().clone();
    app.create_dialog = Some(CreateDialog {
        kind: CreateKind::Satellite,
        name: "FLOW-SAT".to_string(),
        tle1: tle.line1,
        tle2: tle.line2,
        ..CreateDialog::new(CreateKind::Satellite)
    });
    app.apply_create_dialog();
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some());
    app.selected = Some("FLOW-SAT".to_string());
    app.open_satellite_edit();
    app.satellite_edit.as_mut().unwrap().propagator = Propagator::J2;
    app.save_satellite_edit();
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().satellite("FLOW-SAT").is_ok());
    app.apply_object_action(ObjectAction::Delete("FLOW-SAT".to_string()));
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some());
    app.cancel_delete_object();
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some());
    app.save_to_path(&path1);
    assert!(path1.is_file(), "{}", app.status);
    assert_eq!(app.recent_projects.first().map(String::as_str), Some(path1.to_string_lossy().as_ref()));
    app.save_to_path(&path2);
    assert!(path2.is_file(), "{}", app.status);
    let shared2 = Arc::new(Mutex::new(Engine::new()));
    let mut reopened = StkApp::new(Arc::clone(&shared2));
    reopened.open_path(&path1);
    assert!(shared2.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some(), "{}", reopened.status);
    assert_eq!(shared2.lock().unwrap().scenario.as_ref().unwrap().satellite("FLOW-SAT").unwrap().orbit_source.tle_model().unwrap().0, Propagator::J2);
    assert!(reopened.recent_projects.iter().any(|entry| entry == &path1.to_string_lossy().to_string()));
    reopened.open_path(&path2);
    assert!(shared2.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some());
    reopened.selected = Some("FLOW-SAT".to_string());
    reopened.apply_object_action(ObjectAction::Delete("FLOW-SAT".to_string()));
    reopened.confirm_delete_object();
    assert!(shared2.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_none());
    reopened.save_to_path(&path2);
    let shared3 = Arc::new(Mutex::new(Engine::new()));
    let mut reopened2 = StkApp::new(Arc::clone(&shared3));
    reopened2.open_path(&path2);
    assert!(shared3.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_none());
    assert!(reopened2.recent_projects.iter().any(|entry| entry == &path2.to_string_lossy().to_string()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn native_open_failure_preserves_editor_and_omits_private_paths() {
    let shared = Arc::new(Mutex::new(Engine::new()));
    shared.lock().unwrap().execute("scenario.sample", &serde_json::Value::Null).unwrap();
    let mut app = StkApp::new(Arc::clone(&shared));
    app.save_path = "current.stkcraft".into();
    app.dirty = true;
    let recent = app.recent_projects.clone();
    let revision = shared.lock().unwrap().scene_revision();
    let missing = std::env::temp_dir().join(format!("private-stkcraft-missing-{}.stkcraft", std::process::id()));
    assert!(!missing.exists());
    app.open_path(&missing);
    assert_eq!(shared.lock().unwrap().scene_revision(), revision);
    assert!(app.dirty);
    assert_eq!(app.save_path, "current.stkcraft");
    assert_eq!(app.recent_projects, recent);
    assert!(app.status.contains("cannot load project") && !app.status.contains("private-stkcraft"));
}

#[test]
fn dirty_file_action_opens_discard_confirmation() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.dirty = true;
    app.pending_file = Some(PendingFile::New);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert!(app.confirm_discard.is_some());
}

#[test]
fn scene_image_textures_are_limited_to_256px() {
    let large = SceneImage {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
        image_width: 512,
        image_height: 320,
        rgba: vec![200; 512 * 320 * 4],
        background: false,
    };
    let color = scene_image_texture(&large);
    assert!(color.size[0] <= 256 && color.size[1] <= 256, "texture must be limited to 256px");
    let key_a = scene_image_key(&large);
    let mut other = large.clone();
    other.background = true;
    assert_ne!(key_a, scene_image_key(&other));
    assert!(scene_image_texture(&SceneImage { image_width: 0, image_height: 0, rgba: Vec::new(), ..large }).size[0] == 0);
}

#[test]
fn background_image_keys_are_stable_and_distinguish_panoramas() {
    let mut map = vec![0_u8; 1024 * 512 * 4];
    map[0] = 7;
    let first = SceneImage { x: 0.0, y: 0.0, width: 800.0, height: 400.0, image_width: 1024, image_height: 512, rgba: map.clone(), background: true };
    assert_eq!(scene_image_key(&first), scene_image_key(&first.clone()));
    let mut galaxy = first.clone();
    galaxy.rgba[0] = 9;
    assert_ne!(scene_image_key(&first), scene_image_key(&galaxy));
    let mut rotated = first.clone();
    rotated.rgba[4000] = 31;
    assert_ne!(scene_image_key(&first), scene_image_key(&rotated), "camera changes beyond the first row must refresh the sky");
}

#[test]
fn all_32_central_bodies_select_without_engine_body_set() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    for body in CentralBody::ALL {
        app.select_body(body);
        assert_eq!(app.central_body, body);
    }
    app.select_body(CentralBody::Jupiter);
    assert!(app.status.contains("Body: Jupiter"), "{}", app.status);
    let engine = shared.lock().unwrap();
    assert!(matches!(
        engine.scenario.as_ref().unwrap().central_body,
        stkcraft_scenario::CentralBody::Earth | stkcraft_scenario::CentralBody::Moon | stkcraft_scenario::CentralBody::Sun
    ));
    assert_ne!(engine.scenario.as_ref().unwrap().central_body.as_str(), "jupiter");
}

#[test]
fn scene_objects_match_engine_states_at_multiple_times() {
    let mut engine = engine_with_objects();
    for minutes in [0.0, 5.0] {
        engine.minutes = minutes;
        let options = universe_scene_options(&engine, None, None).unwrap();
        let scenario = engine.scenario.as_ref().unwrap();
        let world = WorldSnapshot::build_with_resolvers(
            scenario,
            minutes,
            &options,
            &|name, frame, t| engine.interactive_mission_state(name, frame, t),
            &|body, t| engine.mission_host_position(body, t),
        )
        .unwrap();
        for object in &world.objects {
            let state = engine.interactive_mission_state(&object.id, stkcraft_scenario::Frame::Icrf, minutes).unwrap();
            assert!((object.position - state.position).norm() < 1e-8, "{}", object.id);
        }
        assert!(!world.paths.is_empty());
    }
}

#[test]
fn galaxy_view_switches_and_renders_milky_way() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.view = View::Galaxy;
    let scenario = shared.lock().unwrap().scenario.clone().unwrap();
    let world = WorldSnapshot::build_with_resolvers(
        &scenario,
        0.0,
        &SceneOptions::new(),
        &|name, frame, t| scenario.object_state(name, frame, t),
        &|body, t| scenario.body_origin_icrf(body, t),
    )
    .unwrap();
    app.universe.camera.focus("milky-way", &world).unwrap();
    let frame = universe::prepare(&world, &app.universe.camera, 800, 600, None).unwrap();
    assert!(!frame.batches.is_empty());
    assert!(frame.notes.iter().any(|note| note.contains("schematic")));
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert_eq!(app.view, View::Galaxy);
}

#[test]
fn spice_refresh_falls_back_without_kernels() {
    let mut app = StkApp::new(Arc::new(Mutex::new(engine_with_objects())));
    app.refresh_spice_positions();
    assert!(app.spice_positions.is_empty());
    assert!(app.spice_status.contains("analytic"), "{}", app.spice_status);
}

#[test]
#[ignore = "requires external NAIF naif0012.tls and de440s.bsp"]
fn spice_refresh_uses_verified_de440s_during_playback() {
    let shared = Arc::new(Mutex::new(engine_with_objects()));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.refresh_spice_positions();
    assert!(app.spice_positions.is_empty());
    for name in ["naif0012.tls", "de440s.bsp"] {
        let (path, digest) = crate::naif_test_data::required(name);
        let params = serde_json::json!({"path":path, "sha256":digest});
        shared.lock().unwrap().execute("kernel.load", &params).unwrap();
    }
    app.refresh_spice_positions();
    assert!(!app.spice_positions.is_empty(), "{}", app.spice_status);
    assert_eq!(app.spice_positions, shared.lock().unwrap().scene_states().unwrap().body_positions);
    assert_eq!(app.spice_kernel_unavailable, shared.lock().unwrap().scene_states().unwrap().kernel_unavailable);
    assert!(app.spice_status.contains("SPICE"), "{}", app.spice_status);
    assert!(app.spice_positions.contains_key("moon"));
    assert!(app.spice_positions["moon"].norm() > 300_000.0);
    assert!(app.spice_positions.contains_key("earth"));
    app.playing = true;
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    assert_eq!(app.spice_positions, shared.lock().unwrap().scene_states().unwrap().body_positions);
    assert_eq!(app.spice_kernel_unavailable, shared.lock().unwrap().scene_states().unwrap().kernel_unavailable);
}

#[test]
fn solar_system_tree_nests_moons_under_their_parents() {
    let rows = solar_system_rows();
    let row = |name: &str| rows.iter().find(|(body, _, _)| body.as_str() == name).cloned();
    assert!(row("Moon").is_some_and(|(_, depth, parent)| depth == 1 && parent.as_deref() == Some("Earth")));
    assert!(row("Io").is_some_and(|(_, depth, parent)| depth == 1 && parent.as_deref() == Some("Jupiter")));
    assert!(row("Titan").is_some_and(|(_, depth, parent)| depth == 1 && parent.as_deref() == Some("Saturn")));
    assert!(row("Earth").is_some_and(|(_, depth, parent)| depth == 0 && parent.is_none()));
    assert!(row("Sun").is_some_and(|(_, depth, parent)| depth == 0 && parent.is_none()));
}

#[test]
fn scenario_edit_updates_engine_and_reports_validation_errors() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.open_scenario_edit();
    let draft = app.scenario_edit.as_mut().expect("scenario draft");
    draft.name = "Edited Scenario".to_string();
    draft.epoch = "2026-01-02T00:00:00.000Z".to_string();
    draft.use_duration = true;
    draft.duration_minutes = 120.0;
    draft.unit = LengthUnit::Mi;
    draft.time_format = TimeFormat::UtcG;
    app.save_scenario_edit();
    {
        let engine = shared.lock().unwrap();
        let scenario = engine.scenario.as_ref().unwrap();
        assert_eq!(scenario.name, "Edited Scenario");
        assert!((scenario.stop.tai_seconds_f64() - scenario.start.tai_seconds_f64() - 7200.0).abs() < 1e-6);
        assert_eq!(scenario.display.length_unit, LengthUnit::Mi);
        assert_eq!(scenario.display.time_format, TimeFormat::UtcG);
    }
    assert!(app.dirty);
    assert!(app.scenario_edit.is_none());
    app.open_scenario_edit();
    app.scenario_edit.as_mut().unwrap().epoch = "not a date".to_string();
    let before = shared.lock().unwrap().scenario.as_ref().unwrap().name.clone();
    app.save_scenario_edit();
    assert!(app.scenario_edit.as_ref().is_some_and(|draft| !draft.error.is_empty()));
    assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().name, before);
}

#[test]
fn satellite_edit_updates_tle_and_propagator_with_error_feedback() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let (name, line1, line2) = {
        let engine = shared.lock().unwrap();
        let satellite = engine.scenario.as_ref().unwrap().satellites.first().unwrap();
        (
            satellite.name.clone(),
            satellite.orbit_source.tle().map(|tle| tle.line1.clone()).unwrap_or_default(),
            satellite.orbit_source.tle().map(|tle| tle.line2.clone()).unwrap_or_default(),
        )
    };
    let mut app = StkApp::new(Arc::clone(&shared));
    app.selected = Some(name.clone());
    app.open_satellite_edit();
    let draft = app.satellite_edit.as_mut().expect("satellite draft");
    draft.tle1 = "not a tle".to_string();
    draft.tle2 = "not a tle either".to_string();
    app.save_satellite_edit();
    assert!(app.satellite_edit.as_ref().is_some_and(|draft| !draft.error.is_empty()));
    app.satellite_edit.as_mut().unwrap().tle1 = line1;
    app.satellite_edit.as_mut().unwrap().tle2 = line2;
    app.satellite_edit.as_mut().unwrap().propagator = Propagator::J2;
    app.save_satellite_edit();
    {
        let engine = shared.lock().unwrap();
        let satellite = engine.scenario.as_ref().unwrap().satellites.iter().find(|satellite| satellite.name == name).unwrap();
        assert_eq!(satellite.orbit_source.tle_model().unwrap().0, Propagator::J2);
    }
    assert!(app.dirty);
    assert!(app.satellite_edit.is_none());
}

#[test]
fn gui_tests_never_use_the_desktop_recent_file() {
    // Opening a temporary project must not evict the user's real history.
    assert!(recent_settings_path().is_none());
    assert!(load_recent_projects().is_empty());
}

#[test]
fn recent_projects_round_trip_caps_at_eight_and_ignores_bad_json() {
    let dir = std::env::temp_dir().join(format!("stkcraft-recent-{}-{}", std::process::id(), TEST_COUNTER.fetch_add(1, Ordering::Relaxed)));
    let path = dir.join("recent.json");
    let projects: Vec<String> = (0..10).map(|index| format!("C:/missions/mission-{index}.stkcraft")).collect();
    assert!(save_recent_to(&path, &projects));
    let loaded = load_recent_from(&path);
    assert_eq!(loaded.len(), 8);
    assert_eq!(loaded[0], "C:/missions/mission-0.stkcraft");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    std::fs::write(&path, b"not json").unwrap();
    assert!(load_recent_from(&path).is_empty());
    let bom = b"\xEF\xBB\xBF[\"C:/missions/bom.stkcraft\"]";
    std::fs::write(&path, bom).unwrap();
    assert_eq!(load_recent_from(&path), vec!["C:/missions/bom.stkcraft".to_string()]);
    let _ = std::fs::remove_dir_all(dir);
}

#[derive(Default)]
struct RecentTrace(std::sync::Mutex<Vec<serde_json::Value>>);

impl stkcraft_trace::Sink for RecentTrace {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: serde_json::Value) {
        self.0.lock().unwrap().push(fields);
    }
}

#[test]
fn kind_labels_trace_the_requested_language_kind_and_static_result() {
    let sink = Arc::new(RecentTrace::default());
    let guard = stkcraft_trace::install(sink.clone());
    let name = "private-relay";
    assert_eq!(menus::focus_path(name, None).len(), 1);
    assert_eq!(icons::kind_icon(ObjectKind::Chain), icons::Icon::Link);
    {
        let records = sink.0.lock().unwrap();
        assert!(records.iter().any(|v| v["function"] == "ui::icons::kind_icon" && v["input"]["kind"] == "chain" && v["output"]["icon"] == "Link"));
        assert!(
            records.iter().any(|v| v["function"] == "ui::menus::focus_path" && v["input"]["id_bytes"] == name.len() && v["output"]["nodes"] == 1)
        );
        assert!(!serde_json::to_string(&*records).unwrap().contains(name));
    }
    for language in [Language::En, Language::ZhHans] {
        for kind in [ObjectKind::Chain, ObjectKind::Satellite] {
            let plural = kind_label(language, kind);
            let singular = kind_text(language, kind);
            let records = sink.0.lock().unwrap();
            for (function, label) in [("ui::kind_label", plural), ("ui::kind_text", singular)] {
                let row = records.iter().rev().find(|v| v["function"] == function).expect("kind DEBUG record");
                assert_eq!(row["input"], json!({"language":language.code(),"kind":kind.as_str()}));
                assert_eq!(row["output"], json!({"label":label}));
            }
        }
    }
    drop(guard);
    let before = sink.0.lock().unwrap().len();
    assert_eq!(kind_label(Language::En, ObjectKind::Chain), "Chains");
    assert_eq!(kind_text(Language::En, ObjectKind::Chain), "Chain");
    assert_eq!(sink.0.lock().unwrap().len(), before);
}

#[test]
fn timeline_selection_traces_accept_and_reject_ids_without_labels() {
    let mut engine = engine_with_objects();
    engine.execute("object.rename", &json!({"name":"STATION","newName":"SITE-PRIVATE"})).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let e = shared.lock().unwrap();
    let scene = e.require_scenario().unwrap();
    let id = scene.object("SITE-PRIVATE").unwrap().id();
    let stale = scene.clone().identity();
    let sink = Arc::new(RecentTrace::default());
    let guard = stkcraft_trace::install(sink.clone());
    assert!(app.choose_object(&e, id, &scene.identity()));
    assert!(!app.choose_object(&e, id, &stale));
    assert!(!app.choose_object(&e, 0, &scene.identity()));
    assert_eq!(app.selection_name(scene), Some("SITE-PRIVATE"));
    drop(guard);
    let records = sink.0.lock().unwrap();
    assert!(records.iter().all(|r| !r.to_string().contains("SITE-PRIVATE")));
    let outcomes: Vec<_> = records
        .iter()
        .filter(|r| r["function"] == "ui::choose_object")
        .map(|r| (r["input"]["object_id"].as_u64().unwrap(), r["output"]["selected"].as_bool().unwrap(), r["error"].as_bool().unwrap()))
        .collect();
    assert_eq!(outcomes, [(u64::from(id), true, false), (u64::from(id), false, true), (0, false, true)]);
}

/// Saving the recent list succeeds into a new folder and fails, without writing, when the folder
/// cannot be created because a file is in the way; the trace names the stage, never a path or name.
#[test]
fn saving_recent_projects_traces_counts_and_the_failing_stage_but_never_paths() {
    let dir = std::env::temp_dir().join(format!("stkcraft-recent-trace-{}-{}", std::process::id(), TEST_COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"a file, not a folder").unwrap();
    let projects: Vec<String> = (0..10).map(|index| format!("C:/missions/SECRET-{index}.stkcraft")).collect();
    let sink = std::sync::Arc::new(RecentTrace::default());
    let guard = stkcraft_trace::install(sink.clone());
    assert!(save_recent_to(&dir.join("nested").join("recent.json"), &projects));
    assert!(!save_recent_to(&blocker.join("inner").join("recent.json"), &projects));
    drop(guard);
    assert!(!blocker.join("inner").exists());
    let records: Vec<serde_json::Value> =
        sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::save_recent_to").cloned().collect();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["input"]["projects"], 10);
    assert_eq!((records[0]["output"]["saved"].as_bool(), records[0]["output"]["entries"].as_u64()), (Some(true), Some(8)));
    assert!(records[0]["error_class"].is_null());
    assert_eq!((records[1]["output"]["saved"].as_bool(), records[1]["error_class"].as_str()), (Some(false), Some("create_dir")));
    let dir_text = dir.display().to_string();
    assert!(records.iter().all(|record| !record.to_string().contains("SECRET") && !record.to_string().contains(&dir_text)), "{records:?}");
    let writes: Vec<serde_json::Value> =
        sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::write_recent_file").cloned().collect();
    assert_eq!(writes.len(), 2, "{writes:?}");
    assert_eq!((writes[0]["input"]["entries"].as_u64(), writes[0]["output"]["written"].as_bool()), (Some(8), Some(true)));
    assert!(writes[0]["error_class"].is_null());
    assert_eq!((writes[1]["output"]["written"].as_bool(), writes[1]["error_class"].as_str()), (Some(false), Some("create_dir")));
    assert!(
        writes.iter().all(|record| !record.to_string().contains("SECRET") && !record.to_string().contains("stkcraft-recent-trace")),
        "{writes:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn shell_draws_both_views_with_grouped_tree() {
    let engine = engine_with_objects();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared);
    app.selected = Some("STATION".to_string());
    app.display_frame = DisplayFrame::Itrf;
    app.central_body = CentralBody::Sun;
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(input.clone(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
    app.view = View::Map;
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
    });
    output.textures_delta.clear();
}

/// The GUI views take their trajectory hosts from the same rule as the app screenshot, the
/// control-channel screenshot and the CLI render: a globe about Earth asks for Earth and the Sun, the
/// solar-system view for the Sun like `--body solar-system`, and the map and galaxy for nothing.
#[test]
fn every_view_and_screenshot_ask_for_trajectory_hosts_by_one_rule() {
    use stkcraft_render::{TrajectoryView, trajectory_hosts};
    let views = [View::SolarSystem, View::Globe, View::Map, View::Orbit2d, View::Galaxy];
    let classes: Vec<TrajectoryView> = views.iter().map(|view| view.trajectory_view()).collect();
    assert_eq!(classes, [TrajectoryView::SolarSystem, TrajectoryView::Globe, TrajectoryView::None, TrajectoryView::Orbit2d, TrajectoryView::None]);
    let earth_globe = trajectory_hosts(View::Globe.trajectory_view(), "earth");
    assert_eq!(earth_globe, ["earth", "sun"], "the control-channel screenshot and the CLI render draw this globe");
    assert_eq!(trajectory_hosts(View::Globe.trajectory_view(), "titan"), ["titan", "saturn"]);
    assert_eq!(trajectory_hosts(View::SolarSystem.trajectory_view(), "earth"), trajectory_hosts(TrajectoryView::Globe, "solar-system"));
    assert_eq!(trajectory_hosts(View::Orbit2d.trajectory_view(), "mars"), ["mars"]);
    assert!(trajectory_hosts(View::Map.trajectory_view(), "earth").is_empty());
    assert!(trajectory_hosts(View::Galaxy.trajectory_view(), "earth").is_empty());
}

/// An engine display central body beyond Earth, Sun and Moon (set over the control channel or loaded
/// from a schema-12 file) reaches the view, unless the user chose a body in the GUI.
#[test]
fn engine_central_body_of_any_typed_body_reaches_the_view() {
    let mut engine = engine_with_objects();
    engine.execute("body.set", &serde_json::json!({"body": "titan"})).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.sync_engine_display();
    assert_eq!(app.central_body, CentralBody::Titan);
    app.select_body(CentralBody::Mars);
    app.sync_engine_display();
    assert_eq!(app.central_body, CentralBody::Mars, "the user's GUI choice is kept");
}
