use std::process::Command;
use stkcraft_ui_egui::Language;

#[test]
fn external_catalog_is_loaded_from_configured_assets() {
    if std::env::var_os("STKCRAFT_I18N_TEST_CHILD").is_some() {
        assert_eq!(Language::ZhHans.t("Play"), "external test value");
        return;
    }
    let root = std::env::temp_dir().join(format!("stkcraft-external-i18n-{}", std::process::id()));
    std::fs::create_dir_all(root.join("i18n")).unwrap();
    std::fs::write(root.join("i18n/zh.tsv"), "\tPlay\texternal test value\n").unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "external_catalog_is_loaded_from_configured_assets", "--nocapture"])
        .env("STKCRAFT_I18N_TEST_CHILD", "1")
        .env("STKCRAFT_ASSETS_DIR", &root)
        .output()
        .unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
}

#[test]
fn missing_external_catalog_is_reported_without_hidden_fallback_catalog() {
    if std::env::var_os("STKCRAFT_I18N_TEST_CHILD").is_some() {
        assert!(matches!(Language::ZhHans.catalog_status(), stkcraft_ui_egui::i18n::CatalogStatus::Unavailable(_)));
        assert_eq!(Language::ZhHans.t("Play"), "Play");
        return;
    }
    let root = std::env::temp_dir().join(format!("stkcraft-missing-i18n-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "missing_external_catalog_is_reported_without_hidden_fallback_catalog", "--nocapture"])
        .env("STKCRAFT_I18N_TEST_CHILD", "1")
        .env("STKCRAFT_ASSETS_DIR", &root)
        .output()
        .unwrap();
    std::fs::remove_dir(root).unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
}
