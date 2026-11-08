//! Thin egui shell: panels read engine state and draw render primitives; no business logic here.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::sync::{Arc, Mutex};

use egui::{Align2, Color32, FontId, Stroke};
use stkcraft_engine::{Engine, engine_tai};
use stkcraft_render::{Camera, build_map, build_scene_with_camera};
use stkcraft_scenario::Scenario;
use stkcraft_time::format_utc;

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

pub struct StkApp {
    engine: Arc<Mutex<Engine>>,
    playing: bool,
    speed: f64,
    view: View,
    camera: Camera,
    selected: Option<usize>,
}

impl StkApp {
    pub fn new(engine: Arc<Mutex<Engine>>) -> Self {
        Self { engine, playing: false, speed: 60.0, view: View::Globe, camera: Camera::default(), selected: None }
    }

    fn advance(&mut self, dt_seconds: f64) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let range = engine.scenario.as_ref().map(time_range).unwrap_or((0.0, 1.0));
        engine.minutes = advance_minutes(engine.minutes, dt_seconds, self.speed, range);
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
        for (index, point) in scene.points.iter().enumerate() {
            let color = Color32::from_rgb(point.color[0], point.color[1], point.color[2]);
            let center = egui::pos2(rect.min.x + point.x, rect.min.y + point.y);
            painter.circle_filled(center, point.radius, color);
            painter.circle_stroke(center, point.radius + 1.5, Stroke::new(1.0, Color32::from_rgb(235, 245, 255)));
            if self.selected == Some(index) {
                painter.circle_stroke(center, point.radius + 6.0, Stroke::new(2.0, Color32::WHITE));
            }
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
}

impl StkApp {
    /// Draw the whole shell into a root Ui (also used by the headless test).
    pub fn show(&mut self, ui: &mut egui::Ui) {
        if self.playing {
            let dt = ui.ctx().input(|i| i.stable_dt) as f64;
            self.advance(dt);
            ui.ctx().request_repaint();
        }
        let range = self.engine.lock().ok().and_then(|e| e.scenario.as_ref().map(time_range)).unwrap_or((0.0, 1.0));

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
                if let Ok(engine) = self.engine.lock() {
                    ui.label(format!("UTC {}", format_utc(engine_tai(&engine)).unwrap_or_default()));
                    ui.label(format!("{:.1} min", engine.minutes));
                }
            });
        });

        egui::Panel::bottom("time").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Time");
                let mut minutes = self.engine.lock().map(|e| e.minutes).unwrap_or(range.0);
                let slider = egui::Slider::new(&mut minutes, range.0..=range.1).show_value(false);
                let slider_width = (ui.available_width() - 170.0).max(120.0);
                if ui.add_sized([slider_width, 18.0], slider).changed() {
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
            for (index, sat) in scenario.satellites.iter().enumerate() {
                let selected = self.selected == Some(index);
                if ui.selectable_label(selected, format!("satellite  {}", sat.name)).clicked() {
                    self.selected = Some(index);
                }
            }
            ui.separator();
            if let Some((index, sat)) = scenario.satellites.iter().enumerate().find(|(i, _)| Some(*i) == self.selected) {
                ui.label(format!("Selected: {}", sat.name));
                let orbit = sat.orbit_summary();
                ui.label(format!("inclination {:.2} deg", orbit.inclination_deg));
                ui.label(format!("period {:.2} min", orbit.period_minutes));
                ui.label(format!("semi-major {:.1} km", orbit.semi_major_axis_km));
                ui.label(format!("eccentricity {:.5}", orbit.eccentricity));
                if let Ok(position) = scenario.state_eci(&sat.name, engine.minutes) {
                    ui.label(format!("r = {:.1} km", (position.x * position.x + position.y * position.y + position.z * position.z).sqrt()));
                }
                let _ = index;
            }
        });

        egui::Panel::right("legend").show(ui, |ui| {
            ui.heading("Objects");
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let Some(scenario) = &engine.scenario else {
                return;
            };
            for (index, sat) in scenario.satellites.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(sat.color[0], sat.color[1], sat.color[2]));
                    if ui.selectable_label(self.selected == Some(index), &sat.name).clicked() {
                        self.selected = Some(index);
                    }
                });
            }
            ui.separator();
            ui.label("Colour = orbit / ground track");
            ui.label("Click an object to select it");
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
    fn shell_draws_both_views_headlessly() {
        let mut engine = Engine::new();
        let _ = engine.execute("scenario.sample", &Default::default());
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(shared);
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))), ..Default::default() };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        app.view = View::Map;
        app.selected = Some(0);
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
    }
}
