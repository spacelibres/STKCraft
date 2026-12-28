//! End-to-end checks that keep the checked-in docs catalog in sync with the registry.

use std::path::Path;

use stkcraft_mathlib::formulas::registry;
use stkcraft_mathlib::gate::{CATALOG_DOCUMENTS, check_catalog_document};

#[test]
fn checked_in_mathlib_docs_are_in_sync() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("mathlib crate has a workspace root");
    let registry = registry().expect("catalog must validate");
    for (file, language) in CATALOG_DOCUMENTS {
        let document = std::fs::read_to_string(root.join(file)).expect("catalog document must exist");
        check_catalog_document(&registry, &document, language).unwrap_or_else(|e| panic!("{file} {e}"));
    }
}
