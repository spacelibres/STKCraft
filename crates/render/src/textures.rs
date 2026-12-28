//! External, bounded celestial texture resources. Image bytes are never embedded.

use std::io::Cursor;
use thiserror::Error;

pub const MAX_RESOURCE_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const NAMES: &[&str] = &[
    "earth.jpg",
    "jupiter.jpg",
    "mars.jpg",
    "mercury.jpg",
    "milkyway.jpg",
    "moon.jpg",
    "neptune.jpg",
    "saturn.jpg",
    "saturn-ring.png",
    "sun.jpg",
    "uranus.jpg",
    "venus.jpg",
];

#[derive(Debug, Error)]
pub enum TextureError {
    #[error("unknown resource: {0}")]
    InvalidName(String),
    #[error("resource unavailable: {0}")]
    Unavailable(String),
    #[cfg(target_arch = "wasm32")]
    #[error("resource is loading: {0}")]
    Pending(String),
    #[error("resource exceeds its size limit: {0}")]
    TooLarge(String),
    #[error("texture resource is invalid: {0}")]
    InvalidImage(String),
    #[error("text resource is invalid: {0}")]
    InvalidText(String),
}

impl TextureError {
    /// Fixed class for diagnostics, without the resource text.
    pub const fn class(&self) -> &'static str {
        match self {
            Self::InvalidName(_) => "invalid_name",
            Self::Unavailable(_) => "unavailable",
            #[cfg(target_arch = "wasm32")]
            Self::Pending(_) => "pending",
            Self::TooLarge(_) => "too_large",
            Self::InvalidImage(_) => "invalid_image",
            Self::InvalidText(_) => "invalid_text",
        }
    }
}

const MAX_CATALOG_BYTES: u64 = 1024 * 1024;

fn validate_language_code(code: &str) -> Result<(), TextureError> {
    if ["en", "zh", "de", "es", "fr", "ja", "ko", "ru"].contains(&code) { Ok(()) } else { Err(TextureError::InvalidName(code.into())) }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_text_file(path: &std::path::Path) -> Result<String, TextureError> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|error| TextureError::Unavailable(format!("{}: {error}", path.display())))?;
    let metadata = file.metadata().map_err(|error| TextureError::Unavailable(error.to_string()))?;
    if !metadata.is_file() {
        return Err(TextureError::Unavailable(format!("{} is not a regular file", path.display())));
    }
    if metadata.len() > MAX_CATALOG_BYTES {
        return Err(TextureError::TooLarge(path.display().to_string()));
    }
    let mut bytes = Vec::new();
    file.take(MAX_CATALOG_BYTES + 1).read_to_end(&mut bytes).map_err(|error| TextureError::Unavailable(error.to_string()))?;
    if bytes.len() as u64 > MAX_CATALOG_BYTES {
        return Err(TextureError::TooLarge(path.display().to_string()));
    }
    String::from_utf8(bytes).map_err(|error| TextureError::InvalidText(error.to_string()))
}

/// Read a language catalogue from the external asset library, never from the binary.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_language_catalog(code: &str) -> Result<String, TextureError> {
    validate_language_code(code)?;
    load_native_text(&format!("i18n/{code}.tsv"))
}

/// Read the external, hash-pinned NAIF kernel catalog.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_kernel_catalog() -> Result<String, TextureError> {
    // Keep the original public API for downstream render clients.
    let result = stkcraft_ephem::kernel_catalog::read_native().map_err(|e| TextureError::Unavailable(e.to_string()));
    stkcraft_trace::function_result("render::textures::load_kernel_catalog", || {
        stkcraft_trace::json!({
            "input":{"source":"external_naif_catalog"},"output":{"bytes":result.as_ref().ok().map(String::len)},
            "error":result.as_ref().err().map(TextureError::class)
        })
    });
    result
}

#[cfg(not(target_arch = "wasm32"))]
fn load_native_text(relative: &str) -> Result<String, TextureError> {
    if let Some(root) = std::env::var_os("STKCRAFT_ASSETS_DIR") {
        return read_text_file(&std::path::PathBuf::from(root).join(relative));
    }
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.join("assets"));
            roots.push(dir.join("../Resources/assets"));
        }
        for ancestor in exe.ancestors().skip(1).take(8) {
            if ancestor.join("Cargo.toml").is_file() {
                roots.push(ancestor.join("assets"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("assets"));
    }
    for root in roots {
        if root.join(relative).is_file() {
            return read_text_file(&root.join(relative));
        }
    }
    Err(TextureError::Unavailable(format!("{relative}: configure STKCRAFT_ASSETS_DIR or install assets beside the application")))
}

#[cfg(target_arch = "wasm32")]
pub fn load_language_catalog(code: &str) -> Result<String, TextureError> {
    validate_language_code(code)?;
    web::load_text(&format!("i18n/{code}.tsv"), format!("assets/i18n/{code}.tsv"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_universe_shader() -> Result<String, TextureError> {
    load_native_text("shaders/universe.wgsl")
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_universe_shader() -> Result<String, TextureError> {
    web::load_text("shaders/universe.wgsl", "assets/shaders/universe.wgsl".into())
}

/// External SVG text only. The UI validates the drawing vocabulary or
/// checks the digest of an authorized VI master before parsing geometry.
pub fn load_interface_svg(name: &str) -> Result<String, TextureError> {
    let allowed = matches!(name, "brand/icon-white.svg" | "brand/icon-navy.svg")
        || name
            .strip_prefix("icons/")
            .and_then(|s| s.strip_suffix(".svg"))
            .is_some_and(|s| (1..=48).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
    let result = (|| {
        if !allowed {
            return Err(TextureError::InvalidName("SVG".into()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let svg = load_native_text(name)?;
        #[cfg(target_arch = "wasm32")]
        let svg = web::load_text(name, format!("assets/{name}"))?;
        if svg.len() > 16 * 1024 {
            return Err(TextureError::TooLarge(name.to_owned()));
        }
        Ok(svg)
    })();
    stkcraft_trace::function_result("render::textures::load_interface_svg", || {
        stkcraft_trace::json!({
            "input":{"permitted":allowed,"asset":allowed.then_some(name)},"output":{"bytes":result.as_ref().ok().map(String::len)},
            "error":result.as_ref().err().map(TextureError::class)
        })
    });
    result
}

fn validate_name(name: &str) -> Result<(), TextureError> {
    if NAMES.contains(&name) { Ok(()) } else { Err(TextureError::InvalidName(name.to_string())) }
}

fn decode_image(name: &str, bytes: &[u8]) -> Result<image::RgbaImage, TextureError> {
    if bytes.len() as u64 > MAX_RESOURCE_BYTES {
        return Err(TextureError::TooLarge(name.to_string()));
    }
    let mut reader =
        image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|error| TextureError::InvalidImage(format!("{name}: {error}")))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map(|image| image.to_rgba8()).map_err(|error| TextureError::InvalidImage(format!("{name}: {error}")))
}

fn validate_interface_name(name: &str) -> Result<(), TextureError> {
    let valid_icon = name
        .strip_prefix("icons/")
        .and_then(|s| s.strip_suffix(".png"))
        .is_some_and(|stem| !stem.is_empty() && stem.len() <= 64 && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
    if name == "brand/albatross.png" || valid_icon { Ok(()) } else { Err(TextureError::InvalidName(name.to_string())) }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_interface_image(name: &str) -> Result<image::RgbaImage, TextureError> {
    use std::io::Read;
    validate_interface_name(name)?;
    let mut roots = Vec::new();
    if let Some(dir) = std::env::var_os("STKCRAFT_ASSETS_DIR") {
        roots.push(std::path::PathBuf::from(dir));
    } else {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                roots.push(dir.join("assets"));
                roots.push(dir.join("../Resources/assets"));
            }
            for ancestor in exe.ancestors().skip(1).take(8) {
                if ancestor.join("Cargo.toml").is_file() {
                    roots.push(ancestor.join("assets"));
                }
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            roots.push(cwd.join("assets"));
        }
    }
    for root in roots {
        let path = root.join(name);
        if !path.is_file() {
            continue;
        }
        let file = std::fs::File::open(&path).map_err(|e| TextureError::Unavailable(format!("{}: {e}", path.display())))?;
        if file.metadata().map_err(|e| TextureError::Unavailable(e.to_string()))?.len() > MAX_RESOURCE_BYTES {
            return Err(TextureError::TooLarge(name.to_string()));
        }
        let mut bytes = Vec::new();
        file.take(MAX_RESOURCE_BYTES + 1).read_to_end(&mut bytes).map_err(|e| TextureError::Unavailable(e.to_string()))?;
        return decode_image(name, &bytes);
    }
    Err(TextureError::Unavailable(format!("{name}: configure STKCRAFT_ASSETS_DIR or install assets beside the application")))
}

#[cfg(target_arch = "wasm32")]
pub fn load_interface_image(name: &str) -> Result<image::RgbaImage, TextureError> {
    validate_interface_name(name)?;
    web::load(name, format!("assets/{name}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn load_from_directory(root: &std::path::Path, name: &str) -> Result<image::RgbaImage, TextureError> {
    use std::io::Read;
    validate_name(name)?;
    let path = root.join(name);
    let file = std::fs::File::open(&path).map_err(|error| TextureError::Unavailable(format!("{}: {error}", path.display())))?;
    let metadata = file.metadata().map_err(|error| TextureError::Unavailable(format!("{}: {error}", path.display())))?;
    if !metadata.is_file() {
        return Err(TextureError::Unavailable(format!("{} is not a file", path.display())));
    }
    if metadata.len() > MAX_RESOURCE_BYTES {
        return Err(TextureError::TooLarge(name.to_string()));
    }
    let mut bytes = Vec::new();
    file.take(MAX_RESOURCE_BYTES + 1).read_to_end(&mut bytes).map_err(|error| TextureError::Unavailable(format!("{}: {error}", path.display())))?;
    decode_image(name, &bytes)
}

/// How many parent directories of the executable are searched for the checkout (a directory with
/// `Cargo.toml`). The checkout is 2 levels up from target/{profile}, 4 from target/{profile}/deps,
/// 7 from cargo's target/{profile}/build/{package}/{hash}/out test layout (Rust 1.100 CI) and 8 when
/// a per-agent CARGO_TARGET_DIR adds a level; 10 leaves headroom while keeping the walk bounded.
#[cfg(not(target_arch = "wasm32"))]
const CHECKOUT_SEARCH_DEPTH: usize = 10;

/// Texture directories to try, in order, each with its source class: beside the executable
/// (`exe_dir`), in a macOS bundle (`bundle`), in a development checkout found structurally above
/// the executable (`checkout`), then under the working directory (`cwd`). No build-machine path is
/// embedded. DEBUG contract `render::texture_candidates`: whether an executable and working
/// directory were given and the depth limit in; the candidate count and the level of the nearest
/// checkout (null when none) out. Paths are never recorded.
#[cfg(not(target_arch = "wasm32"))]
fn texture_candidates(exe: Option<&std::path::Path>, cwd: Option<&std::path::Path>) -> Vec<(&'static str, std::path::PathBuf)> {
    let mut candidates = Vec::new();
    let mut checkout_level: Option<usize> = None;
    if let Some(exe) = exe {
        if let Some(dir) = exe.parent() {
            candidates.push(("exe_dir", dir.join("assets/textures")));
            candidates.push(("bundle", dir.join("../Resources/assets/textures")));
        }
        for (index, ancestor) in exe.ancestors().skip(1).take(CHECKOUT_SEARCH_DEPTH).enumerate() {
            if ancestor.join("Cargo.toml").is_file() {
                candidates.push(("checkout", ancestor.join("crates/render/assets/textures")));
                checkout_level.get_or_insert(index + 1);
            }
        }
    }
    if let Some(cwd) = cwd {
        candidates.push(("cwd", cwd.join("assets/textures")));
        candidates.push(("cwd", cwd.join("crates/render/assets/textures")));
    }
    stkcraft_trace::function_result("render::texture_candidates", || {
        stkcraft_trace::json!({"input": {"has_exe": exe.is_some(), "has_cwd": cwd.is_some(), "depth_limit": CHECKOUT_SEARCH_DEPTH},
            "output": {"candidates": candidates.len(), "checkout_level": checkout_level}})
    });
    candidates
}

/// Load a declared celestial texture: from `STKCRAFT_ASSETS_DIR/textures` when set, otherwise from
/// the first `texture_candidates` directory that holds it. DEBUG contract `render::load_texture`:
/// the texture name (from the fixed list, else `unknown`) and whether the override is set in; the
/// source class and image size (px), or the error class, out. Paths are never recorded.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_texture(name: &str) -> Result<image::RgbaImage, TextureError> {
    let env_dir = std::env::var_os("STKCRAFT_ASSETS_DIR");
    let result: Result<(&'static str, image::RgbaImage), TextureError> = 'load: {
        if let Err(error) = validate_name(name) {
            break 'load Err(error);
        }
        if let Some(dir) = &env_dir {
            break 'load load_from_directory(&std::path::PathBuf::from(dir).join("textures"), name).map(|image| ("env", image));
        }
        let exe = std::env::current_exe().ok();
        let cwd = std::env::current_dir().ok();
        for (source, root) in texture_candidates(exe.as_deref(), cwd.as_deref()) {
            if root.join(name).is_file() {
                break 'load load_from_directory(&root, name).map(|image| (source, image));
            }
        }
        Err(TextureError::Unavailable(format!("{name}: configure STKCRAFT_ASSETS_DIR or install assets/textures beside the application")))
    };
    stkcraft_trace::function_result("render::load_texture", || {
        let (source, size) = match &result {
            Ok((source, image)) => (Some(*source), Some([image.width(), image.height()])),
            Err(_) => (None, None),
        };
        stkcraft_trace::json!({"input": {"name": if NAMES.contains(&name) { name } else { "unknown" }, "env_override": env_dir.is_some()},
            "output": {"source": source, "size_px": size}, "error_class": result.as_ref().err().map(TextureError::class)})
    });
    result.map(|(_, image)| image)
}

#[cfg(target_arch = "wasm32")]
pub fn load_texture(name: &str) -> Result<image::RgbaImage, TextureError> {
    validate_name(name)?;
    web::load(name, format!("assets/textures/{name}"))
}

#[cfg(target_arch = "wasm32")]
pub fn load_web_galaxy() -> Result<image::RgbaImage, TextureError> {
    web::load("milky_way.png", "assets/user/milky_way.png".to_string())
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::{JsFuture, spawn_local};

    const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;
    const MAX_CHUNKS: usize = 16_384;
    const MAX_PENDING: usize = 4;
    enum State {
        Loading,
        Ready(Vec<u8>),
        Failed(String),
    }
    thread_local! { static CACHE: RefCell<HashMap<String, State>> = RefCell::new(HashMap::new()); }

    pub fn load(name: &str, url: String) -> Result<image::RgbaImage, TextureError> {
        load_with(name, url, |bytes| decode_image(name, bytes))
    }

    pub fn load_text(name: &str, url: String) -> Result<String, TextureError> {
        load_with(name, url, |bytes| {
            if bytes.len() as u64 > MAX_CATALOG_BYTES {
                return Err(TextureError::TooLarge(name.into()));
            }
            std::str::from_utf8(bytes).map(str::to_owned).map_err(|error| TextureError::InvalidText(error.to_string()))
        })
    }

    fn load_with<T>(name: &str, url: String, decode: impl Fn(&[u8]) -> Result<T, TextureError>) -> Result<T, TextureError> {
        let cached = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            match cache.get(name) {
                Some(State::Loading) => Some(Err(TextureError::Pending(name.to_string()))),
                Some(State::Ready(bytes)) => Some(decode(bytes)),
                Some(State::Failed(error)) => Some(Err(TextureError::Unavailable(format!("{name}: {error}")))),
                None => {
                    if cache.values().filter(|state| matches!(state, State::Loading)).count() >= MAX_PENDING {
                        return Some(Err(TextureError::Pending(name.to_string())));
                    }
                    cache.insert(name.to_string(), State::Loading);
                    None
                }
            }
        });
        if let Some(result) = cached {
            return result;
        }
        let key = name.to_string();
        spawn_local(async move {
            let result = fetch(&url).await;
            CACHE.with(|cache| {
                let mut cache = cache.borrow_mut();
                let used: usize = cache
                    .values()
                    .filter_map(|state| match state {
                        State::Ready(bytes) => Some(bytes.len()),
                        _ => None,
                    })
                    .sum();
                let state = match result {
                    Ok(bytes) if used.saturating_add(bytes.len()) <= MAX_CACHE_BYTES => State::Ready(bytes),
                    Ok(_) => State::Failed("resource cache limit exceeded".into()),
                    Err(error) => State::Failed(error),
                };
                cache.insert(key, state);
            });
        });
        Err(TextureError::Pending(name.to_string()))
    }

    async fn fetch(url: &str) -> Result<Vec<u8>, String> {
        let window = web_sys::window().ok_or_else(|| "browser window unavailable".to_string())?;
        let init = web_sys::RequestInit::new();
        init.set_mode(web_sys::RequestMode::SameOrigin);
        init.set_redirect(web_sys::RequestRedirect::Error);
        let response = JsFuture::from(window.fetch_with_str_and_init(url, &init))
            .await
            .map_err(|_| "resource request failed".to_string())?
            .dyn_into::<web_sys::Response>()
            .map_err(|_| "invalid resource response".to_string())?;
        if !response.ok() {
            return Err(format!("HTTP {}", response.status()));
        }
        if let Some(length) = response.headers().get("content-length").map_err(|_| "invalid content length".to_string())? {
            if length.parse::<u64>().is_ok_and(|length| length > MAX_RESOURCE_BYTES) {
                return Err("resource exceeds 16 MiB".into());
            }
        }
        let stream = response.body().ok_or_else(|| "resource response has no stream".to_string())?;
        let reader = stream.get_reader().dyn_into::<web_sys::ReadableStreamDefaultReader>().map_err(|_| "invalid resource stream".to_string())?;
        let mut bytes = Vec::new();
        for _ in 0..MAX_CHUNKS {
            let item = JsFuture::from(reader.read()).await.map_err(|_| "resource stream failed".to_string())?;
            let done = js_sys::Reflect::get(&item, &JsValue::from_str("done"))
                .ok()
                .and_then(|value| value.as_bool())
                .ok_or_else(|| "invalid stream result".to_string())?;
            if done {
                return Ok(bytes);
            }
            let value = js_sys::Reflect::get(&item, &JsValue::from_str("value")).map_err(|_| "invalid stream chunk".to_string())?;
            if !value.is_instance_of::<js_sys::Uint8Array>() {
                return Err("invalid stream chunk".into());
            }
            let chunk = js_sys::Uint8Array::new(&value);
            let start = bytes.len();
            let end = start.checked_add(chunk.length() as usize).ok_or_else(|| "resource size overflow".to_string())?;
            if end > MAX_RESOURCE_BYTES as usize {
                return Err("resource exceeds 16 MiB".into());
            }
            bytes.resize(end, 0);
            chunk.copy_to(&mut bytes[start..end]);
        }
        Err("resource stream has too many chunks".into())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn compatibility_catalog_follows_ephemeris_assets() {
        const MISSING: &str = "stkcraft-test-no-naif-manifest";
        if std::env::var("STKCRAFT_ASSETS_DIR").as_deref() == Ok(MISSING) {
            assert!(matches!(load_kernel_catalog(), Err(TextureError::Unavailable(_))));
            return;
        }
        let input = load_kernel_catalog().unwrap();
        assert_eq!(input, stkcraft_ephem::kernel_catalog::read_native().unwrap());
        assert!(stkcraft_ephem::kernel_catalog::Catalog::parse(&input).is_ok());
        // A subprocess isolates the override from parallel tests.
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("compatibility_catalog_follows_ephemeris_assets")
            .env("STKCRAFT_ASSETS_DIR", MISSING)
            .output()
            .unwrap();
        assert!(child.status.success());
    }

    #[test]
    fn external_language_catalog_is_bounded_and_rejects_invalid_names() {
        let root = std::env::temp_dir().join(format!("stkcraft-i18n-resource-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("zh.tsv");
        std::fs::write(&file, "\tPlay\t播放\n").unwrap();
        assert!(read_text_file(&file).unwrap().contains("播放"));
        assert!(validate_language_code("../zh").is_err());
        assert!(read_text_file(&root.join("fr.tsv")).is_err());
        std::fs::write(&file, [0xff]).unwrap();
        assert!(matches!(read_text_file(&file), Err(TextureError::InvalidText(_))));
        std::fs::File::create(&file).unwrap().set_len(MAX_CATALOG_BYTES + 1).unwrap();
        assert!(matches!(read_text_file(&file), Err(TextureError::TooLarge(_))));
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn interface_images_reject_paths_and_load_actual_external_brand() {
        assert!(load_interface_image("../brand/albatross.png").is_err());
        assert!(load_interface_image("icons/../../secret.png").is_err());
        let logo = load_interface_image("brand/albatross.png").unwrap();
        assert!(logo.width() > 0 && logo.height() > 0);
    }

    #[test]
    fn external_texture_loader_checks_names_size_and_image_data() {
        let root = std::env::temp_dir().join(format!("stkcraft-textures-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let earth = root.join("earth.jpg");
        let bytes = std::fs::read("crates/render/assets/textures/earth.jpg").or_else(|_| std::fs::read("assets/textures/earth.jpg")).unwrap();
        std::fs::write(&earth, &bytes).unwrap();
        let image = load_from_directory(&root, "earth.jpg").unwrap();
        assert!(image.width() > 0 && image.height() > 0);
        assert!(load_from_directory(&root, "../earth.jpg").is_err());
        assert!(load_from_directory(&root, "other.jpg").is_err());
        assert!(load_from_directory(&root, "mars.jpg").is_err());
        std::fs::write(&earth, b"not an image").unwrap();
        assert!(load_from_directory(&root, "earth.jpg").is_err());
        let mut oversized_image = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(4097, 1)).write_to(&mut oversized_image, image::ImageFormat::Png).unwrap();
        std::fs::write(&earth, oversized_image.into_inner()).unwrap();
        assert!(load_from_directory(&root, "earth.jpg").is_err());
        let file = std::fs::File::create(&earth).unwrap();
        file.set_len(MAX_RESOURCE_BYTES + 1).unwrap();
        assert!(load_from_directory(&root, "earth.jpg").is_err());
        std::fs::remove_file(earth).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn every_declared_external_texture_is_present_and_decodable() {
        let root = if std::path::Path::new("assets/textures").is_dir() {
            std::path::PathBuf::from("assets/textures")
        } else {
            std::path::PathBuf::from("crates/render/assets/textures")
        };
        for name in NAMES {
            let image = load_from_directory(&root, name).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(image.width() > 0 && image.height() > 0, "{name}");
        }
    }

    /// A checkout root with `Cargo.toml` and the render texture folder, in a fresh temp folder.
    fn fake_checkout(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("stkcraft-texture-candidates-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("crates/render/assets/textures")).unwrap();
        std::fs::write(root.join("Cargo.toml"), b"[workspace]\n").unwrap();
        root
    }

    fn checkout_candidate(candidates: &[(&'static str, std::path::PathBuf)]) -> Option<std::path::PathBuf> {
        candidates.iter().find(|(source, _)| *source == "checkout").map(|(_, path)| path.clone())
    }

    /// Test binaries sit 4 levels below the checkout in target/debug/deps, 7 in cargo's
    /// target/debug/build/<package>/<hash>/out layout (Rust 1.100 CI) and 8 with an extra
    /// target-dir level; all find the checkout textures, and the walk stays bounded.
    #[test]
    fn texture_candidates_find_the_checkout_from_every_cargo_build_layout() {
        let root = fake_checkout("layouts");
        let textures = root.join("crates/render/assets/textures");
        for exe in ["target/debug/deps/bin.exe", "target/debug/build/pkg/hash/out/bin.exe", "target/agent/debug/build/pkg/hash/out/bin.exe"] {
            let candidates = texture_candidates(Some(&root.join(exe)), None);
            assert_eq!(checkout_candidate(&candidates), Some(textures.clone()), "{exe}");
        }
        let too_deep = root.join("a/b/c/d/e/f/g/h/i/j/bin.exe");
        assert_eq!(checkout_candidate(&texture_candidates(Some(&too_deep), None)), None, "the search is bounded");
        let from_cwd = texture_candidates(None, Some(&root));
        assert_eq!(from_cwd.iter().map(|(source, _)| *source).collect::<Vec<_>>(), ["cwd", "cwd"]);
        assert!(from_cwd.iter().any(|(_, path)| *path == textures));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn texture_lookups_trace_source_level_and_class_but_never_paths() {
        let root = fake_checkout("trace");
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let candidates = texture_candidates(Some(&root.join("target/debug/build/pkg/hash/out/bin.exe")), None);
        let earth = load_texture("earth.jpg");
        let refused = load_texture("../secret.jpg");
        drop(guard);
        assert!(earth.is_ok(), "{:?}", earth.err());
        assert!(matches!(refused, Err(TextureError::InvalidName(_))));
        let records = sink.0.lock().unwrap().clone();
        let of = |function: &str| records.iter().filter(|record| record["function"] == function).cloned().collect::<Vec<_>>();
        let searches = of("render::texture_candidates");
        assert_eq!(searches[0]["output"]["checkout_level"], 7);
        assert_eq!(searches[0]["output"]["candidates"], candidates.len());
        assert_eq!(searches[0]["input"]["depth_limit"], 10);
        let loads = of("render::load_texture");
        assert_eq!(loads.len(), 2, "{loads:?}");
        assert_eq!(loads[0]["input"]["name"], "earth.jpg");
        assert!(loads[0]["output"]["source"].is_string() && loads[0]["output"]["size_px"].is_array(), "{loads:?}");
        assert!(loads[0]["error_class"].is_null());
        assert_eq!((loads[1]["input"]["name"].as_str(), loads[1]["error_class"].as_str()), (Some("unknown"), Some("invalid_name")));
        assert!(records.iter().all(|record| !record.to_string().contains("stkcraft-texture-candidates") && !record.to_string().contains("secret")));
        std::fs::remove_dir_all(root).unwrap();
    }
}
