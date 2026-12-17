//! External interchange formats. M8 skeleton: a small KVN reader/writer used by the CCSDS
//! NDM family; parsers never panic and reject hostile sizes.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod ccsds;
pub mod ndm_xml;
pub mod stk_sc;
pub mod timecode;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("line {line}: {message}")]
    Parse { line: usize, message: String },
    #[error("message is too large")]
    TooLarge,
    #[error("missing required key {0}")]
    Missing(&'static str),
    #[error("line {line}: missing required key {key}")]
    MissingKey { line: usize, key: &'static str },
    #[error("line {line}: duplicate key {key}")]
    DuplicateKey { line: usize, key: String },
    #[error("line {line}: bad {key} value: {message}")]
    BadValue { line: usize, key: String, message: String },
    #[error("limit exceeded: {0}")]
    Limit(&'static str),
    #[error("unsupported NDM header {0}")]
    Unsupported(&'static str),
    #[error("element {path}: {message}")]
    Xml { path: String, message: String },
}
