//! Welcome page, 3D, 2D orbit and map canvases and their data refresh.

use crate::*;

/// Most notes the 2D map shows at once.
pub(crate) const MAP_NOTE_LIMIT: usize = 4;

/// The 2D map's notes in its top-left corner. Each note is wrapped to the canvas width, drawn on a
/// translucent canvas-coloured backing so it stays readable over the map image, and stacked by its
/// measured height, as the 3D view stacks its notes. At most `MAP_NOTE_LIMIT` notes are drawn; a
/// note that would pass the canvas bottom, and every note after it, is dropped. Returns the backing
/// rectangles. DEBUG contract `ui::paint_map_notes`: note count, canvas size (px) and limit in;
/// drawn and dropped counts and the stacked height (px) out. Note text is never recorded, because
/// it can name objects.
pub(crate) fn paint_map_notes(painter: &egui::Painter, rect: egui::Rect, notes: &[String]) -> Vec<egui::Rect> {
    let canvas = Tokens::get().canvas;
    let backing = Color32::from_rgba_unmultiplied(canvas.r(), canvas.g(), canvas.b(), 215);
    let color = Color32::from_rgb(235, 185, 95);
    let wrap = (rect.width() - 24.0).max(1.0);
    let mut y = rect.top() + 8.0;
    let mut drawn = Vec::new();
    for note in notes.iter().take(MAP_NOTE_LIMIT) {
        let galley = painter.layout(note.clone(), FontId::proportional(11.0), color, wrap);
        let size = galley.size();
        let back = egui::Rect::from_min_size(egui::pos2(rect.left() + 8.0, y), egui::vec2(size.x + 8.0, size.y + 4.0));
        if back.bottom() > rect.bottom() {
            break;
        }
        painter.rect_filled(back, 3.0, backing);
        painter.galley(egui::pos2(rect.left() + 12.0, y + 2.0), galley, color);
        drawn.push(back);
        y = back.bottom() + 3.0;
    }
    stkcraft_trace::function_result("ui::paint_map_notes", || {
        stkcraft_trace::json!({"input": {"notes": notes.len(), "width_px": rect.width(), "height_px": rect.height(), "limit": MAP_NOTE_LIMIT},
            "output": {"drawn": drawn.len(), "dropped": notes.len().saturating_sub(drawn.len()), "stacked_height_px": y - rect.top()}})
    });
    drawn
}

impl StkApp {
    pub(crate) fn ensure_brand(&mut self, ctx: &egui::Context) {
        if self.brand_image.is_none() {
            match brand::load() {
                Ok(image) => self.brand_image = Some(image),
                #[cfg(target_arch = "wasm32")]
                Err(stkcraft_render::ResourceError::Pending(_)) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
                Err(_) => {}
            }
        }
        if self.brand_texture.is_none() {
            if let Some(image) = &self.brand_image {
                self.brand_texture = Some(ctx.load_texture("stkcraft-albatross", brand::color_image(image), egui::TextureOptions::LINEAR));
            }
        }
        if !self.brand_icon_sent {
            if let Some(image) = &self.brand_image {
                let icon = std::sync::Arc::new(brand::icon_data(image));
                ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(icon)));
                self.brand_icon_sent = true;
            }
        }
    }

    pub(crate) fn draw_welcome(&mut self, ui: &mut egui::Ui) {
        let mut new_clicked = false;
        let mut open_clicked = false;
        let mut sample_clicked = false;
        let mut open_recent: Option<String> = None;
        let width = ui.available_width().min(420.);
        ui.add_space((ui.available_height() * 0.15).min(104.));
        ui.vertical_centered(|ui| {
            ui.set_max_width(width);
            if let Some(texture) = &self.brand_texture {
                ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(64., 64.)));
            } else {
                icons::brand(ui, 64.);
            }
            ui.add_space(8.);
            ui.heading(egui::RichText::new("STKCraft").size(28.));
            ui.add_space(16.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.;
                ui.add_space(((width - 126.) * 0.5).max(0.));
                for (title, description, icon, hit) in [
                    ("New", "Start a blank mission scenario", icons::Icon::New, &mut new_clicked),
                    ("Open…", "Open an existing .stkcraft project", icons::Icon::Open, &mut open_clicked),
                    ("Load sample", "Explore a ready-made demo scenario", icons::Icon::Satellite, &mut sample_clicked),
                ] {
                    *hit = icons::button(ui, icon, 26., &format!("{}\n{}", self.language.t(title), self.language.t(description))).clicked();
                }
            });
            if !self.recent_projects.is_empty() {
                ui.add_space(20.);
                ui.separator();
                ui.add_space(8.);
                ui.label(egui::RichText::new(self.language.t("Recent projects")).strong());
                for path in self.recent_projects.iter().take(5) {
                    let name = Path::new(path).file_name().and_then(|v| v.to_str()).unwrap_or(path);
                    if ui.link(name).on_hover_text(path).clicked() {
                        open_recent = Some(path.clone());
                    }
                }
            }
        });
        stkcraft_trace::function_result(
            "ui::draw_welcome",
            || json!({"input":{"width_pt":width,"recent":self.recent_projects.len()},"output":{"new":new_clicked,"open":open_clicked,"sample":sample_clicked,"recent":open_recent.is_some()}}),
        );
        if new_clicked {
            self.request_file(PendingFile::New);
        }
        if open_clicked {
            self.request_file(PendingFile::OpenDialog);
        }
        if sample_clicked {
            self.request_file(PendingFile::Sample);
        }
        if let Some(path) = open_recent {
            self.request_file(PendingFile::Open(Path::new(&path).to_path_buf()));
        }
    }

    pub(crate) fn draw_universe_canvas(&mut self, ui: &mut egui::Ui) {
        if self.applied_view != self.view {
            let target = match self.view {
                View::Galaxy => "milky-way".to_string(),
                View::SolarSystem => "solar-system".to_string(),
                View::Globe => self.central_body.body_id().to_string(),
                View::Map | View::Orbit2d => return,
            };
            self.focus_universe(&target);
            self.applied_view = self.view;
        }
        let rect = ui.available_rect_before_wrap();
        // The warning strip must neither change the projection nor sit behind the toolbar.
        let separate_notes = rect.height() >= 160.0 && self.view != View::Galaxy;
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let tokens = Tokens::get();
        painter.rect_filled(rect, 0.0, tokens.canvas);
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        let width = rect.width().ceil().clamp(2.0, 4096.0) as u32;
        let height = rect.height().ceil().clamp(2.0, 4096.0) as u32;
        use universe::{CameraButton, CameraInput, WheelUnit};
        // Read raw units once. Frame-smoothed deltas would make a trackpad
        // gesture depend on frame rate and continue over a floating panel.
        let mut rejected = false;
        if response.hovered() {
            ui.input(|input| {
                for event in input.events.iter().take(1024) {
                    if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = event
                        && !modifiers.ctrl
                        && !modifiers.command
                        && !modifiers.mac_cmd
                    {
                        let unit = match unit {
                            egui::MouseWheelUnit::Point => WheelUnit::Point,
                            egui::MouseWheelUnit::Line => WheelUnit::Line,
                            egui::MouseWheelUnit::Page => WheelUnit::Page,
                        };
                        rejected |= self.universe.camera.navigate(CameraInput::Wheel { unit, up: f64::from(delta.y) }).is_err();
                    }
                }
            });
        }
        let drag = [
            (egui::PointerButton::Secondary, CameraButton::Secondary),
            (egui::PointerButton::Middle, CameraButton::Middle),
            (egui::PointerButton::Primary, CameraButton::Primary),
        ]
        .into_iter()
        .find(|(key, _)| response.dragged_by(*key));
        if let Some((_, button)) = drag {
            let delta = ui.input(|input| input.pointer.delta());
            rejected |= self
                .universe
                .camera
                .navigate(CameraInput::Drag {
                    button,
                    dx_pt: f64::from(delta.x),
                    dy_pt: f64::from(delta.y),
                    width_pt: rect.width().ceil() as u32,
                    height_pt: rect.height().ceil() as u32,
                })
                .is_err();
        }
        if response.hovered()
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|input| input.modifiers.is_none() && input.key_pressed(egui::Key::Home))
        {
            self.run_command("ui.camera.home");
        }
        stkcraft_trace::function_result("ui::draw_universe_canvas", || {
            json!({"input":{"hover":response.hovered(),"drag":drag.is_some(),"surface_pt":[width,height]},
                "output":{"distance_km":self.universe.camera.distance_km},"error":rejected})
        });
        let (world, access_line, instance, selected) = {
            let Ok(engine) = self.engine.lock() else { return };
            if let Some(error) = &self.spice_error {
                painter.text(rect.center(), Align2::CENTER_CENTER, error, FontId::proportional(15.0), tokens.warn);
                return;
            }
            if engine.scenario.is_some() && self.spice_epoch != engine.current_epoch().ok() {
                ui.ctx().request_repaint();
                return;
            }
            let world = self.world_for_view(&engine);
            let line = self.active_access(&engine);
            stkcraft_trace::function_result("ui::draw_universe_canvas", || {
                json!({
                    "input":{"minutes":engine.minutes,"time_scale":"TAI","view":self.view.trace_name()},
                    "output":{"world":world.is_ok(),"active_line":line.is_some()}
                })
            });
            (
                world,
                line,
                engine.scenario.as_ref().map(Scenario::identity),
                engine.scenario.as_ref().and_then(|s| self.selection_name(s)).map(str::to_owned),
            )
        };
        let mut world = match world {
            Ok(world) => world,
            Err(err) => {
                painter.text(rect.center(), Align2::CENTER_CENTER, err.to_string(), FontId::proportional(15.0), tokens.warn);
                return;
            }
        };
        let focus = self.pending_body_focus.as_deref().unwrap_or(&self.universe.camera.target).to_string();
        let analytic = world.analytic_body_ids();
        if let Some(notice) = focus_notice(&world.notices, &focus) {
            let galley =
                painter.layout(scene_notice_text(self.language, notice), FontId::proportional(14.0), tokens.warn, (rect.width() - 24.0).max(1.0));
            painter.galley(rect.center() - galley.size() * 0.5, galley, tokens.warn);
            return;
        }
        if self.frame_selected {
            if let Some(id) = selected.as_deref() {
                if let Err(err) = self.universe.camera.focus(id, &world) {
                    self.status = err.to_string();
                }
            }
            self.frame_selected = false;
        }
        if let Some((from, to, color)) = access_line {
            if let Err(err) = world.add_access(&from, &to, color) {
                self.status = err.to_string();
            }
        }
        if let Err(err) = self.universe.camera.set_reference(self.display_frame, &world) {
            self.status = format!("Camera reference: {err}");
            painter.text(rect.center(), Align2::CENTER_CENTER, &self.status, FontId::proportional(14.0), tokens.warn);
            return;
        }
        let frame = match universe::prepare(&world, &self.universe.camera, width, height, selected.as_deref()) {
            Ok(frame) => frame,
            Err(err) => {
                painter.text(rect.center(), Align2::CENTER_CENTER, err.to_string(), FontId::proportional(15.0), tokens.warn);
                return;
            }
        };
        match self.universe.paint(&painter, rect, &frame, width, height) {
            Ok(true) => {}
            Ok(false) => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "3D renderer unavailable: no GPU attached",
                    FontId::proportional(14.0),
                    Tokens::DARK.warn,
                );
            }
            Err(err) => {
                self.status = format!("3D renderer: {err}");
            }
        }
        let pressed = ui.input(|i| i.pointer.primary_pressed());
        if pressed {
            self.pick_press = None;
        }
        if (pressed || response.clicked())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let local = pointer - rect.min;
            if let Some(anchor) = frame.pick(local.x, local.y) {
                if matches!(anchor.kind, universe::AnchorKind::Body | universe::AnchorKind::System) {
                    if response.clicked() {
                        self.pending_focus = Some(anchor.id.clone());
                    }
                } else if let Some(expected) = instance {
                    let shared = self.engine.clone();
                    if let Ok(e) = shared.lock()
                        && let Some(s) = e.scenario.as_ref().filter(|s| s.identity() == expected)
                        && let Some(o) = s.object(&anchor.id)
                    {
                        if pressed {
                            self.pick_press = Some((expected.clone(), o.id()));
                        }
                        if response.clicked()
                            && self.pick_press.take() == Some((expected.clone(), o.id()))
                            && self.choose_object(&e, o.id(), &expected)
                        {
                            ui.ctx().request_repaint();
                            if response.double_clicked()
                                && let Err(err) = self.universe.camera.focus(&anchor.id, &world)
                            {
                                self.status = err.to_string();
                            }
                        }
                    }
                }
            }
        }
        // Collision-free label placement is shared by the GUI and exported frame.
        // Keep original anchors for picking; the GPU owns the depth-tested selection ring.
        // A suppressed label keeps its original pick target. Never draw
        // a leader from that target to the off-canvas sentinel.
        let visible_labels = frame.anchors.iter().filter(|anchor| anchor.label_visible && anchor.label_x >= 0.);
        stkcraft_trace::function_result("ui::draw_universe_canvas", || {
            json!({
                "input":{"width_pt":rect.width(),"height_pt":rect.height(),"anchors":frame.anchors.len()},
                "output":{"labels":visible_labels.clone().count()}
            })
        });
        for anchor in visible_labels {
            let color = Color32::from_rgb(anchor.color[0], anchor.color[1], anchor.color[2]);
            if (anchor.label_x - anchor.x).hypot(anchor.label_y - anchor.y) > anchor.radius + 18.0 {
                painter.line_segment(
                    [rect.min + egui::vec2(anchor.x, anchor.y), rect.min + egui::vec2(anchor.label_x, anchor.label_y)],
                    Stroke::new(0.75, color.gamma_multiply(0.45)),
                );
            }
            painter.text(
                rect.min + egui::vec2(anchor.label_x, anchor.label_y),
                Align2::LEFT_BOTTOM,
                &anchor.label,
                FontId::proportional(11.0),
                color,
            );
        }
        for label in &frame.reference_labels {
            painter.text(
                rect.min + egui::vec2(label.x, label.y),
                Align2::LEFT_BOTTOM,
                &label.text,
                FontId::proportional(11.0),
                Color32::from_rgb(label.color[0], label.color[1], label.color[2]),
            );
        }
        // The star field stays dark even when the surrounding chrome is light.
        let sky_text = Tokens::DARK.text;
        let mut note_y = rect.top() + self.scene_chrome_height + if self.gm_validation.snapshot().is_some() { 30.0 } else { 12.0 };
        // The galaxy overview is not an Earth-rotation result, so it carries no EOP line.
        let eop_source = if self.view == View::Galaxy { "" } else { world.eop_source };
        let notes = prioritized_scene_notes(self.language, &frame.notices, &analytic, eop_source, Some(&world.orientation), &frame.notes, &focus);
        let notes_count = notes.len();
        if separate_notes {
            // The first line carries the highest-priority condition. Keep
            // it in view and expose all other notices from one SVG indicator.
            if let Some((first, rest)) = notes.split_first() {
                egui::Area::new(egui::Id::unique("scene-model-notices")).fixed_pos(egui::pos2(rect.left() + 12., note_y)).show(ui.ctx(), |ui| {
                    ui.set_max_width((rect.width() - 24.).max(1.));
                    // Model limits must remain legible on both the dark sky
                    // and sunlit terrain, independently of the chrome theme.
                    egui::Frame::new().fill(tokens.panel).inner_margin(4).corner_radius(4).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if !rest.is_empty() {
                                let detail = rest.join("\n");
                                let icon = icons::show(ui, Icon::Warning, 16., tokens.warn);
                                icon.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &detail));
                                icon.on_hover_text(&detail);
                            }
                            let line = egui::Label::new(egui::RichText::new(first).size(11.).color(tokens.text)).truncate();
                            ui.add(line).on_hover_text(notes.join("\n"));
                        });
                    });
                });
            }
        } else {
            for note in notes {
                let galley = painter.layout(note, FontId::proportional(11.0), sky_text, (rect.width() - 24.0).max(1.0));
                let height = galley.size().y;
                painter.galley(egui::pos2(rect.left() + 12.0, note_y), galley, sky_text);
                note_y += height + 3.0;
            }
        }
        stkcraft_trace::function_result("ui::draw_universe_canvas", || {
            json!({
                "input":{"view":self.view.trace_name(),"width_pt":rect.width(),"height_pt":rect.height(),"epoch_tai":world.orientation.epoch_tai,"eop_source":eop_source},
                "output":{"separate_notes":separate_notes,"lines":notes_count,"collapsed":separate_notes && notes_count>1,"notice_surface":separate_notes && notes_count>0}
            })
        });
        // Paint on the scene layer. Floating windows stay above these
        // buttons and the allocated scene rect never shrinks.
        if !self.windows.maximized && rect.width() >= 120. && rect.height() >= 300. {
            let mut top = rect.right_center() - egui::vec2(44., 54.);
            for (id, label, action) in stkcraft_render::workspace::CAMERA_TOOLS {
                let icon = match action {
                    CameraInput::Closer => Icon::ZoomIn,
                    CameraInput::Further => Icon::ZoomOut,
                    CameraInput::Home => Icon::Fit,
                    _ => continue,
                };
                let area = egui::Rect::from_min_size(top, egui::vec2(32., 32.));
                let response = ui.interact(area, ui.make_persistent_id(id), egui::Sense::click());
                let hot = response.hovered() || response.has_focus();
                let t = Tokens::DARK;
                painter.rect_filled(area, 6., if hot { t.control_hover } else { t.chrome });
                painter.rect_stroke(area, 6., egui::Stroke::new(1., if hot { t.hover } else { t.border }), egui::StrokeKind::Inside);
                icons::paint(&painter, area.shrink(7.), icon, if hot { t.hover } else { t.text });
                let tip = self.language.t(label);
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, false, tip));
                if response.on_hover_text(tip).clicked() {
                    self.run_command(id);
                }
                top.y += 38.;
            }
        }
        let help = egui::Rect::from_min_size(rect.right_bottom() - egui::vec2(30., 30.), egui::vec2(24., 24.));
        if rect.contains_rect(help) {
            let hint = ui.interact(help, ui.make_persistent_id("orbit-help"), egui::Sense::hover());
            icons::paint(&painter, help.shrink(3.), Icon::Help, if hint.hovered() { Tokens::DARK.hover } else { sky_text });
            hint.on_hover_text(self.language.t("Left drag to orbit · middle drag to pan · right drag or wheel to zoom · Home to reset"));
        }
    }

    /// The map, 3D view and PNG export all use the same input sources and visibility mask.
    pub(crate) fn view_scene_options(&self, engine: &Engine, mission: Option<&stkcraft_engine::MissionSnapshot<'_>>) -> SceneOptions {
        let mut options = SceneOptions::from_inputs(self.view_scene_inputs(engine, mission));
        options.selected = engine.scenario.as_ref().and_then(|s| self.selection_name(s)).map(str::to_owned);
        options.map_body = Some(self.central_body.body_id().to_string());
        if let Some(scenario) = &engine.scenario {
            self.visible_scenario(scenario, &mut options);
        }
        stkcraft_trace::function_result("ui::view_scene_options", || {
            json!({"input":{"minutes":engine.minutes,"time_scale":"TAI","verified_gm":mission.is_some(),"view":self.view.trace_name()},
                "output":{"map_naif_id":self.central_body.typed_body().naif_id(),"selected":options.selected.is_some(),"hidden":options.hidden_objects.len()}})
        });
        options
    }

    /// The scene inputs of everything the GUI shows and exports: the view's cached SPICE positions,
    /// kernel-unavailable list, ET and body trajectories, with orbit data from
    /// `Engine::scene_orbit_inputs`. Callers check `scene_inputs_gate` first. DEBUG contract
    /// `ui::view_scene_inputs`: GM source class and whether a scenario is loaded in; position,
    /// unavailable, trajectory, period and GM source counts out. Names are never recorded.
    pub(crate) fn view_scene_inputs(
        &self,
        engine: &Engine,
        mission: Option<&stkcraft_engine::MissionSnapshot<'_>>,
    ) -> stkcraft_scenario::SceneInputs {
        let (orbit_periods_minutes, orbit_gm_sources) = engine.scene_orbit_inputs(mission);
        let inputs = stkcraft_scenario::SceneInputs {
            body_positions: self.spice_positions.clone(),
            epoch_et: self.spice_et,
            kernel_unavailable_bodies: self.spice_kernel_unavailable.clone(),
            body_trajectories: self.body_trajectories.clone(),
            orbit_periods_minutes,
            orbit_gm_sources,
        };
        stkcraft_trace::function_result("ui::view_scene_inputs", || {
            stkcraft_trace::json!({"input": {"gm_source": if mission.is_some() { "verified" } else { "none" }, "has_scenario": engine.scenario.is_some()},
                "output": {"body_count": inputs.body_positions.len(), "kernel_unavailable_count": inputs.kernel_unavailable_bodies.len(),
                    "trajectories": inputs.body_trajectories.len(), "periods": inputs.orbit_periods_minutes.len(),
                    "gm_bindings": inputs.orbit_gm_sources.len()}})
        });
        inputs
    }

    /// Whether the view's cached scene inputs belong to the engine's current epoch and refreshed
    /// without error. `Err("kernel_error")` when the last refresh failed, `Err("stale")` when the
    /// cache belongs to another epoch. DEBUG contract `ui::scene_inputs_gate`: whether a scenario is
    /// loaded and the scenario epoch (TAI) in; the class out (current, kernel_error or stale).
    pub(crate) fn scene_inputs_gate(&self, engine: &Engine) -> Result<(), &'static str> {
        let current = engine.current_epoch().ok();
        let result = if engine.scenario.is_none() {
            Ok(())
        } else if self.spice_error.is_some() {
            Err("kernel_error")
        } else if self.spice_epoch != current {
            Err("stale")
        } else {
            Ok(())
        };
        stkcraft_trace::function_result("ui::scene_inputs_gate", || {
            stkcraft_trace::json!({"input": {"has_scenario": engine.scenario.is_some(),
                "epoch_tai": current.and_then(|epoch| epoch.parts().ok()), "time_scale": "TAI"},
                "output": {"class": match result { Ok(()) => "current", Err(class) => class }}})
        });
        result
    }

    /// A copied scenario has a distinct state identity. Hide objects and their dependent sensors
    /// only for drawing so every resolver still sees the engine's original, complete scenario.
    fn visible_scenario(&self, scenario: &Scenario, options: &mut SceneOptions) {
        let hidden = &mut options.hidden_objects;
        let mut hidden_ids = std::collections::HashSet::new();
        if !self.hidden.is_empty() {
            for object in scenario.objects().into_iter().filter(|object| self.hidden.contains(object.name())) {
                hidden.insert(object.name().to_owned());
                hidden_ids.insert(object.id());
            }
            for sensor in &scenario.sensors {
                if hidden_ids.contains(&sensor.parent_id()) || sensor.target_id().is_some_and(|id| hidden_ids.contains(&id)) {
                    hidden.insert(sensor.name.clone());
                }
            }
        }
        if options.selected.as_ref().is_some_and(|name| hidden.contains(name)) {
            options.selected = None;
        }
        stkcraft_trace::function_result("ui::visible_scenario", || {
            json!({"input":{"hidden":self.hidden.len(),"objects":scenario.total_objects()},
                "output":{"removed":hidden.len(),"unknown_hidden":self.hidden.len().saturating_sub(hidden_ids.len())}})
        });
    }

    pub(crate) fn world_for_view(&self, engine: &Engine) -> Result<WorldSnapshot, universe::UniverseError> {
        let mission = self.gm_validation.mission(engine).snapshot();
        let options = self.view_scene_options(engine, mission.as_ref());
        let result = if let Some(scenario) = &engine.scenario {
            WorldSnapshot::build_with_resolvers(
                scenario,
                engine.minutes,
                &options,
                &|name, frame, minutes| {
                    mission
                        .as_ref()
                        .map_or_else(|| engine.interactive_mission_state(name, frame, minutes), |mission| mission.mission_state(name, frame, minutes))
                },
                &|body, minutes| engine.mission_host_position(body, minutes),
            )
        } else {
            let mut scenario = Scenario::sample();
            scenario.satellites.clear();
            scenario.facilities.clear();
            scenario.targets.clear();
            scenario.sensors.clear();
            WorldSnapshot::build_with_resolvers(
                &scenario,
                engine.minutes,
                &options,
                // The object-free preview has no mission objects; any object query is refused
                // rather than answered by a second state source.
                &|name, _, _| Err(stkcraft_scenario::ScenarioError::InvalidValue(format!("{name}: no scenario loaded"))),
                &|body, minutes| scenario.body_origin_icrf(body, minutes),
            )
        };
        stkcraft_trace::function_result("ui::world_for_view", || {
            json!({"input":{"minutes":engine.minutes,"time_scale":"TAI","frame":"icrf","units":"km",
                "preview":engine.scenario.is_none(),"hidden":options.hidden_objects.len()},
                "output":{"objects":result.as_ref().ok().map(|world|world.objects.len())},"error":result.is_err()})
        });
        let mut result = result?;
        self.apply_chain_3d(engine, &mut result);
        let notices: Vec<_> = result
            .notices
            .iter()
            .map(|notice| {
                let (body, kernel_body) = notice.bodies();
                (notice.reason(), body, kernel_body)
            })
            .collect();
        let view = self.view.trace_name();
        engine.record_visualization(
            view,
            self.central_body.body_id(),
            [result.bodies.len(), result.objects.len(), result.paths.len()],
            &notices,
            result.notes.len(),
        );
        Ok(result)
    }

    pub(crate) fn draw_canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        if self.view == View::Orbit2d {
            self.draw_orbit2d_canvas(ui);
        } else if self.view != View::Map {
            self.draw_universe_canvas(ui);
        } else {
            self.draw_map_canvas(ui);
        }
        if let Some(snapshot) = self.gm_validation.snapshot() {
            if self.engine.lock().ok().is_some_and(|engine| engine.mission_snapshot_from_validation(snapshot).is_ok()) {
                ui.painter_at(rect).text(
                    rect.left_top() + egui::vec2(8.0, self.scene_chrome_height + 8.0),
                    Align2::LEFT_TOP,
                    format!(
                        "{}: {} · {} · {}",
                        self.language.t("PCK snapshot checked at"),
                        snapshot.checked_utc(),
                        self.language.t("User-supplied source"),
                        self.language.t("Current source file state not checked")
                    ),
                    FontId::proportional(11.0),
                    Tokens::get().warn,
                );
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(status) = self.managed_kernels.as_ref().and_then(|manager| manager.status.as_ref()) {
            ui.painter_at(rect).text(
                rect.left_bottom() + egui::vec2(8.0, -8.0),
                Align2::LEFT_BOTTOM,
                status,
                FontId::proportional(11.0),
                Tokens::get().warn,
            );
        }
    }

    pub(crate) fn draw_orbit2d_canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Tokens::get().canvas);
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        if response.double_clicked() || ui.input(|input| input.key_pressed(egui::Key::Home)) {
            self.camera.reset();
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.is_finite() && scroll.abs() > 0.0 {
                self.camera.zoom_by(-scroll.signum() * 0.5);
                self.camera.zoom = self.camera.zoom.clamp(0.05, 1000.0);
            }
        }
        let world = {
            let Ok(engine) = self.engine.lock() else { return };
            if let Some(error) = &self.spice_error {
                painter.text(rect.center(), Align2::CENTER_CENTER, error, FontId::proportional(15.0), Tokens::get().warn);
                return;
            }
            if engine.scenario.is_some() && self.spice_epoch != engine.current_epoch().ok() {
                ui.ctx().request_repaint();
                return;
            }
            self.world_for_view(&engine)
        };
        let world = match world {
            Ok(world) => world,
            Err(error) => {
                painter.text(rect.center(), Align2::CENTER_CENTER, error.to_string(), FontId::proportional(15.0), Tokens::get().warn);
                return;
            }
        };
        if let Some(notice) = focus_notice(&world.notices, self.central_body.body_id()) {
            let color = Tokens::get().warn;
            let galley = painter.layout(scene_notice_text(self.language, notice), FontId::proportional(14.0), color, (rect.width() - 24.0).max(1.0));
            painter.galley(rect.center() - galley.size() * 0.5, galley, color);
            return;
        }
        let scene = {
            stkcraft_render::orbit2d::build(
                &world,
                self.central_body.body_id(),
                rect.width().ceil().clamp(2.0, 4096.0) as u32,
                rect.height().ceil().clamp(2.0, 4096.0) as u32,
                f64::from(self.camera.zoom),
            )
        };
        stkcraft_trace::function_result("ui::draw_orbit2d_canvas", || {
            stkcraft_trace::json!({
                "input":{"epoch_tai":world.orientation.epoch_tai,"width_pt":rect.width(),"height_pt":rect.height(),"frame":"icrf","zoom":self.camera.zoom},
                "output":{"points":scene.as_ref().ok().map(|s|s.points.len())},"error":scene.is_err()
            })
        });
        let scene = match scene {
            Ok(scene) => scene,
            Err(error) => {
                painter.text(rect.center(), Align2::CENTER_CENTER, error.to_string(), FontId::proportional(15.0), Tokens::get().warn);
                return;
            }
        };
        for line in &scene.lines {
            let color = Color32::from_rgb(line.color[0], line.color[1], line.color[2]);
            for pair in line.points.windows(2) {
                if let [a, b] = pair {
                    painter.line_segment([rect.min + egui::vec2(a.0, a.1), rect.min + egui::vec2(b.0, b.1)], Stroke::new(line.width, color));
                }
            }
        }
        for point in &scene.points {
            painter.circle_filled(
                rect.min + egui::vec2(point.x, point.y),
                point.radius,
                Color32::from_rgb(point.color[0], point.color[1], point.color[2]),
            );
        }

        let mut note_y = rect.top() + self.scene_chrome_height + if self.gm_validation.snapshot().is_some() { 30.0 } else { 8.0 };
        for note in prioritized_scene_notes(
            self.language,
            &scene.notices,
            &world.analytic_body_ids(),
            scene.eop_source,
            scene.orientation.as_ref(),
            &scene.notes,
            self.central_body.body_id(),
        ) {
            let color = Tokens::DARK.text_dim;
            let galley = painter.layout(note, FontId::proportional(11.0), color, (rect.width() - 16.0).max(1.0));
            let height = galley.size().y;
            painter.galley(egui::pos2(rect.left() + 8.0, note_y), galley, color);
            note_y += height + 3.0;
        }
        // Reserve notices before placing names. Labels can move, projected points cannot.
        // Bound both text shaping and the search even for dense imported catalogs.
        let mut safe = rect.shrink(8.);
        safe.min.y = note_y + 4.;
        if self.trajectory_cache.status.is_some() {
            safe.max.y -= 20.;
        }
        let mut occupied = scene
            .points
            .iter()
            .take(256)
            .map(|p| egui::Rect::from_center_size(rect.min + egui::vec2(p.x, p.y), egui::Vec2::splat(10.)))
            .collect::<Vec<_>>();
        let mut placed = 0usize;
        for (point, label) in scene.points.iter().zip(&scene.labels).take(256) {
            let color = Color32::from_rgb(label.color[0], label.color[1], label.color[2]);
            let anchor = rect.min + egui::vec2(point.x, point.y);
            let text = label.text.chars().take(64).collect::<String>();
            let galley = painter.layout_no_wrap(text, FontId::proportional(13.), Tokens::DARK.text);
            let size = galley.size();
            let offset = 12.;
            let mut slot = None;
            for dy in [-1., 1., -3., 3., -5., 5., -7., 7.] {
                for side in [1., -1.] {
                    let center = anchor + egui::vec2(side * (offset + size.x * 0.5), dy * (size.y + 6.) * 0.5);
                    let target = egui::Rect::from_center_size(center, size).expand(2.);
                    if safe.contains_rect(target) && occupied.iter().all(|r| !target.intersects(*r)) {
                        slot = Some((target, side));
                        break;
                    }
                }
                if slot.is_some() {
                    break;
                }
            }
            let Some((target, side)) = slot else {
                continue;
            };
            occupied.push(target);
            let edge = target.center() - egui::vec2(side * target.width() * 0.5, 0.);
            painter.line_segment([anchor, edge], Stroke::new(1., color.gamma_multiply(0.7)));
            painter.rect_filled(target, 2., Tokens::DARK.canvas);
            painter.galley(target.min + egui::vec2(2., 2.), galley, Tokens::DARK.text);
            placed += 1;
        }
        stkcraft_trace::function_result("ui::draw_orbit2d_canvas::labels", || {
            stkcraft_trace::json!({
                "input":{"labels":scene.labels.len(),"height_pt":safe.height(),"width_pt":safe.width()},"output":{"placed":placed,"omitted":scene.labels.len().saturating_sub(placed)}
            })
        });
        if let Some(status) = &self.trajectory_cache.status {
            painter.text(rect.right_bottom() - egui::vec2(8.0, 8.0), Align2::RIGHT_BOTTOM, status, FontId::proportional(11.0), Tokens::DARK.text_dim);
        }
    }

    pub(crate) fn draw_map_canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        if response.double_clicked() || ui.input(|input| input.key_pressed(egui::Key::Home)) {
            self.camera.reset();
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.abs() > 0.0 {
                self.zoom_scroll += scroll;
                if self.zoom_scroll.abs() >= 20.0 {
                    // Wheel up means zoom in; the backend reports content movement, so invert.
                    // One notch is a gentle 1.4^0.5 (~18%) instead of a huge jump.
                    self.camera.zoom_by(-self.zoom_scroll.signum() * 0.5);
                    self.camera.zoom = self.camera.zoom.clamp(0.05, 6.0);
                    // Keep the central body's centre at the viewport centre while zooming.
                    self.camera.pan_x = 0.0;
                    self.camera.pan_y = 0.0;
                    self.zoom_scroll = 0.0;
                }
            }
        }
        // Use the per-frame pointer delta, not drag_delta() (which is cumulative since press).
        let pointer_delta = ui.input(|input| input.pointer.delta());
        if response.dragged_by(egui::PointerButton::Secondary) {
            self.camera.pan_by(pointer_delta.x, pointer_delta.y);
        } else if response.dragged_by(egui::PointerButton::Primary) && matches!(self.view, View::Globe | View::SolarSystem | View::Galaxy) {
            self.camera.drag(pointer_delta.x, pointer_delta.y);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 10, 16));
        let skip = |reason: &'static str| {
            stkcraft_trace::function_result("ui::draw_map_canvas", || {
                json!({"input":{"width_px":rect.width(),"height_px":rect.height(),"map_naif_id":self.central_body.typed_body().naif_id()},
                    "output":{"active_line":false,"selection_drawn":false},"error_class":reason})
            });
        };
        if rect.width() < 2.0 || rect.height() < 2.0 {
            skip("small_viewport");
            return;
        }
        // Earth ground positions and access overlays cannot describe another host.
        if self.central_body != CentralBody::Earth {
            skip("unsupported_body");
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("{} · {}", self.body_label(self.central_body), self.language.t("unavailable")),
                FontId::proportional(16.0),
                Tokens::get().warn,
            );
            return;
        }
        let shared = self.engine.clone();
        let Ok(engine) = shared.lock() else {
            skip("engine_unavailable");
            return;
        };
        let empty_mission = engine.scenario.as_ref().is_some_and(scenario_has_no_objects);
        // The empty workspace can explore a preview epoch without creating or editing a mission.
        let preview = (self.view == View::SolarSystem || (self.view == View::Globe && self.central_body_override)).then(|| {
            let mut preview = Scenario::sample();
            preview.satellites.clear();
            preview.facilities.clear();
            preview.targets.clear();
            preview.sensors.clear();
            preview
        });
        let Some(scenario) = engine.scenario.as_ref().or(preview.as_ref()) else {
            skip("no_scenario");
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                self.language.t("No scenario"),
                FontId::proportional(18.0),
                Color32::from_rgb(160, 180, 200),
            );
            return;
        };
        let width = rect.width().max(1.0) as u32;
        let height = rect.height().max(1.0) as u32;
        let mission = self.gm_validation.mission(&engine).snapshot();
        let options = self.view_scene_options(&engine, mission.as_ref());
        let overlay =
            self.active_access(&engine).filter(|(from, to, _)| !options.hidden_objects.contains(from) && !options.hidden_objects.contains(to));
        self.frame_selected = false;
        let resolve = |name: &str, frame, t| {
            if engine.scenario.is_some() {
                mission.as_ref().map_or_else(|| engine.interactive_mission_state(name, frame, t), |mission| mission.mission_state(name, frame, t))
            } else {
                // Only the object-free preview reaches here; refuse instead of resolving raw state.
                Err(stkcraft_scenario::ScenarioError::InvalidValue(format!("{name}: no scenario loaded")))
            }
        };
        let hosts = |body, t| {
            if engine.scenario.is_some() { engine.mission_host_position(body, t) } else { scenario.body_origin_icrf(body, t) }
        };
        let mut scene = build_map_with_options(scenario, engine.minutes, width, height, &options, &resolve, &hosts);
        self.apply_chain_map(&engine, &mut scene, width, height);
        if scene.orientation_unavailable {
            self.pick_press = None;
            skip("orientation_unavailable");
            paint_map_notes(&painter, rect, &scene.notes);
            return;
        }
        let pressed = ui.input(|i| i.pointer.primary_pressed());
        if pressed || response.clicked() {
            let hit = response
                .interact_pointer_pos()
                .and_then(|p| {
                    let local = p - rect.min;
                    scene.pick_map_object(local.x, local.y)
                })
                .map(|id| (scenario.identity(), id));
            if pressed {
                self.pick_press = hit.clone();
            }
            if response.clicked()
                && self.pick_press.take() == hit
                && let Some((instance, id)) = hit
                && self.choose_object(&engine, id, &instance)
            {
                ui.ctx().request_repaint();
            }
        }
        if scene.resource_pending {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        let mut textures: Vec<(egui::TextureId, egui::Rect, bool)> = Vec::new();
        for image in &scene.images {
            if image.image_width == 0 || image.image_height == 0 || image.rgba.len() < 4 {
                continue;
            }
            let key = scene_image_key(image);
            let texture_id = match self.image_textures.get(&key) {
                Some(handle) => handle.id(),
                None => {
                    let color = scene_image_texture(image);
                    let handle = ui.ctx().load_texture(format!("scene-image-{key}"), color, egui::TextureOptions::LINEAR);
                    let id = handle.id();
                    if self.image_textures.len() >= 24 {
                        self.image_textures.clear();
                    }
                    self.image_textures.insert(key, handle);
                    id
                }
            };
            let target = egui::Rect::from_min_size(rect.min + egui::vec2(image.x, image.y), egui::vec2(image.width, image.height));
            textures.push((texture_id, target, image.background));
        }
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        for (texture, target, background) in &textures {
            if *background {
                painter.image(*texture, *target, uv, Color32::WHITE);
            }
        }
        for (texture, target, background) in &textures {
            if !*background {
                painter.image(*texture, *target, uv, Color32::WHITE);
            }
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
        let project = |name: &str| map_object_position(scenario, name, engine.minutes, width, height, &resolve);
        let selected_position = options.selected.as_deref().and_then(|name| project(name).ok());
        let mut seen_labels: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let astronomy = !matches!(self.central_body, CentralBody::Earth | CentralBody::Moon | CentralBody::Sun) && self.view == View::Globe;
        let close_view = self.camera.zoom >= 1.5;
        let detail_labels = close_view || astronomy;
        for label in &scene.labels {
            if !seen_labels.insert(label.text.as_str()) {
                continue;
            }
            if !detail_labels
                && options.selected.as_deref() != Some(label.text.as_str())
                && !label.text.contains("AU")
                && !label.text.contains("km")
                && BodyCatalog::by_name(&label.text).is_none()
            {
                continue;
            }
            if astronomy && self.camera.zoom < 0.9 && (label.text.contains("approx") || label.text.contains("近似")) {
                continue;
            }
            let first_token = label.text.split_whitespace().next().unwrap_or("");
            let is_moon = BodyCatalog::by_name(first_token).map(|spec| spec.is_satellite()).unwrap_or(false);
            if is_moon && !close_view && options.selected.as_deref() != Some(label.text.as_str()) {
                continue;
            }
            if let (Some(name), Some((sx, sy))) = (options.selected.as_deref(), selected_position) {
                if label.text == name {
                    painter.line_segment(
                        [egui::pos2(rect.min.x + label.x, rect.min.y + label.y), egui::pos2(rect.min.x + sx, rect.min.y + sy)],
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(200, 210, 225, 120)),
                    );
                }
            }
            painter.text(
                egui::pos2(rect.min.x + label.x, rect.min.y + label.y),
                Align2::LEFT_BOTTOM,
                &label.text,
                FontId::proportional(12.0),
                Color32::from_rgb(label.color[0], label.color[1], label.color[2]),
            );
        }
        let mut active_line = false;
        if let Some((from, to, rgb)) = &overlay {
            let from = project(from);
            let to = project(to);
            if let (Ok(from), Ok(to)) = (from, to) {
                active_line = true;
                let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                painter.line_segment(
                    [egui::pos2(rect.min.x + from.0, rect.min.y + from.1), egui::pos2(rect.min.x + to.0, rect.min.y + to.1)],
                    Stroke::new(2.0, color),
                );
                painter.text(
                    egui::pos2(rect.min.x + 0.5 * (from.0 + to.0) + 6.0, rect.min.y + 0.5 * (from.1 + to.1) - 6.0),
                    Align2::LEFT_BOTTOM,
                    "ACCESS",
                    FontId::proportional(11.0),
                    color,
                );
            }
        }
        if let Some((x, y)) = selected_position {
            painter.circle_stroke(egui::pos2(rect.min.x + x, rect.min.y + y), 9.0, Stroke::new(2.0, Color32::WHITE));
        }
        stkcraft_trace::function_result("ui::draw_map_canvas", || {
            json!({
                "input":{"minutes":engine.minutes,"time_scale":"TAI","frame":"ecef","width_px":width,"height_px":height,
                    "overlay":overlay.is_some(),"selected":options.selected.is_some()},
                "output":{"active_line":active_line,"selection_drawn":selected_position.is_some(),"notes":scene.notes.len()},
                "error":(overlay.is_some() && !active_line) || (options.selected.is_some() && selected_position.is_none())
            })
        });
        // The same analytic label as the 3D view when the terminator's Sun is analytic beside kernel bodies.
        let map_notes: Vec<String> = export_scene_labels(self.language, &scene.analytic_bodies, scene.eop_source, scene.orientation.as_ref())
            .into_iter()
            .chain(scene.notes.iter().cloned())
            .collect();
        paint_map_notes(&painter, rect, &map_notes);
        if empty_mission {
            let card = egui::Rect::from_center_size(rect.center(), egui::vec2(540.0, 96.0));
            painter.rect_filled(card, 8.0, Color32::from_rgba_unmultiplied(8, 14, 22, 220));
            painter.text(
                rect.center() - egui::vec2(0.0, 18.0),
                Align2::CENTER_CENTER,
                self.language.t("Empty scenario"),
                FontId::proportional(22.0),
                Color32::from_rgb(190, 210, 230),
            );
            painter.text(
                rect.center() + egui::vec2(0.0, 10.0),
                Align2::CENTER_CENTER,
                self.language.t("Add an object from the scenario tree to begin planning."),
                FontId::proportional(13.0),
                Color32::from_rgb(145, 170, 195),
            );
        }
    }

    pub(crate) fn refresh_spice_positions(&mut self) {
        let Ok(engine) = self.engine.lock() else { return };
        if engine.scenario.is_none() {
            self.spice_positions.clear();
            self.spice_kernel_unavailable.clear();
            self.spice_status = "Ephemeris: analytic".to_string();
            self.spice_error = None;
            self.spice_epoch = None;
            self.spice_et = None;
            return;
        }
        match engine.scene_states() {
            Ok(states) => {
                self.spice_positions = states.body_positions;
                self.spice_kernel_unavailable = states.kernel_unavailable;
                self.spice_et = states.epoch_et;
                self.spice_error = None;
                self.spice_epoch = engine.current_epoch().ok();
                self.spice_status = if self.spice_positions.is_empty() {
                    "Ephemeris: analytic".to_string()
                } else {
                    format!("SPICE: {} bodies", self.spice_positions.len())
                };
            }
            Err(error) => {
                self.spice_positions.clear();
                self.spice_kernel_unavailable.clear();
                self.spice_et = None;
                self.spice_status = format!("SPICE: {error}");
                self.spice_error = Some(error.to_string());
                self.spice_epoch = None;
            }
        }
    }

    pub(crate) fn refresh_body_trajectories(&mut self, ctx: &egui::Context) {
        if matches!(self.view, View::Map | View::Galaxy) || self.spice_positions.is_empty() {
            self.body_trajectories.clear();
            return;
        }
        // The same host rule as the PNG export and every screenshot.
        let hosts = stkcraft_render::trajectory_hosts(self.view.trajectory_view(), self.central_body.body_id());
        let Ok(engine) = self.engine.lock() else { return };
        if self.spice_epoch != engine.current_epoch().ok() {
            self.body_trajectories.clear();
            ctx.request_repaint();
            return;
        }
        match engine.current_epoch().and_then(|epoch| engine.spice_et(epoch)) {
            Ok(epoch_et) => {
                self.body_trajectories = self.trajectory_cache.update(&engine, &hosts, epoch_et, &self.spice_positions, ctx);
            }
            Err(error) => {
                self.body_trajectories.clear();
                self.trajectory_cache.status = Some(error.to_string());
            }
        }
    }
}
