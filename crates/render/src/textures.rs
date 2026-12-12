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

const MAX_CATALOG_BYTES: u64 = 1024 * 1024;

fn validate_language_code(code: &str) -> Result<(), TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::validate_language_code", || stkcraft_trace::json!({"code_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if ["en", "zh", "de", "es", "fr", "ja", "ko", "ru"].contains(&code) { Ok(()) } else { Err(TextureError::InvalidName(code.into())) }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
fn read_text_file(path: &std::path::Path) -> Result<String, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::read_text_file", || stkcraft_trace::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Read a language catalogue from the external asset library, never from the binary.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_language_catalog(code: &str) -> Result<String, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_language_catalog", || stkcraft_trace::json!({"code_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        validate_language_code(code)?;
        load_native_text(&format!("i18n/{code}.tsv"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Read the external, hash-pinned NAIF kernel catalog.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_kernel_catalog() -> Result<String, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_kernel_catalog", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| load_native_text("naif/kernels.tsv"))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
fn load_native_text(relative: &str) -> Result<String, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_native_text", || stkcraft_trace::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(target_arch = "wasm32")]
pub fn load_language_catalog(code: &str) -> Result<String, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_language_catalog", || stkcraft_trace::json!({"code_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        validate_language_code(code)?;
        web::load_text(&format!("i18n/{code}.tsv"), format!("assets/i18n/{code}.tsv"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_universe_shader() -> Result<String, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_universe_shader", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| load_native_text("shaders/universe.wgsl"))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_universe_shader() -> Result<String, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_universe_shader", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| web::load_text("shaders/universe.wgsl", "assets/shaders/universe.wgsl".into()))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn validate_name(name: &str) -> Result<(), TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::validate_name", || stkcraft_trace::json!({"name_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if NAMES.contains(&name) { Ok(()) } else { Err(TextureError::InvalidName(name.to_string())) }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn decode_image(name: &str, bytes: &[u8]) -> Result<image::RgbaImage, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::decode_image", || stkcraft_trace::json!({"name_redacted":true,"bytes":bytes.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if bytes.len() as u64 > MAX_RESOURCE_BYTES {
            return Err(TextureError::TooLarge(name.to_string()));
        }
        let mut reader = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|error| TextureError::InvalidImage(format!("{name}: {error}")))?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        reader.decode().map(|image| image.to_rgba8()).map_err(|error| TextureError::InvalidImage(format!("{name}: {error}")))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","width":v.width(),"height":v.height()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn validate_interface_name(name: &str) -> Result<(), TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::validate_interface_name", || stkcraft_trace::json!({"name_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let valid_icon = name.strip_prefix("icons/").and_then(|s| s.strip_suffix(".png")).is_some_and(|stem| {
            !stem.is_empty() && stem.len() <= 64 && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });
        if name == "brand/albatross.png" || valid_icon { Ok(()) } else { Err(TextureError::InvalidName(name.to_string())) }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_interface_image(name: &str) -> Result<image::RgbaImage, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_interface_image", || stkcraft_trace::json!({"name_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","width":v.width(),"height":v.height()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(target_arch = "wasm32")]
pub fn load_interface_image(name: &str) -> Result<image::RgbaImage, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_interface_image", || stkcraft_trace::json!({"name_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        validate_interface_name(name)?;
        web::load(name, format!("assets/{name}"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","width":v.width(),"height":v.height()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
fn load_from_directory(root: &std::path::Path, name: &str) -> Result<image::RgbaImage, TextureError> {
    let __trace =
        stkcraft_trace::begin("render::resources::load_from_directory", || stkcraft_trace::json!({"path_redacted":true,"name_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
        file.take(MAX_RESOURCE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| TextureError::Unavailable(format!("{}: {error}", path.display())))?;
        decode_image(name, &bytes)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","width":v.width(),"height":v.height()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_texture(name: &str) -> Result<image::RgbaImage, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_texture", || stkcraft_trace::json!({"name_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        validate_name(name)?;
        if let Some(dir) = std::env::var_os("STKCRAFT_ASSETS_DIR") {
            return load_from_directory(&std::path::PathBuf::from(dir).join("textures"), name);
        }
        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("assets/textures"));
                candidates.push(dir.join("../Resources/assets/textures"));
            }
            // Development executables live under target/{profile} or target/{profile}/deps.
            // Discover the checkout structurally rather than embedding a build-machine path.
            for ancestor in exe.ancestors().skip(1).take(6) {
                if ancestor.join("Cargo.toml").is_file() {
                    candidates.push(ancestor.join("crates/render/assets/textures"));
                }
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("assets/textures"));
            candidates.push(cwd.join("crates/render/assets/textures"));
        }
        for root in candidates {
            if root.join(name).is_file() {
                return load_from_directory(&root, name);
            }
        }
        Err(TextureError::Unavailable(format!("{name}: configure STKCRAFT_ASSETS_DIR or install assets/textures beside the application")))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","width":v.width(),"height":v.height()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(target_arch = "wasm32")]
pub fn load_texture(name: &str) -> Result<image::RgbaImage, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_texture", || stkcraft_trace::json!({"name_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        validate_name(name)?;
        web::load(name, format!("assets/textures/{name}"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","width":v.width(),"height":v.height()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(target_arch = "wasm32")]
pub fn load_web_galaxy() -> Result<image::RgbaImage, TextureError> {
    let __trace = stkcraft_trace::begin("render::resources::load_web_galaxy", || stkcraft_trace::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| web::load("milky_way.png", "assets/user/milky_way.png".to_string()))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","width":v.width(),"height":v.height()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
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
        let __trace = stkcraft_trace::begin("render::resources::load", || stkcraft_trace::json!({"name_redacted":true,"url_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| load_with(name, url, |bytes| decode_image(name, bytes)))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => stkcraft_trace::json!({"status":"ok","width":v.width(),"height":v.height()}),
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn load_text(name: &str, url: String) -> Result<String, TextureError> {
        let __trace = stkcraft_trace::begin("render::resources::load_text", || stkcraft_trace::json!({"name_redacted":true,"url_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            load_with(name, url, |bytes| {
                if bytes.len() as u64 > MAX_CATALOG_BYTES {
                    return Err(TextureError::TooLarge(name.into()));
                }
                std::str::from_utf8(bytes).map(str::to_owned).map_err(|error| TextureError::InvalidText(error.to_string()))
            })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len(),"content_redacted":true}),
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    fn load_with<T>(name: &str, url: String, decode: impl Fn(&[u8]) -> Result<T, TextureError>) -> Result<T, TextureError> {
        let __trace = stkcraft_trace::begin("render::resources::load_with", || stkcraft_trace::json!({"name_redacted":true,"url_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(_) => stkcraft_trace::json!({"status":"ok"}),
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    async fn fetch(url: &str) -> Result<Vec<u8>, String> {
        let __trace = stkcraft_trace::begin("render::resources::fetch", || stkcraft_trace::json!({"url_redacted":true}));
        let __result = async {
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
        .await;
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => stkcraft_trace::json!({"status":"ok","bytes":v.len()}),
                Err(_) => stkcraft_trace::json!({"status":"error","details_redacted":true}),
            }
        });
        __result
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn external_language_catalog_is_bounded_and_rejects_invalid_names() {
        let __trace = stkcraft_trace::begin("crates::render::src::textures::external_language_catalog_is_bounded_and_rejects_invalid_names", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn interface_images_reject_paths_and_load_actual_external_brand() {
        let __trace = stkcraft_trace::begin("crates::render::src::textures::interface_images_reject_paths_and_load_actual_external_brand", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(load_interface_image("../brand/albatross.png").is_err());
            assert!(load_interface_image("icons/../../secret.png").is_err());
            let logo = load_interface_image("brand/albatross.png").unwrap();
            assert!(logo.width() > 0 && logo.height() > 0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn external_texture_loader_checks_names_size_and_image_data() {
        let __trace = stkcraft_trace::begin("crates::render::src::textures::external_texture_loader_checks_names_size_and_image_data", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn every_declared_external_texture_is_present_and_decodable() {
        let __trace = stkcraft_trace::begin("crates::render::src::textures::every_declared_external_texture_is_present_and_decodable", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = if std::path::Path::new("assets/textures").is_dir() {
                std::path::PathBuf::from("assets/textures")
            } else {
                std::path::PathBuf::from("crates/render/assets/textures")
            };
            for name in NAMES {
                let image = load_from_directory(&root, name).unwrap_or_else(|error| panic!("{name}: {error}"));
                assert!(image.width() > 0 && image.height() > 0, "{name}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
