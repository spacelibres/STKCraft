//! Command palette, command dispatch and About window.

use crate::*;

impl StkApp {
    pub(crate) fn filtered_commands(&self) -> Vec<(String, String, String)> {
        let Ok(engine) = self.engine.lock() else {
            return Vec::new();
        };
        let query = self.palette_query.trim().to_ascii_lowercase();
        engine
            .commands()
            .iter()
            .filter(|command| {
                query.is_empty()
                    || command.id.to_ascii_lowercase().contains(&query)
                    || command.label.to_ascii_lowercase().contains(&query)
                    || command.menu.to_ascii_lowercase().contains(&query)
            })
            .map(|command| (command.id.to_string(), command.label.to_string(), command.menu.to_string()))
            .chain(
                menus::navigation_commands()
                    .into_iter()
                    .filter(|(id, label, _)| {
                        query.is_empty() || id.to_ascii_lowercase().contains(&query) || label.to_ascii_lowercase().contains(&query)
                    })
                    .map(|(id, label, menu)| (id.to_string(), label.to_string(), menu.to_string())),
            )
            .collect()
    }

    pub(crate) fn run_command(&mut self, id: &str) {
        match id {
            "kernel.bind_gm" | "kernel.load" => {
                self.active_tab = RightTab::Tools;
                self.tools_tab = ToolsTab::Kernels;
                self.tools_window_open = true;
                return;
            }
            "object.import.oem" => {
                self.import_oem_dialog();
                return;
            }
            "ui.window.tree" => {
                self.tree_window_open = !self.tree_window_open;
                return;
            }
            "ui.window.tools" => {
                if self.tools_window_open && self.active_tab == RightTab::Properties {
                    self.tools_window_open = false;
                } else {
                    self.active_tab = RightTab::Properties;
                    self.tools_window_open = true;
                }
                return;
            }
            "ui.window.time" => {
                self.time_window_open = !self.time_window_open;
                return;
            }
            _ => {}
        }
        if let Some(id) = id.strip_prefix("view.focus.") {
            self.view = if self.view == View::Orbit2d { View::Orbit2d } else { View::Globe };
            self.applied_view = self.view;
            self.central_body_override = true;
            if let Some(body) = CentralBody::from_id(id) {
                self.central_body = body;
            }
            let focused = self.focus_universe(id);
            self.pending_body_focus = (!focused).then(|| id.to_string());
            return;
        }
        if matches!(id, "view.solar_system" | "view.solar_inner" | "view.galaxy") {
            self.pending_body_focus = None;
            self.view = if id == "view.galaxy" { View::Galaxy } else { View::SolarSystem };
            self.applied_view = self.view;
            self.camera.reset();
            self.camera.pitch = 0.85;
            let target = if id == "view.galaxy" { "milky-way" } else { "solar-system" };
            self.focus_universe(target);
            if id == "view.solar_inner" {
                self.camera.zoom = 20.0;
                self.universe.camera.distance_km /= 20.0;
            }
            return;
        }
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let label = engine.commands().iter().find(|command| command.id == id).map(|command| command.label.to_string());
        match engine.execute(id, &serde_json::json!({})) {
            Ok(_) => {
                self.status = match label {
                    Some(label) => format!("Command: {label} ({id})"),
                    None => format!("Command: {id}"),
                }
            }
            Err(err) => self.status = format!("Command {id} failed: {err}"),
        }
    }

    pub(crate) fn about_lines(&self) -> Vec<String> {
        let command_count = self.engine.lock().map(|engine| engine.commands().len()).unwrap_or(0);
        vec![
            format!("STKCraft {}", env!("CARGO_PKG_VERSION")),
            format!("Commit: {}", option_env!("STKCRAFT_BUILD_SHA").unwrap_or("unknown")),
            format!("Build date: {}", option_env!("STKCRAFT_BUILD_DATE").unwrap_or("unknown")),
            format!("Profile: {}", if cfg!(debug_assertions) { "debug" } else { "release" }),
            format!("Target: {}-{}", std::env::consts::OS, std::env::consts::ARCH),
            format!("Commands: {command_count}"),
            format!("Theme: {} ({:?})", self.theme_pref.as_str(), theme::active()),
            match fonts::status() {
                Some(status) => format!(
                    "Fonts: ui={} · chinese={} · japanese={} · korean={} · craft-fonts={} ({})",
                    status.ui.as_deref().unwrap_or("none"),
                    status.cjk.as_deref().unwrap_or("none"),
                    status.japanese.as_deref().unwrap_or("none"),
                    status.korean.as_deref().unwrap_or("none"),
                    status.external,
                    if let Some(error) = &status.error {
                        format!("error: {error}")
                    } else if status.families.is_empty() {
                        "none".to_string()
                    } else {
                        status.families.join(", ")
                    }
                ),
                None => "Fonts: not installed".to_string(),
            },
        ]
    }

    pub(crate) fn draw_palette(&mut self, ctx: &egui::Context) {
        let title = self.language.t("Command palette").to_string();
        let hint = self.language.t("Search commands").to_string();
        let empty = self.language.t("No matching commands").to_string();
        let commands = self.filtered_commands();
        let mut open = self.palette_open;
        let mut execute: Option<String> = None;
        egui::Window::new(title).open(&mut open).collapsible(false).default_width(560.0).show(ctx, |ui| {
            ui.label(hint);
            ui.add(egui::TextEdit::singleline(&mut self.palette_query).desired_width(f32::INFINITY).hint_text("id / label / menu"));
            ui.separator();
            egui::ScrollArea::vertical().max_height(320.0).id_salt("palette-results").show(ui, |ui| {
                if commands.is_empty() {
                    ui.label(empty);
                }
                for (id, label, menu) in &commands {
                    if ui.selectable_label(false, format!("{label}  [{id}]  · {menu}")).clicked() {
                        execute = Some(id.clone());
                    }
                }
            });
        });
        self.palette_open = open;
        if let Some(id) = execute {
            self.palette_open = false;
            self.run_command(&id);
        }
    }

    pub(crate) fn draw_about(&mut self, ctx: &egui::Context) {
        let title = self.language.t("About").to_string();
        let close = self.language.t("Close").to_string();
        let lines = self.about_lines();
        let texture = self.brand_texture.clone();
        let mut open = self.about_open;
        let mut close_requested = false;
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            match &texture {
                Some(texture) => {
                    ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(56.0, 56.0)));
                    ui.separator();
                }
                None => {
                    icons::show(ui, icons::Icon::Brand, 48.0, Color32::from_rgb(120, 190, 240));
                    ui.separator();
                }
            }
            for line in &lines {
                ui.label(line);
            }
            ui.separator();
            if ui.button(close).clicked() {
                close_requested = true;
            }
        });
        self.about_open = open && !close_requested;
    }
}
