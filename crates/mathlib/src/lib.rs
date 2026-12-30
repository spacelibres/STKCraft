//! Auditable formula registry for STKCraft (M13 mathlib skeleton).
//!
//! Each catalogued algorithm has a [`FormulaSpec`]: a stable id, the
//! algorithm's published source, assumptions, units, the unique implementation path, test vectors and
//! the places that use it. The registry refuses a formula without a source, without tests or without
//! a `used_by` reference, so a report, the UI or the AI can always answer "which algorithm produced
//! this number, and where is that algorithm defined?".
//!
//! This crate is the runtime layer only: pure Rust, no C dependency, WASM-compatible. The formal layer
//! (`stkcraft-formal`, Lean 4 + pinned mathlib4) lives outside the product and is referenced from
//! [`FormulaSpec::lean`]; nothing here links or bundles Lean. The catalog covers a subset of the project.
//! Scoped mathematical proofs do not establish the correctness of executable algorithms.
//!
//! See `docs/mathlib.md` for the field table, provenance rules and the audit workflow.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

/// The public free functions in the formulas directory are only a subset.
/// Other crates, methods, macros and private algorithms still need an inventory.
/// The strict offline audit and knowledge.status share this scope declaration.
pub const PROJECT_INVENTORY_COMPLETE: bool = false;

/// Standalone finite-set lemma checked by xtask lean. This binds only
/// the proposition and its proof, not the Rust implementation.
pub const TRANSITION_PROOF_SHA256: &str = "721d4d10711a087ae982797ec5cd7fbaa824bdfd8e264c4a4105160cefb47e26";

/// Set-theoretic semantics for a supplied family of valid paths. The proof
/// does not verify graph enumeration, event detection or executable equivalence.
pub const CHAIN_PROOF_SHA256: &str = "9b094c3492a66388b29006fa583b78d7b3c541cee34de98834bad55d7faad5c9";
/// Dominance of furthest-end routing for a supplied family of valid strand intervals.
pub const ROUTING_PROOF_SHA256: &str = "a021afee90c1f818dfb25e978e56bb68d12dca8be46ceb1196a64f0157c1b38b";
/// Availability in a half-open sample cell with all supplied window edges included.
pub const SAMPLING_PROOF_SHA256: &str = "7b0b353977ac712cce6058a5dc1522175bd91bd3039dec3b0b72bf10cc9dd26b";
/// First candidate on a half-open playback axis, clipped to its own selected window.
pub const FRAME_PROOF_SHA256: &str = "5ab9ed5b535c8ec52a9b637754084c89014cddf87ccb029ed35e163f79ddca6b";
/// Shorter map wrap and equality of the two real-valued seam intersections.
pub const MAP_SEAM_PROOF_SHA256: &str = "bb51557e43a546f772aa4446c8653b01a2093936b8e58abbdd2f773bd9067579";

pub mod binary64;
pub mod evidence;
pub mod exact;
pub mod formulas;
pub mod gate;
pub mod interval_machine;
pub mod partition;

/// LF-normalized digests of the ordered-run theorem and independent checker.
/// The offline audit binds these separately, without claiming Rust refinement.
pub const PARTITION_PROOF_SHA256: &str = "aa510862ee20a29e5b15bd122aa253a68e1d8335af7ef649d52439925898e376";
pub const PARTITION_RUST_SHA256: &str = "93b41fe55155f4d6950ea79ef631d0c759b5b5af8b34ea1c1b5f4c6c0b436cac";
pub mod registry;

pub use registry::{
    Domain, FormulaSpec, Implementation, LeanRef, ProofStatus, Quantity, Registry, SCHEMA_VERSION, Source, SourceKind, SpecError, Status, TestKind,
    TestVector, validate_id, validate_spec,
};
