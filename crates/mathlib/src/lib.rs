//! Auditable formula registry for STKCraft (M13 mathlib skeleton).
//!
//! Every algorithm used by mission analysis is registered as a [`FormulaSpec`]: a stable id, the
//! algorithm's published source, assumptions, units, the unique implementation path, test vectors and
//! the places that use it. The registry refuses a formula without a source, without tests or without
//! a `used_by` reference, so a report, the UI or the AI can always answer "which algorithm produced
//! this number, and where is that algorithm defined?".
//!
//! This crate is the runtime layer only: pure Rust, no C dependency, WASM-compatible. The formal layer
//! (`stkcraft-formal`, Lean 4 + pinned mathlib4) lives outside the product and is referenced from
//! [`FormulaSpec::lean`]; nothing here links or bundles Lean. The catalog below contains example
//! entries only: all of them are [`Status::Planned`] and no accuracy claim is measured yet.
//!
//! See `docs/mathlib.md` for the field table, provenance rules and the audit workflow.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod formulas;
pub mod gate;
pub mod registry;

pub use registry::{
    Domain, FormulaSpec, Implementation, LeanRef, ProofStatus, Quantity, Registry, SCHEMA_VERSION, Source, SourceKind, SpecError, Status, TestKind,
    TestVector, validate_id, validate_spec,
};
