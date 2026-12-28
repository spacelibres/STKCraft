//! Integration-style unit tests for the library skeleton.

use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_dir(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("stkcraft-standards-{}-{}-{}", std::process::id(), serial, tag));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn write(root: &Path, relative: &str, bytes: &[u8]) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn write_text(root: &Path, relative: &str, text: &str) {
    write(root, relative, text.as_bytes());
}

#[test]
fn references_utf8_offsets_keep_blank_pages_and_do_not_join_adjacent_pages() {
    // Exercise byte ranges independently of the PDF decoder, including lowercase expansion.
    let root = temp_dir("offsets");
    let first = "İstanbul";
    let last = "轨道 Hermite";
    let content = format!("{first}\n\n{last}");
    write_text(&root, "text.txt", &content);
    let mut library = Library::mount(&root).unwrap();
    let mut metadata = library.document("text.txt").unwrap().metadata.clone();
    let digest = metadata.sha256_hex();
    metadata.format = Format::Pdf;
    metadata.pages = Some(3);
    let ranges = vec![0..first.len(), first.len()..first.len(), first.len() + 2..content.len()];
    let doc = Document::new(metadata, content, ranges);
    assert_eq!(doc.text_at(Some(2)), Some(""));
    assert!(doc.text_at(Some(0)).is_none() && doc.citation(Some(4)).is_none());
    let index = crate::index::InvertedIndex::build(std::slice::from_ref(&doc)).unwrap();
    let result = index.search(&[doc], "Hermite", 1, None).pop().unwrap();
    assert_eq!(result.page, Some(3));
    assert_eq!(result.snippet, last);
    assert!(library.search_document(&digest, "轨道").is_some());
    assert!(library.search(&"轨".repeat(MAX_QUERY_BYTES), 1).is_empty());
    assert!(!library.declare_redistributable("nondigest"));
    library.documents.first_mut().unwrap().metadata.license = License::NotRedistributable;
    assert!(!library.declare_redistributable(&digest));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn references_aggregate_budget_counts_only_unique_documents() {
    let root = temp_dir("aggregate");
    write_text(&root, "a.txt", "CCSDS");
    write_text(&root, "b.txt", "CCSDS");
    write_text(&root, "c.txt", "ODM");
    assert_eq!(scan::scan(&root, Limits::default(), 8).unwrap().documents.len(), 2);
    assert!(matches!(scan::scan(&root, Limits::default(), 7), Err(LibraryError::LimitExceeded { what: "library text bytes", limit: 7 })));
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires the pinned CCSDS 502.0-B-3 PDF via STKCRAFT_CCSDS_ODM_PDF"]
fn references_odm_physical_pages_agree_with_independent_extraction() {
    let root = temp_dir("odm");
    let path = std::env::var_os("STKCRAFT_CCSDS_ODM_PDF").expect("set STKCRAFT_CCSDS_ODM_PDF");
    fs::copy(path, root.join("odm.pdf")).unwrap();
    let library = Library::mount(&root).unwrap();
    let doc = library.document("odm.pdf").unwrap();
    assert_eq!(doc.metadata.sha256_hex(), "97d1687b4a461ffdf965b9b65923820cc6aa9d1d1c4d4df77a598a53d4a49d81");
    assert_eq!(doc.metadata.pages, Some(221));
    // First whole-word occurrences from an independent pypdf scan, counting the cover as 1.
    for (term, page) in [("hermite", 44), ("interpolation", 19), ("ephemeris", 8), ("lagrange", 44), ("quaternion", 69), ("covariance", 10)] {
        let hit = library.search(term, 1).pop().unwrap();
        assert_eq!(hit.page, Some(page), "{term}");
        assert_eq!(hit.sha256_hex, doc.metadata.sha256_hex());
        assert!(hit.snippet.to_lowercase().contains(term));
        assert!(doc.text_at(hit.page).unwrap().to_lowercase().contains(term));
        assert_eq!(doc.citation(hit.page).unwrap().page, Some(page));
    }
    assert!(doc.citation(Some(222)).is_none());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scans_supported_formats_and_extracts_metadata() {
    let root = temp_dir("scan");
    write_text(&root, "notes.txt", "hello");
    write_text(&root, "readme.md", "# Title\nbody");
    write_text(&root, "data.xml", "<doc><title>XML Title</title><version>2.0</version></doc>");
    write_text(&root, "meta.json", "{\"title\":\"JSON Title\",\"version\":\"1.2\"}");
    write_text(&root, "sub/nested.md", "# Nested\nbody");
    write_text(&root, "ignored.bin", "not indexed");
    write_text(&root, ".hidden.txt", "hidden");
    write_text(&root, "profile.json", "{}");

    let library = Library::mount(&root).unwrap();
    assert_eq!(library.stats().documents, 5);
    assert_eq!(library.root(), fs::canonicalize(&root).unwrap().as_path());

    let notes = library.document("notes.txt").unwrap();
    assert_eq!(notes.metadata.format, Format::Text);
    assert_eq!(notes.metadata.size_bytes, 5);
    assert_eq!(notes.metadata.sha256_hex(), "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
    assert_eq!(notes.metadata.title.as_deref(), Some("hello"));
    assert_eq!(notes.metadata.license, License::Unknown);
    assert_eq!(notes.text(), "hello");

    let markdown = library.document("readme.md").unwrap();
    assert_eq!(markdown.metadata.format, Format::Markdown);
    assert_eq!(markdown.metadata.title.as_deref(), Some("Title"));

    let xml = library.document("data.xml").unwrap();
    assert_eq!(xml.metadata.format, Format::Xml);
    assert_eq!(xml.metadata.title.as_deref(), Some("XML Title"));
    assert_eq!(xml.metadata.version.as_deref(), Some("2.0"));

    let json = library.document("meta.json").unwrap();
    assert_eq!(json.metadata.format, Format::Json);
    assert_eq!(json.metadata.title.as_deref(), Some("JSON Title"));
    assert_eq!(json.metadata.version.as_deref(), Some("1.2"));

    assert!(library.document("sub/nested.md").is_some());
    assert!(library.document(".hidden.txt").is_none());
    assert!(library.document("profile.json").is_none());
    assert!(library.skipped().iter().any(|entry| entry.relative_path == "ignored.bin" && entry.reason == SkipReason::UnsupportedFormat));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn search_is_token_based_case_insensitive_and_bounded() {
    let root = temp_dir("search");
    write_text(&root, "orbit.md", "orbit propagation");
    write_text(&root, "odm.md", "orbit determination");
    write_text(&root, "attitude.md", "attitude propagation");
    write_text(&root, "cjk.md", "标准 文档 检索");
    let library = Library::mount(&root).unwrap();

    let hits = library.search("orbit", 10);
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|hit| hit.snippet.contains("orbit")));

    let hits = library.search("PROPAGATION", 10);
    assert_eq!(hits.len(), 2);

    let hits = library.search("标", 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].relative_path, "cjk.md");

    let hits = library.search("标准", 10);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].score >= 2);

    assert!(library.search("", 10).is_empty());
    assert!(library.search("missing-token", 10).is_empty());
    assert!(library.search("orbit", 0).is_empty());
    assert_eq!(library.search("orbit", 1).len(), 1);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_path_escape_and_unknown_paths() {
    let root = temp_dir("paths");
    write_text(&root, "docs/a.txt", "a");
    write_text(&root, "b.txt", "b");
    let library = Library::mount(&root).unwrap();

    assert!(library.document("docs/a.txt").is_some());
    assert!(library.document("docs/../b.txt").is_none());
    assert!(library.document("../b.txt").is_none());
    assert!(library.document("/etc/passwd").is_none());
    assert!(library.document("C:/Windows/win.ini").is_none());
    assert!(library.document("").is_none());
    assert!(library.citation("docs/a.txt", None).is_some());
    assert!(library.citation("../b.txt", None).is_none());

    assert!(library.citation("docs/a.txt", Some(7)).is_none());
    let citation = library.citation("docs/a.txt", None).unwrap();
    assert_eq!(citation.relative_path, "docs/a.txt");
    assert_eq!(citation.page, None);
    assert_eq!(citation.sha256_hex.len(), 64);
    assert!(!citation.license.is_redistributable());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn enforces_file_size_limit() {
    let root = temp_dir("size");
    write_text(&root, "small.txt", "1234");
    write_text(&root, "large.txt", "12345");
    let limits = Limits { max_file_bytes: 4, ..Limits::default() };
    let library = Library::mount_with_limits(&root, limits).unwrap();

    assert_eq!(library.stats().documents, 1);
    assert!(library.document("small.txt").is_some());
    assert!(library.document("large.txt").is_none());
    assert!(
        library
            .skipped()
            .iter()
            .any(|entry| { entry.relative_path == "large.txt" && matches!(entry.reason, SkipReason::FileTooLarge { size: 5, limit: 4 }) })
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn enforces_entry_limit() {
    let root = temp_dir("entries");
    write_text(&root, "a.txt", "a");
    write_text(&root, "b.txt", "b");
    let limits = Limits { max_entries: 1, ..Limits::default() };
    assert!(matches!(Library::mount_with_limits(&root, limits), Err(LibraryError::LimitExceeded { .. })));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn enforces_depth_limit() {
    let root = temp_dir("depth");
    write_text(&root, "top.txt", "top");
    write_text(&root, "a/b.txt", "nested");
    write_text(&root, "a/b/c.txt", "too deep");
    let limits = Limits { max_depth: 1, ..Limits::default() };
    let library = Library::mount_with_limits(&root, limits).unwrap();

    assert!(library.document("top.txt").is_some());
    assert!(library.document("a/b.txt").is_some());
    assert!(library.document("a/b/c.txt").is_none());
    assert!(library.skipped().iter().any(|entry| matches!(entry.reason, SkipReason::DepthLimit { limit: 1 })));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn skips_invalid_utf8_and_duplicate_content() {
    let root = temp_dir("invalid");
    write(&root, "bad.txt", &[0xff, 0xfe, 0x00]);
    write_text(&root, "one.txt", "same content");
    write_text(&root, "two.txt", "same content");
    let library = Library::mount(&root).unwrap();

    assert_eq!(library.stats().documents, 1);
    assert!(library.document("one.txt").is_some() || library.document("two.txt").is_some());
    assert!(library.skipped().iter().any(|entry| entry.reason == SkipReason::InvalidTextEncoding));
    assert!(library.skipped().iter().any(|entry| matches!(entry.reason, SkipReason::Duplicate { .. })));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn lookup_by_sha256_works() {
    let root = temp_dir("hash");
    write_text(&root, "a.txt", "hello");
    let library = Library::mount(&root).unwrap();
    let doc = library.document("a.txt").unwrap();
    let hex = doc.metadata.sha256_hex();
    assert_eq!(library.document_by_sha256(&hex).unwrap().metadata.relative_path, "a.txt");
    assert!(library.document_by_sha256("00").is_none());
    assert!(library.document_by_sha256(&"z".repeat(64)).is_none());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn mount_requires_a_directory_and_existing_root() {
    let root = temp_dir("mount");
    let file = root.join("file.txt");
    fs::write(&file, "x").unwrap();
    assert!(matches!(Library::mount(&file), Err(LibraryError::NotDirectory { .. })));
    assert!(matches!(Library::mount(root.join("missing")), Err(LibraryError::Io { .. })));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn mount_does_not_modify_sources() {
    let root = temp_dir("readonly");
    write_text(&root, "a.txt", "content");
    let before = fs::read(root.join("a.txt")).unwrap();
    let library = Library::mount(&root).unwrap();
    assert!(library.document("a.txt").is_some());
    let after = fs::read(root.join("a.txt")).unwrap();
    assert_eq!(before, after);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn symlinks_are_skipped() {
    let root = temp_dir("symlink");
    write_text(&root, "real.txt", "real");
    let link = root.join("link.txt");
    let target = root.join("real.txt");
    if make_file_symlink(&target, &link) {
        let library = Library::mount(&root).unwrap();
        assert!(library.document("real.txt").is_some());
        assert!(library.skipped().iter().any(|entry| entry.relative_path == "link.txt" && entry.reason == SkipReason::Symlink));
    }
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
fn make_file_symlink(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(windows)]
fn make_file_symlink(target: &Path, link: &Path) -> bool {
    std::os::windows::fs::symlink_file(target, link).is_ok()
}

#[cfg(not(any(unix, windows)))]
fn make_file_symlink(_target: &Path, _link: &Path) -> bool {
    false
}

fn minimal_pdf(text: &str) -> Vec<u8> {
    let escaped = text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
    let content = format!("BT /F1 18 Tf 72 720 Td ({escaped}) Tj ET\n");
    pdf_with_content(&content)
}

fn pdf_with_content(content: &str) -> Vec<u8> {
    let objects = vec![
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string(),
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string(),
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n"
            .to_string(),
        "4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_string(),
        format!("5 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n", content.len()),
    ];
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::new();
    for object in &objects {
        offsets.push(out.len());
        out.extend_from_slice(object.as_bytes());
    }
    let xref_at = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

#[test]
fn extracts_pdf_text_metadata_and_search() {
    let root = temp_dir("pdf");
    write(&root, "standard.pdf", &minimal_pdf("Orbit Data Message 502.0-B-3"));
    let library = Library::mount(&root).unwrap();
    let document = library.document("standard.pdf").unwrap();
    assert_eq!(document.metadata.format, Format::Pdf);
    assert_eq!(document.metadata.pages, Some(1));
    assert_eq!(document.metadata.sha256_hex().len(), 64);
    assert!(document.metadata.size_bytes > 0);
    assert!(document.metadata.title.as_deref().unwrap_or("").contains("Orbit Data Message"));
    assert!(document.text().contains("Orbit Data Message"));

    let hits = library.search("Orbit", 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].relative_path, "standard.pdf");
    assert!(library.citation("standard.pdf", Some(0)).is_none());
    assert!(library.citation("standard.pdf", Some(2)).is_none());
    let citation = library.citation("standard.pdf", Some(1)).unwrap();
    assert_eq!(citation.page, Some(1));
    assert_eq!(citation.sha256_hex.len(), 64);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn pdf_without_text_layer_is_skipped() {
    let root = temp_dir("pdf-empty");
    write(&root, "scan.pdf", &pdf_with_content(""));
    let library = Library::mount(&root).unwrap();
    assert_eq!(library.stats().documents, 0);
    assert!(library.skipped().iter().any(|entry| entry.relative_path == "scan.pdf" && entry.reason == SkipReason::PdfNoTextLayer));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn pdf_page_and_text_limits_are_enforced() {
    let root = temp_dir("pdf-limits");
    write(&root, "standard.pdf", &minimal_pdf("Orbit Data Message"));
    let pages = Limits { max_pdf_pages: 0, ..Limits::default() };
    let library = Library::mount_with_limits(&root, pages).unwrap();
    assert!(library.skipped().iter().any(|entry| matches!(entry.reason, SkipReason::PdfTooManyPages { .. })));

    let text = Limits { max_text_bytes: 4, ..Limits::default() };
    let library = Library::mount_with_limits(&root, text).unwrap();
    assert!(library.skipped().iter().any(|entry| matches!(entry.reason, SkipReason::PdfTextTooLarge { .. })));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn malformed_pdf_is_skipped_without_panicking() {
    let root = temp_dir("pdf-broken");
    write(&root, "broken.pdf", b"%PDF-1.4\nthis is not a real pdf\n");
    let library = Library::mount(&root).unwrap();
    assert_eq!(library.stats().documents, 0);
    assert!(library.skipped().iter().any(|entry| {
        entry.relative_path == "broken.pdf" && matches!(entry.reason, SkipReason::PdfExtractFailed { .. } | SkipReason::PdfNoTextLayer)
    }));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn empty_directory_mounts_with_empty_index() {
    let root = temp_dir("empty");
    let library = Library::mount(&root).unwrap();
    assert!(library.documents().is_empty());
    assert!(library.skipped().is_empty());
    assert_eq!(library.stats(), LibraryStats { documents: 0, skipped: 0, terms: 0 });
    let _ = fs::remove_dir_all(&root);
}
