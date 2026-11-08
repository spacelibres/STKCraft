//! Thin egui shell: panels read engine state and call engine commands; no business logic here.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{Align2, Color32, FontId, Stroke};
use serde_json::json;
use stkcraft_engine::{Engine, engine_tai};
use stkcraft_render::{Camera, build_map, build_scene_with_camera, map_object_position, object_screen_position};
use stkcraft_scenario::{LengthUnit, ObjectKind, ObjectRef, Scenario, TimeFormat};
use stkcraft_time::{format_julian_date, format_mjd, format_utc, format_utcg};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Globe,
    Map,
}

/// Time span of a scenario in minutes after the epoch (0 .. duration).
pub fn time_range(scenario: &Scenario) -> (f64, f64) {
    let span = (scenario.stop.0 - scenario.start.0) / 60.0;
    if span.is_finite() && span > 0.0 { (0.0, span) } else { (0.0, 1.0) }
}

/// Advance the clock by a wall-clock delta, speed multiplier and playback range.
pub fn advance_minutes(minutes: f64, dt_seconds: f64, speed: f64, range: (f64, f64)) -> f64 {
    if !minutes.is_finite() || !dt_seconds.is_finite() || !speed.is_finite() || !range.1.is_finite() {
        return range.0;
    }
    let span = (range.1 - range.0).max(1.0);
    let next = minutes + dt_seconds * speed / 60.0;
    range.0 + (next - range.0).rem_euclid(span)
}

/// One row of the grouped object tree; sensors are depth 1 under their parent.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    pub name: String,
    pub kind: ObjectKind,
    pub depth: usize,
}

/// Flatten the scenario into grouped rows: satellites (with child sensors), facilities
/// (with child sensors), targets, then any orphan sensors.
pub fn object_tree(scenario: &Scenario) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    for satellite in &scenario.satellites {
        rows.push(TreeRow { name: satellite.name.clone(), kind: ObjectKind::Satellite, depth: 0 });
        for sensor in scenario.sensors.iter().filter(|sensor| sensor.parent == satellite.name) {
            rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 1 });
        }
    }
    for facility in &scenario.facilities {
        rows.push(TreeRow { name: facility.name.clone(), kind: ObjectKind::Facility, depth: 0 });
        for sensor in scenario.sensors.iter().filter(|sensor| sensor.parent == facility.name) {
            rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 1 });
        }
    }
    for target in &scenario.targets {
        rows.push(TreeRow { name: target.name.clone(), kind: ObjectKind::Target, depth: 0 });
    }
    for sensor in &scenario.sensors {
        let known = scenario.satellites.iter().any(|satellite| satellite.name == sensor.parent)
            || scenario.facilities.iter().any(|facility| facility.name == sensor.parent);
        if !known {
            rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 0 });
        }
    }
    rows
}

/// Render a length in the scenario display unit.
pub fn format_length(scenario: &Scenario, km: f64) -> String {
    let unit = scenario.display.length_unit;
    format!("{:.3} {}", unit.from_km(km), unit.symbol())
}

/// Format the current engine time according to the scenario display format.
pub fn format_clock(scenario: &Scenario, tai: stkcraft_time::TaiSeconds) -> String {
    let formatted = match scenario.display.time_format {
        TimeFormat::Iso => format_utc(tai),
        TimeFormat::UtcG => format_utcg(tai),
        TimeFormat::Jd => format_julian_date(tai),
        TimeFormat::Mjd => format_mjd(tai),
    };
    formatted.unwrap_or_else(|_| "—".to_string())
}

fn kind_label(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Satellite => "Satellites",
        ObjectKind::Facility => "Facilities",
        ObjectKind::Target => "Targets",
        ObjectKind::Sensor => "Sensors",
    }
}

fn kind_color(kind: ObjectKind) -> [u8; 3] {
    match kind {
        ObjectKind::Satellite => [80, 200, 255],
        ObjectKind::Facility => [110, 220, 150],
        ObjectKind::Target => [235, 170, 90],
        ObjectKind::Sensor => [210, 140, 235],
    }
}

pub struct StkApp {
    engine: Arc<Mutex<Engine>>,
    playing: bool,
    speed: f64,
    view: View,
    camera: Camera,
    selected: Option<String>,
    save_path: String,
    status: String,
}

impl StkApp {
    pub fn new(engine: Arc<Mutex<Engine>>) -> Self {
        Self {
            engine,
            playing: false,
            speed: 60.0,
            view: View::Globe,
            camera: Camera::default(),
            selected: None,
            save_path: "stkcraft-save.stkcraft".to_string(),
            status: String::new(),
        }
    }

    fn advance(&mut self, dt_seconds: f64) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let range = engine.scenario.as_ref().map(time_range).unwrap_or((0.0, 1.0));
        engine.minutes = advance_minutes(engine.minutes, dt_seconds, self.speed, range);
    }

    fn undo(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("edit.undo", &Default::default()) {
            Ok(_) => self.status = "Undo".to_string(),
            Err(err) => self.status = format!("Undo: {err}"),
        }
        drop(engine);
        self.forget_missing_selection();
    }

    fn redo(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("edit.redo", &Default::default()) {
            Ok(_) => self.status = "Redo".to_string(),
            Err(err) => self.status = format!("Redo: {err}"),
        }
        drop(engine);
        self.forget_missing_selection();
    }

    fn forget_missing_selection(&mut self) {
        let Some(name) = self.selected.clone() else {
            return;
        };
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let exists = engine.scenario.as_ref().is_some_and(|scenario| scenario.object(&name).is_some());
        if !exists {
            self.selected = None;
        }
    }

    fn set_unit(&mut self, unit: LengthUnit) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute("units.set", &json!({ "lengthUnit": unit.symbol() })) {
            Ok(_) => format!("Unit: {}", unit.symbol()),
            Err(err) => format!("Unit: {err}"),
        };
    }

    fn set_time_format(&mut self, format: TimeFormat) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute("time.format", &json!({ "format": format.as_str() })) {
            Ok(_) => format!("Time format: {}", format.as_str()),
            Err(err) => format!("Time format: {err}"),
        };
    }

    fn save(&mut self) {
        let path = PathBuf::from(self.save_path.trim());
        if path.as_os_str().is_empty() {
            self.status = "Save: path is empty".to_string();
            return;
        }
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute("scenario.save", &json!({ "path": path.to_string_lossy() })) {
            Ok(result) => format!("Saved {} ({} bytes)", path.display(), result.get("bytes").and_then(|v| v.as_u64()).unwrap_or(0)),
            Err(err) => format!("Save failed: {err}"),
        };
    }

    fn load(&mut self) {
        let path = PathBuf::from(self.save_path.trim());
        if path.as_os_str().is_empty() {
            self.status = "Load: path is empty".to_string();
            return;
        }
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("scenario.load", &json!({ "path": path.to_string_lossy() })) {
            Ok(_) => {
                self.selected = None;
                self.status = format!("Loaded {}", path.display());
            }
            Err(err) => self.status = format!("Load failed: {err}"),
        }
    }

    fn draw_canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, egui::Sense::drag());
        if response.dragged() && self.view == View::Globe {
            let delta = response.drag_delta();
            self.camera.drag(delta.x, delta.y);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 10, 16));
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            painter.text(rect.center(), Align2::CENTER_CENTER, "No scenario loaded", FontId::proportional(18.0), Color32::from_rgb(160, 180, 200));
            return;
        };
        let width = rect.width().max(1.0) as u32;
        let height = rect.height().max(1.0) as u32;
        let scene = match self.view {
            View::Globe => build_scene_with_camera(scenario, engine.minutes, self.camera, width, height),
            View::Map => build_map(scenario, engine.minutes, width, height),
        };
        for disk in &scene.disks {
            painter.circle_filled(
                egui::pos2(rect.min.x + disk.x, rect.min.y + disk.y),
                disk.radius,
                Color32::from_rgb(disk.color[0], disk.color[1], disk.color[2]),
            );
        }
        for line in &scene.lines {
            let color = Color32::from_rgb(line.color[0], line.color[1], line.color[2]);
            let stroke = Stroke::new(line.width.max(1.0), color);
            for pair in line.points.windows(2) {
                if let [a, b] = pair {
                    painter.line_segment([egui::pos2(rect.min.x + a.0, rect.min.y + a.1), egui::pos2(rect.min.x + b.0, rect.min.y + b.1)], stroke);
                }
            }
        }
        for point in &scene.points {
            let color = Color32::from_rgb(point.color[0], point.color[1], point.color[2]);
            let center = egui::pos2(rect.min.x + point.x, rect.min.y + point.y);
            painter.circle_filled(center, point.radius, color);
            painter.circle_stroke(center, point.radius + 1.5, Stroke::new(1.0, Color32::from_rgb(235, 245, 255)));
        }
        for label in &scene.labels {
            painter.text(
                egui::pos2(rect.min.x + label.x, rect.min.y + label.y),
                Align2::LEFT_BOTTOM,
                &label.text,
                FontId::proportional(12.0),
                Color32::from_rgb(label.color[0], label.color[1], label.color[2]),
            );
        }
        if let Some(name) = self.selected.as_deref() {
            let position = match self.view {
                View::Globe => object_screen_position(scenario, name, engine.minutes, self.camera, width, height),
                View::Map => map_object_position(scenario, name, engine.minutes, width, height),
            };
            if let Some((x, y)) = position {
                painter.circle_stroke(egui::pos2(rect.min.x + x, rect.min.y + y), 9.0, Stroke::new(2.0, Color32::WHITE));
            }
        }
        if self.view == View::Globe {
            painter.text(
                egui::pos2(rect.left() + 12.0, rect.bottom() - 8.0),
                Align2::LEFT_BOTTOM,
                format!("drag to orbit  yaw {:.2}  pitch {:.2}", self.camera.yaw, self.camera.pitch),
                FontId::proportional(11.0),
                Color32::from_rgb(110, 135, 160),
            );
        }
    }

    fn draw_tree(&mut self, ui: &mut egui::Ui) {
        ui.heading("Scenario tree");
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            ui.label("No scenario loaded");
            return;
        };
        ui.label(&scenario.name);
        ui.separator();
        let rows = object_tree(scenario);
        let mut current_group: Option<ObjectKind> = None;
        for row in &rows {
            if row.depth == 0 && current_group != Some(row.kind) {
                current_group = Some(row.kind);
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} ({})",
                        kind_label(row.kind),
                        rows.iter().filter(|candidate| candidate.depth == 0 && candidate.kind == row.kind).count()
                    ))
                    .strong(),
                );
            }
            ui.horizontal(|ui| {
                ui.add_space(16.0 * row.depth as f32);
                let color = Color32::from_rgb(kind_color(row.kind)[0], kind_color(row.kind)[1], kind_color(row.kind)[2]);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, color);
                if ui.selectable_label(self.selected.as_deref() == Some(row.name.as_str()), &row.name).clicked() {
                    self.selected = Some(row.name.clone());
                }
            });
        }
    }

    fn draw_properties(&mut self, ui: &mut egui::Ui) {
        ui.heading("Properties");
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            ui.label("No scenario loaded");
            return;
        };
        let Some(name) = self.selected.clone() else {
            ui.label("Select an object in the tree or legend");
            return;
        };
        let Some(object) = scenario.object(&name) else {
            ui.label("Selected object is gone");
            return;
        };
        ui.label(egui::RichText::new(format!("{}  ({})", object.name(), object.kind().as_str())).strong());
        ui.separator();
        match object {
            ObjectRef::Satellite(satellite) => {
                let orbit = satellite.orbit_summary();
                ui.label(format!("inclination: {:.3} deg", orbit.inclination_deg));
                ui.label(format!("RAAN: {:.3} deg", orbit.raan_deg));
                ui.label(format!("eccentricity: {:.6}", orbit.eccentricity));
                ui.label(format!("period: {:.3} min", orbit.period_minutes));
                ui.label(format!("semi-major axis: {}", format_length(scenario, orbit.semi_major_axis_km)));
                if let Ok(position) = scenario.state_eci(&satellite.name, engine.minutes) {
                    ui.label(format!("|r|: {}", format_length(scenario, position.norm())));
                }
            }
            ObjectRef::Facility(facility) => {
                ui.label(format!("latitude: {:.4} deg", facility.lat_deg));
                ui.label(format!("longitude: {:.4} deg", facility.lon_deg));
                ui.label(format!("height: {}", format_length(scenario, facility.height_km)));
            }
            ObjectRef::Target(target) => {
                ui.label(format!("latitude: {:.4} deg", target.lat_deg));
                ui.label(format!("longitude: {:.4} deg", target.lon_deg));
                ui.label(format!("height: {}", format_length(scenario, target.height_km)));
            }
            ObjectRef::Sensor(sensor) => {
                ui.label(format!("parent: {}", sensor.parent));
                ui.label(format!("half angle: {:.3} deg", sensor.half_angle_deg));
                ui.label(format!("azimuth: {:.3} deg", sensor.az_deg));
                ui.label(format!("elevation: {:.3} deg", sensor.el_deg));
            }
        }
        ui.separator();
        ui.label(format!("policy: {} v{}", scenario.policy_id, scenario.policy_version));
        ui.label(format!("unit: {}", scenario.display.length_unit.symbol()));
        ui.label(format!("time format: {}", scenario.display.time_format.as_str()));
        ui.label(format!("clock: {}", format_clock(scenario, engine_tai(&engine))));
    }

    fn draw_legend(&mut self, ui: &mut egui::Ui) {
        ui.heading("Legend");
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            return;
        };
        for kind in [ObjectKind::Satellite, ObjectKind::Facility, ObjectKind::Target, ObjectKind::Sensor] {
            ui.label(egui::RichText::new(kind_label(kind)).strong());
            let names: Vec<(String, [u8; 3])> = match kind {
                ObjectKind::Satellite => scenario.satellites.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Facility => scenario.facilities.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Target => scenario.targets.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Sensor => scenario.sensors.iter().map(|object| (object.name.clone(), object.color)).collect(),
            };
            if names.is_empty() {
                ui.label(egui::RichText::new("  (none)").weak());
            }
            for (name, color) in names {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(color[0], color[1], color[2]));
                    if ui.selectable_label(self.selected.as_deref() == Some(name.as_str()), &name).clicked() {
                        self.selected = Some(name.clone());
                    }
                });
            }
        }
    }
}

impl StkApp {
    /// Draw the whole shell into a root Ui (also used by the headless test).
    pub fn show(&mut self, ui: &mut egui::Ui) {
        if self.playing {
            let dt = ui.ctx().input(|i| i.stable_dt) as f64;
            self.advance(dt);
            ui.ctx().request_repaint();
        }
        let wants_keyboard = ui.ctx().egui_wants_keyboard_input();
        let (undo_key, redo_key, redo_shift_key) = ui.ctx().input(|i| {
            let ctrl = i.modifiers.command || i.modifiers.ctrl;
            (
                ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                ctrl && i.key_pressed(egui::Key::Y),
                ctrl && i.modifiers.shift && i.key_pressed(egui::Key::Z),
            )
        });
        if !wants_keyboard {
            if undo_key {
                self.undo();
            }
            if redo_key || redo_shift_key {
                self.redo();
            }
        }
        let (range, can_undo, can_redo) = {
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let range = engine.scenario.as_ref().map(time_range).unwrap_or((0.0, 1.0));
            (range, engine.can_undo(), engine.can_redo())
        };

        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("STKCraft");
                ui.separator();
                if ui.button(if self.playing { "Pause" } else { "Play" }).clicked() {
                    self.playing = !self.playing;
                }
                if ui.button("Reset time").clicked() {
                    if let Ok(mut engine) = self.engine.lock() {
                        engine.minutes = range.0;
                    }
                }
                ui.separator();
                ui.selectable_value(&mut self.view, View::Globe, "3D Globe");
                ui.selectable_value(&mut self.view, View::Map, "2D Map");
                if self.view == View::Globe && ui.button("Reset camera").clicked() {
                    self.camera.reset();
                }
                ui.separator();
                ui.menu_button("Edit", |ui| {
                    if ui.add_enabled(can_undo, egui::Button::new("Undo")).clicked() {
                        self.undo();
                        ui.close();
                    }
                    if ui.add_enabled(can_redo, egui::Button::new("Redo")).clicked() {
                        self.redo();
                        ui.close();
                    }
                });
                if ui.add_enabled(can_undo, egui::Button::new("Undo")).clicked() {
                    self.undo();
                }
                if ui.add_enabled(can_redo, egui::Button::new("Redo")).clicked() {
                    self.redo();
                }
                ui.separator();
                if let Ok(engine) = self.engine.lock() {
                    if let Some(scenario) = &engine.scenario {
                        ui.label(format_clock(scenario, engine_tai(&engine)));
                    }
                    ui.label(format!("{:.1} min", engine.minutes));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Units");
                let mut unit = self
                    .engine
                    .lock()
                    .ok()
                    .and_then(|engine| engine.scenario.as_ref().map(|scenario| scenario.display.length_unit))
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("unit").selected_text(unit.symbol()).show_ui(ui, |ui| {
                    for candidate in [LengthUnit::Km, LengthUnit::Mi, LengthUnit::Nm] {
                        ui.selectable_value(&mut unit, candidate, candidate.symbol());
                    }
                });
                if Some(unit) != self.engine.lock().ok().and_then(|engine| engine.scenario.as_ref().map(|scenario| scenario.display.length_unit)) {
                    self.set_unit(unit);
                }
                ui.separator();
                ui.label("Time");
                let mut format = self
                    .engine
                    .lock()
                    .ok()
                    .and_then(|engine| engine.scenario.as_ref().map(|scenario| scenario.display.time_format))
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("time-format").selected_text(format.as_str()).show_ui(ui, |ui| {
                    for candidate in [TimeFormat::Iso, TimeFormat::UtcG, TimeFormat::Jd, TimeFormat::Mjd] {
                        ui.selectable_value(&mut format, candidate, candidate.as_str());
                    }
                });
                if Some(format) != self.engine.lock().ok().and_then(|engine| engine.scenario.as_ref().map(|scenario| scenario.display.time_format)) {
                    self.set_time_format(format);
                }
                ui.separator();
                ui.label("File");
                ui.add_sized([260.0, 18.0], egui::TextEdit::singleline(&mut self.save_path));
                if ui.button("Save").clicked() {
                    self.save();
                }
                if ui.button("Load").clicked() {
                    self.load();
                }
                if !self.status.is_empty() {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(160, 190, 210), &self.status);
                }
            });
        });

        egui::Panel::bottom("time").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Time");
                let mut minutes = self.engine.lock().map(|engine| engine.minutes).unwrap_or(range.0);
                let slider_width = (ui.available_width() - 260.0).max(120.0);
                if ui.add_sized([slider_width, 18.0], egui::Slider::new(&mut minutes, range.0..=range.1).show_value(false)).changed() {
                    if let Ok(mut engine) = self.engine.lock() {
                        engine.minutes = minutes;
                    }
                }
                ui.label(format!("{minutes:.1} / {:.1} min", range.1));
                ui.separator();
                for speed in [1.0_f64, 60.0, 600.0] {
                    let label = format!("{speed:.0}x");
                    if ui.selectable_label((self.speed - speed).abs() < f64::EPSILON, label).clicked() {
                        self.speed = speed;
                    }
                }
            });
        });

        egui::Panel::left("tree").show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.draw_tree(ui);
            });
        });

        egui::Panel::right("right").show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.draw_properties(ui);
                ui.separator();
                self.draw_legend(ui);
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            self.draw_canvas(ui);
        });
    }
}

impl eframe::App for StkApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine_with_objects() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Default::default()).unwrap();
        if let Some(scenario) = engine.scenario.as_mut() {
            scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
            scenario.add_target("TARGET-1", 35.0, -120.0, 0.0, None).unwrap();
            scenario.add_sensor("STATION-SENSOR", "STATION", 30.0, 45.0, 10.0, None).unwrap();
        }
        engine
    }

    #[test]
    fn time_range_is_seven_days_for_sample() {
        let s = Scenario::sample();
        let (start, stop) = time_range(&s);
        assert!((start - 0.0).abs() < f64::EPSILON);
        assert!((stop - 10_080.0).abs() < 1.0);
    }

    #[test]
    fn advance_wraps_within_range() {
        let range = (0.0, 100.0);
        assert!((advance_minutes(0.0, 60.0, 1.0, range) - 1.0).abs() < 1e-9);
        assert!((advance_minutes(99.0, 120.0, 1.0, range) - 1.0).abs() < 1e-9);
        assert_eq!(advance_minutes(f64::NAN, 60.0, 1.0, range), 0.0);
    }

    #[test]
    fn camera_drag_updates_orientation() {
        let mut camera = Camera::default();
        let before = camera.yaw;
        camera.drag(10.0, 0.0);
        assert!((camera.yaw - before).abs() > 0.0);
    }

    #[test]
    fn object_tree_groups_and_nests_sensors() {
        let engine = engine_with_objects();
        let scenario = engine.scenario.as_ref().unwrap();
        let rows = object_tree(scenario);
        let satellites: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Satellite).collect();
        let facilities: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Facility).collect();
        let targets: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Target).collect();
        let sensors: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Sensor).collect();
        assert_eq!(satellites.len(), 2);
        assert_eq!(facilities.len(), 1);
        assert_eq!(targets.len(), 1);
        assert_eq!(sensors.len(), 1);
        assert_eq!(sensors[0].depth, 1);
        let facility_index = rows.iter().position(|row| row.name == "STATION").unwrap();
        assert_eq!(rows[facility_index + 1].name, "STATION-SENSOR");
    }

    #[test]
    fn display_unit_and_time_format_are_used() {
        let engine = engine_with_objects();
        let mut scenario = engine.scenario.as_ref().unwrap().clone();
        scenario.display.length_unit = LengthUnit::Mi;
        assert!(format_length(&scenario, 100.0).contains("mi"));
        scenario.display.length_unit = LengthUnit::Km;
        assert!(format_length(&scenario, 100.0).contains("km"));
        scenario.display.time_format = TimeFormat::Jd;
        let jd = format_clock(&scenario, scenario.epoch);
        scenario.display.time_format = TimeFormat::Iso;
        let iso = format_clock(&scenario, scenario.epoch);
        assert!(jd.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-'));
        assert!(iso.contains('T') && iso.ends_with('Z'));
    }

    #[test]
    fn save_and_load_round_trip() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let dir = std::env::temp_dir().join("stkcraft-ui-save-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scenario.stkcraft");
        let mut app = StkApp::new(shared);
        app.save_path = path.display().to_string();
        app.save();
        assert!(path.exists(), "{}", app.status);
        app.load();
        assert!(app.status.starts_with("Loaded"), "{}", app.status);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn shell_draws_both_views_with_grouped_tree() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(shared);
        app.selected = Some("STATION".to_string());
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        app.view = View::Map;
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
    }
}
