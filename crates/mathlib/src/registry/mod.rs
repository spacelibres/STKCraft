//! Formula metadata, registry and validation.
//!
//! The registry is the single source of truth for what the product may call "an audited formula".

mod spec;
mod store;

pub use spec::{
    Domain, FormulaSpec, Implementation, LeanRef, ProofStatus, Quantity, SCHEMA_VERSION, Source, SourceKind, Status, TestKind, TestVector,
};
pub use store::{Registry, SpecError, validate_id, validate_spec};
