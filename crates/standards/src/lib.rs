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

/// Maximum UTF-8 query size shared by local search and AI reference retrieval.
pub const MAX_QUERY_BYTES: usize = 4096;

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
        Self::mount_with_limits(directory, Limits::default())
    }

    /// Mount a directory read-only with explicit limits (used by tests and settings).
    pub fn mount_with_limits(directory: impl AsRef<Path>, limits: Limits) -> Result<Self, LibraryError> {
        let result = (|| {
            let requested = directory.as_ref().to_path_buf();
            let root = std::fs::canonicalize(&requested).map_err(|source| LibraryError::Io { path: requested, source })?;
            let root_metadata = std::fs::metadata(&root).map_err(|source| LibraryError::Io { path: root.clone(), source })?;
            if !root_metadata.is_dir() {
                return Err(LibraryError::NotDirectory { path: root });
            }

            let scan = scan::scan(&root, limits, 128 * 1024 * 1024)?;
            let mut documents = scan.documents;
            documents.sort_by(|left, right| left.metadata.relative_path.cmp(&right.metadata.relative_path));
            let mut by_path = HashMap::with_capacity(documents.len());
            let mut by_hash = HashMap::with_capacity(documents.len());
            for (position, document) in documents.iter().enumerate() {
                by_path.insert(document.metadata.relative_path.clone(), position);
                by_hash.insert(document.metadata.sha256, position);
            }
            let index = InvertedIndex::build(&documents)?;

            Ok(Self { root, limits, documents, by_path, by_hash, index, skipped: scan.skipped })
        })();
        stkcraft_trace::function_result("standards::Library::mount_with_limits", || {
            serde_json::json!({
                "input":{"max_entries":limits.max_entries,"max_file_bytes":limits.max_file_bytes},"output":{"documents":result.as_ref().ok().map(|v|v.documents.len())},"error":result.is_err().then_some("mount")
            })
        });
        result
    }

    /// Canonical root path (absolute), for diagnostics only.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Local user declaration scoped to a content digest and this mount only.
    /// An explicit restriction cannot be relaxed by the declaration.
    pub fn declare_redistributable(&mut self, digest: &str) -> bool {
        let allowed =
            model::parse_sha256_hex(digest).and_then(|key| self.by_hash.get(&key)).and_then(|i| self.documents.get_mut(*i)).is_some_and(|doc| {
                if doc.metadata.license == License::NotRedistributable {
                    return false;
                }
                doc.metadata.license = License::Redistributable;
                true
            });
        stkcraft_trace::function_result("standards::Library::declare_redistributable", || {
            serde_json::json!({
                "input":{"digest_bytes":digest.len()},"output":{"allowed":allowed},"error":(!allowed).then_some("not_permitted")
            })
        });
        allowed
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    pub fn documents(&self) -> &[Document] {
        &self.documents
    }

    /// Files and directories skipped during the scan, with reasons.
    pub fn skipped(&self) -> &[SkippedEntry] {
        &self.skipped
    }

    /// Look up a document by its library-relative path. Rejects absolute and parent paths.
    pub fn document(&self, relative_path: &str) -> Option<&Document> {
        let key = model::normalize_relative(relative_path)?;
        self.by_path.get(&key).and_then(|position| self.documents.get(*position))
    }

    /// Look up a document by its full SHA-256 hex string.
    pub fn document_by_sha256(&self, sha256_hex: &str) -> Option<&Document> {
        let hash = model::parse_sha256_hex(sha256_hex)?;
        self.by_hash.get(&hash).and_then(|position| self.documents.get(*position))
    }

    /// Search indexed tokens. Results are ranked by summed term frequency and bounded by limit.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let hits = self.index.search(&self.documents, query, limit, None);
        stkcraft_trace::function_result("standards::Library::search", || {
            serde_json::json!({
                "input":{"query_bytes":query.len(),"limit":limit},"output":{"hits":hits.len()}
            })
        });
        hits
    }

    /// Resolve the requested content before constructing any snippet. Unselected
    /// files must never supply fallback text, even when ranked higher.
    pub fn search_document(&self, digest: &str, query: &str) -> Option<SearchHit> {
        let result = model::parse_sha256_hex(digest)
            .and_then(|key| self.by_hash.get(&key))
            .and_then(|i| self.index.search(&self.documents, query, 1, Some(*i)).into_iter().next());
        stkcraft_trace::function_result("standards::Library::search_document", || {
            serde_json::json!({
                "input":{"query_bytes":query.len()},"output":{"source":result.as_ref().map(|h|&h.sha256_hex)},"error":result.is_none().then_some("no_hit")
            })
        });
        result
    }

    /// Build a provenance record for one document. Page is only meaningful for PDFs.
    pub fn citation(&self, relative_path: &str, page: Option<u32>) -> Option<Citation> {
        let result = self.document(relative_path).and_then(|document| document.citation(page));
        stkcraft_trace::function_result("standards::Library::citation", || {
            serde_json::json!({
                "input":{"page":page},"output":{"source":result.as_ref().map(|c|&c.sha256_hex)},"error":result.is_none().then_some("invalid_reference")
            })
        });
        result
    }

    pub fn stats(&self) -> LibraryStats {
        LibraryStats { documents: self.documents.len(), skipped: self.skipped.len(), terms: self.index.term_count() }
    }
}

#[cfg(test)]
mod tests;
