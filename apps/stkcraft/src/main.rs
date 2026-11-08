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
    body: Option<String>,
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
    if let Some(path) = args.screenshot {
        let scenario = engine.scenario.clone().unwrap_or_else(Scenario::sample);
        let scene = build_scene(&scenario, 0.0, args.width, args.height);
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
    if let Some(zoom) = args.zoom {
        app.set_zoom(zoom);
    }
    if let Some(body) = args.body.as_deref() {
        app.set_central_body(match body.to_ascii_lowercase().as_str() {
            "moon" => stkcraft_render::CentralBody::Moon,
            "sun" => stkcraft_render::CentralBody::Sun,
            _ => stkcraft_render::CentralBody::Earth,
        });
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
