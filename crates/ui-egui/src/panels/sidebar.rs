//! Object tree, properties and legend.

use crate::*;

impl StkApp {
    pub(crate) fn draw_tree(&mut self, ui: &mut egui::Ui) {
        let shared = self.engine.clone();
        let guard = shared.lock().ok();
        let scenario = guard.as_ref().and_then(|e| e.scenario.as_ref());
        self.refresh_selection(scenario);
        let instance = scenario.map(Scenario::identity);
        let rows = scenario.map(object_tree).unwrap_or_default();
        let title = scenario.map(|s| s.name.clone());
        let empty = scenario.is_some_and(scenario_has_no_objects);
        drop(guard);
        if let Some(title) = title {
            ui.label(title);
            if empty {
                ui.label(self.language.t("Empty scenario"));
                ui.horizontal_wrapped(|ui| {
                    for (kind, label) in [
                        (CreateKind::Satellite, "Add satellite"),
                        (CreateKind::Facility, "Add facility"),
                        (CreateKind::Target, "Add target"),
                        (CreateKind::Sensor, "Add sensor"),
                        (CreateKind::Constellation, "New constellation"),
                    ] {
                        if icons::button(
                            ui,
                            match kind {
                                CreateKind::Satellite => Icon::Satellite,
                                CreateKind::Facility => Icon::Facility,
                                CreateKind::Target => Icon::Target,
                                CreateKind::Sensor => Icon::Sensor,
                                CreateKind::Constellation => Icon::Stack,
                            },
                            18.,
                            self.language.t(label),
                        )
                        .clicked()
                        {
                            self.create_dialog = Some(CreateDialog::new(kind));
                        }
                    }
                });
            }
        }
        if let Some(name) = self.selected.clone() {
            ui.horizontal_wrapped(|ui| {
                if icons::button(ui, Icon::Properties, 18., self.language.t("Properties")).clicked() {
                    self.run_command("ui.selection.properties");
                }
                ui.strong(name);
            });
        }
        ui.separator();
        if let Some(expected) = instance.as_ref() {
            for (kind, label) in [(ObjectKind::Constellation, "Constellations"), (ObjectKind::Chain, "Chains")] {
                let mut groups = rows.iter().filter(|r| r.kind == kind).peekable();
                if groups.peek().is_none() {
                    continue;
                }
                ui.strong(self.language.t(label));
                for row in groups {
                    ui.push_id(row.object_id, |ui| self.draw_mission_tree_row(ui, row, expected));
                }
                ui.separator();
            }
        }
        if self.windows.timeline
            && let Some(expected) = instance.as_ref()
        {
            // The editor needs direct access to the rows that own the tracks.
            // Keep catalog navigation available below without duplicating rows.
            let mut body = None;
            for row in &rows {
                let Some(owner) = row.body else { continue };
                if body != Some(owner) {
                    ui.strong(scenario_body_label(owner));
                    body = Some(owner);
                }
                ui.push_id(row.object_id, |ui| self.draw_mission_tree_row(ui, row, expected));
            }
            ui.separator();
            self.draw_universe_node(ui, "milky-way", &[], 0, None);
        } else {
            self.draw_universe_node(ui, "milky-way", &rows, 0, instance.as_ref());
        }
        stkcraft_trace::function_result(
            "ui::draw_tree",
            || json!({"input":{"rows":rows.len(),"scenario":instance.is_some()},"output":{"selected":self.selected.is_some()}}),
        );
    }

    pub(crate) fn draw_universe_node(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        rows: &[TreeRow],
        depth: u8,
        instance: Option<&stkcraft_scenario::ScenarioIdentity>,
    ) {
        // Catalog ancestry is bounded even if future catalog data accidentally introduces a cycle.
        let Some(node) = universe::node(id).filter(|_| depth <= 16) else {
            stkcraft_trace::function_result("ui::draw_universe_node", || json!({"input":{"depth":depth},"error":"invalid_node"}));
            return;
        };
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
        let expanded =
            matches!(id, "milky-way" | "solar-system" | "sun" | "earth") || rows.iter().any(|row| row.body.is_some_and(|b| body_slug(b) == id));
        let header = egui::CollapsingHeader::new(label).id_salt(("universe-node", id)).default_open(expanded).show(ui, |ui| {
            for child in universe::nodes().iter().filter(|child| child.parent == Some(id)) {
                self.draw_universe_node(ui, child.id, rows, depth + 1, instance);
            }
            for row in rows.iter().filter(|row| row.body.is_some_and(|b| body_slug(b) == id)) {
                if let Some(expected) = instance {
                    ui.push_id(row.object_id, |ui| self.draw_mission_tree_row(ui, row, expected));
                }
            }
        });
        if header.header_response.clicked() {
            self.pending_focus = Some(id.to_string());
        }
        stkcraft_trace::function_result(
            "ui::draw_universe_node",
            || json!({"input":{"depth":depth,"rows":rows.len()},"output":{"clicked":header.header_response.clicked(),"expanded":header.body_response.is_some()}}),
        );
    }

    pub(crate) fn draw_mission_tree_row(&mut self, ui: &mut egui::Ui, row: &TreeRow, expected: &stkcraft_scenario::ScenarioIdentity) {
        let name = row.name.clone();
        let hidden = self.hidden.contains(&name);
        let mut context_action: Option<ObjectAction> = None;
        let mut toggle = false;
        ui.horizontal(|ui| {
            ui.add_space(16.0 * row.depth as f32);
            let eye = if hidden { icons::Icon::Hidden } else { icons::Icon::Visible };
            if row.body.is_some() && icons::button(ui, eye, 16.0, self.language.t(if hidden { "show" } else { "hide" })).clicked() {
                toggle = true;
            }
            let color = kind_color(row.kind);
            icons::show(ui, icons::kind_icon(row.kind), 16.0, color);
            let label = match row.propagator {
                Some(propagator) => format!("{} [{}]", row.name, propagator.as_str()),
                None => row.name.clone(),
            };
            let text = if hidden { egui::RichText::new(label).weak() } else { egui::RichText::new(label) };
            let response = ui.selectable_label(self.selected.as_deref() == Some(name.as_str()), text);
            if response.clicked() {
                let shared = self.engine.clone();
                if shared.lock().is_ok_and(|e| self.choose_object(&e, row.object_id, expected)) {
                    ui.ctx().request_repaint();
                    if response.double_clicked() {
                        self.run_command("ui.selection.properties");
                    }
                }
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
                if ui.button(self.language.t("New constellation")).clicked() {
                    context_action = Some(ObjectAction::Create(CreateKind::Constellation));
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
                if row.body.is_some() && ui.button(self.language.t(if hidden { "show" } else { "hide" })).clicked() {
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
        stkcraft_trace::function_result(
            "ui::draw_mission_tree_row",
            || json!({"input":{"object_id":row.object_id,"hidden":hidden},"output":{"selected":self.selected.as_deref()==Some(&name),"toggled":toggle}}),
        );
    }

    pub(crate) fn draw_properties(&mut self, ui: &mut egui::Ui) {
        let lang = self.language;
        let colors = Tokens::get();
        ui.spacing_mut().item_spacing.y = 6.;
        ui.spacing_mut().interact_size.y = 24.;
        let shared = self.engine.clone();
        let Ok(engine) = shared.lock() else {
            stkcraft_trace::function_result("ui::draw_properties", || json!({"input":{"engine":false},"error":"lock"}));
            return;
        };
        self.refresh_selection(engine.scenario.as_ref());
        stkcraft_trace::function_result(
            "ui::draw_properties",
            || json!({"input":{"scenario":engine.scenario.is_some()},"output":{"object_id":self.selected.as_deref().and_then(|n|engine.scenario.as_ref()?.object(n)).map(ObjectRef::id)}}),
        );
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
            for (label, at) in [("Start", scenario.start), ("End", scenario.stop)] {
                ui.label(format!("{}  {}", self.language.t(label), format_clock(scenario, at)));
            }
            if let Ok(span) = scenario.stop.duration_since(scenario.start) {
                ui.label(format!("{}  {}", self.language.t("Duration"), crate::timeline::duration_label(span.seconds_f64() / 60.)));
            }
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
            if icons::button(ui, Icon::Edit, 18., self.language.t("Edit scenario")).clicked() && self.scenario_edit.is_none() {
                self.scenario_edit = ScenarioEditDraft::read(&engine, None);
                if self.scenario_edit.is_none() {
                    self.status = self.language.t("Analysis period unavailable in UTC").to_owned();
                }
            }
            for note in &self.notes {
                ui.colored_label(Tokens::get().warn, note);
            }
        });
        ui.separator();
        let Some(name) = self.selected.clone() else {
            ui.label(egui::RichText::new(self.language.t("Nothing selected")).color(colors.text_dim));
            let add_label = self.language.t("Add");
            egui::Popup::menu(&icons::button(ui, Icon::Add, 18., add_label)).show(|ui| {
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
                if ui.button(self.language.t("New constellation")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Constellation));
                    ui.close();
                }
            });
            return;
        };
        let Some(object) = scenario.object(&name) else {
            ui.label("Selected object is gone");
            return;
        };
        ui.horizontal(|ui| {
            icons::show(ui, icons::kind_icon(object.kind()), 16., colors.icon);
            ui.add(egui::Label::new(egui::RichText::new(object.name()).strong().size(15.)).truncate()).on_hover_text(object.name());
            ui.colored_label(colors.text_dim, kind_text(lang, object.kind()));
        });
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
                    self.edit = EditBuffers::default();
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
                        Boresight::NadirEci => self.edit.pointing = PointingMode::NadirEci,
                        Boresight::NadirEcf => self.edit.pointing = PointingMode::NadirEcf,
                        Boresight::Fixed { az_deg, el_deg } => {
                            self.edit.pointing = PointingMode::Fixed;
                            self.edit.az = *az_deg;
                            self.edit.el = *el_deg;
                        }
                        Boresight::Tracking { target } => {
                            self.edit.pointing = PointingMode::Tracking;
                            self.edit.target = target.clone();
                        }
                    }
                }
                ObjectRef::Satellite(_) | ObjectRef::Constellation(_) | ObjectRef::Chain(_) => {}
            }
        }
        let ground_body = match object {
            ObjectRef::Facility(f) => Some(f.body),
            ObjectRef::Target(t) => Some(t.body),
            _ => None,
        };
        if let Some(body) = ground_body {
            let edit = &mut self.edit;
            let field = (ui.available_width() * 0.55).clamp(96., 180.);
            let key_width = (ui.available_width() - field - 16.).clamp(88., 148.);
            egui::Grid::new("ground-properties").num_columns(2).spacing(egui::vec2(12., 6.)).show(ui, |ui| {
                ui.colored_label(colors.text_dim, lang.t("Body"));
                ui.label(scenario_body_label(body));
                ui.end_row();
                for (key, value, speed, unit) in [
                    ("Latitude", &mut edit.lat, 0.001, "°"),
                    ("Longitude", &mut edit.lon, 0.001, "°"),
                    ("Height", &mut edit.height, 0.01, " km"),
                    ("min elevation", &mut edit.mask, 0.1, "°"),
                ] {
                    let response = ui
                        .allocate_ui_with_layout(egui::vec2(key_width, 24.), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(egui::RichText::new(lang.t(key)).color(colors.text_dim)).truncate()).on_hover_text(lang.t(key))
                        })
                        .inner;
                    ui.add_sized([field, 24.], egui::DragValue::new(value).speed(speed).suffix(unit)).labelled_by(response.id);
                    ui.end_row();
                }
            });
            ui.add_space(4.);
        }
        match object {
            ObjectRef::Chain(chain) => {
                let highlights = self.chain_highlights(&engine, &chain.name);
                let endpoint = |id| scenario.object_by_id(id).map_or("—", |o| o.name());
                for (i, link) in chain.definition.connections.iter().enumerate() {
                    let title = format!("{:02}  {} → {}", i + 1, endpoint(link.from_id), endpoint(link.to_id));
                    let active = highlights.iter().find(|(ids, _)| *ids == (link.from_id, link.to_id));
                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 16.), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let (slot, _) = ui.allocate_exact_size(egui::vec2(16., 16.), egui::Sense::hover());
                        if let Some((_, color)) = active {
                            icons::paint(ui.painter(), slot, Icon::Link, *color);
                        }
                        ui.add(egui::Label::new(&title).truncate()).on_hover_text(title);
                    });
                }
                if icons::button(ui, Icon::Link, 18., lang.t("Compute chain")).clicked() {
                    let name = chain.name.clone();
                    drop(engine);
                    self.open_chain(&name);
                }
            }
            ObjectRef::Constellation(group) => {
                let members = group.member_ids.iter().copied().collect::<std::collections::HashSet<_>>();
                let choices =
                    scenario.objects().into_iter().filter(|o| !matches!(o, ObjectRef::Constellation(_) | ObjectRef::Chain(_))).collect::<Vec<_>>();
                ui.label(format!("{}  {} / {}", lang.t("Members"), members.len(), choices.len()));
                egui::ScrollArea::vertical().id_salt(("members", group.object_id)).max_height(320.).show_rows(ui, 24., choices.len(), |ui, range| {
                    for item in choices.get(range).unwrap_or_default() {
                        let id = item.id();
                        let mut checked = members.contains(&id);
                        ui.push_id(id, |ui| {
                            ui.horizontal(|ui| {
                                icons::show(ui, icons::kind_icon(item.kind()), 16., kind_color(item.kind()));
                                let response = ui.add(egui::Checkbox::without_text(&mut checked));
                                let label = ui.add(egui::Label::new(item.name()).truncate().sense(egui::Sense::click())).on_hover_text(item.name());
                                if label.clicked() {
                                    checked = !checked;
                                }
                                if response.changed() || label.clicked() {
                                    let mut ids = group.member_ids.clone();
                                    if checked {
                                        ids.push(id)
                                    } else {
                                        ids.retain(|x| *x != id)
                                    }
                                    self.pending_edit = engine
                                        .scene_revision()
                                        .map(|r| (r, PendingEdit::Constellation { name: group.name.clone(), member_ids: ids }));
                                }
                            })
                        });
                    }
                });
            }
            ObjectRef::Satellite(satellite) => {
                if icons::button(ui, Icon::Edit, 18., lang.t("Edit satellite")).clicked() {
                    self.satellite_edit = Some(SatelliteEditDraft::from_satellite(satellite));
                }
                let source = &satellite.orbit_source;
                let orbit_type = if source.oem().is_some() {
                    "CCSDS OEM"
                } else if source.elements().is_some() {
                    lang.t("Elements")
                } else if source.spk_target().is_some() {
                    "SPK"
                } else {
                    "TLE"
                };
                egui::Grid::new("satellite-source").num_columns(2).spacing(egui::vec2(12., 6.)).show(ui, |ui| {
                    ui.colored_label(colors.text_dim, lang.t("Body"));
                    ui.label(scenario_body_label(satellite.body));
                    ui.end_row();
                    ui.colored_label(colors.text_dim, lang.t("Orbit type"));
                    ui.label(orbit_type);
                    ui.end_row();
                    if let Some(oem) = source.oem() {
                        ui.colored_label(colors.text_dim, "SHA-256");
                        ui.monospace(oem.sha256.get(..12).unwrap_or("—")).on_hover_text(&oem.sha256);
                        ui.end_row();
                        if let Ok((first, last)) = oem.coverage() {
                            for (key, t) in [("Start", first), ("End", last)] {
                                ui.colored_label(colors.text_dim, lang.t(key));
                                ui.monospace(format_clock(scenario, t));
                                ui.end_row();
                            }
                        }
                    }
                });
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
                } else if source.oem().is_none() {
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
                if let Some((current_propagator, hpop)) = satellite.orbit_source.resolved_tle_model() {
                    let mut propagator = current_propagator;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(lang.t("Propagator"));
                        egui::ComboBox::from_id_salt("Propagator").selected_text(propagator.as_str()).show_ui(ui, |ui| {
                            for candidate in Propagator::ALL {
                                ui.selectable_value(&mut propagator, candidate, candidate.as_str());
                            }
                        });
                        if let Some(config) = hpop {
                            ui.monospace(config.integrator.as_str().to_ascii_uppercase()).on_hover_text(lang.t("Integrator"));
                        }
                    });
                    if propagator != current_propagator {
                        self.pending_propagator = Some((satellite.name.clone(), propagator));
                    }
                    stkcraft_trace::function_result(
                        "ui::draw_properties::tle",
                        || json!({"input":{"object_id":ObjectRef::Satellite(satellite).id()},"output":{"model":current_propagator,"hpop":hpop},"error":false}),
                    );
                    if let Some(config) = hpop {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.;
                            for (icon, label, value) in [
                                (Icon::Globe, "Gravity degree", config.gravity_degree.to_string()),
                                (Icon::Time, "Step", format!("{} s", config.step_seconds)),
                            ] {
                                let detail = lang.t(label);
                                icons::show(ui, icon, 16., colors.icon).on_hover_text(detail);
                                let number = ui.monospace(&value);
                                number.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{detail} {value}")));
                                number.on_hover_text(detail);
                            }
                            ui.separator();
                            for (icon, label, on) in [
                                (Icon::Velocity, "Atmospheric drag", config.drag),
                                (Icon::Sun, "Solar radiation pressure", config.srp),
                                (Icon::Planet, "Third-body gravity", config.third_body),
                            ] {
                                let detail = format!("{} · {}", lang.t(label), lang.t(if on { "Enabled" } else { "Disabled" }));
                                let icon = icons::show(ui, icon, 16., if on { colors.accent } else { colors.text_dim });
                                icon.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &detail));
                                icon.on_hover_text(detail);
                            }
                        });
                    }
                }
            }
            ObjectRef::Facility(facility) => {
                if icons::button(ui, Icon::Apply, 18., self.language.t("Apply facility")).clicked() {
                    self.pending_edit = engine.scene_revision().map(|revision| {
                        (
                            revision,
                            PendingEdit::Facility {
                                name: facility.name.clone(),
                                lat: self.edit.lat,
                                lon: self.edit.lon,
                                height: self.edit.height,
                                mask: self.edit.mask,
                            },
                        )
                    });
                }
            }
            ObjectRef::Target(target) => {
                if icons::button(ui, Icon::Apply, 18., self.language.t("Apply target")).clicked() {
                    self.pending_edit = engine.scene_revision().map(|revision| {
                        (
                            revision,
                            PendingEdit::Target {
                                name: target.name.clone(),
                                lat: self.edit.lat,
                                lon: self.edit.lon,
                                height: self.edit.height,
                                mask: self.edit.mask,
                            },
                        )
                    });
                }
            }
            ObjectRef::Sensor(sensor) => {
                let lang = self.language;
                ui.label(format!("{}  {}", lang.t("Parent"), sensor.parent));
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.edit.rect, false, lang.t("Cone"));
                    ui.selectable_value(&mut self.edit.rect, true, lang.t("Rectangular"));
                });
                if self.edit.rect {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.half_w).speed(0.1).prefix(format!("{} ", lang.t("Half width"))).suffix("°"));
                        ui.add(egui::DragValue::new(&mut self.edit.half_h).speed(0.1).prefix(format!("{} ", lang.t("Half height"))).suffix("°"));
                    });
                } else {
                    ui.add(egui::DragValue::new(&mut self.edit.half).speed(0.1).prefix(format!("{} ", lang.t("Half angle"))).suffix("°"));
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.edit.pointing, PointingMode::Fixed, lang.t("Fixed boresight"));
                    ui.selectable_value(&mut self.edit.pointing, PointingMode::Tracking, lang.t("Tracking"));
                });
                if matches!(scenario.object(&sensor.parent),Some(ObjectRef::Satellite(s)) if s.body==BodyId::Earth) {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut self.edit.pointing, PointingMode::NadirEci, lang.t("Nadir · ECI"));
                        ui.selectable_value(&mut self.edit.pointing, PointingMode::NadirEcf, lang.t("Nadir · ECF"));
                    });
                }
                if self.edit.pointing == PointingMode::Tracking {
                    let targets: Vec<String> = scenario
                        .satellites
                        .iter()
                        .map(|object| object.name.clone())
                        .chain(scenario.facilities.iter().map(|object| object.name.clone()))
                        .chain(scenario.targets.iter().map(|object| object.name.clone()))
                        .filter(|n| n != &sensor.parent)
                        .collect();
                    egui::ComboBox::from_id_salt("tracking-target").selected_text(self.edit.target.clone()).show_ui(ui, |ui| {
                        for name in &targets {
                            ui.selectable_value(&mut self.edit.target, name.clone(), name);
                        }
                    });
                } else if self.edit.pointing == PointingMode::Fixed {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.az).speed(0.1).prefix("az ").suffix(" deg"));
                        ui.add(egui::DragValue::new(&mut self.edit.el).speed(0.1).prefix("el ").suffix(" deg"));
                    });
                } else {
                    ui.weak(lang.t("Geocentric nadir"));
                    ui.weak(lang.t(if self.edit.pointing == PointingMode::NadirEci {
                        "Height along transverse ICRF velocity"
                    } else {
                        "Height along transverse ECEF velocity"
                    }));
                }
                if icons::button(ui, Icon::Apply, 18., self.language.t("Apply sensor")).clicked() {
                    self.pending_edit = engine.scene_revision().map(|revision| {
                        (
                            revision,
                            PendingEdit::Sensor {
                                name: sensor.name.clone(),
                                rect: self.edit.rect,
                                half: self.edit.half,
                                half_w: self.edit.half_w,
                                half_h: self.edit.half_h,
                                pointing: self.edit.pointing,
                                target: self.edit.target.clone(),
                                az: self.edit.az,
                                el: self.edit.el,
                            },
                        )
                    });
                }
            }
        }
    }

    pub(crate) fn draw_legend(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(self.language.t("Legend")).strong().size(15.));
        let shared = self.engine.clone();
        let Ok(engine) = shared.lock() else {
            stkcraft_trace::function_result("ui::draw_legend", || json!({"input":{"engine":false},"error":"lock"}));
            return;
        };
        let Some(scenario) = &engine.scenario else {
            stkcraft_trace::function_result("ui::draw_legend", || json!({"input":{"engine":true},"error":"no_scenario"}));
            return;
        };
        self.refresh_selection(Some(scenario));
        for kind in [ObjectKind::Satellite, ObjectKind::Facility, ObjectKind::Target, ObjectKind::Sensor] {
            let names: Vec<(String, [u8; 3])> = match kind {
                ObjectKind::Satellite => scenario.satellites.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Facility => scenario.facilities.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Target => scenario.targets.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Sensor => scenario.sensors.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Constellation | ObjectKind::Chain => continue,
            };
            if names.is_empty() {
                continue;
            }
            ui.colored_label(Tokens::get().text_dim, kind_label(self.language, kind));
            for (name, color) in names {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(color[0], color[1], color[2]));
                    if ui.selectable_label(self.selected.as_deref() == Some(name.as_str()), &name).clicked()
                        && let Some(o) = scenario.object(&name)
                        && self.choose_object(&engine, o.id(), &scenario.identity())
                    {
                        ui.ctx().request_repaint();
                    }
                });
            }
        }
        stkcraft_trace::function_result(
            "ui::draw_legend",
            || json!({"input":{"objects":scenario.total_objects()},"output":{"selected":self.selected.is_some()}}),
        );
    }
}
