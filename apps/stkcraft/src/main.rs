use std::path::PathBuf;

use std::sync::{Arc, Mutex};

use clap::Parser;
use stkcraft_automation::start;
use stkcraft_engine::Engine;
use stkcraft_render::universe::{self, Camera3d, WorldSnapshot};
use stkcraft_scenario::Scenario;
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
    diagnostics.with_function_traces(|| {
        let trace = stkcraft_trace::begin("desktop::main", || {
            serde_json::json!({
                "sample":args.sample,"demo":args.demo,"debug_log":args.debug_log,
                "minutes":args.minutes.map(stkcraft_trace::number),"width":args.width,"height":args.height,
                "paths_redacted":true
            })
        });
        let result = run(args, engine);
        stkcraft_trace::finish(trace, || serde_json::json!({"status":if result.is_ok(){"ok"}else{"error"},"details_redacted":true}));
        result
    })
}

fn run(args: Args, mut engine: Engine) -> anyhow::Result<()> {
    let __trace = stkcraft_trace::begin(
        "app::run",
        || serde_json::json!({"sample":args.sample,"demo":args.demo,"minutes":args.minutes.map(stkcraft_trace::number),"width":args.width,"height":args.height,"paths_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        engine.set_ai_http_factory(stkcraft_ai::http_provider);
        if args.sample {
            engine.execute("scenario.sample", &serde_json::Value::Null)?;
        } else if args.demo {
            engine.execute("scenario.demo", &serde_json::Value::Null)?;
        }
        if let Some(minutes) = args.minutes {
            engine.minutes = minutes;
        }
        if args.screenshot.is_some()
            && let Some(dir) = &args.kernels
        {
            let focus = match args.body.as_deref() {
                Some("solar-system") => "sun",
                Some(body) => body,
                None => "earth",
            };
            stkcraft_ui_egui::load_focused_kernels(&mut engine, dir, focus).map_err(anyhow::Error::msg)?;
        }
        if let Some(path) = args.screenshot {
            let scenario = engine.scenario.clone().unwrap_or_else(Scenario::sample);
            stkcraft_automation::ensure_screenshot_mission_supported(&scenario).map_err(anyhow::Error::msg)?;
            let focus = args.body.as_deref().unwrap_or("earth").to_ascii_lowercase();
            let host = if focus == "solar-system" { "sun" } else { focus.as_str() };
            let mut hosts = vec![host];
            if let Some(parent) = stkcraft_render::BodyCatalog::get(host).and_then(|body| body.parent) {
                hosts.push(parent);
            }
            let mut options = stkcraft_ui_egui::universe_scene_options_with_tracks(&mut engine, None, &hosts)?;
            let mission = engine.mission_snapshot();
            options.orbit_periods_minutes = mission.orbit_periods();
            options.orbit_gm_sources = mission.orbit_gm_bindings();
            let world = if engine.scenario.is_some() {
                WorldSnapshot::build_with_resolvers(
                    &scenario,
                    engine.minutes,
                    &options,
                    &|name, frame, minutes| mission.mission_state(name, frame, minutes),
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
            if let Some(stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id }) = world.notices.first() {
                engine.record_screenshot_refusal(body_id, kernel_parent_id);
            }
            for satellite in &scenario.satellites {
                if matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_))
                    && (!world.objects.iter().any(|object| object.id == satellite.name)
                        || !world.paths.iter().any(|path| path.object_id.as_deref() == Some(satellite.name.as_str())))
                {
                    let reason = world
                        .notes
                        .iter()
                        .find(|note| note.contains(&satellite.name))
                        .cloned()
                        .unwrap_or_else(|| "element orbit track unavailable".into());
                    anyhow::bail!("screenshot unavailable: {reason}");
                }
            }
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"},"details_redacted":true})
    });
    __result
}

fn render_headless_screenshot(world: &WorldSnapshot, camera: &Camera3d, width: u32, height: u32, path: &std::path::Path) -> anyhow::Result<()> {
    let __trace =
        stkcraft_trace::begin("app::render_headless_screenshot", || serde_json::json!({"width":width,"height":height,"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        stkcraft_automation::ensure_screenshot_scene_supported(world).map_err(anyhow::Error::msg)?;
        universe::render_png(world, camera, width, height, None, path)?;
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"},"details_redacted":true})
    });
    __result
}

fn default_kernel_directory() -> Option<PathBuf> {
    let __trace = stkcraft_trace::begin("app::default_kernel_directory", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"available":value.is_some(),"path_redacted":true})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_screenshot_rejects_incompatible_child_without_overwriting() {
        let __trace = stkcraft_trace::begin("apps::stkcraft::src::main::headless_screenshot_rejects_incompatible_child_without_overwriting", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "requires external NASA DE440s and SAT441 kernels"]
    fn saturn_kernel_selection_keeps_the_planetary_base() {
        let __trace =
            stkcraft_trace::begin("apps::stkcraft::src::main::saturn_kernel_selection_keeps_the_planetary_base", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
