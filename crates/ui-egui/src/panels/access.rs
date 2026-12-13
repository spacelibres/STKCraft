//! Access computation, overlay and panel.

use crate::*;

impl StkApp {
    pub(crate) fn access_overlay(&self) -> Option<AccessOverlay> {
        let (Some(from), Some(to)) = (self.access_from.clone(), self.access_to.clone()) else {
            return None;
        };
        if self.access_windows.is_empty() {
            return None;
        }
        Some(AccessOverlay { from, to, windows: self.access_windows.clone(), color: [110, 220, 255] })
    }

    pub(crate) fn compute_access(&mut self, from: &str, to: &str, start_minutes: f64, stop_minutes: f64) {
        let mut constraints = Vec::new();
        if self.access_min_elevation_on {
            constraints.push(serde_json::json!({"type": "minElevation", "minElevationDeg": self.access_min_elevation}));
        }
        if self.access_range_on {
            constraints.push(serde_json::json!({"type": "range", "minKm": self.access_range_min, "maxKm": self.access_range_max}));
        }
        if self.access_los {
            constraints.push(serde_json::json!("los"));
        }
        if self.access_cone_on {
            constraints.push(serde_json::json!({"type": "cone", "halfAngleDeg": self.access_cone_half}));
        }
        if self.access_rect_on {
            constraints.push(serde_json::json!({"type": "rect", "halfWidthDeg": self.access_rect_width, "halfHeightDeg": self.access_rect_height}));
        }
        if self.access_tracking {
            constraints.push(serde_json::json!("tracking"));
        }
        let params = serde_json::json!({
            "from": from,
            "to": to,
            "startMinutes": start_minutes,
            "stopMinutes": stop_minutes,
            "stepSeconds": 60.0,
            "toleranceSeconds": 1.0,
            "constraints": constraints,
        });
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("access.compute", &params) {
            Ok(result) => {
                let windows = result
                    .get("windows")
                    .and_then(serde_json::Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(|window| {
                                let start = window.get("startMinutes").and_then(serde_json::Value::as_f64)?;
                                let end = window.get("endMinutes").and_then(serde_json::Value::as_f64)?;
                                Some((start, end))
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                self.access_status = format!("{}: {} {}", self.language.t("Access"), windows.len(), self.language.t("window(s)"));
                self.access_windows = windows;
            }
            Err(err) => {
                self.access_windows.clear();
                self.access_status = format!("Access failed: {err}");
            }
        }
    }

    pub(crate) fn draw_access(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("Access"));
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            return;
        };
        let names: Vec<String> = scenario
            .satellites
            .iter()
            .map(|object| object.name.clone())
            .chain(scenario.facilities.iter().map(|object| object.name.clone()))
            .chain(scenario.sensors.iter().map(|object| object.name.clone()))
            .collect();
        if self.access_from.is_none() {
            self.access_from = scenario
                .facilities
                .first()
                .map(|object| object.name.clone())
                .or_else(|| scenario.satellites.first().map(|object| object.name.clone()));
        }
        if self.access_to.is_none() {
            self.access_to = scenario.satellites.first().map(|object| object.name.clone());
        }
        ui.horizontal(|ui| {
            ui.label(self.language.t("From"));
            let mut from = self.access_from.clone();
            egui::ComboBox::from_id_salt("access-from").selected_text(from.clone().unwrap_or_else(|| "—".to_string())).show_ui(ui, |ui| {
                for name in &names {
                    ui.selectable_value(&mut from, Some(name.clone()), name);
                }
            });
            self.access_from = from;
        });
        ui.horizontal(|ui| {
            ui.label(self.language.t("To"));
            let mut to = self.access_to.clone();
            egui::ComboBox::from_id_salt("access-to").selected_text(to.clone().unwrap_or_else(|| "—".to_string())).show_ui(ui, |ui| {
                for name in &names {
                    ui.selectable_value(&mut to, Some(name.clone()), name);
                }
            });
            self.access_to = to;
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.access_min_elevation_on, self.language.t("min elevation"));
            ui.add(egui::DragValue::new(&mut self.access_min_elevation).speed(0.5).suffix(" deg"));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.access_range_on, self.language.t("range"));
            ui.add(egui::DragValue::new(&mut self.access_range_min).speed(10.0).prefix("min ").suffix(" km"));
            ui.add(egui::DragValue::new(&mut self.access_range_max).speed(10.0).prefix("max ").suffix(" km"));
        });
        ui.checkbox(&mut self.access_los, self.language.t("line of sight (Earth occultation)"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.access_cone_on, self.language.t("cone"));
            ui.add(egui::DragValue::new(&mut self.access_cone_half).speed(0.5).suffix(" deg half-angle"));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.access_rect_on, self.language.t("rect"));
            ui.add(egui::DragValue::new(&mut self.access_rect_width).speed(0.5).suffix(" deg half-width"));
            ui.add(egui::DragValue::new(&mut self.access_rect_height).speed(0.5).suffix(" deg half-height"));
        });
        ui.checkbox(&mut self.access_tracking, self.language.t("tracking"));
        if ui.button(self.language.t("Compute access")).clicked() {
            self.pending_access_compute = true;
        }
        ui.label(&self.access_status);
        for (index, (start, stop)) in self.access_windows.iter().enumerate().take(24) {
            let format_offset = |minutes: f64| {
                stkcraft_time::TimeSpan::from_seconds_f64(minutes * 60.0)
                    .and_then(|span| scenario.epoch.checked_add(span))
                    .map(|epoch| format_clock(scenario, epoch))
                    .unwrap_or_else(|_| "—".into())
            };
            let start_text = format_offset(*start);
            let stop_text = format_offset(*stop);
            ui.label(format!("#{} {} → {} ({:.1} min)", index + 1, start_text, stop_text, stop - start));
        }
    }
}
