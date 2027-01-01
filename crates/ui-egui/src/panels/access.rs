//! Access computation, overlay and panel.

use crate::*;

use stkcraft_scenario::timeline::TrackFilters;

#[cfg(not(target_arch = "wasm32"))]
mod interval_file;

impl AccessRun {
    pub(crate) fn from_result(
        from: String,
        to: String,
        filters: TrackFilters,
        revision: stkcraft_engine::SceneRevision,
        mut result: serde_json::Value,
    ) -> Option<Self> {
        let run = (|| {
            let evidence = stkcraft_engine::intervals::evidence(&result, &revision);
            // Only a bare windows list can represent an unverified overlay.
            // A damaged solver reply must not bypass linked report checks.
            if evidence.is_some() {
                if result.get("from")?.as_str()? != from
                    || result.get("to")?.as_str()? != to
                    || !filters.matches_access_context(result.get("stateContext")?)
                {
                    return None;
                }
            } else if result.as_object()?.len() != 1 {
                return None;
            }
            let windows = stkcraft_engine::intervals::windows_from_result(&result)?;
            // Preserve individual episodes and use the same tick sums as
            // timeline comparisons. An empty selection has positive zero.
            let series = stkcraft_engine::intervals::Series::from_windows(windows).ok()?;
            let duration_minutes = series.total_ns as f64 / 60e9;
            let windows = series.windows;
            let constraints = filters.constraints();
            let color = Tokens::get().hover;
            // Missing explanations must never shift onto an adjacent interval.
            let events = result
                .pointer_mut("/stateContext/access/events")
                .and_then(serde_json::Value::as_array_mut)
                .filter(|v| v.len() == windows.len())
                .map(std::mem::take)
                .unwrap_or_default();
            Some(Self {
                evidence,
                events: Arc::new(events),
                spans: Arc::new(series.spans),
                revision,
                filters: filters.clone(),
                constraints,
                duration_minutes,
                overlay: AccessOverlay { from, to, windows, color: [color.r(), color.g(), color.b()] },
            })
        })();
        stkcraft_trace::function_result("ui::AccessRun::from_result", || {
            json!({"input":{"time_scale":"TAI","frame":"ECEF","filters":filters,
            "rows":result.get("windows").and_then(serde_json::Value::as_array).map(Vec::len)},
            "output":run.as_ref().map(|v|json!({"context_sha256":v.evidence.as_ref().map(|proof|proof.context_sha256()),"intervals":v.overlay.windows.len(),"duration_minutes":v.duration_minutes,"tai_spans":v.spans.len(),"events":v.events.len(),"kernel_set":v.revision.kernel_set_sha256(),"eop":v.revision.eop_sha256()})),
            "error":run.is_none()})
        });
        run
    }
}

impl StkApp {
    pub(crate) fn track_filters(&self) -> TrackFilters {
        let filters = TrackFilters {
            temporal: self.access_temporal.clone(),
            min_elevation_deg: self.access_min_elevation_on.then_some(self.access_min_elevation),
            range_km: self.access_range_on.then_some([self.access_range_min, self.access_range_max]),
            min_range_rate_km_s: self.rate_min_on.then_some(self.rate_min_km_s),
            max_range_rate_km_s: self.rate_max_on.then_some(self.rate_max_km_s),
            los: self.access_los,
            lighting: self.access_lighting.active().then_some(self.access_lighting),
            from_azimuth_deg: self.from_azimuth_deg,
            to_azimuth_deg: self.to_azimuth_deg,
            cone_half_angle_deg: self.access_cone_on.then_some(self.access_cone_half),
            rect_half_angles_deg: self.access_rect_on.then_some([self.access_rect_width, self.access_rect_height]),
            tracking: self.access_tracking,
        };
        stkcraft_trace::function_result("ui::track_filters", || {
            json!({"input":{"elevation":self.access_min_elevation_on,"range":self.access_range_on,"rate_min":self.rate_min_on,"rate_max":self.rate_max_on,
            "cone":self.access_cone_on,"rect":self.access_rect_on},"output":filters})
        });
        filters
    }

    pub(crate) fn access_constraints(&self) -> Vec<serde_json::Value> {
        let constraints = self.track_filters().constraints();
        stkcraft_trace::function_result("ui::access_constraints", || {
            json!({
                "input":{"elevation":self.access_min_elevation_on,"range":self.access_range_on,"rate_min":self.rate_min_on,"rate_max":self.rate_max_on,"los":self.access_los,
                    "cone":self.access_cone_on,"rect":self.access_rect_on,"tracking":self.access_tracking},
                "output":{"enabled":constraints.len()}
            })
        });
        constraints
    }

    /// Check under the same lock as the view or export. Never relabel old
    /// intervals with a new pair or fall back to unconstrained access.
    pub(crate) fn current_access(&self, engine: &Engine) -> Option<&AccessRun> {
        let run = self.access_run.as_ref().filter(|run| {
            self.access_from.as_ref() == Some(&run.overlay.from)
                && self.access_to.as_ref() == Some(&run.overlay.to)
                && run.constraints == self.access_constraints()
                && engine.scene_revision().as_ref() == Some(&run.revision)
        });
        stkcraft_trace::function_result("ui::current_access", || {
            json!({
                "input":{"computed":self.access_run.is_some(),"kernel_generation":engine.kernel_generation()},
                "output":{"current":run.is_some(),"windows":run.map(|r| r.overlay.windows.len())}
            })
        });
        run
    }

    pub(crate) fn access_overlay(&self, engine: &Engine) -> Option<&AccessOverlay> {
        // A focused leg need not belong to any end-to-end path. Never
        // substitute it in a chain gap, or when the overlay is disabled.
        let overlay = if self.timeline.has_chain() {
            None
        } else {
            self.displayed_access(engine, true).map(|run| &run.overlay).filter(|overlay| !overlay.windows.is_empty())
        };
        stkcraft_trace::function_result("ui::access_overlay", || {
            json!({
                "input":{"computed":self.access_run.is_some()},"output":{"available":overlay.is_some()}
            })
        });
        overlay
    }

    /// Keep the full window list in the result. A frame only needs two
    /// endpoint identifiers and the colour of the active line.
    pub(crate) fn active_access(&self, engine: &Engine) -> Option<(String, String, [u8; 3])> {
        let line = self
            .access_overlay(engine)
            .filter(|a| !self.hidden.contains(&a.from) && !self.hidden.contains(&a.to) && a.active_at(engine.minutes))
            .map(|a| (a.from.clone(), a.to.clone(), a.color));
        stkcraft_trace::function_result("ui::active_access", || {
            json!({
                "input":{"minutes":engine.minutes,"time_scale":"TAI","hidden":self.hidden.len()},
                "output":{"active":line.is_some()}
            })
        });
        line
    }

    pub(crate) fn compute_access(&mut self, from: &str, to: &str) {
        self.access_run = None;
        self.timeline.begin_run();
        self.access_page = 0;
        if matches!(self.report_kind.as_str(), "access" | "aer") && self.report_use_access {
            self.report_preview = None;
            self.report_content.clear();
            self.report_status = self.language.t("Report: idle").into();
        }
        let Ok(engine) = self.engine.lock() else {
            self.access_status = self.language.t("Access: not computed").into();
            stkcraft_trace::function_result("ui::compute_access", || json!({"input":{"engine":false},"error":"lock"}));
            return;
        };
        let _trace = engine.debug_trace_scope();
        let constraints = self.access_constraints();
        let params = json!({"from":from,"to":to,"constraints":constraints});
        // A remote edit can land between the last job and this submission.
        let selection = self.access_from.as_deref() == Some(from)
            && self.access_to.as_deref() == Some(to)
            && self.timeline.batch.as_ref().is_none_or(|b| engine.scene_revision().as_ref() == Some(&b.revision));
        let result = if selection { engine.start_analysis("access.compute", params) } else { Err(stkcraft_engine::EngineError::StaleAnalysis) };
        stkcraft_trace::function_result("ui::compute_access", || {
            let sampling = engine.scenario.as_ref().map(|s| s.access);
            json!({"input":{"constraints":constraints.len(),"time_scale":"TAI","frame":"ECEF","selection_matches":selection,
                "kernel_generation":engine.kernel_generation(),"step_s":sampling.map(|v|v.step_seconds),"tolerance_s":sampling.map(|v|v.tolerance_seconds)},
                "output":{"submitted":result.is_ok()},"error":result.is_err()})
        });
        match result {
            Ok(job) => {
                let intent = AnalysisIntent::Access {
                    from: from.into(),
                    to: to.into(),
                    constraints,
                    sampling: self.access_draft.as_ref().map(|(_, value)| *value),
                };
                self.panel_analysis = Some(PanelAnalysis { job, intent, stopping: None });
                self.access_status.clear();
            }
            Err(err) => self.access_status = format!("{}: {err}", self.language.t("Access")),
        }
    }

    pub(crate) fn finish_access(
        &mut self,
        from: String,
        to: String,
        constraints: Vec<serde_json::Value>,
        result: Result<(serde_json::Value, stkcraft_engine::SceneRevision), stkcraft_engine::EngineError>,
    ) {
        let input = result.as_ref().ok().map(|(v, _)| {
            ["stepSeconds", "toleranceSeconds", "startMinutes", "stopMinutes"].map(|key| v.get(key).and_then(serde_json::Value::as_f64))
        });
        let error = (|| match result {
            Ok((result, revision)) => {
                let filters = self.track_filters();
                let Some(run) = AccessRun::from_result(from, to, filters, revision, result).filter(|run| run.constraints == constraints) else {
                    self.access_status = self.language.t("Access: not computed").into();
                    return Some("invalid_track");
                };
                if let Some(proof) = &run.evidence
                    && !self.engine.lock().is_ok_and(|e| {
                        e.scene_revision().as_ref() == Some(&run.revision)
                            && e.scenario.as_ref().is_some_and(|scene| proof.matches_source(scene, &run.overlay.from, &run.overlay.to))
                    })
                {
                    self.access_status = self.language.t("Access changed. Recompute.").into();
                    return Some("stale_source");
                }
                self.access_status = format!("{}: {} {}", self.language.t("Access"), run.overlay.windows.len(), self.language.t("window(s)"));
                self.timeline.expired = false;
                self.access_run = Some(self.timeline.bind_run(run));
                None
            }
            Err(err) => {
                self.access_status = format!("{}: {err}", self.language.t("Access"));
                Some("engine_error")
            }
        })();
        stkcraft_trace::function_result("ui::finish_access", || {
            let [step, tol, start, stop] = input.unwrap_or_default();
            json!({
                "input":{"constraints":constraints.len(),"time_scale":"TAI","frame":"ECEF","sampling":"scenario",
                 "step_s":step,"tolerance_s":tol,"start_minutes":start,"stop_minutes":stop},
                "output":self.access_run.as_ref().filter(|_|error.is_none()).map(|r|json!({
                    "kernel_set":r.revision.kernel_set_sha256(),"eop":r.revision.eop_sha256(),
                    "context_sha256":r.evidence.as_ref().map(|p|p.context_sha256()),
                    "windows":r.overlay.windows.len(),"events":r.events.len(),"duration_minutes":r.duration_minutes})),
                "error":error
            })
        });
    }

    pub(crate) fn draw_access(&mut self, ui: &mut egui::Ui) {
        let Ok(mut engine) = self.engine.lock() else {
            stkcraft_trace::function_result("ui::draw_access", || json!({"input":{"engine":false},"error":"lock"}));
            return;
        };
        let Some(scenario) = &engine.scenario else {
            ui.label(self.language.t("No scenario"));
            stkcraft_trace::function_result("ui::draw_access", || json!({"input":{"engine":true},"error":"no_scenario"}));
            return;
        };
        let names: Vec<_> = scenario
            .satellites
            .iter()
            .map(|o| &o.name)
            .chain(scenario.facilities.iter().map(|o| &o.name))
            .chain(scenario.targets.iter().map(|o| &o.name))
            .chain(scenario.sensors.iter().map(|o| &o.name))
            .collect();
        if self.access_from.as_ref().is_none_or(|n| !names.contains(&n)) {
            self.access_from = scenario
                .facilities
                .first()
                .map(|o| &o.name)
                .or_else(|| scenario.targets.first().map(|o| &o.name))
                .or_else(|| names.iter().copied().find(|name| Some(*name) != self.access_to.as_ref()))
                .or_else(|| names.first().copied())
                .cloned();
        }
        if self.access_to.as_ref().is_none_or(|n| !names.contains(&n)) {
            self.access_to = names.iter().copied().find(|n| Some(*n) != self.access_from.as_ref()).cloned();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(self.language.t("From"));
            let mut from = self.access_from.clone();
            egui::ComboBox::from_id_salt("access-from").selected_text(from.clone().unwrap_or_else(|| "—".to_string())).show_ui(ui, |ui| {
                for &name in &names {
                    ui.selectable_value(&mut from, Some(name.clone()), name);
                }
            });
            self.access_from = from;
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(self.language.t("To"));
            let mut to = self.access_to.clone();
            egui::ComboBox::from_id_salt("access-to").selected_text(to.clone().unwrap_or_else(|| "—".to_string())).show_ui(ui, |ui| {
                for &name in &names {
                    ui.selectable_value(&mut to, Some(name.clone()), name);
                }
            });
            self.access_to = to;
        });
        use stkcraft_scenario::AccessSettings;
        let header = format!(
            "{} {} s   ·   {} {} s",
            self.language.t("Step"),
            scenario.access.step_seconds,
            self.language.t("Tolerance"),
            scenario.access.tolerance_seconds
        );
        // The values in the header are always the applied values. Keep edits local
        // until one undoable command, and discard them on external scene changes.
        let previous = self.access_draft.take();
        let mut apply = None;
        egui::CollapsingHeader::new(header).id_salt("access-sampling").show(ui, |ui| {
            let Some(revision) = engine.scene_revision() else {
                return;
            };
            let mut values = previous.filter(|(id, _)| *id == revision).map_or(scenario.access, |(_, v)| v);
            ui.horizontal_wrapped(|ui| {
                ui.label(self.language.t("Step"));
                ui.add(
                    egui::DragValue::new(&mut values.step_seconds)
                        .speed(0.5)
                        .range(AccessSettings::MIN_STEP_SECONDS..=AccessSettings::MAX_STEP_SECONDS)
                        .suffix(" s"),
                );
                ui.label(self.language.t("Tolerance"));
                ui.add(
                    egui::DragValue::new(&mut values.tolerance_seconds)
                        .speed(0.01)
                        .range(AccessSettings::MIN_TOLERANCE_SECONDS..=AccessSettings::MAX_TOLERANCE_SECONDS)
                        .suffix(" s"),
                );
            });
            ui.label(self.language.t("A coarse step can miss short windows. Tolerance only refines detected boundaries."));
            let valid = values.validate().is_ok();
            if !valid {
                ui.colored_label(Tokens::get().warn, format!("{} ≤ {}", self.language.t("Tolerance"), self.language.t("Step")));
            }
            if tool(ui, Icon::Apply, self.language.t("Apply sampling"), valid && values != scenario.access, false).clicked() {
                apply = Some(values);
            } else if values != scenario.access {
                self.access_draft = Some((revision, values));
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.access_min_elevation_on, self.language.t("min elevation"));
            ui.add(egui::DragValue::new(&mut self.access_min_elevation).speed(0.5).suffix(" deg"));
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.access_range_on, self.language.t("range"));
            ui.add(egui::DragValue::new(&mut self.access_range_min).speed(10.0).prefix("min ").suffix(" km"));
            ui.add(egui::DragValue::new(&mut self.access_range_max).speed(10.0).prefix("max ").suffix(" km"));
        });
        ui.label(self.language.t("Range rate"));
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.rate_min_on, self.language.t("Lower bound"));
            ui.add_enabled(self.rate_min_on, egui::DragValue::new(&mut self.rate_min_km_s).speed(0.01).max_decimals(9).suffix(" km/s"));
            ui.checkbox(&mut self.rate_max_on, self.language.t("Upper bound"));
            ui.add_enabled(self.rate_max_on, egui::DragValue::new(&mut self.rate_max_km_s).speed(0.01).max_decimals(9).suffix(" km/s"));
        });
        let valid_rate = !(self.rate_min_on && self.rate_max_on && self.rate_min_km_s > self.rate_max_km_s);
        if !valid_rate {
            ui.colored_label(Tokens::get().warn, self.language.t("Lower bound exceeds upper bound"));
        } else if self.rate_min_on || self.rate_max_on {
            ui.weak(self.language.t("Negative when approaching, positive when receding"));
        }
        ui.checkbox(&mut self.access_los, self.language.t("line of sight (Earth occultation)"));
        ui.horizontal_wrapped(|ui| {
            use stkcraft_scenario::timeline::{LightingCondition, SunSource};
            let lang = self.language;
            let light = &mut self.access_lighting;
            let names = [lang.t("Sunlight"), lang.t("Penumbra"), lang.t("Umbra")];
            for (key, value) in [("From", &mut light.from), ("To", &mut light.to)] {
                egui::ComboBox::from_id_salt(("access_lighting", key))
                    .width(74.)
                    .selected_text(value.map_or_else(|| format!("{} · —", lang.t(key)), |v| v.caption(names)))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(value, None, "—");
                        for phase in LightingCondition::ALL {
                            ui.selectable_value(value, Some(phase), phase.caption(names));
                        }
                    })
                    .response
                    .on_hover_text(format!("{} · {}", lang.t(key), lang.t("Satellite lighting")));
            }
            if tool(ui, Icon::Sun, "DE440s · naif0012.tls", true, light.sun_source == SunSource::De440s).clicked() {
                light.sun_source = SunSource::De440s;
            }
            if tool(ui, Icon::Warning, lang.t("Low precision lighting preview"), true, light.sun_source == SunSource::AnalyticPreview).clicked() {
                light.sun_source = SunSource::AnalyticPreview;
            }
        });
        let lang = self.language;
        let ground = |name: Option<&str>| {
            use stkcraft_scenario::ObjectRef;
            let object = name.and_then(|s| scenario.object(s));
            let host = match object {
                Some(ObjectRef::Sensor(s)) => scenario.bound_sensor_links(s).ok().map(|links| links.parent),
                other => other,
            };
            matches!(host, Some(ObjectRef::Facility(_) | ObjectRef::Target(_)))
        };
        let site_from = ground(self.access_from.as_deref());
        let site_to = ground(self.access_to.as_deref());
        #[cfg(not(target_arch = "wasm32"))]
        let mut import_row = None;
        let mut copy_intervals = None;
        ui.collapsing(lang.t("Time constraints"), |ui| {
            use stkcraft_scenario::timeline::{
                MAX_FILTERS, MAX_LIST,
                TemporalEndpoint::{From, To},
                TemporalFilter::{Duration, Intervals},
                WindowAction::{Exclude, Include},
            };
            let Ok((start, end)) = scenario.analysis_minutes() else {
                return;
            };
            let rows = &mut self.access_temporal;
            for (key, side) in [("From", From), ("To", To)] {
                ui.push_id(("schedule", key), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(lang.t(key));
                        for (action, label) in [(Include, "Include"), (Exclude, "Exclude")] {
                            let present = rows.iter().any(|r| matches!(r,Intervals{endpoint,action:a,..} if *endpoint==side&&*a==action));
                            if ui.add_enabled(!present && rows.len() < MAX_FILTERS, egui::Button::selectable(present, lang.t(label))).clicked() {
                                rows.push(Intervals { endpoint: side, action, windows_minutes: vec![[start, end]] });
                            }
                        }
                        let has_duration = rows.iter().any(|r| matches!(r,Duration{endpoint,..} if *endpoint==side));
                        if tool(ui, Icon::Time, lang.t("Duration"), !has_duration && rows.len() < MAX_FILTERS, has_duration).clicked() {
                            rows.push(Duration { endpoint: side, min_seconds: Some(0.), max_seconds: None });
                        }
                    });
                    let mut remove = None;
                    for (i, filter) in rows.iter_mut().enumerate() {
                        ui.push_id(i, |ui| match filter {
                            Intervals { endpoint, action, windows_minutes } if *endpoint == side => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(lang.t(if *action == Include { "Include" } else { "Exclude" }));
                                    ui.weak("TAI min");
                                    #[cfg(not(target_arch = "wasm32"))]
                                    if tool(ui, Icon::Import, lang.t("Replace list from .int"), true, false).clicked() {
                                        import_row = Some(i);
                                    }
                                    if tool(ui, Icon::Copy, lang.t("Copy list as UTCG .int"), true, false).clicked() {
                                        copy_intervals = Some(json!(windows_minutes));
                                    }
                                    if tool(ui, Icon::Add, lang.t("Add"), windows_minutes.len() < MAX_LIST, false).clicked() {
                                        windows_minutes.push([start, end]);
                                    }
                                    if tool(ui, Icon::Delete, lang.t("Remove"), true, false).clicked() {
                                        remove = Some(i);
                                    }
                                });
                                let mut deleted = None;
                                for (j, [a, b]) in windows_minutes.iter_mut().enumerate() {
                                    ui.horizontal_wrapped(|ui| {
                                        for (value, hint) in [(a, "Start"), (b, "End")] {
                                            ui.add(egui::DragValue::new(value).speed(0.01).max_decimals(12)).on_hover_text(lang.t(hint));
                                        }
                                        if tool(ui, Icon::Remove, lang.t("Remove"), true, false).clicked() {
                                            deleted = Some(j);
                                        }
                                    });
                                }
                                if let Some(index) = deleted {
                                    windows_minutes.remove(index);
                                    if windows_minutes.is_empty() {
                                        remove = Some(i);
                                    }
                                }
                            }
                            Duration { endpoint, min_seconds, max_seconds } if *endpoint == side => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(lang.t("Duration"));
                                    for (bound, hint, sign) in [(min_seconds, "Lower bound", "≥"), (max_seconds, "Upper bound", "≤")] {
                                        let mut on = bound.is_some();
                                        if ui.checkbox(&mut on, sign).on_hover_text(lang.t(hint)).changed() {
                                            *bound = on.then_some(0.);
                                        }
                                        if let Some(v) = bound {
                                            ui.add(egui::DragValue::new(v).speed(0.1).max_decimals(9).range(0.0..=1e13).suffix(" s"));
                                        }
                                    }
                                    if tool(ui, Icon::Delete, lang.t("Remove"), true, false).clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                            _ => {}
                        });
                    }
                    if let Some(index) = remove {
                        rows.remove(index);
                    }
                });
            }
        });
        let valid_time = self.track_filters().valid_temporal();
        if !valid_time {
            ui.colored_label(Tokens::get().warn, lang.t("Invalid time limits"));
        }
        let light = &mut self.access_lighting;
        ui.collapsing(lang.t("Angle limits"), |ui| {
            for (label, az, sun, site) in [
                ("From", &mut self.from_azimuth_deg, &mut light.from_ground_elevation_deg, site_from),
                ("To", &mut self.to_azimuth_deg, &mut light.to_ground_elevation_deg, site_to),
            ] {
                ui.push_id(label, |ui| {
                    for (name, slot, range, is_azimuth) in [("Azimuth", az, [0., 360.], true), ("Sun ground elevation", sun, [-90., 90.], false)] {
                        ui.horizontal_wrapped(|ui| {
                            let mut on = slot.is_some();
                            let enabled = is_azimuth || site || on;
                            let toggle = ui.add_enabled(enabled, egui::Checkbox::new(&mut on, format!("{} · {}", lang.t(label), lang.t(name))));
                            if toggle.changed() {
                                *slot = on.then_some(range);
                            }
                            if !enabled {
                                toggle.on_disabled_hover_text(lang.t("Select a ground site or its sensor"));
                            }
                            if let Some([lo, hi]) = slot {
                                let [min, max] = range;
                                for (value, hint) in [(&mut *lo, "Lower bound"), (&mut *hi, "Upper bound")] {
                                    ui.add(egui::DragValue::new(value).speed(0.1).range(min..=max).max_decimals(8).suffix("°"))
                                        .on_hover_text(lang.t(hint));
                                }
                                if is_azimuth && *lo > *hi {
                                    ui.small(lang.t("Across north"));
                                }
                            }
                        });
                    }
                });
            }
        });
        let valid_sites = (site_from || light.from_ground_elevation_deg.is_none()) && (site_to || light.to_ground_elevation_deg.is_none());
        let valid_angles = self.track_filters().angles().into_iter().flatten().all(|f| f.valid());
        if !valid_sites {
            ui.colored_label(Tokens::get().warn, lang.t("Select a ground site or its sensor"));
        }
        if !valid_angles {
            ui.colored_label(Tokens::get().warn, lang.t("Lower bound exceeds upper bound"));
        }
        ui.collapsing(self.language.t("Pointing"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.access_cone_on, self.language.t("cone"));
                ui.add(egui::DragValue::new(&mut self.access_cone_half).speed(0.5).suffix(" deg half-angle"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.access_rect_on, self.language.t("rect"));
                ui.add(egui::DragValue::new(&mut self.access_rect_width).speed(0.5).suffix(" deg half-width"));
                ui.add(egui::DragValue::new(&mut self.access_rect_height).speed(0.5).suffix(" deg half-height"));
            });
            ui.checkbox(&mut self.access_tracking, self.language.t("tracking"));
        });
        ui.separator();
        let current = self.current_access(&engine).is_some();
        let valid_pair = self.access_from.is_some() && self.access_to.is_some() && self.access_from != self.access_to;
        let idle = self.panel_analysis.is_none() && self.startup_analysis.is_none();
        let mut compute = false;
        let mut report = false;
        let mut timeline = false;
        ui.horizontal_wrapped(|ui| {
            compute = tool(
                ui,
                Icon::Compute,
                self.language.t("Compute access"),
                idle && valid_pair && valid_rate && valid_sites && valid_angles && valid_time,
                false,
            )
            .clicked();
            report = tool(ui, Icon::Report, self.language.t("Report"), idle && current, false).clicked();
            timeline = tool(ui, Icon::Timeline, self.language.t("Timeline"), true, self.windows.timeline).clicked();
        });
        if !current && self.access_run.is_some() {
            ui.colored_label(Tokens::get().warn, self.language.t("Access changed. Recompute."));
        } else {
            ui.strong(&self.access_status);
        }
        let mut seek = None;
        if let Some(run) = self.access_run.as_ref().filter(|_| current) {
            let windows = &run.overlay.windows;
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{}  {}", self.language.t("Duration"), crate::timeline::duration_label(run.duration_minutes)));
                if tool(
                    ui,
                    Icon::Copy,
                    lang.t("Copy list as UTCG .int"),
                    (1..=stkcraft_scenario::timeline::MAX_LIST).contains(&windows.len()) && run.evidence.is_some(),
                    false,
                )
                .clicked()
                {
                    copy_intervals = Some(json!(windows));
                }
            });
            const PAGE: usize = 12;
            let pages = windows.len().div_ceil(PAGE);
            if pages > 1 {
                ui.horizontal(|ui| {
                    if tool(ui, Icon::Previous, self.language.t("Previous page"), self.access_page > 0, false).clicked() {
                        self.access_page = self.access_page.saturating_sub(1);
                    }
                    ui.label(format!("{} / {pages}", self.access_page + 1));
                    if tool(ui, Icon::Next, self.language.t("Next page"), self.access_page + 1 < pages, false).clicked() {
                        self.access_page += 1;
                    }
                });
            }
            let format_offset = |minutes: f64| {
                stkcraft_time::TimeSpan::from_seconds_f64(minutes * 60.0)
                    .and_then(|span| scenario.epoch.checked_add(span))
                    .map(|epoch| format_clock(scenario, epoch))
                    .unwrap_or_else(|_| "—".into())
            };
            for (index, &(start, stop)) in windows.iter().enumerate().skip(self.access_page * PAGE).take(PAGE) {
                let active = (start..=stop).contains(&engine.minutes);
                let span = stop - start;
                let duration = if span * 60. < 1. { crate::timeline::duration_label(span) } else { format!("{:.2} s", span * 60.) };
                let label = format!("#{}   {}\n{}\n→ {}", index + 1, duration, format_offset(start), format_offset(stop));
                if ui.selectable_label(active, label).on_hover_text(self.language.t("Go to midpoint")).clicked() {
                    seek = Some((&run.revision, start + (stop - start) * 0.5));
                }
            }
        }
        let count = names.len();
        let copied = copy_intervals.is_some();
        if let Some(windows) = copy_intervals {
            match engine.execute("access.intervals.export", &json!({"format":"utcg","windowsMinutes":windows})) {
                Ok(v) => {
                    if let Some(text) = v.get("text").and_then(serde_json::Value::as_str) {
                        ui.ctx().copy_text(text.to_owned());
                        self.status = lang.t("Copied UTCG .int").into();
                    }
                }
                Err(err) => self.status = err.to_string(),
            }
        }
        let sampling_result = apply
            .map(|values| engine.execute("access.settings", &json!({"stepSeconds":values.step_seconds,"toleranceSeconds":values.tolerance_seconds})));
        if let Some(Err(error)) = &sampling_result {
            self.status = error.to_string();
        }
        let seek_minutes = seek.map(|(_, minutes)| minutes);
        let seek_result = seek.map(|(revision, minutes)| crate::seek::seek(&mut engine, Some(revision), minutes, &mut self.playing));
        if let Some(Err(error)) = &seek_result {
            self.status = error.to_string();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let import = import_row.and_then(|i| engine.scene_revision().map(|r| (i, r)));
        drop(engine);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((row, revision)) = import
            && let Some(path) = rfd::FileDialog::new().add_filter("STK .int", &["int"]).pick_file()
        {
            self.status = self.import_interval_file(row, &revision, &path).unwrap_or_else(|err| err);
        }
        if report || seek_minutes.is_some() {
            self.timeline.begin_run();
        }
        if timeline {
            self.run_command("ui.window.time");
        }
        if compute && let (Some(from), Some(to)) = (self.access_from.clone(), self.access_to.clone()) {
            self.compute_access(&from, &to);
        } else if report {
            self.report_kind = "access".into();
            self.report_use_access = true;
            self.active_tab = RightTab::Report;
            self.generate_report();
        }
        stkcraft_trace::function_result("ui::draw_access", || {
            json!({
                "input":{"objects":count,"valid_pair":valid_pair,"valid_rate":valid_rate,"valid_sites":valid_sites,"valid_angles":valid_angles,"valid_time":valid_time,"time_filters":self.access_temporal.len(),"min_rate_km_s":self.rate_min_on.then_some(self.rate_min_km_s),"max_rate_km_s":self.rate_max_on.then_some(self.rate_max_km_s),"current":current,"time_scale":"TAI",
                    "step_s":apply.map(|s|s.step_seconds),"tolerance_s":apply.map(|s|s.tolerance_seconds)},
                "output":{"page":self.access_page,"compute":compute,"report":report,"timeline":timeline,"copy_int_requested":copied,"seek_minutes":seek_minutes,
                    "seek_applied":seek_result.as_ref().map(Result::is_ok),
                    "sampling_applied":sampling_result.as_ref().map(Result::is_ok)}
            })
        });
    }
}
