//! Scenario and satellite edit drafts and dialogs.

use crate::*;

impl StkApp {
    pub(crate) fn open_scenario_edit(&mut self) {
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            return;
        };
        self.scenario_edit = Some(ScenarioEditDraft {
            name: scenario.name.clone(),
            epoch: scenario.epoch.to_utc().map(|utc| utc.format("%Y-%m-%dT%H:%M:%S%.9fZ").to_string()).unwrap_or_default(),
            duration_minutes: scenario.stop.duration_since(scenario.start).map_or(f64::NAN, |span| span.seconds_f64() / 60.0),
            unit: scenario.display.length_unit,
            time_format: scenario.display.time_format,
            error: String::new(),
        });
    }

    pub(crate) fn save_scenario_edit(&mut self) {
        let Some(draft) = self.scenario_edit.clone() else {
            return;
        };
        let params = serde_json::json!({
            "name": draft.name,
            "epoch": draft.epoch,
            "durationMinutes": draft.duration_minutes,
            "lengthUnit": draft.unit.symbol(),
            "timeFormat": draft.time_format.as_str(),
        });
        let result = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            engine.execute("scenario.set", &params)
        };
        match result {
            Ok(_) => {
                self.dirty = true;
                self.scenario_edit = None;
                self.status = self.language.t("Scenario updated").to_string();
            }
            Err(error) => {
                let mut draft = draft;
                draft.error = error.to_string();
                self.scenario_edit = Some(draft);
                self.status = format!("{}: {error}", self.language.t("Scenario update failed"));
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
            return;
        };
        let title = self.language.t("Edit scenario").to_string();
        let save_label = self.language.t("Save").to_string();
        let cancel_label = self.language.t("Cancel").to_string();
        let mut save = false;
        let mut cancel = false;
        egui::Window::new(title).collapsible(false).resizable(false).default_width(460.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(self.language.t("Name"));
                ui.text_edit_singleline(&mut draft.name);
            });
            ui.horizontal(|ui| {
                ui.label(self.language.t("Epoch (ISO)"));
                ui.add(egui::TextEdit::singleline(&mut draft.epoch).desired_width(300.0));
            });
            ui.horizontal(|ui| {
                ui.label(self.language.t("Duration (minutes)"));
                ui.add(egui::DragValue::new(&mut draft.duration_minutes).speed(1.0).range(0.0..=100_000_000.0));
            });
            ui.horizontal(|ui| {
                ui.label(self.language.t("Length unit"));
                egui::ComboBox::from_id_salt("scenario-unit").selected_text(draft.unit.symbol()).show_ui(ui, |ui| {
                    for candidate in [LengthUnit::Km, LengthUnit::Mi, LengthUnit::Nmi] {
                        ui.selectable_value(&mut draft.unit, candidate, candidate.symbol());
                    }
                });
                ui.label(self.language.t("Time format"));
                egui::ComboBox::from_id_salt("scenario-time-format").selected_text(draft.time_format.as_str()).show_ui(ui, |ui| {
                    for candidate in [TimeFormat::Iso, TimeFormat::UtcG, TimeFormat::Jd, TimeFormat::Mjd] {
                        ui.selectable_value(&mut draft.time_format, candidate, candidate.as_str());
                    }
                });
            });
            if !draft.error.is_empty() {
                ui.colored_label(Color32::from_rgb(235, 120, 120), &draft.error);
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(save_label).clicked() {
                    save = true;
                }
                if ui.button(cancel_label).clicked() {
                    cancel = true;
                }
            });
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
                            for candidate in [Propagator::Sgp4, Propagator::TwoBody, Propagator::J2, Propagator::J4, Propagator::Hpop] {
                                ui.selectable_value(&mut draft.propagator, candidate, candidate.as_str());
                            }
                        });
                    });
                }
                if !draft.error.is_empty() {
                    ui.colored_label(Color32::from_rgb(235, 120, 120), &draft.error);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(save_label).clicked() {
                        save = true;
                    }
                    if ui.button(cancel_label).clicked() {
                        cancel = true;
                    }
                });
            });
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
