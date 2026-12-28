//! Session-local playback marks. The analysis interval and all rows stay immutable.
use super::*;
use stkcraft_trace::function_result;

#[derive(Default, Clone, Copy)]
pub(super) struct Marks {
    pub enter: Option<f64>,
    pub exit: Option<f64>,
    pub looping: bool,
}

impl Marks {
    /// Compare the actual TAI instants as well as the displayed offsets. Distinct
    /// offsets can land on the same nanosecond, or round past the exact stop.
    pub(super) fn update(&mut self, scene: &Scenario, enter: Option<f64>, exit: Option<f64>) -> bool {
        let valid = (|| {
            let (a, b) = scene.analysis_minutes().ok()?;
            let checked = |m: f64| {
                let at = scene.time_at(m).ok()?;
                ((a..=b).contains(&m) && (scene.start..=scene.stop).contains(&at)).then_some(at)
            };
            match (enter, exit) {
                (Some(l), Some(r)) if l < r && checked(l)? < checked(r)? => Some(()),
                (Some(l), None) | (None, Some(l)) => checked(l).map(|_| ()),
                _ => None,
            }
        })()
        .is_some();
        if valid {
            *self = Self { enter, exit, looping: false };
        }
        function_result("ui::timeline::Marks::update", || {
            json!({
                "input":{"in_min":enter,"out_min":exit,"time_scale":"TAI"},
                "output":{"accepted":valid,"in_min":self.enter,"out_min":self.exit},"error":!valid
            })
        });
        valid
    }
}

impl layers::Layers {
    pub(super) fn clip(&self, live: Option<&AccessRun>, minutes: f64) -> Option<(f64, f64)> {
        let rows = if let Some((kind, report)) = self.detail.zip(self.comparison.as_deref()) {
            kind.series(report, self.pair.as_deref()).map(|s| duration::Projection::new(self.duration.applied, &s.windows, &s.spans))
        } else if self.detached {
            None
        } else {
            match self.selected {
                Some(index) => self.rows.get(index).map(|l| l.run.as_ref()),
                None => live,
            }
            .map(|r| duration::Projection::new(self.duration.applied, &r.overlay.windows, &r.spans))
        };
        // Combined sets are half-open. Preserve the source track's existing
        // closed stop convention for exact jumps to the end of a pass.
        let result = rows.as_ref().and_then(|view| {
            let (rank, _) = view.at(minutes, self.detail.is_some())?;
            view.windows.get(rank).copied()
        });
        function_result("ui::timeline::Layers::clip", || {
            json!({
                "input":{"track":self.selected,"combined":self.detail.is_some(),"pair":self.pair.as_ref().map(|p|&p.digest),"operation":self.detail.map(|k|format!("{k:?}")),"minutes":minutes,"time_scale":"TAI","rows":rows.as_ref().map(|v|v.windows.len())},
                "output":{"interval_min":result},"error":result.is_none()
            })
        });
        result
    }

    pub(super) fn frame_span(&mut self, span: (f64, f64), bounds: (f64, f64)) -> bool {
        let (a, b) = span;
        let (start, stop) = bounds;
        let valid = start <= a && a < b && b <= stop && (stop - start).is_finite();
        if valid {
            let center = (a.midpoint(b) - start) / (stop - start);
            let desired = (b - a) * 1.1 / (stop - start);
            self.zoom = (0..=stkcraft_scenario::timeline::MAX_ZOOM_POWER).rev().find(|z| 1. / f64::from(1u32 << z) >= desired).unwrap_or(0);
            let width = 1. / f64::from(1u32 << self.zoom);
            self.left = (center - width * 0.5).clamp(0., 1. - width);
        }
        function_result("ui::timeline::Layers::frame_span", || {
            json!({
                "input":{"span_min":span,"bounds_min":bounds,"time_scale":"TAI"},
                "output":{"left":self.left,"zoom_power":self.zoom},"error":!valid
            })
        });
        valid
    }
}

impl TimelineState {
    // A range cannot survive a revision change or a view replay. Stop rather
    // than rolling the replacement scenario forward using stale marks.
    pub(crate) fn stop_range_loop(&mut self, playing: &mut bool) {
        let before = (*playing, self.layers.marks.looping);
        if self.layers.marks.looping {
            *playing = false;
            self.layers.marks.looping = false;
        }
        self.layers.drag_mark = None;
        function_result("ui::timeline::stop_range_loop", || json!({"input":{"playing":before.0,"looping":before.1},"output":{"playing":*playing}}));
    }

    pub(crate) fn playback_bounds(&mut self, engine: &Engine, open: bool) -> Option<((f64, f64), bool)> {
        let looping = self.layers.marks.looping;
        let span = if looping {
            if !open || self.layers.revision.as_ref() != engine.scene_revision().as_ref() {
                self.layers.marks = Marks::default();
                None
            } else {
                self.layers.marks.enter.zip(self.layers.marks.exit)
            }
        } else {
            engine.scenario.as_ref().and_then(|s| s.analysis_minutes().ok()).filter(|(a, b)| a < b)
        };
        function_result("ui::timeline::playback_bounds", || {
            json!({
                "input":{"open":open,"looping":looping,"time_scale":"TAI"},"output":{"span_min":span},"error":span.is_none()
            })
        });
        span.map(|bounds| (bounds, looping))
    }
}

impl StkApp {
    /// Resolve the playhead and apply the action under one engine lock.
    pub(crate) fn range_command(&mut self, action: &str) -> bool {
        let shared = self.engine.clone();
        let Ok(mut engine) = shared.lock() else {
            function_result("ui::range_command", || json!({"input":{"lock":false},"error":"lock"}));
            return false;
        };
        let _scope = engine.debug_trace_scope();
        let minutes = engine.minutes;
        let revision = engine.scene_revision();
        let marks = self.timeline.layers.marks;
        let accepted = (|| {
            if matches!(self.panel_analysis.as_ref().map(|p| &p.intent), Some(AnalysisIntent::Timeline { .. })) {
                return None;
            }
            // A control edit can land between drawing the button and taking
            // this lock. Do not transfer a mark onto the replacement clock.
            if self.timeline.layers.revision.is_some() && self.timeline.layers.revision != revision {
                self.timeline.stop_range_loop(&mut self.playing);
                return None;
            }
            let scene = engine.scenario.as_ref()?;
            self.timeline.layers.sync(revision.as_ref());
            let old = self.timeline.layers.marks;
            let pair = old.enter.zip(old.exit);
            match action {
                "mark_in" | "mark_out" | "mark_clip" => {
                    let (enter, exit) = match action {
                        "mark_in" => (Some(minutes), old.exit),
                        "mark_out" => (old.enter, Some(minutes)),
                        _ => {
                            let (a, b) = self.timeline.layers.clip(self.current_access(&engine), minutes)?;
                            (Some(a), Some(b))
                        }
                    };
                    self.timeline.layers.marks.update(scene, enter, exit).then_some(())?;
                    if old.looping {
                        self.playing = false;
                    }
                }
                "goto_in" | "goto_out" => {
                    let at = if action == "goto_in" { old.enter? } else { old.exit? };
                    crate::seek::seek(&mut engine, revision.as_ref(), at, &mut self.playing).ok()?;
                }
                "fit_range" => {
                    self.timeline.layers.frame_span(pair?, scene.analysis_minutes().ok()?).then_some(())?;
                    self.timeline.layers.last_cursor = Timeline::project(scene, minutes, &[])?.cursor;
                }
                "edit_period" if self.scenario_edit.is_none() => {
                    let bounds = pair?;
                    let draft = ScenarioEditDraft::read(&engine, Some(bounds))?;
                    self.scenario_edit = Some(draft);
                }
                "clear_range" => {
                    self.timeline.stop_range_loop(&mut self.playing);
                    self.timeline.layers.marks = Marks::default();
                }
                "loop_range" if old.looping => self.timeline.stop_range_loop(&mut self.playing),
                "loop_range" => {
                    crate::seek::seek(&mut engine, revision.as_ref(), pair?.0, &mut self.playing).ok()?;
                    self.timeline.layers.marks.looping = true;
                    self.playing = true;
                }
                _ => return None,
            }
            self.windows.timeline = true;
            Some(())
        })()
        .is_some();
        self.timeline.range_error = !accepted;
        let new = self.timeline.layers.marks;
        function_result("ui::range_command", || {
            json!({
                "input":{"action":match action{"mark_in"|"mark_out"|"mark_clip"|"goto_in"|"goto_out"|"fit_range"|"clear_range"|"edit_period"|"loop_range"=>action,_=>"unknown"},
                "minutes":minutes,"in_min":marks.enter,"out_min":marks.exit,"time_scale":"TAI","kernel_set":revision.as_ref().map(SceneRevision::kernel_set_sha256)},
                "output":{"accepted":accepted,"in_min":new.enter,"out_min":new.exit,"minutes":engine.minutes,"looping":new.looping,"playing":self.playing},"error":!accepted
            })
        });
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Trace(std::sync::Mutex<Vec<serde_json::Value>>);
    impl stkcraft_trace::Sink for Trace {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, v: serde_json::Value) {
            self.0.lock().unwrap().push(v);
        }
    }

    #[test]
    fn timeline_marks_trace_boundaries_and_failures_without_names() {
        let mut engine = Engine::new();
        engine.execute("scenario.demo", &json!({})).unwrap();
        let mut app = StkApp::new(Arc::new(std::sync::Mutex::new(engine)));
        app.windows.timeline = true;
        let sink = Arc::new(Trace::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert!(!app.range_command("mark_clip"));
        assert!(app.range_command("mark_in"));
        assert!(!app.range_command("mark_out"));
        app.engine.lock().unwrap().minutes = 1.;
        assert!(app.range_command("mark_out"));
        assert!(app.range_command("fit_range"));
        assert!(!app.timeline.layers.frame_span((2., 0.), (0., 2.)));
        assert!(app.range_command("loop_range"));
        app.advance(0.25);
        app.engine.lock().unwrap().execute("scenario.demo", &json!({})).unwrap();
        app.advance(0.25);
        app.timeline.stop_range_loop(&mut app.playing);
        drop(guard);
        let log = sink.0.lock().unwrap();
        for function in [
            "ui::timeline::Marks::update",
            "ui::range_command",
            "ui::StkApp::advance",
            "ui::timeline::playback_bounds",
            "ui::timeline::Layers::frame_span",
        ] {
            for failed in [false, true] {
                assert!(
                    log.iter().any(|r| r["function"] == function && r["input"]["time_scale"] == "TAI" && r["error"] == failed),
                    "{function} failed={failed}"
                );
            }
        }
        assert!(log.iter().any(|r| r["function"] == "ui::timeline::Layers::clip" && r["error"] == true));
        assert!(log.iter().any(|r| r["function"] == "ui::timeline::stop_range_loop" && r["output"]["playing"] == false));
    }
}
