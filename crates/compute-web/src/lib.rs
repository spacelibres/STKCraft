#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Async, same-origin Rust client for the headless service. The browser
//! manages the TLS identity. This library never imports local key material.
pub use stkcraft_compute_api::*;
#[cfg(target_arch = "wasm32")]
mod fetch;
#[cfg(target_arch = "wasm32")]
pub use fetch::{BrowserClient, Error};
#[cfg(target_arch = "wasm32")]
mod stream;
#[cfg(target_arch = "wasm32")]
pub use stream::BrowserEvents;
