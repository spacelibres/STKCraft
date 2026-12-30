//! Named project definitions and atomic replay of their current access results.
use super::*;
use layers::{Layer, Layers};
use stkcraft_engine::EngineError;
use stkcraft_scenario::timeline::{TimelineTrack, TimelineView};
use stkcraft_trace::function_result;

impl TimelineState {
    pub(super) fn view_editor(&mut self, ui: &mut egui::Ui, scene: &Scenario, lang: Language, idle: bool) -> Option<&'static str> {
        let views = scene.timeline_views();
        let chains = scene.chains();
        let mut command = None;
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(idle && (!views.is_empty() || !chains.is_empty()), |ui| {
                ui.menu_button(lang.t("Saved views"), |ui| {
                    for chain in chains {
                        let title = format!("{} · {}", lang.t("Chain"), chain.name);
                        if ui.selectable_label(self.view_name == chain.name, title).clicked() {
                            self.view_name.clone_from(&chain.name);
                            self.view_status.clear();
                            ui.close();
                        }
                    }
                    for view in views {
                        let title = format!("{}  ·  {}", view.name, view.tracks.len());
                        if ui.selectable_label(self.view_name == view.name, title).clicked() {
                            self.view_name.clone_from(&view.name);
                            self.view_status.clear();
                            ui.close();
                        }
                    }
                });
            });
            let field = egui::TextEdit::singleline(&mut self.view_name)
                .desired_width(163.0)
                .char_limit(stkcraft_scenario::MAX_OBJECT_NAME_CHARS)
                .hint_text(lang.t("View name"));
            if ui.add_enabled(idle, field).changed() {
                self.view_status.clear();
            }
            let known = views.iter().any(|v| v.name == self.view_name);
            let chain = chains.iter().any(|c| c.name == self.view_name);
            let valid = stkcraft_scenario::validate_object_name(&self.view_name).is_ok();
            for (icon, enabled, label, id) in [
                (Icon::Refresh, known, "Recompute view", "ui.timeline.replay"),
                (Icon::Save, !self.layers.rows.is_empty() && valid, if known { "Update view" } else { "Save view" }, "ui.timeline.save"),
                (Icon::Delete, known, "Delete view", "ui.timeline.delete"),
                (Icon::Link, !self.layers.rows.is_empty() && valid, if chain { "Update chain" } else { "Save chain" }, "ui.timeline.chain_save"),
                (Icon::Access, chain, "Compute chain", "ui.timeline.chain_run"),
            ] {
                if tool(ui, icon, lang.t(label), enabled && idle, false).clicked() {
                    command = Some(id);
                }
            }
            if !self.view_status.is_empty() {
                ui.label(&self.view_status);
            } else if let Some((name, series)) = &self.layers.chain
                && name == &self.view_name
            {
                ui.monospace(format!("{} · {} · {:.3} s", lang.t("Chain"), series.windows.len(), series.total_seconds));
            } else if idle && self.layers.rows.is_empty() && !known && !chain {
                ui.label(lang.t("Pin a track to save a view"));
            }
        });
        function_result(
            "ui::timeline::view_editor",
            || json!({"input":{"views":views.len(),"idle":idle,"pins":self.layers.rows.len()},"output":{"command":command}}),
        );
        command
    }

    fn capture(&self, engine: &Engine) -> Result<TimelineView, EngineError> {
        let result = (|| {
            let scene = engine.require_scenario()?;
            let revision = engine.scene_revision().ok_or(EngineError::StaleAnalysis)?;
            let mut tracks = Vec::new();
            for row in &self.layers.rows {
                if row.run.revision != revision {
                    return Err(EngineError::StaleAnalysis);
                }
                let overlay = &row.run.overlay;
                tracks.push(TimelineTrack {
                    from_id: scene.object(&overlay.from).ok_or(EngineError::StaleAnalysis)?.id(),
                    to_id: scene.object(&overlay.to).ok_or(EngineError::StaleAnalysis)?.id(),
                    filters: row.run.filters,
                    visible: row.visible,
                    swatch: row.swatch,
                });
            }
            Ok(TimelineView {
                name: self.view_name.clone(),
                tracks,
                selected: self.layers.selected.unwrap_or_default(),
                left: self.layers.left,
                zoom_power: self.layers.zoom,
                compact: self.layers.compact,
            })
        })();
        function_result(
            "ui::timeline::capture",
            || json!({"input":{"rows":self.layers.rows.len(),"name_bytes":self.view_name.len()},"output":{"selected":self.layers.selected,"zoom_power":self.layers.zoom},"error":result.is_err()}),
        );
        result
    }
}

impl StkApp {
    /// Open a stored chain in the floating editor and start the normal background
    /// computation. A true result only acknowledges submission.
    pub fn open_chain(&mut self, name: &str) -> bool {
        let submitted = if self.panel_analysis.is_some() || self.startup_analysis.is_some() || stkcraft_scenario::validate_object_name(name).is_err()
        {
            false
        } else {
            let previous = std::mem::replace(&mut self.timeline.view_name, name.to_owned());
            let ok = self.view_command("chain_run");
            if !ok {
                self.timeline.view_name = previous;
            }
            ok
        };
        function_result("ui::StkApp::open_chain", || json!({"input":{"name_bytes":name.len()},"output":{"submitted":submitted},"error":!submitted}));
        submitted
    }

    pub(crate) fn view_command(&mut self, action: &str) -> bool {
        self.windows.timeline = true;
        let result = (|| {
            let mut e = self.engine.lock().map_err(|_| EngineError::AnalysisWorker)?;
            let _trace = e.debug_trace_scope();
            if action == "views" {
                self.timeline.views_open = !self.timeline.views_open;
                if self.timeline.views_open
                    && self.timeline.view_name.is_empty()
                    && let Some(first) = e.require_scenario()?.timeline_views().first()
                {
                    self.timeline.view_name.clone_from(&first.name);
                }
                return Ok(());
            }
            self.timeline.views_open = true;
            if self.panel_analysis.is_some() || self.startup_analysis.is_some() {
                return Err(EngineError::AnalysisBusy);
            }
            let name = self.timeline.view_name.clone();
            let params = json!({"name":name});
            match action {
                "chain_save" => {
                    let view = self.timeline.capture(&e)?;
                    let definition = stkcraft_scenario::chain::ChainDefinition::from_tracks(&view.tracks)?;
                    let id = if matches!(e.require_scenario()?.object(&name), Some(stkcraft_scenario::ObjectRef::Chain(_))) {
                        "chain.set"
                    } else {
                        "object.create.chain"
                    };
                    e.execute(id, &json!({"name":name,"definition":definition}))?;
                    self.dirty = true;
                    self.timeline.view_status = self.language.t("Save the project to keep changes").into();
                }
                "save" => {
                    let view = self.timeline.capture(&e)?;
                    e.execute("timeline.set", &json!({"view":view}))?;
                    self.dirty = true;
                    self.timeline.view_status = self.language.t("Save the project to keep changes").into();
                }
                "delete" => {
                    e.execute("timeline.remove", &params)?;
                    self.dirty = true;
                    self.timeline.view_name.clear();
                    self.timeline.view_status = self.language.t("Save the project to keep changes").into();
                }
                "replay" | "chain_run" => {
                    let job = e.start_analysis(if action == "chain_run" { "chain.access" } else { "timeline.compute" }, params)?;
                    self.panel_analysis = Some(PanelAnalysis { job, intent: AnalysisIntent::Timeline { name }, stopping: None });
                    self.timeline.view_status.clear();
                }
                _ => return Err(EngineError::StaleAnalysis),
            }
            Ok(())
        })();
        function_result("ui::timeline::view_command", || {
            json!({"input":{"save":action=="save","delete":action=="delete","replay":action=="replay","chain_run":action=="chain_run","chain_save":action=="chain_save","name_bytes":self.timeline.view_name.len()},
            "output":{"pending":self.panel_analysis.is_some(),"dirty":self.dirty,"open":self.timeline.views_open},"error":result.is_err()})
        });
        if let Err(error) = result {
            self.timeline.view_status = error.to_string();
            return false;
        }
        true
    }

    /// Recheck under the publish lock. A remote edit can arrive between the
    /// mailbox poll and this call. No row from a failed batch is installed.
    pub(crate) fn finish_timeline_view(&mut self, result: Result<(serde_json::Value, SceneRevision), EngineError>) {
        let name_bytes = self.timeline.view_name.len();
        let applied = (|| {
            let (mut value, revision) = result?;
            let shared = self.engine.clone();
            let e = shared.lock().map_err(|_| EngineError::AnalysisWorker)?;
            let scene = e.require_scenario()?;
            let projected;
            let mut summary = None;
            let view = if let Some(report) = value.get("chain") {
                let Some(stkcraft_scenario::ObjectRef::Chain(c)) = scene.object(&self.timeline.view_name) else {
                    return Err(EngineError::StaleAnalysis);
                };
                if report["objectId"] != c.object_id || report["definition"] != json!(c.definition) {
                    return Err(EngineError::StaleAnalysis);
                }
                let windows = stkcraft_engine::intervals::windows_from_result(&report["complete"]).ok_or(EngineError::AnalysisWorker)?;
                let series = stkcraft_engine::intervals::Series::from_windows(windows)?;
                if stkcraft_engine::intervals::series_json(&series) != report["complete"] {
                    return Err(EngineError::AnalysisWorker);
                }
                summary = Some((c.name.clone(), series));
                projected = c.timeline()?;
                &projected
            } else {
                scene.timeline_views().iter().find(|v| v.name == self.timeline.view_name).ok_or(EngineError::StaleAnalysis)?
            };
            if e.scene_revision().as_ref() != Some(&revision) || value.get("view") != Some(&json!(view)) {
                return Err(EngineError::StaleAnalysis);
            }
            let results = value
                .get_mut("tracks")
                .and_then(serde_json::Value::as_array_mut)
                .filter(|v| v.len() == view.tracks.len())
                .ok_or(EngineError::AnalysisWorker)?;
            let mut rows = Vec::new();
            for (track, output) in view.tracks.iter().zip(results) {
                let endpoint = |key: &str, id: u32| {
                    output
                        .get(key)
                        .and_then(serde_json::Value::as_str)
                        .filter(|name| scene.object(name).is_some_and(|o| o.id() == id))
                        .map(str::to_string)
                        .ok_or(EngineError::StaleAnalysis)
                };
                let run = AccessRun::from_result(
                    endpoint("from", track.from_id)?,
                    endpoint("to", track.to_id)?,
                    track.filters,
                    revision.clone(),
                    output.take(),
                )
                .filter(|run| run.evidence.as_ref().is_some_and(|p| p.matches_source(scene, &run.overlay.from, &run.overlay.to)))
                .ok_or(EngineError::AnalysisWorker)?;
                rows.push(Layer { run: Arc::new(run), visible: track.visible, swatch: track.swatch });
            }
            let last_cursor = Timeline::project(scene, e.minutes, &[]).and_then(|axis| axis.cursor);
            let selected =
                if summary.is_some() { scene.object(&view.name) } else { view.tracks.get(view.selected).and_then(|t| scene.object_by_id(t.from_id)) }
                    .ok_or(EngineError::StaleAnalysis)?;
            if summary.is_some() {
                self.windows.inspector = true;
                self.windows.expanded = true;
                self.active_tab = RightTab::Properties;
            }
            self.remember_object(scene, selected);
            self.timeline.stop_range_loop(&mut self.playing);
            self.timeline.range_error = false;
            self.timeline.layers = Layers {
                chain: summary,
                rows,
                selected: Some(view.selected),
                revision: Some(revision),
                zoom: view.zoom_power,
                left: view.left,
                compact: view.compact || view.tracks.len() >= 4 && value.get("chain").is_some(),
                last_cursor,
                ..Default::default()
            };
            self.timeline.page = 0;
            self.timeline.active = None;
            self.timeline.expired = false;
            self.timeline.notice = None;
            self.timeline.view_status = if self.timeline.layers.chain.is_some() { String::new() } else { self.language.t("View recomputed").into() };
            self.access_run = None;
            self.access_status = self.language.t("Access: not computed").into();
            self.access_page = 0;
            Ok(())
        })();
        function_result("ui::timeline::finish_timeline_view", || {
            json!({"input":{"name_bytes":name_bytes,"time_scale":"TAI","frame":"ECEF"},
            "output":{"published":applied.is_ok(),"startup_interval_command":self.timeline.startup_intervals,"startup_aer":self.timeline.startup_aer,"aer_mode":format!("{:?}",self.aer_mode),"rows":self.timeline.layers.rows.len(),"selected":self.timeline.layers.selected},"error":applied.is_err()})
        });
        let start = std::mem::take(&mut self.timeline.startup_intervals);
        let aer = std::mem::take(&mut self.timeline.startup_aer);
        let orbit = std::mem::take(&mut self.timeline.startup_orbit);
        let report = std::mem::take(&mut self.timeline.startup_report);
        if let Err(error) = applied {
            self.timeline.view_status = error.to_string();
        } else {
            if start.is_some() || aer || orbit || report {
                self.timeline.views_open = false;
                self.run_command(if report {
                    "ui.timeline.report"
                } else if orbit {
                    "ui.timeline.orbit"
                } else if aer && self.aer_mode == AerMode::Summary {
                    "ui.timeline.aer_summary"
                } else if aer && self.aer_mode == AerMode::Rates {
                    "ui.timeline.aer_rates"
                } else if aer {
                    "ui.timeline.aer"
                } else {
                    start.unwrap_or("ui.timeline.gaps")
                });
            }
            self.clear_stale_preview();
        }
    }
}
