//! The scene PNG export resolves states from the same verified mission snapshot as the view.
use super::*;
#[cfg(not(target_arch = "wasm32"))]
use sha2::Digest;
#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(not(target_arch = "wasm32"))]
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
#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn window_capture_checks_live_sources_and_bounds_before_writing() {
    let (engine, pck) = engine_with_probe("window-guard");
    let snapshot = std::fs::read(&pck).unwrap();
    let path = pck.with_extension("png");
    let engine = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&engine));
    let image = egui::ColorImage::filled([2, 3], Color32::WHITE);
    let sink = Arc::new(TraceCapture::default());
    let _trace = stkcraft_trace::install(sink.clone());
    let receipt = app.set_ui_screenshot(path.clone());
    // The alias is created after requesting the capture, before the callback.
    std::fs::hard_link(&pck, &path).unwrap();
    let request = app.ui_screenshot.take().unwrap();
    request.finish(&engine, &image, Some((4, 6)));
    assert_eq!(receipt.try_recv().unwrap(), Err("screenshot output failed source verification"));
    assert_eq!(std::fs::read(&pck).unwrap(), snapshot);
    std::fs::remove_file(&path).unwrap();
    let receipt = app.set_ui_screenshot(path.clone());
    app.ui_screenshot.take().unwrap().finish(&engine, &image, Some((u32::MAX, u32::MAX)));
    assert_eq!(receipt.try_recv().unwrap(), Err("invalid screenshot dimensions"));
    assert!(!path.exists());
    let receipt = app.set_ui_screenshot(path.clone());
    app.ui_screenshot.take().unwrap().finish(&engine, &image, Some((4, 6)));
    assert_eq!(receipt.try_recv().unwrap(), Ok(()));
    assert_eq!(image::image_dimensions(&path).unwrap(), (4, 6));
    let records = sink.0.lock().unwrap();
    let values: Vec<_> = records.iter().filter(|record| record["function"] == "ui::WindowCapture::finish").collect();
    assert_eq!(values.len(), 3);
    assert!(values.iter().all(|record| !record.to_string().contains("window-guard")));
    assert_eq!(values[0]["output"]["written"], false);
    assert_eq!(values[2]["output"]["written"], true);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(pck).unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
fn export_records(sink: &TraceCapture) -> Vec<serde_json::Value> {
    sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::export_png_to").cloned().collect()
}

#[cfg(not(target_arch = "wasm32"))]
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
        let guard = shared.lock().unwrap();
        let engine: &Engine = &guard;
        let mission = app.gm_validation.mission(engine).snapshot().expect("a current verified snapshot");
        let options = app.view_scene_options(engine, Some(&mission));
        assert!(options.orbit_periods_minutes.contains_key("Probe"), "the export takes the snapshot's orbit periods");
        let world = app.export_world(engine, Some(&mission), engine.scenario.as_ref().unwrap(), &options).unwrap();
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
    // Each export builds its scene options from its own verified snapshot: Probe has a period and
    // a GM source next to the two TLE satellites.
    assert!(scene_option_records(&sink).is_empty(), "the export reads no scene states of its own");
    let scene_records = view_input_records(&sink);
    assert_eq!(scene_records.len(), 3, "one view scene-input build per export: {scene_records:?}");
    for record in &scene_records {
        assert_eq!(record["input"]["gm_source"], "verified", "{record}");
        assert_eq!(record["output"]["gm_bindings"], 1, "{record}");
        assert_eq!(record["output"]["periods"], 3, "{record}");
    }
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
    assert_eq!(records[0]["input"]["eop_source"], "zero_default", "the export trace names the EOP class");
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
    let lines = prioritized_scene_notes(Language::En, &notices, &["sun", "jupiter"], "zero_default", None, &notes, "solar-system");
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(
        lines[0].starts_with("Bodies hidden: loaded kernels describe these bodies but have no state at this epoch: mars / mars, phobos / mars"),
        "{lines:?}"
    );
    assert!(lines[1].starts_with("Body hidden: analytic coordinates cannot be combined"), "{lines:?}");
    assert_eq!(lines[2], ZERO_EOP_LABEL, "the zero-EOP line follows the hidden bodies");
    assert_eq!(lines[3], "Analytic ephemeris, accuracy unverified: sun, jupiter");
    assert_eq!(lines[4], "first note");
    assert!(focus_notice(&notices, "phobos").is_some_and(|notice| notice.reason() == "kernel_state_unavailable"));
    assert!(scene_notice_text(Language::En, &notices[1]).contains("(phobos; mars)"));
    let many: Vec<&'static str> = stkcraft_ephem::BodyCatalog::all().iter().map(|body| body.id).take(20).collect();
    let label = export_scene_labels(Language::En, &many, "", None).into_iter().next().unwrap();
    assert!(label.ends_with("Additional analytic bodies: 8"), "{label}");
    assert!(export_scene_labels(Language::En, &[], "", None).into_iter().next().is_none());
    let zh = export_scene_labels(Language::ZhHans, &["sun"], "", None).into_iter().next().unwrap();
    assert!(zh.starts_with("解析星历（精度未验证）"), "{zh}");
}

#[cfg(not(target_arch = "wasm32"))]
fn view_input_records(sink: &TraceCapture) -> Vec<serde_json::Value> {
    sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::view_scene_inputs").cloned().collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn scene_option_records(sink: &TraceCapture) -> Vec<serde_json::Value> {
    sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::universe_scene_options").cloned().collect()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn scene_orbit_data_come_from_the_snapshot_or_the_tle_only_rule() {
    let (engine, pck) = engine_with_probe("scene-options");
    let validated = engine.prepare_gm_validation().unwrap().validate();
    let mission = engine.mission_snapshot_from_validation(&validated).unwrap();
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    let plain = universe_scene_options(&engine, None, None).unwrap();
    let verified = universe_scene_options(&engine, None, Some(&mission)).unwrap();
    let no_scenario = universe_scene_options(&Engine::new(), None, None).unwrap();
    drop(trace);
    // Without a verified snapshot: the TLE-only interactive rule and no GM sources.
    assert_eq!(plain.orbit_periods_minutes, engine.interactive_orbit_periods());
    assert!(plain.orbit_periods_minutes.contains_key("ISS (ZARYA)"), "TLE periods stay available");
    assert!(!plain.orbit_periods_minutes.contains_key("Probe"), "no unverified element period");
    assert!(plain.orbit_gm_sources.is_empty());
    // With one: exactly the snapshot's periods and GM sources.
    assert_eq!(verified.orbit_periods_minutes, mission.orbit_periods());
    assert_eq!(verified.orbit_gm_sources, mission.orbit_gm_bindings());
    assert!(verified.orbit_periods_minutes.contains_key("Probe") && verified.orbit_gm_sources.contains_key("Probe"));
    assert_eq!(verified.body_positions.len(), plain.body_positions.len(), "scene bodies do not depend on the GM source");
    assert!(no_scenario.orbit_periods_minutes.is_empty() && no_scenario.orbit_gm_sources.is_empty() && no_scenario.body_positions.is_empty());
    let records = scene_option_records(&sink);
    assert_eq!(records.len(), 3, "{records:?}");
    assert_eq!(records[0]["input"]["gm_source"], "none");
    assert_eq!(records[0]["input"]["time_scale"], "TAI");
    assert_eq!(records[0]["output"]["periods"], plain.orbit_periods_minutes.len());
    assert_eq!(records[0]["output"]["gm_bindings"], 0);
    assert_eq!(records[1]["input"]["gm_source"], "verified");
    assert_eq!(records[1]["output"]["periods"], verified.orbit_periods_minutes.len());
    assert_eq!(records[1]["output"]["gm_bindings"], 1);
    assert_eq!(records[2]["input"]["has_scenario"], false);
    let path = pck.display().to_string();
    for record in &records {
        let text = record.to_string();
        assert!(!text.contains("Probe") && !text.contains("ISS") && !text.contains(&path), "name or path in trace: {text}");
    }
    drop(mission);
    std::fs::remove_file(pck).unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn view_keeps_tle_tracks_and_adds_element_tracks_only_once_verified() {
    let (engine, pck) = engine_with_probe("view-tracks");
    let validated = engine.prepare_gm_validation().unwrap().validate();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let has_path = |world: &WorldSnapshot, id: &str| world.paths.iter().any(|path| path.object_id.as_deref() == Some(id));
    {
        let guard = shared.lock().unwrap();
        let before = app.world_for_view(&guard).unwrap();
        assert!(has_path(&before, "ISS (ZARYA)"), "TLE track before verification");
        assert!(!has_path(&before, "Probe"), "no element track before verification");
    }
    app.gm_validation.publish_for_test(validated);
    {
        let guard = shared.lock().unwrap();
        let after = app.world_for_view(&guard).unwrap();
        assert!(has_path(&after, "ISS (ZARYA)") && has_path(&after, "Probe"), "both tracks once verified");
    }
    std::fs::remove_file(pck).unwrap();
}

/// One SPK type 9 segment (two records on the line p + v * ET) of `target` about `center`, J2000.
#[cfg(not(target_arch = "wasm32"))]
fn spk_edge(target: i32, center: i32, position: [f64; 3], velocity: [f64; 3]) -> Vec<u8> {
    const SPAN: f64 = 1.0e9;
    fn i32_at(bytes: &mut [u8], offset: usize, value: i32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn f64_at(bytes: &mut [u8], offset: usize, value: f64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    let mut bytes = vec![0u8; 1024 * 9];
    bytes[..8].copy_from_slice(b"DAF/SPK ");
    i32_at(&mut bytes, 8, 2);
    i32_at(&mut bytes, 12, 6);
    i32_at(&mut bytes, 76, 2);
    f64_at(&mut bytes, 1024, 0.0);
    f64_at(&mut bytes, 1032, 0.0);
    f64_at(&mut bytes, 1040, 1.0);
    let summary = 1048;
    f64_at(&mut bytes, summary, -SPAN);
    f64_at(&mut bytes, summary + 8, SPAN);
    for (offset, value) in [(16, target), (20, center), (24, 1), (28, 9), (32, 1025), (36, 1040)] {
        i32_at(&mut bytes, summary + offset, value);
    }
    let data = 8192;
    let mut word = data;
    for time in [-SPAN, SPAN] {
        let at = |axis: usize| position[axis] + velocity[axis] * time;
        for value in [at(0), at(1), at(2), velocity[0], velocity[1], velocity[2]] {
            f64_at(&mut bytes, word, value);
            word += 8;
        }
    }
    // NAIF type 9 layout after the states: the epochs, the degree (1) and N (2).
    for value in [-SPAN, SPAN, 1.0, 2.0] {
        f64_at(&mut bytes, word, value);
        word += 8;
    }
    bytes
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn map_export_and_view_label_an_analytic_sun_beside_kernel_bodies() {
    let dir = std::env::temp_dir().join(format!("stkcraft-map-sun-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    crate::time_fixture::load(&mut engine);
    // Earth-Moon barycentre about the SSB, Earth and Moon about the barycentre; no SPK describes the Sun.
    for (target, center, position, velocity) in [
        (3, 0, [-26_543_210.0, 132_876_540.0, 57_612_300.0], [-29.71, -5.03, -2.18]),
        (399, 3, [-4_671.2, 1_203.8, 520.6], [-0.0121, -0.0105, -0.0040]),
        (301, 3, [379_560.4, -97_830.1, -42_310.7], [0.985, 0.851, 0.325]),
    ] {
        let bytes = spk_edge(target, center, position, velocity);
        let path = dir.join(format!("edge_{target}_{center}.bsp"));
        std::fs::write(&path, &bytes).unwrap();
        engine.execute("kernel.load", &json!({"path": path, "sha256": format!("{:x}", sha2::Sha256::digest(&bytes))})).unwrap();
    }
    let states = engine.scene_states().unwrap();
    assert!(states.body_positions.contains_key("moon") && !states.body_positions.contains_key("sun"));
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    app.view = View::Map;
    // The interactive map takes the same SPICE scene inputs as the 3D view.
    app.spice_positions = states.body_positions.clone();
    app.spice_kernel_unavailable = states.kernel_unavailable.clone();
    app.spice_et = states.epoch_et;
    {
        let guard = shared.lock().unwrap();
        let options = app.view_scene_options(&guard, None);
        assert_eq!(options.body_positions, states.body_positions);
        assert_eq!(options.kernel_unavailable_bodies, states.kernel_unavailable);
        assert_eq!(options.epoch_et, states.epoch_et);
    }
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    let path = dir.join("map.png");
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    let plain_shared = Arc::new(Mutex::new({
        let mut plain = Engine::new();
        plain.execute("scenario.sample", &Default::default()).unwrap();
        plain
    }));
    let mut plain = StkApp::new(Arc::clone(&plain_shared));
    plain.language = Language::En;
    plain.view = View::Map;
    plain.export_png_to(&dir.join("plain.png").to_string_lossy(), 320, 200);
    drop(trace);
    assert!(app.status.starts_with("Exported"), "{}", app.status);
    assert!(plain.status.starts_with("Exported"), "{}", plain.status);
    assert!(path.exists());
    let records = export_records(&sink);
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(records[0]["input"]["view"], View::Map.trace_name());
    assert_eq!(records[0]["output"]["analytic_bodies"], json!(["sun"]), "the map lists its own analytic Sun, not the 3D world's bodies");
    assert_eq!(records[1]["output"]["analytic_bodies"], json!([]), "without kernel bodies nothing is labelled");
    assert_private(&sink, &dir.display().to_string());
    std::fs::remove_dir_all(dir).unwrap();
}

/// The GUI session's commands (panels, an in-process control channel) use the one background
/// verification the cache publishes: element states are pending until it lands, equal the
/// synchronous result afterwards, and are withdrawn again when the user re-verifies.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gui_commands_share_the_published_background_verification() {
    const PENDING: &str = "pending background PCK verification";
    let (mut engine, pck) = engine_with_probe("shared");
    let state_params = json!({"name":"Probe", "frame":"icrf", "minutes": engine.minutes});
    let synchronous = engine.execute("object.state", &state_params).expect("headless sessions verify synchronously");
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let report = json!({"kind":"orbit", "target":"Probe", "fromMinutes":0.0, "toMinutes":1.0, "format":"csv"});
    {
        let mut guard = shared.lock().unwrap();
        let refused = guard.execute("object.state", &state_params).unwrap_err().to_string();
        assert!(refused.contains(PENDING), "the GUI enables the published policy: {refused}");
        assert!(guard.execute("report.generate", &report).unwrap_err().to_string().contains(PENDING));
        assert!(guard.execute("object.state", &json!({"name":"ISS (ZARYA)", "frame":"icrf"})).is_ok(), "TLE states need no GM");
    }
    let ctx = egui::Context::default();
    for _ in 0..400 {
        app.gm_validation.update(&mut shared.lock().unwrap(), &ctx);
        if app.gm_validation.snapshot().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(app.gm_validation.snapshot().is_some(), "background verification finished: {:?}", app.gm_validation.status);
    {
        let mut guard = shared.lock().unwrap();
        let published = guard.execute("object.state", &state_params).expect("published verification");
        for axis in ["x", "y", "z"] {
            let delta = published[axis].as_f64().unwrap() - synchronous[axis].as_f64().unwrap();
            assert!(delta.abs() < 1e-9, "{axis}: {published} vs {synchronous}");
        }
        assert!(guard.execute("report.generate", &report).is_ok(), "the report panel uses the same verification");
    }
    app.gm_validation.invalidate();
    app.gm_validation.update(&mut shared.lock().unwrap(), &ctx);
    let withdrawn = shared.lock().unwrap().execute("object.state", &state_params).unwrap_err().to_string();
    assert!(withdrawn.contains(PENDING), "re-verification withdraws the published result: {withdrawn}");
    let _ = std::fs::remove_file(pck);
}

/// The view, the map and the PNG export take one set of scene inputs: the view's cached kernel
/// positions, unavailable list, ET and trajectories. The export refreshes them for the current
/// epoch before writing, so it never pairs fresh states with a stale cache.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn export_takes_the_view_scene_inputs_refreshed_for_the_current_epoch() {
    let dir = std::env::temp_dir().join(format!("stkcraft-view-inputs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    crate::time_fixture::load(&mut engine);
    for (target, center, position, velocity) in [
        (3, 0, [-26_543_210.0, 132_876_540.0, 57_612_300.0], [-29.71, -5.03, -2.18]),
        (399, 3, [-4_671.2, 1_203.8, 520.6], [-0.0121, -0.0105, -0.0040]),
        (301, 3, [379_560.4, -97_830.1, -42_310.7], [0.985, 0.851, 0.325]),
    ] {
        let bytes = spk_edge(target, center, position, velocity);
        let path = dir.join(format!("edge_{target}_{center}.bsp"));
        std::fs::write(&path, &bytes).unwrap();
        engine.execute("kernel.load", &json!({"path": path, "sha256": format!("{:x}", sha2::Sha256::digest(&bytes))})).unwrap();
    }
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    app.view = View::Map;
    assert_eq!(app.scene_inputs_gate(&shared.lock().unwrap()), Err("stale"), "nothing cached yet");
    app.refresh_spice_positions();
    {
        let guard = shared.lock().unwrap();
        assert_eq!(app.scene_inputs_gate(&guard), Ok(()));
        let states = guard.scene_states().unwrap();
        let inputs = app.view_scene_inputs(&guard, None);
        assert!(inputs.body_positions.contains_key("moon"));
        assert_eq!(inputs.body_positions, states.body_positions);
        assert_eq!(inputs.kernel_unavailable_bodies, states.kernel_unavailable);
        assert_eq!(inputs.epoch_et, states.epoch_et);
        assert_eq!(inputs.orbit_periods_minutes, guard.interactive_orbit_periods());
        let map = app.view_scene_options(&guard, None);
        assert_eq!(map.body_positions, inputs.body_positions);
        assert_eq!(map.kernel_unavailable_bodies, inputs.kernel_unavailable_bodies);
        assert_eq!(map.epoch_et, inputs.epoch_et);
        assert_eq!(map.orbit_periods_minutes, inputs.orbit_periods_minutes);
        assert_eq!(map.map_body.as_deref(), Some("earth"));
        assert!(map.label_avoidance);
    }
    // Time moves without a frame: the cache is stale until the export refreshes it.
    shared.lock().unwrap().minutes += 30.0;
    assert_eq!(app.scene_inputs_gate(&shared.lock().unwrap()), Err("stale"));
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    let path = dir.join("map.png");
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    drop(trace);
    assert!(app.status.starts_with("Exported"), "{}", app.status);
    {
        let guard = shared.lock().unwrap();
        assert_eq!(app.scene_inputs_gate(&guard), Ok(()), "the export refreshed the view inputs");
        assert_eq!(app.spice_positions, guard.scene_states().unwrap().body_positions);
    }
    let gates: Vec<serde_json::Value> =
        sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::scene_inputs_gate").cloned().collect();
    assert_eq!(gates.len(), 1, "{gates:?}");
    assert_eq!(gates[0]["output"]["class"], "current");
    let inputs = view_input_records(&sink);
    assert_eq!(inputs.len(), 1, "{inputs:?}");
    assert_eq!(inputs[0]["output"]["body_count"], app.spice_positions.len());
    assert!(scene_option_records(&sink).is_empty(), "the export reads no scene states of its own");
    // A failed refresh refuses the export class by class.
    app.spice_error = Some("kernel failure".into());
    assert_eq!(app.scene_inputs_gate(&shared.lock().unwrap()), Err("kernel_error"));
    assert_private(&sink, &dir.display().to_string());
    std::fs::remove_dir_all(dir).unwrap();
}

/// `view_scene_inputs` carries every cached input of the view, so the views, the map and the
/// export cannot drop the trajectories or the unplaceable-body list on their own.
#[test]
fn view_scene_inputs_carry_every_cached_input() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.spice_positions = [("moon".to_string(), stkcraft_math::Vec3::new(1.0, 2.0, 3.0))].into();
    app.spice_kernel_unavailable = ["titan".to_string()].into();
    app.spice_et = Some(12.5);
    app.body_trajectories = vec![stkcraft_ephem::trajectory::BodyTrajectories {
        host_id: "earth".into(),
        epoch_et: 12.5,
        trajectories: Vec::new(),
        unavailable: Vec::new(),
    }];
    let guard = shared.lock().unwrap();
    let inputs = app.view_scene_inputs(&guard, None);
    assert_eq!(inputs.body_positions, app.spice_positions);
    assert_eq!(inputs.kernel_unavailable_bodies, app.spice_kernel_unavailable);
    assert_eq!(inputs.epoch_et, Some(12.5));
    assert_eq!(inputs.body_trajectories, app.body_trajectories);
    assert_eq!(inputs.orbit_periods_minutes, guard.interactive_orbit_periods());
    assert!(inputs.orbit_gm_sources.is_empty());
    let map = app.view_scene_options(&guard, None);
    assert_eq!(map.kernel_unavailable_bodies, inputs.kernel_unavailable_bodies);
    assert_eq!(map.body_trajectories, inputs.body_trajectories);
}

fn trace_records(sink: &TraceCapture, function: &str) -> Vec<serde_json::Value> {
    sink.0.lock().unwrap().iter().filter(|record| record["function"] == function).cloned().collect()
}

#[test]
fn panel_analysis_traces_cancellation_request_before_ack_and_stale_output_separately() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &json!({})).unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.report_kind = "object".into();
    let sink = Arc::new(TraceCapture::default());
    let _guard = stkcraft_trace::install(sink.clone());
    let complete = |app: &mut StkApp| {
        let ctx = egui::Context::default();
        for _ in 0..2_000 {
            // Like the actual UI, each frame gets a fresh trace budget.
            let _frame = stkcraft_trace::install(sink.clone());
            app.poll_analysis(&ctx);
            if app.panel_analysis.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("analysis worker did not finish");
    };
    app.generate_report();
    app.run_command("ui.analysis.cancel");
    app.run_command("ui.analysis.cancel");
    complete(&mut app);
    app.run_command("ui.analysis.cancel");
    let commands = trace_records(&sink, "ui::run_command");
    assert_eq!(commands.len(), 3);
    assert_eq!(commands[0]["output"]["outcome"], "cancellation_requested");
    assert_eq!(commands[1]["output"]["outcome"], "already_requested");
    assert_eq!(commands[2]["output"]["outcome"], "idle");
    let path = std::env::temp_dir().join(format!("PRIVATE-PATH-{}.txt", std::process::id()));
    std::fs::write(&path, "keep").unwrap();
    app.report_save_path = path.to_string_lossy().into_owned();
    app.save_report();
    app.report_save_path = "PRIVATE-EDITOR".into();
    complete(&mut app);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep");
    std::fs::remove_file(path).unwrap();
    let polls = trace_records(&sink, "ui::poll_analysis");
    for expected in ["cancelled", "stale"] {
        assert!(polls.iter().any(|record| record["error"] == expected && record["output"]["published"] == false));
    }
    for record in sink.0.lock().unwrap().iter() {
        let text = record.to_string();
        assert!(!text.contains("PRIVATE-PATH") && !text.contains("PRIVATE-EDITOR"));
    }
}

#[test]
fn panel_analysis_traces_completed_commands_and_errors_without_editor_text() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &json!({})).unwrap();
    engine.execute("scenario.set", &json!({"durationMinutes":10.0})).unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.language = Language::En;
    app.access_from = Some("Goldstone".into());
    let sink = Arc::new(TraceCapture::default());
    let _guard = stkcraft_trace::install(sink.clone());
    for name in ["ISS (ZARYA)", "PRIVATE-OBJECT"] {
        app.access_to = Some(name.into());
        app.compute_access("Goldstone", name);
        crate::tests::finish_panel_analysis(&mut app);
        app.report_target = name.into();
        app.generate_report();
        crate::tests::finish_panel_analysis(&mut app);
    }
    assert!(app.access_run.is_none() && app.report_content.is_empty());
    assert!(app.report_status.starts_with("Report failed:"));
    for event in ["ui::finish_access", "ui::finish_report"] {
        let records = trace_records(&sink, event);
        assert_eq!(records.len(), 2, "{event}");
        assert!(records[0]["output"]["kernel_set"].is_string());
        assert!(records[1]["error"] != false && !records[1]["error"].is_null());
        for record in records {
            let text = record.to_string();
            assert!(!text.contains("Goldstone") && !text.contains("ZARYA") && !text.contains("PRIVATE-OBJECT"));
        }
    }
}

#[test]
fn mission_pair_report_preview_expires_after_an_external_edit_and_traces_no_names() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &json!({})).unwrap();
    engine.execute("scenario.set", &json!({"durationMinutes":360.0})).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.access_from = Some("Goldstone".into());
    app.access_to = Some("ISS (ZARYA)".into());
    app.report_kind = "access".into();
    let ctx = egui::Context::default();
    let paint = |app: &mut StkApp| {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw_report(ui));
        output.textures_delta.clear();
    };
    let sink = Arc::new(TraceCapture::default());
    let _guard = stkcraft_trace::install(sink.clone());
    app.compute_access("Goldstone", "ISS (ZARYA)");
    crate::tests::finish_panel_analysis(&mut app);
    app.generate_report();
    crate::tests::finish_panel_analysis(&mut app);
    paint(&mut app);
    assert!(app.report_content.contains("start_minutes"));
    shared.lock().unwrap().execute("scenario.demo", &json!({})).unwrap();
    paint(&mut app);
    assert!(app.report_content.is_empty());
    app.generate_report();
    crate::tests::finish_panel_analysis(&mut app);
    app.compute_access("Goldstone", "SECRET-NAME");
    crate::tests::finish_panel_analysis(&mut app);
    assert!(app.access_run.is_none());
    for name in ["ui::compute_access", "ui::draw_report", "ui::run_report", "ui::generate_report"] {
        let records = trace_records(&sink, name);
        assert_eq!(records.len(), 2, "{name}");
        assert_ne!(records[0]["output"], records[1]["output"]);
        for record in records {
            let text = record.to_string();
            assert!(!text.contains("Goldstone") && !text.contains("ZARYA") && !text.contains("SECRET-NAME"));
        }
    }
}

fn object_ids(world: &WorldSnapshot) -> std::collections::BTreeSet<String> {
    world.objects.iter().map(|object| object.id.clone()).collect()
}

#[test]
fn mission_identity_canvas_projects_a_visible_selection_without_cloning_the_scenario() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(shared.clone());
    app.view = View::Map;
    app.hidden.insert("ISS (ZARYA)".into());
    let ctx = egui::Context::default();
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    for (selection, drawn, error) in [("GPS BIIR-5", true, false), ("ISS (ZARYA)", false, false), ("PRIVATE-MISSING", false, true)] {
        app.selected = Some(selection.into());
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| app.draw_map_canvas(ui));
        output.textures_delta.clear();
        let records = trace_records(&sink, "ui::draw_map_canvas");
        let last = records.last().unwrap();
        assert_eq!(last["output"]["selection_drawn"], drawn);
        assert_eq!(last["error"], error);
        assert!(!last.to_string().contains(selection));
    }
    let mut engine = shared.lock().unwrap();
    let visible = app.world_for_view(&engine).unwrap();
    assert!(object_ids(&visible).contains("GPS BIIR-5"));
    engine.minutes = f64::NAN;
    assert!(app.world_for_view(&engine).is_err());
    drop(trace);
    let records = trace_records(&sink, "ui::world_for_view");
    assert_eq!(records[0]["error"], false);
    assert_eq!(records[1]["error"], true);
    assert!(trace_records(&sink, "scenario::Scenario::clone").is_empty());
}

/// The PNG export draws exactly the objects the view shows: a satellite hidden in the sidebar, and
/// the sensors on or aimed at it, are absent from the exported 3D world and map as from the view,
/// and come back once shown again.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn export_leaves_out_objects_hidden_in_the_view() {
    const HIDDEN: &str = "ISS (ZARYA)";
    const KEPT: &str = "GPS BIIR-5";
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    let scenario = engine.scenario.as_mut().unwrap();
    scenario.add_sensor("Attached", HIDDEN, 10.0, 0.0, 45.0, None).unwrap();
    scenario
        .add_sensor_with_fov(
            "Tracking",
            KEPT,
            stkcraft_scenario::SensorFov::Cone { half_angle_deg: 10.0 },
            stkcraft_scenario::Boresight::Tracking { target: HIDDEN.into() },
            Some([1, 2, 3]),
        )
        .unwrap();
    let removed = engine.scenario.clone().unwrap().remove_object(HIDDEN).unwrap().len();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    app.language = Language::En;
    app.hidden.insert(HIDDEN.to_string());
    app.hidden.insert("NOT-AN-OBJECT".to_string());
    app.hidden.insert("ALSO-NOT-AN-OBJECT".to_string());
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    {
        let guard = shared.lock().unwrap();
        let engine: &Engine = &guard;
        let full = engine.scenario.as_ref().unwrap();
        let options = app.view_scene_options(engine, None);
        assert!(full.object(HIDDEN).is_some());
        assert_eq!(options.hidden_objects.len(), removed);
        let exported = app.export_world(engine, None, full, &options).unwrap();
        let viewed = app.world_for_view(engine).unwrap();
        assert_eq!(object_ids(&exported), object_ids(&viewed), "the export draws the view's objects");
        assert!(object_ids(&exported).contains(KEPT));
        assert!(!exported.paths.iter().any(|path| path.color == [1, 2, 3]));
        let map = app.export_map_scene(engine, None, full, &options, (640, 320));
        assert!(map.labels.iter().any(|label| label.text == KEPT));
        for name in [HIDDEN, "Attached", "Tracking"] {
            assert!(options.hidden_objects.contains(name));
            assert!(!object_ids(&exported).contains(name));
            assert!(!map.labels.iter().any(|label| label.text.contains(name)), "hidden object labelled on the map export");
        }
    }
    let dir = std::env::temp_dir().join(format!("stkcraft-hidden-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for view in [View::Globe, View::Orbit2d, View::Map] {
        app.view = view;
        let path = dir.join(format!("{}.png", view.trace_name()));
        app.export_png_to(&path.to_string_lossy(), 320, 200);
        assert!(app.status.starts_with("Exported"), "{view:?}: {}", app.status);
        assert!(path.exists(), "{view:?}");
    }
    drop(trace);
    let records = trace_records(&sink, "ui::visible_scenario");
    assert!(!records.is_empty());
    for record in &records {
        assert_eq!(record["input"]["hidden"], 3);
        assert_eq!(record["output"]["removed"], removed, "{record}");
        assert_eq!(record["output"]["unknown_hidden"], 2, "{record}");
        let text = record.to_string();
        assert!(!text.contains("ISS") && !text.contains("NOT-AN-OBJECT"), "name in trace: {text}");
    }
    app.hidden.clear();
    {
        let guard = shared.lock().unwrap();
        let engine: &Engine = &guard;
        let full = engine.scenario.as_ref().unwrap();
        let options = app.view_scene_options(engine, None);
        assert!(options.hidden_objects.is_empty());
        let restored = app.export_world(engine, None, full, &options).unwrap();
        assert!(object_ids(&restored).contains(HIDDEN), "shown again");
        assert!(object_ids(&restored).contains("Attached"));
        assert!(object_ids(&restored).contains("Tracking"));
        assert!(restored.paths.iter().any(|path| path.color == [1, 2, 3]));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A hidden object does not gate the export either: a hidden unverified element satellite or a
/// hidden SPK satellite no longer blocks a picture that leaves it out; shown again, each refuses as
/// before without writing.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hidden_objects_do_not_block_the_export() {
    let dir = std::env::temp_dir().join(format!("stkcraft-hidden-gates-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let original = b"existing image contents";

    let (engine, pck) = engine_with_probe("hidden-gate");
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.language = Language::En;
    app.view = View::Map;
    let path = dir.join("elements.png");
    app.hidden.insert("Probe".to_string());
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    assert!(app.status.starts_with("Exported"), "a hidden unverified element satellite blocked the export: {}", app.status);
    std::fs::write(&path, original).unwrap();
    app.hidden.clear();
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    assert!(app.status.contains("Interactive element export unavailable pending background PCK verification"), "{}", app.status);
    assert!(std::fs::read(&path).unwrap() == original);

    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    engine.scenario.as_mut().unwrap().add_satellite_orbit("SPK-PROBE", BodyId::Earth, None, Some(42), None).unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.language = Language::En;
    let path = dir.join("spk.png");
    for view in [View::Globe, View::Map] {
        app.view = view;
        app.hidden.insert("SPK-PROBE".to_string());
        app.export_png_to(&path.to_string_lossy(), 320, 200);
        assert!(app.status.starts_with("Exported"), "{view:?}: a hidden SPK satellite blocked the export: {}", app.status);
        std::fs::write(&path, original).unwrap();
        app.hidden.clear();
        app.export_png_to(&path.to_string_lossy(), 320, 200);
        assert!(app.status.contains("SPK mission object export unavailable"), "{view:?}: {}", app.status);
        assert!(std::fs::read(&path).unwrap() == original, "{view:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
    let _ = std::fs::remove_file(pck);
}

/// An access line whose endpoint the user hid is left out of a 3D export, as the view cannot draw
/// it either, instead of failing the whole export; with both endpoints shown it is drawn.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn export_omits_an_access_line_to_a_hidden_endpoint() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Default::default()).unwrap();
    engine.scenario.as_mut().unwrap().add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
    let scenario = engine.scenario.as_ref().unwrap();
    let facility = scenario.facilities.first().unwrap().name.clone();
    let satellite = scenario.satellites.first().unwrap().name.clone();
    let minutes = engine.minutes;
    let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
    app.language = Language::En;
    app.view = View::Globe;
    app.access_from = Some(facility.clone());
    app.access_to = Some(satellite.clone());
    app.compute_access(&facility, &satellite);
    crate::tests::finish_panel_analysis(&mut app);
    app.access_run.as_mut().unwrap().overlay.windows = vec![(minutes - 1.0, minutes + 1.0)];
    assert!(app.access_overlay(&app.engine.lock().unwrap()).is_some_and(|access| access.active_at(minutes)));
    let dir = std::env::temp_dir().join(format!("stkcraft-hidden-access-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("globe.png");
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    app.hidden.insert(satellite.clone());
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    let hidden_status = app.status.clone();
    app.hidden.clear();
    app.export_png_to(&path.to_string_lossy(), 320, 200);
    drop(trace);
    assert!(hidden_status.starts_with("Exported") && hidden_status.ends_with("access line omitted: endpoint hidden"), "{hidden_status}");
    assert!(app.status.starts_with("Exported") && !app.status.contains("access line omitted"), "{}", app.status);
    let classes: Vec<String> = trace_records(&sink, "ui::export_access_overlay")
        .iter()
        .map(|record| record["output"]["class"].as_str().unwrap_or("error").to_string())
        .collect();
    assert_eq!(classes, ["endpoint_hidden", "drawn"]);
    for record in trace_records(&sink, "ui::export_access_overlay") {
        assert_eq!(record["input"]["active"], true);
        let text = record.to_string();
        assert!(!text.contains(&facility) && !text.contains(&satellite), "endpoint name in trace: {text}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Every view and export labels a scene built without EOP with one localized line, placed before
/// the analytic label; a scenario with EOP, or a scene without a scenario, gets no line.
#[test]
fn zero_eop_line_is_shown_only_for_the_zero_default() {
    let sink = Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let zero = export_scene_labels(Language::En, &["sun"], "zero_default", None);
    let provided = export_scene_labels(Language::En, &["sun"], "provided", None);
    let none = export_scene_labels(Language::En, &[], "", None);
    drop(guard);
    let analytic = "Analytic ephemeris, accuracy unverified: sun".to_string();
    assert_eq!(zero, vec![ZERO_EOP_LABEL.to_string(), analytic.clone()]);
    assert_eq!(provided, vec![analytic]);
    assert!(none.is_empty());
    assert!(export_scene_labels(Language::ZhHans, &[], "zero_default", None)[0].starts_with("EOP：零默认值"));
    let records: Vec<serde_json::Value> =
        sink.0.lock().unwrap().iter().filter(|record| record["function"] == "ui::eop_scene_label").cloned().collect();
    let classes: Vec<&str> = records.iter().map(|record| record["input"]["eop_source"].as_str().unwrap()).collect();
    assert_eq!(classes, ["zero_default", "provided", "none"]);
    let shown: Vec<bool> = records.iter().map(|record| record["output"]["shown"].as_bool().unwrap()).collect();
    assert_eq!(shown, [true, false, false]);
}

/// The map and 2D orbit PNG exports draw the zero-EOP line among their labels only while no EOP is
/// set; the export trace records whether it was drawn, never the text.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn map_and_orbit_exports_draw_the_zero_eop_line_only_without_eop() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &serde_json::Value::Null).unwrap();
    let shared = Arc::new(Mutex::new(engine));
    let mut app = StkApp::new(Arc::clone(&shared));
    let dir = std::env::temp_dir().join(format!("stkcraft-eop-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    for (index, view) in [View::Map, View::Orbit2d].into_iter().enumerate() {
        app.view = view;
        app.export_png_to(&dir.join(format!("zero-{index}.png")).to_string_lossy(), 320, 200);
    }
    shared.lock().unwrap().execute("eop.set", &serde_json::json!({"ut1MinusUtcS": -0.2, "xpArcsec": 0.1, "ypArcsec": 0.3})).unwrap();
    for (index, view) in [View::Map, View::Orbit2d].into_iter().enumerate() {
        app.view = view;
        app.export_png_to(&dir.join(format!("provided-{index}.png")).to_string_lossy(), 320, 200);
    }
    drop(trace);
    let records = export_records(&sink);
    assert_eq!(records.len(), 4, "{records:?}");
    assert!(records.iter().all(|record| record["output"]["outcome"] == "exported"), "{records:?}");
    let drawn: Vec<bool> = records.iter().map(|record| record["output"]["eop_line"].as_bool().unwrap()).collect();
    assert_eq!(drawn, [true, true, false, false]);
    let classes: Vec<&str> = records.iter().map(|record| record["input"]["eop_source"].as_str().unwrap()).collect();
    assert_eq!(classes, ["zero_default", "zero_default", "provided", "provided"]);
    assert_private(&sink, &dir.display().to_string());
    std::fs::remove_dir_all(dir).unwrap();
}

fn painted_map_notes(rect: egui::Rect, notes: &[String]) -> Vec<egui::Rect> {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 700.0))), ..Default::default() };
    let ctx = egui::Context::default();
    let mut boxes = Vec::new();
    let mut output = ctx.run_ui(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| boxes = crate::panels::paint_map_notes(ui.painter(), rect, notes));
    });
    output.textures_delta.clear();
    // Every drawn note is one text shape on one translucent backing rectangle at its returned box.
    let backings: Vec<egui::Rect> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape) if shape.fill.a() == 215 => Some(shape.rect),
            _ => None,
        })
        .collect();
    let texts = output.shapes.iter().filter(|clipped| matches!(clipped.shape, egui::Shape::Text(_))).count();
    assert_eq!(backings, boxes, "each note has a backing");
    assert_eq!(texts, boxes.len(), "one text per drawn note");
    boxes
}

/// The 2D map's notes wrap inside the canvas on a backing and stack by height, so a long note (an
/// OEM gap error) neither runs off the canvas nor sits bare on the map image; at most
/// `MAP_NOTE_LIMIT` are drawn and none passes the canvas bottom.
#[test]
fn map_notes_wrap_inside_the_canvas_on_a_backing_and_stop_at_the_bottom() {
    let long = "SECRET-SAT: invalid value: SECRET-SAT: no OEM data between segments from 2026-11-08T01:00:00.000Z to \
                2026-11-08T01:20:00.000Z (OEM coverage 2026-11-08T00:00:00.000Z to 2026-11-08T03:00:00.000Z)";
    let notes: Vec<String> = ["EOP: zero default", "SECRET-SAT: OEM ground track has gaps without data", long, "four", "five", "six"]
        .iter()
        .map(|note| note.to_string())
        .collect();
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    let canvas = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(400.0, 300.0));
    let boxes = painted_map_notes(canvas, &notes);
    assert_eq!(boxes.len(), crate::panels::MAP_NOTE_LIMIT);
    for backing in &boxes {
        assert!(canvas.contains_rect(*backing), "{backing:?} leaves {canvas:?}");
    }
    for pair in boxes.windows(2) {
        assert!(pair[0].bottom() < pair[1].top(), "notes overlap: {boxes:?}");
    }
    assert!(boxes[2].height() > 1.5 * boxes[0].height(), "the long note wraps: {boxes:?}");
    let short = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 60.0));
    let few = painted_map_notes(short, &notes);
    assert!(!few.is_empty() && few.len() < 3, "{few:?}");
    assert!(few.iter().all(|backing| short.contains_rect(*backing)), "{few:?}");
    drop(trace);
    let records = trace_records(&sink, "ui::paint_map_notes");
    assert_eq!(records.len(), 2);
    assert_eq!(
        (records[0]["input"]["notes"].as_u64(), records[0]["output"]["drawn"].as_u64(), records[0]["output"]["dropped"].as_u64()),
        (Some(6), Some(4), Some(2))
    );
    assert_eq!(records[1]["output"]["drawn"].as_u64(), Some(few.len() as u64));
    assert!(records.iter().all(|record| !record.to_string().contains("SECRET")), "{records:?}");
}
