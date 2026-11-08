//! Font loading for the ArtCraft shell. Never commits font files.
//!
//! Order: a system UI face first (Segoe UI on Windows, SF/Helvetica on macOS,
//! DejaVu/Noto on Linux), then a system CJK face for Chinese, and finally faces embedded from a
//! craft-fonts checkout (empty unless the crate was built with CRAFT_FONTS_DIR).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use egui::{Context, FontData, FontDefinitions, FontFamily};

/// A font from the optional craft-fonts build input (empty unless built with CRAFT_FONTS_DIR).
#[allow(dead_code)]
pub struct CraftFont {
    pub family: &'static str,
    pub style: &'static str,
    /// ISO 15924 scripts the font is for, e.g. "Jpan".
    pub scripts: &'static [&'static str],
    pub bytes: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/craft_fonts.rs"));

const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct FontStatus {
    pub ui: Option<String>,
    pub cjk: Option<String>,
    pub embedded: usize,
    pub families: Vec<String>,
}

static STATUS: OnceLock<FontStatus> = OnceLock::new();

pub fn status() -> Option<FontStatus> {
    STATUS.get().cloned()
}

pub fn embedded_count() -> usize {
    CRAFT_FONTS.len()
}

pub fn embedded_families() -> Vec<&'static str> {
    CRAFT_FONTS.iter().map(|font| font.family).collect()
}

/// Install the font stack. Returns true when at least one extra face was added.
pub fn install(ctx: &Context) -> bool {
    let force_craft = std::env::var_os("STKCRAFT_FONT_FORCE_CRAFT").is_some();
    let mut fonts = FontDefinitions::default();
    let mut added = 0usize;
    let mut status =
        FontStatus { embedded: embedded_count(), families: embedded_families().into_iter().map(str::to_string).collect(), ..FontStatus::default() };

    if !force_craft {
        if let Some((path, bytes)) = first_system_font(&system_ui_candidates()) {
            status.ui = Some(path.display().to_string());
            fonts.font_data.insert("stkcraft-system-ui".to_string(), FontData::from_owned(bytes).into());
            if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
                family.insert(0, "stkcraft-system-ui".to_string());
            }
            if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
                family.insert(1.min(family.len()), "stkcraft-system-ui".to_string());
            }
            added += 1;
        }
    }

    if !force_craft {
        if let Some((path, bytes)) = first_system_font(&system_cjk_candidates()) {
            status.cjk = Some(path.display().to_string());
            fonts.font_data.insert("stkcraft-system-cjk".to_string(), FontData::from_owned(bytes).into());
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                if let Some(list) = fonts.families.get_mut(&family) {
                    list.push("stkcraft-system-cjk".to_string());
                }
            }
            added += 1;
        }
    }

    let mut inter_key: Option<String> = None;
    let mut cjk_key: Option<String> = None;
    for (index, font) in CRAFT_FONTS.iter().enumerate() {
        if font.bytes.is_empty() {
            continue;
        }
        let key = format!("stkcraft-craft-{index}");
        fonts.font_data.insert(key.clone(), FontData::from_static(font.bytes).into());
        if font.family == "Inter" && font.style == "Regular" {
            inter_key = Some(key.clone());
        }
        if font.family == "Noto Sans CJK SC" && font.style == "Regular" {
            cjk_key = Some(key.clone());
        }
        added += 1;
    }
    // ArtCraft fonts lead the stack when the build embedded them: Inter for Latin UI text,
    // Noto Sans CJK SC immediately after it so Chinese names use the suite face, then the
    // system faces as a final fallback. Without CRAFT_FONTS_DIR the system faces stay first.
    let has_inter = inter_key.is_some();
    if let Some(key) = inter_key {
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, key);
        }
    }
    if let Some(key) = cjk_key {
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                let at = if family == FontFamily::Proportional && has_inter { 1.min(list.len()) } else { list.len() };
                list.insert(at, key.clone());
            }
        }
    }
    for (index, font) in CRAFT_FONTS.iter().enumerate() {
        if font.bytes.is_empty() || font.family == "Inter" || font.family == "Noto Sans CJK SC" {
            continue;
        }
        let key = format!("stkcraft-craft-{index}");
        if !fonts.font_data.contains_key(&key) {
            fonts.font_data.insert(key.clone(), FontData::from_static(font.bytes).into());
        }
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.push(key);
        }
        added += 1;
    }

    ctx.set_fonts(fonts);
    let _ = STATUS.set(status);
    added > 0
}

fn system_ui_candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let fonts = windows_fonts_dir();
        return ["segoeui.ttf", "SegoeUI.ttf", "tahoma.ttf", "arial.ttf"].iter().map(|name| fonts.join(name)).collect();
    }
    if cfg!(target_os = "macos") {
        return [
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "/System/Library/Fonts/HelveticaNeue.ttc",
            "/Library/Fonts/Arial.ttf",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
    }
    [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/opentype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

fn system_cjk_candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let fonts = windows_fonts_dir();
        return ["msyh.ttc", "msyhbd.ttc", "simhei.ttf", "simsun.ttc", "MicrosoftYaHei.ttf"].iter().map(|name| fonts.join(name)).collect();
    }
    if cfg!(target_os = "macos") {
        return ["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/STHeiti Light.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"]
            .iter()
            .map(PathBuf::from)
            .collect();
    }
    [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJKSC-Regular.otf",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

fn windows_fonts_dir() -> PathBuf {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".to_string());
    Path::new(&windir).join("Fonts")
}

fn first_system_font(candidates: &[PathBuf]) -> Option<(PathBuf, Vec<u8>)> {
    for path in candidates {
        if let Ok(metadata) = std::fs::metadata(path) {
            if metadata.len() == 0 || metadata.len() > MAX_FONT_BYTES {
                continue;
            }
        } else {
            continue;
        }
        if let Ok(bytes) = std::fs::read(path) {
            if !bytes.is_empty() {
                return Some((path.clone(), bytes));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_is_idempotent_and_never_panics() {
        let ctx = egui::Context::default();
        let _ = install(&ctx);
        let _ = install(&ctx);
    }

    #[test]
    fn embedded_faces_are_optional() {
        // Without CRAFT_FONTS_DIR the table is empty; with it the faces are present.
        let families = embedded_families();
        assert_eq!(families.len(), embedded_count());
        if std::env::var_os("CRAFT_FONTS_DIR").is_some() {
            assert!(embedded_count() > 0, "craft-fonts table must not be empty");
            assert!(families.contains(&"Inter"), "Inter must be embedded from the Latin catalog");
            assert!(families.contains(&"Noto Sans CJK SC"), "Noto Sans CJK SC must be embedded");
        }
    }
}
