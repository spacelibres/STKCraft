//! The original albatross mark, loaded from the shared external resource root.

use egui::{ColorImage, IconData};

pub fn load() -> Result<image::RgbaImage, stkcraft_render::ResourceError> {
    stkcraft_render::load_interface_image("brand/albatross.png")
}

pub fn color_image(image: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw())
}

pub fn icon_data(image: &image::RgbaImage) -> IconData {
    IconData { rgba: image.as_raw().clone(), width: image.width(), height: image.height() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn application_mark_is_the_original_albatross_asset() {
        let image = load().unwrap();
        let expected = stkcraft_render::load_interface_image("brand/albatross.png").unwrap();
        assert_eq!(image, expected);
        assert_eq!(icon_data(&image).rgba, *image.as_raw());
    }
}
