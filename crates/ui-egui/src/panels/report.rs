//! Report, chart and PNG export actions and the report panel.

use crate::*;

impl StkApp {
    pub(crate) fn export_png_to(&mut self, path: &str, width: u32, height: u32) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let mut options = match universe_scene_options(&mut engine, self.selected.clone()) {
            Ok(options) => options,
            Err(error) => {
                self.status = format!("Export PNG: {error}");
                return;
            }
        };
        let Some(scenario) = &engine.scenario else {
            self.status = "Export PNG: no scenario".to_string();
            return;
        };
        if scenario.satellites.iter().any(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_))) {
            self.status = format!(
                "{}: {}",
                self.language.t("Export PNG"),
                self.language.t("Interactive element export unavailable pending background PCK verification")
            );
            return;
        }
        if scenario.satellites.iter().any(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Spk(_))) {
            self.status = format!(
                "{}: {}",
                self.language.t("Export PNG"),
                self.language.t("SPK mission object export unavailable until coordinate-scale-aware states are implemented")
            );
            return;
        }
        options.label_avoidance = true;
        options.map_body = Some(self.central_body.body_id().to_string());
        options.body_trajectories = self.body_trajectories.clone();
        let world = match WorldSnapshot::build_with_resolvers(
            scenario,
            engine.minutes,
            &options,
            &|name, frame, minutes| engine.interactive_mission_state(name, frame, minutes),
            &|body, minutes| engine.mission_host_position(body, minutes),
        ) {
            Ok(world) => world,
            Err(error) => {
                self.status = format!("{}: {error}", self.language.t("Export PNG"));
                return;
            }
        };
        if let Some(notice) = world.notices.first() {
            self.status = format!("{}: {}", self.language.t("Export PNG"), scene_notice_text(self.language, notice));
            return;
        }
        self.frame_selected = false;
        #[cfg(not(target_arch = "wasm32"))]
        let overlay = self.access_overlay().filter(|access| access.active_at(engine.minutes));
        if self.view == View::Orbit2d {
            self.status = match stkcraft_render::orbit2d::build(&world, self.central_body.body_id(), width, height, f64::from(self.camera.zoom)) {
                Ok(mut scene) => {
                    for (index, note) in scene.notes.iter().take(5).enumerate() {
                        scene.labels.push(stkcraft_render::Label {
                            x: 8.0,
                            y: 16.0 + index as f32 * 13.0,
                            text: note.clone(),
                            color: [235, 185, 95],
                        });
                    }
                    match render_png(&scene, width, height, Path::new(path)) {
                        Ok(()) => format!("Exported {path} ({width}x{height})"),
                        Err(error) => format!("Export PNG failed: {error}"),
                    }
                }
                Err(error) => format!("Export PNG failed: {error}"),
            };
            return;
        }
        if self.view != View::Map {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.status = match (|| {
                    let mut world = world;
                    if let Some(access) = &overlay {
                        world.add_access(&access.from, &access.to, access.color)?;
                    }
                    let mut camera = self.universe.camera.clone();
                    camera.set_reference(self.display_frame, &world)?;
                    universe::render_png(&world, &camera, width, height, self.selected.as_deref(), Path::new(path))
                })() {
                    Ok(()) => format!("Exported {path} ({width}x{height})"),
                    Err(err) => format!("Export PNG failed: {err}"),
                };
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.status = "3D PNG export is not available on web yet".to_string();
            }
            return;
        }
        let mut scene = build_map_with_options(
            scenario,
            engine.minutes,
            width,
            height,
            &options,
            &|name, frame, t| engine.interactive_mission_state(name, frame, t),
            &|body, t| engine.mission_host_position(body, t),
        );
        for (index, note) in scene.notes.iter().take(4).enumerate() {
            scene.labels.push(stkcraft_render::Label { x: 8.0, y: 16.0 + index as f32 * 13.0, text: note.clone(), color: [235, 185, 95] });
        }
        self.status = match render_png(&scene, width, height, Path::new(path)) {
            Ok(()) => format!("Exported {path} ({width}x{height})"),
            Err(err) => format!("Export PNG failed: {err}"),
        };
    }

    pub(crate) fn report_params(&self) -> serde_json::Value {
        let mut params = serde_json::json!({
            "kind": self.report_kind,
            "target": self.report_target,
            "format": self.report_format,
        });
        if self.report_kind == "access" {
            params["from"] = serde_json::json!(self.report_target);
            params["to"] = serde_json::json!(self.report_access_to);
        }
        params
    }

    pub(crate) fn generate_report(&mut self) {
        let params = self.report_params();
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("report.generate", &params) {
            Ok(result) => {
                self.report_content = result.get("content").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                let rows = result.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.report_status = format!("{}: {} · {}", self.language.t("Report"), rows, self.report_format);
            }
            Err(err) => {
                self.report_content.clear();
                self.report_status = format!("{}: {err}", self.language.t("Report failed"));
            }
        }
    }

    pub(crate) fn save_report(&mut self) {
        let mut params = self.report_params();
        params["path"] = serde_json::json!(self.report_save_path);
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("report.generate", &params) {
            Ok(result) => {
                let bytes = result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.report_status = format!("{}: {} ({bytes})", self.language.t("Report saved"), self.report_save_path);
            }
            Err(err) => self.report_status = format!("{}: {err}", self.language.t("Report failed")),
        }
    }

    pub(crate) fn export_chart_to(&mut self, path: &str, width: u32, height: u32) {
        let mut params = self.report_params();
        params["format"] = serde_json::json!(self.report_chart_format);
        params["path"] = serde_json::json!(path);
        params["width"] = serde_json::json!(width);
        params["height"] = serde_json::json!(height);
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("report.chart", &params) {
            Ok(result) => {
                let bytes = result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.report_status = format!("{}: {path} ({bytes} · {width}x{height})", self.language.t("Chart exported"));
            }
            Err(err) => self.report_status = format!("{}: {err}", self.language.t("Chart export failed")),
        }
    }

    pub(crate) fn export_chart(&mut self) {
        let path = format!("dist/report-chart.{}", self.report_chart_format);
        self.export_chart_to(&path, self.report_width, self.report_height);
    }

    pub(crate) fn draw_report(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("Report"));
        ui.horizontal(|ui| {
            ui.label(self.language.t("Kind"));
            egui::ComboBox::from_id_salt("report-kind").selected_text(&self.report_kind).show_ui(ui, |ui| {
                for kind in ["orbit", "access", "object"] {
                    ui.selectable_value(&mut self.report_kind, kind.to_string(), kind);
                }
            });
            egui::ComboBox::from_id_salt("report-format").selected_text(&self.report_format).show_ui(ui, |ui| {
                for format in ["txt", "csv"] {
                    ui.selectable_value(&mut self.report_format, format.to_string(), format);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(if self.report_kind == "access" { self.language.t("From") } else { self.language.t("Target") });
            ui.add(egui::TextEdit::singleline(&mut self.report_target).desired_width(140.0));
        });
        if self.report_kind == "access" {
            ui.horizontal(|ui| {
                ui.label(self.language.t("To"));
                ui.add(egui::TextEdit::singleline(&mut self.report_access_to).desired_width(140.0));
            });
        }
        ui.horizontal(|ui| {
            if ui.button(self.language.t("Generate")).clicked() {
                self.generate_report();
            }
            if ui.button(self.language.t("Save")).clicked() {
                self.save_report();
            }
            ui.add(egui::TextEdit::singleline(&mut self.report_save_path).desired_width(160.0));
        });
        egui::ScrollArea::vertical().max_height(180.0).id_salt("report-preview").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.report_content).desired_rows(10).desired_width(f32::INFINITY).interactive(false));
        });
        ui.horizontal(|ui| {
            ui.label(self.language.t("Chart"));
            egui::ComboBox::from_id_salt("chart-format").selected_text(&self.report_chart_format).show_ui(ui, |ui| {
                for format in ["svg", "png"] {
                    ui.selectable_value(&mut self.report_chart_format, format.to_string(), format);
                }
            });
            ui.add(egui::DragValue::new(&mut self.report_width).range(1..=4096).prefix("w "));
            ui.add(egui::DragValue::new(&mut self.report_height).range(1..=4096).prefix("h "));
            if ui.button(self.language.t("Export chart")).clicked() {
                self.export_chart();
            }
        });
        ui.label(&self.report_status);
    }
}
