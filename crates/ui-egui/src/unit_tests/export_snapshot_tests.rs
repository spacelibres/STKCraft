//! The scene PNG export resolves states from the same verified mission snapshot as the view.
use super::*;
use sha2::Digest;
use stkcraft_scenario::{ElementFrame, Frame, OrbitElements};

#[derive(Default)]
struct TraceCapture(Mutex<Vec<serde_json::Value>>);

impl stkcraft_trace::Sink for TraceCapture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: serde_json::Value) {
        self.0.lock().unwrap().push(fields);
    }
}

fn elements(convention: DynamicalConvention, epoch: stkcraft_time::Epoch, semi_major_axis_km: f64) -> OrbitElements {
    OrbitElements {
        dynamical_convention: convention,
        epoch_tai: epoch,
        frame: ElementFrame::Icrf,
        semi_major_axis_km,
        eccentricity: 0.001,
        inclination_deg: 51.6,
        raan_deg: 10.0,
        arg_perigee_deg: 20.0,
        true_anomaly_deg: 30.0,
    }
}

/// Sample scenario plus an Earth element satellite `Probe` with a bound, verifiable Earth GM.
fn engine_with_probe(tag: &str) -> (Engine, std::path::PathBuf) {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    let scenario = engine.scenario.as_mut().unwrap();
    let epoch = scenario.epoch;
    scenario.add_satellite_orbit("Probe", BodyId::Earth, Some(elements(DynamicalConvention::GeocentricTtScaled, epoch, 7000.0)), None, None).unwrap();
    let pck = std::env::temp_dir().join(format!("stkcraft-export-gm-{tag}-{}.tpc", std::process::id()));
    let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
    std::fs::write(&pck, bytes).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399, "path":pck, "sha256":format!("{:x}", sha2::Sha256::digest(bytes)), "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    (engine, pck)
}

fn export_records(sink: &TraceCapture) -> Vec<serde_json::Value> {
    sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::export_png_to").cloned().collect()
}

fn assert_private(sink: &TraceCapture, path_fragment: &str) {
    for record in sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::export_png_to") {
        let text = record.to_string();
        assert!(!text.contains("Probe") && !text.contains(path_fragment), "name or path in export trace: {text}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn verified_element_scene_exports_from_the_snapshot() {
    let (engine, pck) = engine_with_probe("verified");
    let validated = engine.prepare_gm_validation().unwrap().validate();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    app.gm_validation.publish_for_test(validated);
    {
        let mut guard = shared.lock().unwrap();
        let base = universe_scene_options(&mut guard, None).unwrap();
        let engine: &Engine = &guard;
        let mission = app.gm_validation.mission(engine).snapshot().expect("a current verified snapshot");
        let options = app.export_options(base, Some(&mission));
        assert!(options.orbit_periods_minutes.contains_key("Probe"), "the export takes the snapshot's orbit periods");
        let world = app.export_world(engine, Some(&mission), &options).unwrap();
        let object = world.objects.iter().find(|object| object.id == "Probe").expect("Probe in the export world");
        let state = mission.mission_state("Probe", Frame::Icrf, engine.minutes).unwrap();
        assert!((object.position - state.position).norm() < 1e-9, "export state differs from the verified snapshot");
        assert!(world.paths.iter().any(|path| path.object_id.as_deref() == Some("Probe")), "verified element track is exported");
        let viewed = app.world_for_view(engine).unwrap();
        let shown = viewed.objects.iter().find(|object| object.id == "Probe").expect("Probe in the interactive view");
        assert!((shown.position - object.position).norm() < 1e-9, "export and view resolve different states");
    }
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    let dir = std::env::temp_dir().join(format!("stkcraft-verified-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for view in [View::Map, View::Orbit2d, View::Globe] {
        app.view = view;
        let path = dir.join(format!("{}.png", view.trace_name()));
        app.export_png_to(&path.to_string_lossy(), 320, 200);
        assert!(app.status.starts_with("Exported"), "{view:?}: {}", app.status);
        assert!(path.exists(), "{view:?} wrote no file");
    }
    drop(trace);
    let records = export_records(&sink);
    assert_eq!(records.len(), 3);
    for record in &records {
        assert_eq!(record["input"]["gm_source"], "verified");
        assert_eq!(record["input"]["element_satellites"], 1);
        assert_eq!(record["input"]["time_scale"], "TAI");
        assert_eq!(record["output"]["outcome"], "exported");
    }
    assert_private(&sink, &dir.display().to_string());
    std::fs::remove_dir_all(dir).unwrap();
    let _ = std::fs::remove_file(pck);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn missing_or_stale_verification_refuses_without_writing() {
    let (engine, pck) = engine_with_probe("stale");
    let validated = engine.prepare_gm_validation().unwrap().validate();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    let path = std::env::temp_dir().join(format!("stkcraft-stale-export-{}.png", std::process::id()));
    let original = b"existing image contents";
    std::fs::write(&path, original).unwrap();
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    app.view = View::Map;
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    assert!(app.status.contains("Interactive element export unavailable pending background PCK verification"), "{}", app.status);
    assert!(std::fs::read(&path).unwrap() == original);
    app.gm_validation.publish_for_test(validated);
    shared.lock().unwrap().scenario.as_mut().unwrap().gm_bindings[0].gm_bits = format!("{:016x}", 398_600.0_f64.to_bits());
    assert_eq!(app.gm_validation.mission(&shared.lock().unwrap()).class(), "stale");
    for view in [View::Map, View::Orbit2d, View::Globe] {
        app.view = view;
        app.export_png_to(&path.to_string_lossy(), 320, 200);
        assert!(std::fs::read(&path).unwrap() == original, "{view:?} overwrote an existing file");
        assert!(app.status.contains("Interactive element export unavailable pending background PCK verification"), "{view:?}: {}", app.status);
    }
    drop(trace);
    let records = export_records(&sink);
    assert_eq!(records.len(), 4);
    assert_eq!(records[0]["input"]["gm_source"], "none");
    assert!(records[1..].iter().all(|record| record["input"]["gm_source"] == "stale"));
    assert!(records.iter().all(|record| record["output"]["outcome"] == "refused_unverified_elements"));
    assert_private(&sink, &path.display().to_string());
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(pck);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn verified_snapshot_still_refuses_an_unresolvable_element() {
    let (mut engine, pck) = engine_with_probe("partial");
    let scenario = engine.scenario.as_mut().unwrap();
    let epoch = scenario.epoch;
    // Mars has no bound GM, so this satellite cannot resolve even from a verified snapshot.
    scenario
        .add_satellite_orbit("Probe-Mars", BodyId::Mars, Some(elements(DynamicalConvention::BarycentricTdbScaled, epoch, 4000.0)), None, None)
        .unwrap();
    let validated = engine.prepare_gm_validation().unwrap().validate();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    app.gm_validation.publish_for_test(validated);
    app.view = View::Map;
    let path = std::env::temp_dir().join(format!("stkcraft-partial-export-{}.png", std::process::id()));
    let original = b"existing image contents";
    std::fs::write(&path, original).unwrap();
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    drop(trace);
    assert!(std::fs::read(&path).unwrap() == original, "an unresolved element must refuse the export, not vanish from it");
    assert!(app.status.contains("Interactive element export unavailable pending background PCK verification"), "{}", app.status);
    let records = export_records(&sink);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["input"]["gm_source"], "verified");
    assert_eq!(records[0]["input"]["element_satellites"], 2);
    assert_eq!(records[0]["output"]["outcome"], "refused_unverified_elements");
    assert_private(&sink, &path.display().to_string());
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(pck);
}

#[test]
fn scene_status_lines_order_hidden_reasons_then_the_analytic_label() {
    use stkcraft_render::SceneNotice::{IncompatibleAnalyticBody, KernelStateUnavailable};
    let notices = [
        KernelStateUnavailable { body_id: "mars", kernel_body_id: "mars" },
        KernelStateUnavailable { body_id: "phobos", kernel_body_id: "mars" },
        IncompatibleAnalyticBody { body_id: "moon", kernel_parent_id: "earth" },
    ];
    let notes = vec!["first note".to_string()];
    let lines = prioritized_scene_notes(Language::En, &notices, &["sun", "jupiter"], &notes, "solar-system");
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(
        lines[0].starts_with("Bodies hidden: loaded kernels describe these bodies but have no state at this epoch: mars / mars, phobos / mars"),
        "{lines:?}"
    );
    assert!(lines[1].starts_with("Body hidden: analytic coordinates cannot be combined"), "{lines:?}");
    assert_eq!(lines[2], "Analytic ephemeris, accuracy unverified: sun, jupiter");
    assert_eq!(lines[3], "first note");
    assert!(focus_notice(&notices, "phobos").is_some_and(|notice| notice.reason() == "kernel_state_unavailable"));
    assert!(scene_notice_text(Language::En, &notices[1]).contains("(phobos; mars)"));
    let many: Vec<&'static str> = stkcraft_ephem::BodyCatalog::all().iter().map(|body| body.id).take(20).collect();
    let label = analytic_scene_label(Language::En, &many).unwrap();
    assert!(label.ends_with("Additional analytic bodies: 8"), "{label}");
    assert!(analytic_scene_label(Language::En, &[]).is_none());
    let zh = analytic_scene_label(Language::ZhHans, &["sun"]).unwrap();
    assert!(zh.starts_with("解析星历（精度未验证）"), "{zh}");
}
