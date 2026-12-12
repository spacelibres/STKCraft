//! Runtime font loading. Optional craft-fonts files stay outside the executable.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use egui::{Context, FontData, FontDefinitions, FontFamily};

const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct FontStatus {
    pub ui: Option<String>,
    pub cjk: Option<String>,
    pub japanese: Option<String>,
    pub korean: Option<String>,
    pub external: usize,
    pub error: Option<String>,
    pub families: Vec<String>,
}

static STATUS: OnceLock<FontStatus> = OnceLock::new();

pub fn status() -> Option<FontStatus> {
    let __trace = stkcraft_trace::begin("ui::fonts::status", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| STATUS.get().cloned())();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some(v) => {
                serde_json::json!({"available":true,"ui":v.ui.is_some(),"cjk":v.cjk.is_some(),"japanese":v.japanese.is_some(),"korean":v.korean.is_some(),"external":v.external,"error":v.error.is_some(),"paths_redacted":true})
            }
            None => serde_json::json!({"available":false}),
        }
    });
    __result
}

/// Install the font stack. Returns true when at least one extra face was added.
pub fn install(ctx: &Context) -> bool {
    let __trace = stkcraft_trace::begin("ui::fonts::install", || serde_json::json!({"context":"provided"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut fonts = FontDefinitions::default();
        let mut added = 0usize;
        let mut status = FontStatus::default();

        {
            if let Some((path, bytes)) = first_system_font(&with_local_font("Inter-Regular.ttf", system_ui_candidates()), &[]) {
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

        {
            if let Some((path, bytes)) = first_system_font(&with_local_font("NotoSansCJKsc-Regular.otf", system_cjk_candidates()), &['中', '文']) {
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

        // A Chinese face is not evidence that Korean Hangul or Japanese kana exist.
        // Keep each system fallback external and verify representative script glyphs.
        for (key, candidates, required, slot) in [
            (
                "stkcraft-system-japanese",
                with_local_font("ShipporiMincho-Regular.ttf", system_japanese_candidates()),
                &['あ', 'カ'][..],
                &mut status.japanese,
            ),
            ("stkcraft-system-korean", with_local_font("NanumGothic-Regular.ttf", system_korean_candidates()), &['한', '글'][..], &mut status.korean),
        ] {
            if let Some((path, bytes)) = first_system_font(&candidates, required) {
                let display = path.display().to_string();
                *slot = Some(display.clone());
                if status.cjk.as_deref() == Some(display.as_str()) || fonts.font_data.values().any(|data| data.bytes() == bytes.as_slice()) {
                    continue;
                }
                fonts.font_data.insert(key.to_string(), FontData::from_owned(bytes).into());
                for family in [FontFamily::Proportional, FontFamily::Monospace] {
                    if let Some(list) = fonts.families.get_mut(&family) {
                        list.push(key.to_string());
                    }
                }
                added += 1;
            }
        }

        #[cfg(not(target_arch = "wasm32"))]
        if let Some(root) = std::env::var_os("CRAFT_FONTS_DIR") {
            match external_fonts(Path::new(&root)) {
                Ok(faces) => {
                    for (index, face) in faces.into_iter().enumerate() {
                        let key = format!("stkcraft-craft-{index}");
                        fonts.font_data.insert(key.clone(), FontData::from_owned(face.bytes).into());
                        for family in [FontFamily::Proportional, FontFamily::Monospace] {
                            if let Some(list) = fonts.families.get_mut(&family) {
                                // Regular UI faces precede system fallbacks; other faces extend coverage.
                                if face.style == "Regular" && face.family == "Inter" && family == FontFamily::Proportional {
                                    list.insert(0, key.clone());
                                } else {
                                    list.push(key.clone());
                                }
                            }
                        }
                        status.families.push(face.family);
                        status.external += 1;
                        added += 1;
                    }
                }
                Err(error) => status.error = Some(error),
            }
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let env = craft_font_catalog::FontEnv::from_process();
            if craft_font_catalog::font_store_dir(&env).is_some_and(|dir| dir.is_dir()) {
                let catalog = craft_font_catalog::Catalog::new(env);
                let count = catalog.rescan();
                let mut loaded = 0usize;
                let mut total = 0usize;
                for face in catalog
                    .faces()
                    .iter()
                    .filter(|face| {
                        face.source == craft_font_catalog::Source::Store
                            && face.index == 0
                            && face.family.eq_ignore_ascii_case("Inter")
                            && face.style.eq_ignore_ascii_case("Regular")
                    })
                    .take(64)
                {
                    let Ok(data) = catalog.load(face) else { continue };
                    if data.bytes.is_empty() || data.bytes.len() as u64 > MAX_FONT_BYTES {
                        continue;
                    }
                    let Some(next) = total.checked_add(data.bytes.len()) else { break };
                    if next > 128 * 1024 * 1024 {
                        break;
                    }
                    if ttf_parser::Face::parse(&data.bytes, 0).is_err() {
                        continue;
                    }
                    let key = format!("stkcraft-suite-{loaded}");
                    fonts.font_data.insert(key.clone(), FontData::from_owned(data.bytes.to_vec()).into());
                    for family in [FontFamily::Proportional, FontFamily::Monospace] {
                        if let Some(list) = fonts.families.get_mut(&family) {
                            list.push(key.clone());
                        }
                    }
                    total = next;
                    loaded += 1;
                    status.external += 1;
                    status.families.push(face.family.clone());
                    added += 1;
                    break;
                }
                stkcraft_trace::function(
                    "ui::fonts::craft_catalog",
                    || serde_json::json!({"store_path_redacted":true}),
                    || (),
                    |_| serde_json::json!({"catalog_faces":count,"loaded":loaded,"bytes":total}),
                );
            }
        }

        ctx.set_fonts(fonts);
        let _ = STATUS.set(status);
        added > 0
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"added_font":value})
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
struct ExternalFont {
    family: String,
    style: String,
    bytes: Vec<u8>,
}

#[cfg(not(target_arch = "wasm32"))]
fn external_fonts(root: &Path) -> Result<Vec<ExternalFont>, String> {
    let __trace = stkcraft_trace::begin("ui::fonts::external_fonts", || serde_json::json!({"root_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        use std::io::Read as _;
        const MAX_MANIFEST: u64 = 1024 * 1024;
        const MAX_TOTAL: usize = 128 * 1024 * 1024;
        const MAX_FONTS: usize = 64;
        let root = root.canonicalize().map_err(|e| format!("font directory: {e}"))?;
        let mut faces = Vec::new();
        let mut total = 0usize;
        for (manifest_name, latin_only) in [("fonts/manifest.txt", false), ("fonts/latin-manifest.txt", true)] {
            let manifest = root.join(manifest_name);
            if latin_only && !manifest.exists() {
                continue;
            }
            let manifest = manifest.canonicalize().map_err(|e| format!("{manifest_name}: {e}"))?;
            if !manifest.starts_with(&root) {
                return Err("font manifest escapes its directory".into());
            }
            let file = std::fs::File::open(&manifest).map_err(|e| format!("font manifest: {e}"))?;
            let mut raw = Vec::new();
            file.take(MAX_MANIFEST + 1).read_to_end(&mut raw).map_err(|e| format!("font manifest: {e}"))?;
            if raw.len() as u64 > MAX_MANIFEST {
                return Err("font manifest is too large".into());
            }
            let text = std::str::from_utf8(&raw).map_err(|_| "font manifest is not UTF-8")?;
            for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
                let fields: Vec<_> = line.split('|').map(str::trim).collect();
                if fields.len() < 4 {
                    return Err("malformed font manifest".into());
                }
                if latin_only && !(fields[0] == "Inter" && matches!(fields[1], "Regular" | "Bold")) {
                    continue;
                }
                if faces.len() >= MAX_FONTS {
                    return Err("too many external fonts".into());
                }
                let relative = Path::new(fields[2]);
                if relative.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                    return Err("invalid external font path".into());
                }
                let path = root.join(relative).canonicalize().map_err(|e| format!("font file: {e}"))?;
                if !path.starts_with(&root) {
                    return Err("external font escapes its directory".into());
                }
                let file = std::fs::File::open(path).map_err(|e| format!("font file: {e}"))?;
                let mut bytes = Vec::new();
                file.take(MAX_FONT_BYTES + 1).read_to_end(&mut bytes).map_err(|e| format!("font file: {e}"))?;
                if bytes.len() as u64 > MAX_FONT_BYTES || ttf_parser::Face::parse(&bytes, 0).is_err() {
                    return Err("invalid or oversized font file".into());
                }
                total = total.checked_add(bytes.len()).ok_or("font size overflow")?;
                if total > MAX_TOTAL {
                    return Err("external fonts exceed memory limit".into());
                }
                faces.push(ExternalFont { family: fields[0].into(), style: fields[1].into(), bytes });
            }
        }
        Ok(faces)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","fonts":v.len(),"bytes":v.iter().map(|f|f.bytes.len()).sum::<usize>()}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn with_local_font(name: &str, mut fallback: Vec<PathBuf>) -> Vec<PathBuf> {
    let trace = stkcraft_trace::begin("ui::fonts::with_local_font", || serde_json::json!({"font":name,"fallback_count":fallback.len()}));
    let mut roots = Vec::new();
    if let Some(root) = std::env::var_os("STKCRAFT_ASSETS_DIR") {
        roots.push(PathBuf::from(root));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        roots.push(parent.join("assets"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("assets"));
    }
    let catalog_folder = match name {
        "Inter-Regular.ttf" => Some("inter"),
        "NanumGothic-Regular.ttf" => Some("nanum-gothic"),
        "NotoSansCJKsc-Regular.otf" => Some("noto-sans-cjk-sc"),
        "ShipporiMincho-Regular.ttf" => Some("shippori-mincho"),
        _ => None,
    };
    let mut candidates = Vec::new();
    for root in roots {
        if let Some(folder) = catalog_folder {
            candidates.push(root.join("user").join("fonts").join("library").join(folder).join(name));
        }
        candidates.push(root.join("user").join("fonts").join(name));
    }
    candidates.append(&mut fallback);
    stkcraft_trace::finish(trace, || serde_json::json!({"candidates":candidates.len(),"paths_redacted":true}));
    candidates
}

fn system_ui_candidates() -> Vec<PathBuf> {
    let __trace = stkcraft_trace::begin("ui::fonts::system_ui_candidates", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<PathBuf> = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"count":value.len(),"paths_redacted":true})
    });
    __result
}

fn system_cjk_candidates() -> Vec<PathBuf> {
    let __trace = stkcraft_trace::begin("ui::fonts::system_cjk_candidates", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<PathBuf> = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"count":value.len(),"paths_redacted":true})
    });
    __result
}

fn system_japanese_candidates() -> Vec<PathBuf> {
    let __trace = stkcraft_trace::begin("ui::fonts::system_japanese_candidates", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<PathBuf> = (|| {
        if cfg!(windows) {
            let fonts = windows_fonts_dir();
            return ["YuGothR.ttc", "meiryo.ttc", "msgothic.ttc"].iter().map(|name| fonts.join(name)).collect();
        }
        if cfg!(target_os = "macos") {
            return ["/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"]
                .iter()
                .map(PathBuf::from)
                .collect();
        }
        ["/usr/share/fonts/opentype/noto/NotoSansCJKjp-Regular.otf", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"]
            .iter()
            .map(PathBuf::from)
            .collect()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"count":value.len(),"paths_redacted":true})
    });
    __result
}

fn system_korean_candidates() -> Vec<PathBuf> {
    let __trace = stkcraft_trace::begin("ui::fonts::system_korean_candidates", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<PathBuf> = (|| {
        if cfg!(windows) {
            let fonts = windows_fonts_dir();
            return ["malgun.ttf", "gulim.ttc", "batang.ttc"].iter().map(|name| fonts.join(name)).collect();
        }
        if cfg!(target_os = "macos") {
            return ["/System/Library/Fonts/AppleSDGothicNeo.ttc", "/System/Library/Fonts/Supplemental/AppleGothic.ttf"]
                .iter()
                .map(PathBuf::from)
                .collect();
        }
        [
            "/usr/share/fonts/opentype/noto/NotoSansCJKkr-Regular.otf",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
        ]
        .iter()
        .map(PathBuf::from)
        .collect()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"count":value.len(),"paths_redacted":true})
    });
    __result
}

fn windows_fonts_dir() -> PathBuf {
    let __trace = stkcraft_trace::begin("ui::fonts::windows_fonts_dir", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".to_string());
        Path::new(&windir).join("Fonts")
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"path_redacted":true})
    });
    __result
}

fn first_system_font(candidates: &[PathBuf], required: &[char]) -> Option<(PathBuf, Vec<u8>)> {
    let __trace = stkcraft_trace::begin(
        "ui::fonts::first_system_font",
        || serde_json::json!({"candidates":candidates.len(),"required_glyphs":required.len(),"paths_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        use std::io::Read as _;
        for path in candidates {
            if let Ok(metadata) = std::fs::metadata(path) {
                if metadata.len() == 0 || metadata.len() > MAX_FONT_BYTES {
                    continue;
                }
            } else {
                continue;
            }
            let Ok(file) = std::fs::File::open(path) else { continue };
            let mut bytes = Vec::new();
            if file.take(MAX_FONT_BYTES + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > MAX_FONT_BYTES {
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let Ok(face) = ttf_parser::Face::parse(&bytes, 0) else { continue };
                if required.iter().any(|character| face.glyph_index(*character).is_none()) {
                    continue;
                }
            }
            #[cfg(target_arch = "wasm32")]
            let _ = required;
            if !bytes.is_empty() {
                return Some((path.clone(), bytes));
            }
        }
        None
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some((_, bytes)) => serde_json::json!({"found":true,"bytes":bytes.len(),"path_redacted":true}),
            None => serde_json::json!({"found":false}),
        }
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn installed_system_fonts_render_korean_japanese_and_chinese() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::fonts::installed_system_fonts_render_korean_japanese_and_chinese", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            if !windows_fonts_dir().join("malgun.ttf").exists() || !windows_fonts_dir().join("YuGothR.ttc").exists() {
                return;
            }
            let ctx = egui::Context::default();
            install(&ctx);
            let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
                ctx.fonts_mut(|fonts| {
                    let font = egui::FontId::proportional(14.0);
                    for text in ["한국어", "日本語", "简体中文"] {
                        assert!(fonts.has_glyphs(&font, text), "missing glyphs for {text}");
                    }
                });
            });
            output.textures_delta.clear();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(windows)]
    #[test]
    fn chinese_system_fallback_survives_legacy_font_override() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::fonts::chinese_system_fallback_survives_legacy_font_override", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            const CHILD: &str = "STKCRAFT_FONT_FALLBACK_TEST_CHILD";
            if std::env::var_os(CHILD).is_some() {
                let ctx = egui::Context::default();
                install(&ctx);
                let status = status().expect("font status");
                assert!(status.cjk.is_some(), "the system CJK face must remain available");
                return;
            }
            if first_system_font(&system_cjk_candidates(), &['中', '文']).is_none() {
                return;
            }
            let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
                .args(["--exact", "fonts::tests::chinese_system_fallback_survives_legacy_font_override", "--nocapture"])
                .env(CHILD, "1")
                .env("STKCRAFT_FONT_FORCE_CRAFT", "1")
                .output()
                .expect("run isolated font test");
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(windows)]
    #[test]
    fn cjk_selection_skips_a_latin_only_font() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::fonts::cjk_selection_skips_a_latin_only_font", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let latin = windows_fonts_dir().join("segoeui.ttf");
            let cjk = windows_fonts_dir().join("msyh.ttc");
            if !latin.exists() || !cjk.exists() {
                return;
            }
            let (chosen, bytes) = first_system_font(&[latin, cjk.clone()], &['中', '文']).expect("Chinese system font");
            assert_eq!(chosen, cjk);
            let face = ttf_parser::Face::parse(&bytes, 0).expect("font face");
            assert!(face.glyph_index('中').is_some());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn install_is_idempotent_and_never_panics() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::fonts::install_is_idempotent_and_never_panics", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let ctx = egui::Context::default();
            let _ = install(&ctx);
            let _ = install(&ctx);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn external_font_manifest_rejects_escaping_paths_and_bad_fonts() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::fonts::external_font_manifest_rejects_escaping_paths_and_bad_fonts", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = std::env::temp_dir().join(format!("stkcraft-font-test-{}", std::process::id()));
            std::fs::create_dir_all(dir.join("fonts")).expect("create test folder");
            std::fs::write(dir.join("fonts/manifest.txt"), "Example|Regular|../outside.ttf|Latn\n").expect("write manifest");
            assert!(external_fonts(&dir).is_err());
            std::fs::write(dir.join("fonts/manifest.txt"), "Example|Regular|fonts/invalid.ttf|Latn\n").expect("write manifest");
            std::fs::write(dir.join("fonts/invalid.ttf"), b"not a font").expect("write invalid font");
            assert!(external_fonts(&dir).is_err());
            if let Some((_, bytes)) = first_system_font(&system_ui_candidates(), &[]) {
                std::fs::write(dir.join("fonts/valid.ttf"), bytes).expect("write font fixture");
                std::fs::write(dir.join("fonts/manifest.txt"), "Example|Regular|fonts/valid.ttf|Latn\n").expect("write manifest");
                let faces = external_fonts(&dir).expect("load valid external font");
                assert_eq!(faces.len(), 1);
                assert_eq!(faces[0].family, "Example");
            }
            std::fs::remove_dir_all(&dir).expect("remove test folder");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
