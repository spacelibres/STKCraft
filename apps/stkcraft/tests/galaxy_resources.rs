use std::process::Command;

#[test]
fn galaxy_image_is_loaded_from_the_external_user_resource_directory() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft::tests::galaxy_resources::galaxy_image_is_loaded_from_the_external_user_resource_directory", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = std::env::temp_dir().join(format!("stkcraft-galaxy-resource-{}", std::process::id()));
        let assets = root.join("assets");
        let user = assets.join("user");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(assets.join("shaders")).unwrap();
        let shader = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/shaders/universe.wgsl");
        std::fs::copy(shader, assets.join("shaders/universe.wgsl")).unwrap();
        let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([120, 180, 220, 255]));
        image.save(user.join("milky_way.png")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_stkcraft"))
            .current_dir(&root)
            .env("STKCRAFT_ASSETS_DIR", &assets)
            .args(["--sample", "--body", "milky-way", "--width", "320", "--height", "200", "--screenshot"])
            .arg(root.join("galaxy.png"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(root.join("galaxy.png").is_file());
        std::fs::remove_file(user.join("milky_way.png")).unwrap();
        image.save(root.join("milky_way.png")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_stkcraft"))
            .current_dir(&root)
            .env("STKCRAFT_ASSETS_DIR", &assets)
            .args(["--sample", "--body", "milky-way", "--width", "320", "--height", "200", "--screenshot"])
            .arg(root.join("legacy.png"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "a root-level legacy image must not be loaded");
        std::fs::remove_dir_all(&root).unwrap();
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
