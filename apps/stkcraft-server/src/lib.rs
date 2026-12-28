//! Transport-independent read-only computation for authenticated hosts.
//!
//! The host authorizes every request, binds a single immutable engine to
//! one principal and project revision, and drops the service on revocation.
//! Neither session IDs nor task tickets authenticate the caller.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use anyhow::{Result, ensure};
use serde_json::json;
use std::{io::Read, path::Path, sync::Arc};
use stkcraft_compute_api::*;
use stkcraft_compute_https::transport;
use stkcraft_engine::{
    Engine, LocalClient,
    compute::{Access, TaskKey},
};
use stkcraft_trace::function_result;
mod feed;
pub mod service;
pub mod web;
pub use service::Service;
