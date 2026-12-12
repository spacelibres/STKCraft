use std::process::Command;

#[test]
fn missing_external_shader_is_reported() {
    let __trace = stkcraft_trace::begin("apps::stkcraft::tests::external_shader::missing_external_shader_is_reported", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = std::env::temp_dir().join(format!("stkcraft-no-shader-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_stkcraft"))
            .args(["--sample", "--screenshot"])
            .arg(root.join("scene.png"))
            .env("STKCRAFT_ASSETS_DIR", &root)
            .output()
            .unwrap();
        std::fs::remove_dir(root).unwrap();
        assert!(!output.status.success(), "missing shader must fail rendering");
        assert!(String::from_utf8_lossy(&output.stderr).contains("shaders/universe.wgsl"), "{}", String::from_utf8_lossy(&output.stderr));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
