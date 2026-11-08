//! End-to-end checks that keep the checked-in docs catalog in sync with the registry.

use std::path::Path;

use stkcraft_mathlib::formulas::registry;
use stkcraft_mathlib::gate::{DOCS_PATH, check_docs};

#[test]
fn checked_in_mathlib_docs_are_in_sync() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("mathlib crate has a workspace root");
    let document = std::fs::read_to_string(root.join(DOCS_PATH)).expect("docs/mathlib.md must exist");
    let registry = registry().expect("catalog must validate");
    check_docs(&registry, &document).expect("docs/mathlib.md must match the registry; run cargo xtask mathlib --write-docs");
}
