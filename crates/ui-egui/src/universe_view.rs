//! The egui adapter owns GPU presentation; physical scene construction stays in render.

use eframe::{egui_wgpu::RenderState, wgpu};
use stkcraft_render::universe::{Camera3d, GpuRenderer, PreparedFrame, UniverseError};

#[derive(Default)]
pub struct UniverseView {
    pub camera: Camera3d,
    state: Option<RenderState>,
    renderer: Option<GpuRenderer>,
    texture: Option<egui::TextureId>,
}

impl UniverseView {
    pub fn attach(&mut self, state: Option<RenderState>) {
        self.state = state;
        self.renderer = None;
        self.texture = None;
    }

    pub fn paint(
        &mut self,
        painter: &egui::Painter,
        rect: egui::Rect,
        frame: &PreparedFrame,
        width: u32,
        height: u32,
    ) -> Result<bool, UniverseError> {
        let Some(state) = &self.state else { return Ok(false) };
        if self.renderer.is_none() {
            match GpuRenderer::new(&state.device, &state.queue) {
                Ok(renderer) => self.renderer = Some(renderer),
                Err(UniverseError::ResourcePending(name)) => {
                    painter.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("Loading resource: {name}"),
                        egui::FontId::proportional(14.0),
                        egui::Color32::LIGHT_GRAY,
                    );
                    return Ok(true);
                }
                Err(error) => return Err(error),
            }
        }
        let Some(renderer) = &mut self.renderer else { return Ok(false) };
        match renderer.render(&state.device, &state.queue, frame, width, height) {
            Ok(()) => {}
            Err(UniverseError::ResourcePending(name)) => {
                painter.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("Loading resource: {name}"),
                    egui::FontId::proportional(14.0),
                    egui::Color32::LIGHT_GRAY,
                );
                return Ok(true);
            }
            Err(error) => return Err(error),
        }
        let Some(view) = renderer.view() else { return Ok(false) };
        let mut egui_renderer = state.renderer.write();
        let id = if let Some(id) = self.texture {
            egui_renderer.update_egui_texture_from_wgpu_texture(&state.device, view, wgpu::FilterMode::Linear, id);
            id
        } else {
            let id = egui_renderer.register_native_texture(&state.device, view, wgpu::FilterMode::Linear);
            self.texture = Some(id);
            id
        };
        painter.image(id, rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        Ok(true)
    }
}
