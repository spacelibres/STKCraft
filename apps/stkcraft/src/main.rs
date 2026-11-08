use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use clap::Parser;
use stkcraft_automation::start;
use stkcraft_engine::Engine;
use stkcraft_render::{build_scene, render_png};
use stkcraft_scenario::Scenario;
use stkcraft_ui_egui::StkApp;

#[derive(Parser, Debug)]
#[command(name = "stkcraft", version, about = "STKCraft — space mission analysis (M0 vertical slice)")]
struct Args {
    #[arg(long)]
    sample: bool,
    #[arg(long)]
    control: Option<u16>,
    #[arg(long)]
    screenshot: Option<PathBuf>,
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
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]), ..Default::default() };
    eframe::run_native("STKCraft", options, Box::new(move |_cc| Ok(Box::new(StkApp::new(shared))))).map_err(|e| anyhow::anyhow!(e.to_string()))?;
    Ok(())
}
