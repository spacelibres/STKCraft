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
        ui.add_space(24.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(230.0);
                if let Some(texture) = &self.brand_texture {
                    ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(72.0, 72.0)));
                } else {
                    icons::show(ui, icons::Icon::Brand, 64.0, Color32::from_rgb(120, 190, 240));
                }
                ui.add_space(8.0);
                ui.heading(egui::RichText::new("STKCraft").size(30.0));
                ui.label(
                    egui::RichText::new(self.language.t("Space mission analysis, open and native"))
                        .size(13.0)
                        .color(Color32::from_rgb(150, 175, 200)),
                );
            });
            ui.add_space(28.0);
            ui.vertical(|ui| {
                ui.heading(egui::RichText::new(self.language.t("Welcome to STKCraft")).size(24.0));
                ui.label(self.language.t("Create a new scenario, open a project, or load the sample."));
                ui.add_space(12.0);
                ui.horizontal_top(|ui| {
                    let cards = [
                        ("New", "Start a blank mission scenario", icons::Icon::Add, &mut new_clicked),
                        ("Open…", "Open an existing .stkcraft project", icons::Icon::Facility, &mut open_clicked),
                        ("Load sample", "Explore a ready-made demo scenario", icons::Icon::Satellite, &mut sample_clicked),
                    ];
                    for (title_key, desc_key, icon, clicked) in cards {
                        egui::Frame::group(ui.style()).inner_margin(12.0).show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(150.0);
                                icons::show(ui, icon, 26.0, Color32::from_rgb(130, 190, 235));
                                ui.add_space(4.0);
                                ui.heading(egui::RichText::new(self.language.t(title_key)).size(18.0));
                                ui.label(egui::RichText::new(self.language.t(desc_key)).small().color(Color32::from_rgb(150, 175, 200)));
                                ui.add_space(4.0);
                                if ui.button(self.language.t(title_key)).clicked() {
                                    *clicked = true;
                                }
                            });
                        });
                    }
                });
            });
            ui.add_space(28.0);
            ui.vertical(|ui| {
                ui.set_width(210.0);
                ui.label(egui::RichText::new(self.language.t("Capabilities")).strong());
                for cap in
                    ["CCSDS-first navigation data", "SPICE kernels and ephemerides", "Access and coverage analysis", "Local, private AI assistance"]
                {
                    ui.label(format!("· {}", self.language.t(cap)));
                }
                ui.add_space(12.0);
                ui.label(egui::RichText::new(self.language.t("Recent projects")).strong());
                if self.recent_projects.is_empty() {
                    ui.label(egui::RichText::new("—").weak());
                }
                for path in self.recent_projects.clone().into_iter().take(5) {
                    if ui.link(path.clone()).clicked() {
                        open_recent = Some(path);
                    }
                }
            });
        });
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
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let tokens = Tokens::get();
        painter.rect_filled(rect, 0.0, tokens.canvas);
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        let width = rect.width().ceil().clamp(2.0, 4096.0) as u32;
        let height = rect.height().ceil().clamp(2.0, 4096.0) as u32;
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.is_finite() && scroll.abs() > 0.0 {
                self.universe.camera.dolly(f64::from(scroll) * 0.06);
            }
        }
        let delta = ui.input(|input| input.pointer.delta());
        if response.dragged_by(egui::PointerButton::Secondary) {
            self.universe.camera.pan(f64::from(delta.x), f64::from(delta.y), width, height);
        } else if response.dragged_by(egui::PointerButton::Primary) {
            self.universe.camera.orbit(f64::from(delta.x), f64::from(delta.y));
        }
        if response.hovered() && ui.input(|input| input.key_pressed(egui::Key::Home)) {
            self.reset_universe_camera();
        }
        let world = {
            let Ok(engine) = self.engine.lock() else { return };
            if let Some(error) = &self.spice_error {
                painter.text(rect.center(), Align2::CENTER_CENTER, error, FontId::proportional(15.0), tokens.warn);
                return;
            }
            if engine.scenario.is_some() && self.spice_epoch != engine.current_epoch().ok() {
                ui.ctx().request_repaint();
                return;
            }
            self.world_for_view(&engine)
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
            if let Some(id) = self.selected.as_deref() {
                if let Err(err) = self.universe.camera.focus(id, &world) {
                    self.status = err.to_string();
                }
            }
            self.frame_selected = false;
        }
        let minutes = self.engine.lock().ok().map(|engine| engine.minutes).unwrap_or(0.0);
        if let Some(access) = self.access_overlay().filter(|access| access.active_at(minutes)) {
            if let Err(err) = world.add_access(&access.from, &access.to, access.color) {
                self.status = err.to_string();
            }
        }
        if let Err(err) = self.universe.camera.set_reference(self.display_frame, &world) {
            self.status = format!("Camera reference: {err}");
            painter.text(rect.center(), Align2::CENTER_CENTER, &self.status, FontId::proportional(14.0), tokens.warn);
            return;
        }
        let frame = match universe::prepare(&world, &self.universe.camera, width, height, self.selected.as_deref()) {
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
                    tokens.warn,
                );
            }
            Err(err) => {
                self.status = format!("3D renderer: {err}");
            }
        }
        if response.clicked() || response.double_clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let local = pointer - rect.min;
                if let Some(anchor) = frame.pick(local.x, local.y) {
                    if universe::node(&anchor.id).is_some() {
                        self.pending_focus = Some(anchor.id.clone());
                    } else {
                        self.selected = Some(anchor.id.clone());
                        if response.double_clicked() {
                            if let Err(err) = self.universe.camera.focus(&anchor.id, &world) {
                                self.status = err.to_string();
                            }
                        }
                    }
                }
            }
        }
        // Collision-free label placement is shared by the GUI and exported frame.
        // Keep original anchors for picking; the GPU owns the depth-tested selection ring.
        for anchor in frame.anchors.iter().filter(|anchor| anchor.label_visible) {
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
        let mut note_y = rect.top() + if self.gm_validation.snapshot().is_some() { 30.0 } else { 12.0 };
        // The galaxy overview is not an Earth-rotation result, so it carries no EOP line.
        let eop_source = if self.view == View::Galaxy { "" } else { world.eop_source };
        for note in prioritized_scene_notes(self.language, &frame.notices, &analytic, eop_source, &frame.notes, &focus) {
            let galley = painter.layout(note, FontId::proportional(11.0), tokens.text_dim, (rect.width() - 24.0).max(1.0));
            let height = galley.size().y;
            painter.galley(egui::pos2(rect.left() + 12.0, note_y), galley, tokens.text_dim);
            note_y += height + 3.0;
        }
        painter.text(
            egui::pos2(rect.right() - 10.0, rect.bottom() - 8.0),
            Align2::RIGHT_BOTTOM,
            self.language.t("Drag to orbit · right-drag to pan · scroll to zoom"),
            FontId::proportional(11.0),
            tokens.text_dim,
        );
    }

    /// Options of the interactive 2D map: `view_scene_inputs`, the same inputs as `world_for_view`
    /// and the PNG export, so the map applies the same analytic-label rule to its terminator Sun.
    pub(crate) fn map_scene_options(&self, engine: &Engine, mission: Option<&stkcraft_engine::MissionSnapshot<'_>>) -> SceneOptions {
        let mut options = SceneOptions::from_inputs(self.view_scene_inputs(engine, mission));
        options.selected = self.selected.clone();
        options.map_body = Some(self.central_body.body_id().to_string());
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

    /// The scenario as the user sees it: objects hidden in the sidebar removed, with the sensors
    /// mounted on or aimed at them (`Scenario::remove_object`). Borrowed when nothing is hidden. The
    /// views, the map and the PNG export all draw from this one filter. DEBUG contract
    /// `ui::visible_scenario`: hidden-name and object counts in; removed object count and the number
    /// of hidden names not in the scenario out. Object names are never recorded.
    pub(crate) fn visible_scenario<'a>(&self, scenario: &'a Scenario) -> std::borrow::Cow<'a, Scenario> {
        let count = |scenario: &Scenario| scenario.satellites.len() + scenario.facilities.len() + scenario.targets.len() + scenario.sensors.len();
        let objects = count(scenario);
        let unknown = self.hidden.iter().filter(|name| scenario.object(name.as_str()).is_none()).count();
        let visible = if self.hidden.is_empty() {
            std::borrow::Cow::Borrowed(scenario)
        } else {
            let mut visible = scenario.clone();
            for name in &self.hidden {
                let _ = visible.remove_object(name);
            }
            std::borrow::Cow::Owned(visible)
        };
        let removed = objects.saturating_sub(count(&visible));
        stkcraft_trace::function_result(
            "ui::visible_scenario",
            || stkcraft_trace::json!({"input": {"hidden": self.hidden.len(), "objects": objects}, "output": {"removed": removed, "unknown_hidden": unknown}}),
        );
        visible
    }

    pub(crate) fn world_for_view(&self, engine: &Engine) -> Result<WorldSnapshot, universe::UniverseError> {
        let mission = self.gm_validation.mission(engine).snapshot();
        let mut options = SceneOptions::from_inputs(self.view_scene_inputs(engine, mission.as_ref()));
        options.selected = self.selected.clone();
        let base = engine.scenario.clone().unwrap_or_else(|| {
            let mut scenario = Scenario::sample();
            scenario.satellites.clear();
            scenario.facilities.clear();
            scenario.targets.clear();
            scenario.sensors.clear();
            scenario
        });
        let scenario = self.visible_scenario(&base);
        let result = if engine.scenario.is_some() {
            WorldSnapshot::build_with_resolvers(
                &scenario,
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
            WorldSnapshot::build_with_resolvers(
                &scenario,
                engine.minutes,
                &options,
                // The object-free preview has no mission objects; any object query is refused
                // rather than answered by a second state source.
                &|name, _, _| Err(stkcraft_scenario::ScenarioError::InvalidValue(format!("{name}: no scenario loaded"))),
                &|body, minutes| scenario.body_origin_icrf(body, minutes),
            )
        }?;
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
                    rect.left_top() + egui::vec2(8.0, 8.0),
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
        for label in &scene.labels {
            painter.text(
                rect.min + egui::vec2(label.x, label.y),
                Align2::LEFT_BOTTOM,
                &label.text,
                FontId::proportional(12.0),
                Color32::from_rgb(label.color[0], label.color[1], label.color[2]),
            );
        }
        let mut note_y = rect.top() + if self.gm_validation.snapshot().is_some() { 30.0 } else { 8.0 };
        for note in prioritized_scene_notes(
            self.language,
            &scene.notices,
            &world.analytic_body_ids(),
            scene.eop_source,
            &scene.notes,
            self.central_body.body_id(),
        ) {
            let color = Tokens::get().text_dim;
            let galley = painter.layout(note, FontId::proportional(11.0), color, (rect.width() - 16.0).max(1.0));
            let height = galley.size().y;
            painter.galley(egui::pos2(rect.left() + 8.0, note_y), galley, color);
            note_y += height + 3.0;
        }
        if let Some(status) = &self.trajectory_cache.status {
            painter.text(
                rect.right_bottom() - egui::vec2(8.0, 8.0),
                Align2::RIGHT_BOTTOM,
                status,
                FontId::proportional(11.0),
                Tokens::get().text_dim,
            );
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
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        // Earth ground positions and access overlays cannot describe another host.
        if self.central_body != CentralBody::Earth {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("{} · {}", self.body_label(self.central_body), self.language.t("unavailable")),
                FontId::proportional(16.0),
                Tokens::get().warn,
            );
            return;
        }
        let Ok(engine) = self.engine.lock() else {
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
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                self.language.t("No scenario"),
                FontId::proportional(18.0),
                Color32::from_rgb(160, 180, 200),
            );
            return;
        };
        let visible = self.visible_scenario(scenario);
        let scenario: &Scenario = &visible;
        let width = rect.width().max(1.0) as u32;
        let height = rect.height().max(1.0) as u32;
        let overlay = self.access_overlay();
        let mission = self.gm_validation.mission(&engine).snapshot();
        let options = self.map_scene_options(&engine, mission.as_ref());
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
        let scene = build_map_with_options(scenario, engine.minutes, width, height, &options, &resolve, &hosts);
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
        let selected_position = self.selected.as_deref().and_then(|name| map_object_position(name, engine.minutes, width, height, &resolve).ok());
        let mut seen_labels: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let astronomy = !matches!(self.central_body, CentralBody::Earth | CentralBody::Moon | CentralBody::Sun) && self.view == View::Globe;
        let close_view = self.camera.zoom >= 1.5;
        let detail_labels = close_view || astronomy;
        for label in &scene.labels {
            if !seen_labels.insert(label.text.as_str()) {
                continue;
            }
            if !detail_labels
                && self.selected.as_deref() != Some(label.text.as_str())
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
            if is_moon && !close_view && self.selected.as_deref() != Some(label.text.as_str()) {
                continue;
            }
            if let (Some(name), Some((sx, sy))) = (self.selected.as_deref(), selected_position) {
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
        if let Some(access) = overlay.as_ref().filter(|access| access.active_at(engine.minutes)) {
            let from = map_object_position(&access.from, engine.minutes, width, height, &resolve);
            let to = map_object_position(&access.to, engine.minutes, width, height, &resolve);
            if let (Ok(from), Ok(to)) = (from, to) {
                let color = Color32::from_rgb(access.color[0], access.color[1], access.color[2]);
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
        if let Some(name) = self.selected.as_deref() {
            let position = map_object_position(name, engine.minutes, width, height, &resolve);
            if let Ok((x, y)) = position {
                painter.circle_stroke(egui::pos2(rect.min.x + x, rect.min.y + y), 9.0, Stroke::new(2.0, Color32::WHITE));
            }
        }
        // The same analytic label as the 3D view when the terminator's Sun is analytic beside kernel bodies.
        let map_notes: Vec<String> =
            export_scene_labels(self.language, &scene.analytic_bodies, scene.eop_source).into_iter().chain(scene.notes.iter().cloned()).collect();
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
        if matches!(self.view, View::Globe | View::SolarSystem | View::Galaxy) {
            painter.text(
                egui::pos2(rect.right() - 10.0, rect.bottom() - 8.0),
                Align2::RIGHT_BOTTOM,
                self.language.t("Drag to orbit · right-drag to pan · scroll to zoom"),
                FontId::proportional(11.0),
                Color32::from_rgb(110, 135, 160),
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
