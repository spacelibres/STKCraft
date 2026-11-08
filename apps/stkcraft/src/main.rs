use std::path::PathBuf;

mod icon;
use std::sync::{Arc, Mutex};

use clap::Parser;
use stkcraft_automation::start;
use stkcraft_engine::Engine;
use stkcraft_render::{build_scene, render_png};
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
    /// Explore a catalog system/body/category without changing the mission.
    #[arg(long)]
    explore: Option<String>,
    #[arg(long)]
    minutes: Option<f64>,
    #[arg(long)]
    zoom: Option<f32>,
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
    if args.sample {
        engine.execute("scenario.sample", &serde_json::Value::Null)?;
    } else if args.demo {
        engine.execute("scenario.demo", &serde_json::Value::Null)?;
    }
    if let Some(minutes) = args.minutes {
        engine.minutes = minutes;
    }
    if let Some(dir) = &args.kernels {
        load_kernels(&mut engine, dir)?;
    }
    if let Some(path) = args.screenshot {
        let scenario = engine.scenario.clone().unwrap_or_else(Scenario::sample);
        let scene = if let Some(focus) = args.explore.as_deref() {
            let tai = stkcraft_ui_egui::display_tai(&engine);
            let positions = engine
                .execute("kernel.bodies", &serde_json::json!({"et": stkcraft_time::spk_et_from_tai(tai)?}))
                .ok()
                .and_then(|value| {
                    value.get("bodies").and_then(serde_json::Value::as_array).map(|bodies| stkcraft_ui_egui::spice_positions_from_bodies(bodies))
                })
                .unwrap_or_default();
            let catalog = stkcraft_render::universe_catalog::UniverseCatalog::build(engine.scenario.as_ref(), tai, &positions);
            if catalog.get(focus).is_none() && !matches!(focus, "spacecraft" | "artificial-satellites" | "comets") {
                anyhow::bail!("unknown exploration target: {focus}");
            }
            stkcraft_render::universe::build_universe_scene(&catalog, focus, stkcraft_render::Camera::default(), args.width, args.height)
        } else {
            build_scene(&scenario, engine.minutes, args.width, args.height)
        };
        render_png(&scene, args.width, args.height, &path)?;
        println!("wrote {}", path.display());
        return Ok(());
    }
    let shared = Arc::new(Mutex::new(engine));
    if let Some(port) = args.control {
        let server = start(shared.clone(), port)?;
        println!("control channel on 127.0.0.1:{} token {}", server.port, server.token_path.display());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_min_inner_size([1100.0, 700.0]).with_icon(icon::icon()),
        ..Default::default()
    };
    let mut app = StkApp::new(shared);
    if let Some(body) = args.body.as_deref() {
        app.set_central_body(match body.to_ascii_lowercase().as_str() {
            "moon" => stkcraft_render::CentralBody::Moon,
            "sun" => stkcraft_render::CentralBody::Sun,
            _ => stkcraft_render::CentralBody::Earth,
        });
    }
    if let Some(focus) = args.explore.as_deref() {
        app.set_explorer_focus(focus);
    }
    if let Some(zoom) = args.zoom {
        app.set_zoom(zoom);
    }
    if let Some(path) = args.ui_screenshot {
        app.set_ui_screenshot(path);
    }
    eframe::run_native(
        "STKCraft",
        options,
        Box::new(move |cc| {
            install_appearance(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    Ok(())
}

/// Load every SPK kernel (.bsp) in a directory, in deterministic filename order.
fn load_kernels(engine: &mut Engine, dir: &std::path::Path) -> anyhow::Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|error| anyhow::anyhow!("--kernels {}: {error}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_file() && path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("bsp")))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(anyhow::anyhow!("--kernels {}: no .bsp files found", dir.display()));
    }
    let et = stkcraft_time::spk_et_from_tai(stkcraft_ui_egui::display_tai(engine))?;
    let mut loaded = 0usize;
    for path in &paths {
        // Validate in a scratch engine first: one malformed SPK would otherwise make every
        // kernel.bodies query fail once it is in the shared engine (there is no kernel.unload).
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
        return Err(anyhow::anyhow!("--kernels {}: no usable SPK kernel loaded", dir.display()));
    }
    println!("loaded {loaded} SPK kernel(s) from {}", dir.display());
    Ok(())
}
