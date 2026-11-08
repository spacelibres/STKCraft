//! CJK and product font loading. Fonts are never committed to this repository.

use std::path::{Path, PathBuf};

use egui::{FontData, FontFamily, FontInsert, FontPriority, InsertFontFamily};

/// Install the product font stack: the default Latin face first, CJK fallback after it.
///
/// Sources, in order: `CRAFT_FONTS_DIR` (shared craft-fonts checkout), then system fonts.
pub fn install(ctx: &egui::Context) -> bool {
    let Some(bytes) = load_cjk_font() else {
        return false;
    };
    ctx.add_font(FontInsert::new(
        "stkcraft-cjk",
        FontData::from_owned(bytes),
        vec![
            InsertFontFamily { family: FontFamily::Proportional, priority: FontPriority::Lowest },
            InsertFontFamily { family: FontFamily::Monospace, priority: FontPriority::Lowest },
        ],
    ));
    true
}

fn load_cjk_font() -> Option<Vec<u8>> {
    if let Ok(dir) = std::env::var("CRAFT_FONTS_DIR") {
        if let Some(bytes) = read_first_font(Path::new(&dir)) {
            return Some(bytes);
        }
    }
    for candidate in system_candidates() {
        if let Ok(bytes) = std::fs::read(&candidate) {
            return Some(bytes);
        }
    }
    None
}

fn read_first_font(dir: &Path) -> Option<Vec<u8>> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path: PathBuf = entry.path();
        let extension = path.extension().and_then(|value| value.to_str()).map(str::to_ascii_lowercase);
        if matches!(extension.as_deref(), Some("ttf" | "otf" | "ttc")) {
            if let Ok(bytes) = std::fs::read(&path) {
                return Some(bytes);
            }
        }
    }
    None
}

fn system_candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let mut fonts = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".to_string()));
        fonts.push("Fonts");
        return ["msyh.ttc", "msyhbd.ttc", "simhei.ttf", "simsun.ttc"].iter().map(|name| fonts.join(name)).collect();
    }
    if cfg!(target_os = "macos") {
        return vec![PathBuf::from("/System/Library/Fonts/PingFang.ttc"), PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc")];
    }
    vec![
        PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"),
    ]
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
}
