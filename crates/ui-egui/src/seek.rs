//! Discrete UI jumps share the engine clock command. Continuous playback advances separately.

use serde_json::json;
use stkcraft_engine::{Engine, EngineError, SceneRevision};
use stkcraft_time::TimeSpan;

/// Only apply a gesture to the scene that supplied its range or access window.
/// The caller holds the engine lock through validation, command execution and pause.
pub(crate) fn seek(engine: &mut Engine, revision: Option<&SceneRevision>, minutes: f64, playing: &mut bool) -> Result<(), EngineError> {
    let current = engine.scene_revision();
    let before = (engine.minutes, *playing);
    let result = (|| {
        let scene = engine.require_scenario()?;
        if current.as_ref() != revision {
            return Err(EngineError::StaleAnalysis);
        }
        let (start, stop) = scene.analysis_minutes()?;
        if !minutes.is_finite() || !(start..=stop).contains(&minutes) {
            return Err(EngineError::InvalidParams("minutes outside the scenario interval".into()));
        }
        // time.set also serves unbounded programmatic requests. Reject offsets
        // that the UI could store but could not turn into an engine epoch.
        let at = scene.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
        // The nearest f64 minute can round a nanosecond outside a long
        // scenario. A seek must not silently cross either exact TAI bound.
        if at < scene.start || at > scene.stop {
            return Err(EngineError::InvalidParams("instant outside the exact scenario interval".into()));
        }
        engine.execute("time.set", &json!({"minutes": minutes}))?;
        *playing = false;
        Ok(())
    })();
    stkcraft_trace::function_result("ui::seek", || {
        json!({
            "input":{"time_scale":"TAI","minutes":minutes,"previous_minutes":before.0,"playing":before.1,
                "has_revision":revision.is_some(),"kernel_set":revision.map(SceneRevision::kernel_set_sha256),
                "eop":revision.and_then(SceneRevision::eop_sha256)},
            "output":{"minutes":engine.minutes,"playing":*playing},
            "error":result.as_ref().err().map(|error| match error {
                EngineError::StaleAnalysis => "stale_revision",
                EngineError::Time(_) => "invalid_time",
                _ => crate::scene_error_class(error),
            })
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::seek;
    use crate::{Engine, Language, Scenario, StkApp, TimeFormat};
    use egui::{Event, Pos2};
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    use stkcraft_engine::EngineError;
    use stkcraft_time::TimeSpan;

    fn short_scene() -> Engine {
        let mut scenario = Scenario::empty("Private scenario");
        scenario.start = scenario.epoch.checked_add(TimeSpan::from_nanoseconds(-12_000_000_000)).unwrap();
        scenario.stop = scenario.epoch.checked_add(TimeSpan::from_nanoseconds(6_000_000_000)).unwrap();
        let mut engine = Engine::new();
        engine.scenario = Some(scenario);
        engine
    }

    #[test]
    fn seek_preserves_signed_tai_offsets_in_a_sub_minute_scene() {
        let mut engine = short_scene();
        let revision = engine.scene_revision();
        let epoch = engine.require_scenario().unwrap().epoch;
        for (minutes, nanos) in [(-0.2, -12_000_000_000), (-0.0125, -750_000_000), (0.0, 0), (0.1, 6_000_000_000)] {
            let mut playing = true;
            seek(&mut engine, revision.as_ref(), minutes, &mut playing).unwrap();
            assert_eq!(engine.minutes, minutes);
            assert_eq!(engine.current_epoch().unwrap().duration_since(epoch).unwrap().as_nanoseconds(), nanos);
            assert!(!playing);
            assert_eq!(engine.scene_revision(), revision);
            assert!(!engine.can_undo());
        }
    }

    #[test]
    fn seek_rejects_missing_changed_and_replaced_scenes_without_pausing() {
        let mut engine = short_scene();
        let mut playing = true;
        let original = engine.scene_revision();
        assert!(matches!(seek(&mut engine, None, -0.1, &mut playing), Err(EngineError::StaleAnalysis)));
        engine.execute("access.settings", &json!({"stepSeconds":37.0})).unwrap();
        assert!(matches!(seek(&mut engine, original.as_ref(), -0.1, &mut playing), Err(EngineError::StaleAnalysis)));
        assert!(playing);
        assert_eq!(engine.minutes, 0.0);
        let revision = engine.scene_revision();
        engine.scenario = Some(engine.require_scenario().unwrap().clone());
        assert!(matches!(seek(&mut engine, revision.as_ref(), -0.1, &mut playing), Err(EngineError::StaleAnalysis)));
        engine.scenario = None;
        assert!(matches!(seek(&mut engine, None, -0.1, &mut playing), Err(EngineError::NoScenario)));
        assert!(playing);
        assert_eq!(engine.minutes, 0.0);
    }

    #[test]
    fn seek_rejects_nonfinite_or_out_of_range_minutes_without_changing_state() {
        let mut engine = short_scene();
        let revision = engine.scene_revision();
        engine.execute("time.set", &json!({"minutes":3.0})).unwrap();
        for minutes in [-0.2001, 0.1001, f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            for was_playing in [true, false] {
                let mut playing = was_playing;
                assert!(matches!(seek(&mut engine, revision.as_ref(), minutes, &mut playing), Err(EngineError::InvalidParams(_))));
                assert_eq!(playing, was_playing);
                assert_eq!(engine.minutes, 3.0);
            }
        }
    }

    #[test]
    fn seek_rejects_an_in_range_offset_that_cannot_form_an_engine_epoch() {
        let mut engine = short_scene();
        let scene = engine.require_scenario_mut().unwrap();
        scene.stop = scene.epoch.checked_add(TimeSpan::from_nanoseconds(12_000_000_000_000_000_000_000)).unwrap();
        let stop = scene.analysis_minutes().unwrap().1;
        let revision = engine.scene_revision();
        let mut playing = true;
        assert!(matches!(seek(&mut engine, revision.as_ref(), stop, &mut playing), Err(EngineError::Time(_))));
        assert_eq!(engine.minutes, 0.0);
        assert!(playing);
    }

    #[test]
    fn seek_traces_rejection_and_runs_the_clock_command_only_on_success() {
        #[derive(Default)]
        struct Capture(Mutex<Vec<serde_json::Value>>);
        impl stkcraft_trace::Sink for Capture {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _: &'static str, fields: serde_json::Value) {
                self.0.lock().unwrap().push(fields);
            }
        }
        let mut engine = short_scene();
        let revision = engine.scene_revision();
        let mut playing = true;
        let sink = Arc::new(Capture::default());
        let _guard = stkcraft_trace::install(sink.clone());
        assert!(seek(&mut engine, revision.as_ref(), 0.2, &mut playing).is_err());
        seek(&mut engine, revision.as_ref(), -0.1, &mut playing).unwrap();
        let records = sink.0.lock().unwrap();
        assert_eq!(records.iter().filter(|v| v["function"] == "engine::Engine::execute" && v["input"]["command"] == "time.set").count(), 1);
        let seeks: Vec<_> = records.iter().filter(|v| v["function"] == "ui::seek").collect();
        assert_eq!(seeks.len(), 2);
        assert_eq!(seeks[0]["error"], "invalid_params");
        assert_eq!(seeks[0]["output"], json!({"minutes":0.0,"playing":true}));
        assert_eq!(seeks[1]["input"]["time_scale"], "TAI");
        assert_eq!(seeks[1]["output"], json!({"minutes":-0.1,"playing":false}));
        assert!(seeks[1]["error"].is_null());
        assert!(seeks.iter().all(|record| !record.to_string().contains("Private scenario")));
    }

    fn click_label(label: &str, mut draw: impl FnMut(&mut egui::Ui), between_frames: impl FnOnce()) {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut frame = |events| {
            let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 800.0)));
            let mut output = ctx.run_ui(egui::RawInput { events, screen_rect, ..Default::default() }, &mut draw);
            output.textures_delta.clear();
            if let Some((_, b)) = crate::icons::named_buttons(&output.platform_output).iter().find(|(s, _)| s.starts_with(label)) {
                return Some(b.center());
            }
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with(label) => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
        };
        frame(vec![]);
        let pos = frame(vec![]).unwrap();
        let pointer = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(vec![Event::PointerMoved(pos), pointer(true)]);
        between_frames();
        frame(vec![pointer(false)]);
    }

    #[test]
    fn toolbar_reset_does_not_seek_a_replacement_scene_on_release() {
        let shared = Arc::new(Mutex::new(short_scene()));
        let mut app = StkApp::new(shared.clone());
        app.language = Language::En;
        click_label(
            "Reset time",
            |ui| app.show(ui),
            || {
                let mut engine = shared.lock().unwrap();
                engine.scenario = Some(engine.require_scenario().unwrap().clone());
                engine.minutes = 0.04;
            },
        );
        assert_eq!(shared.lock().unwrap().minutes, 0.04);
    }

    #[test]
    fn seek_refuses_a_float_that_rounds_outside_the_exact_tai_bounds() {
        let mut engine = short_scene();
        let scene = engine.require_scenario_mut().unwrap();
        let nanos = 8_000_000_000_000_010;
        scene.start = scene.epoch.checked_add(TimeSpan::from_nanoseconds(-nanos)).unwrap();
        scene.stop = scene.epoch.checked_add(TimeSpan::from_nanoseconds(nanos)).unwrap();
        let (a, b) = scene.analysis_minutes().unwrap();
        assert!(scene.time_at(a).unwrap() < scene.start);
        assert!(scene.time_at(b).unwrap() > scene.stop);
        let revision = engine.scene_revision();
        let mut playing = true;
        for at in [a, b] {
            assert!(seek(&mut engine, revision.as_ref(), at, &mut playing).is_err());
            assert!(playing);
            assert_eq!(engine.minutes, 0.0);
        }
    }

    #[test]
    fn toolbar_reset_seeks_to_negative_start_and_pauses() {
        let shared = Arc::new(Mutex::new(short_scene()));
        let mut app = StkApp::new(shared.clone());
        app.language = Language::En;
        app.playing = true;
        click_label("Reset time", |ui| app.show(ui), || {});
        assert_eq!(shared.lock().unwrap().minutes, -0.2);
        assert!(!app.playing);
    }

    #[test]
    fn access_row_seeks_across_epoch_and_pauses() {
        let mut engine = short_scene();
        let scene = engine.require_scenario_mut().unwrap();
        scene.display.time_format = TimeFormat::Mjd;
        scene.add_facility("A", 0.0, 0.0, 0.0, None).unwrap();
        scene.add_target("B", 0.0, 1.0, 0.0, None).unwrap();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(shared.clone());
        app.access_from = Some("A".into());
        app.access_to = Some("B".into());
        app.playing = true;
        let revision = shared.lock().unwrap().scene_revision().unwrap();
        let run = json!({"windows":[{"startMinutes":-0.125,"endMinutes":0.0625}]});
        app.finish_access("A".into(), "B".into(), app.access_constraints(), Ok((run, revision)));
        click_label("#1 ", |ui| app.draw_access(ui), || {});
        let engine = shared.lock().unwrap();
        assert_eq!(engine.minutes, -0.03125);
        assert_eq!(engine.require_scenario().unwrap().display.time_format, TimeFormat::Mjd);
        assert!(!app.playing);
    }
}
