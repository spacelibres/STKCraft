//! M0 end-to-end smoke test: the binary can render a sample scenario to a PNG without a GUI.

use std::process::Command;

#[test]
fn screenshot_writes_a_png() {
    let __trace = stkcraft_trace::begin("apps::stkcraft::tests::m0_smoke::screenshot_writes_a_png", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
