//! Create, rename, delete-confirmation and shortcut dialogs.

use crate::*;

impl StkApp {
    pub(crate) fn draw_create_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.create_dialog.clone() else {
            stkcraft_trace::function_result("ui::draw_create_dialog", || serde_json::json!({"input":{"open":false},"output":{"drawn":false}}));
            return;
        };
        let title = self.language.t("Create object").to_string();
        let create = self.language.t("Create").to_string();
        let cancel = self.language.t("Cancel").to_string();
        let mut apply = false;
        let mut close = false;
        let parents: Vec<String> = self
            .engine
            .lock()
            .map(|engine| {
                engine
                    .scenario
                    .as_ref()
                    .map(|scenario| {
                        scenario
                            .facilities
                            .iter()
                            .map(|object| object.name.clone())
                            .chain(scenario.satellites.iter().map(|object| object.name.clone()))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default();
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
                ui.horizontal(|ui| {
                    ui.label(self.language.t("Name"));
                    ui.add(egui::TextEdit::singleline(&mut dialog.name).desired_width(f32::INFINITY));
                });
                match dialog.kind {
                    CreateKind::Constellation => {
                        ui.label(self.language.t("Choose members in Properties"));
                    }
                    CreateKind::Satellite => {
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("Body"));
                            egui::ComboBox::from_id_salt("create-satellite-body").selected_text(scenario_body_label(dialog.body)).show_ui(ui, |ui| {
                                for body in BodyId::ALL {
                                    ui.selectable_value(&mut dialog.body, body, scenario_body_label(body));
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            if ui.selectable_label(dialog.use_tle, "TLE").clicked() {
                                dialog.use_tle = true;
                                dialog.use_spk = false;
                            }
                            if ui.selectable_label(!dialog.use_tle && !dialog.use_spk, self.language.t("Elements")).clicked() {
                                dialog.use_tle = false;
                                dialog.use_spk = false;
                            }
                            if ui.selectable_label(dialog.use_spk, "SPK").clicked() {
                                dialog.use_tle = false;
                                dialog.use_spk = true;
                            }
                        });
                        if dialog.use_tle {
                            ui.label(self.language.t("TLE line 1"));
                            ui.add(egui::TextEdit::singleline(&mut dialog.tle1).font(egui::FontId::monospace(12.0)).desired_width(f32::INFINITY));
                            ui.label(self.language.t("TLE line 2"));
                            ui.add(egui::TextEdit::singleline(&mut dialog.tle2).font(egui::FontId::monospace(12.0)).desired_width(f32::INFINITY));
                        } else {
                            if dialog.use_spk {
                                ui.horizontal(|ui| {
                                    ui.label(self.language.t("SPK target"));
                                    ui.add(egui::TextEdit::singleline(&mut dialog.spk_target).desired_width(120.0));
                                });
                            } else {
                                dialog.elements.draw(ui, self.language, "create-orbit-fields", gm_ids.contains(&dialog.body.naif_id()));
                            }
                        }
                    }
                    CreateKind::Facility | CreateKind::Target => {
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("Body"));
                            egui::ComboBox::from_id_salt("create-ground-body").selected_text(scenario_body_label(dialog.body)).show_ui(ui, |ui| {
                                for body in BodyId::ALL {
                                    ui.selectable_value(&mut dialog.body, body, scenario_body_label(body));
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("Latitude"));
                            ui.add(egui::DragValue::new(&mut dialog.lat).speed(0.01));
                            ui.label(self.language.t("Longitude"));
                            ui.add(egui::DragValue::new(&mut dialog.lon).speed(0.01));
                        });
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("Height"));
                            ui.add(egui::DragValue::new(&mut dialog.height).speed(0.01));
                        });
                    }
                    CreateKind::Sensor => {
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("Parent"));
                            egui::ComboBox::from_id_salt("sensor-parent").selected_text(dialog.parent.clone()).show_ui(ui, |ui| {
                                for parent in &parents {
                                    ui.selectable_value(&mut dialog.parent, parent.clone(), parent);
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("Half angle"));
                            ui.add(egui::DragValue::new(&mut dialog.half).speed(0.1));
                            ui.label(self.language.t("Azimuth"));
                            ui.add(egui::DragValue::new(&mut dialog.az).speed(0.1));
                            ui.label(self.language.t("Elevation"));
                            ui.add(egui::DragValue::new(&mut dialog.el).speed(0.1));
                        });
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if icons::button(ui, Icon::Add, 18., &create).clicked() {
                        apply = true;
                    }
                    if icons::button(ui, Icon::Close, 18., &cancel).clicked() {
                        close = true;
                    }
                });
            });
        stkcraft_trace::function_result(
            "ui::draw_create_dialog",
            || serde_json::json!({"input":{"open":true},"output":{"apply":apply,"cancel":close}}),
        );
        self.create_dialog = Some(dialog);
        if close {
            self.create_dialog = None;
        }
        if apply {
            self.apply_create_dialog();
        }
    }

    pub(crate) fn draw_rename_dialog(&mut self, ctx: &egui::Context) {
        let Some(_target) = self.rename_target.clone() else {
            stkcraft_trace::function_result("ui::draw_rename_dialog", || serde_json::json!({"input":{"open":false},"output":{"drawn":false}}));
            return;
        };
        let title = self.language.t("Rename object").to_string();
        let rename = self.language.t("Rename").to_string();
        let cancel = self.language.t("Cancel").to_string();
        let mut apply = false;
        let mut close = false;
        egui::Window::new(title).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(self.language.t("Name"));
                ui.text_edit_singleline(&mut self.rename_new_name);
            });
            ui.horizontal(|ui| {
                if icons::button(ui, Icon::Edit, 18., &rename).clicked() {
                    apply = true;
                }
                if icons::button(ui, Icon::Close, 18., &cancel).clicked() {
                    close = true;
                }
            });
        });
        stkcraft_trace::function_result(
            "ui::draw_rename_dialog",
            || serde_json::json!({"input":{"open":true},"output":{"apply":apply,"cancel":close}}),
        );
        if close {
            self.rename_target = None;
        }
        if apply {
            self.apply_rename();
        }
    }

    pub(crate) fn draw_delete_confirm(&mut self, ctx: &egui::Context) {
        let Some((name, _)) = self.confirm_delete.clone() else {
            stkcraft_trace::function_result("ui::draw_delete_confirm", || json!({"input":{"pending":false},"output":{"open":false}}));
            return;
        };
        let title = self.language.t("Delete object?").to_string();
        let hint = self.language.t("This cannot be undone.").to_string();
        let delete = self.language.t("Delete").to_string();
        let cancel = self.language.t("Cancel").to_string();
        let mut confirm = false;
        let mut close = false;
        let response = egui::Modal::new(egui::Id::unique("delete-confirm-modal")).show(ctx, |ui| {
            ui.set_width(DELETE_CONFIRM_WIDTH);
            ui.heading(title);
            ui.add_space(4.0);
            ui.label(hint);
            ui.add_space(8.0);
            ui.label(egui::RichText::new(name).strong());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(delete).clicked() {
                    confirm = true;
                }
                if ui.button(cancel).clicked() {
                    close = true;
                }
            });
        });
        self.delete_modal_rect = Some(response.response.rect);
        if response.should_close() {
            close = true;
        }
        stkcraft_trace::function_result("ui::draw_delete_confirm", || json!({"input":{"pending":true},"output":{"confirm":confirm,"cancel":close}}));
        if confirm {
            self.confirm_delete_object();
        } else if close {
            self.cancel_delete_object();
        }
    }
    pub(crate) fn draw_confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.confirm_discard.clone() else {
            return;
        };
        let title = self.language.t("Unsaved changes").to_string();
        let hint = self.language.t("Save before continuing?").to_string();
        let save = self.language.t("Save").to_string();
        let discard = self.language.t("Discard").to_string();
        let cancel = self.language.t("Cancel").to_string();
        let mut chosen: Option<&str> = None;
        egui::Window::new(title).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(hint);
            ui.horizontal(|ui| {
                if ui.button(save).clicked() {
                    chosen = Some("save");
                }
                if ui.button(discard).clicked() {
                    chosen = Some("discard");
                }
                if ui.button(cancel).clicked() {
                    chosen = Some("cancel");
                }
            });
        });
        match chosen {
            Some("save") => {
                self.save_current();
                if !self.dirty {
                    self.confirm_discard = None;
                    self.run_file_action(action);
                }
            }
            Some("discard") => {
                self.confirm_discard = None;
                self.run_file_action(action);
            }
            Some("cancel") => self.confirm_discard = None,
            Some(_) => {}
            None => {}
        }
    }

    pub(crate) fn draw_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_open {
            stkcraft_trace::function_result("ui::draw_shortcuts", || serde_json::json!({"input":{"open":false},"output":{"drawn":false}}));
            return;
        }
        let title = self.language.t("Keyboard shortcuts").to_string();
        let close = self.language.t("Close").to_string();
        let lines = [
            "Ctrl+N  New scenario",
            "Ctrl+O  Open scenario",
            "Ctrl+S  Save scenario",
            "Ctrl+Z / Ctrl+Y  Undo / Redo",
            "Ctrl+K  Command palette",
            "F2  Rename selected",
            "Del  Delete selected",
            "Space  Play / Pause",
            "F1  Shortcuts",
        ];
        let mut open = true;
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            for line in lines {
                ui.label(line);
            }
            ui.separator();
            if icons::button(ui, Icon::Close, 18., &close).clicked() {
                self.shortcuts_open = false;
            }
        });
        if !open {
            self.shortcuts_open = false;
        }
        stkcraft_trace::function_result("ui::draw_shortcuts", || serde_json::json!({"input":{"open":true},"output":{"open":self.shortcuts_open}}));
    }
}
