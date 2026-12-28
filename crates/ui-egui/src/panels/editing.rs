//! Scenario and satellite edit drafts and dialogs.

use crate::*;

impl ScenarioEditDraft {
    /// Derive the inactive field from the same TAI interval so switching
    /// entry modes keeps the edited endpoint, including a UTC leap second.
    fn preview_period(&mut self) -> Option<f64> {
        use stkcraft_time::{Epoch, TimeSpan};
        let result = (|| {
            let start = Epoch::from_iso_utc(&self.start_utc).ok()?;
            let stop = if self.use_duration {
                let span = TimeSpan::from_seconds_f64(self.duration_minutes * 60.).ok()?;
                start.checked_add(span).ok()?
            } else {
                Epoch::from_iso_utc(&self.stop_utc).ok()?
            };
            if stop <= start {
                return None;
            }
            let seconds = stop.duration_since(start).ok()?.seconds_f64();
            if self.use_duration {
                self.stop_utc = stkcraft_time::format_epoch(stop, stkcraft_time::TimeFormat::Iso8601).ok()?;
            } else {
                self.duration_minutes = seconds / 60.;
            }
            Some(seconds)
        })();
        stkcraft_trace::function_result("ui::ScenarioEditDraft::preview_period", || {
            json!({
                "input":{"use_duration":self.use_duration,"duration_min":self.use_duration.then_some(self.duration_minutes),"start_utc_bytes":self.start_utc.len(),"stop_utc_bytes":self.stop_utc.len(),"time_scale":"TAI"},
                "output":{"duration_s":result},"error":result.is_none()
            })
        });
        result
    }

    /// Keep UTC entry separate from scenario display preferences and never
    /// reconstruct an unchanged endpoint from a rounded duration.
    pub(crate) fn read(engine: &Engine, marks: Option<(f64, f64)>) -> Option<Self> {
        let result = (|| {
            let scene = engine.scenario.as_ref()?;
            let revision = engine.scene_revision()?;
            let (start, stop) = match marks {
                Some((a, b)) => {
                    let (x, y) = (scene.time_at(a).ok()?, scene.time_at(b).ok()?);
                    if x < scene.start || y > scene.stop || x >= y {
                        return None;
                    }
                    (x, y)
                }
                None => (scene.start, scene.stop),
            };
            let iso = |at| stkcraft_time::format_epoch(at, stkcraft_time::TimeFormat::Iso8601).ok();
            Some(Self {
                name: scene.name.clone(),
                epoch: iso(scene.epoch)?,
                start_utc: iso(start)?,
                stop_utc: iso(stop)?,
                use_duration: false,
                duration_minutes: stop.duration_since(start).ok()?.seconds_f64() / 60.,
                unit: scene.display.length_unit,
                time_format: scene.display.time_format,
                error: String::new(),
                revision,
            })
        })();
        stkcraft_trace::function_result("ui::ScenarioEditDraft::read", || {
            json!({
                "input":{"marks_min":marks,"time_scale":"TAI","scenario":engine.scenario.is_some()},
                "output":result.as_ref().map(|v|json!({"duration_min":v.duration_minutes,"start_utc":v.start_utc,"stop_utc":v.stop_utc})),"error":result.is_none()
            })
        });
        result
    }
}

impl StkApp {
    pub(crate) fn open_scenario_edit(&mut self) {
        let open = self.scenario_edit.is_some();
        if !open {
            self.scenario_edit = self.engine.lock().ok().and_then(|engine| ScenarioEditDraft::read(&engine, None));
            if self.scenario_edit.is_none() {
                self.status = self.language.t("Analysis period unavailable in UTC").to_owned();
            }
        }
        stkcraft_trace::function_result(
            "ui::open_scenario_edit",
            || json!({"input":{"already_open":open},"output":{"opened":self.scenario_edit.is_some()},"error":self.scenario_edit.is_none()}),
        );
    }

    pub(crate) fn save_scenario_edit(&mut self) {
        let Some(mut draft) = self.scenario_edit.take() else {
            stkcraft_trace::function_result("ui::save_scenario_edit", || json!({"input":{"draft":false},"error":"missing_draft"}));
            return;
        };
        let shared = self.engine.clone();
        let result = (|| {
            let mut engine = shared.lock().map_err(|_| ("lock", self.language.t("Scenario update failed").to_owned()))?;
            let _scope = engine.debug_trace_scope();
            let initial = ScenarioEditDraft::read(&engine, None)
                .filter(|current| current.revision == draft.revision)
                .ok_or_else(|| ("stale", self.language.t("Scenario changed. Reopen the editor.").to_owned()))?;
            let mut params = json!({
                "name": draft.name,
                "lengthUnit": draft.unit.symbol(),
                "timeFormat": draft.time_format.as_str(),
            });
            if draft.epoch != initial.epoch {
                params["epoch"] = json!(draft.epoch);
            }
            if draft.start_utc != initial.start_utc || draft.use_duration || draft.stop_utc != initial.stop_utc {
                params["startUtc"] = json!(draft.start_utc);
                if draft.use_duration {
                    params["duration"] = json!(draft.duration_minutes);
                } else {
                    params["stopUtc"] = json!(draft.stop_utc);
                }
            }
            engine.execute("scenario.set", &params).map_err(|e| ("command", e.to_string()))
        })();
        stkcraft_trace::function_result("ui::save_scenario_edit", || {
            json!({
                "input":{"draft":true,"use_duration":draft.use_duration,"duration_min":draft.use_duration.then_some(draft.duration_minutes),"time_scale":"TAI"},
                "output":result.as_ref().ok().map(|r|json!({"start_tai":r.get("startTai"),"stop_tai":r.get("stopTai"),"minutes":r.get("minutes")})),
                "error":result.as_ref().err().map(|e|e.0)
            })
        });
        match result {
            Ok(_) => {
                self.playing = false;
                self.dirty = true;
                self.status = self.language.t("Scenario updated").to_string();
            }
            Err((_, error)) => {
                self.status = format!("{} · {error}", self.language.t("Scenario update failed"));
                draft.error = error;
                self.scenario_edit = Some(draft);
            }
        }
    }

    pub(crate) fn open_satellite_edit(&mut self) {
        let Some(name) = self.selected.clone() else {
            return;
        };
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            return;
        };
        let Some(satellite) = scenario.satellites.iter().find(|satellite| satellite.name == name) else {
            return;
        };
        self.satellite_edit = Some(SatelliteEditDraft::from_satellite(satellite));
    }

    pub(crate) fn save_satellite_edit(&mut self) {
        let Some(draft) = self.satellite_edit.clone() else {
            return;
        };
        let mut params = serde_json::json!({
            "name": draft.name,
            "body": body_slug(draft.body),
        });
        if draft.use_tle {
            params["propagator"] = json!(draft.propagator.as_str());
            params["tle1"] = json!(draft.tle1);
            params["tle2"] = json!(draft.tle2);
        } else if draft.use_spk {
            let Ok(spk_target) = draft.spk_target.trim().parse::<i32>() else {
                let mut draft = draft;
                draft.error = self.language.t("SPK target must be an integer").to_string();
                self.satellite_edit = Some(draft);
                return;
            };
            params["spkTarget"] = json!(spk_target);
        } else {
            let elements = match draft.elements.parse_for_body(self.language, draft.body) {
                Ok(elements) => elements,
                Err(error) => {
                    let mut draft = draft;
                    draft.error = error;
                    self.satellite_edit = Some(draft);
                    return;
                }
            };
            params["orbit"] = json!(elements);
        }
        let result = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            engine.execute("satellite.set", &params)
        };
        match result {
            Ok(_) => {
                self.dirty = true;
                self.satellite_edit = None;
                self.status = self.language.t("Satellite updated").to_string();
            }
            Err(error) => {
                let mut draft = draft;
                draft.error = error.to_string();
                self.satellite_edit = Some(draft);
                self.status = format!("{}: {error}", self.language.t("Satellite update failed"));
            }
        }
    }

    pub(crate) fn draw_scenario_edit(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.scenario_edit.clone() else {
            stkcraft_trace::function_result("ui::draw_scenario_edit", || json!({"input":{"open":false},"output":{"drawn":false}}));
            return;
        };
        let lang = self.language;
        let mut save = false;
        let mut cancel = false;
        let colors = Tokens::get();
        let width = (ctx.content_rect().width() - 52.).clamp(250., 460.);
        egui::Window::new(lang.t("Edit scenario"))
            .id(egui::Id::unique("scenario-edit"))
            .collapsible(false)
            .resizable(false)
            .default_width(width)
            .default_pos(egui::pos2(24., 76.))
            .vscroll(ctx.content_rect().height() < 470.)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(lang.t("Name"));
                    ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(ui.available_width()));
                });
                ui.add_space(5.);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.strong(lang.t("Analysis period"));
                    ui.label(egui::RichText::new("UTC").monospace().color(colors.text));
                });
                let date = |ui: &mut egui::Ui, label: &'static str, value: &mut String| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_sized([100., 20.], egui::Label::new(lang.t(label)));
                        ui.add(
                            egui::TextEdit::singleline(value).font(egui::TextStyle::Monospace).char_limit(40).desired_width((width - 115.).max(245.)),
                        );
                    });
                };
                date(ui, "Epoch (ISO)", &mut draft.epoch);
                date(ui, "Start", &mut draft.start_utc);
                if draft.use_duration {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(lang.t("Duration (minutes)"));
                        ui.add(
                            egui::DragValue::new(&mut draft.duration_minutes)
                                .speed(0.1)
                                .range(0.0..=100_000_000.0)
                                .max_decimals(12)
                                .suffix(" min · TAI"),
                        );
                    });
                } else {
                    date(ui, "End", &mut draft.stop_utc);
                }
                let elapsed = draft.preview_period();
                ui.checkbox(&mut draft.use_duration, lang.t("Use duration instead of end time"));
                match elapsed {
                    Some(seconds) => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(lang.t("Duration"));
                            ui.monospace(format!("{seconds} s · TAI"));
                            if draft.use_duration {
                                ui.separator();
                                ui.label(lang.t("End"));
                                ui.monospace(&draft.stop_utc);
                            }
                        });
                    }
                    None => {
                        ui.colored_label(colors.warn, lang.t("Check UTC dates and end after start."));
                    }
                }
                ui.label(egui::RichText::new(lang.t("Changing the period requires recomputing tracks.")).color(colors.text_dim));
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(lang.t("Length unit"));
                    egui::ComboBox::from_id_salt("scenario-unit").width(80.).selected_text(draft.unit.symbol()).show_ui(ui, |ui| {
                        for candidate in [LengthUnit::Km, LengthUnit::Mi, LengthUnit::Nmi] {
                            ui.selectable_value(&mut draft.unit, candidate, candidate.symbol());
                        }
                    });
                    ui.label(lang.t("Time format"));
                    egui::ComboBox::from_id_salt("scenario-time-format").width(80.).selected_text(draft.time_format.as_str()).show_ui(ui, |ui| {
                        for candidate in [TimeFormat::Iso, TimeFormat::UtcG, TimeFormat::Jd, TimeFormat::Mjd] {
                            ui.selectable_value(&mut draft.time_format, candidate, candidate.as_str());
                        }
                    });
                });
                if !draft.error.is_empty() {
                    ui.colored_label(colors.warn, &draft.error);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    save = icons::button(ui, Icon::Save, 18., lang.t("Save")).clicked();
                    cancel = icons::button(ui, Icon::Close, 18., lang.t("Cancel")).clicked();
                });
            });
        stkcraft_trace::function_result("ui::draw_scenario_edit", || {
            json!({
                "input":{"open":true,"width_pt":width,"use_duration":draft.use_duration,"has_error":!draft.error.is_empty()},
                "output":{"save":save,"cancel":cancel}
            })
        });
        if cancel {
            self.scenario_edit = None;
        } else {
            self.scenario_edit = Some(draft);
            if save {
                self.save_scenario_edit();
            }
        }
    }

    pub(crate) fn draw_satellite_edit(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.satellite_edit.clone() else {
            stkcraft_trace::function_result("ui::draw_satellite_edit", || serde_json::json!({"input":{"open":false},"output":{"drawn":false}}));
            return;
        };
        let title = self.language.t("Edit satellite").to_string();
        let save_label = self.language.t("Save").to_string();
        let cancel_label = self.language.t("Cancel").to_string();
        let mut save = false;
        let mut cancel = false;
        let gm_ids: Vec<i32> = self
            .engine
            .lock()
            .ok()
            .and_then(|engine| engine.scenario.as_ref().map(|scenario| scenario.gm_bindings.iter().map(|binding| binding.naif_id).collect()))
            .unwrap_or_default();
        egui::Window::new(title)
            .collapsible(false)
            .resizable(true)
            .default_width(700.0)
            .min_width(CREATE_DIALOG_MIN_WIDTH)
            .default_pos(egui::pos2(290.0, 100.0))
            .show(ctx, |ui| {
                ui.set_min_width(CREATE_DIALOG_MIN_WIDTH - 20.0);
                ui.label(format!("{}: {}", self.language.t("Name"), draft.name));
                ui.horizontal(|ui| {
                    ui.label(self.language.t("Body"));
                    egui::ComboBox::from_id_salt("satellite-edit-body").selected_text(scenario_body_label(draft.body)).show_ui(ui, |ui| {
                        for body in BodyId::ALL {
                            ui.selectable_value(&mut draft.body, body, scenario_body_label(body));
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if ui.selectable_label(draft.use_tle, "TLE").clicked() {
                        draft.use_tle = true;
                        draft.use_spk = false;
                    }
                    if ui.selectable_label(!draft.use_tle && !draft.use_spk, self.language.t("Elements")).clicked() {
                        draft.use_tle = false;
                        draft.use_spk = false;
                    }
                    if ui.selectable_label(draft.use_spk, "SPK").clicked() {
                        draft.use_tle = false;
                        draft.use_spk = true;
                    }
                });
                if draft.use_tle {
                    ui.label(self.language.t("TLE line 1"));
                    ui.add(egui::TextEdit::singleline(&mut draft.tle1).font(egui::FontId::monospace(12.0)).desired_width(f32::INFINITY));
                    ui.label(self.language.t("TLE line 2"));
                    ui.add(egui::TextEdit::singleline(&mut draft.tle2).font(egui::FontId::monospace(12.0)).desired_width(f32::INFINITY));
                } else {
                    if draft.use_spk {
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("SPK target"));
                            ui.add(egui::TextEdit::singleline(&mut draft.spk_target).desired_width(120.0));
                        });
                    } else {
                        draft.elements.draw(ui, self.language, "satellite-edit-orbit-fields", gm_ids.contains(&draft.body.naif_id()));
                    }
                }
                if draft.use_tle {
                    ui.horizontal(|ui| {
                        ui.label(self.language.t("Propagator"));
                        egui::ComboBox::from_id_salt("satellite-propagator").selected_text(draft.propagator.as_str()).show_ui(ui, |ui| {
                            for candidate in Propagator::ALL {
                                ui.selectable_value(&mut draft.propagator, candidate, candidate.as_str());
                            }
                        });
                    });
                }
                if !draft.error.is_empty() {
                    ui.colored_label(Tokens::get().danger, &draft.error);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if icons::button(ui, Icon::Save, 18., &save_label).clicked() {
                        save = true;
                    }
                    if icons::button(ui, Icon::Close, 18., &cancel_label).clicked() {
                        cancel = true;
                    }
                });
            });
        stkcraft_trace::function_result(
            "ui::draw_satellite_edit",
            || serde_json::json!({"input":{"open":true},"output":{"save":save,"cancel":cancel}}),
        );
        if cancel {
            self.satellite_edit = None;
        } else {
            self.satellite_edit = Some(draft);
            if save {
                self.save_satellite_edit();
            }
        }
    }
}

#[cfg(test)]
mod period_tests {
    use super::*;

    #[test]
    fn analysis_period_draft_switches_modes_across_a_leap_boundary() {
        let mut e = Engine::new();
        e.execute("scenario.new", &json!({})).unwrap();
        let mut draft = ScenarioEditDraft::read(&e, None).unwrap();
        draft.start_utc = "2016-12-31T23:59:59.5Z".into();
        draft.stop_utc = "2017-01-01T00:00:00.5Z".into();
        assert_eq!(draft.preview_period(), Some(2.));
        assert_eq!(draft.duration_minutes, 2. / 60.);
        draft.use_duration = true;
        draft.duration_minutes = 1. / 60.;
        assert_eq!(draft.preview_period(), Some(1.));
        assert_eq!(draft.stop_utc, "2016-12-31T23:59:60.500000000Z");
        draft.use_duration = false;
        assert_eq!(draft.preview_period(), Some(1.));
        draft.stop_utc = draft.start_utc.clone();
        assert_eq!(draft.preview_period(), None);
        draft.stop_utc = "2027-05-19T23:59:60Z".into();
        assert_eq!(draft.preview_period(), None);
    }
}
