//! Read-only navigation of astronomical systems and scenario vehicles.
use super::*;
use stkcraft_render::universe::{build_universe_scene, universe_projected_nodes, universe_visible_nodes};
use stkcraft_render::universe_catalog::{DataStatus, UniverseCatalog, UniverseKind, UniverseNode};

pub(super) struct ExplorerState {
    pub focus: String,
    selected: String,
    query: String,
    history: Vec<String>,
}

impl Default for ExplorerState {
    fn default() -> Self {
        Self { focus: "milky-way".into(), selected: "milky-way".into(), query: String::new(), history: Vec::new() }
    }
}

const GROUPS: &[(&str, &str)] = &[
    ("milky-way", "Milky Way"),
    ("solar-system", "Solar System"),
    ("spacecraft", "Spacecraft"),
    ("artificial-satellites", "Artificial satellites"),
    ("comets", "Comets"),
    ("kuiper-belt", "Kuiper belt"),
];

fn valid_target(catalog: &UniverseCatalog, id: &str) -> bool {
    catalog.get(id).is_some() || GROUPS.iter().any(|(group, _)| *group == id)
}

fn tint(node: &UniverseNode) -> Color32 {
    Color32::from_rgb(node.color[0], node.color[1], node.color[2])
}

impl StkApp {
    pub(super) fn universe_catalog(&self) -> UniverseCatalog {
        if let Ok(engine) = self.engine.lock() {
            return UniverseCatalog::build(engine.scenario.as_ref(), display_tai(&engine), &self.spice_positions);
        }
        UniverseCatalog::build(None, Scenario::sample().epoch, &std::collections::HashMap::new())
    }

    /// UI-local focus used by the native shell and screenshot automation; never edits a mission.
    pub fn set_explorer_focus(&mut self, id: &str) {
        let catalog = self.universe_catalog();
        if !valid_target(&catalog, id) {
            self.status = format!("{}: {id}", self.language.t("Unknown exploration target"));
            return;
        }
        if self.explorer.focus != id {
            if self.explorer.history.len() >= 32 {
                self.explorer.history.remove(0);
            }
            self.explorer.history.push(self.explorer.focus.clone());
        }
        self.explorer.focus = id.to_string();
        self.explorer.selected = id.to_string();
        self.view = View::Explorer;
        self.camera.reset();
        self.status = catalog.get(id).map(|node| node.name.clone()).unwrap_or_else(|| id.to_string());
    }

    pub(super) fn run_explorer_command(&mut self, id: &str) -> bool {
        if id == "view.explorer.reset_camera" {
            self.view = View::Explorer;
            self.camera.reset();
            return true;
        }
        if id == "view.explorer.close_up" {
            let catalog = self.universe_catalog();
            self.view = View::Explorer;
            self.camera.zoom = if catalog
                .get(&self.explorer.focus)
                .is_some_and(|node| matches!(node.kind, UniverseKind::Planet | UniverseKind::Moon | UniverseKind::DwarfPlanet))
            {
                100.0
            } else {
                (self.camera.zoom * 8.0).clamp(1e-4, 1e2)
            };
            return true;
        }
        if id == "view.explorer" {
            self.view = View::Explorer;
            return true;
        }
        if id == "view.explorer.back" {
            if let Some(previous) = self.explorer.history.pop() {
                self.explorer.focus = previous.clone();
                self.explorer.selected = previous;
                self.camera.reset();
                self.view = View::Explorer;
            }
            return true;
        }
        if let Some(target) = id.strip_prefix("view.explore.") {
            self.set_explorer_focus(target);
            return true;
        }
        false
    }

    pub(super) fn universe_command_rows(&self, query: &str) -> Vec<(String, String, String)> {
        let catalog = self.universe_catalog();
        let mut rows: Vec<_> =
            catalog.nodes().iter().map(|node| (format!("view.explore.{}", node.id), node.name.clone(), "Explore".to_string())).collect();
        for &(id, name) in GROUPS {
            if catalog.get(id).is_none() {
                rows.push((format!("view.explore.{id}"), name.to_string(), "Explore".to_string()));
            }
        }
        rows.retain(|(id, name, _)| query.is_empty() || id.to_ascii_lowercase().contains(query) || name.to_ascii_lowercase().contains(query));
        rows
    }

    pub(super) fn draw_explorer(&mut self, ui: &mut egui::Ui) {
        let catalog = self.universe_catalog();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!self.explorer.history.is_empty(), egui::Button::new(self.language.t("Back"))).clicked() {
                self.run_command("view.explorer.back");
            }
            let mut ancestors = Vec::new();
            let mut next = Some(self.explorer.focus.as_str());
            for _ in 0..16 {
                let Some(id) = next else { break };
                let Some(node) = catalog.get(id) else { break };
                ancestors.push((node.id.clone(), node.name.clone()));
                next = node.parent.as_deref();
            }
            if ancestors.is_empty() {
                ancestors.push((self.explorer.focus.clone(), self.explorer.focus.clone()));
                ancestors.push(("solar-system".to_string(), self.language.t("Solar System").to_string()));
                ancestors.push(("milky-way".to_string(), self.language.t("Milky Way").to_string()));
            }
            for (id, name) in ancestors.into_iter().rev() {
                if ui.button(name).clicked() {
                    self.run_command(&format!("view.explore.{id}"));
                }
                ui.label("/");
            }
            if ui.button(self.language.t("Reset camera")).clicked() {
                self.run_command("view.explorer.reset_camera");
            }
            if ui.button(self.language.t("Close-up")).clicked() {
                self.run_command("view.explorer.close_up");
            }
        });
        let preview = self.engine.lock().map(|engine| engine.scenario.is_none()).unwrap_or(true);
        if preview {
            ui.label(self.language.t("Preview epoch: 2026-01-01 UTC · create or open a scenario to set mission time"));
        }
        let area = ui.available_size();
        let nav_width = (area.x * 0.24).clamp(180.0, 260.0);
        let info_width = if area.x >= 1000.0 { 250.0 } else { 0.0 };
        let canvas_width = (area.x - nav_width - info_width - 32.0).max(2.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(nav_width, area.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                self.draw_universe_browser(ui, &catalog);
                if info_width == 0.0 {
                    self.draw_universe_details(ui, &catalog);
                }
            });
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2(canvas_width, area.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                self.draw_universe_canvas(ui, &catalog);
            });
            if info_width > 0.0 {
                ui.separator();
                ui.allocate_ui_with_layout(egui::vec2(info_width, area.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                    self.draw_universe_details(ui, &catalog);
                });
            }
        });
    }

    fn draw_universe_browser(&mut self, ui: &mut egui::Ui, catalog: &UniverseCatalog) {
        ui.heading(self.language.t("Universe explorer"));
        ui.add(egui::TextEdit::singleline(&mut self.explorer.query).hint_text(self.language.t("Search celestial objects")));
        ui.add_space(8.0);
        for &(id, title) in GROUPS {
            if ui.selectable_label(self.explorer.focus == id, self.language.t(title)).clicked() {
                self.run_command(&format!("view.explore.{id}"));
            }
        }
        ui.separator();
        ui.label(format!("{}: {}", self.language.t("Catalog objects"), catalog.nodes().len()));
        egui::ScrollArea::vertical().id_salt("universe-hierarchy").max_height((ui.available_height() - 16.0).max(100.0)).show(ui, |ui| {
            let query = self.explorer.query.trim().to_ascii_lowercase();
            if query.is_empty() {
                for node in catalog.children("milky-way") {
                    self.draw_universe_tree(ui, catalog, node, 0);
                }
            } else {
                for node in catalog
                    .nodes()
                    .iter()
                    .filter(|node| node.id.to_ascii_lowercase().contains(&query) || node.name.to_ascii_lowercase().contains(&query))
                    .take(512)
                {
                    if ui.selectable_label(self.explorer.selected == node.id, &node.name).clicked() {
                        self.run_command(&format!("view.explore.{}", node.id));
                    }
                }
            }
        });
    }

    fn draw_universe_tree(&mut self, ui: &mut egui::Ui, catalog: &UniverseCatalog, node: &UniverseNode, depth: usize) {
        if depth >= 6 {
            return;
        }
        let has_children = catalog.children(&node.id).next().is_some();
        if has_children {
            egui::CollapsingHeader::new(&node.name)
                .id_salt(format!("universe-node-{}", node.id))
                .default_open(node.id == "solar-system" || node.id == "sun")
                .show(ui, |ui| {
                    if ui.selectable_label(self.explorer.focus == node.id, self.language.t("Explore this system")).clicked() {
                        self.run_command(&format!("view.explore.{}", node.id));
                    }
                    for child in catalog.children(&node.id).take(512) {
                        self.draw_universe_tree(ui, catalog, child, depth + 1);
                    }
                });
        } else if ui.selectable_label(self.explorer.selected == node.id, egui::RichText::new(&node.name).color(tint(node))).clicked() {
            self.run_command(&format!("view.explore.{}", node.id));
        }
    }

    fn draw_universe_details(&mut self, ui: &mut egui::Ui, catalog: &UniverseCatalog) {
        egui::ScrollArea::vertical().id_salt("universe-details").show(ui, |ui| {
            let Some(node) = catalog.get(&self.explorer.selected) else {
                let title = GROUPS.iter().find(|(id, _)| *id == self.explorer.selected).map(|(_, title)| *title).unwrap_or("Object information");
                ui.heading(self.language.t(title));
                ui.label(self.language.t("Select an object to inspect its host and data source"));
                if self.explorer.selected == "artificial-satellites" {
                    ui.label(self.language.t("Mission satellites come from the open scenario"));
                    if ui.button(self.language.t("Load sample")).clicked() {
                        self.run_command("scenario.sample");
                    }
                }
                let group = self.explorer.selected.clone();
                let kind = match group.as_str() {
                    "spacecraft" => Some(UniverseKind::Spacecraft),
                    "artificial-satellites" => Some(UniverseKind::ArtificialSatellite),
                    "comets" => Some(UniverseKind::Comet),
                    _ => None,
                };
                // Context planets remain on the canvas; the category list contains only its own objects.
                for member in universe_visible_nodes(catalog, &group).into_iter().filter(|node| Some(node.kind) == kind).take(128) {
                    if ui.selectable_label(false, &member.name).clicked() {
                        self.explorer.selected = member.id.clone();
                    }
                }
                return;
            };
            ui.heading(egui::RichText::new(&node.name).color(tint(node)));
            ui.label(self.language.t(kind_label(node.kind)));
            ui.add_space(8.0);
            ui.label(format!("{}: {}", self.language.t("Data status"), node.status.as_str()));
            if node.status == DataStatus::Unavailable {
                ui.colored_label(Tokens::get().warn, self.language.t("Position unavailable at this epoch"));
            }
            if let Some(host) = node.host.as_deref().and_then(|id| catalog.get(id)) {
                ui.label(format!("{}: {}", self.language.t("Host body"), host.name));
            }
            if node.radius_km.is_finite() && node.radius_km > 0.0 {
                ui.label(format!("{}: {:.3} km", self.language.t("Radius"), node.radius_km));
            }
            if let Some(radius) = node.orbit_radius_km.filter(|radius| radius.is_finite() && *radius > 0.0) {
                ui.label(format!("{}: {:.4} AU", self.language.t("Orbit scale"), radius / stkcraft_render::AU_KM));
            }
            ui.separator();
            ui.label(&node.description);
            ui.add_space(8.0);
            ui.strong(self.language.t("Source"));
            if node.source.starts_with("https://") && !node.source.contains(char::is_whitespace) {
                ui.hyperlink_to(self.language.t("Open primary source"), &node.source);
            } else {
                ui.label(&node.source);
            }
            ui.separator();
            if ui.button(self.language.t("Explore this system")).clicked() {
                self.run_command(&format!("view.explore.{}", node.id));
            }
            ui.label(self.language.t("Markers are enlarged; schematic layouts are labelled in the data source"));
        });
    }

    fn draw_universe_canvas(&mut self, ui: &mut egui::Ui, catalog: &UniverseCatalog) {
        ui.label(self.language.t("Click to inspect · double-click to explore · drag to orbit · scroll to zoom"));
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera.zoom_by(scroll / 60.0);
            }
        }
        if response.dragged_by(egui::PointerButton::Secondary) {
            let delta = response.drag_delta();
            self.camera.pan_by(delta.x, delta.y);
        } else if response.dragged_by(egui::PointerButton::Primary) {
            let delta = response.drag_delta();
            self.camera.drag(delta.x, delta.y);
        }
        let width = rect.width() as u32;
        let height = rect.height() as u32;
        let scene = build_universe_scene(catalog, &self.explorer.focus, self.camera, width, height);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 10, 16));
        for point in &scene.stars {
            painter.circle_filled(
                rect.min + egui::vec2(point.x, point.y),
                point.radius,
                Color32::from_rgb(point.color[0], point.color[1], point.color[2]),
            );
        }
        for disk in &scene.disks {
            painter.circle_filled(rect.min + egui::vec2(disk.x, disk.y), disk.radius, Color32::from_rgb(disk.color[0], disk.color[1], disk.color[2]));
        }
        for line in &scene.lines {
            let points = line.points.iter().map(|&(x, y)| rect.min + egui::vec2(x, y)).collect();
            painter.add(egui::Shape::line(points, Stroke::new(line.width, Color32::from_rgb(line.color[0], line.color[1], line.color[2]))));
        }
        for image in &scene.images {
            if image.image_width == 0 || image.image_height == 0 || image.rgba.is_empty() {
                continue;
            }
            let key = scene_image_key(image);
            let texture = if let Some(texture) = self.image_textures.get(&key) {
                texture.id()
            } else {
                if self.image_textures.len() >= 24 {
                    self.image_textures.clear();
                }
                let texture = ui.ctx().load_texture(format!("universe-image-{key}"), scene_image_texture(image), egui::TextureOptions::LINEAR);
                let id = texture.id();
                self.image_textures.insert(key, texture);
                id
            };
            painter.image(
                texture,
                egui::Rect::from_min_size(rect.min + egui::vec2(image.x, image.y), egui::vec2(image.width, image.height)),
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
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
        let projected = universe_projected_nodes(catalog, &self.explorer.focus, self.camera, width, height);
        if let Some((_, (x, y))) = projected.iter().find(|(node, _)| node.id == self.explorer.selected) {
            painter.circle_stroke(rect.min + egui::vec2(*x, *y), 10.0, Stroke::new(1.5, Tokens::get().accent));
        }
        if response.clicked() || response.double_clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let local = pointer - rect.min;
                let pick = projected
                    .iter()
                    .filter_map(|(node, (x, y))| {
                        let distance = (x - local.x).hypot(y - local.y);
                        (distance <= 14.0).then_some((node.id.clone(), distance))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((id, _)) = pick {
                    self.explorer.selected = id.clone();
                    if response.double_clicked() {
                        self.run_command(&format!("view.explore.{id}"));
                    }
                }
            }
        }
        if let Some(note) = scene.notes.first() {
            let galley = painter.layout(note.to_string(), FontId::proportional(11.0), Tokens::get().text_dim, (rect.width() - 20.0).max(1.0));
            let position = rect.left_bottom() + egui::vec2(10.0, -galley.size().y - 10.0);
            painter.galley(position, galley, Tokens::get().text_dim);
        }
    }
}

fn kind_label(kind: UniverseKind) -> &'static str {
    match kind {
        UniverseKind::Galaxy => "Galaxy",
        UniverseKind::StarSystem => "Stellar system",
        UniverseKind::Star => "Host star",
        UniverseKind::Planet => "Planet",
        UniverseKind::Moon => "Natural satellite",
        UniverseKind::DwarfPlanet => "Dwarf planet",
        UniverseKind::Spacecraft => "Spacecraft",
        UniverseKind::ArtificialSatellite => "Artificial satellites",
        UniverseKind::Comet => "Comets",
        UniverseKind::Belt => "Kuiper belt",
    }
}
