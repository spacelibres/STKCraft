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
        Self::mount_with_limits(directory, Limits::default())
    }

    /// Mount a directory read-only with explicit limits (used by tests and settings).
    pub fn mount_with_limits(directory: impl AsRef<Path>, limits: Limits) -> Result<Self, LibraryError> {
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
    }

    /// Canonical root path (absolute), for diagnostics only.
    pub fn root(&self) -> &Path {
        &self.root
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
        self.index.search(&self.documents, query, limit)
    }

    /// Build a provenance record for one document. Page is only meaningful for PDFs.
    pub fn citation(&self, relative_path: &str, page: Option<u32>) -> Option<Citation> {
        self.document(relative_path).map(|document| document.citation(page))
    }

    pub fn stats(&self) -> LibraryStats {
        LibraryStats { documents: self.documents.len(), skipped: self.skipped.len(), terms: self.index.term_count() }
    }
}

#[cfg(test)]
mod tests;
