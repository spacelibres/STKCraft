//! Data model for the read-only standards library.

use std::fmt;
use std::path::Path;

/// Formats indexed by the V0.1.0 skeleton. PDF text is extracted; scanned PDFs are skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Text,
    Markdown,
    Xml,
    Json,
    Pdf,
}

impl Format {
    /// Detect a supported format from the path extension (case-insensitive).
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "txt" => Some(Self::Text),
            "md" | "markdown" => Some(Self::Markdown),
            "xml" => Some(Self::Xml),
            "json" => Some(Self::Json),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Markdown => "markdown",
            Self::Xml => "xml",
            Self::Json => "json",
            Self::Pdf => "pdf",
        }
    }
}

/// Redistribution marker. Unknown is treated as not redistributable by callers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum License {
    #[default]
    Unknown,
    Redistributable,
    NotRedistributable,
}

impl License {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Redistributable => "redistributable",
            Self::NotRedistributable => "not_redistributable",
        }
    }

    /// Only an explicit redistributable marker allows export.
    pub fn is_redistributable(self) -> bool {
        matches!(self, Self::Redistributable)
    }
}

/// Limits applied while scanning. Defaults are conservative for the V0.1.0 skeleton.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_file_bytes: u64,
    pub max_entries: usize,
    pub max_depth: usize,
    /// Maximum accepted PDF page count. Extraction is checked after parsing.
    pub max_pdf_pages: usize,
    /// Maximum extracted PDF text size in bytes; larger text is rejected.
    pub max_text_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_file_bytes: 64 * 1024 * 1024, max_entries: 10_000, max_depth: 8, max_pdf_pages: 5_000, max_text_bytes: 16 * 1024 * 1024 }
    }
}

/// Metadata extracted for one document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    /// Path relative to the mounted root, using / as separator.
    pub relative_path: String,
    pub size_bytes: u64,
    pub sha256: [u8; 32],
    pub format: Format,
    pub title: Option<String>,
    pub version: Option<String>,
    /// PDF page count; None for text-like formats.
    pub pages: Option<u32>,
    pub license: License,
}

impl Metadata {
    pub fn filename(&self) -> &str {
        self.relative_path.rsplit('/').next().unwrap_or(self.relative_path.as_str())
    }

    pub fn sha256_hex(&self) -> String {
        sha256_hex(&self.sha256)
    }
}

/// One indexed document. The body is read-only text (already bounded by the scan limits).
#[derive(Clone, Debug)]
pub struct Document {
    pub metadata: Metadata,
    text: String,
    // UTF-8 offsets in physical PDF page order, including empty pages.
    pub(crate) page_ranges: Vec<std::ops::Range<usize>>,
}

impl Document {
    pub(crate) fn new(metadata: Metadata, text: String, page_ranges: Vec<std::ops::Range<usize>>) -> Self {
        stkcraft_trace::function_result("standards::Document::new", || {
            serde_json::json!({
                "input":{"source":metadata.sha256_hex()},"output":{"text_bytes":text.len(),"pages":page_ranges.len()}
            })
        });
        Self { metadata, text, page_ranges }
    }

    /// One-based physical PDF page, or the whole indexed text when omitted.
    pub fn text_at(&self, page: Option<u32>) -> Option<&str> {
        let result = match page {
            None => Some(self.text()),
            Some(n) => n
                .checked_sub(1)
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| self.page_ranges.get(i))
                .and_then(|range| self.text.get(range.clone())),
        };
        stkcraft_trace::function_result("standards::Document::text_at", || {
            serde_json::json!({
                "input":{"source":self.metadata.sha256_hex(),"page":page},"output":{"bytes":result.map(str::len)},"error":result.is_none().then_some("invalid_page")
            })
        });
        result
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn citation(&self, page: Option<u32>) -> Option<Citation> {
        let citation = self.text_at(page).map(|_| Citation {
            relative_path: self.metadata.relative_path.clone(),
            sha256_hex: self.metadata.sha256_hex(),
            title: self.metadata.title.clone(),
            version: self.metadata.version.clone(),
            page,
            license: self.metadata.license,
        });
        stkcraft_trace::function_result("standards::Document::citation", || {
            serde_json::json!({
                "input":{"source":self.metadata.sha256_hex(),"page":page},"output":{"available":citation.is_some()},"error":citation.is_none().then_some("invalid_page")
            })
        });
        citation
    }
}

/// A provenance record suitable for reports and the project file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Citation {
    pub relative_path: String,
    pub sha256_hex: String,
    pub title: Option<String>,
    pub version: Option<String>,
    /// Only PDFs have pages; text formats leave this None (line/offset support is later).
    pub page: Option<u32>,
    pub license: License,
}

/// One search result. The snippet is bounded; the full body is never returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub relative_path: String,
    pub sha256_hex: String,
    pub title: Option<String>,
    pub page: Option<u32>,
    pub score: u32,
    pub snippet: String,
}

/// A file or directory that was skipped without aborting the scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedEntry {
    pub relative_path: String,
    pub reason: SkipReason,
}

/// Why a candidate was skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkipReason {
    Symlink,
    NotRegularFile,
    FileTooLarge { size: u64, limit: u64 },
    Duplicate { existing: String },
    UnsupportedFormat,
    InvalidTextEncoding,
    DepthLimit { limit: usize },
    ReadError { message: String },
    NonUtf8Path,
    PdfNoTextLayer,
    PdfTooManyPages { pages: usize, limit: usize },
    PdfTextTooLarge { size: usize, limit: usize },
    PdfExtractFailed { message: String },
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Symlink => write!(f, "symbolic link"),
            Self::NotRegularFile => write!(f, "not a regular file"),
            Self::FileTooLarge { size, limit } => write!(f, "file is {size} bytes, limit is {limit}"),
            Self::Duplicate { existing } => write!(f, "duplicate of {existing}"),
            Self::UnsupportedFormat => write!(f, "unsupported format"),
            Self::InvalidTextEncoding => write!(f, "invalid UTF-8 text"),
            Self::DepthLimit { limit } => write!(f, "directory exceeds depth limit {limit}"),
            Self::ReadError { message } => write!(f, "read error: {message}"),
            Self::NonUtf8Path => write!(f, "path is not valid UTF-8"),
            Self::PdfNoTextLayer => write!(f, "PDF has no text layer (scanned or image-only)"),
            Self::PdfTooManyPages { pages, limit } => write!(f, "PDF has {pages} pages, limit is {limit}"),
            Self::PdfTextTooLarge { size, limit } => write!(f, "PDF text is {size} bytes, limit is {limit}"),
            Self::PdfExtractFailed { message } => write!(f, "PDF extraction failed: {message}"),
        }
    }
}

/// Aggregate counters for diagnostics and the future AI/search panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LibraryStats {
    pub documents: usize,
    pub skipped: usize,
    pub terms: usize,
}

pub(crate) fn sha256_hex(hash: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in hash {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub(crate) fn parse_sha256_hex(input: &str) -> Option<[u8; 32]> {
    let bytes = input.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (index, pair) in bytes.chunks_exact(2).enumerate() {
        let high = hex_nibble(*pair.first()?)?;
        let low = hex_nibble(*pair.get(1)?)?;
        let slot = out.get_mut(index)?;
        *slot = (high << 4) | low;
    }
    Some(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Validate a library-relative path and normalize separators to '/'.
///
/// Absolute paths and any parent-directory component are rejected; callers get
/// None rather than a path escape.
pub(crate) fn normalize_relative(input: &str) -> Option<String> {
    if input.is_empty() || input.starts_with('/') || input.starts_with('\\') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in input.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            _ => parts.push(part),
        }
    }
    if parts.is_empty() { None } else { Some(parts.join("/")) }
}

pub(crate) fn truncate_chars(value: &str, max: usize) -> String {
    let mut out: String = value.chars().take(max).collect();
    if value.chars().count() > max {
        out.push('…');
    }
    out
}
