//! Read-only directory scan and text extraction.

use crate::LibraryError;
use crate::model::{Document, Format, License, Limits, Metadata, SkipReason, SkippedEntry, truncate_chars};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

pub(crate) struct ScanResult {
    pub(crate) documents: Vec<Document>,
    pub(crate) skipped: Vec<SkippedEntry>,
}

pub(crate) fn scan(root: &Path, limits: Limits, max_library_bytes: usize) -> Result<ScanResult, LibraryError> {
    let mut retained = 0usize;
    let result = (|| {
        let mut documents = Vec::new();
        let mut skipped = Vec::new();
        let mut seen_hashes: HashMap<[u8; 32], String> = HashMap::new();
        let mut entry_count: usize = 0;
        let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];

        while let Some((directory, relative_directory, depth)) = stack.pop() {
            let entries = read_sorted_entries(&directory, &relative_directory, &mut skipped, &mut entry_count, limits.max_entries)?;
            for entry in entries {
                let name = match entry.file_name().into_string() {
                    Ok(name) => name,
                    Err(_) => {
                        skipped.push(SkippedEntry { relative_path: relative_directory.clone(), reason: SkipReason::NonUtf8Path });
                        continue;
                    }
                };
                if name.starts_with('.') || name == "profile.json" || name.starts_with("~$") {
                    continue;
                }
                let relative_path = if relative_directory.is_empty() { name } else { format!("{relative_directory}/{name}") };
                let path = entry.path();
                let metadata = match fs::symlink_metadata(&path) {
                    Ok(metadata) => metadata,
                    Err(error) => {
                        skipped.push(SkippedEntry { relative_path, reason: SkipReason::ReadError { message: error.to_string() } });
                        continue;
                    }
                };
                if metadata.file_type().is_symlink() {
                    skipped.push(SkippedEntry { relative_path, reason: SkipReason::Symlink });
                    continue;
                }
                if metadata.is_dir() {
                    if depth >= limits.max_depth {
                        skipped.push(SkippedEntry { relative_path, reason: SkipReason::DepthLimit { limit: limits.max_depth } });
                    } else {
                        stack.push((path, relative_path, depth.saturating_add(1)));
                    }
                    continue;
                }
                if !metadata.is_file() {
                    skipped.push(SkippedEntry { relative_path, reason: SkipReason::NotRegularFile });
                    continue;
                }
                let format = match Format::from_path(&path) {
                    Some(format) => format,
                    None => {
                        skipped.push(SkippedEntry { relative_path, reason: SkipReason::UnsupportedFormat });
                        continue;
                    }
                };
                if metadata.len() > limits.max_file_bytes {
                    skipped.push(SkippedEntry {
                        relative_path,
                        reason: SkipReason::FileTooLarge { size: metadata.len(), limit: limits.max_file_bytes },
                    });
                    continue;
                }

                match read_document(&path, &relative_path, format, limits) {
                    Ok((document, hash)) => {
                        if let Some(existing) = seen_hashes.get(&hash) {
                            skipped.push(SkippedEntry { relative_path, reason: SkipReason::Duplicate { existing: existing.clone() } });
                        } else {
                            // Per-file quotas alone could retain thousands of large files before indexing starts.
                            retained = retained
                                .checked_add(document.text().len())
                                .filter(|&n| n <= max_library_bytes)
                                .ok_or(LibraryError::LimitExceeded { what: "library text bytes", limit: max_library_bytes })?;
                            seen_hashes.insert(hash, relative_path.clone());
                            documents.push(document);
                        }
                    }
                    Err(reason) => skipped.push(SkippedEntry { relative_path, reason }),
                }
            }
        }

        documents.sort_by(|left, right| left.metadata.relative_path.cmp(&right.metadata.relative_path));
        skipped.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
        Ok(ScanResult { documents, skipped })
    })();
    stkcraft_trace::function_result("standards::scan::scan", || {
        serde_json::json!({
           "input":{"max_entries":limits.max_entries,"max_text_bytes":max_library_bytes},"output":{"retained_bytes":retained,"documents":result.as_ref().ok().map(|s|s.documents.len())},"error":result.is_err().then_some("scan")
        })
    });
    result
}

fn read_sorted_entries(
    directory: &Path,
    relative_directory: &str,
    skipped: &mut Vec<SkippedEntry>,
    entry_count: &mut usize,
    max_entries: usize,
) -> Result<Vec<fs::DirEntry>, LibraryError> {
    let read_dir = match fs::read_dir(directory) {
        Ok(read_dir) => read_dir,
        Err(error) => {
            if relative_directory.is_empty() {
                return Err(LibraryError::Io { path: directory.to_path_buf(), source: error });
            }
            skipped
                .push(SkippedEntry { relative_path: relative_directory.to_string(), reason: SkipReason::ReadError { message: error.to_string() } });
            return Ok(Vec::new());
        }
    };
    let mut entries = Vec::new();
    for entry in read_dir {
        *entry_count = entry_count.saturating_add(1);
        if *entry_count > max_entries {
            return Err(LibraryError::LimitExceeded { what: "entries", limit: max_entries });
        }
        match entry {
            Ok(entry) => entries.push(entry),
            Err(error) => skipped
                .push(SkippedEntry { relative_path: relative_directory.to_string(), reason: SkipReason::ReadError { message: error.to_string() } }),
        }
    }
    entries.sort_by_key(|entry| entry.file_name());
    Ok(entries)
}

fn read_document(path: &Path, relative_path: &str, format: Format, limits: Limits) -> Result<(Document, [u8; 32]), SkipReason> {
    let result = (|| {
        let file = File::open(path).map_err(|error| SkipReason::ReadError { message: error.to_string() })?;
        let mut bytes = Vec::new();
        file.take(limits.max_file_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|error| SkipReason::ReadError { message: error.to_string() })?;
        let size_bytes = bytes.len() as u64;
        if size_bytes > limits.max_file_bytes {
            return Err(SkipReason::FileTooLarge { size: size_bytes, limit: limits.max_file_bytes });
        }
        let hash: [u8; 32] = Sha256::digest(&bytes).into();
        let (text, page_ranges) = match format {
            Format::Pdf => extract_pdf_text(&bytes, limits)?,
            _ => {
                let text = String::from_utf8(bytes).map_err(|_| SkipReason::InvalidTextEncoding)?;
                let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
                (text, Vec::new())
            }
        };
        let pages = if format == Format::Pdf {
            Some(
                u32::try_from(page_ranges.len())
                    .map_err(|_| SkipReason::PdfTooManyPages { pages: page_ranges.len(), limit: limits.max_pdf_pages })?,
            )
        } else {
            None
        };
        let title = extract_title(format, &text).or_else(|| path.file_stem().and_then(|stem| stem.to_str()).map(|stem| truncate_chars(stem, 200)));
        let version = extract_version(format, &text);
        let metadata =
            Metadata { relative_path: relative_path.to_string(), size_bytes, sha256: hash, format, title, version, pages, license: License::Unknown };
        Ok((Document::new(metadata, text, page_ranges), hash))
    })();
    stkcraft_trace::function_result("standards::scan::read_document", || {
        serde_json::json!({
            "input":{"format":format.as_str(),"max_bytes":limits.max_file_bytes},"output":{"source":result.as_ref().ok().map(|(doc,_)|doc.metadata.sha256_hex())},"error":result.is_err().then_some("skipped")
        })
    });
    result
}

type PagedText = (String, Vec<std::ops::Range<usize>>);

fn extract_pdf_text(bytes: &[u8], limits: Limits) -> Result<PagedText, SkipReason> {
    let result = (|| {
        let extracted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf_extract::extract_text_from_mem_by_pages(bytes)));
        let pages = match extracted {
            Ok(Ok(pages)) => pages,
            Ok(Err(error)) => return Err(SkipReason::PdfExtractFailed { message: error.to_string() }),
            Err(_) => return Err(SkipReason::PdfExtractFailed { message: "extractor panicked on malformed PDF".to_string() }),
        };
        if pages.len() > limits.max_pdf_pages {
            return Err(SkipReason::PdfTooManyPages { pages: pages.len(), limit: limits.max_pdf_pages });
        }
        let mut text = String::new();
        let mut ranges = Vec::with_capacity(pages.len());
        for page in pages {
            let page = page.trim();
            let separator = if !text.is_empty() && !page.is_empty() { "\n\n" } else { "" };
            let size = text.len().saturating_add(separator.len()).saturating_add(page.len());
            if size > limits.max_text_bytes {
                return Err(SkipReason::PdfTextTooLarge { size, limit: limits.max_text_bytes });
            }
            text.push_str(separator);
            let start = text.len();
            text.push_str(page);
            ranges.push(start..text.len());
        }
        if text.is_empty() {
            return Err(SkipReason::PdfNoTextLayer);
        }
        Ok((text, ranges))
    })();
    stkcraft_trace::function_result("standards::scan::extract_pdf_text", || {
        serde_json::json!({
            "input":{"bytes":bytes.len(),"max_pages":limits.max_pdf_pages},"output":{"pages":result.as_ref().ok().map(|(_,pages)|pages.len())},"error":result.is_err().then_some("pdf_rejected")
        })
    });
    result
}

fn extract_title(format: Format, text: &str) -> Option<String> {
    match format {
        Format::Text | Format::Markdown | Format::Pdf => text_title(text),
        Format::Json => json_field(text, "title", 200),
        Format::Xml => xml_tag(text, "title").map(|title| truncate_chars(&title, 200)),
    }
}

fn extract_version(format: Format, text: &str) -> Option<String> {
    let version = match format {
        Format::Text | Format::Markdown | Format::Pdf => text_version(text),
        Format::Json => json_field(text, "version", 64),
        Format::Xml => xml_tag(text, "version").map(|version| truncate_chars(&version, 64)),
    };
    version.filter(|value| !value.is_empty())
}

fn text_title(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| truncate_chars(line.trim_start_matches('#').trim(), 200))
        .filter(|title| !title.is_empty())
}

fn text_version(text: &str) -> Option<String> {
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        if key.trim().eq_ignore_ascii_case("version") {
            let value = value.trim();
            if !value.is_empty() {
                return Some(truncate_chars(value, 64));
            }
        }
    }
    None
}

fn json_field(text: &str, field: &str, max: usize) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let text = value.get(field)?.as_str()?.trim();
    if text.is_empty() { None } else { Some(truncate_chars(text, max)) }
}

fn xml_tag(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let open_at = text.find(&open)?;
    let after_open = text.get(open_at.saturating_add(open.len())..)?;
    let boundary = after_open.chars().next()?;
    if boundary != '>' && !boundary.is_whitespace() {
        return None;
    }
    let tag_end = after_open.find('>')?;
    let value_at = open_at.saturating_add(open.len()).saturating_add(tag_end).saturating_add(1);
    let rest = text.get(value_at..)?;
    let close_at = rest.find(&close)?;
    let value = rest.get(..close_at)?.trim();
    if value.is_empty() { None } else { Some(value.to_string()) }
}
