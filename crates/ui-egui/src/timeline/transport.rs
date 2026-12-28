//! Discrete navigation uses original TAI endpoints. Playback is a signed
//! multiple of elapsed time, independent of the access search grid.
use super::*;
use stkcraft_time::{Epoch, TimeSpan};
use stkcraft_trace::function_result;

const DEFAULT_STEP_MS: u32 = 1000;

#[derive(Clone, Copy)]
struct Edge {
    minutes: f64,
    instant: Epoch,
    row: usize,
    pin: Option<usize>,
}

/// The solver and interval algebra supply ordered non-overlapping windows.
/// Compare exact instants, including when adjacent f64 offsets alias one ns.
/// Binary search avoids allocating or sorting the union on every keystroke.
fn adjacent(scene: &Scenario, rows: &[(f64, f64)], now: Epoch, forward: bool, bounds: (f64, f64), pin: Option<usize>) -> Option<Edge> {
    let result = (|| {
        let (a, b) = bounds;
        let eligible = |m: f64| (a..=b).contains(&m) && scene.time_at(m).is_ok_and(|time| if forward { time > now } else { time < now });
        let (row, minutes) = if forward {
            let i = rows.partition_point(|&(_, stop)| stop < a || scene.time_at(stop).is_ok_and(|t| t <= now));
            let &(start, stop) = rows.get(i)?;
            (i, if eligible(start) { start } else { stop })
        } else {
            let i = rows.partition_point(|&(start, _)| start <= b && scene.time_at(start).is_ok_and(|t| t < now)).checked_sub(1)?;
            let &(start, stop) = rows.get(i)?;
            (i, if eligible(stop) { stop } else { start })
        };
        eligible(minutes).then_some(Edge { minutes, instant: scene.time_at(minutes).ok()?, row, pin })
    })();
    function_result("ui::timeline::adjacent", || {
        json!({
            "input":{"rows":rows.len(),"pin":pin,"forward":forward,"bounds_min":bounds,"at_tai":now.parts().ok(),"time_scale":"TAI"},
            "output":{"minutes":result.map(|r|r.minutes),"row":result.map(|r|r.row)},"error":result.is_none()
        })
    });
    result
}

impl layers::Layers {
    fn boundary_target(
        &self,
        scene: &Scenario,
        live: Option<&AccessRun>,
        now: Epoch,
        forward: bool,
        visible: bool,
        bounds: (f64, f64),
    ) -> Option<Edge> {
        let result = (|| {
            let search = |windows: &[(f64, f64)], spans: &[stkcraft_engine::intervals::Span], pin| {
                let view = duration::Projection::new(self.duration.applied, windows, spans);
                adjacent(scene, &view.windows, now, forward, bounds, pin)
            };
            if !visible {
                if let Some(kind) = self.detail {
                    let series = kind.series(self.comparison.as_ref()?, self.pair.as_deref())?;
                    return search(&series.windows, &series.spans, None);
                }
                if self.detached {
                    return None;
                }
                let source = match self.selected {
                    Some(i) => self.rows.get(i)?.run.as_ref(),
                    None => live?,
                };
                return search(&source.overlay.windows, &source.spans, self.selected);
            }
            // A pinned live result is one row. The eye on the pin also
            // suppresses that result when navigating visible sources.
            let extra = live.filter(|_| self.source_visible(None) && self.duplicate(live).is_none());
            let selected = !self.detached && self.detail.is_none();
            self.rows
                .iter()
                .enumerate()
                .filter(|(i, _)| self.source_visible(Some(*i)))
                .map(|(i, l)| (Some(i), l.run.as_ref()))
                .chain(extra.map(|r| (None, r)))
                .filter_map(|(pin, run)| search(&run.overlay.windows, &run.spans, pin))
                .min_by(|a, b| {
                    let order = if forward { a.instant.cmp(&b.instant) } else { b.instant.cmp(&a.instant) };
                    order.then_with(|| (selected && b.pin == self.selected).cmp(&(selected && a.pin == self.selected)))
                })
        })();
        function_result("ui::timeline::Layers::boundary_target", || {
            json!({
                "input":{"at_tai":now.parts().ok(),"time_scale":"TAI","bounds_min":bounds,"forward":forward,"visible_sources":visible,"solo":self.solo,"track":self.selected,
                    "combined":self.detail.is_some(),"pair":self.pair.as_ref().map(|p|&p.digest),"duration_filter":self.duration.applied.is_some(),"operation":self.detail.map(|k|format!("{k:?}")),"pins":self.rows.len(),"source_set":self.comparison.as_ref().map(|c|&c.source_set_sha256)},
                "output":{"pin":result.and_then(|r|r.pin),"minutes":result.map(|r|r.minutes),"row":result.map(|r|r.row)},"error":result.is_none()
            })
        });
        result
    }
}

/// Clamp at the active endpoints. Where an offset cannot encode the requested
/// exact step (large epoch distances), reject it instead of silently drifting.
fn step_target(scene: &Scenario, now: Epoch, delta_ms: i64, bounds: (f64, f64)) -> Option<f64> {
    let result = (|| {
        let (a, b) = bounds;
        let lo = scene.time_at(a).ok()?;
        let hi = scene.time_at(b).ok()?;
        if lo >= hi || !(lo..=hi).contains(&now) || delta_ms == 0 {
            return None;
        }
        let requested = now.checked_add(TimeSpan::from_nanoseconds(i128::from(delta_ms) * 1_000_000)).ok()?;
        let target = requested.clamp(lo, hi);
        if (delta_ms > 0 && target <= now) || (delta_ms < 0 && target >= now) {
            return None;
        }
        if target == lo {
            return Some(a);
        }
        if target == hi {
            return Some(b);
        }
        let offset = target.duration_since(scene.epoch).ok()?.seconds_f64() / 60.;
        // Rounding seconds, then dividing by 60 may select the neighbour
        // of a representable minute. Check both adjacent bit patterns (also
        // for negative offsets) without depending on post-1.85 float APIs.
        let bits = offset.to_bits();
        [bits, bits.saturating_sub(1), bits.saturating_add(1)]
            .into_iter()
            .map(f64::from_bits)
            .find(|&m| (a..=b).contains(&m) && scene.time_at(m).ok() == Some(target))
    })();
    function_result("ui::timeline::step_target", || {
        json!({
            "input":{"at_tai":now.parts().ok(),"time_scale":"TAI","delta_ms":delta_ms,"bounds_min":bounds},
            "output":{"minutes":result},"error":result.is_none()
        })
    });
    result
}

impl StkApp {
    pub(crate) fn transport_command(&mut self, id: &str) -> bool {
        let shared = self.engine.clone();
        let Ok(mut engine) = shared.lock() else {
            function_result("ui::transport_command", || json!({"input":{"engine":false},"error":"lock"}));
            return false;
        };
        let _scope = engine.debug_trace_scope();
        let revision = engine.scene_revision();
        let before = (engine.minutes, self.speed, self.playing);
        let step = menus::STEPS_MS.iter().find(|v| v.0 == id);
        let rate = menus::RATES.iter().find(|v| v.0 == id);
        let action = menus::TRANSPORT.iter().find(|v| v.0 == id).map(|v| v.0);
        let accepted = (|| {
            let scene = engine.scenario.as_ref()?;
            if matches!(self.panel_analysis.as_ref().map(|p| &p.intent), Some(AnalysisIntent::Timeline { .. })) {
                return None;
            }
            let layers = &self.timeline.layers;
            if layers.revision.is_some() && layers.revision != revision {
                return None;
            }
            if let Some(&(_, ms)) = step {
                self.timeline.step_ms = Some(ms);
            } else if let Some(&(_, x)) = rate {
                self.speed = x.copysign(self.speed);
            } else if let Some(control @ ("ui.timeline.reverse" | "ui.timeline.forward" | "ui.timeline.pause")) = action {
                self.playing = control != "ui.timeline.pause";
                if self.playing {
                    self.speed = if control == "ui.timeline.reverse" { -self.speed.abs() } else { self.speed.abs() };
                }
            } else {
                let now = scene.time_at(engine.minutes).ok()?;
                let bounds = if layers.marks.looping { layers.marks.enter.zip(layers.marks.exit)? } else { scene.analysis_minutes().ok()? };
                let (minutes, edge, visible) = match action? {
                    "ui.timeline.step_back" | "ui.timeline.step_forward" => {
                        let ms = i64::from(self.timeline.step_ms.unwrap_or(DEFAULT_STEP_MS));
                        let delta = if id == "ui.timeline.step_back" { -ms } else { ms };
                        (step_target(scene, now, delta, bounds)?, None, false)
                    }
                    _ => {
                        let forward = matches!(id, "ui.timeline.next_edge" | "ui.timeline.next_visible");
                        let all = matches!(id, "ui.timeline.prev_visible" | "ui.timeline.next_visible");
                        let hit = layers.boundary_target(scene, self.current_access(&engine), now, forward, all, bounds)?;
                        (hit.minutes, Some(hit), all)
                    }
                };
                crate::seek::seek(&mut engine, revision.as_ref(), minutes, &mut self.playing).ok()?;
                if let Some(hit) = edge {
                    self.timeline.page = hit.row / ROWS;
                    if visible {
                        let layers = &mut self.timeline.layers;
                        layers.selected = hit.pin;
                        layers.detail = None;
                        layers.detached = false;
                        self.timeline.notice = None;
                        self.windows.timeline = true;
                        self.track_endpoint(&engine, false);
                    }
                }
            }
            self.windows.timeline = true;
            Some(())
        })()
        .is_some();
        self.timeline.transport_error = !accepted;
        function_result("ui::transport_command", || {
            json!({
                "input":{"command":action.or_else(||step.map(|v|v.0)).or_else(||rate.map(|v|v.0)).unwrap_or("unknown"),
                    "minutes":before.0,"speed":before.1,"playing":before.2,"time_scale":"TAI","kernel_set":revision.as_ref().map(SceneRevision::kernel_set_sha256)},
                "output":{"minutes":engine.minutes,"step_ms":self.timeline.step_ms.unwrap_or(DEFAULT_STEP_MS),"playing":self.playing,"speed":self.speed,
                    "selected":self.timeline.layers.selected},"error":!accepted
            })
        });
        accepted
    }
}

impl TimelineState {
    pub(super) fn transport_controls(&self, ui: &mut egui::Ui, lang: Language, playing: bool, speed: f64, enabled: bool) -> Option<&'static str> {
        let step = self.step_ms.unwrap_or(DEFAULT_STEP_MS);
        let split = ui.available_width() < 440.;
        let mut command = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_enabled_ui(enabled, |ui| {
                for &(id, label, _, _, key) in menus::TRANSPORT {
                    if id == "ui.timeline.step_back" {
                        ui.menu_button(format!("{speed}×"), |ui| {
                            for &(action, x) in menus::RATES {
                                if ui.selectable_label(x == speed.abs(), format!("{x}×")).clicked() {
                                    command = Some(action);
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text(lang.t("Playback speed"));
                        ui.separator();
                    } else if id == "ui.timeline.step_forward" {
                        ui.menu_button(format!("{} s", f64::from(step) / 1000.), |ui| {
                            for &(action, ms) in menus::STEPS_MS {
                                if ui.selectable_label(ms == step, format!("{} s", f64::from(ms) / 1000.)).clicked() {
                                    command = Some(action);
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text(lang.t("Playback step"));
                    } else if split && id == "ui.timeline.prev_edge" {
                        ui.end_row();
                    } else if id == "ui.timeline.prev_edge" || id == "ui.timeline.prev_visible" {
                        ui.separator();
                    }
                    let toggle = match id {
                        "ui.timeline.reverse" => Some(playing && speed < 0.),
                        "ui.timeline.pause" => Some(!playing),
                        "ui.timeline.forward" => Some(playing && speed > 0.),
                        _ => None,
                    };
                    let icon = match id {
                        "ui.timeline.reverse" => Icon::Back,
                        "ui.timeline.pause" => Icon::Pause,
                        "ui.timeline.forward" => Icon::Play,
                        "ui.timeline.step_back" => Icon::StepBack,
                        "ui.timeline.step_forward" => Icon::StepForward,
                        "ui.timeline.prev_edge" => Icon::PrevEdge,
                        "ui.timeline.next_edge" => Icon::NextEdge,
                        "ui.timeline.prev_visible" => Icon::PrevVisible,
                        "ui.timeline.next_visible" => Icon::NextVisible,
                        _ => continue,
                    };
                    if tool(ui, icon, &format!("{} · {key}", lang.t(label)), enabled, toggle == Some(true)).clicked() {
                        command = Some(id);
                    }
                }
            });
            if self.transport_error {
                ui.colored_label(Tokens::get().warn, lang.t("No reachable time in this direction"));
            }
        });
        function_result("ui::timeline::transport_controls", || {
            json!({
                "input":{"step_ms":step,"playing":playing,"speed":speed,"enabled":enabled,"split":split,"time_scale":"TAI"},
                "output":{"command":command,"notice":self.transport_error}
            })
        });
        command
    }
}
