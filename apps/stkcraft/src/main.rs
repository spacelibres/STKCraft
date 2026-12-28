use std::path::PathBuf;

use std::sync::{Arc, Mutex};

use clap::Parser;
use stkcraft_automation::start;
use stkcraft_engine::Engine;
use stkcraft_render::universe::{self, Camera3d, WorldSnapshot};
use stkcraft_ui_egui::{StkApp, install_appearance};

#[derive(Parser, Debug)]
#[command(name = "stkcraft", version, about = "STKCraft — space mission analysis (M0 vertical slice)")]
struct Args {
    /// Enable verbose diagnostic traces for testing.
    #[arg(long)]
    debug_log: bool,
    #[arg(long)]
    sample: bool,
    #[arg(long)]
    demo: bool,
    #[arg(long)]
    kernels: Option<PathBuf>,
    /// Host-supplied IERS 2010 CIO tables. Select the model when binding daily EOP.
    #[arg(long)]
    iers_cio_dir: Option<PathBuf>,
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
    let log_dir = stkcraft_engine::diagnostics::Diagnostics::default_directory()?;
    let diagnostics = stkcraft_engine::diagnostics::Diagnostics::open_with_debug(&log_dir, args.debug_log)?;
    eprintln!("STKCraft diagnostics: {}", log_dir.display());
    engine.set_diagnostics(diagnostics.clone());
    if let Some(dir) = &args.iers_cio_dir {
        let _guard = engine.debug_trace_scope();
        let result = engine.bind_cio_directory(dir);
        if args.debug_log {
            diagnostics.record(
                stkcraft_engine::diagnostics::Level::Debug,
                "function.result",
                serde_json::json!({"function":"stkcraft::main","input":{"bind_cio":true},"output":{"bound":result.is_ok()},"error":result.is_err()}),
            );
        }
        result?;
    }
    engine.set_ai_http_factory(stkcraft_ai::http_provider);
    // A headless screenshot without a scenario shows the sample, loaded through the engine so
    // every object state comes from the same mission-state service as other entry points.
    if args.sample || (args.screenshot.is_some() && !args.demo) {
        engine.execute("scenario.sample", &serde_json::Value::Null)?;
    } else if args.demo {
        engine.execute("scenario.demo", &serde_json::Value::Null)?;
    }
    if let Some(minutes) = args.minutes {
        // The one engine rule for the scenario time, as `time.set` over the control channel.
        stkcraft_automation::set_headless_minutes(&mut engine, minutes).map_err(anyhow::Error::msg)?;
    }
    if args.screenshot.is_some() {
        if let Some(dir) = &args.kernels {
            let focus = match args.body.as_deref() {
                Some("solar-system") => "sun",
                Some(body) => body,
                None => "earth",
            };
            stkcraft_ui_egui::load_focused_kernels(&mut engine, dir, focus).map_err(anyhow::Error::msg)?;
        }
    }
    if let Some(path) = args.screenshot {
        let _scope = engine.debug_trace_scope();
        let result: anyhow::Result<()> = (|| {
            engine.check_source_output(&path)?;
            let scenario = engine.require_scenario()?;
            stkcraft_automation::ensure_screenshot_mission_supported(scenario).map_err(anyhow::Error::msg)?;
            // A globe about the focus: the same host rule as the GUI and the control-channel screenshot.
            let host_ids = stkcraft_render::trajectory_hosts(stkcraft_render::TrajectoryView::Globe, args.body.as_deref().unwrap_or("earth"));
            let hosts: Vec<&str> = host_ids.iter().map(String::as_str).collect();
            let mission = engine.mission_snapshot();
            let options = stkcraft_ui_egui::universe_scene_options_with_tracks(&engine, None, Some(&mission), &hosts)?;
            let world = WorldSnapshot::build_with_resolvers(
                scenario,
                engine.minutes,
                &options,
                &|name, frame, minutes| mission.mission_state(name, frame, minutes),
                &|body, minutes| engine.mission_host_position(body, minutes),
            )?;
            // The checks every headless image shares, in the control channel's order.
            let analytic =
                stkcraft_automation::check_headless_world(&engine, scenario, &world).map_err(|(_, message)| anyhow::Error::msg(message))?;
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
            render_headless_screenshot(&world, &camera, args.width, args.height, &path)?;
            let analytic_suffix = if analytic.is_empty() { String::new() } else { format!(", analyticBodies: {}", analytic.join(",")) };
            println!("wrote {} (minutes: {}, eopSource: {}{analytic_suffix})", path.display(), engine.minutes, world.eop_source);
            Ok(())
        })();
        if args.debug_log {
            diagnostics.record(stkcraft_engine::diagnostics::Level::Debug,"function.result",serde_json::json!({
                "function":"stkcraft::main::screenshot","input":{"width_px":args.width,"height_px":args.height,"minutes":engine.minutes,"time_scale":"TAI"},
                "output":{"written":result.is_ok()},"error":result.is_err().then_some("screenshot_failed")
            }));
        }
        return result;
    }
    // The GUI process verifies PCK GM in the background; switch before the control channel starts so
    // no request in this process verifies on its own.
    engine.enable_published_gm();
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
    if let Some(dir) = args.kernels.clone().or_else(default_kernel_directory) {
        app.set_kernel_directory(dir);
    }
    if let Some(body) = args.body.as_deref() {
        app.set_focus(body);
    }
    if let Some(zoom) = args.zoom {
        app.set_zoom(zoom);
    }
    if args.yaw.is_some() || args.pitch.is_some() {
        app.set_camera_angles(args.yaw.unwrap_or(0.6), args.pitch.unwrap_or(0.35));
    }
    let screenshot = args.ui_screenshot.map(|path| app.set_ui_screenshot(path));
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
    if let Some(receipt) = screenshot {
        let result = receipt.try_recv().unwrap_or(Err("window closed before screenshot completed"));
        if args.debug_log {
            diagnostics.record(
                stkcraft_engine::diagnostics::Level::Debug,
                "function.result",
                serde_json::json!({
                    "function":"stkcraft::main::ui_screenshot","input":{"requested":true},
                    "output":{"written":result.is_ok()},"error":result.err()
                }),
            );
        }
        result.map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

fn render_headless_screenshot(world: &WorldSnapshot, camera: &Camera3d, width: u32, height: u32, path: &std::path::Path) -> anyhow::Result<()> {
    stkcraft_automation::ensure_screenshot_scene_supported(world).map_err(anyhow::Error::msg)?;
    universe::render_png(world, camera, width, height, None, path)?;
    Ok(())
}

fn default_kernel_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("STKCRAFT_KERNEL_DIR") {
        return Some(PathBuf::from(path));
    }
    let mut bases = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        bases.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        bases.extend(exe.ancestors().skip(1).take(6).map(std::path::Path::to_path_buf));
    }
    bases.into_iter().map(|base| base.join("kernels/naif")).find(|path| path.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_screenshot_rejects_incompatible_child_without_overwriting() {
        let scenario = stkcraft_scenario::Scenario::sample();
        let options = stkcraft_render::SceneOptions::new().with_body_position("earth", stkcraft_math::Vec3::ZERO);
        let world = WorldSnapshot::build_with_resolvers(
            &scenario,
            0.0,
            &options,
            &|name, frame, minutes| scenario.object_state(name, frame, minutes),
            &|body, minutes| scenario.body_origin_icrf(body, minutes),
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("stkcraft-headless-notice-{}.png", std::process::id()));
        std::fs::write(&path, b"unchanged").unwrap();
        let error = render_headless_screenshot(&world, &Camera3d::default(), 64, 64, &path).unwrap_err().to_string();
        assert!(error.contains("moon") && error.contains("earth"), "{error}");
        assert_eq!(std::fs::read(&path).unwrap(), b"unchanged");
    }

    #[test]
    #[ignore = "requires external NASA DE440s and SAT441 kernels"]
    fn saturn_kernel_selection_keeps_the_planetary_base() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").canonicalize().unwrap();
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &serde_json::Value::Null).unwrap();
        stkcraft_ui_egui::load_focused_kernels(&mut engine, &root, "saturn").unwrap();
        let listed = engine.execute("kernel.list", &serde_json::Value::Null).unwrap().to_string();
        assert!(listed.contains("sat441.bsp"), "{listed}");
        assert!(listed.contains("de440s.bsp"), "{listed}");
        let states = engine.scene_states().unwrap();
        for id in ["sun", "earth", "saturn", "titan"] {
            assert!(states.body_positions.contains_key(id), "missing kernel state for {id}");
        }
    }
}
