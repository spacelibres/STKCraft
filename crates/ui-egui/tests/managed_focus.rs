//! Exercise the original public headless entry point against external NAIF files.
#![cfg(not(target_arch = "wasm32"))]

use std::{fs, path::Path};
use stkcraft_engine::Engine;
use stkcraft_ui_egui::load_focused_kernels;

#[test]
#[ignore = "requires local NAIF naif0012.tls"]
fn managed_focus_missing_spk_never_commits_the_time_source() {
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
    let root = std::env::temp_dir().join(format!("stkcraft-focus-partial-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::copy(original.join("naif0012.tls"), root.join("naif0012.tls")).unwrap();
    let mut e = Engine::new();
    let result = load_focused_kernels(&mut e, &root, "earth");
    fs::remove_file(root.join("naif0012.tls")).unwrap();
    fs::remove_dir(root).unwrap();
    assert!(result.unwrap_err().contains("de440s.bsp"));
    assert_eq!(e.kernel_generation(), 0);
    assert!(e.kernel_time_model().is_err());
}

#[test]
#[ignore = "requires local NAIF naif0012.tls and full DE440"]
fn managed_focus_same_path_requires_the_catalog_digest() {
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
    let root = std::env::temp_dir().join(format!("stkcraft-focus-conflict-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let wrong = root.join("de440s.bsp");
    fs::copy(original.join("naif0012.tls"), root.join("naif0012.tls")).unwrap();
    fs::copy(original.join("de440.bsp"), &wrong).unwrap();
    // The full DE440 digest comes from the pinned 2026-11-09 NAIF inventory.
    let mut e = Engine::new();
    e.execute(
        "kernel.load",
        &serde_json::json!({"path":wrong,"expectedKind":"spk","sha256":"a4ce9bf9b3282becc9f4b2ac3cebe03a2ae7599981aabd7265fd8482fff7c4b5"}),
    )
    .unwrap();
    let result = load_focused_kernels(&mut e, &root, "earth");
    let count = e.kernel_generation();
    drop(e);
    fs::remove_file(wrong).unwrap();
    fs::remove_file(root.join("naif0012.tls")).unwrap();
    fs::remove_dir(root).unwrap();
    assert!(result.is_err(), "full DE440 must not be accepted as DE440s");
    assert_eq!(count, 1);
}
