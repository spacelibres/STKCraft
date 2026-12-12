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
        let __trace = stkcraft_trace::begin("standards::model::from_path", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let extension = path.extension()?.to_str()?.to_ascii_lowercase();
            match extension.as_str() {
                "txt" => Some(Self::Text),
                "md" | "markdown" => Some(Self::Markdown),
                "xml" => Some(Self::Xml),
                "json" => Some(Self::Json),
                "pdf" => Some(Self::Pdf),
                _ => None,
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"format":value.map(|v|v.as_str())})
        });
        __result
    }

    pub fn as_str(self) -> &'static str {
        let __trace = stkcraft_trace::begin("standards::model::as_str", || serde_json::json!({"kind":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::Text => "text",
            Self::Markdown => "markdown",
            Self::Xml => "xml",
            Self::Json => "json",
            Self::Pdf => "pdf",
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"value":value})
        });
        __result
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
        let __trace = stkcraft_trace::begin("standards::model::as_str", || serde_json::json!({"kind":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::Unknown => "unknown",
            Self::Redistributable => "redistributable",
            Self::NotRedistributable => "not_redistributable",
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"value":value})
        });
        __result
    }

    /// Only an explicit redistributable marker allows export.
    pub fn is_redistributable(self) -> bool {
        let __trace = stkcraft_trace::begin("standards::model::is_redistributable", || serde_json::json!({"license":self.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| matches!(self, Self::Redistributable))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"redistributable":value})
        });
        __result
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
        let __trace = stkcraft_trace::begin("standards::model::default", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            max_file_bytes: 64 * 1024 * 1024,
            max_entries: 10_000,
            max_depth: 8,
            max_pdf_pages: 5_000,
            max_text_bytes: 16 * 1024 * 1024,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"max_file_bytes":value.max_file_bytes,"max_entries":value.max_entries,"max_depth":value.max_depth,"max_pdf_pages":value.max_pdf_pages,"max_text_bytes":value.max_text_bytes})
        });
        __result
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
        let __trace = stkcraft_trace::begin("standards::model::filename", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.relative_path.rsplit('/').next().unwrap_or(self.relative_path.as_str()))();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"path_redacted":true})
        });
        __result
    }

    pub fn sha256_hex(&self) -> String {
        let __trace = stkcraft_trace::begin("standards::model::sha256_hex", || serde_json::json!({"hash":self.sha256}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| sha256_hex(&self.sha256))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"sha256":value})
        });
        __result
    }
}

/// One indexed document. The body is read-only text (already bounded by the scan limits).
#[derive(Clone, Debug)]
pub struct Document {
    pub metadata: Metadata,
    text: String,
}

impl Document {
    pub(crate) fn new(metadata: Metadata, text: String) -> Self {
        let __trace = stkcraft_trace::begin(
            "standards::model::new",
            || serde_json::json!({"size_bytes":metadata.size_bytes,"format":metadata.format.as_str(),"text_bytes":text.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { metadata, text })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"size_bytes":value.metadata.size_bytes,"content_redacted":true})
        });
        __result
    }

    pub fn text(&self) -> &str {
        let __trace = stkcraft_trace::begin("standards::model::text", || serde_json::json!({"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| &self.text)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"text_bytes":value.len(),"content_redacted":true})
        });
        __result
    }

    pub fn citation(&self, page: Option<u32>) -> Citation {
        let __trace = stkcraft_trace::begin("standards::model::citation", || serde_json::json!({"page":page,"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Citation {
            relative_path: self.metadata.relative_path.clone(),
            sha256_hex: self.metadata.sha256_hex(),
            title: self.metadata.title.clone(),
            version: self.metadata.version.clone(),
            page,
            license: self.metadata.license,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"page":value.page,"sha256":value.sha256_hex,"license":value.license.as_str(),"path_redacted":true})
        });
        __result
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
        let __trace = stkcraft_trace::begin(
            "standards::model::fmt",
            || serde_json::json!({"reason_kind":format!("{:?}",std::mem::discriminant(self)),"details_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"}})
        });
        __result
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
    let __trace = stkcraft_trace::begin("standards::model::sha256_hex", || serde_json::json!({"hash":hash}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut out = String::with_capacity(64);
        for byte in hash {
            out.push_str(&format!("{byte:02x}"));
        }
        out
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"sha256":value})
    });
    __result
}

pub(crate) fn parse_sha256_hex(input: &str) -> Option<[u8; 32]> {
    let __trace = stkcraft_trace::begin("standards::model::parse_sha256_hex", || serde_json::json!({"hash_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let bytes = input.as_bytes();
        if bytes.len() != 64 {
            return None;
        }
        let mut out = [0u8; 32];
        for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
            let high = hex_nibble(*pair.first()?)?;
            let low = hex_nibble(*pair.get(1)?)?;
            let slot = out.get_mut(index)?;
            *slot = (high << 4) | low;
        }
        Some(out)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"valid":value.is_some()})
    });
    __result
}

fn hex_nibble(byte: u8) -> Option<u8> {
    let __trace = stkcraft_trace::begin("standards::model::hex_nibble", || serde_json::json!({"byte":byte}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"nibble":value})
    });
    __result
}

/// Validate a library-relative path and normalize separators to '/'.
///
/// Absolute paths and any parent-directory component are rejected; callers get
/// None rather than a path escape.
pub(crate) fn normalize_relative(input: &str) -> Option<String> {
    let __trace = stkcraft_trace::begin("standards::model::normalize_relative", || serde_json::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"valid":value.is_some(),"path_redacted":true})
    });
    __result
}

pub(crate) fn truncate_chars(value: &str, max: usize) -> String {
    let __trace = stkcraft_trace::begin("standards::model::truncate_chars", || serde_json::json!({"content_redacted":true,"max":max}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut out: String = value.chars().take(max).collect();
        if value.chars().count() > max {
            out.push('…');
        }
        out
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"output_bytes":value.len(),"content_redacted":true})
    });
    __result
}
