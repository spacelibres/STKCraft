use std::path::PathBuf;

use std::sync::{Arc, Mutex};

use clap::Parser;
use stkcraft_automation::start;
use stkcraft_engine::{Engine, engine_tai};
use stkcraft_render::universe::{self, Camera3d, WorldSnapshot};
use stkcraft_scenario::Scenario;
use stkcraft_ui_egui::{StkApp, install_appearance};

#[derive(Parser, Debug)]
#[command(name = "stkcraft", version, about = "STKCraft — space mission analysis (M0 vertical slice)")]
struct Args {
    #[arg(long)]
    sample: bool,
    #[arg(long)]
    demo: bool,
    #[arg(long)]
    kernels: Option<PathBuf>,
    #[arg(long)]
    body: Option<String>,
    #[arg(long)]
    minutes: Option<f64>,
    #[arg(long)]
    zoom: Option<f32>,
    #[arg(long)]
    yaw: Option<f32>,
    #[arg(long)]
    pitch: Option<f32>,
    #[arg(long)]
    control: Option<u16>,
    #[arg(long)]
    screenshot: Option<PathBuf>,
    #[arg(long)]
    ui_screenshot: Option<PathBuf>,
    #[arg(long, default_value_t = 1280)]
    width: u32,
    #[arg(long, default_value_t = 800)]
    height: u32,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let mut engine = Engine::new();
    engine.set_ai_http_factory(stkcraft_ai::http_provider);
    if args.sample {
        engine.execute("scenario.sample", &serde_json::Value::Null)?;
    } else if args.demo {
        engine.execute("scenario.demo", &serde_json::Value::Null)?;
    }
    if let Some(minutes) = args.minutes {
        engine.minutes = minutes;
    }
    if let Some(dir) = &args.kernels {
        load_kernels(&mut engine, dir, args.body.as_deref())?;
    }
    if let Some(path) = args.screenshot {
        let scenario = engine.scenario.clone().unwrap_or_else(Scenario::sample);
        let focus = args.body.as_deref().unwrap_or("earth").to_ascii_lowercase();
        let host = if focus == "solar-system" { "sun" } else { focus.as_str() };
        let mut hosts = vec![host];
        if let Some(parent) = stkcraft_render::BodyCatalog::get(host).and_then(|body| body.parent) {
            hosts.push(parent);
        }
        let options = stkcraft_ui_egui::universe_scene_options_with_tracks(&mut engine, None, &hosts)?;
        let world = if engine.scenario.is_some() {
            WorldSnapshot::build_with_resolvers(
                &scenario,
                engine.minutes,
                &options,
                &|name, frame, minutes| engine.mission_state(name, frame, minutes),
                &|body, minutes| engine.mission_host_position(body, minutes),
            )?
        } else {
            WorldSnapshot::build_with_resolvers(
                &scenario,
                engine.minutes,
                &options,
                &|name, frame, t| scenario.object_state(name, frame, t),
                &|body, t| scenario.body_origin_icrf(body, t),
            )?
        };
        let mut camera = Camera3d::default();
        if let Some(body) = &args.body {
            camera.focus(&body.to_ascii_lowercase(), &world)?;
        }
        if let Some(zoom) = args.zoom.filter(|zoom| zoom.is_finite()) {
            camera.distance_km /= f64::from(zoom.clamp(1e-4, 1e2));
        }
        if let Some(yaw) = args.yaw.filter(|yaw| yaw.is_finite()) {
            camera.yaw = f64::from(yaw);
        }
        if let Some(pitch) = args.pitch.filter(|pitch| pitch.is_finite()) {
            camera.pitch = f64::from(pitch).clamp(-1.45, 1.45);
        }
        universe::render_png(&world, &camera, args.width, args.height, None, &path)?;
        println!("wrote {}", path.display());
        return Ok(());
    }
    let shared = Arc::new(Mutex::new(engine));
    if let Some(port) = args.control {
        let server = start(shared.clone(), port)?;
        println!("control channel on 127.0.0.1:{} token {}", server.port, server.token_path.display());
    }
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_min_inner_size([1100.0, 700.0]);
    if let Some(icon) = stkcraft_ui_egui::application_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let mut app = StkApp::new(shared);
    if let Some(body) = args.body.as_deref() {
        app.set_focus(body);
    }
    if let Some(zoom) = args.zoom {
        app.set_zoom(zoom);
    }
    if args.yaw.is_some() || args.pitch.is_some() {
        app.set_camera_angles(args.yaw.unwrap_or(0.6), args.pitch.unwrap_or(0.35));
    }
    if let Some(path) = args.ui_screenshot {
        app.set_ui_screenshot(path);
    }
    eframe::run_native(
        "STKCraft",
        options,
        Box::new(move |cc| {
            install_appearance(&cc.egui_ctx);
            app.attach_gpu(cc.wgpu_render_state.clone());
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    Ok(())
}

/// Load every SPK kernel (.bsp) in a directory, in deterministic filename order.
fn load_kernels(engine: &mut Engine, dir: &std::path::Path, selected: Option<&str>) -> anyhow::Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|error| anyhow::anyhow!("--kernels {}: {error}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_file() && path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("bsp")))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(anyhow::anyhow!("--kernels {}: no .bsp files found", dir.display()));
    }
    let system = selected.unwrap_or("earth").to_ascii_lowercase();
    let matches_system = |path: &std::path::Path| {
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("").to_ascii_lowercase();
        match system.as_str() {
            "jupiter" | "io" | "europa" | "ganymede" | "callisto" | "amalthea" | "himalia" => name.contains("jup"),
            "saturn" | "titan" | "enceladus" | "mimas" | "tethys" | "dione" | "rhea" | "iapetus" | "hyperion" => name.contains("sat"),
            "mars" => name.contains("mar"),
            "uranus" | "miranda" | "ariel" | "umbriel" | "titania" | "oberon" => name.contains("ura"),
            "neptune" | "pluto" | "triton" | "charon" => name.contains("nep"),
            "moon" | "earth" | "sun" | "mercury" | "venus" => name.contains("de440") || name.contains("de441") || name.contains("moon"),
            _ => name.contains("de440") || name.contains("de441"),
        }
    };
    let selected_paths: Vec<PathBuf> = paths.iter().filter(|path| matches_system(path)).cloned().collect();
    let fallback_paths: Vec<PathBuf> = paths
        .iter()
        .filter(|path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("").to_ascii_lowercase();
            name.contains("de440") || name.contains("de441")
        })
        .cloned()
        .collect();
    // System-specific kernels may not contain every planetary connection needed to
    // resolve a complete geocentric scene. Load the planetary base alongside them.
    let mut candidates = fallback_paths;
    for path in selected_paths {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    }
    let et = stkcraft_render::universe::et_from_tai(engine_tai(engine))?;
    let mut loaded = 0usize;
    for path in &candidates {
        // Validate in a scratch engine first: one malformed SPK would otherwise make every
        // kernel.bodies/trajectory query fail once it is in the shared engine (no kernel.unload).
        let valid = {
            let mut probe = Engine::new();
            probe.execute("kernel.load", &serde_json::json!({"path": path.to_string_lossy()})).is_ok()
                && probe
                    .execute("kernel.bodies", &serde_json::json!({"et": et}))
                    .ok()
                    .and_then(|value| value.get("bodies").and_then(|bodies| bodies.as_array()).map(|bodies| !bodies.is_empty()))
                    .unwrap_or(false)
        };
        if !valid {
            eprintln!("skipped SPK kernel {}: kernel.bodies validation failed", path.display());
            continue;
        }
        match engine.execute("kernel.load", &serde_json::json!({"path": path.to_string_lossy()})) {
            Ok(_) => {
                loaded += 1;
                println!("loaded SPK kernel {}", path.display());
            }
            Err(error) => eprintln!("skipped SPK kernel {}: {error}", path.display()),
        }
    }
    if loaded == 0 {
        return Err(anyhow::anyhow!("--kernels {}: no usable SPK kernel for {}", dir.display(), selected.unwrap_or("earth")));
    }
    println!("loaded {loaded} SPK kernel(s) for {} from {}", selected.unwrap_or("earth"), dir.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires external NASA DE440s and SAT441 kernels"]
    fn saturn_kernel_selection_keeps_the_planetary_base() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").canonicalize().unwrap();
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &serde_json::Value::Null).unwrap();
        load_kernels(&mut engine, &root, Some("saturn")).unwrap();
        let listed = engine.execute("kernel.list", &serde_json::Value::Null).unwrap().to_string();
        assert!(listed.contains("sat441.bsp"), "{listed}");
        assert!(listed.contains("de440s.bsp"), "{listed}");
        let states = engine.scene_states().unwrap();
        for id in ["sun", "earth", "saturn", "titan"] {
            assert!(states.body_positions.contains_key(id), "missing kernel state for {id}");
        }
    }
}
