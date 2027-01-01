//! External interchange formats. M8 skeleton: a small KVN reader/writer used by the CCSDS
//! NDM family; parsers never panic and reject hostile sizes.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod ccsds;
pub mod ndm_xml;
pub mod oem;
pub mod stk_int;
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

impl FormatError {
    /// Stable, text-free class for traces and callers. A pure helper with no runtime I/O; it is
    /// exercised through the traced `formats::ccsds::parse_oem` boundary.
    pub const fn class(&self) -> &'static str {
        match self {
            Self::Parse { .. } => "parse",
            Self::TooLarge => "too_large",
            Self::Missing(_) => "missing",
            Self::MissingKey { .. } => "missing_key",
            Self::DuplicateKey { .. } => "duplicate_key",
            Self::BadValue { .. } => "bad_value",
            Self::Limit(_) => "limit",
            Self::Unsupported(_) => "unsupported",
            Self::Xml { .. } => "xml",
        }
    }

    /// The message line the error refers to, when it has one.
    pub const fn line(&self) -> Option<usize> {
        match self {
            Self::Parse { line, .. } | Self::MissingKey { line, .. } | Self::DuplicateKey { line, .. } | Self::BadValue { line, .. } => Some(*line),
            _ => None,
        }
    }
}
