//! Session-only comparison tracks. Unlike the access editor they retain the
//! submitted constraints when the user chooses a different pair for a new run.
use super::*;

use stkcraft_scenario::timeline::MAX_PINNED_INTERVALS;
pub(super) use stkcraft_scenario::timeline::MAX_TRACKS;

pub(super) struct Layer {
    pub run: Arc<AccessRun>,
    pub visible: bool,
    pub swatch: usize,
}

pub(super) struct ChainSummary {
    pub name: String,
    pub playback: stkcraft_engine::intervals::ChainPlayback,
    pub mode: Option<stkcraft_engine::intervals::ChainMode>,
    /// Path order is the fixed graph order, independent of lane reordering.
    pub paths: Vec<String>,
}

#[derive(Default)]
pub(super) struct Layers {
    /// Complete paths are derived from all pins, including hidden connections.
    pub chain: Option<ChainSummary>,
    pub comparison: Option<Arc<Comparison>>,
    pub pair: Option<Arc<difference::Pair>>,
    pub schedule: schedule::Editor,
    pub detail: Option<Operation>,
    pub rows: Vec<Layer>,
    pub selected: Option<usize>,
    // None normally means the live result. An unrelated or ambiguous
    // object must never silently fall back to that result.
    pub detached: bool,
    pub live_hidden: bool,
    /// Session-only focus follows selection. Never overwrite the saved eye settings.
    pub solo: bool,
    pub zoom: u8,
    pub left: f64,
    pub revision: Option<SceneRevision>,
    pub compact: bool,
    pub marks: super::range::Marks,
    pub duration: duration::Editor,
    pub drag_mark: Option<f64>,
    pub drag_origin: Option<egui::Pos2>,
    pub last_cursor: Option<f64>,
}

impl Layers {
    /// Reordering the view cannot affect either the analysis or its raw
    /// rows. Drop comparisons when the origin, scene or sources change.
    pub fn sync(&mut self, revision: Option<&SceneRevision>) -> bool {
        let stale = self.revision.as_ref() != revision;
        let count = self.rows.len();
        if stale {
            *self = Self { revision: revision.cloned(), ..Default::default() };
        }
        stkcraft_trace::function_result(
            "ui::timeline::Layers::sync",
            || json!({"input":{"tracks":count,"has_scenario":revision.is_some()},"output":{"changed":stale,"tracks":self.rows.len()}}),
        );
        stale
    }

    pub fn duplicate(&self, live: Option<&AccessRun>) -> Option<usize> {
        let index = live.and_then(|live| {
            self.rows.iter().position(|l| {
                let a = &l.run;
                a.overlay.from == live.overlay.from
                    && a.overlay.to == live.overlay.to
                    && a.constraints == live.constraints
                    && a.revision == live.revision
                    && Arc::ptr_eq(&a.events, &live.events)
            })
        });
        stkcraft_trace::function_result(
            "ui::timeline::Layers::duplicate",
            || json!({"input":{"tracks":self.rows.len(),"live":live.is_some()},"output":{"index":index}}),
        );
        index
    }

    /// The live result has no pin index. Callers exclude a live duplicate of a pinned row.
    pub fn source_visible(&self, pin: Option<usize>) -> bool {
        let stored = match pin {
            Some(i) => self.rows.get(i).map(|layer| layer.visible),
            None => Some(!self.live_hidden),
        };
        let visible = stored.is_some_and(|eye| if self.solo { !self.detached && self.detail.is_none() && pin == self.selected } else { eye });
        stkcraft_trace::function_result("ui::timeline::Layers::source_visible", || {
            json!({
                "input":{"pin":pin,"selected":self.selected,"stored":stored,"solo":self.solo,"detached":self.detached},
                "output":{"visible":visible},"error":stored.is_none().then_some("missing_track")
            })
        });
        visible
    }

    pub fn can_pin(&self, run: Option<&AccessRun>) -> bool {
        let windows: usize = self.rows.iter().map(|l| l.run.overlay.windows.len()).sum();
        let accepted = run.is_some_and(|r| {
            self.revision.as_ref() == Some(&r.revision)
                && self.rows.len() < MAX_TRACKS
                && r.overlay.windows.len() <= MAX_PINNED_INTERVALS.saturating_sub(windows)
        }) && self.duplicate(run).is_none();
        stkcraft_trace::function_result(
            "ui::timeline::Layers::can_pin",
            || json!({"input":{"tracks":self.rows.len(),"pinned_intervals":windows,"live":run.is_some()},"output":{"accepted":accepted}}),
        );
        accepted
    }

    pub fn edit(&mut self, action: &str, live: Option<&AccessRun>, cursor: Option<f64>) -> bool {
        let before = self.rows.len();
        let index = self.selected.filter(|i| *i < before);
        let changed = match action {
            "pin" if self.can_pin(live) => {
                if let Some(run) = live {
                    let swatch = (0..MAX_TRACKS).find(|id| !self.rows.iter().any(|r| r.swatch == *id)).unwrap_or_default();
                    self.rows.push(Layer { run: Arc::new(run.clone()), visible: true, swatch });
                    self.selected = Some(before);
                    self.detached = false;
                    true
                } else {
                    false
                }
            }
            "remove" if let Some(i) = index => {
                self.rows.remove(i);
                self.selected = None;
                self.live_hidden = false;
                true
            }
            "up" if let Some(i) = index
                && i > 0 =>
            {
                self.rows.swap(i, i - 1);
                self.selected = Some(i - 1);
                true
            }
            "down"
                if let Some(i) = index
                    && i + 1 < before =>
            {
                self.rows.swap(i, i + 1);
                self.selected = Some(i + 1);
                true
            }
            "solo" if self.solo || index.is_some() || (self.selected.is_none() && live.is_some()) => {
                if !self.solo && self.selected.is_none() {
                    self.selected = self.duplicate(live);
                }
                self.solo = !self.solo;
                true
            }
            "show_all" if self.solo || self.live_hidden || self.rows.iter().any(|row| !row.visible) => {
                self.solo = false;
                self.live_hidden = false;
                for row in &mut self.rows {
                    row.visible = true;
                }
                true
            }
            "visibility" => {
                if let Some(row) = index.and_then(|i| self.rows.get_mut(i)) {
                    row.visible = !row.visible;
                    true
                } else if live.is_some() {
                    self.live_hidden = !self.live_hidden;
                    true
                } else {
                    false
                }
            }
            "height" => {
                self.compact = !self.compact;
                true
            }
            "in" | "out" | "fit" => {
                let old = self.zoom;
                let span = 1.0 / f64::from(1_u32 << self.zoom);
                let center = cursor.filter(|f| (self.left..=self.left + span).contains(f)).unwrap_or(self.left + span * 0.5);
                self.zoom = match action {
                    "in" => (self.zoom + 1).min(stkcraft_scenario::timeline::MAX_ZOOM_POWER),
                    "out" => self.zoom.saturating_sub(1),
                    _ => 0,
                };
                if old != self.zoom {
                    let width = 1.0 / f64::from(1_u32 << self.zoom);
                    self.left = (center - width * 0.5).clamp(0.0, 1.0 - width);
                }
                old != self.zoom
            }
            _ => false,
        };
        if changed && matches!(action, "visibility" | "remove" | "pin") {
            self.solo = false;
        }
        if changed && matches!(action, "pin" | "remove") {
            self.chain = None;
            self.comparison = None;
            self.pair = None;
            self.schedule = Default::default();
            self.detail = None;
        }
        stkcraft_trace::function_result("ui::timeline::Layers::edit", || {
            let operation = match action {
                "pin" | "remove" | "up" | "down" | "visibility" | "solo" | "show_all" | "height" | "in" | "out" | "fit" => action,
                _ => "unknown",
            };
            json!({"input":{"action":operation,"tracks":before,"selected":index,"cursor":cursor},
                "output":{"changed":changed,"tracks":self.rows.len(),"paired":self.pair.is_some(),"schedule":self.schedule.applied.as_ref().map(|v|&v.data.digest),"solo":self.solo,"selected":self.selected,"zoom_power":self.zoom,"left":self.left},
                "error":(!changed).then_some("unavailable")})
        });
        changed
    }
}

impl TimelineState {
    pub(crate) fn follow_object(&mut self, name: &str, live: Option<&AccessRun>, revision: Option<&SceneRevision>) {
        let layers = &mut self.layers;
        layers.sync(revision);
        if layers.detail.take().is_some() {
            self.page = 0;
            self.active = None;
        }
        let relates = |r: &AccessRun| r.overlay.from == name || r.overlay.to == name;
        let unique_live = live.filter(|_| layers.duplicate(live).is_none());
        let candidates: Vec<_> = layers
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| relates(&row.run))
            .map(|(i, _)| Some(i))
            .chain(unique_live.filter(|r| relates(r)).map(|_| None))
            .collect();
        let prior = layers.selected;
        let prior_detached = layers.detached;
        if layers.detached || !candidates.contains(&prior) {
            layers.selected = if candidates.len() == 1 { candidates.first().copied().flatten() } else { None };
            layers.detached = candidates.len() != 1 && (!layers.rows.is_empty() || live.is_some());
        }
        if layers.detached {
            layers.solo = false;
        }
        self.notice = if layers.detached { Some(if candidates.is_empty() { "No matching track" } else { "Choose a track" }) } else { None };
        if prior != layers.selected || prior_detached != layers.detached {
            self.page = 0;
            self.active = None;
        }
        stkcraft_trace::function_result("ui::timeline::follow_object", || {
            json!({"input":{"pins":layers.rows.len(),"live":live.is_some(),"matches":candidates.len()},
            "output":{"selected":layers.selected,"detached":layers.detached}})
        });
    }

    /// Compare full results once at publication. Equivalent reruns and the
    /// displayed pin must have one identity even when their event lists are empty.
    pub(crate) fn bind_run(&self, mut live: AccessRun) -> AccessRun {
        let same = self.layers.rows.iter().find(|row| {
            let a = &row.run;
            a.overlay.from == live.overlay.from
                && a.overlay.to == live.overlay.to
                && a.constraints == live.constraints
                && a.revision == live.revision
                && a.overlay.windows == live.overlay.windows
                && a.events == live.events
        });
        if let Some(row) = same {
            live.events = Arc::clone(&row.run.events);
        }
        stkcraft_trace::function_result("ui::timeline::bind_run", || {
            json!({
                "input":{"windows":live.overlay.windows.len(),"events":live.events.len(),"time_scale":"TAI","pinned":self.layers.rows.len()},
                "output":{"reused":same.is_some()}
            })
        });
        live
    }
}

impl StkApp {
    /// The timeline chooses what is displayed and reported. Editing the
    /// next pair still operates on the live result, never the pinned copy.
    pub(crate) fn displayed_access(&self, engine: &Engine, drawing: bool) -> Option<&AccessRun> {
        let layers = &self.timeline.layers;
        let pinned = layers.selected.filter(|_| self.windows.timeline);
        let result = if self.windows.timeline && (layers.detached || layers.detail.is_some()) {
            None
        } else if let Some(i) = pinned {
            layers
                .rows
                .get(i)
                .filter(|row| (!drawing || layers.source_visible(Some(i))) && engine.scene_revision().as_ref() == Some(&row.run.revision))
                .map(|row| row.run.as_ref())
        } else if drawing && self.windows.timeline && !layers.source_visible(layers.duplicate(self.current_access(engine))) {
            None
        } else {
            self.current_access(engine)
        };
        stkcraft_trace::function_result("ui::displayed_access", || {
            json!({
                "input":{"pin":pinned,"drawing":drawing,"timeline":self.windows.timeline,"kernel_generation":engine.kernel_generation()},
                "output":{"windows":result.map(|r|r.overlay.windows.len())},"error":result.is_none().then_some("unavailable_or_hidden")
            })
        });
        result
    }

    pub(crate) fn timeline_command(&mut self, action: &str) -> bool {
        if matches!(action, "position" | "velocity") {
            let orbit = self.report_kind == "orbit";
            if orbit {
                self.orbit_velocity = action == "velocity";
            }
            stkcraft_trace::function_result(
                "ui::timeline_command",
                || json!({"input":{"orbit":orbit,"velocity":action=="velocity","frame":"ICRF"},"output":{"velocity":self.orbit_velocity},"error":!orbit}),
            );
            return orbit;
        }
        if matches!(self.panel_analysis.as_ref().map(|p| &p.intent), Some(AnalysisIntent::Timeline { .. })) {
            stkcraft_trace::function_result("ui::timeline_command", || json!({"input":{"replay":true},"error":"busy"}));
            return false;
        }
        let shared = self.engine.clone();
        let Some(engine) = shared.lock().ok() else {
            stkcraft_trace::function_result("ui::timeline_command", || json!({"input":{"engine":false},"error":"lock"}));
            return false;
        };
        let _scope = engine.debug_trace_scope();
        if matches!(
            action,
            "duration" | "first_intervals" | "last_intervals" | "keep_gaps_at_least" | "keep_gaps_at_most" | "apply_duration" | "clear_duration"
        ) {
            let layers = &mut self.timeline.layers;
            // The command palette can open the drawer before the first timeline frame.
            let revision = engine.scene_revision();
            if matches!(action, "duration" | "first_intervals" | "last_intervals" | "keep_gaps_at_least" | "keep_gaps_at_most")
                && layers.revision.is_none()
            {
                layers.sync(revision.as_ref());
            }
            let available = revision.is_some() && layers.revision == revision;
            let ok = available && layers.duration.change(action);
            if ok {
                self.windows.timeline = true;
                if matches!(action, "apply_duration" | "clear_duration") {
                    self.timeline.active = None;
                    self.timeline.page = 0;
                    self.timeline.range_error = false;
                    self.timeline.transport_error = false;
                    layers.drag_mark = None;
                    layers.drag_origin = None;
                }
            }
            stkcraft_trace::function_result("ui::timeline_command", || {
                json!({
                    "input":{"duration_action":action,"time_scale":"TAI","current":available},
                    "output":{"open":layers.duration.open,"filtered":layers.duration.applied.is_some()},"error":!ok
                })
            });
            return ok;
        }
        if action == "bounds" {
            // Re-resolve the current track here. Palette and keyboard commands
            // can arrive after the last frame or after an external scene edit.
            let layers = &self.timeline.layers;
            let active = if let Some(op) = layers.detail {
                layers
                    .comparison
                    .as_ref()
                    .filter(|_| layers.revision.as_ref() == engine.scene_revision().as_ref())
                    .and_then(|report| op.series(report, layers.pair.as_deref()))
                    .and_then(|s| duration::Projection::new(layers.duration.applied, &s.windows, &s.spans).at(engine.minutes, true))
            } else {
                self.displayed_access(&engine, false).and_then(|run| {
                    let proof = run.evidence.as_ref()?;
                    let hit = duration::Projection::new(layers.duration.applied, &run.overlay.windows, &run.spans).at(engine.minutes, false)?;
                    proof.events().get(hit.1)?;
                    Some(hit)
                })
            };
            if let Some((rank, _)) = active.filter(|_| self.windows.timeline) {
                self.timeline.page = rank / ROWS;
                self.timeline.bounds_open = !self.timeline.bounds_open;
                self.timeline.reveal_bounds = self.timeline.bounds_open;
            }
            let ok = active.is_some() && self.windows.timeline;
            stkcraft_trace::function_result("ui::timeline_command", || {
                json!({"input":{"action":"bounds","time_scale":"TAI","minutes":engine.minutes,"window":active,"combined":layers.detail.is_some(),"pair":layers.pair.as_ref().map(|p|&p.digest)},
                    "output":{"changed":ok,"open":self.timeline.bounds_open},"error":(!ok).then_some("no_current_window")})
            });
            return ok;
        }
        let mut layers = std::mem::take(&mut self.timeline.layers);
        let revision = engine.scene_revision();
        let looping = layers.marks.looping;
        if layers.sync(revision.as_ref()) && looping {
            self.playing = false;
        }
        let cursor = engine.scenario.as_ref().and_then(|scene| Timeline::project(scene, engine.minutes, &[])).and_then(|v| v.cursor);
        let live = self.current_access(&engine);
        let navigation = matches!(action, "next" | "previous");
        let changed = if navigation {
            let pinned = layers.rows.len();
            let total = pinned + usize::from(live.is_some() && layers.duplicate(live).is_none());
            if total == 0 || !self.windows.timeline {
                false
            } else {
                let old = layers.selected.unwrap_or(pinned).min(total - 1);
                let next = match (layers.detached, action) {
                    (true, "next") => 0,
                    (true, _) => total - 1,
                    (false, "next") => (old + 1) % total,
                    _ => (old + total - 1) % total,
                };
                layers.selected = (next < pinned).then_some(next);
                layers.detail = None;
                layers.detached = false;
                true
            }
        } else if action == "focus" && self.windows.timeline {
            layers
                .clip(live, engine.minutes)
                .zip(engine.scenario.as_ref().and_then(|s| s.analysis_minutes().ok()))
                .is_some_and(|(span, bounds)| layers.frame_span(span, bounds))
        } else if (layers.detached || layers.detail.is_some()) && matches!(action, "visibility" | "solo" | "remove" | "up" | "down") {
            false
        } else {
            layers.edit(action, live, cursor)
        };
        stkcraft_trace::function_result("ui::timeline_command", || {
            json!({"input":{"scenario":revision.is_some(),"time_scale":"TAI","minutes":engine.minutes,"focus":action=="focus"},
                "output":{"changed":changed,"tracks":layers.rows.len(),"zoom_power":layers.zoom,"left":layers.left},"error":(!changed).then_some("unavailable")})
        });
        self.timeline.layers = layers;
        if changed {
            if !self.timeline.layers.detached {
                self.timeline.notice = None;
            }
            self.windows.timeline = true;
            self.timeline.active = None;
            self.timeline.page = 0;
            if navigation || action == "pin" {
                self.track_endpoint(&engine, false);
            } else if action == "remove"
                && let Some(scene) = engine.scenario.as_ref()
                && let Some(selected) = self.selection_name(scene).map(str::to_owned)
            {
                // Unpinning must not silently link an unrelated live run.
                let mut timeline = std::mem::take(&mut self.timeline);
                timeline.follow_object(&selected, self.current_access(&engine), revision.as_ref());
                self.timeline = timeline;
            }
        }
        changed
    }

    pub(crate) fn track_endpoint(&mut self, e: &Engine, destination: bool) -> bool {
        let id = (|| {
            let s = e.scenario.as_ref()?;
            let run = self.displayed_access(e, false)?;
            let object = s.object(if destination { &run.overlay.to } else { &run.overlay.from })?;
            self.interrupt_track_update(object.name());
            self.remember_object(s, object);
            Some(object.id())
        })();
        stkcraft_trace::function_result("ui::timeline::track_endpoint", || {
            json!({"input":{"destination":destination,"open":self.windows.timeline},
            "output":{"object_id":id},"error":id.is_none()})
        });
        id.is_some()
    }
}
