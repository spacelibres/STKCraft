//! Menu bar and menus.

use crate::*;

impl StkApp {
    /// Draw the whole shell into a root Ui (also used by the headless test).
    pub(crate) fn draw_menubar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let style = ui.style_mut();
            style.spacing.interact_size.y = 24.;
            style.spacing.item_spacing.x = 4.;
            style.spacing.button_padding = egui::vec2(8., 4.);
            style.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            style.visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
            icons::brand(ui, 24.);
            ui.add_space(2.);
            ui.label(egui::RichText::new("STKCraft").strong().size(17.));
            ui.add_space(12.);
            let file = self.language.t("File");
            ui.menu_button(file, |ui| self.file_menu_ui(ui));
            let edit = self.language.t("Edit");
            ui.menu_button(edit, |ui| self.edit_menu_ui(ui));
            let view = self.language.t("View");
            ui.menu_button(view, |ui| self.view_menu_ui(ui));
            let scenario = self.language.t("Scenario");
            ui.menu_button(scenario, |ui| self.scenario_menu_ui(ui));
            let tools = self.language.t("Tools");
            ui.menu_button(tools, |ui| self.tools_menu_ui(ui));
            let help = self.language.t("Help");
            ui.menu_button(help, |ui| self.help_menu_ui(ui));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.dirty {
                    ui.colored_label(Tokens::get().warn, format!("● {}", self.language.t("Unsaved")));
                }
                let mut language = self.language;
                egui::ComboBox::from_id_salt("menubar-language").selected_text(language.as_str()).show_ui(ui, |ui| {
                    for candidate in Language::ALL {
                        ui.selectable_value(&mut language, candidate, candidate.as_str());
                    }
                });
                self.language = language;
                if ui.available_width() > 88. {
                    icons::show(ui, Icon::Language, 16., Tokens::get().icon).on_hover_text(self.language.t("Language"));
                }
            });
        });
        stkcraft_trace::function_result(
            "ui::StkApp::draw_menubar",
            || stkcraft_trace::json!({"input":{"width_pt":ui.available_width()},"output":{"dirty":self.dirty,"language":self.language.code()}}),
        );
    }

    pub(crate) fn file_menu_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button(format!("{}\tCtrl+N", self.language.t("New"))).clicked() {
            self.request_file(PendingFile::New);
            ui.close();
        }
        if ui.button(format!("{}\tCtrl+O", self.language.t("Open…"))).clicked() {
            self.request_file(PendingFile::OpenDialog);
            ui.close();
        }
        if ui.button(format!("{}\tCtrl+S", self.language.t("Save"))).clicked() {
            self.request_file(PendingFile::Save);
            ui.close();
        }
        if ui.button(self.language.t("Save As")).clicked() {
            self.request_file(PendingFile::SaveAsDialog);
            ui.close();
        }
        ui.separator();
        if ui.button(self.language.t("Load sample")).clicked() {
            self.request_file(PendingFile::Sample);
            ui.close();
        }
        if ui.button(self.language.t("Import STK .sc")).clicked() {
            self.active_tab = RightTab::Tools;
            self.windows.inspector = true;
            self.tools_tab = ToolsTab::Import;
            ui.close();
        }
        ui.separator();
        if ui.button(self.language.t("Export PNG")).clicked() {
            self.pending_export_png = true;
            ui.close();
        }
        if ui.button(self.language.t("Exit")).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(crate) fn edit_menu_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button(format!("{}\tCtrl+Z", self.language.t("Undo"))).clicked() {
            self.undo();
            ui.close();
        }
        if ui.button(format!("{}\tCtrl+Y", self.language.t("Redo"))).clicked() {
            self.redo();
            ui.close();
        }
        ui.separator();
        if ui.button(format!("{}\tF2", self.language.t("Rename"))).clicked() {
            if let Some(name) = self.selected.clone() {
                self.request_object_action(ObjectAction::Rename(name));
            }
            ui.close();
        }
        if ui.button(format!("{}\tDel", self.language.t("Delete"))).clicked() {
            if let Some(name) = self.selected.clone() {
                self.request_object_action(ObjectAction::Delete(name));
            }
            ui.close();
        }
        ui.separator();
        if ui.button(format!("{}\tCtrl+K", self.language.t("Command palette"))).clicked() {
            self.palette_open = true;
            ui.close();
        }
    }

    pub(crate) fn view_menu_ui(&mut self, ui: &mut egui::Ui) {
        let before = self.windows.timeline;
        for (id, label, open) in [
            ("ui.window.focus", "Focus scene", self.windows.maximized),
            ("ui.window.tree", "Scenario tree", self.windows.tree),
            ("ui.window.tools", "Properties", self.windows.inspector),
            ("ui.window.time", "Timeline", self.windows.timeline),
        ] {
            if ui.selectable_label(open, self.language.t(label)).clicked() {
                self.run_command(id);
                ui.close();
            }
        }
        ui.separator();
        if ui.selectable_label(self.view == View::SolarSystem, self.language.t("Solar System")).clicked() {
            self.run_command("view.solar_system");
        }
        if ui.button(self.language.t("Inner Solar System")).clicked() {
            self.run_command("view.solar_inner");
        }
        ui.selectable_value(&mut self.view, View::Globe, self.language.t("3D Globe"));
        if ui.selectable_label(self.view == View::Orbit2d, self.language.t("2D Map")).clicked() {
            if self.view == View::SolarSystem {
                self.central_body = CentralBody::Sun;
            }
            self.view = View::Orbit2d;
            self.camera.reset();
        }
        ui.selectable_value(&mut self.view, View::Map, format!("{} · Earth", self.language.t("2D Map")));
        ui.separator();
        for preset in [ViewPreset::Inertial, ViewPreset::EarthFixed, ViewPreset::TopDown] {
            let label = match preset {
                ViewPreset::Inertial => self.language.t("Inertial"),
                ViewPreset::EarthFixed => self.language.t("Earth-fixed"),
                ViewPreset::TopDown => self.language.t("Top-down"),
            };
            if ui.button(label).clicked() {
                self.apply_preset(preset);
                ui.close();
            }
        }
        if ui.button(self.language.t("Reset camera")).clicked() {
            self.run_command("ui.camera.home");
            ui.close();
        }
        if ui.add_enabled(self.selected.is_some(), egui::Button::new(self.language.t("Frame selected"))).clicked() {
            self.frame_selected = true;
            ui.close();
        }
        ui.separator();
        if ui.button(self.language.t("Zoom +")).clicked() {
            self.run_command("ui.camera.closer");
        }
        if ui.button(self.language.t("Zoom -")).clicked() {
            self.run_command("ui.camera.further");
        }
        ui.separator();
        let mut language = self.language;
        for candidate in Language::ALL {
            ui.selectable_value(&mut language, candidate, candidate.as_str());
        }
        self.language = language;
        ui.separator();
        ui.label(self.language.t("Theme"));
        let mut pref = self.theme_pref;
        for candidate in ThemePref::ALL {
            let label = match candidate {
                ThemePref::System => self.language.t("System"),
                ThemePref::Light => self.language.t("Light"),
                ThemePref::Dark => self.language.t("Dark"),
            };
            if ui.selectable_value(&mut pref, candidate, label).clicked() {
                self.theme_pref = candidate;
                theme::set_theme_pref(candidate);
                theme::apply(ui.ctx(), candidate);
            }
        }
        stkcraft_trace::function_result(
            "ui::view_menu_ui",
            || json!({"input":{"timeline":before},"output":{"timeline":self.windows.timeline,"view":self.view.trace_name(),"distance_km":self.universe.camera.distance_km}}),
        );
    }

    pub(crate) fn scenario_menu_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button(format!("{}\tCtrl+N", self.language.t("New satellite"))).clicked() {
            self.request_object_action(ObjectAction::Create(CreateKind::Satellite));
            ui.close();
        }
        if ui.button(self.language.t("New facility")).clicked() {
            self.request_object_action(ObjectAction::Create(CreateKind::Facility));
            ui.close();
        }
        if ui.button(self.language.t("New target")).clicked() {
            self.request_object_action(ObjectAction::Create(CreateKind::Target));
            ui.close();
        }
        if ui.button(self.language.t("New sensor")).clicked() {
            self.request_object_action(ObjectAction::Create(CreateKind::Sensor));
            ui.close();
        }
        ui.separator();
        if ui.button(self.language.t("Scenario properties")).clicked() {
            self.active_tab = RightTab::Properties;
            self.windows.inspector = true;
            ui.close();
        }
        if ui.button(self.language.t("Edit scenario")).clicked() {
            self.open_scenario_edit();
            ui.close();
        }
        if ui.button(self.language.t("Load sample")).clicked() {
            self.request_file(PendingFile::Sample);
            ui.close();
        }
    }

    pub(crate) fn tools_menu_ui(&mut self, ui: &mut egui::Ui) {
        for tab in [RightTab::Access, RightTab::Report, RightTab::Tools] {
            if ui.selectable_label(self.active_tab == tab, self.language.t(tab.as_key())).clicked() {
                self.active_tab = tab;
                self.windows.inspector = true;
                ui.close();
            }
        }
        ui.separator();
        for (tab, key) in [
            (ToolsTab::Import, "Import STK .sc"),
            (ToolsTab::Kernels, "SPICE Kernels"),
            (ToolsTab::Ai, "AI Assistant"),
            (ToolsTab::Standards, "Standards Library"),
            (ToolsTab::Knowledge, "Knowledge"),
        ] {
            if ui.button(self.language.t(key)).clicked() {
                self.active_tab = RightTab::Tools;
                self.windows.inspector = true;
                self.tools_tab = tab;
                ui.close();
            }
        }
        ui.separator();
        ui.menu_button(self.language.t("Units"), |ui| {
            for unit in [LengthUnit::Km, LengthUnit::Mi, LengthUnit::Nmi] {
                if ui.button(unit.symbol()).clicked() {
                    self.set_unit(unit);
                    ui.close();
                }
            }
        });
        ui.menu_button(self.language.t("Time"), |ui| {
            for format in [TimeFormat::Iso, TimeFormat::UtcG, TimeFormat::Jd, TimeFormat::Mjd] {
                if ui.button(format.as_str()).clicked() {
                    self.set_time_format(format);
                    ui.close();
                }
            }
        });
        if ui.button(format!("{}\tCtrl+Shift+P", self.language.t("Command palette"))).clicked() {
            self.palette_open = true;
            ui.close();
        }
        if ui.button(self.language.t("Export PNG")).clicked() {
            self.pending_export_png = true;
            ui.close();
        }
    }

    pub(crate) fn help_menu_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button(format!("{}\tF1", self.language.t("Keyboard shortcuts"))).clicked() {
            self.shortcuts_open = true;
            ui.close();
        }
        if ui.button(self.language.t("About")).clicked() {
            self.about_open = true;
            ui.close();
        }
    }

    pub(crate) fn draw_forced_menu(&mut self, ctx: &egui::Context, menu: ForceMenu) {
        egui::Area::new(egui::Id::unique(format!("forced-menu-{}", menu.name())))
            .fixed_pos(egui::pos2(menu.popup_x(), 28.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(menu.popup_width());
                    match menu {
                        ForceMenu::File => self.file_menu_ui(ui),
                        ForceMenu::Edit => self.edit_menu_ui(ui),
                        ForceMenu::View => self.view_menu_ui(ui),
                        ForceMenu::Scenario => self.scenario_menu_ui(ui),
                        ForceMenu::Tools => self.tools_menu_ui(ui),
                        ForceMenu::Help => self.help_menu_ui(ui),
                    }
                });
            });
        let _ = self.language.t(menu.title_key());
    }
}
