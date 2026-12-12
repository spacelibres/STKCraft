//! Integration-style unit tests for the library skeleton.

use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_dir(tag: &str) -> PathBuf {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::temp_dir", || stkcraft_trace::json!({"tag":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("stkcraft-standards-{}-{}-{}", std::process::id(), serial, tag));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn write(root: &Path, relative: &str, bytes: &[u8]) {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::write", || stkcraft_trace::json!({"root":"redacted", "relative":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn write_text(root: &Path, relative: &str, text: &str) {
    let __trace = stkcraft_trace::begin(
        "crates::standards::src::tests::write_text",
        || stkcraft_trace::json!({"root":"redacted", "relative":"redacted", "text":"redacted"}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        write(root, relative, text.as_bytes());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn scans_supported_formats_and_extracts_metadata() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::scans_supported_formats_and_extracts_metadata", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn search_is_token_based_case_insensitive_and_bounded() {
    let __trace =
        stkcraft_trace::begin("crates::standards::src::tests::search_is_token_based_case_insensitive_and_bounded", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn rejects_path_escape_and_unknown_paths() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::rejects_path_escape_and_unknown_paths", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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

        let citation = library.citation("docs/a.txt", Some(7)).unwrap();
        assert_eq!(citation.relative_path, "docs/a.txt");
        assert_eq!(citation.page, Some(7));
        assert_eq!(citation.sha256_hex.len(), 64);
        assert!(!citation.license.is_redistributable());

        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn enforces_file_size_limit() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::enforces_file_size_limit", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn enforces_entry_limit() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::enforces_entry_limit", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_dir("entries");
        write_text(&root, "a.txt", "a");
        write_text(&root, "b.txt", "b");
        let limits = Limits { max_entries: 1, ..Limits::default() };
        assert!(matches!(Library::mount_with_limits(&root, limits), Err(LibraryError::LimitExceeded { .. })));
        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn enforces_depth_limit() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::enforces_depth_limit", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn skips_invalid_utf8_and_duplicate_content() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::skips_invalid_utf8_and_duplicate_content", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn lookup_by_sha256_works() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::lookup_by_sha256_works", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_dir("hash");
        write_text(&root, "a.txt", "hello");
        let library = Library::mount(&root).unwrap();
        let doc = library.document("a.txt").unwrap();
        let hex = doc.metadata.sha256_hex();
        assert_eq!(library.document_by_sha256(&hex).unwrap().metadata.relative_path, "a.txt");
        assert!(library.document_by_sha256("00").is_none());
        assert!(library.document_by_sha256(&"z".repeat(64)).is_none());
        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn mount_requires_a_directory_and_existing_root() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::mount_requires_a_directory_and_existing_root", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_dir("mount");
        let file = root.join("file.txt");
        fs::write(&file, "x").unwrap();
        assert!(matches!(Library::mount(&file), Err(LibraryError::NotDirectory { .. })));
        assert!(matches!(Library::mount(root.join("missing")), Err(LibraryError::Io { .. })));
        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn mount_does_not_modify_sources() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::mount_does_not_modify_sources", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_dir("readonly");
        write_text(&root, "a.txt", "content");
        let before = fs::read(root.join("a.txt")).unwrap();
        let library = Library::mount(&root).unwrap();
        assert!(library.document("a.txt").is_some());
        let after = fs::read(root.join("a.txt")).unwrap();
        assert_eq!(before, after);
        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn symlinks_are_skipped() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::symlinks_are_skipped", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[cfg(unix)]
fn make_file_symlink(target: &Path, link: &Path) -> bool {
    let __trace =
        stkcraft_trace::begin("crates::standards::src::tests::make_file_symlink", || stkcraft_trace::json!({"target":"redacted", "link":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || std::os::unix::fs::symlink(target, link).is_ok())();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"value":__result}));
    __result
}

#[cfg(windows)]
fn make_file_symlink(target: &Path, link: &Path) -> bool {
    let __trace =
        stkcraft_trace::begin("crates::standards::src::tests::make_file_symlink", || stkcraft_trace::json!({"target":"redacted", "link":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || std::os::windows::fs::symlink_file(target, link).is_ok())();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"value":__result}));
    __result
}

#[cfg(not(any(unix, windows)))]
fn make_file_symlink(_target: &Path, _link: &Path) -> bool {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::make_file_symlink", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || false)();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"value":__result}));
    __result
}

fn minimal_pdf(text: &str) -> Vec<u8> {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::minimal_pdf", || stkcraft_trace::json!({"text":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let escaped = text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
        let content = format!("BT /F1 18 Tf 72 720 Td ({escaped}) Tj ET\n");
        pdf_with_content(&content)
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

fn pdf_with_content(content: &str) -> Vec<u8> {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::pdf_with_content", || stkcraft_trace::json!({"content":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

#[test]
fn extracts_pdf_text_metadata_and_search() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::extracts_pdf_text_metadata_and_search", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
        let citation = library.citation("standard.pdf", Some(2)).unwrap();
        assert_eq!(citation.page, Some(2));
        assert_eq!(citation.sha256_hex.len(), 64);

        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn pdf_without_text_layer_is_skipped() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::pdf_without_text_layer_is_skipped", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_dir("pdf-empty");
        write(&root, "scan.pdf", &pdf_with_content(""));
        let library = Library::mount(&root).unwrap();
        assert_eq!(library.stats().documents, 0);
        assert!(library.skipped().iter().any(|entry| entry.relative_path == "scan.pdf" && entry.reason == SkipReason::PdfNoTextLayer));
        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn pdf_page_and_text_limits_are_enforced() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::pdf_page_and_text_limits_are_enforced", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_dir("pdf-limits");
        write(&root, "standard.pdf", &minimal_pdf("Orbit Data Message"));
        let pages = Limits { max_pdf_pages: 0, ..Limits::default() };
        let library = Library::mount_with_limits(&root, pages).unwrap();
        assert!(library.skipped().iter().any(|entry| matches!(entry.reason, SkipReason::PdfTooManyPages { .. })));

        let text = Limits { max_text_bytes: 4, ..Limits::default() };
        let library = Library::mount_with_limits(&root, text).unwrap();
        assert!(library.skipped().iter().any(|entry| matches!(entry.reason, SkipReason::PdfTextTooLarge { .. })));
        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn malformed_pdf_is_skipped_without_panicking() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::malformed_pdf_is_skipped_without_panicking", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_dir("pdf-broken");
        write(&root, "broken.pdf", b"%PDF-1.4\nthis is not a real pdf\n");
        let library = Library::mount(&root).unwrap();
        assert_eq!(library.stats().documents, 0);
        assert!(library.skipped().iter().any(|entry| {
            entry.relative_path == "broken.pdf" && matches!(entry.reason, SkipReason::PdfExtractFailed { .. } | SkipReason::PdfNoTextLayer)
        }));
        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn empty_directory_mounts_with_empty_index() {
    let __trace = stkcraft_trace::begin("crates::standards::src::tests::empty_directory_mounts_with_empty_index", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_dir("empty");
        let library = Library::mount(&root).unwrap();
        assert!(library.documents().is_empty());
        assert!(library.skipped().is_empty());
        assert_eq!(library.stats(), LibraryStats { documents: 0, skipped: 0, terms: 0 });
        let _ = fs::remove_dir_all(&root);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
