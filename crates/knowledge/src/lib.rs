//! Read-only knowledge pack for STKCraft (M14 skeleton).
//!
//! The pack is the system's self-describing map: the command catalog, one skill per object type
//! (12 in V0.1.0), the public formula list and the documentation index. AI reads it before
//! answering; humans search the same data offline through the UI and CLI. Everything here is
//! derived from upstream definitions supplied by the caller - the pack never decides what a command
//! or property means, it only projects them.
//!
//! See `docs/knowledge-and-skills.md` for the pack layout, skill fields, search semantics and the
//! SK/KN validation rules.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod files;
pub mod manifest;
pub mod model;
pub mod objects;
pub mod pack;
pub mod search;

pub use files::PackFile;
pub use manifest::{
    Compatible, Drift, DriftReport, GenerateOptions, GeneratorInfo, PackCounts, PackManifest, SourceHashes, SourceSegment, hash_commands, hash_docs,
    hash_formulas, hash_json, is_sha256_hex, next_knowledge_version, sha256_hex, short_hash, skill_content_hash,
};
pub use model::{
    CommandInfo, Constraint, DocEntry, DocRef, FormulaInfo, FormulaRef, FormulaStatus, KnowledgePack, ObjectDefinition, ObjectEntry, ObjectStatus,
    Property, SCHEMA_VERSION, Skill, SkillCommand,
};
pub use objects::default_objects;
pub use pack::{KnowledgeError, PackInfo, covers_required_objects, skill_id_for};
pub use search::{MAX_SEARCH_LIMIT, SearchHit, SearchKind, SearchResults};
