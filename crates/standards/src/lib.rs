//! Read-only user standards library (C13 skeleton).
//!
//! Mount a directory, scan .txt / .md / .xml / .json files and text-layer PDFs,
//! compute SHA-256, extract lightweight metadata (including PDF page count),
//! build a token index, and expose read-only search and provenance. The source
//! directory is never modified; PDFs without a text layer are skipped, not OCRed.
//!
//! Security: the scanner rejects symbolic links, path escapes, non-UTF-8 text,
//! oversized files, excessive entry counts and excessive directory depth.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod index;
mod model;
mod scan;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub use model::{Citation, Document, Format, LibraryStats, License, Limits, Metadata, SearchHit, SkipReason, SkippedEntry};

use index::InvertedIndex;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("library root {path} is not a directory")]
    NotDirectory { path: PathBuf },
    #[error("cannot access library root {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("library scan exceeded {what} limit of {limit}")]
    LimitExceeded { what: &'static str, limit: usize },
}

/// An immutable snapshot of one standards directory.
#[derive(Debug)]
pub struct Library {
    root: PathBuf,
    limits: Limits,
    documents: Vec<Document>,
    by_path: HashMap<String, usize>,
    by_hash: HashMap<[u8; 32], usize>,
    index: InvertedIndex,
    skipped: Vec<SkippedEntry>,
}

impl Library {
    /// Mount a directory read-only with the default limits.
    pub fn mount(directory: impl AsRef<Path>) -> Result<Self, LibraryError> {
        let __trace = stkcraft_trace::begin("standards::Library::mount", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self::mount_with_limits(directory, Limits::default()))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","documents":v.documents.len(),"skipped":v.skipped.len()}),
                Err(e) => {
                    serde_json::json!({"status":"error","kind":match e { LibraryError::NotDirectory {..}=>"not_directory",LibraryError::Io {..}=>"io",LibraryError::LimitExceeded {..}=>"limit" }})
                }
            }
        });
        __result
    }

    /// Mount a directory read-only with explicit limits (used by tests and settings).
    pub fn mount_with_limits(directory: impl AsRef<Path>, limits: Limits) -> Result<Self, LibraryError> {
        let __trace = stkcraft_trace::begin(
            "standards::Library::mount_with_limits",
            || serde_json::json!({"path_redacted":true,"max_file_bytes":limits.max_file_bytes,"max_entries":limits.max_entries,"max_depth":limits.max_depth,"max_pdf_pages":limits.max_pdf_pages,"max_text_bytes":limits.max_text_bytes}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let requested = directory.as_ref().to_path_buf();
            let root = std::fs::canonicalize(&requested).map_err(|source| LibraryError::Io { path: requested, source })?;
            let root_metadata = std::fs::metadata(&root).map_err(|source| LibraryError::Io { path: root.clone(), source })?;
            if !root_metadata.is_dir() {
                return Err(LibraryError::NotDirectory { path: root });
            }

            let scan = scan::scan(&root, limits)?;
            let mut documents = scan.documents;
            documents.sort_by(|left, right| left.metadata.relative_path.cmp(&right.metadata.relative_path));
            let mut by_path = HashMap::with_capacity(documents.len());
            let mut by_hash = HashMap::with_capacity(documents.len());
            for (position, document) in documents.iter().enumerate() {
                by_path.insert(document.metadata.relative_path.clone(), position);
                by_hash.insert(document.metadata.sha256, position);
            }
            let index = InvertedIndex::build(&documents);

            Ok(Self { root, limits, documents, by_path, by_hash, index, skipped: scan.skipped })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","documents":v.documents.len(),"skipped":v.skipped.len()}),
                Err(e) => {
                    serde_json::json!({"status":"error","kind":match e { LibraryError::NotDirectory {..}=>"not_directory",LibraryError::Io {..}=>"io",LibraryError::LimitExceeded {..}=>"limit" }})
                }
            }
        });
        __result
    }

    /// Canonical root path (absolute), for diagnostics only.
    pub fn root(&self) -> &Path {
        let __trace = stkcraft_trace::begin("standards::Library::root", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.root)();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"path_redacted":true})
        });
        __result
    }

    pub fn limits(&self) -> Limits {
        let __trace = stkcraft_trace::begin("standards::Library::limits", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.limits)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"max_file_bytes":value.max_file_bytes,"max_entries":value.max_entries,"max_depth":value.max_depth,"max_pdf_pages":value.max_pdf_pages,"max_text_bytes":value.max_text_bytes})
        });
        __result
    }

    pub fn documents(&self) -> &[Document] {
        let __trace = stkcraft_trace::begin("standards::Library::documents", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.documents)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"document_count":value.len(),"contents_redacted":true})
        });
        __result
    }

    /// Files and directories skipped during the scan, with reasons.
    pub fn skipped(&self) -> &[SkippedEntry] {
        let __trace = stkcraft_trace::begin("standards::Library::skipped", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.skipped)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"skipped_count":value.len(),"paths_redacted":true})
        });
        __result
    }

    /// Look up a document by its library-relative path. Rejects absolute and parent paths.
    pub fn document(&self, relative_path: &str) -> Option<&Document> {
        let __trace = stkcraft_trace::begin("standards::Library::document", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let key = model::normalize_relative(relative_path)?;
            self.by_path.get(&key).and_then(|position| self.documents.get(*position))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"found":value.is_some(),"content_redacted":true})
        });
        __result
    }

    /// Look up a document by its full SHA-256 hex string.
    pub fn document_by_sha256(&self, sha256_hex: &str) -> Option<&Document> {
        let __trace = stkcraft_trace::begin("standards::Library::document_by_sha256", || serde_json::json!({"hash_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let hash = model::parse_sha256_hex(sha256_hex)?;
            self.by_hash.get(&hash).and_then(|position| self.documents.get(*position))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"found":value.is_some(),"content_redacted":true})
        });
        __result
    }

    /// Search indexed tokens. Results are ranked by summed term frequency and bounded by limit.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let __trace = stkcraft_trace::begin(
            "standards::Library::search",
            || serde_json::json!({"query_redacted":true,"limit":limit,"document_count":self.documents.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.index.search(&self.documents, query, limit))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"hits":value.len(),"content_redacted":true})
        });
        __result
    }

    /// Build a provenance record for one document. Page is only meaningful for PDFs.
    pub fn citation(&self, relative_path: &str, page: Option<u32>) -> Option<Citation> {
        let __trace = stkcraft_trace::begin("standards::Library::citation", || serde_json::json!({"path_redacted":true,"page":page}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.document(relative_path).map(|document| document.citation(page)))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"found":value.is_some(),"path_redacted":true})
        });
        __result
    }

    pub fn stats(&self) -> LibraryStats {
        let __trace = stkcraft_trace::begin("standards::Library::stats", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| LibraryStats { documents: self.documents.len(), skipped: self.skipped.len(), terms: self.index.term_count() })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"documents":value.documents,"skipped":value.skipped,"terms":value.terms})
        });
        __result
    }
}

#[cfg(test)]
mod tests;
