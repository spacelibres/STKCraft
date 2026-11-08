//! Albatross brand asset loading. The image is expected at assets/brand/albatross.png
//! (placed by the repository standards); a cloned checkout under dist/brand is accepted as a
//! development fallback. When no image is found the shell keeps its code-drawn brand mark.

use std::path::PathBuf;

use egui::{ColorImage, IconData};

const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;

pub fn candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(path) = std::env::var_os("STKCRAFT_BRAND_PATH") {
        paths.push(PathBuf::from(path));
    }
    paths.push(PathBuf::from("assets/brand/albatross.png"));
    paths.push(PathBuf::from("dist/brand/albatross.png"));
    paths.push(PathBuf::from("../dist/brand/albatross.png"));
    paths
}

/// Load and decode the logo. Returns None for a missing, oversized or undecodable file; the
/// caller then falls back to the code-drawn brand mark.
pub fn load() -> Option<image::RgbaImage> {
    for path in candidates() {
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        if metadata.len() == 0 || metadata.len() > MAX_IMAGE_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(decoded) = image::load_from_memory(&bytes) else {
            continue;
        };
        if decoded.width() == 0 || decoded.height() == 0 || decoded.width() > MAX_SIDE || decoded.height() > MAX_SIDE {
            continue;
        }
        return Some(decoded.to_rgba8());
    }
    None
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
    fn load_is_optional_and_never_panics() {
        // The repository may or may not have the asset; both outcomes are fine.
        if let Some(image) = load() {
            assert!(image.width() > 0);
            assert!(image.height() > 0);
            let color = color_image(&image);
            assert_eq!(color.size, [image.width() as usize, image.height() as usize]);
            let icon = icon_data(&image);
            assert_eq!(icon.width, image.width());
            assert_eq!(icon.height, image.height());
        }
        assert!(!candidates().is_empty());
    }
}
