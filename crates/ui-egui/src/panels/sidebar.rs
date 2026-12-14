//! Object tree, properties and legend.

use crate::*;

impl StkApp {
    pub(crate) fn draw_tree(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("Scenario tree"));
        let scenario = self.engine.lock().ok().and_then(|engine| engine.scenario.clone());
        if let Some(scenario) = &scenario {
            ui.label(&scenario.name);
            if scenario_has_no_objects(scenario) {
                ui.label(self.language.t("Empty scenario"));
                ui.horizontal_wrapped(|ui| {
                    for (kind, label) in [
                        (CreateKind::Satellite, "Add satellite"),
                        (CreateKind::Facility, "Add facility"),
                        (CreateKind::Target, "Add target"),
                        (CreateKind::Sensor, "Add sensor"),
                    ] {
                        if ui.small_button(self.language.t(label)).clicked() {
                            self.create_dialog = Some(CreateDialog::new(kind));
                        }
                    }
                });
            }
        }
        ui.separator();
        let rows = scenario.as_ref().map(object_tree).unwrap_or_default();
        self.draw_universe_node(ui, "milky-way", &rows, 0);
    }

    pub(crate) fn draw_universe_node(&mut self, ui: &mut egui::Ui, id: &str, rows: &[TreeRow], depth: u8) {
        // Catalog ancestry is bounded even if future catalog data accidentally introduces a cycle.
        if depth > 16 {
            return;
        }
        let Some(node) = universe::node(id) else { return };
        let label = match node.body {
            Some(body) => {
                let quality = if self.spice_positions.contains_key(id) {
                    "kernel"
                } else if self.spice_kernel_unavailable.contains(id) {
                    "kernel state unavailable"
                } else {
                    body.ephemeris_status()
                };
                format!("{} · {quality}", body.name)
            }
            None => {
                if id == "milky-way" {
                    "Milky Way · schematic hierarchy".to_string()
                } else {
                    "Solar System".to_string()
                }
            }
        };
        let expanded = matches!(id, "milky-way" | "solar-system" | "sun" | "earth") || rows.iter().any(|row| body_slug(row.body) == id);
        let header = egui::CollapsingHeader::new(label).id_salt(("universe-node", id)).default_open(expanded).show(ui, |ui| {
            for child in universe::nodes().iter().filter(|child| child.parent == Some(id)) {
                self.draw_universe_node(ui, child.id, rows, depth + 1);
            }
            for row in rows.iter().filter(|row| body_slug(row.body) == id) {
                self.draw_mission_tree_row(ui, row);
            }
        });
        if header.header_response.clicked() {
            self.pending_focus = Some(id.to_string());
        }
    }

    pub(crate) fn draw_mission_tree_row(&mut self, ui: &mut egui::Ui, row: &TreeRow) {
        let name = row.name.clone();
        let hidden = self.hidden.contains(&name);
        let mut context_action: Option<ObjectAction> = None;
        let mut toggle = false;
        ui.horizontal(|ui| {
            ui.add_space(16.0 * row.depth as f32);
            let eye = if hidden { icons::Icon::Hidden } else { icons::Icon::Visible };
            if icons::button(ui, eye, 16.0, self.language.t(if hidden { "show" } else { "hide" })).clicked() {
                toggle = true;
            }
            let color = Color32::from_rgb(kind_color(row.kind)[0], kind_color(row.kind)[1], kind_color(row.kind)[2]);
            icons::show(ui, icons::kind_icon(row.kind), 16.0, color);
            let label = match row.propagator {
                Some(propagator) => format!("{} [{}]", row.name, propagator.as_str()),
                None => row.name.clone(),
            };
            let text = if hidden { egui::RichText::new(label).weak() } else { egui::RichText::new(label) };
            let response = ui.selectable_label(self.selected.as_deref() == Some(name.as_str()), text);
            if response.clicked() {
                self.selected = Some(name.clone());
            }
            if response.double_clicked() {
                self.pending_focus = Some(name.clone());
            }
            response.context_menu(|ui| {
                if ui.button(self.language.t("New satellite")).clicked() {
                    context_action = Some(ObjectAction::Create(CreateKind::Satellite));
                    ui.close();
                }
                if ui.button(self.language.t("New facility")).clicked() {
                    context_action = Some(ObjectAction::Create(CreateKind::Facility));
                    ui.close();
                }
                if ui.button(self.language.t("New target")).clicked() {
                    context_action = Some(ObjectAction::Create(CreateKind::Target));
                    ui.close();
                }
                if ui.button(self.language.t("New sensor")).clicked() {
                    context_action = Some(ObjectAction::Create(CreateKind::Sensor));
                    ui.close();
                }
                ui.separator();
                if ui.button(self.language.t("Rename")).clicked() {
                    context_action = Some(ObjectAction::Rename(name.clone()));
                    ui.close();
                }
                if ui.button(self.language.t("Delete")).clicked() {
                    context_action = Some(ObjectAction::Delete(name.clone()));
                    ui.close();
                }
                if ui.button(self.language.t(if hidden { "show" } else { "hide" })).clicked() {
                    context_action = Some(ObjectAction::ToggleHidden(name.clone()));
                    ui.close();
                }
            });
        });
        if toggle {
            self.hidden.remove(&name);
            if !hidden {
                self.hidden.insert(name.clone());
            }
        }
        if let Some(action) = context_action {
            self.pending_object = Some(action);
        }
    }

    pub(crate) fn draw_properties(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("Properties"));
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            ui.label("No scenario loaded");
            return;
        };
        egui::CollapsingHeader::new(self.language.t("Scenario properties")).default_open(false).show(ui, |ui| {
            ui.label(format!("{}: {}", self.language.t("Name"), scenario.name));
            ui.label(format!(
                "{}: {}",
                self.language.t("Clock"),
                engine.current_epoch().map(|epoch| format_clock(scenario, epoch)).unwrap_or_else(|_| "—".into())
            ));
            ui.label(format!("{}: {}", self.language.t("Start"), scenario.start.tai_seconds_f64()));
            ui.label(format!(
                "{}: {:.1} min",
                self.language.t("Duration"),
                scenario.stop.duration_since(scenario.start).map_or(f64::NAN, |span| span.seconds_f64() / 60.0)
            ));
            ui.label(format!("{}: {}", self.language.t("Central body"), scenario.central_body.as_str()));
            ui.label(format!("{}: {}", self.language.t("Display frame"), frame_label(self.language, self.display_frame)));
            ui.label(format!(
                "{}: {}  {}: {}",
                self.language.t("Units"),
                scenario.display.length_unit.symbol(),
                self.language.t("Time format"),
                scenario.display.time_format.as_str()
            ));
            ui.label(format!("{}: {} v{}", self.language.t("Policy"), scenario.policy_id, scenario.policy_version));
            if ui.button(self.language.t("Edit scenario")).clicked() {
                self.scenario_edit = Some(ScenarioEditDraft {
                    name: scenario.name.clone(),
                    epoch: scenario.epoch.to_utc().map(|utc| utc.format("%Y-%m-%dT%H:%M:%S%.9fZ").to_string()).unwrap_or_default(),
                    duration_minutes: scenario.stop.duration_since(scenario.start).map_or(f64::NAN, |span| span.seconds_f64() / 60.0),
                    unit: scenario.display.length_unit,
                    time_format: scenario.display.time_format,
                    error: String::new(),
                });
            }
            for note in &self.notes {
                ui.colored_label(Color32::from_rgb(220, 175, 120), note);
            }
        });
        ui.separator();
        let Some(name) = self.selected.clone() else {
            ui.label(egui::RichText::new(self.language.t("Nothing selected")).color(Color32::from_rgb(150, 175, 200)));
            let add_label = self.language.t("Add");
            ui.menu_button(add_label, |ui| {
                if ui.button(self.language.t("New satellite")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Satellite));
                    ui.close();
                }
                if ui.button(self.language.t("New facility")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Facility));
                    ui.close();
                }
                if ui.button(self.language.t("New target")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Target));
                    ui.close();
                }
                if ui.button(self.language.t("New sensor")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Sensor));
                    ui.close();
                }
            });
            return;
        };
        let Some(object) = scenario.object(&name) else {
            ui.label("Selected object is gone");
            return;
        };
        ui.label(egui::RichText::new(format!("{}  ({})", object.name(), kind_text(self.language, object.kind()))).strong());
        ui.separator();
        if self.edit_for.as_deref() != Some(object.name()) {
            self.edit_for = Some(object.name().to_string());
            match object {
                ObjectRef::Facility(facility) => {
                    self.edit.lat = facility.lat_deg;
                    self.edit.lon = facility.lon_deg;
                    self.edit.height = facility.height_km;
                    self.edit.mask = facility.elevation_mask_deg;
                }
                ObjectRef::Target(target) => {
                    self.edit.lat = target.lat_deg;
                    self.edit.lon = target.lon_deg;
                    self.edit.height = target.height_km;
                    self.edit.mask = target.elevation_mask_deg;
                }
                ObjectRef::Sensor(sensor) => {
                    match &sensor.fov {
                        SensorFov::Cone { half_angle_deg } => {
                            self.edit.rect = false;
                            self.edit.half = *half_angle_deg;
                        }
                        SensorFov::Rectangular { half_width_deg, half_height_deg } => {
                            self.edit.rect = true;
                            self.edit.half_w = *half_width_deg;
                            self.edit.half_h = *half_height_deg;
                        }
                    }
                    match &sensor.boresight {
                        Boresight::Fixed { az_deg, el_deg } => {
                            self.edit.tracking = false;
                            self.edit.az = *az_deg;
                            self.edit.el = *el_deg;
                        }
                        Boresight::Tracking { target } => {
                            self.edit.tracking = true;
                            self.edit.target = target.clone();
                        }
                    }
                }
                ObjectRef::Satellite(_) => {}
            }
        }
        match object {
            ObjectRef::Satellite(satellite) => {
                if ui.button(self.language.t("Edit satellite")).clicked() {
                    self.satellite_edit = Some(SatelliteEditDraft::from_satellite(satellite));
                }
                ui.label(format!("{}: {}", self.language.t("Body"), scenario_body_label(satellite.body)));
                let orbit_type = if satellite.orbit_source.elements().is_some() {
                    "Elements"
                } else if satellite.orbit_source.spk_target().is_some() {
                    "SPK"
                } else {
                    "TLE"
                };
                ui.label(format!("{}: {}", self.language.t("Orbit type"), self.language.t(orbit_type)));
                if let Some(orbit) = satellite.orbit_summary() {
                    ui.label(format!("{}: {:.3} deg", self.language.t("Inclination"), orbit.inclination_deg));
                    ui.label(format!("{}: {:.3} deg", self.language.t("RAAN"), orbit.raan_deg));
                    ui.label(format!("{}: {:.6}", self.language.t("Eccentricity"), orbit.eccentricity));
                    ui.label(format!("{}: {:.3} min", self.language.t("Period"), orbit.period_minutes));
                    ui.label(format!("{}: {}", self.language.t("Semi-major axis"), format_length(scenario, orbit.semi_major_axis_km)));
                } else if let Some(elements) = satellite.orbit_source.elements() {
                    ui.label(format!("{}: {}", self.language.t("Semi-major axis"), format_length(scenario, elements.semi_major_axis_km)));
                    ui.label(format!("{}: {:.6}", self.language.t("Eccentricity"), elements.eccentricity));
                    ui.label(format!("{}: {:.3} deg", self.language.t("Inclination"), elements.inclination_deg));
                    ui.label(format!("{}: {:.3} deg", self.language.t("RAAN"), elements.raan_deg));
                    ui.label(format!("{}: {}", self.language.t("Epoch: TAI seconds since 2000-01-01T00:00:00 UTC"), elements.epoch_tai));
                    ui.label(format!("{}: ICRF", self.language.t("Frame")));
                    ui.label(self.language.t("unavailable"));
                } else {
                    ui.label(self.language.t("unavailable"));
                }
                let mission = self.gm_validation.mission(&engine).snapshot();
                let state = mission.as_ref().map_or_else(
                    || engine.interactive_mission_state(&satellite.name, stkcraft_scenario::Frame::Icrf, engine.minutes),
                    |mission| mission.mission_state(&satellite.name, stkcraft_scenario::Frame::Icrf, engine.minutes),
                );
                if let (Ok(state), Ok(host)) = (state, engine.mission_host_position(satellite.body, engine.minutes)) {
                    ui.label(format!("{}: {}", self.language.t("Radius"), format_length(scenario, (state.position - host).norm())));
                }
                ui.separator();
                if let Some((current_propagator, hpop)) = satellite.orbit_source.tle_model() {
                    ui.label(format!("{}: {}", self.language.t("Propagator"), current_propagator.as_str()));
                    let mut propagator = current_propagator;
                    egui::ComboBox::from_id_salt("Propagator").selected_text(propagator.as_str()).show_ui(ui, |ui| {
                        for candidate in [Propagator::Sgp4, Propagator::TwoBody, Propagator::J2, Propagator::J4, Propagator::Hpop] {
                            ui.selectable_value(&mut propagator, candidate, candidate.as_str());
                        }
                    });
                    if propagator != current_propagator {
                        self.pending_propagator = Some((satellite.name.clone(), propagator));
                    }
                    match hpop {
                        Some(hpop) => ui.label(format!(
                            "HPOP: degree {}, drag {}, srp {}, 3rd body {}, step {:.1} s",
                            hpop.gravity_degree, hpop.drag, hpop.srp, hpop.third_body, hpop.step_seconds
                        )),
                        None if current_propagator == Propagator::Hpop => ui.label("HPOP: defaults (degree 8, step 60 s)"),
                        None => ui.label(self.language.t("HPOP: not configured")),
                    };
                }
            }
            ObjectRef::Facility(facility) => {
                ui.label(format!("{}: {}", self.language.t("Body"), scenario_body_label(facility.body)));
                ui.label(format!("height: {}", format_length(scenario, facility.height_km)));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.edit.lat).speed(0.001).prefix("lat ").suffix(" deg"));
                    ui.add(egui::DragValue::new(&mut self.edit.lon).speed(0.001).prefix("lon ").suffix(" deg"));
                });
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.edit.height).speed(0.01).prefix("h ").suffix(" km"));
                    ui.add(egui::DragValue::new(&mut self.edit.mask).speed(0.1).prefix("mask ").suffix(" deg"));
                });
                if ui.button(self.language.t("Apply facility")).clicked() {
                    self.pending_edit = Some(PendingEdit::Facility {
                        name: facility.name.clone(),
                        lat: self.edit.lat,
                        lon: self.edit.lon,
                        height: self.edit.height,
                        mask: self.edit.mask,
                    });
                }
            }
            ObjectRef::Target(target) => {
                ui.label(format!("{}: {}", self.language.t("Body"), scenario_body_label(target.body)));
                ui.label(format!("height: {}", format_length(scenario, target.height_km)));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.edit.lat).speed(0.001).prefix("lat ").suffix(" deg"));
                    ui.add(egui::DragValue::new(&mut self.edit.lon).speed(0.001).prefix("lon ").suffix(" deg"));
                });
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.edit.height).speed(0.01).prefix("h ").suffix(" km"));
                    ui.add(egui::DragValue::new(&mut self.edit.mask).speed(0.1).prefix("mask ").suffix(" deg"));
                });
                if ui.button(self.language.t("Apply target")).clicked() {
                    self.pending_edit = Some(PendingEdit::Target {
                        name: target.name.clone(),
                        lat: self.edit.lat,
                        lon: self.edit.lon,
                        height: self.edit.height,
                        mask: self.edit.mask,
                    });
                }
            }
            ObjectRef::Sensor(sensor) => {
                ui.label(format!("parent: {}", sensor.parent));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.edit.rect, false, "Cone");
                    ui.selectable_value(&mut self.edit.rect, true, "Rectangular");
                });
                if self.edit.rect {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.half_w).speed(0.1).prefix("half width ").suffix(" deg"));
                        ui.add(egui::DragValue::new(&mut self.edit.half_h).speed(0.1).prefix("half height ").suffix(" deg"));
                    });
                } else {
                    ui.add(egui::DragValue::new(&mut self.edit.half).speed(0.1).prefix("half angle ").suffix(" deg"));
                }
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.edit.tracking, false, "Fixed boresight");
                    ui.selectable_value(&mut self.edit.tracking, true, "Tracking");
                });
                if self.edit.tracking {
                    let targets: Vec<String> = scenario
                        .satellites
                        .iter()
                        .map(|object| object.name.clone())
                        .chain(scenario.facilities.iter().map(|object| object.name.clone()))
                        .chain(scenario.targets.iter().map(|object| object.name.clone()))
                        .collect();
                    egui::ComboBox::from_id_salt("tracking-target").selected_text(self.edit.target.clone()).show_ui(ui, |ui| {
                        for name in &targets {
                            ui.selectable_value(&mut self.edit.target, name.clone(), name);
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.az).speed(0.1).prefix("az ").suffix(" deg"));
                        ui.add(egui::DragValue::new(&mut self.edit.el).speed(0.1).prefix("el ").suffix(" deg"));
                    });
                }
                if ui.button(self.language.t("Apply sensor")).clicked() {
                    self.pending_edit = Some(PendingEdit::Sensor {
                        name: sensor.name.clone(),
                        rect: self.edit.rect,
                        half: self.edit.half,
                        half_w: self.edit.half_w,
                        half_h: self.edit.half_h,
                        tracking: self.edit.tracking,
                        target: self.edit.target.clone(),
                        az: self.edit.az,
                        el: self.edit.el,
                    });
                }
            }
        }
    }

    pub(crate) fn draw_legend(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("Legend"));
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            return;
        };
        for kind in [ObjectKind::Satellite, ObjectKind::Facility, ObjectKind::Target, ObjectKind::Sensor] {
            ui.label(egui::RichText::new(kind_label(self.language, kind)).strong());
            let names: Vec<(String, [u8; 3])> = match kind {
                ObjectKind::Satellite => scenario.satellites.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Facility => scenario.facilities.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Target => scenario.targets.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Sensor => scenario.sensors.iter().map(|object| (object.name.clone(), object.color)).collect(),
            };
            if names.is_empty() {
                ui.label(egui::RichText::new(format!("  {}", self.language.t("(none)"))).weak());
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
