//! Report, chart and PNG export actions and the report panel.

use crate::*;
use stkcraft_engine::MissionSnapshot;

impl StkApp {
    /// Scene PNG export (Orbit2d, universe views or map) from the same verified mission snapshot
    /// as the interactive view. DEBUG contract `ui::export_png_to`: view, pixel size, GM source
    /// class, element satellite count, scenario epoch (TAI) and kernel generation in; an outcome
    /// class out. The export path, object names and error texts are never recorded.
    pub(crate) fn export_png_to(&mut self, path: &str, width: u32, height: u32) {
        // The export writes exactly the inputs of the view it exports: refresh the view's cached
        // scene inputs for the current epoch, as the next frame would, then use them.
        self.refresh_spice_positions();
        // A poisoned engine lock leaves no engine to trace through; nothing is written.
        let Ok(guard) = self.engine.lock() else {
            return;
        };
        let engine: &Engine = &guard;
        let trace_scope = engine.debug_trace_scope();
        let verified = self.gm_validation.mission(engine);
        let gm_source = verified.class();
        let mission = verified.snapshot();
        let mut analytic = Vec::new();
        let (outcome, status) = match self.scene_inputs_gate(engine) {
            Ok(()) => {
                let mut options = SceneOptions::from_inputs(self.view_scene_inputs(engine, mission.as_ref()));
                options.selected = self.selected.clone();
                self.export_png_outcome(engine, mission.as_ref(), options, path, (width, height), &mut analytic)
            }
            Err("kernel_error") => ("scene_error", format!("Export PNG: {}", self.spice_error.as_deref().unwrap_or("scene inputs unavailable"))),
            Err(_) => ("refused_stale_scene_inputs", "Export PNG: scene inputs changed; retry export".to_string()),
        };
        if matches!(outcome, "exported" | "render_error" | "unavailable_on_web") {
            self.frame_selected = false;
        }
        let elements = engine.scenario.as_ref().map_or(0, |scenario| {
            scenario.satellites.iter().filter(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_))).count()
        });
        let view = self.view.trace_name();
        stkcraft_trace::function_result("ui::export_png_to", || {
            stkcraft_trace::json!({
                "input": {"view": view, "width_px": width, "height_px": height, "gm_source": gm_source, "element_satellites": elements,
                    "epoch_tai": engine.current_epoch().ok().and_then(|epoch| epoch.parts().ok()), "time_scale": "TAI",
                    "kernel_generation": engine.kernel_generation()},
                "output": {"outcome": outcome, "analytic_bodies": analytic},
            })
        });
        drop(trace_scope);
        self.status = status;
    }

    /// Export presentation on top of the view's scene inputs: only the map body. Every scene input,
    /// trajectories included, already comes from `view_scene_inputs`.
    pub(crate) fn export_options(&self, mut options: SceneOptions) -> SceneOptions {
        options.map_body = Some(self.central_body.body_id().to_string());
        options
    }

    /// The world the Orbit2d and universe exports render, resolved like the interactive view.
    pub(crate) fn export_world(
        &self,
        engine: &Engine,
        mission: Option<&MissionSnapshot<'_>>,
        options: &SceneOptions,
    ) -> Result<WorldSnapshot, String> {
        let scenario = engine.scenario.as_ref().ok_or_else(|| "no scenario".to_string())?;
        WorldSnapshot::build_with_resolvers(
            scenario,
            engine.minutes,
            options,
            &|name, frame, minutes| export_state(engine, mission, name, frame, minutes),
            &|body, minutes| engine.mission_host_position(body, minutes),
        )
        .map_err(|error| error.to_string())
    }

    fn export_png_outcome(
        &self,
        engine: &Engine,
        mission: Option<&MissionSnapshot<'_>>,
        options: SceneOptions,
        path: &str,
        (width, height): (u32, u32),
        analytic: &mut Vec<&'static str>,
    ) -> (&'static str, String) {
        let label = self.language.t("Export PNG");
        let Some(scenario) = &engine.scenario else {
            return ("no_scenario", "Export PNG: no scenario".to_string());
        };
        if !export_elements_resolve(engine, scenario, mission) {
            return (
                "refused_unverified_elements",
                format!("{label}: {}", self.language.t("Interactive element export unavailable pending background PCK verification")),
            );
        }
        if scenario.satellites.iter().any(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Spk(_))) {
            return (
                "refused_spk",
                format!("{label}: {}", self.language.t("SPK mission object export unavailable until coordinate-scale-aware states are implemented")),
            );
        }
        let options = self.export_options(options);
        let world = match self.export_world(engine, mission, &options) {
            Ok(world) => world,
            Err(error) => return ("scene_error", format!("{label}: {error}")),
        };
        if let Some(notice) = world.notices.first() {
            return ("refused_notice", format!("{label}: {}", scene_notice_text(self.language, notice)));
        }
        // Bodies drawn from the analytic ephemeris beside kernel bodies are labelled, not refused.
        *analytic = world.analytic_body_ids();
        let analytic_label = analytic_scene_label(self.language, analytic);
        #[cfg(not(target_arch = "wasm32"))]
        let overlay = self.access_overlay().filter(|access| access.active_at(engine.minutes));
        if self.view == View::Orbit2d {
            return match stkcraft_render::orbit2d::build(&world, self.central_body.body_id(), width, height, f64::from(self.camera.zoom)) {
                Ok(mut scene) => {
                    for (index, note) in analytic_label.iter().chain(scene.notes.iter()).take(5).enumerate() {
                        scene.labels.push(stkcraft_render::Label {
                            x: 8.0,
                            y: 16.0 + index as f32 * 13.0,
                            text: note.clone(),
                            color: [235, 185, 95],
                        });
                    }
                    match render_png(&scene, width, height, Path::new(path)) {
                        Ok(()) => ("exported", format!("Exported {path} ({width}x{height})")),
                        Err(error) => ("render_error", format!("Export PNG failed: {error}")),
                    }
                }
                Err(error) => ("render_error", format!("Export PNG failed: {error}")),
            };
        }
        if self.view != View::Map {
            #[cfg(not(target_arch = "wasm32"))]
            {
                return match (|| {
                    let mut world = world;
                    if let Some(access) = &overlay {
                        world.add_access(&access.from, &access.to, access.color)?;
                    }
                    let mut camera = self.universe.camera.clone();
                    camera.set_reference(self.display_frame, &world)?;
                    universe::render_png(&world, &camera, width, height, self.selected.as_deref(), Path::new(path))
                })() {
                    // The 3D raster carries no text, so the label goes with the status line.
                    Ok(()) => (
                        "exported",
                        match &analytic_label {
                            Some(line) => format!("Exported {path} ({width}x{height}); {line}"),
                            None => format!("Exported {path} ({width}x{height})"),
                        },
                    ),
                    Err(err) => ("render_error", format!("Export PNG failed: {err}")),
                };
            }
            #[cfg(target_arch = "wasm32")]
            {
                return ("unavailable_on_web", "3D PNG export is not available on web yet".to_string());
            }
        }
        let mut scene = build_map_with_options(
            scenario,
            engine.minutes,
            width,
            height,
            &options,
            &|name, frame, t| export_state(engine, mission, name, frame, t),
            &|body, t| engine.mission_host_position(body, t),
        );
        // The map draws only its terminator Sun from the scene bodies; label it like the 3D views and
        // report the map's own list, not the 3D world's.
        *analytic = scene.analytic_bodies.clone();
        let notes: Vec<String> = analytic_scene_label(self.language, analytic).into_iter().chain(scene.notes.iter().cloned()).take(4).collect();
        for (index, note) in notes.into_iter().enumerate() {
            scene.labels.push(stkcraft_render::Label { x: 8.0, y: 16.0 + index as f32 * 13.0, text: note, color: [235, 185, 95] });
        }
        match render_png(&scene, width, height, Path::new(path)) {
            Ok(()) => ("exported", format!("Exported {path} ({width}x{height})")),
            Err(err) => ("render_error", format!("Export PNG failed: {err}")),
        }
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

/// The export's single state resolver: the verified snapshot when present, otherwise the
/// interactive resolver (reached only for scenarios without element satellites).
fn export_state(
    engine: &Engine,
    mission: Option<&MissionSnapshot<'_>>,
    name: &str,
    frame: stkcraft_scenario::Frame,
    minutes: f64,
) -> Result<stkcraft_scenario::ObjectState, stkcraft_scenario::ScenarioError> {
    mission.map_or_else(|| engine.interactive_mission_state(name, frame, minutes), |mission| mission.mission_state(name, frame, minutes))
}

/// Element satellites, and sensors on them, are exported only when every one resolves from the
/// verified snapshot: an unverified GM refuses the export instead of dropping the object.
fn export_elements_resolve(engine: &Engine, scenario: &Scenario, mission: Option<&MissionSnapshot<'_>>) -> bool {
    let elements: Vec<&str> = scenario
        .satellites
        .iter()
        .filter(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_)))
        .map(|satellite| satellite.name.as_str())
        .collect();
    if elements.is_empty() {
        return true;
    }
    let Some(mission) = mission else {
        return false;
    };
    let sensors = scenario.sensors.iter().filter(|sensor| elements.contains(&sensor.parent.as_str())).map(|sensor| sensor.name.as_str());
    elements.iter().copied().chain(sensors).all(|name| mission.mission_state(name, stkcraft_scenario::Frame::Icrf, engine.minutes).is_ok())
}
