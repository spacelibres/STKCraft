//! The original albatross mark, loaded from the shared external resource root.

use egui::{ColorImage, IconData};

pub fn load() -> Result<image::RgbaImage, stkcraft_render::ResourceError> {
    let __trace = stkcraft_trace::begin("ui::brand::load", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| stkcraft_render::load_interface_image("brand/albatross.png"))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","width":v.width(),"height":v.height()}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

pub fn color_image(image: &image::RgbaImage) -> ColorImage {
    let __trace = stkcraft_trace::begin("ui::brand::color_image", || serde_json::json!({"width":image.width(),"height":image.height()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw()))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"size":value.size})
    });
    __result
}

pub fn icon_data(image: &image::RgbaImage) -> IconData {
    let __trace = stkcraft_trace::begin("ui::brand::icon_data", || serde_json::json!({"width":image.width(),"height":image.height()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| IconData { rgba: image.as_raw().clone(), width: image.width(), height: image.height() })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"width":value.width,"height":value.height,"bytes":value.rgba.len()})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn application_mark_is_the_original_albatross_asset() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::brand::application_mark_is_the_original_albatross_asset", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let image = load().unwrap();
            let expected = stkcraft_render::load_interface_image("brand/albatross.png").unwrap();
            assert_eq!(image, expected);
            assert_eq!(icon_data(&image).rgba, *image.as_raw());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
