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
        let __trace = stkcraft_trace::begin("ui::universe_view::attach", || serde_json::json!({"state_present":state.is_some()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.state = state;
            self.renderer = None;
            self.texture = None;
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"state_present":self.state.is_some(),"renderer_present":self.renderer.is_some()})
        });
        __result
    }

    pub fn paint(
        &mut self,
        painter: &egui::Painter,
        rect: egui::Rect,
        frame: &PreparedFrame,
        width: u32,
        height: u32,
    ) -> Result<bool, UniverseError> {
        let __trace = stkcraft_trace::begin(
            "ui::universe_view::paint",
            || serde_json::json!({"width":width,"height":height,"batches":frame.batches.len(),"anchors":frame.anchors.len(),"renderer_present":self.renderer.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","painted":v,"renderer_present":self.renderer.is_some()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}
