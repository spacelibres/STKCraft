//! M0 end-to-end smoke test: the binary can render a sample scenario to a PNG without a GUI.

use std::process::Command;

#[test]
fn screenshot_writes_a_png() {
    let mut path = std::env::temp_dir();
    path.push(format!("stkcraft-m0-{}.png", std::process::id()));
    let status = Command::new(env!("CARGO_BIN_EXE_stkcraft"))
        .args(["--sample", "--screenshot"])
        .arg(&path)
        .args(["--width", "640", "--height", "400"])
        .status();
    assert!(status.map(|s| s.success()).unwrap_or(false), "stkcraft --screenshot failed");
    let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let _ = std::fs::remove_file(&path);
    assert!(len > 1_000, "screenshot is unexpectedly small: {len} bytes");
}

#[test]
#[ignore = "requires the external NAIF DE440s and LSK files"]
fn screenshot_rejects_kernel_alias_before_rendering() {
    use std::fs;
    let originals = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
    let root = std::env::temp_dir().join(format!("stkcraft-screenshot-guard-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    // Use disposable copies only. Never link an output to the user's source.
    let files = ["de440s.bsp", "naif0012.tls"];
    for file in files {
        fs::copy(originals.join(file), root.join(file)).unwrap();
    }
    let alias = root.join("alias.png");
    fs::hard_link(root.join(files[0]), &alias).unwrap();
    let output =
        Command::new(env!("CARGO_BIN_EXE_stkcraft")).args(["--demo", "--kernels"]).arg(&root).arg("--screenshot").arg(&alias).output().unwrap();
    let preserved = fs::read(&alias).unwrap() == fs::read(originals.join(files[0])).unwrap();
    fs::remove_file(alias).unwrap();
    for file in files {
        fs::remove_file(root.join(file)).unwrap();
    }
    fs::remove_dir(root).unwrap();
    assert!(preserved);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("output would overwrite a loaded kernel"));
}
