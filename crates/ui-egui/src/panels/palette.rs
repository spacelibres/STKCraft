//! Command palette, command dispatch and About window.

use crate::*;

impl StkApp {
    pub(crate) fn filtered_commands(&self) -> Vec<(String, String, String)> {
        let Ok(engine) = self.engine.lock() else {
            stkcraft_trace::function_result("ui::filtered_commands", || json!({"input":{"engine":false},"error":"lock"}));
            return Vec::new();
        };
        let query = self.palette_query.trim().to_ascii_lowercase();
        let commands: Vec<_> = engine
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
                menus::navigation_commands(self.language)
                    .into_iter()
                    .filter(|(id, label, _)| {
                        query.is_empty() || id.to_ascii_lowercase().contains(&query) || label.to_ascii_lowercase().contains(&query)
                    })
                    .map(|(id, label, menu)| (id.to_string(), label.to_string(), menu.to_string())),
            )
            .collect();
        stkcraft_trace::function_result("ui::filtered_commands", || json!({"input":{"query_bytes":query.len()},"output":{"count":commands.len()}}));
        commands
    }

    pub(crate) fn run_command(&mut self, id: &str) {
        let trace = |outcome: &'static str| {
            stkcraft_trace::function_result("ui::run_command", || {
                json!({"input":{"coincidence":matches!(id,"ui.timeline.coincidence"|"ui.timeline.fewer"|"ui.timeline.more"),"lla_view":crate::menus::LLA_VIEWS.iter().position(|&(key,..)|key==id),"cancel_analysis":id=="ui.analysis.cancel","aer_summary":matches!(id,"ui.timeline.aer_summary"|"ui.report.aer_summary"),"aer_rates":matches!(id,"ui.timeline.aer_rates"|"ui.report.aer_rates"),"local":id.starts_with("ui.")||id.starts_with("view.")},
                    "output":{"outcome":outcome},"error":matches!(outcome,"lock"|"command_error"|"unavailable")})
            });
        };
        if let Some((_, _, action)) = stkcraft_render::workspace::CAMERA_TOOLS.into_iter().find(|(key, ..)| *key == id) {
            if matches!(self.view, View::Map | View::Orbit2d) {
                match action {
                    universe::CameraInput::Home => self.camera.reset(),
                    universe::CameraInput::Closer => self.camera.zoom_in(),
                    universe::CameraInput::Further => self.camera.zoom_out(),
                    _ => return trace("unavailable"),
                }
                return trace("dispatched");
            }
            if matches!(action, universe::CameraInput::Home) {
                self.reset_universe_camera();
                return trace("dispatched");
            }
            return trace(if self.universe.camera.navigate(action).is_ok() { "dispatched" } else { "command_error" });
        }
        // The palette has no parameter form. Let the user choose the view
        // and action before any edit, deletion or analysis is submitted.
        if matches!(id, "timeline.set" | "timeline.remove" | "timeline.compute" | "timeline.list") {
            self.windows.timeline = true;
            self.timeline.views_open = true;
            return trace("dispatched");
        }
        if id == "scenario.set" {
            self.open_scenario_edit();
            return trace(if self.scenario_edit.is_some() { "dispatched" } else { "unavailable" });
        }
        if id == "ui.timeline.stations" {
            return trace(if self.station_tracks() { "dispatched" } else { "unavailable" });
        }
        if matches!(id, "ui.timeline.source" | "ui.timeline.destination") {
            let shared = self.engine.clone();
            let selected = self.windows.timeline && shared.lock().is_ok_and(|e| self.track_endpoint(&e, id == "ui.timeline.destination"));
            return trace(if selected { "dispatched" } else { "unavailable" });
        }
        if id == "ui.timeline.lighting_close" {
            if self.report_kind != "lighting" || self.panel_analysis.is_some() {
                return trace("unavailable");
            }
            self.report_preview = None;
            self.report_content.clear();
            self.report_status = self.language.t("Report: idle").into();
            return trace("dispatched");
        }
        if matches!(id, "ui.timeline.lighting" | "ui.timeline.lighting_preview") {
            let Some(target) = self.engine.lock().ok().and_then(|e| self.orbit_target(&e).map(str::to_owned)) else { return trace("unavailable") };
            let source = if id == "ui.timeline.lighting" { stkcraft_engine::SunSource::De440s } else { stkcraft_engine::SunSource::AnalyticPreview };
            return trace(if self.open_lighting(&target, source) { "dispatched" } else { "unavailable" });
        }
        if id == "ui.timeline.orbit" {
            if self.panel_analysis.is_some() || self.startup_analysis.is_some() {
                return trace("unavailable");
            }
            let Some(target) = self.engine.lock().ok().and_then(|engine| self.orbit_target(&engine).map(str::to_string)) else {
                return trace("unavailable");
            };
            self.windows.timeline = true;
            self.windows.inspector = true;
            self.active_tab = RightTab::Report;
            self.report_kind = "orbit".into();
            self.report_target = target;
            self.generate_report();
            return trace(if self.panel_analysis.is_some() { "dispatched" } else { "unavailable" });
        }
        if let Some(index) = crate::menus::LLA_VIEWS.iter().position(|&(key, ..)| key == id) {
            if self.report_kind != "lla" {
                return trace("unavailable");
            }
            self.lla_view = index;
            return trace("dispatched");
        }
        if matches!(id, "ui.report.aer_rates" | "ui.report.aer_summary") {
            if self.report_kind != "aer" || self.panel_analysis.is_some() || self.startup_analysis.is_some() {
                return trace("unavailable");
            }
            let requested = if id == "ui.report.aer_summary" { AerMode::Summary } else { AerMode::Rates };
            self.aer_mode = if self.aer_mode == requested { AerMode::Geometry } else { requested };
            self.clear_stale_preview();
            return trace("dispatched");
        }
        if matches!(id, "ui.timeline.report" | "ui.timeline.aer" | "ui.timeline.aer_rates" | "ui.timeline.aer_summary") {
            if self.panel_analysis.is_some() || self.startup_analysis.is_some() {
                return trace("unavailable");
            }
            self.windows.timeline = true;
            if !self.engine.lock().is_ok_and(|engine| self.displayed_access(&engine, false).is_some()) {
                self.clear_stale_preview();
                return trace("unavailable");
            }
            self.windows.inspector = true;
            self.aer_mode = match id {
                "ui.timeline.aer_rates" => AerMode::Rates,
                "ui.timeline.aer_summary" => AerMode::Summary,
                _ => AerMode::Geometry,
            };
            self.report_kind = if id == "ui.timeline.report" { "access" } else { "aer" }.into();
            self.report_use_access = true;
            self.active_tab = RightTab::Report;
            self.generate_report();
            return trace(if self.panel_analysis.is_some() { "dispatched" } else { "unavailable" });
        }
        if menus::TRANSPORT.iter().any(|entry| entry.0 == id)
            || menus::STEPS_MS.iter().any(|entry| entry.0 == id)
            || menus::RATES.iter().any(|entry| entry.0 == id)
        {
            return trace(if self.transport_command(id) { "dispatched" } else { "unavailable" });
        }
        if let Some(action) = id.strip_prefix("ui.timeline.") {
            if action == "schedule" || action.starts_with("schedule_") {
                return trace(if self.schedule_command(action) { "dispatched" } else { "unavailable" });
            }
            if matches!(
                action,
                "mark_in" | "mark_out" | "mark_clip" | "goto_in" | "goto_out" | "fit_range" | "loop_range" | "edit_period" | "clear_range"
            ) {
                return trace(if self.range_command(action) { "dispatched" } else { "unavailable" });
            }
            if matches!(
                action,
                "intervals"
                    | "copy_intervals"
                    | "any"
                    | "all"
                    | "gaps"
                    | "coincidence"
                    | "fewer"
                    | "more"
                    | "difference"
                    | "next_a"
                    | "next_b"
                    | "swap_sources"
                    | "minus"
                    | "reverse_minus"
                    | "xor"
            ) {
                return trace(if self.interval_command(action) { "dispatched" } else { "unavailable" });
            }
            if matches!(
                action,
                "views"
                    | "save"
                    | "delete"
                    | "replay"
                    | "chain_save"
                    | "chain_run"
                    | "chain_shortest"
                    | "chain_grid"
                    | "chain_edges"
                    | "chain_all"
                    | "chain_live"
                    | "chain_sampled"
            ) {
                return trace(if self.view_command(action) { "dispatched" } else { "unavailable" });
            }
            return trace(if self.timeline_command(action) { "dispatched" } else { "unavailable" });
        }
        match id {
            "ui.selection.properties" => {
                self.forget_missing_selection();
                if self.selected.is_none() {
                    return trace("unavailable");
                }
                self.active_tab = RightTab::Properties;
                self.windows.inspector = true;
                return trace("dispatched");
            }
            "ui.analysis.cancel" => {
                let requested = self.cancel_analysis();
                return trace(match (requested, self.panel_analysis.is_some()) {
                    (true, true) => "cancellation_requested",
                    (true, false) => "cancelled",
                    (false, true) => "already_requested",
                    (false, false) => "idle",
                });
            }
            "kernel.bind_gm" | "kernel.load" => {
                self.active_tab = RightTab::Tools;
                self.tools_tab = ToolsTab::Kernels;
                self.windows.inspector = true;
                return trace("dispatched");
            }
            "object.import.oem" => {
                self.import_oem_dialog();
                return trace("dispatched");
            }
            "ui.window.tree" | "ui.window.focus" | "ui.window.height" => {
                self.windows.command(id);
                return trace("dispatched");
            }
            "ui.window.tools" => {
                if self.active_tab != RightTab::Properties {
                    self.windows.inspector = false;
                    self.active_tab = RightTab::Properties;
                }
                self.windows.command(id);
                return trace("dispatched");
            }
            "ui.window.access" => {
                self.active_tab = RightTab::Access;
                self.windows.inspector = true;
                return trace("dispatched");
            }
            "ui.window.time" => {
                self.windows.command(id);
                if !self.windows.timeline {
                    self.timeline.stop_range_loop(&mut self.playing);
                }
                return trace("dispatched");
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
            return trace("dispatched");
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
            return trace("dispatched");
        }
        let Ok(mut engine) = self.engine.lock() else {
            return trace("lock");
        };
        let label = engine.commands().iter().find(|command| command.id == id).map(|command| command.label.to_string());
        match engine.execute(id, &serde_json::json!({})) {
            Ok(_) => {
                self.status = match label {
                    Some(label) => format!("Command: {label} ({id})"),
                    None => format!("Command: {id}"),
                };
                trace("dispatched");
            }
            Err(err) => {
                self.status = format!("Command {id} failed: {err}");
                trace("command_error");
            }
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
                    icons::show(ui, icons::Icon::Brand, 48.0, Tokens::get().icon);
                    ui.separator();
                }
            }
            for line in &lines {
                ui.label(line);
            }
            ui.separator();
            if icons::button(ui, Icon::Close, 18., &close).clicked() {
                close_requested = true;
            }
        });
        stkcraft_trace::function_result(
            "ui::draw_about",
            || serde_json::json!({"input":{"open":self.about_open},"output":{"open":open&&!close_requested,"image":texture.is_some()}}),
        );
        self.about_open = open && !close_requested;
    }
}
