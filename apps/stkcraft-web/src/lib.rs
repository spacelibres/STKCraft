#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(any(target_arch = "wasm32", test))]
mod panel;
#[cfg(test)]
mod tests;
#[cfg(target_arch = "wasm32")]
mod theme;
#[cfg(any(target_arch = "wasm32", test))]
mod timeline;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    let mounted = browser::install();
    if mounted {
        browser::begin(true, false, None, None);
    }
    stkcraft_trace::function_result("web::start", || serde_json::json!({"input":{"target":"browser"},"output":{"started":mounted},"error":!mounted}));
}
