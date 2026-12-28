//! The interactive OEM import path (menu or palette) after the file is chosen. The OEM is
//! synthetic and written by the test; no standard example is copied.

use crate::*;
use std::sync::{Arc, Mutex};
use stkcraft_engine::Engine;
use stkcraft_time::{Epoch, TimeSpan};

fn stamp(epoch: Epoch, seconds: i64) -> String {
    let at = epoch.checked_add(TimeSpan::from_nanoseconds(i128::from(seconds) * 1_000_000_000)).unwrap();
    at.to_utc().unwrap().format("%Y-%m-%dT%H:%M:%S%.3f").to_string()
}

#[test]
fn importing_an_oem_after_choosing_the_file_adds_the_satellite_or_reports_the_refusal() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &serde_json::json!({})).unwrap();
    let epoch = engine.scenario.as_ref().unwrap().epoch;
    let text = format!(
        "CCSDS_OEM_VERS = 3.0\nCREATION_DATE = {start}\nORIGINATOR = SYNTHETIC\nMETA_START\nOBJECT_NAME = UI-OEM\nOBJECT_ID = UNKNOWN\nCENTER_NAME = EARTH\nREF_FRAME = ICRF\nTIME_SYSTEM = UTC\nSTART_TIME = {start}\nSTOP_TIME = {stop}\nINTERPOLATION = LINEAR\nINTERPOLATION_DEGREE = 1\nMETA_STOP\n{start} 7000 0 0 0 7.5 0\n{stop} 7000 450 0 0 7.5 0\n",
        start = stamp(epoch, 0),
        stop = stamp(epoch, 60)
    );
    let dir = std::env::temp_dir().join(format!("stkcraft-ui-oem-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ui.oem");
    std::fs::write(&path, &text).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    app.import_oem_path(&path);
    assert!(app.status.contains("OEM imported") && app.status.contains("UI-OEM"), "{}", app.status);
    assert!(shared.lock().unwrap().scenario.as_ref().unwrap().satellite("UI-OEM").is_ok());
    std::fs::write(&path, text.replace("INTERPOLATION = LINEAR\nINTERPOLATION_DEGREE = 1\n", "")).unwrap();
    app.import_oem_path(&path);
    assert!(app.status.contains("exact samples only"), "{}", app.status);
    app.language = Language::ZhHans;
    app.import_oem_path(&path);
    assert!(app.status.contains(app.language.t("Segments without interpolation support exact samples only.")), "{}", app.status);
    app.language = Language::En;
    app.import_oem_path(&dir.join("missing.oem"));
    assert!(app.status.contains("OEM import failed"), "{}", app.status);
    let _ = std::fs::remove_dir_all(&dir);
}
