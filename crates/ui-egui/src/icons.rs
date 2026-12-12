//! ArtCraft Lucide icons, loaded as external raster resources and tinted to the active theme.

use egui::{Color32, Rect, Response, Sense, Ui, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    // Objects and celestial bodies
    Satellite,
    Facility,
    Target,
    Sensor,
    Planet,
    Moon,
    Galaxy,
    Sun,
    // Menu / document
    New,
    Open,
    Save,
    Undo,
    Redo,
    Settings,
    Help,
    Theme,
    // Tools and navigation
    Play,
    Pause,
    Time,
    ZoomIn,
    ZoomOut,
    View,
    Fullscreen,
    Export,
    Search,
    // Status
    Visible,
    Hidden,
    Selected,
    Warning,
    Success,
    // Generic
    Add,
    Brand,
}

pub const ALL: [Icon; 32] = [
    Icon::Satellite,
    Icon::Facility,
    Icon::Target,
    Icon::Sensor,
    Icon::Planet,
    Icon::Moon,
    Icon::Galaxy,
    Icon::Sun,
    Icon::New,
    Icon::Open,
    Icon::Save,
    Icon::Undo,
    Icon::Redo,
    Icon::Settings,
    Icon::Help,
    Icon::Theme,
    Icon::Play,
    Icon::Pause,
    Icon::Time,
    Icon::ZoomIn,
    Icon::ZoomOut,
    Icon::View,
    Icon::Fullscreen,
    Icon::Export,
    Icon::Search,
    Icon::Visible,
    Icon::Hidden,
    Icon::Selected,
    Icon::Warning,
    Icon::Success,
    Icon::Add,
    Icon::Brand,
];

fn resource(icon: Icon) -> &'static str {
    let __trace = stkcraft_trace::begin("ui::icons::resource", || serde_json::json!({"icon":format!("{:?}",icon)}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match icon {
        Icon::Satellite => "icons/satellite.png",
        Icon::Facility => "icons/house.png",
        Icon::Target => "icons/crosshair.png",
        Icon::Sensor => "icons/radar.png",
        Icon::Planet => "icons/orbit.png",
        Icon::Moon => "icons/moon.png",
        Icon::Galaxy => "icons/sparkles.png",
        Icon::Sun => "icons/sun.png",
        Icon::New => "icons/file-plus.png",
        Icon::Open => "icons/folder-open.png",
        Icon::Save => "icons/save.png",
        Icon::Undo => "icons/undo-2.png",
        Icon::Redo => "icons/redo-2.png",
        Icon::Settings => "icons/settings.png",
        Icon::Help => "icons/circle-help.png",
        Icon::Theme => "icons/palette.png",
        Icon::Play => "icons/play.png",
        Icon::Pause => "icons/pause.png",
        Icon::Time => "icons/clock.png",
        Icon::ZoomIn => "icons/zoom-in.png",
        Icon::ZoomOut => "icons/zoom-out.png",
        Icon::View | Icon::Visible => "icons/eye.png",
        Icon::Fullscreen => "icons/maximize-2.png",
        Icon::Export => "icons/download.png",
        Icon::Search => "icons/search.png",
        Icon::Hidden => "icons/eye-off.png",
        Icon::Selected | Icon::Success => "icons/circle-check.png",
        Icon::Warning => "icons/triangle-alert.png",
        Icon::Add => "icons/plus.png",
        Icon::Brand => "brand/albatross.png",
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"resource":value})
    });
    __result
}

/// Paint an external icon; retain its native color for the albatross mark.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let __trace = stkcraft_trace::begin(
        "ui::icons::paint",
        || serde_json::json!({"icon":format!("{:?}",icon),"width":rect.width(),"height":rect.height(),"color":color.to_array()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let ctx = painter.ctx();
        let name = resource(icon);
        let id = egui::Id::unique(("artcraft-icon", name));
        let cached = ctx.data(|data| data.get_temp::<Option<egui::TextureHandle>>(id));
        let texture = match cached {
            Some(Some(texture)) => texture,
            Some(None) => return,
            None => match stkcraft_render::load_interface_image(name) {
                Ok(image) => {
                    let image = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
                    let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
                    ctx.data_mut(|data| data.insert_temp(id, Some(texture.clone())));
                    texture
                }
                #[cfg(target_arch = "wasm32")]
                Err(stkcraft_render::ResourceError::Pending(_)) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                    return;
                }
                Err(error) => {
                    eprintln!("interface resource unavailable: {error}");
                    ctx.data_mut(|data| data.insert_temp(id, None::<egui::TextureHandle>));
                    return;
                }
            },
        };
        let tint = if icon == Icon::Brand { Color32::WHITE } else { color };
        painter.image(texture.id(), rect, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), tint);
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"completed":true})
    });
    __result
}

/// Clickable icon button with tooltip.
pub fn button(ui: &mut Ui, icon: Icon, size: f32, tooltip: &str) -> Response {
    let __trace = stkcraft_trace::begin("ui::icons::button", || serde_json::json!({"icon":format!("{:?}",icon),"size":size,"tooltip_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        let color = if response.hovered() { Color32::from_rgb(220, 235, 250) } else { Color32::from_rgb(150, 175, 200) };
        paint(ui.painter(), rect, icon, color);
        response.on_hover_text(tooltip)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"clicked":value.clicked(),"hovered":value.hovered()})
    });
    __result
}

/// Non-interactive icon.
pub fn show(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let __trace = stkcraft_trace::begin("ui::icons::show", || serde_json::json!({"icon":format!("{:?}",icon),"size":size,"color":color.to_array()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        paint(ui.painter(), rect, icon, color);
        response
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"hovered":value.hovered()})
    });
    __result
}

pub fn kind_icon(kind: stkcraft_scenario::ObjectKind) -> Icon {
    let __trace = stkcraft_trace::begin("ui::icons::kind_icon", || serde_json::json!({"kind":kind.as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match kind {
        stkcraft_scenario::ObjectKind::Satellite => Icon::Satellite,
        stkcraft_scenario::ObjectKind::Facility => Icon::Facility,
        stkcraft_scenario::ObjectKind::Target => Icon::Target,
        stkcraft_scenario::ObjectKind::Sensor => Icon::Sensor,
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"icon":format!("{:?}",value)})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_loads_its_external_artcraft_resource() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::icons::every_icon_loads_its_external_artcraft_resource", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for icon in ALL {
                let name = resource(icon);
                let image = stkcraft_render::load_interface_image(name).unwrap_or_else(|error| panic!("{name}: {error}"));
                assert!(image.width() > 0 && image.height() > 0, "{name}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn all_icons_paint_at_requested_size() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::icons::all_icons_paint_at_requested_size", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let ctx = egui::Context::default();
            let input =
                egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for icon in ALL {
                        let response = show(ui, icon, 20.0, Color32::WHITE);
                        assert_eq!(response.rect.width(), 20.0);
                        assert_eq!(response.rect.height(), 20.0);
                    }
                });
            });
            output.textures_delta.clear();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn icon_set_covers_objects_menus_tools_and_status() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::icons::icon_set_covers_objects_menus_tools_and_status", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(ALL.len(), 32);
            for icon in [
                Icon::Satellite,
                Icon::Facility,
                Icon::Target,
                Icon::Sensor,
                Icon::Planet,
                Icon::Moon,
                Icon::Galaxy,
                Icon::Sun,
                Icon::New,
                Icon::Open,
                Icon::Save,
                Icon::Undo,
                Icon::Redo,
                Icon::Settings,
                Icon::Help,
                Icon::Theme,
                Icon::Play,
                Icon::Pause,
                Icon::Time,
                Icon::ZoomIn,
                Icon::ZoomOut,
                Icon::View,
                Icon::Fullscreen,
                Icon::Export,
                Icon::Search,
                Icon::Visible,
                Icon::Hidden,
                Icon::Selected,
                Icon::Warning,
                Icon::Success,
            ] {
                assert!(ALL.contains(&icon));
            }
            assert_eq!(kind_icon(stkcraft_scenario::ObjectKind::Satellite), Icon::Satellite);
            assert_eq!(kind_icon(stkcraft_scenario::ObjectKind::Sensor), Icon::Sensor);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
