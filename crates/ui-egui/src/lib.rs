//! Thin egui shell: panels read engine state and call engine commands; no business logic here.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::Path;

mod brand;
pub mod i18n;
pub mod icons;
mod menus;
mod universe_view;
pub use i18n::Language;
use std::sync::{Arc, Mutex};
use stkcraft_render::universe::{self, WorldSnapshot};
use universe_view::UniverseView;

use egui::{Align2, Color32, FontId, Stroke};
use serde_json::json;
use stkcraft_engine::Engine;
use stkcraft_math::Vec3;
use stkcraft_render::{
    AccessOverlay, BodyCatalog, Camera, CentralBody, DisplayFrame, SceneImage, SceneOptions, ViewPreset, build_map_with_options, map_object_position,
    render_png,
};
use stkcraft_scenario::{
    BodyId, Boresight, DynamicalConvention, LengthUnit, ObjectKind, ObjectRef, OrbitElements, Propagator, Scenario, SensorFov, TimeFormat, body_slug,
};

mod fonts;
mod gm_validation;
mod managed_kernels;
mod manual_spk;
#[cfg(not(target_arch = "wasm32"))]
pub use managed_kernels::load_focused_kernels;
mod theme;
#[cfg(test)]
#[path = "../../engine/tests/support/time_fixture.rs"]
mod time_fixture;
mod trajectories;

pub use fonts::install as install_fonts;
pub use theme::{ThemePref, Tokens};

/// Load the same external albatross used by the UI for the native window icon.
pub fn application_icon() -> Option<egui::IconData> {
    let __trace = stkcraft_trace::begin("ui::application_icon", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| brand::load().ok().map(|image| brand::icon_data(&image)))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some(v) => serde_json::json!({"present":true,"width":v.width,"height":v.height,"bytes":v.rgba.len()}),
            None => serde_json::json!({"present":false}),
        }
    });
    __result
}

/// Install the product font stack and visual tokens on a fresh egui context.
pub fn install_appearance(ctx: &egui::Context) {
    let __trace = stkcraft_trace::begin("ui::install_appearance", || serde_json::json!({"context":"provided"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        theme::install(ctx);
        let _ = fonts::install(ctx);
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"installed":true})
    });
    __result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    SolarSystem,
    Globe,
    Map,
    Orbit2d,
    Galaxy,
}

/// Time span of a scenario in minutes after the epoch (0 .. duration).
pub fn time_range(scenario: &Scenario) -> (f64, f64) {
    let __trace = stkcraft_trace::begin(
        "ui::StkApp::time_range",
        || serde_json::json!({"start_tai_seconds":scenario.start.tai_seconds_f64(),"stop_tai_seconds":scenario.stop.tai_seconds_f64()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let span = scenario.stop.duration_since(scenario.start).map_or(f64::NAN, |span| span.seconds_f64() / 60.0);
        if span.is_finite() && span > 0.0 { (0.0, span) } else { (0.0, 1.0) }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"start_minutes":value.0,"stop_minutes":value.1})
    });
    __result
}

/// Advance the clock by a wall-clock delta, speed multiplier and playback range.
pub fn advance_minutes(minutes: f64, dt_seconds: f64, speed: f64, range: (f64, f64)) -> f64 {
    let __trace = stkcraft_trace::begin(
        "ui::StkApp::advance_minutes",
        || serde_json::json!({"minutes":stkcraft_trace::number(minutes),"dt_seconds":stkcraft_trace::number(dt_seconds),"speed":stkcraft_trace::number(speed),"range":range}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if !minutes.is_finite() || !dt_seconds.is_finite() || !speed.is_finite() || !range.1.is_finite() {
            return range.0;
        }
        let span = (range.1 - range.0).max(1.0);
        let next = minutes + dt_seconds * speed / 60.0;
        range.0 + (next - range.0).rem_euclid(span)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"minutes":stkcraft_trace::number(*value)})
    });
    __result
}

fn recent_settings_path() -> Option<std::path::PathBuf> {
    let __trace = stkcraft_trace::begin("ui::recent_settings_path", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if let Some(path) = std::env::var_os("STKCRAFT_RECENT_FILE") {
            return Some(std::path::PathBuf::from(path));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Some(std::path::PathBuf::from(appdata).join("STKCraft").join("recent.json"));
        }
        if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
            return Some(std::path::PathBuf::from(config).join("STKCraft").join("recent.json"));
        }
        std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config").join("STKCraft").join("recent.json"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"available":value.is_some(),"path_redacted":true})
    });
    __result
}

fn load_recent_from(path: &std::path::Path) -> Vec<String> {
    let __trace = stkcraft_trace::begin("ui::load_recent_from", || serde_json::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        const MAX_RECENT_FILE_BYTES: u64 = 64 * 1024;
        let Ok(metadata) = std::fs::metadata(path) else {
            return Vec::new();
        };
        if metadata.len() == 0 || metadata.len() > MAX_RECENT_FILE_BYTES {
            return Vec::new();
        }
        let Ok(bytes) = std::fs::read(path) else {
            return Vec::new();
        };
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
            return Vec::new();
        };
        let mut projects = Vec::new();
        if let Some(values) = value.as_array() {
            for value in values {
                if let Some(path) = value.as_str()
                    && !path.trim().is_empty()
                    && !projects.iter().any(|existing| existing == path)
                {
                    projects.push(path.to_string());
                }
            }
        }
        projects.truncate(8);
        projects
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"projects":value.len(),"paths_redacted":true})
    });
    __result
}

fn save_recent_to(path: &std::path::Path, projects: &[String]) -> bool {
    let __trace = stkcraft_trace::begin("ui::save_recent_to", || serde_json::json!({"path_redacted":true,"projects":projects.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return false;
        }
        let values: Vec<&str> = projects.iter().take(8).map(String::as_str).collect();
        let Ok(bytes) = serde_json::to_vec_pretty(&values) else {
            return false;
        };
        if std::fs::write(path, bytes).is_err() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        true
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"saved":value})
    });
    __result
}

fn load_recent_projects() -> Vec<String> {
    let __trace = stkcraft_trace::begin("ui::load_recent_projects", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| recent_settings_path().map(|path| load_recent_from(&path)).unwrap_or_default())();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"projects":value.len(),"paths_redacted":true})
    });
    __result
}

fn save_recent_projects(projects: &[String]) -> bool {
    let __trace = stkcraft_trace::begin("ui::save_recent_projects", || serde_json::json!({"projects":projects.len(),"paths_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| recent_settings_path().map(|path| save_recent_to(&path, projects)).unwrap_or(false))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"saved":value})
    });
    __result
}

fn scenario_has_no_objects(scenario: &Scenario) -> bool {
    let __trace = stkcraft_trace::begin("ui::scenario_has_no_objects", || serde_json::json!({"objects":scenario.total_objects()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| scenario.total_objects() == 0)();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"empty":value})
    });
    __result
}

/// One row of the grouped object tree; sensors are depth 1 under their parent.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    pub name: String,
    pub kind: ObjectKind,
    pub depth: usize,
    /// Satellite propagator shown next to the object name.
    pub propagator: Option<Propagator>,
    /// Mother body for grouping in the scenario tree.
    pub body: BodyId,
}

/// Flatten the scenario into grouped rows: satellites (with child sensors), facilities
/// (with child sensors), targets, then any orphan sensors.
pub fn object_tree(scenario: &Scenario) -> Vec<TreeRow> {
    let __trace = stkcraft_trace::begin("ui::object_tree", || serde_json::json!({"objects":scenario.total_objects()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut rows = Vec::new();
        for body in BodyId::ALL {
            for satellite in scenario.satellites.iter().filter(|satellite| satellite.body == body) {
                rows.push(TreeRow {
                    name: satellite.name.clone(),
                    kind: ObjectKind::Satellite,
                    depth: 0,
                    propagator: satellite.orbit_source.tle_model().map(|(propagator, _)| propagator),
                    body,
                });
                for sensor in scenario.sensors.iter().filter(|sensor| sensor.parent == satellite.name) {
                    rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 1, propagator: None, body });
                }
            }
            for facility in scenario.facilities.iter().filter(|facility| facility.body == body) {
                rows.push(TreeRow { name: facility.name.clone(), kind: ObjectKind::Facility, depth: 0, propagator: None, body });
                for sensor in scenario.sensors.iter().filter(|sensor| sensor.parent == facility.name) {
                    rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 1, propagator: None, body });
                }
            }
            for target in scenario.targets.iter().filter(|target| target.body == body) {
                rows.push(TreeRow { name: target.name.clone(), kind: ObjectKind::Target, depth: 0, propagator: None, body });
            }
        }
        for sensor in &scenario.sensors {
            let known = scenario.satellites.iter().any(|satellite| satellite.name == sensor.parent)
                || scenario.facilities.iter().any(|facility| facility.name == sensor.parent);
            if !known {
                let body = scenario
                    .satellites
                    .iter()
                    .find(|satellite| satellite.name == sensor.parent)
                    .map(|satellite| satellite.body)
                    .or_else(|| scenario.facilities.iter().find(|facility| facility.name == sensor.parent).map(|facility| facility.body))
                    .unwrap_or(BodyId::Earth);
                rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 0, propagator: None, body });
            }
        }
        rows
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"rows":value.len(),"names_redacted":true})
    });
    __result
}

/// Render a length in the scenario display unit.
pub fn format_length(scenario: &Scenario, km: f64) -> String {
    let __trace = stkcraft_trace::begin(
        "ui::format_length",
        || serde_json::json!({"kilometres":stkcraft_trace::number(km),"unit":scenario.display.length_unit.symbol()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let unit = scenario.display.length_unit;
        format!("{:.3} {}", unit.from_km(km), unit.symbol())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"formatted":value})
    });
    __result
}

/// Format the current engine time according to the scenario display format.
pub fn format_clock(scenario: &Scenario, epoch: stkcraft_time::Epoch) -> String {
    let __trace = stkcraft_trace::begin(
        "ui::format_clock",
        || serde_json::json!({"tai_nanoseconds":epoch.tai_nanoseconds().to_string(),"format":scenario.display.time_format.as_str()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let format = match scenario.display.time_format {
            TimeFormat::Iso => stkcraft_time::TimeFormat::Iso8601,
            TimeFormat::UtcG => stkcraft_time::TimeFormat::UtcG,
            TimeFormat::Jd => stkcraft_time::TimeFormat::JulianDate,
            TimeFormat::Mjd => stkcraft_time::TimeFormat::Mjd,
        };
        stkcraft_time::format_epoch(epoch, format).unwrap_or_else(|_| "—".to_string())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"formatted":value})
    });
    __result
}

fn scenario_body_label(language: Language, body: BodyId) -> &'static str {
    let __trace = stkcraft_trace::begin("ui::scenario_body_label", || serde_json::json!({"body":body.name(),"language":language.code()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| language.t(body.name()))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"body":value})
    });
    __result
}

fn kind_label(language: Language, kind: ObjectKind) -> &'static str {
    let __trace = stkcraft_trace::begin("ui::kind_label", || serde_json::json!({"language":language.code(),"kind":kind.as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match kind {
        ObjectKind::Satellite => language.t("Satellites"),
        ObjectKind::Facility => language.t("Facilities"),
        ObjectKind::Target => language.t("Targets"),
        ObjectKind::Sensor => language.t("Sensors"),
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"label_bytes":value.len(),"content_redacted":true})
    });
    __result
}

fn requested_body_from_args() -> Option<CentralBody> {
    let __trace = stkcraft_trace::begin("ui::requested_body_from_args", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            if arg == "--body" {
                let value = args.next()?;
                return CentralBody::from_id(&value.to_ascii_lowercase());
            }
        }
        None
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"body":value.map(|v|v.as_str())})
    });
    __result
}

fn closing_needs_confirmation(dirty: bool, allow_close: bool) -> bool {
    let __trace = stkcraft_trace::begin("ui::closing_needs_confirmation", || serde_json::json!({"dirty":dirty,"allow_close":allow_close}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| dirty && !allow_close)();
    stkcraft_trace::finish(__trace, || serde_json::json!({"confirm":__result}));
    __result
}

fn report_kind_label(language: Language, kind: &str) -> &'static str {
    let __trace = stkcraft_trace::begin("ui::report_kind_label", || serde_json::json!({"language":language.code(),"kind":kind}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match kind {
        "access" => language.t("Access report"),
        "object" => language.t("Object report"),
        _ => language.t("Orbit report"),
    })();
    stkcraft_trace::finish(__trace, || serde_json::json!({"label_bytes":__result.len()}));
    __result
}

fn shortcut_lines(language: Language) -> Vec<String> {
    let __trace = stkcraft_trace::begin("ui::shortcut_lines", || serde_json::json!({"language":language.code()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![
            format!("{:<18}{}", "Ctrl+N", language.t("New scenario")),
            format!("{:<18}{}", "Ctrl+O", language.t("Open scenario")),
            format!("{:<18}{}", "Ctrl+S", language.t("Save scenario")),
            format!("{:<18}{}", "Ctrl+Z / Ctrl+Y", language.t("Undo / Redo")),
            format!("{:<18}{}", "Ctrl+K", language.t("Command palette")),
            format!("{:<18}{}", "F2", language.t("Rename selected")),
            format!("{:<18}{}", "Del", language.t("Delete selected")),
            format!("{:<18}{}", "Space", language.t("Play / Pause")),
            format!("{:<18}{}", "F1", language.t("Shortcuts")),
        ]
    })();
    stkcraft_trace::finish(__trace, || serde_json::json!({"lines":__result.len()}));
    __result
}

fn kind_text(language: Language, kind: ObjectKind) -> &'static str {
    let __trace = stkcraft_trace::begin("ui::kind_text", || serde_json::json!({"language":language.code(),"kind":kind.as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match kind {
        ObjectKind::Satellite => language.t("Satellite"),
        ObjectKind::Facility => language.t("Facility"),
        ObjectKind::Target => language.t("Target"),
        ObjectKind::Sensor => language.t("Sensor"),
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"label_bytes":value.len(),"content_redacted":true})
    });
    __result
}

pub fn universe_scene_options(engine: &mut Engine, selected: Option<String>) -> Result<SceneOptions, stkcraft_engine::EngineError> {
    let __trace = stkcraft_trace::begin(
        "ui::universe_scene_options",
        || serde_json::json!({"scenario_present":engine.scenario.is_some(),"selection_present":selected.is_some()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut options = SceneOptions { selected, ..SceneOptions::default() };
        if engine.scenario.is_some() {
            let states = engine.scene_states()?;
            options.body_positions = states.body_positions;
            options.epoch_et = states.epoch_et;
            options.orbit_periods_minutes = engine.mission_orbit_periods();
            options.orbit_gm_sources = engine.mission_orbit_gm_bindings();
        }
        Ok(options)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                serde_json::json!({"status":"ok","body_positions":v.body_positions.len(),"trajectories":v.body_trajectories.len(),"epoch_et":v.epoch_et,"selected_redacted":true})
            }
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Build a synchronous export snapshot from the same engine trajectory service.
pub fn universe_scene_options_with_tracks(
    engine: &mut Engine,
    selected: Option<String>,
    hosts: &[&str],
) -> Result<SceneOptions, stkcraft_engine::EngineError> {
    let __trace = stkcraft_trace::begin(
        "ui::universe_scene_options_with_tracks",
        || serde_json::json!({"scenario_present":engine.scenario.is_some(),"selection_present":selected.is_some(),"hosts":hosts.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut options = universe_scene_options(engine, selected)?;
        if engine.scenario.is_some() && !options.body_positions.is_empty() {
            for host in hosts {
                options.body_trajectories.push(engine.scene_body_trajectories(host)?);
            }
        }
        Ok(options)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                serde_json::json!({"status":"ok","body_positions":v.body_positions.len(),"trajectories":v.body_trajectories.len(),"epoch_et":v.epoch_et,"selected_redacted":true})
            }
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn scene_image_key(image: &SceneImage) -> u64 {
    let __trace = stkcraft_trace::begin(
        "ui::scene_image_key",
        || serde_json::json!({"width":image.image_width,"height":image.image_height,"bytes":image.rgba.len(),"background":image.background}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        image.image_width.hash(&mut hasher);
        image.image_height.hash(&mut hasher);
        image.background.hash(&mut hasher);
        image.rgba.hash(&mut hasher);
        hasher.finish()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"hash":value})
    });
    __result
}

fn scene_image_texture(image: &SceneImage) -> egui::ColorImage {
    let __trace = stkcraft_trace::begin(
        "ui::scene_image_texture",
        || serde_json::json!({"width":image.image_width,"height":image.image_height,"bytes":image.rgba.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        const MAX_SIDE: u32 = 256;
        if image.image_width <= MAX_SIDE && image.image_height <= MAX_SIDE {
            return egui::ColorImage::from_rgba_unmultiplied([image.image_width as usize, image.image_height as usize], &image.rgba);
        }
        if let Some(source) = image::RgbaImage::from_raw(image.image_width, image.image_height, image.rgba.clone()) {
            let scale = MAX_SIDE as f32 / image.image_width.max(image.image_height) as f32;
            let width = ((image.image_width as f32 * scale).round() as u32).max(1);
            let height = ((image.image_height as f32 * scale).round() as u32).max(1);
            let resized = image::imageops::resize(&source, width, height, image::imageops::FilterType::Triangle);
            return egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], resized.as_raw());
        }
        egui::ColorImage::default()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"size":value.size})
    });
    __result
}

#[cfg(test)]
fn solar_system_rows() -> Vec<(CentralBody, usize, Option<String>)> {
    let __trace = stkcraft_trace::begin("ui::solar_system_rows", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut rows = Vec::new();
        rows.push((CentralBody::Sun, 0, None));
        let push_planet = |rows: &mut Vec<_>, spec: &stkcraft_render::BodySpec| {
            let Some(body) = CentralBody::from_id(spec.id) else { return };
            rows.push((body, 0, None));
            for child in BodyCatalog::children(spec.id) {
                if let Some(child_body) = CentralBody::from_id(child.id) {
                    rows.push((child_body, 1, Some(spec.name.to_string())));
                }
            }
        };
        for spec in BodyCatalog::planets() {
            push_planet(&mut rows, spec);
        }
        for spec in BodyCatalog::dwarf_planets() {
            push_planet(&mut rows, spec);
        }
        rows
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"rows":value.len()})
    });
    __result
}

fn body_spec_text(language: Language, spec: &stkcraft_render::BodySpec) -> String {
    let __trace = stkcraft_trace::begin("ui::body_spec_text", || serde_json::json!({"language":language.code(),"body":spec.id}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let name = language.t(spec.name);
        if spec.ephemeris_status() == "unavailable" { format!("{name} ({})", language.t("unavailable")) } else { name.to_string() }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"label_bytes":value.len(),"content_redacted":true})
    });
    __result
}

fn body_option_text(language: Language, body: CentralBody) -> String {
    let __trace = stkcraft_trace::begin("ui::body_option_text", || serde_json::json!({"language":language.code(),"body":body.as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match BodyCatalog::get(body.body_id()) {
        Some(spec) => body_spec_text(language, spec),
        None => body.as_str().to_string(),
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"label_bytes":value.len(),"content_redacted":true})
    });
    __result
}

fn parse_central_body(value: &str) -> Option<CentralBody> {
    let __trace = stkcraft_trace::begin("ui::parse_central_body", || serde_json::json!({"value_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match value.to_ascii_lowercase().as_str() {
        "earth" => Some(CentralBody::Earth),
        "sun" => Some(CentralBody::Sun),
        "moon" => Some(CentralBody::Moon),
        _ => None,
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"body":value.map(|v|v.as_str())})
    });
    __result
}

fn parse_display_frame(value: &str) -> Option<DisplayFrame> {
    let __trace = stkcraft_trace::begin("ui::parse_display_frame", || serde_json::json!({"value_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match value.to_ascii_lowercase().as_str() {
        "icrf" | "j2000" | "gcrf" | "tod" | "mod" => Some(match value.to_ascii_lowercase().as_str() {
            "j2000" => DisplayFrame::J2000,
            "gcrf" => DisplayFrame::Gcrf,
            "tod" => DisplayFrame::Tod,
            "mod" => DisplayFrame::Mod,
            _ => DisplayFrame::Icrf,
        }),
        "bodyfixed" | "body-fixed" | "body_fixed" => Some(DisplayFrame::BodyFixed),
        "itrf" | "ecef" | "fixed" => Some(DisplayFrame::Itrf),
        "teme" => Some(DisplayFrame::Teme),
        _ => None,
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"frame":value.map(|v|v.as_str())})
    });
    __result
}

fn frame_label(language: Language, frame: DisplayFrame) -> String {
    let __trace = stkcraft_trace::begin("ui::frame_label", || serde_json::json!({"language":language.code(),"frame":frame.as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if frame == DisplayFrame::BodyFixed { language.t("Body-fixed").to_string() } else { frame.as_str().to_string() }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"label_bytes":value.len(),"content_redacted":true})
    });
    __result
}

fn kind_color(kind: ObjectKind) -> [u8; 3] {
    let __trace = stkcraft_trace::begin("ui::kind_color", || serde_json::json!({"kind":kind.as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match kind {
        ObjectKind::Satellite => [80, 200, 255],
        ObjectKind::Facility => [110, 220, 150],
        ObjectKind::Target => [235, 170, 90],
        ObjectKind::Sensor => [210, 140, 235],
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"rgb":value})
    });
    __result
}

#[derive(Clone, Debug)]
pub enum PendingEdit {
    Facility { name: String, lat: f64, lon: f64, height: f64, mask: f64 },
    Target { name: String, lat: f64, lon: f64, height: f64, mask: f64 },
    Sensor { name: String, rect: bool, half: f64, half_w: f64, half_h: f64, tracking: bool, target: String, az: f64, el: f64 },
}

#[derive(Clone, Debug)]
pub struct ScenarioEditDraft {
    pub name: String,
    pub epoch: String,
    pub duration_minutes: f64,
    pub unit: LengthUnit,
    pub time_format: TimeFormat,
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct ElementDraft {
    dynamical_convention: Option<DynamicalConvention>,
    epoch_tai: String,
    sma_km: String,
    ecc: String,
    inc_deg: String,
    raan_deg: String,
    argp_deg: String,
    ta_deg: String,
}

impl ElementDraft {
    fn from_elements(elements: Option<OrbitElements>) -> Self {
        let __trace = stkcraft_trace::begin("ui::ElementDraft::from_elements", || serde_json::json!({"elements_present":elements.is_some()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            elements
                .map(|e| Self {
                    dynamical_convention: Some(e.dynamical_convention),
                    epoch_tai: e.epoch_tai.to_string(),
                    sma_km: e.semi_major_axis_km.to_string(),
                    ecc: e.eccentricity.to_string(),
                    inc_deg: e.inclination_deg.to_string(),
                    raan_deg: e.raan_deg.to_string(),
                    argp_deg: e.arg_perigee_deg.to_string(),
                    ta_deg: e.true_anomaly_deg.to_string(),
                })
                .unwrap_or_default()
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"convention_present":value.dynamical_convention.is_some(),"values_redacted":true})
        });
        __result
    }
    fn parse(&self, language: Language) -> Result<OrbitElements, String> {
        let __trace = stkcraft_trace::begin(
            "ui::ElementDraft::parse",
            || serde_json::json!({"language":language.code(),"epoch_redacted":true,"sma_km":self.sma_km.trim().parse::<f64>().ok(),"eccentricity":self.ecc.trim().parse::<f64>().ok(),"inclination_deg":self.inc_deg.trim().parse::<f64>().ok(),"raan_deg":self.raan_deg.trim().parse::<f64>().ok(),"arg_perigee_deg":self.argp_deg.trim().parse::<f64>().ok(),"true_anomaly_deg":self.ta_deg.trim().parse::<f64>().ok()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let number = |text: &str, field: &'static str| {
                text.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .ok_or_else(|| format!("{}: {}", language.t(field), language.t("Enter a number")))
            };
            let elements = OrbitElements {
                dynamical_convention: self.dynamical_convention.ok_or_else(|| language.t("Choose a dynamical convention").to_string())?,
                epoch_tai: stkcraft_time::Epoch::from_tai_seconds_decimal(&self.epoch_tai)
                    .map_err(|_| format!("{}: {}", language.t("Epoch: TAI seconds since 2000-01-01T00:00:00 UTC"), language.t("Enter a number")))?,
                frame: stkcraft_scenario::ElementFrame::Icrf,
                semi_major_axis_km: number(&self.sma_km, "Semi-major axis")?,
                eccentricity: number(&self.ecc, "Eccentricity")?,
                inclination_deg: number(&self.inc_deg, "Inclination")?,
                raan_deg: number(&self.raan_deg, "RAAN")?,
                arg_perigee_deg: number(&self.argp_deg, "Argument of perigee")?,
                true_anomaly_deg: number(&self.ta_deg, "True anomaly")?,
            };
            if elements.semi_major_axis_km <= 0.0 {
                return Err(format!("{}: {}", language.t("Semi-major axis"), language.t("Invalid value")));
            }
            if !(0.0..1.0).contains(&elements.eccentricity) {
                return Err(format!("{}: {}", language.t("Eccentricity"), language.t("Invalid value")));
            }
            elements.validate().map_err(|_| language.t("Invalid value").to_string())?;
            Ok(elements)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","epoch_tai_ns":v.epoch_tai.tai_nanoseconds().to_string(),"semi_major_axis_km":v.semi_major_axis_km,"eccentricity":v.eccentricity,"inclination_deg":v.inclination_deg,"raan_deg":v.raan_deg,"arg_perigee_deg":v.arg_perigee_deg,"true_anomaly_deg":v.true_anomaly_deg,"convention":format!("{:?}",v.dynamical_convention)})
                }
                Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
            }
        });
        __result
    }
    fn parse_for_body(&self, language: Language, body: BodyId) -> Result<OrbitElements, String> {
        let __trace = stkcraft_trace::begin(
            "ui::ElementDraft::parse_for_body",
            || serde_json::json!({"language":language.code(),"body":body.name(),"values_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let elements = self.parse(language)?;
            if elements.dynamical_convention == DynamicalConvention::GeocentricTtScaled && body != BodyId::Earth {
                return Err(language.t("TT dynamical convention requires an Earth host").to_string());
            }
            Ok(elements)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","epoch_tai_ns":v.epoch_tai.tai_nanoseconds().to_string(),"semi_major_axis_km":v.semi_major_axis_km,"eccentricity":v.eccentricity,"inclination_deg":v.inclination_deg,"raan_deg":v.raan_deg,"arg_perigee_deg":v.arg_perigee_deg,"true_anomaly_deg":v.true_anomaly_deg,"convention":format!("{:?}",v.dynamical_convention)})
                }
                Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
            }
        });
        __result
    }
    fn draw(&mut self, ui: &mut egui::Ui, language: Language, id: &str, gm_bound: bool) {
        let __trace = stkcraft_trace::begin(
            "ui::ElementDraft::draw",
            || serde_json::json!({"language":language.code(),"id_redacted":true,"gm_bound":gm_bound}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.label(language.t("Epoch: TAI seconds since 2000-01-01T00:00:00 UTC"));
            ui.text_edit_singleline(&mut self.epoch_tai);
            ui.label(format!("{}: ICRF", language.t("Frame")));
            draw_dynamical_convention(ui, language, (id, "elements-convention"), &mut self.dynamical_convention);
            ui.label(language.t(if gm_bound {
                "GM source bound; interactive view uses a PCK snapshot"
            } else {
                "Bind a host GM source before element propagation"
            }));
            egui::Grid::new(id).num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                for (label, unit, value) in [
                    ("Semi-major axis", "km", &mut self.sma_km),
                    ("Eccentricity", "", &mut self.ecc),
                    ("Inclination", "deg", &mut self.inc_deg),
                    ("RAAN", "deg", &mut self.raan_deg),
                    ("Argument of perigee", "deg", &mut self.argp_deg),
                    ("True anomaly", "deg", &mut self.ta_deg),
                ] {
                    ui.label(if unit.is_empty() { language.t(label).to_string() } else { format!("{} ({unit})", language.t(label)) });
                    ui.text_edit_singleline(value);
                    ui.end_row();
                }
            });
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"convention_present":self.dynamical_convention.is_some(),"values_redacted":true})
        });
        __result
    }
}

fn draw_dynamical_convention(
    ui: &mut egui::Ui,
    language: Language,
    id: impl std::hash::Hash + std::fmt::Debug,
    selection: &mut Option<DynamicalConvention>,
) {
    let __trace = stkcraft_trace::begin(
        "ui::::draw_dynamical_convention",
        || serde_json::json!({"language":language.code(),"id_redacted":true,"selection":format!("{:?}",selection)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let label = |value| match value {
            DynamicalConvention::GeocentricTtScaled => "TT time and TT-scaled geocentric coordinates/GM (Earth only)",
            DynamicalConvention::BarycentricTdbScaled => "TDB time and TDB-scaled barycentric coordinates/GM",
        };
        ui.label(language.t("Dynamical convention"));
        egui::ComboBox::from_id_salt(id).selected_text(language.t(selection.map_or("Choose a dynamical convention", label))).show_ui(ui, |ui| {
            for value in [DynamicalConvention::GeocentricTtScaled, DynamicalConvention::BarycentricTdbScaled] {
                ui.selectable_value(selection, Some(value), language.t(label(value)));
            }
        });
        ui.label(language.t("User-declared convention; source authority is not verified"));
        ui.label(language.t("Full GCRS/BCRS relativistic conversion is not implemented"));
        if *selection == Some(DynamicalConvention::BarycentricTdbScaled) {
            ui.label(language.t("TDB element states and trajectories are currently unavailable"));
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"selection":format!("{:?}",selection)})
    });
    __result
}

fn scene_notice_text(language: Language, notice: &stkcraft_render::SceneNotice) -> String {
    let __trace = stkcraft_trace::begin(
        "ui::::scene_notice_text",
        || serde_json::json!({"language":language.code(),"notice_kind":format!("{:?}",std::mem::discriminant(notice))}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match notice {
        stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id } => format!(
            "{} ({body_id}; {kernel_parent_id})",
            language.t("Body hidden: analytic coordinates cannot be combined with the kernel parent coordinate scale")
        ),
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"text_redacted":true})
    });
    __result
}

fn focus_notice<'a>(notices: &'a [stkcraft_render::SceneNotice], focus: &str) -> Option<&'a stkcraft_render::SceneNotice> {
    let __trace = stkcraft_trace::begin("ui::::focus_notice", || serde_json::json!({"notices":notices.len(),"focus_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        notices.iter().find(|notice| match notice {
            stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, .. } => *body_id == focus,
        })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"found":value.is_some()})
    });
    __result
}

fn prioritized_scene_notes(language: Language, notices: &[stkcraft_render::SceneNotice], notes: &[String], focus: &str) -> Vec<String> {
    let __trace = stkcraft_trace::begin(
        "ui::::prioritized_scene_notes",
        || serde_json::json!({"language":language.code(),"notices":notices.len(),"notes":notes.len(),"focus_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let global = matches!(focus, "solar-system" | "milky-way");
        let relevant = |notice: &&stkcraft_render::SceneNotice| match notice {
            stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id } => {
                global || *body_id == focus || *kernel_parent_id == focus
            }
        };
        let mut result = Vec::new();
        let count = notices.iter().filter(relevant).count();
        if count == 1 {
            if let Some(notice) = notices.iter().find(|notice| relevant(notice)) {
                result.push(scene_notice_text(language, notice));
            }
        } else if count > 1 {
            const MAX_SHOWN_BODIES: usize = 12;
            let bodies = notices
                .iter()
                .filter(relevant)
                .take(MAX_SHOWN_BODIES)
                .map(|notice| match notice {
                    stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id } => format!("{body_id} / {kernel_parent_id}"),
                })
                .collect::<Vec<_>>()
                .join(", ");
            let extra = count.saturating_sub(MAX_SHOWN_BODIES);
            let suffix = if extra == 0 { String::new() } else { format!("; {}: {extra}", language.t("Additional hidden bodies")) };
            result.push(format!(
                "{}: {bodies}{suffix}",
                language.t("Bodies hidden: analytic coordinates cannot be combined with kernel parent coordinate scales")
            ));
        }
        result.extend(notes.iter().take(5 - result.len()).cloned());
        result
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"notes":value.len(),"content_redacted":true})
    });
    __result
}

#[derive(Clone, Debug)]
pub struct SatelliteEditDraft {
    pub name: String,
    pub tle1: String,
    pub tle2: String,
    pub propagator: Propagator,
    pub body: BodyId,
    pub elements: ElementDraft,
    pub spk_target: String,
    pub use_spk: bool,
    pub use_tle: bool,
    pub error: String,
}

fn satellite_edit_ready(draft: &SatelliteEditDraft) -> bool {
    let __trace = stkcraft_trace::begin(
        "ui::satellite_edit_ready",
        || serde_json::json!({"use_tle":draft.use_tle,"use_spk":draft.use_spk,"tle1_present":!draft.tle1.trim().is_empty(),"tle2_present":!draft.tle2.trim().is_empty(),"spk_target_parses":draft.spk_target.trim().parse::<i32>().is_ok()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if draft.use_tle {
            !draft.tle1.trim().is_empty() && !draft.tle2.trim().is_empty()
        } else if draft.use_spk {
            draft.spk_target.trim().parse::<i32>().is_ok()
        } else {
            true
        }
    })();
    stkcraft_trace::finish(__trace, || serde_json::json!({"ready":__result}));
    __result
}

impl SatelliteEditDraft {
    fn from_satellite(satellite: &stkcraft_scenario::Satellite) -> Self {
        let __trace = stkcraft_trace::begin(
            "ui::SatelliteEditDraft::from_satellite",
            || serde_json::json!({"body":satellite.body.name(),"name_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            name: satellite.name.clone(),
            tle1: satellite.orbit_source.tle().map(|tle| tle.line1.clone()).unwrap_or_default(),
            tle2: satellite.orbit_source.tle().map(|tle| tle.line2.clone()).unwrap_or_default(),
            propagator: satellite.orbit_source.tle_model().map(|(propagator, _)| propagator).unwrap_or(Propagator::Sgp4),
            body: satellite.body,
            elements: ElementDraft::from_elements(satellite.orbit_source.elements()),
            spk_target: satellite.orbit_source.spk_target().map(|target| target.to_string()).unwrap_or_default(),
            use_spk: satellite.orbit_source.spk_target().is_some(),
            use_tle: satellite.orbit_source.tle().is_some(),
            error: String::new(),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"body":value.body.name(),"propagator":value.propagator.as_str(),"use_spk":value.use_spk,"use_tle":value.use_tle,"names_and_tle_redacted":true})
        });
        __result
    }
}

#[derive(Clone, Debug)]
pub struct EditBuffers {
    lat: f64,
    lon: f64,
    height: f64,
    mask: f64,
    rect: bool,
    half: f64,
    half_w: f64,
    half_h: f64,
    tracking: bool,
    target: String,
    az: f64,
    el: f64,
}

impl Default for EditBuffers {
    fn default() -> Self {
        let __trace = stkcraft_trace::begin("ui::EditBuffers::default", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            lat: 0.0,
            lon: 0.0,
            height: 0.0,
            mask: 0.0,
            rect: false,
            half: 30.0,
            half_w: 20.0,
            half_h: 10.0,
            tracking: false,
            target: String::new(),
            az: 0.0,
            el: 0.0,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"latitude":value.lat,"longitude":value.lon,"height":value.height,"mask":value.mask,"half":value.half,"azimuth":value.az,"elevation":value.el,"tracking":value.tracking})
        });
        __result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightTab {
    Properties,
    Access,
    Report,
    Tools,
}

impl RightTab {
    pub const ALL: [Self; 4] = [Self::Properties, Self::Access, Self::Report, Self::Tools];

    pub fn as_key(self) -> &'static str {
        let __trace = stkcraft_trace::begin("ui::RightTab::as_key", || serde_json::json!({"tab":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::Properties => "Properties",
            Self::Access => "Access",
            Self::Report => "Report",
            Self::Tools => "Tools",
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"key":value})
        });
        __result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ForceMenu {
    File,
    Edit,
    View,
    Scenario,
    Tools,
    Help,
}

impl ForceMenu {
    const ALL: [Self; 6] = [Self::File, Self::Edit, Self::View, Self::Scenario, Self::Tools, Self::Help];

    fn parse(value: &str) -> Option<Self> {
        let __trace = stkcraft_trace::begin("ui::ForceMenu::parse", || serde_json::json!({"input_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let value = value.trim().to_ascii_lowercase();
            Self::ALL.into_iter().find(|menu| menu.name() == value)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"menu":value.map(|v|format!("{:?}",v))})
        });
        __result
    }

    const fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Edit => "edit",
            Self::View => "view",
            Self::Scenario => "scenario",
            Self::Tools => "tools",
            Self::Help => "help",
        }
    }

    const fn title_key(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Edit => "Edit",
            Self::View => "View",
            Self::Scenario => "Scenario",
            Self::Tools => "Tools",
            Self::Help => "Help",
        }
    }

    const fn popup_x(self) -> f32 {
        match self {
            Self::File => 84.0,
            Self::Edit => 140.0,
            Self::View => 196.0,
            Self::Scenario => 252.0,
            Self::Tools => 334.0,
            Self::Help => 404.0,
        }
    }

    const fn popup_width(self) -> f32 {
        match self {
            Self::File => 230.0,
            Self::Edit => 230.0,
            Self::View => 230.0,
            Self::Scenario => 240.0,
            Self::Tools => 250.0,
            Self::Help => 240.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolsTab {
    Import,
    Kernels,
    Ai,
    Standards,
    Knowledge,
}

impl ToolsTab {
    const ALL: [Self; 5] = [Self::Import, Self::Kernels, Self::Ai, Self::Standards, Self::Knowledge];

    const fn label_key(self) -> &'static str {
        match self {
            Self::Import => "Import STK .sc",
            Self::Kernels => "SPICE Kernels",
            Self::Ai => "AI Assistant",
            Self::Standards => "Standards Library",
            Self::Knowledge => "Knowledge",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateKind {
    Satellite,
    Facility,
    Target,
    Sensor,
}

pub const CREATE_DIALOG_MIN_WIDTH: f32 = 640.0;
pub const DELETE_CONFIRM_WIDTH: f32 = 420.0;

#[derive(Clone, Debug)]
pub struct CreateDialog {
    pub kind: CreateKind,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub height: f64,
    pub tle1: String,
    pub tle2: String,
    pub parent: String,
    pub half: f64,
    pub az: f64,
    pub el: f64,
    pub body: BodyId,
    pub elements: ElementDraft,
    pub spk_target: String,
    pub use_spk: bool,
    pub use_tle: bool,
}

fn create_dialog_ready(dialog: &CreateDialog) -> bool {
    let __trace = stkcraft_trace::begin(
        "ui::create_dialog_ready",
        || serde_json::json!({"kind":format!("{:?}",dialog.kind),"name_present":!dialog.name.trim().is_empty(),"use_tle":dialog.use_tle,"use_spk":dialog.use_spk,"tle1_present":!dialog.tle1.trim().is_empty(),"tle2_present":!dialog.tle2.trim().is_empty(),"spk_target_parses":dialog.spk_target.trim().parse::<i32>().is_ok(),"parent_present":!dialog.parent.trim().is_empty()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if dialog.name.trim().is_empty() {
            return false;
        }
        match dialog.kind {
            CreateKind::Satellite => {
                if dialog.use_tle {
                    !dialog.tle1.trim().is_empty() && !dialog.tle2.trim().is_empty()
                } else if dialog.use_spk {
                    dialog.spk_target.trim().parse::<i32>().is_ok()
                } else {
                    true
                }
            }
            CreateKind::Sensor => !dialog.parent.trim().is_empty(),
            CreateKind::Facility | CreateKind::Target => true,
        }
    })();
    stkcraft_trace::finish(__trace, || serde_json::json!({"ready":__result}));
    __result
}

impl CreateDialog {
    fn new(kind: CreateKind) -> Self {
        let __trace = stkcraft_trace::begin("ui::CreateDialog::new", || serde_json::json!({"kind":format!("{:?}",kind)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            kind,
            name: String::new(),
            lat: 0.0,
            lon: 0.0,
            height: 0.0,
            tle1: String::new(),
            tle2: String::new(),
            parent: String::new(),
            half: 30.0,
            az: 0.0,
            el: 0.0,
            body: BodyId::Earth,
            elements: ElementDraft::default(),
            spk_target: String::new(),
            use_spk: false,
            use_tle: true,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"kind":format!("{:?}",value.kind),"body":value.body.name(),"latitude":value.lat,"longitude":value.lon,"height":value.height,"use_spk":value.use_spk,"use_tle":value.use_tle})
        });
        __result
    }
}

#[derive(Clone, Debug)]
pub enum PendingFile {
    New,
    Sample,
    OpenDialog,
    Open(std::path::PathBuf),
    Save,
    SaveAsDialog,
    SaveAs(std::path::PathBuf),
}

#[derive(Clone, Debug)]
pub enum ObjectAction {
    Create(CreateKind),
    Rename(String),
    Delete(String),
    ToggleHidden(String),
}

pub struct StkApp {
    engine: Arc<Mutex<Engine>>,
    playing: bool,
    speed: f64,
    view: View,
    camera: Camera,
    universe: UniverseView,
    pending_focus: Option<String>,
    pending_body_focus: Option<String>,
    applied_view: View,
    selected: Option<String>,
    frame_selected: bool,
    zoom_scroll: f32,
    save_path: String,
    status: String,
    central_body: CentralBody,
    central_body_override: bool,
    display_frame: DisplayFrame,
    engine_central_body: Option<String>,
    engine_display_frame: Option<String>,
    eop_summary: String,
    notes: Vec<String>,
    pending_propagator: Option<(String, Propagator)>,
    edit: EditBuffers,
    edit_for: Option<String>,
    pending_edit: Option<PendingEdit>,
    access_from: Option<String>,
    access_to: Option<String>,
    access_min_elevation: f64,
    access_min_elevation_on: bool,
    access_range_min: f64,
    access_range_max: f64,
    access_range_on: bool,
    access_los: bool,
    access_cone_on: bool,
    access_cone_half: f64,
    access_rect_on: bool,
    access_rect_width: f64,
    access_rect_height: f64,
    access_tracking: bool,
    access_windows: Vec<(f64, f64)>,
    access_status: String,
    pending_access_compute: bool,
    pending_export_png: bool,
    report_kind: String,
    report_target: String,
    report_access_to: String,
    report_format: String,
    report_content: String,
    report_status: String,
    report_save_path: String,
    report_chart_format: String,
    report_width: u32,
    report_height: u32,
    stk_import_path: String,
    stk_import_report: String,
    stk_import_status: String,
    kernel_path: String,
    manual_spk_path: String,
    manual_spk_sha256: String,
    manual_spk_loader: manual_spk::ManualSpkLoader,
    kernel_list_text: String,
    kernel_list_generation: Option<usize>,
    kernel_state_text: String,
    kernel_status: String,
    kernel_target: i32,
    kernel_center: i32,
    kernel_gm_body: i32,
    kernel_gm_sha256: String,
    kernel_gm_convention: Option<DynamicalConvention>,
    kernel_et: f64,
    language: Language,
    palette_open: bool,
    palette_query: String,
    about_open: bool,
    ai_consent: bool,
    ai_question: String,
    ai_answer: String,
    ai_citations: String,
    ai_status: String,
    standards_path: String,
    standards_status: String,
    standards_query: String,
    standards_hits: Vec<(String, String, String)>,
    standards_selected: Option<String>,
    standards_result: String,
    knowledge_status: String,
    knowledge_query: String,
    knowledge_hits: Vec<(String, String, String)>,
    knowledge_selected: Option<String>,
    knowledge_detail: String,
    ui_screenshot: Option<std::path::PathBuf>,
    ui_screenshot_size: Option<(u32, u32)>,
    ui_screenshot_requested: bool,
    ui_screenshot_frames: u32,
    ui_screenshot_start: Option<f64>,
    active_tab: RightTab,
    tree_window_open: bool,
    tools_window_open: bool,
    time_window_open: bool,
    status_window_open: bool,
    scene_notes: Vec<String>,
    tools_tab: ToolsTab,
    create_dialog: Option<CreateDialog>,
    rename_target: Option<String>,
    rename_new_name: String,
    pending_object: Option<ObjectAction>,
    pending_file: Option<PendingFile>,
    confirm_discard: Option<PendingFile>,
    confirm_exit: bool,
    allow_close: bool,
    confirm_delete: Option<String>,
    delete_modal_rect: Option<egui::Rect>,
    hidden: std::collections::HashSet<String>,
    dirty: bool,
    shortcuts_open: bool,
    recent_projects: Vec<String>,
    force_menu: Option<ForceMenu>,
    right_scroll_offset: Option<f32>,
    theme_pref: ThemePref,
    brand_image: Option<image::RgbaImage>,
    brand_texture: Option<egui::TextureHandle>,
    brand_icon_sent: bool,
    image_textures: std::collections::HashMap<u64, egui::TextureHandle>,
    pending_body: Option<CentralBody>,
    spice_positions: std::collections::HashMap<String, Vec3>,
    spice_status: String,
    spice_error: Option<String>,
    spice_epoch: Option<stkcraft_time::Epoch>,
    spice_et: Option<f64>,
    trajectory_cache: trajectories::TrajectoryCache,
    gm_validation: gm_validation::GmValidationCache,
    #[cfg(not(target_arch = "wasm32"))]
    managed_kernels: Option<managed_kernels::ManagedKernels>,
    body_trajectories: Vec<stkcraft_ephem::trajectory::BodyTrajectories>,
    scenario_edit: Option<ScenarioEditDraft>,
    satellite_edit: Option<SatelliteEditDraft>,
}

impl StkApp {
    pub fn new(engine: Arc<Mutex<Engine>>) -> Self {
        let __trace = stkcraft_trace::begin("ui::StkApp::new", || serde_json::json!({"engine":"provided"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut app = Self {
                engine,
                playing: false,
                speed: 60.0,
                view: View::Globe,
                camera: Camera::default(),
                universe: UniverseView::default(),
                pending_focus: None,
                pending_body_focus: None,
                applied_view: View::Globe,
                selected: None,
                frame_selected: false,
                zoom_scroll: 0.0,
                save_path: "stkcraft-save.stkcraft".to_string(),
                status: String::new(),
                central_body: CentralBody::Earth,
                central_body_override: false,
                display_frame: DisplayFrame::Icrf,
                engine_central_body: None,
                engine_display_frame: None,
                eop_summary: "EOP: not available (M2 engine pending)".to_string(),
                notes: Vec::new(),
                pending_propagator: None,
                edit: EditBuffers::default(),
                edit_for: None,
                pending_edit: None,
                access_from: None,
                access_to: None,
                access_min_elevation: 10.0,
                access_min_elevation_on: true,
                access_range_min: 0.0,
                access_range_max: 100_000.0,
                access_range_on: false,
                access_los: false,
                access_cone_on: false,
                access_cone_half: 30.0,
                access_rect_on: false,
                access_rect_width: 20.0,
                access_rect_height: 10.0,
                access_tracking: false,
                access_windows: Vec::new(),
                access_status: "Access: not computed".to_string(),
                pending_access_compute: false,
                pending_export_png: false,
                report_kind: "orbit".to_string(),
                report_target: String::new(),
                report_access_to: String::new(),
                report_format: "txt".to_string(),
                report_content: String::new(),
                report_status: "Report: idle".to_string(),
                report_save_path: "report.txt".to_string(),
                report_chart_format: "svg".to_string(),
                report_width: 800,
                report_height: 500,
                stk_import_path: String::new(),
                stk_import_report: String::new(),
                stk_import_status: "STK import: idle".to_string(),
                kernel_path: String::new(),
                manual_spk_path: String::new(),
                manual_spk_sha256: String::new(),
                manual_spk_loader: manual_spk::ManualSpkLoader::default(),
                kernel_list_text: "No kernels loaded".to_string(),
                kernel_list_generation: None,
                kernel_state_text: String::new(),
                kernel_status: "Kernels: idle".to_string(),
                kernel_target: 0,
                kernel_center: 0,
                kernel_gm_body: 399,
                kernel_gm_sha256: String::new(),
                kernel_gm_convention: None,
                kernel_et: 0.0,
                language: Language::from_env(),
                palette_open: false,
                palette_query: String::new(),
                about_open: false,
                ai_consent: false,
                ai_question: String::new(),
                ai_answer: String::new(),
                ai_citations: String::new(),
                ai_status: "AI: idle".to_string(),
                standards_path: String::new(),
                standards_status: "Standards: not mounted".to_string(),
                standards_query: String::new(),
                standards_hits: Vec::new(),
                standards_selected: None,
                standards_result: String::new(),
                knowledge_status: "Knowledge: idle".to_string(),
                knowledge_query: String::new(),
                knowledge_hits: Vec::new(),
                knowledge_selected: None,
                knowledge_detail: String::new(),
                ui_screenshot: None,
                ui_screenshot_size: {
                    let mut args = std::env::args().skip(1);
                    let mut width = None;
                    let mut height = None;
                    while let Some(arg) = args.next() {
                        if arg == "--width" {
                            width = args.next().and_then(|value| value.parse::<u32>().ok());
                        } else if arg == "--height" {
                            height = args.next().and_then(|value| value.parse::<u32>().ok());
                        }
                    }
                    width.zip(height)
                },
                ui_screenshot_requested: false,
                ui_screenshot_frames: 0,
                ui_screenshot_start: None,
                active_tab: RightTab::Properties,
                tree_window_open: true,
                tools_window_open: true,
                time_window_open: false,
                status_window_open: false,
                scene_notes: Vec::new(),
                tools_tab: ToolsTab::Import,
                create_dialog: None,
                rename_target: None,
                rename_new_name: String::new(),
                pending_object: None,
                pending_file: None,
                confirm_discard: None,
                confirm_exit: false,
                allow_close: false,
                confirm_delete: None,
                delete_modal_rect: None,
                hidden: std::collections::HashSet::new(),
                dirty: false,
                shortcuts_open: false,
                recent_projects: Vec::new(),
                force_menu: None,
                right_scroll_offset: None,
                theme_pref: theme::theme_pref(),
                brand_image: brand::load().ok(),
                brand_texture: None,
                brand_icon_sent: false,
                image_textures: std::collections::HashMap::new(),
                pending_body: None,
                spice_positions: std::collections::HashMap::new(),
                spice_status: "Ephemeris: analytic".to_string(),
                spice_error: None,
                spice_epoch: None,
                spice_et: None,
                trajectory_cache: trajectories::TrajectoryCache::default(),
                gm_validation: gm_validation::GmValidationCache::default(),
                #[cfg(not(target_arch = "wasm32"))]
                managed_kernels: None,
                body_trajectories: Vec::new(),
                scenario_edit: None,
                satellite_edit: None,
            };
            {
                let Ok(engine) = app.engine.lock() else {
                    return app;
                };
                app.selected = engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone()));
            }
            app.recent_projects = load_recent_projects();
            app.access_status = app.language.t("Access: not computed").to_string();
            app.report_status = app.language.t("Report: idle").to_string();
            app.stk_import_status = app.language.t("STK import: idle").to_string();
            app.kernel_status = app.language.t("Kernels: idle").to_string();
            app.kernel_list_text = app.language.t("No kernels loaded").to_string();
            app.ai_status = app.language.t("AI: idle").to_string();
            app.standards_status = app.language.t("Standards: not mounted").to_string();
            app.knowledge_status = app.language.t("Knowledge: idle").to_string();
            if let Ok(state) = std::env::var("STKCRAFT_UI_STATE") {
                if state.starts_with("tools") || state.starts_with("access-panel") || state == "report-panel" {
                    app.tools_window_open = true;
                }
                match state.as_str() {
                    "create-satellite" => {
                        let mut dialog = CreateDialog::new(CreateKind::Satellite);
                        dialog.name = "SAT-NEW".to_string();
                        app.create_dialog = Some(dialog);
                    }
                    "empty-scenario" => {
                        {
                            let Ok(mut engine) = app.engine.lock() else {
                                return app;
                            };
                            let _ = engine.execute("scenario.new", &json!({"name": "Empty Scenario"}));
                            let names = engine.scenario.as_ref().map(|scenario| scenario.object_names()).unwrap_or_default();
                            for name in names {
                                let _ = engine.execute("object.delete", &json!({"name": name}));
                            }
                        }
                        app.view = View::Globe;
                        app.selected = None;
                    }
                    "map" | "2d-map" => app.view = View::Map,
                    "orbit2d" => app.view = View::Orbit2d,
                    "solar-system" => app.run_command("view.solar_system"),
                    "file-menu" => app.force_menu = Some(ForceMenu::File),
                    "edit-menu" => app.force_menu = Some(ForceMenu::Edit),
                    "view-menu" => app.force_menu = Some(ForceMenu::View),
                    "scenario-menu" => app.force_menu = Some(ForceMenu::Scenario),
                    "tools-menu" => app.force_menu = Some(ForceMenu::Tools),
                    "help-menu" => app.force_menu = Some(ForceMenu::Help),
                    "delete-confirm" => {
                        app.select_first_satellite();
                        app.confirm_delete = app.selected.clone();
                    }
                    "delete-confirm-facility" => {
                        if let Ok(engine) = app.engine.lock() {
                            app.selected =
                                engine.scenario.as_ref().and_then(|scenario| scenario.facilities.first().map(|facility| facility.name.clone()));
                        }
                        app.confirm_delete = app.selected.clone();
                    }
                    "create-mars-satellite" => {
                        let mut dialog = CreateDialog::new(CreateKind::Satellite);
                        dialog.name = "MARS-NEW".to_string();
                        dialog.body = BodyId::Mars;
                        dialog.use_tle = false;
                        app.create_dialog = Some(dialog);
                    }
                    "status-window" => app.status_window_open = true,
                    "shortcuts" => app.shortcuts_open = true,
                    "time-window" => app.time_window_open = true,
                    "exit-confirm" => {
                        app.dirty = true;
                        app.confirm_exit = true;
                    }
                    "tools" => app.active_tab = RightTab::Tools,
                    "tools-import" => {
                        app.active_tab = RightTab::Tools;
                        app.tools_tab = ToolsTab::Import;
                    }
                    "tools-kernels" => {
                        app.active_tab = RightTab::Tools;
                        app.tools_tab = ToolsTab::Kernels;
                    }
                    "tools-ai" => {
                        app.active_tab = RightTab::Tools;
                        app.tools_tab = ToolsTab::Ai;
                    }
                    "tools-standards" => {
                        app.active_tab = RightTab::Tools;
                        app.tools_tab = ToolsTab::Standards;
                    }
                    "tools-knowledge" => {
                        app.active_tab = RightTab::Tools;
                        app.tools_tab = ToolsTab::Knowledge;
                    }
                    "welcome" => app.view = View::Globe,
                    "about" => app.about_open = true,
                    "scenario-edit" => app.open_scenario_edit(),
                    "satellite-edit" | "edit-satellite" => {
                        app.select_first_satellite();
                        app.open_satellite_edit();
                    }
                    "access-panel" => {
                        app.active_tab = RightTab::Access;
                        if let Ok(engine) = app.engine.lock()
                            && let Some(scenario) = &engine.scenario
                        {
                            app.access_from = scenario.facilities.first().map(|facility| facility.name.clone());
                            app.access_to = scenario.satellites.first().map(|satellite| satellite.name.clone());
                        }
                        app.pending_access_compute = true;
                    }
                    "access-panel-scrolled" => {
                        app.active_tab = RightTab::Access;
                        if let Ok(engine) = app.engine.lock()
                            && let Some(scenario) = &engine.scenario
                        {
                            app.access_from = scenario.facilities.first().map(|facility| facility.name.clone());
                            app.access_to = scenario.satellites.first().map(|satellite| satellite.name.clone());
                        }
                        app.pending_access_compute = true;
                        app.right_scroll_offset = Some(700.0);
                    }
                    "report-panel" => {
                        app.active_tab = RightTab::Report;
                        if let Ok(engine) = app.engine.lock()
                            && let Some(scenario) = &engine.scenario
                        {
                            app.report_target = scenario.satellites.first().map(|satellite| satellite.name.clone()).unwrap_or_default();
                        }
                        app.report_kind = "orbit".to_string();
                        app.report_format = "txt".to_string();
                        app.generate_report();
                    }
                    "galaxy" => app.view = View::Galaxy,
                    _ => {}
                }
            }
            if let Ok(menu) = std::env::var("STKCRAFT_FORCE_MENU") {
                app.force_menu = ForceMenu::parse(&menu);
            }
            app
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"view":format!("{:?}",value.view),"dirty":value.dirty})
        });
        __result
    }

    /// Select the central body for the 3D scene. The app's --body argument is read here because
    /// the app (outside this crate) maps only Earth/Moon/Sun; the catalog knows all 32 bodies.
    pub fn set_central_body(&mut self, body: CentralBody) {
        let __trace = stkcraft_trace::begin("ui::StkApp::set_central_body", || serde_json::json!({"body":body.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let requested = requested_body_from_args().unwrap_or(body);
            self.select_body(requested);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"body":self.central_body.as_str(),"view":format!("{:?}",self.view)})
        });
        __result
    }

    fn select_body(&mut self, body: CentralBody) {
        let __trace = stkcraft_trace::begin("ui::StkApp::select_body", || serde_json::json!({"body":body.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.view = if self.view == View::Orbit2d { View::Orbit2d } else { View::Globe };
            self.applied_view = self.view;
            self.central_body = body;
            self.central_body_override = true;
            self.camera.reset();
            let focused = self.focus_universe(body.body_id());
            self.pending_body_focus = (!focused).then(|| body.body_id().to_string());
            if focused {
                self.status = format!("Body: {} · camera focus", self.body_label(body));
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"body":self.central_body.as_str(),"view":format!("{:?}",self.view),"pending_focus":self.pending_body_focus.is_some()})
        });
        __result
    }

    /// Bind the window's wgpu device to the shared physical scene renderer.
    pub fn attach_gpu(&mut self, state: Option<eframe::egui_wgpu::RenderState>) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::attach_gpu",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "state_present":state.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.universe.attach(state);
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn focus_universe(&mut self, id: &str) -> bool {
        let __trace =
            stkcraft_trace::begin("ui::StkApp::focus_universe", || serde_json::json!({"id_redacted":true,"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let result = {
                let Ok(engine) = self.engine.lock() else { return false };
                self.world_for_view(&engine).map_err(|error| error.to_string()).and_then(|world| {
                    if let Some(notice) = focus_notice(&world.notices, id) {
                        return Err(scene_notice_text(self.language, notice));
                    }
                    self.universe.camera.focus(id, &world).map_err(|error| error.to_string())
                })
            };
            if let Err(err) = result {
                self.status = format!("Focus {id}: {err}");
                return false;
            }
            self.status = format!("Camera focus: {id}");
            true
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"focused":value,"view":format!("{:?}",self.view)})
        });
        __result
    }

    /// Navigate without changing scenario metadata or its time/propagation settings.
    pub fn set_focus(&mut self, id: &str) {
        let __trace = stkcraft_trace::begin("ui::StkApp::set_focus", || serde_json::json!({"focus_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.run_command(&format!("view.focus.{}", id.to_ascii_lowercase()));
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"view":format!("{:?}",self.view)})
        });
        __result
    }

    /// Configure the external NAIF directory; files are verified and loaded on demand.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_kernel_directory(&mut self, path: std::path::PathBuf) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::set_kernel_directory",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match managed_kernels::ManagedKernels::new(path) {
            Ok(manager) => self.managed_kernels = Some(manager),
            Err(error) => self.status = format!("Kernel catalog: {error}"),
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn reset_universe_camera(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::reset_universe_camera",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let target = self.universe.camera.target.clone();
            self.universe.camera = Default::default();
            self.focus_universe(&target);
            self.camera.reset();
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    /// Human label for a body, reporting missing ephemeris when no SPICE state is available.
    fn body_label(&self, body: CentralBody) -> String {
        let __trace = stkcraft_trace::begin("ui::StkApp::body_label", || serde_json::json!({"body":body.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(spec) = BodyCatalog::get(body.body_id()) else { return body.as_str().to_string() };
            let name = self.language.t(spec.name);
            if spec.ephemeris_status() == "unavailable" && !self.spice_positions.contains_key(spec.id) {
                format!("{name} ({})", self.language.t("unavailable"))
            } else {
                name.to_string()
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"label_bytes":value.len(),"label_redacted":true})
        });
        __result
    }

    /// Set the camera yaw/pitch (used by screenshot/review automation).
    pub fn set_camera_angles(&mut self, yaw: f32, pitch: f32) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::set_camera_angles",
            || serde_json::json!({"yaw_rad":stkcraft_trace::number(f64::from(yaw)),"pitch_rad":stkcraft_trace::number(f64::from(pitch))}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if yaw.is_finite() {
                self.camera.yaw = yaw.rem_euclid(std::f32::consts::TAU);
                self.universe.camera.yaw = f64::from(self.camera.yaw);
            }
            if pitch.is_finite() {
                self.camera.pitch = pitch.clamp(-1.45, 1.45);
                self.universe.camera.pitch = f64::from(self.camera.pitch);
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"yaw_rad":self.camera.yaw,"pitch_rad":self.camera.pitch})
        });
        __result
    }

    /// Set the camera zoom (used by screenshot/review automation).
    pub fn set_zoom(&mut self, zoom: f32) {
        let __trace = stkcraft_trace::begin("ui::StkApp::set_zoom", || serde_json::json!({"zoom":stkcraft_trace::number(f64::from(zoom))}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if zoom.is_finite() {
                let previous_zoom = self.camera.zoom;
                self.camera.zoom = zoom.clamp(1e-4, 1e2);
                self.universe.camera.distance_km *= f64::from(previous_zoom) / f64::from(self.camera.zoom);
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"zoom":self.camera.zoom,"distance_km":self.universe.camera.distance_km})
        });
        __result
    }

    /// Request a full-window UI screenshot after the next frame, then close the app.
    pub fn set_ui_screenshot(&mut self, path: std::path::PathBuf) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::set_ui_screenshot",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.ui_screenshot = Some(path);
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn advance(&mut self, dt_seconds: f64) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::advance",
            || serde_json::json!({"dt_seconds":stkcraft_trace::number(dt_seconds),"speed":stkcraft_trace::number(self.speed)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            let range = engine.scenario.as_ref().map(time_range).unwrap_or((0.0, 1.0));
            engine.minutes = advance_minutes(engine.minutes, dt_seconds, self.speed, range);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"completed":true})
        });
        __result
    }

    fn undo(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::undo",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("edit.undo", &Default::default()) {
                Ok(_) => {
                    self.dirty = true;
                    self.status = "Undo".to_string();
                }
                Err(err) => self.status = format!("Undo: {err}"),
            }
            drop(engine);
            self.forget_missing_selection();
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn redo(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::redo",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("edit.redo", &Default::default()) {
                Ok(_) => {
                    self.dirty = true;
                    self.status = "Redo".to_string();
                }
                Err(err) => self.status = format!("Redo: {err}"),
            }
            drop(engine);
            self.forget_missing_selection();
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn forget_missing_selection(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::forget_missing_selection",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(name) = self.selected.clone() else {
                return;
            };
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let exists = engine.scenario.as_ref().is_some_and(|scenario| scenario.object(&name).is_some());
            if !exists {
                self.selected = None;
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn set_unit(&mut self, unit: LengthUnit) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::set_unit",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "unit":unit.symbol()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            self.status = match engine.execute("units.set", &json!({ "lengthUnit": unit.symbol() })) {
                Ok(_) => format!("Unit: {}", unit.symbol()),
                Err(err) => format!("Unit: {err}"),
            };
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn set_time_format(&mut self, format: TimeFormat) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::set_time_format",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "format":format.as_str()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            self.status = match engine.execute("time.format", &json!({ "format": format.as_str() })) {
                Ok(_) => format!("Time format: {}", format.as_str()),
                Err(err) => format!("Time format: {err}"),
            };
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    /// Ask the engine for central body / display frame / EOP state when it exposes it.
    fn sync_engine_display(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::sync_engine_display",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            let Ok(info) = engine.scenario_display_snapshot() else {
                return;
            };
            if let Some(value) = info.get("centralBody").and_then(serde_json::Value::as_str) {
                self.engine_central_body = Some(value.to_string());
                if !self.central_body_override {
                    self.central_body = parse_central_body(value).unwrap_or(self.central_body);
                }
            }
            if let Some(value) = info.get("displayFrame").and_then(serde_json::Value::as_str) {
                self.engine_display_frame = Some(value.to_string());
                if self.display_frame != DisplayFrame::BodyFixed {
                    self.display_frame = parse_display_frame(value).unwrap_or(self.display_frame);
                }
            }
            self.eop_summary = match info.get("eop") {
                Some(serde_json::Value::Object(values)) => {
                    let ut1 = values.get("ut1MinusUtcS").and_then(serde_json::Value::as_f64);
                    let xp = values.get("xpArcsec").and_then(serde_json::Value::as_f64);
                    let yp = values.get("ypArcsec").and_then(serde_json::Value::as_f64);
                    match (ut1, xp, yp) {
                        (Some(ut1), Some(xp), Some(yp)) => format!("EOP: UT1-UTC {ut1:.3} s, xp {xp:.3} as, yp {yp:.3} as"),
                        _ => "EOP: incomplete values".to_string(),
                    }
                }
                Some(serde_json::Value::String(text)) => format!("EOP: {text}"),
                _ => "EOP: default (zero) — configure with eop.set".to_string(),
            };
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    /// Explicit display-frame changes never modify the mission central body.
    fn apply_engine_display(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::apply_engine_display",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let frame = self.display_frame.engine_code();
            if self.display_frame == DisplayFrame::BodyFixed {
                self.status = format!("Display frame: {}", frame_label(self.language, self.display_frame));
                return;
            }
            let Ok(mut engine) = self.engine.lock() else { return };
            self.status = match engine.execute("frame.set", &json!({"frame": frame})) {
                Ok(_) => format!("Display frame: {}", frame_label(self.language, self.display_frame)),
                Err(err) => format!("Display frame: {err}"),
            };
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn apply_edit(&mut self, edit: PendingEdit) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::apply_edit",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let (id, params) = match edit {
                PendingEdit::Facility { name, lat, lon, height, mask } => {
                    ("facility.set", serde_json::json!({"name": name, "latDeg": lat, "lonDeg": lon, "heightKm": height, "elevationMaskDeg": mask}))
                }
                PendingEdit::Target { name, lat, lon, height, mask } => {
                    ("target.set", serde_json::json!({"name": name, "latDeg": lat, "lonDeg": lon, "heightKm": height, "elevationMaskDeg": mask}))
                }
                PendingEdit::Sensor { name, rect, half, half_w, half_h, tracking, target, az, el } => {
                    let mut params = serde_json::json!({"name": name});
                    if rect {
                        params["fovType"] = serde_json::json!("rect");
                        params["halfWidthDeg"] = serde_json::json!(half_w);
                        params["halfHeightDeg"] = serde_json::json!(half_h);
                    } else {
                        params["fovType"] = serde_json::json!("cone");
                        params["halfAngleDeg"] = serde_json::json!(half);
                    }
                    if tracking {
                        params["boresight"] = serde_json::json!("tracking");
                        params["target"] = serde_json::json!(target);
                    } else {
                        params["boresight"] = serde_json::json!("fixed");
                        params["azDeg"] = serde_json::json!(az);
                        params["elDeg"] = serde_json::json!(el);
                    }
                    ("sensor.set", params)
                }
            };
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            self.status = match engine.execute(id, &params) {
                Ok(_) => {
                    self.dirty = true;
                    format!("Applied {id}")
                }
                Err(err) => format!("{id} failed: {err}"),
            };
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn set_propagator(&mut self, name: &str, propagator: Propagator) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::set_propagator",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "propagator":propagator.as_str()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut params = serde_json::json!({"name": name, "propagator": propagator.as_str()});
            if propagator == Propagator::Hpop {
                params["gravityDegree"] = serde_json::json!(8);
                params["drag"] = serde_json::json!(false);
                params["srp"] = serde_json::json!(false);
                params["thirdBody"] = serde_json::json!(false);
                params["stepSeconds"] = serde_json::json!(60.0);
            }
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            self.status = match engine.execute("propagator.set", &params) {
                Ok(_) => {
                    self.dirty = true;
                    format!("Propagator: {} ({})", name, propagator.as_str())
                }
                Err(err) => format!("propagator.set failed: {err}"),
            };
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn access_overlay(&self) -> Option<AccessOverlay> {
        let __trace = stkcraft_trace::begin("ui::StkApp::access_overlay", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let (Some(from), Some(to)) = (self.access_from.clone(), self.access_to.clone()) else {
                return None;
            };
            if self.access_windows.is_empty() {
                return None;
            }
            Some(AccessOverlay { from, to, windows: self.access_windows.clone(), color: [110, 220, 255] })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Some(v) => serde_json::json!({"present":true,"windows":v.windows.len(),"names_redacted":true}),
                None => serde_json::json!({"present":false}),
            }
        });
        __result
    }

    fn compute_access(&mut self, from: &str, to: &str, start_minutes: f64, stop_minutes: f64) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::compute_access",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "start_minutes":stkcraft_trace::number(start_minutes), "stop_minutes":stkcraft_trace::number(stop_minutes)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut constraints = Vec::new();
            if self.access_min_elevation_on {
                constraints.push(serde_json::json!({"type": "minElevation", "minElevationDeg": self.access_min_elevation}));
            }
            if self.access_range_on {
                constraints.push(serde_json::json!({"type": "range", "minKm": self.access_range_min, "maxKm": self.access_range_max}));
            }
            if self.access_los {
                constraints.push(serde_json::json!("los"));
            }
            if self.access_cone_on {
                constraints.push(serde_json::json!({"type": "cone", "halfAngleDeg": self.access_cone_half}));
            }
            if self.access_rect_on {
                constraints
                    .push(serde_json::json!({"type": "rect", "halfWidthDeg": self.access_rect_width, "halfHeightDeg": self.access_rect_height}));
            }
            if self.access_tracking {
                constraints.push(serde_json::json!("tracking"));
            }
            let params = serde_json::json!({
                "from": from,
                "to": to,
                "startMinutes": start_minutes,
                "stopMinutes": stop_minutes,
                "stepSeconds": 60.0,
                "toleranceSeconds": 1.0,
                "constraints": constraints,
            });
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("access.compute", &params) {
                Ok(result) => {
                    let windows = result
                        .get("windows")
                        .and_then(serde_json::Value::as_array)
                        .map(|values| {
                            values
                                .iter()
                                .filter_map(|window| {
                                    let start = window.get("startMinutes").and_then(serde_json::Value::as_f64)?;
                                    let end = window.get("endMinutes").and_then(serde_json::Value::as_f64)?;
                                    Some((start, end))
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    self.access_status = format!("{}: {} {}", self.language.t("Access"), windows.len(), self.language.t("window(s)"));
                    self.access_windows = windows;
                }
                Err(err) => {
                    self.access_windows.clear();
                    self.access_status = format!("Access failed: {err}");
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn apply_preset(&mut self, preset: ViewPreset) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::apply_preset",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "preset":preset.as_str()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            match preset {
                ViewPreset::Inertial => self.display_frame = DisplayFrame::Icrf,
                ViewPreset::EarthFixed => self.display_frame = DisplayFrame::Itrf,
                ViewPreset::TopDown => {}
            }
            self.camera.preset(preset);
            self.universe.camera.yaw = f64::from(self.camera.yaw);
            self.universe.camera.pitch = f64::from(self.camera.pitch);
            self.apply_engine_display();
            self.status = format!("View preset: {} (zoom {:.2})", preset.as_str(), self.camera.zoom);
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn export_png_to(&mut self, path: &str, width: u32, height: u32) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::export_png_to",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "width":width, "height":height}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            let mut options = match universe_scene_options(&mut engine, self.selected.clone()) {
                Ok(options) => options,
                Err(error) => {
                    self.status = format!("Export PNG: {error}");
                    return;
                }
            };
            let Some(scenario) = &engine.scenario else {
                self.status = "Export PNG: no scenario".to_string();
                return;
            };
            if scenario.satellites.iter().any(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_))) {
                self.status = format!(
                    "{}: {}",
                    self.language.t("Export PNG"),
                    self.language.t("Interactive element export unavailable pending background PCK verification")
                );
                return;
            }
            if scenario.satellites.iter().any(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Spk(_))) {
                self.status = format!(
                    "{}: {}",
                    self.language.t("Export PNG"),
                    self.language.t("SPK mission object export unavailable until coordinate-scale-aware states are implemented")
                );
                return;
            }
            options.label_avoidance = true;
            options.map_body = Some(self.central_body.body_id().to_string());
            options.body_trajectories = self.body_trajectories.clone();
            let world = match WorldSnapshot::build_with_resolvers(
                scenario,
                engine.minutes,
                &options,
                &|name, frame, minutes| engine.interactive_mission_state(name, frame, minutes),
                &|body, minutes| engine.mission_host_position(body, minutes),
            ) {
                Ok(world) => world,
                Err(error) => {
                    self.status = format!("{}: {error}", self.language.t("Export PNG"));
                    return;
                }
            };
            if let Some(notice) = world.notices.first() {
                self.status = format!("{}: {}", self.language.t("Export PNG"), scene_notice_text(self.language, notice));
                return;
            }
            self.frame_selected = false;
            #[cfg(not(target_arch = "wasm32"))]
            let overlay = self.access_overlay().filter(|access| access.active_at(engine.minutes));
            if self.view == View::Orbit2d {
                self.status = match stkcraft_render::orbit2d::build(&world, self.central_body.body_id(), width, height, f64::from(self.camera.zoom)) {
                    Ok(mut scene) => {
                        for (index, note) in scene.notes.iter().take(5).enumerate() {
                            scene.labels.push(stkcraft_render::Label {
                                x: 8.0,
                                y: 16.0 + index as f32 * 13.0,
                                text: note.clone(),
                                color: [235, 185, 95],
                            });
                        }
                        match render_png(&scene, width, height, Path::new(path)) {
                            Ok(()) => format!("Exported {path} ({width}x{height})"),
                            Err(error) => format!("Export PNG failed: {error}"),
                        }
                    }
                    Err(error) => format!("Export PNG failed: {error}"),
                };
                return;
            }
            if self.view != View::Map {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.status = match (|| {
                        let mut world = world;
                        if let Some(access) = &overlay {
                            world.add_access(&access.from, &access.to, access.color)?;
                        }
                        let mut camera = self.universe.camera.clone();
                        camera.set_reference(self.display_frame, &world)?;
                        universe::render_png(&world, &camera, width, height, self.selected.as_deref(), Path::new(path))
                    })() {
                        Ok(()) => format!("Exported {path} ({width}x{height})"),
                        Err(err) => format!("Export PNG failed: {err}"),
                    };
                }
                #[cfg(target_arch = "wasm32")]
                {
                    self.status = "3D PNG export is not available on web yet".to_string();
                }
                return;
            }
            let mut scene = build_map_with_options(
                scenario,
                engine.minutes,
                width,
                height,
                &options,
                &|name, frame, t| engine.interactive_mission_state(name, frame, t),
                &|body, t| engine.mission_host_position(body, t),
            );
            for (index, note) in scene.notes.iter().take(4).enumerate() {
                scene.labels.push(stkcraft_render::Label { x: 8.0, y: 16.0 + index as f32 * 13.0, text: note.clone(), color: [235, 185, 95] });
            }
            self.status = match render_png(&scene, width, height, Path::new(path)) {
                Ok(()) => format!("Exported {path} ({width}x{height})"),
                Err(err) => format!("Export PNG failed: {err}"),
            };
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn report_params(&self) -> serde_json::Value {
        let __trace = stkcraft_trace::begin("ui::StkApp::report_params", || serde_json::json!({"report_content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut params = serde_json::json!({
                "kind": self.report_kind,
                "target": self.report_target,
                "format": self.report_format,
            });
            if self.report_kind == "access" {
                params["from"] = serde_json::json!(self.report_target);
                params["to"] = serde_json::json!(self.report_access_to);
            }
            params
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"field_count":value.as_object().map(|v|v.len()),"content_redacted":true})
        });
        __result
    }

    fn generate_report(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::generate_report",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let params = self.report_params();
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("report.generate", &params) {
                Ok(result) => {
                    self.report_content = result.get("content").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                    let rows = result.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0);
                    self.report_status = format!("{}: {} · {}", self.language.t("Report"), rows, self.report_format);
                }
                Err(err) => {
                    self.report_content.clear();
                    self.report_status = format!("{}: {err}", self.language.t("Report failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn save_report(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::save_report",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut params = self.report_params();
            params["path"] = serde_json::json!(self.report_save_path);
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("report.generate", &params) {
                Ok(result) => {
                    let bytes = result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                    self.report_status = format!("{}: {} ({bytes})", self.language.t("Report saved"), self.report_save_path);
                }
                Err(err) => self.report_status = format!("{}: {err}", self.language.t("Report failed")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn export_chart_to(&mut self, path: &str, width: u32, height: u32) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::export_chart_to",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "width":width, "height":height}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut params = self.report_params();
            params["format"] = serde_json::json!(self.report_chart_format);
            params["path"] = serde_json::json!(path);
            params["width"] = serde_json::json!(width);
            params["height"] = serde_json::json!(height);
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("report.chart", &params) {
                Ok(result) => {
                    let bytes = result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                    self.report_status = format!("{}: {path} ({bytes} · {width}x{height})", self.language.t("Chart exported"));
                }
                Err(err) => self.report_status = format!("{}: {err}", self.language.t("Chart export failed")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn export_chart(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::export_chart",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let path = format!("report-chart.{}", self.report_chart_format);
            self.export_chart_to(&path, self.report_width, self.report_height);
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn draw_report(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_report",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.heading(self.language.t("Report"));
            ui.horizontal(|ui| {
                ui.label(self.language.t("Kind"));
                egui::ComboBox::from_id_salt("report-kind").selected_text(report_kind_label(self.language, &self.report_kind)).show_ui(ui, |ui| {
                    for kind in ["orbit", "access", "object"] {
                        ui.selectable_value(&mut self.report_kind, kind.to_string(), report_kind_label(self.language, kind));
                    }
                });
                egui::ComboBox::from_id_salt("report-format").selected_text(&self.report_format).show_ui(ui, |ui| {
                    for format in ["txt", "csv"] {
                        ui.selectable_value(&mut self.report_format, format.to_string(), format);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(if self.report_kind == "access" { self.language.t("From") } else { self.language.t("Target") });
                ui.add(egui::TextEdit::singleline(&mut self.report_target).desired_width(140.0));
            });
            if self.report_kind == "access" {
                ui.horizontal(|ui| {
                    ui.label(self.language.t("To"));
                    ui.add(egui::TextEdit::singleline(&mut self.report_access_to).desired_width(140.0));
                });
            }
            ui.horizontal(|ui| {
                if ui.button(self.language.t("Generate")).clicked() {
                    self.generate_report();
                }
                if ui.button(self.language.t("Save")).clicked() {
                    self.save_report();
                }
                ui.add(egui::TextEdit::singleline(&mut self.report_save_path).desired_width(160.0));
            });
            egui::ScrollArea::vertical().max_height(180.0).id_salt("report-preview").show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.report_content).desired_rows(10).desired_width(f32::INFINITY).interactive(false));
            });
            ui.horizontal(|ui| {
                ui.label(self.language.t("Chart"));
                egui::ComboBox::from_id_salt("chart-format").selected_text(&self.report_chart_format).show_ui(ui, |ui| {
                    for format in ["svg", "png"] {
                        ui.selectable_value(&mut self.report_chart_format, format.to_string(), format);
                    }
                });
                ui.add(egui::DragValue::new(&mut self.report_width).range(1..=4096).prefix("w "));
                ui.add(egui::DragValue::new(&mut self.report_height).range(1..=4096).prefix("h "));
                if ui.button(self.language.t("Export chart")).clicked() {
                    self.export_chart();
                }
            });
            ui.label(&self.report_status);
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn format_import_report(&self, value: &serde_json::Value) -> String {
        let __trace = stkcraft_trace::begin("ui::StkApp::format_import_report", || serde_json::json!({"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut lines = Vec::new();
            let text = |value: &serde_json::Value, key: &str| value.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
            lines.push(format!("{}: {}", self.language.t("root"), text(value, "root")));
            lines.push(format!("{}: {}", self.language.t("main file"), text(value, "mainFile")));
            lines.push(format!("{}: {}", self.language.t("fidelity"), text(value, "fidelity")));
            if let Some(counts) = value.get("counts") {
                lines.push(format!(
                    "{}: {} ({} {}), {} {}",
                    self.language.t("Objects"),
                    counts.get("objects").and_then(serde_json::Value::as_u64).unwrap_or(0),
                    self.language.t("importable"),
                    counts.get("importableObjects").and_then(serde_json::Value::as_u64).unwrap_or(0),
                    self.language.t("unknown items"),
                    counts.get("unknownItems").and_then(serde_json::Value::as_u64).unwrap_or(0)
                ));
            }
            if let Some(scenario) = value.get("scenario").filter(|scenario| scenario.is_object()) {
                lines.push(format!("{}: {} (v{})", self.language.t("Scenario"), text(scenario, "name"), text(scenario, "version")));
            }
            if let Some(objects) = value.get("objects").and_then(serde_json::Value::as_array) {
                for object in objects {
                    lines.push(format!(
                        "  {} [{}] {}={}",
                        text(object, "name"),
                        text(object, "kind"),
                        self.language.t("importable"),
                        object.get("importable").and_then(serde_json::Value::as_bool).unwrap_or(false)
                    ));
                }
            }
            if let Some(items) = value.get("unknownItems").and_then(serde_json::Value::as_array) {
                for item in items {
                    lines.push(format!("  {} {} [{}]: {}", self.language.t("unknown"), text(item, "path"), text(item, "kind"), text(item, "reason")));
                }
            }
            if value.get("imported").and_then(serde_json::Value::as_bool).unwrap_or(false) {
                lines.push(format!(
                    "{}: {}",
                    self.language.t("imported objects"),
                    value.get("importedObjects").and_then(serde_json::Value::as_u64).unwrap_or(0)
                ));
                if let Some(issues) = value.get("importIssues").and_then(serde_json::Value::as_array) {
                    for issue in issues {
                        if let Some(issue) = issue.as_str() {
                            lines.push(format!("  {}: {issue}", self.language.t("issue")));
                        }
                    }
                }
            }
            lines.join("\n")
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"output_bytes":value.len(),"content_redacted":true})
        });
        __result
    }

    fn scan_stk_import(&mut self, import: bool) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::scan_stk_import",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "import":import}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let params = serde_json::json!({"path": self.stk_import_path, "import": import});
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("scenario.import.sc", &params) {
                Ok(result) => {
                    self.stk_import_report = self.format_import_report(&result);
                    let objects = result.get("counts").and_then(|counts| counts.get("Objects")).and_then(serde_json::Value::as_u64).unwrap_or(0);
                    let fidelity = result.get("fidelity").and_then(serde_json::Value::as_str).unwrap_or("?");
                    self.stk_import_status = if import {
                        format!(
                            "{}: {} {} · {} {fidelity}",
                            self.language.t("STK import"),
                            self.language.t("imported"),
                            result.get("importedObjects").and_then(serde_json::Value::as_u64).unwrap_or(0),
                            self.language.t("fidelity")
                        )
                    } else {
                        format!(
                            "{}: {} {objects} · {} {fidelity}",
                            self.language.t("STK import"),
                            self.language.t("scanned"),
                            self.language.t("fidelity")
                        )
                    };
                }
                Err(err) => {
                    self.stk_import_report.clear();
                    self.stk_import_status = format!("{}: {err}", self.language.t("STK import failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn refresh_kernels(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::refresh_kernels",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("kernel.list", &serde_json::Value::Null) {
                Ok(result) => {
                    let mut lines = Vec::new();
                    if let Some(kernels) = result.get("kernels").and_then(serde_json::Value::as_array) {
                        for kernel in kernels {
                            let path = kernel.get("path").and_then(serde_json::Value::as_str).unwrap_or("");
                            let kind = kernel.get("kind").and_then(serde_json::Value::as_str).unwrap_or("");
                            let bytes = kernel.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                            let segments = kernel.get("segments").and_then(serde_json::Value::as_array).map(Vec::len).unwrap_or(0);
                            lines.push(format!("{kind} · {path} · {bytes} · {segments}"));
                        }
                    }
                    self.kernel_list_text = if lines.is_empty() { self.language.t("No kernels loaded").to_string() } else { lines.join("\n") };
                    self.kernel_status =
                        format!("{}: {}", self.language.t("Kernels"), result.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0));
                    self.kernel_list_generation = Some(engine.kernel_generation());
                }
                Err(err) => self.kernel_status = format!("{}: {err}", self.language.t("Kernel list failed")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn refresh_kernels_if_changed(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::refresh_kernels_if_changed",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let generation = self.engine.lock().ok().map(|engine| engine.kernel_generation());
            if generation.is_some() && generation != self.kernel_list_generation {
                self.refresh_kernels();
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn load_kernel(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::load_kernel",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            // Non-SPK expectation rejects a renamed SPK before hashing a potentially huge file on the UI thread.
            let mut params = serde_json::json!({"path": self.kernel_path, "expectedKind": "non-spk"});
            if !self.kernel_gm_sha256.trim().is_empty() {
                params["sha256"] = serde_json::json!(self.kernel_gm_sha256.trim());
            }
            let status = {
                let Ok(mut engine) = self.engine.lock() else {
                    return;
                };
                match engine.execute("kernel.load", &params) {
                    Ok(result) => format!(
                        "{}: {} ({})",
                        self.language.t("Kernel loaded"),
                        result.get("path").and_then(serde_json::Value::as_str).unwrap_or(""),
                        result.get("kind").and_then(serde_json::Value::as_str).unwrap_or("?")
                    ),
                    Err(err) if err.to_string().contains("SPK requires an explicit SHA-256") => {
                        self.language.t("Use the manual SPK fields and expected SHA-256").to_string()
                    }
                    Err(err) => format!("{}: {err}", self.language.t("Kernel load failed")),
                }
            };
            self.refresh_kernels();
            self.kernel_status = status;
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn start_manual_spk(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::start_manual_spk",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let Ok(engine) = self.engine.lock() else { return };
                self.manual_spk_loader.start(&engine, Path::new(&self.manual_spk_path), &self.manual_spk_sha256, ctx);
            }
            #[cfg(target_arch = "wasm32")]
            {
                let _ = ctx;
                self.manual_spk_loader.start_unavailable();
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn query_kernel(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::query_kernel",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let params = serde_json::json!({"target": self.kernel_target, "center": self.kernel_center, "et": self.kernel_et});
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("kernel.state", &params) {
                Ok(result) => {
                    let number = |key: &str| result.get(key).and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN);
                    let Some(sources) = result.get("kernels").and_then(serde_json::Value::as_array) else {
                        self.kernel_state_text.clear();
                        self.kernel_status = self.language.t("Kernel source metadata unavailable").to_string();
                        return;
                    };
                    let mut source_text = Vec::with_capacity(sources.len());
                    for source in sources {
                        let Some((path, hash, origin)) = source
                            .get("path")
                            .and_then(serde_json::Value::as_str)
                            .zip(source.get("sha256").and_then(serde_json::Value::as_str))
                            .zip(source.get("loadOrigin").and_then(serde_json::Value::as_str))
                            .map(|((path, hash), origin)| (path, hash, origin))
                        else {
                            self.kernel_state_text.clear();
                            self.kernel_status = self.language.t("Kernel source metadata unavailable").to_string();
                            return;
                        };
                        let origin_label = match origin {
                            "user-supplied" => self.language.t("User-supplied source"),
                            "managed-catalog" => self.language.t("Managed catalog"),
                            _ => origin,
                        };
                        source_text.push(format!(
                            "{}: {path}\nSHA-256: {hash}\n{}: {origin_label} ({origin})",
                            self.language.t("Kernel path"),
                            self.language.t("Kernel load origin")
                        ));
                    }
                    let Some((coordinate_convention, velocity_scale)) = result
                        .get("coordinateConvention")
                        .and_then(serde_json::Value::as_str)
                        .zip(result.get("velocityTimeScale").and_then(serde_json::Value::as_str))
                    else {
                        self.kernel_state_text.clear();
                        self.kernel_status = self.language.t("Kernel source metadata unavailable").to_string();
                        return;
                    };
                    let sources =
                        if source_text.is_empty() { self.language.t("No contributing kernels").to_string() } else { source_text.join("\n") };
                    let coordinate_label = if coordinate_convention == "unverified" {
                        format!("{} ({coordinate_convention})", self.language.t("Unverified"))
                    } else {
                        coordinate_convention.to_string()
                    };
                    self.kernel_state_text = format!(
                        "target {} center {} et {:.3}\nframe {}\nx {:.6} y {:.6} z {:.6} km\nvx {:.9} vy {:.9} vz {:.9} km/s\n{}: {}\n{}: {}\n{}\n{}",
                        result.get("target").and_then(serde_json::Value::as_i64).unwrap_or(0),
                        result.get("center").and_then(serde_json::Value::as_i64).unwrap_or(0),
                        number("et"),
                        result.get("frame").and_then(serde_json::Value::as_i64).unwrap_or(0),
                        number("x"),
                        number("y"),
                        number("z"),
                        number("vx"),
                        number("vy"),
                        number("vz"),
                        self.language.t("Coordinate convention"),
                        coordinate_label,
                        self.language.t("Velocity time scale"),
                        velocity_scale,
                        sources,
                        self.language.t("SHA-256 confirms content identity, not the source's authority")
                    );
                    self.kernel_status = self.language.t("Kernel state: ok").to_string();
                }
                Err(err) => {
                    self.kernel_state_text.clear();
                    self.kernel_status = format!("{}: {err}", self.language.t("Kernel state failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn bind_kernel_gm(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::bind_kernel_gm",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(convention) = self.kernel_gm_convention else {
                self.kernel_status = self.language.t("Choose a dynamical convention").to_string();
                return;
            };
            if convention == DynamicalConvention::GeocentricTtScaled && self.kernel_gm_body != 399 {
                self.kernel_status = self.language.t("TT dynamical convention requires an Earth host").to_string();
                return;
            }
            let params = serde_json::json!({"body": self.kernel_gm_body, "path": self.kernel_path, "sha256": self.kernel_gm_sha256, "dynamicalConvention": convention});
            let Ok(mut engine) = self.engine.lock() else { return };
            match engine.execute("kernel.bind_gm", &params) {
                Ok(result) => {
                    self.dirty = true;
                    self.kernel_status = format!(
                        "{} · {}: {} · {}",
                        self.language.t("Host GM bound"),
                        self.language.t("User-supplied source"),
                        result.get("variable").and_then(serde_json::Value::as_str).unwrap_or(""),
                        result.get("sha256").and_then(serde_json::Value::as_str).unwrap_or("")
                    );
                }
                Err(error) => self.kernel_status = format!("{}: {error}", self.language.t("Host GM binding failed")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn draw_import(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_import",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.heading(self.language.t("Import STK .sc"));
            ui.horizontal(|ui| {
                ui.label(self.language.t("Path"));
                ui.add(egui::TextEdit::singleline(&mut self.stk_import_path).desired_width(200.0));
            });
            ui.horizontal(|ui| {
                if ui.button(self.language.t("Scan")).clicked() {
                    self.scan_stk_import(false);
                }
                if ui.button(self.language.t("Import")).clicked() {
                    self.scan_stk_import(true);
                }
            });
            ui.label(&self.stk_import_status);
            egui::ScrollArea::vertical().max_height(160.0).id_salt("import-report").show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.stk_import_report).desired_rows(8).desired_width(f32::INFINITY).interactive(false));
            });
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_kernels(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_kernels",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.heading(self.language.t("SPICE Kernels"));
            let manual_pending = self.manual_spk_loader.is_pending();
            ui.label(self.language.t("Manual SPK file"));
            ui.add_enabled(!manual_pending, egui::TextEdit::singleline(&mut self.manual_spk_path).desired_width(280.0));
            ui.label(self.language.t("Expected SPK SHA-256"));
            ui.add_enabled(!manual_pending, egui::TextEdit::singleline(&mut self.manual_spk_sha256).desired_width(280.0));
            ui.label(self.language.t("SHA-256 confirms content identity, not the source's authority"));
            if ui.add_enabled(!self.manual_spk_loader.is_pending(), egui::Button::new(self.language.t("Verify and load SPK"))).clicked() {
                self.start_manual_spk(ui.ctx());
            }
            match &self.manual_spk_loader.status {
                manual_spk::Status::Idle => {}
                #[cfg(not(target_arch = "wasm32"))]
                manual_spk::Status::Pending => {
                    ui.label(self.language.t("Verifying user-provided SPK in background"));
                }
                #[cfg(not(target_arch = "wasm32"))]
                manual_spk::Status::Loaded { path, sha256 } => {
                    ui.label(self.language.t("User-provided SPK loaded; SHA-256 confirms content, not source"));
                    ui.label(format!("{}: {path}", self.language.t("Verified SPK path")));
                    ui.label(format!("SHA-256: {sha256}"));
                    ui.label(self.language.t("The path may later point to changed content"));
                }
                #[cfg(not(target_arch = "wasm32"))]
                manual_spk::Status::Stale => {
                    ui.label(self.language.t("Loaded kernels changed during verification; retry SPK loading"));
                }
                #[cfg(not(target_arch = "wasm32"))]
                manual_spk::Status::Failed(error) => {
                    ui.label(format!("{}: {error}", self.language.t("SPK load failed")));
                }
                #[cfg(target_arch = "wasm32")]
                manual_spk::Status::Unavailable => {
                    ui.label(self.language.t("Manual SPK loading is unavailable on web"));
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(self.language.t("Path"));
                ui.add(egui::TextEdit::singleline(&mut self.kernel_path).desired_width(200.0));
                if ui.button(self.language.t("Load")).clicked() {
                    self.load_kernel();
                }
                if ui.button(self.language.t("Refresh")).clicked() {
                    self.refresh_kernels();
                }
            });
            ui.label(&self.kernel_status);
            ui.horizontal(|ui| {
                if ui.button(self.language.t("Refresh PCK verification")).clicked() {
                    self.gm_validation.invalidate();
                }
                if let Some(snapshot) = self.gm_validation.snapshot() {
                    ui.label(format!(
                        "{}: {} · {}",
                        self.language.t("PCK snapshot checked at"),
                        snapshot.checked_utc(),
                        self.language.t("Source file may have changed")
                    ));
                } else {
                    ui.label(self.language.t("PCK snapshot unavailable or pending"));
                }
            });
            ui.horizontal(|ui| {
                ui.label("SHA-256");
                ui.add(egui::TextEdit::singleline(&mut self.kernel_gm_sha256).desired_width(300.0));
            });
            draw_dynamical_convention(ui, self.language, "gm-convention", &mut self.kernel_gm_convention);
            ui.horizontal(|ui| {
                ui.label(self.language.t("Host NAIF ID"));
                ui.add(egui::DragValue::new(&mut self.kernel_gm_body).range(-1_000_000..=1_000_000));
                if ui.button(self.language.t("Bind host GM")).clicked() {
                    self.bind_kernel_gm();
                }
            });
            egui::ScrollArea::vertical().max_height(90.0).id_salt("kernel-list").show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.kernel_list_text).desired_rows(3).desired_width(f32::INFINITY).interactive(false));
            });
            ui.separator();
            ui.label(self.language.t("SPK state query"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut self.kernel_target).range(-1_000_000..=1_000_000).prefix("target "));
                ui.add(egui::DragValue::new(&mut self.kernel_center).range(-1_000_000..=1_000_000).prefix("center "));
                ui.add(egui::DragValue::new(&mut self.kernel_et).speed(1.0).prefix("et "));
                if ui.button(self.language.t("Query")).clicked() {
                    self.query_kernel();
                }
            });
            ui.add(egui::TextEdit::multiline(&mut self.kernel_state_text).desired_rows(8).desired_width(f32::INFINITY).interactive(false));
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn filtered_commands(&self) -> Vec<(String, String, String)> {
        let __trace = stkcraft_trace::begin("ui::StkApp::filtered_commands", || serde_json::json!({"search_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(engine) = self.engine.lock() else {
                return Vec::new();
            };
            let query = self.palette_query.trim().to_ascii_lowercase();
            engine
                .commands()
                .iter()
                .filter(|command| {
                    query.is_empty()
                        || command.id.to_ascii_lowercase().contains(&query)
                        || command.label.to_ascii_lowercase().contains(&query)
                        || command.menu.to_ascii_lowercase().contains(&query)
                })
                .map(|command| (command.id.to_string(), command.label.to_string(), command.menu.to_string()))
                .chain(
                    menus::navigation_commands()
                        .into_iter()
                        .filter(|(id, label, _)| {
                            query.is_empty() || id.to_ascii_lowercase().contains(&query) || label.to_ascii_lowercase().contains(&query)
                        })
                        .map(|(id, label, menu)| (id.to_string(), label.to_string(), menu.to_string())),
                )
                .collect()
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"count":value.len(),"content_redacted":true})
        });
        __result
    }

    fn run_command(&mut self, id: &str) {
        let __trace =
            stkcraft_trace::begin("ui::StkApp::run_command", || serde_json::json!({"command_redacted":true,"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            match id {
                "kernel.bind_gm" | "kernel.load" => {
                    self.active_tab = RightTab::Tools;
                    self.tools_tab = ToolsTab::Kernels;
                    self.tools_window_open = true;
                    return;
                }
                "ui.window.tree" => {
                    self.tree_window_open = !self.tree_window_open;
                    return;
                }
                "ui.window.tools" => {
                    if self.tools_window_open && self.active_tab == RightTab::Properties {
                        self.tools_window_open = false;
                    } else {
                        self.active_tab = RightTab::Properties;
                        self.tools_window_open = true;
                    }
                    return;
                }
                "ui.window.time" => {
                    self.time_window_open = !self.time_window_open;
                    return;
                }
                _ => {}
            }
            if let Some(id) = id.strip_prefix("view.focus.") {
                self.view = if self.view == View::Orbit2d { View::Orbit2d } else { View::Globe };
                self.applied_view = self.view;
                self.central_body_override = true;
                if let Some(body) = CentralBody::from_id(id) {
                    self.central_body = body;
                }
                let focused = self.focus_universe(id);
                self.pending_body_focus = (!focused).then(|| id.to_string());
                return;
            }
            if matches!(id, "view.solar_system" | "view.solar_inner" | "view.galaxy") {
                self.pending_body_focus = None;
                self.view = if id == "view.galaxy" { View::Galaxy } else { View::SolarSystem };
                self.applied_view = self.view;
                self.camera.reset();
                self.camera.pitch = 0.85;
                let target = if id == "view.galaxy" { "milky-way" } else { "solar-system" };
                self.focus_universe(target);
                if id == "view.solar_inner" {
                    self.camera.zoom = 20.0;
                    self.universe.camera.distance_km /= 20.0;
                }
                return;
            }
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            let label = engine.commands().iter().find(|command| command.id == id).map(|command| command.label.to_string());
            match engine.execute(id, &serde_json::json!({})) {
                Ok(_) => {
                    self.status = match label {
                        Some(label) => format!("Command: {label} ({id})"),
                        None => format!("Command: {id}"),
                    }
                }
                Err(err) => self.status = format!("Command {id} failed: {err}"),
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty})
        });
        __result
    }

    fn about_lines(&self) -> Vec<String> {
        let __trace = stkcraft_trace::begin("ui::StkApp::about_lines", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let command_count = self.engine.lock().map(|engine| engine.commands().len()).unwrap_or(0);
            vec![
                format!("STKCraft {}", env!("CARGO_PKG_VERSION")),
                format!("Commit: {}", option_env!("STKCRAFT_BUILD_SHA").unwrap_or("unknown")),
                format!("Build date: {}", option_env!("STKCRAFT_BUILD_DATE").unwrap_or("unknown")),
                format!("Profile: {}", if cfg!(debug_assertions) { "debug" } else { "release" }),
                format!("Target: {}-{}", std::env::consts::OS, std::env::consts::ARCH),
                format!("Commands: {command_count}"),
                format!("Theme: {} ({:?})", self.theme_pref.as_str(), theme::active()),
                match fonts::status() {
                    Some(status) => {
                        let font_name = |path: Option<&str>| {
                            path.and_then(|path| Path::new(path).file_name()).and_then(|name| name.to_str()).unwrap_or("none").to_string()
                        };
                        format!(
                            "Fonts: ui={} · chinese={} · japanese={} · korean={} · extra={}",
                            font_name(status.ui.as_deref()),
                            font_name(status.cjk.as_deref()),
                            font_name(status.japanese.as_deref()),
                            font_name(status.korean.as_deref()),
                            status.families.len()
                        )
                    }
                    None => "Fonts: not installed".to_string(),
                },
            ]
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"lines":value.len(),"content_redacted":true})
        });
        __result
    }

    fn draw_palette(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_palette", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let title = self.language.t("Command palette").to_string();
            let hint = self.language.t("Search commands").to_string();
            let empty = self.language.t("No matching commands").to_string();
            let commands = self.filtered_commands();
            let mut open = self.palette_open;
            let mut execute: Option<String> = None;
            egui::Window::new(title).open(&mut open).collapsible(false).default_width(560.0).show(ctx, |ui| {
                ui.label(hint);
                ui.add(egui::TextEdit::singleline(&mut self.palette_query).desired_width(f32::INFINITY).hint_text("id / label / menu"));
                ui.separator();
                egui::ScrollArea::vertical().max_height(320.0).id_salt("palette-results").show(ui, |ui| {
                    if commands.is_empty() {
                        ui.label(empty);
                    }
                    for (id, label, menu) in &commands {
                        if ui.selectable_label(false, format!("{label}  [{id}]  · {menu}")).clicked() {
                            execute = Some(id.clone());
                        }
                    }
                });
            });
            self.palette_open = open;
            if let Some(id) = execute {
                self.palette_open = false;
                self.run_command(&id);
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_about(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_about", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let title = self.language.t("About").to_string();
            let close = self.language.t("Close").to_string();
            let lines = self.about_lines();
            let texture = self.brand_texture.clone();
            let mut open = self.about_open;
            let mut close_requested = false;
            egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                match &texture {
                    Some(texture) => {
                        ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(56.0, 56.0)));
                        ui.separator();
                    }
                    None => {
                        icons::show(ui, icons::Icon::Brand, 48.0, Color32::from_rgb(120, 190, 240));
                        ui.separator();
                    }
                }
                for line in &lines {
                    ui.label(line);
                }
                ui.separator();
                if ui.button(close).clicked() {
                    close_requested = true;
                }
            });
            self.about_open = open && !close_requested;
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn refresh_ai_status(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::refresh_ai_status",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("ai.status", &serde_json::Value::Null) {
                Ok(result) => {
                    self.ai_status = format!(
                        "{}: enabled={} provider={} model={} key={} standardsMounted={}",
                        self.language.t("AI"),
                        result.get("enabled").and_then(serde_json::Value::as_bool).unwrap_or(false),
                        result.get("provider").and_then(serde_json::Value::as_str).unwrap_or("?"),
                        result.get("model").and_then(serde_json::Value::as_str).unwrap_or("?"),
                        result.get("keyAvailable").and_then(serde_json::Value::as_bool).unwrap_or(false),
                        result.get("standardsMounted").and_then(serde_json::Value::as_bool).unwrap_or(false),
                    );
                }
                Err(err) => self.ai_status = format!("{}: {err}", self.language.t("AI status failed")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn enable_ai(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::enable_ai",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            engine.set_ai_enabled(true);
            self.ai_status = self.language.t("AI: local mock enabled").to_string();
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn ask_ai(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::ask_ai",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let params = serde_json::json!({"question": self.ai_question, "consent": self.ai_consent});
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("ai.ask", &params) {
                Ok(result) => {
                    self.ai_answer = result.get("text").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                    let mut citations = Vec::new();
                    if let Some(values) = result.get("Citations").and_then(serde_json::Value::as_array) {
                        for citation in values {
                            let text = |key: &str| citation.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                            citations.push(format!(
                                "{} — {} (v{}, {} {})",
                                text("title"),
                                text("path"),
                                text("Version"),
                                self.language.t("license"),
                                text("license")
                            ));
                        }
                    }
                    self.ai_status = format!("{}: {} {}", self.language.t("AI"), self.language.t("citations"), citations.len());
                    self.ai_citations = citations.join("\n");
                }
                Err(err) => {
                    self.ai_answer.clear();
                    self.ai_citations.clear();
                    self.ai_status = format!("{}: {err}", self.language.t("AI failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn mount_standards(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::mount_standards",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let params = serde_json::json!({"path": self.standards_path});
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("standards.mount", &params) {
                Ok(result) => {
                    self.standards_status = format!(
                        "{}: {} · {} · {}",
                        self.language.t("Standards"),
                        result.get("documents").and_then(serde_json::Value::as_u64).unwrap_or(0),
                        result.get("skipped").and_then(serde_json::Value::as_u64).unwrap_or(0),
                        result.get("root").and_then(serde_json::Value::as_str).unwrap_or(""),
                    );
                    self.standards_hits.clear();
                    self.standards_selected = None;
                    self.standards_result.clear();
                }
                Err(err) => self.standards_status = format!("{}: {err}", self.language.t("Standards mount failed")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn refresh_standards(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::refresh_standards",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("standards.status", &serde_json::Value::Null) {
                Ok(result) => {
                    self.standards_status = if result.get("mounted").and_then(serde_json::Value::as_bool).unwrap_or(false) {
                        format!(
                            "{}: {} · {} · {}",
                            self.language.t("Standards"),
                            result.get("documents").and_then(serde_json::Value::as_u64).unwrap_or(0),
                            result.get("terms").and_then(serde_json::Value::as_u64).unwrap_or(0),
                            result.get("root").and_then(serde_json::Value::as_str).unwrap_or(""),
                        )
                    } else {
                        self.language.t("Standards: not mounted").to_string()
                    };
                }
                Err(err) => self.standards_status = format!("{}: {err}", self.language.t("Standards status failed")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn search_standards(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::search_standards",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let params = serde_json::json!({"query": self.standards_query, "limit": 8});
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("standards.search", &params) {
                Ok(result) => {
                    self.standards_hits.clear();
                    if let Some(hits) = result.get("hits").and_then(serde_json::Value::as_array) {
                        for hit in hits {
                            let path = hit.get("path").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            let title = hit.get("title").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            let snippet = hit.get("snippet").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            self.standards_hits.push((path, title, snippet));
                        }
                    }
                    self.standards_status = format!("{}: {} {}", self.language.t("Standards"), self.standards_hits.len(), self.language.t("hits"));
                    if self.standards_selected.is_none() {
                        self.standards_selected = self.standards_hits.first().map(|hit| hit.0.clone());
                    }
                }
                Err(err) => {
                    self.standards_hits.clear();
                    self.standards_status = format!("{}: {err}", self.language.t("Standards search failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn get_standard(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::get_standard",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(path) = self.standards_selected.clone() else {
                self.standards_result = self.language.t("Select a search hit first").to_string();
                return;
            };
            let params = serde_json::json!({"path": path});
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("standards.get", &params) {
                Ok(result) => {
                    let text = |key: &str| result.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                    let citation = result.get("citation").cloned().unwrap_or(serde_json::Value::Null);
                    let cite = |key: &str| citation.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                    self.standards_result = format!(
                        "{} — {} (v{}, {} {})\n{}: {} · {} · sha256 {}\n{}: {}",
                        text("title"),
                        text("path"),
                        text("Version"),
                        self.language.t("license"),
                        text("license"),
                        self.language.t("Citation"),
                        cite("title"),
                        cite("path"),
                        cite("sha256"),
                        self.language.t("Excerpt"),
                        text("excerpt"),
                    );
                    self.standards_status = format!("{}: {}", self.language.t("Standards loaded"), text("path"));
                }
                Err(err) => {
                    self.standards_result.clear();
                    self.standards_status = format!("{}: {err}", self.language.t("Standards get failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn draw_ai(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_ai",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.heading(self.language.t("AI Assistant"));
            ui.label(&self.ai_status);
            if ui.button(self.language.t("Enable local mock AI")).clicked() {
                self.enable_ai();
            }
            if ui.button(self.language.t("Refresh AI status")).clicked() {
                self.refresh_ai_status();
            }
            ui.checkbox(&mut self.ai_consent, self.language.t("Consent to send the question"));
            ui.horizontal(|ui| {
                ui.label(self.language.t("Ask"));
                ui.add(egui::TextEdit::singleline(&mut self.ai_question).desired_width(180.0));
                if ui.button(self.language.t("Ask")).clicked() {
                    self.ask_ai();
                }
            });
            ui.label(self.language.t("Answer"));
            egui::ScrollArea::vertical().max_height(120.0).id_salt("ai-answer").show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.ai_answer).desired_rows(4).desired_width(f32::INFINITY).interactive(false));
            });
            ui.label(self.language.t("Citations"));
            egui::ScrollArea::vertical().max_height(100.0).id_salt("ai-citations").show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.ai_citations).desired_rows(3).desired_width(f32::INFINITY).interactive(false));
            });
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_standards(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_standards",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.heading(self.language.t("Standards Library"));
            ui.horizontal(|ui| {
                ui.label(self.language.t("Path"));
                ui.add(egui::TextEdit::singleline(&mut self.standards_path).desired_width(180.0));
                if ui.button(self.language.t("Mount")).clicked() {
                    self.mount_standards();
                }
                if ui.button(self.language.t("Refresh")).clicked() {
                    self.refresh_standards();
                }
            });
            ui.label(&self.standards_status);
            ui.horizontal(|ui| {
                ui.label(self.language.t("Search"));
                ui.add(egui::TextEdit::singleline(&mut self.standards_query).desired_width(160.0));
                if ui.button(self.language.t("Search")).clicked() {
                    self.search_standards();
                }
            });
            egui::ScrollArea::vertical().max_height(110.0).id_salt("standards-hits").show(ui, |ui| {
                for (path, title, snippet) in &self.standards_hits {
                    let selected = self.standards_selected.as_deref() == Some(path.as_str());
                    if ui.selectable_label(selected, format!("{title} — {path}")).clicked() {
                        self.standards_selected = Some(path.clone());
                    }
                    if !snippet.is_empty() {
                        ui.small(snippet);
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button(self.language.t("Get document")).clicked() {
                    self.get_standard();
                }
            });
            egui::ScrollArea::vertical().max_height(160.0).id_salt("standards-result").show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.standards_result).desired_rows(6).desired_width(f32::INFINITY).interactive(false));
            });
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn refresh_knowledge(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::refresh_knowledge",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("knowledge.status", &serde_json::Value::Null) {
                Ok(result) => {
                    let number = |key: &str| result.get(key).and_then(serde_json::Value::as_u64).unwrap_or(0);
                    self.knowledge_status = format!(
                        "{}: v{} · {} {} · {} {} · {} {} · {} {} · {} {}",
                        self.language.t("Knowledge"),
                        number("knowledgeVersion"),
                        number("commands"),
                        self.language.t("Commands"),
                        number("objects"),
                        self.language.t("Objects"),
                        number("skills"),
                        self.language.t("skills"),
                        number("formulas"),
                        self.language.t("formulas"),
                        number("docs"),
                        self.language.t("docs"),
                    );
                }
                Err(err) => self.knowledge_status = format!("{}: {err}", self.language.t("Knowledge status failed")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn search_knowledge(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::search_knowledge",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let params = serde_json::json!({"query": self.knowledge_query, "limit": 20});
            let mut auto_load: Option<String> = None;
            {
                let Ok(mut engine) = self.engine.lock() else {
                    return;
                };
                match engine.execute("knowledge.search", &params) {
                    Ok(result) => {
                        self.knowledge_hits.clear();
                        if let Some(hits) = result.get("hits").and_then(serde_json::Value::as_array) {
                            for hit in hits {
                                let kind = hit.get("kind").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                                let id = hit.get("id").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                                let title = hit.get("title").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                                if auto_load.is_none() && matches!(kind.as_str(), "skill" | "object") {
                                    auto_load = Some(id.clone());
                                }
                                self.knowledge_hits.push((kind, id, title));
                            }
                        }
                        let total = result.get("total").and_then(serde_json::Value::as_u64).unwrap_or(self.knowledge_hits.len() as u64);
                        self.knowledge_status =
                            format!("{}: {} {} \"{}\"", self.language.t("Knowledge"), total, self.language.t("hits"), self.knowledge_query);
                    }
                    Err(err) => {
                        self.knowledge_hits.clear();
                        self.knowledge_status = format!("{}: {err}", self.language.t("Knowledge search failed"));
                    }
                }
            }
            if let Some(id) = auto_load {
                let summary = self.knowledge_status.clone();
                self.load_knowledge_skill(&id);
                if !self.knowledge_detail.is_empty() {
                    self.knowledge_status = summary;
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn format_skill(&self, skill: &serde_json::Value) -> String {
        let __trace = stkcraft_trace::begin("ui::StkApp::format_skill", || serde_json::json!({"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let text = |key: &str| skill.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
            let mut lines = Vec::new();
            lines.push(format!("{} — {} ({})", text("displayName"), text("id"), text("Status")));
            lines.push(format!("{}: {}", self.language.t("Object type"), text("objectType")));
            if let Some(parents) = skill.get("parentTypes").and_then(serde_json::Value::as_array) {
                let names: Vec<String> = parents.iter().filter_map(|parent| parent.as_str().map(str::to_string)).collect();
                if !names.is_empty() {
                    lines.push(format!("{}: {}", self.language.t("Parents"), names.join(", ")));
                }
            }
            lines.push(format!("{}:", self.language.t("Commands")));
            if let Some(commands) = skill.get("Commands").and_then(serde_json::Value::as_array) {
                for command in commands {
                    let params: Vec<String> = command
                        .get("requiredParams")
                        .and_then(serde_json::Value::as_array)
                        .map(|values| values.iter().filter_map(|value| value.as_str().map(str::to_string)).collect())
                        .unwrap_or_default();
                    lines.push(format!(
                        "  {} — {} (readOnly={}, params=[{}])",
                        command.get("id").and_then(serde_json::Value::as_str).unwrap_or(""),
                        command.get("label").and_then(serde_json::Value::as_str).unwrap_or(""),
                        command.get("readOnly").and_then(serde_json::Value::as_bool).unwrap_or(true),
                        params.join(", ")
                    ));
                }
            }
            lines.push(format!("{}:", self.language.t("Properties")));
            if let Some(properties) = skill.get("Properties").and_then(serde_json::Value::as_array) {
                for property in properties {
                    let unit = property.get("unit").and_then(serde_json::Value::as_str).unwrap_or("");
                    lines.push(format!(
                        "  {}: {} {} required={} — {}",
                        property.get("key").and_then(serde_json::Value::as_str).unwrap_or(""),
                        property.get("valueType").and_then(serde_json::Value::as_str).unwrap_or(""),
                        if unit.is_empty() { String::new() } else { format!("[{unit}]") },
                        property.get("required").and_then(serde_json::Value::as_bool).unwrap_or(false),
                        property.get("description").and_then(serde_json::Value::as_str).unwrap_or("")
                    ));
                }
            }
            lines.push(format!("{}:", self.language.t("Constraints")));
            if let Some(constraints) = skill.get("constraints").and_then(serde_json::Value::as_array) {
                for constraint in constraints {
                    let fields: Vec<String> = constraint
                        .get("fields")
                        .and_then(serde_json::Value::as_array)
                        .map(|values| values.iter().filter_map(|value| value.as_str().map(str::to_string)).collect())
                        .unwrap_or_default();
                    lines.push(format!(
                        "  {} [{}] — {}",
                        constraint.get("kind").and_then(serde_json::Value::as_str).unwrap_or(""),
                        fields.join(", "),
                        constraint.get("description").and_then(serde_json::Value::as_str).unwrap_or("")
                    ));
                }
            }
            lines.push(format!("{}:", self.language.t("formulas")));
            if let Some(formulas) = skill.get("formulas").and_then(serde_json::Value::as_array) {
                for formula in formulas {
                    lines.push(format!(
                        "  {} — {}",
                        formula.get("id").and_then(serde_json::Value::as_str).unwrap_or(""),
                        formula.get("role").and_then(serde_json::Value::as_str).unwrap_or("")
                    ));
                }
            }
            lines.push(format!("{}:", self.language.t("docs")));
            if let Some(docs) = skill.get("docs").and_then(serde_json::Value::as_array) {
                for doc in docs {
                    let anchor = doc.get("anchor").and_then(serde_json::Value::as_str).unwrap_or("");
                    lines.push(format!(
                        "  {} — {}{}",
                        doc.get("title").and_then(serde_json::Value::as_str).unwrap_or(""),
                        doc.get("path").and_then(serde_json::Value::as_str).unwrap_or(""),
                        if anchor.is_empty() { String::new() } else { format!("#{anchor}") }
                    ));
                }
            }
            lines.join("\n")
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"output_bytes":value.len(),"content_redacted":true})
        });
        __result
    }

    fn load_knowledge_skill(&mut self, id: &str) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::load_knowledge_skill",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let params = serde_json::json!({"id": id});
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("knowledge.skill", &params) {
                Ok(result) => {
                    self.knowledge_detail = self.format_skill(&result);
                    self.knowledge_status = format!("{}: {id}", self.language.t("Knowledge loaded"));
                }
                Err(err) => {
                    self.knowledge_detail.clear();
                    self.knowledge_status = format!("{}: {err}", self.language.t("Knowledge skill failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn draw_knowledge(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_knowledge",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.heading(self.language.t("Knowledge"));
            ui.horizontal(|ui| {
                if ui.button(self.language.t("Refresh")).clicked() {
                    self.refresh_knowledge();
                }
                ui.label(&self.knowledge_status);
            });
            ui.horizontal(|ui| {
                ui.label(self.language.t("Search"));
                ui.add(egui::TextEdit::singleline(&mut self.knowledge_query).desired_width(160.0));
                if ui.button(self.language.t("Search")).clicked() {
                    self.search_knowledge();
                }
            });
            let hits = self.knowledge_hits.clone();
            let mut selected_change: Option<String> = None;
            let mut load: Option<String> = None;
            egui::ScrollArea::vertical().max_height(110.0).id_salt("knowledge-hits").show(ui, |ui| {
                for (kind, id, title) in &hits {
                    let selected = self.knowledge_selected.as_deref() == Some(id.as_str());
                    if ui.selectable_label(selected, format!("[{kind}] {title} — {id}")).clicked() {
                        selected_change = Some(id.clone());
                        if matches!(kind.as_str(), "skill" | "object") {
                            load = Some(id.clone());
                        }
                    }
                }
            });
            if let Some(id) = selected_change {
                self.knowledge_selected = Some(id);
            }
            if let Some(id) = load {
                self.load_knowledge_skill(&id);
            }
            ui.label(self.language.t("Skill details"));
            egui::ScrollArea::vertical().max_height(260.0).id_salt("knowledge-detail").show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.knowledge_detail).desired_rows(12).desired_width(f32::INFINITY).interactive(false));
            });
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_access(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_access",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.heading(self.language.t("Access"));
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let Some(scenario) = &engine.scenario else {
                return;
            };
            let names: Vec<String> = scenario
                .satellites
                .iter()
                .map(|object| object.name.clone())
                .chain(scenario.facilities.iter().map(|object| object.name.clone()))
                .chain(scenario.sensors.iter().map(|object| object.name.clone()))
                .collect();
            if self.access_from.is_none() {
                self.access_from = scenario
                    .facilities
                    .first()
                    .map(|object| object.name.clone())
                    .or_else(|| scenario.satellites.first().map(|object| object.name.clone()));
            }
            if self.access_to.is_none() {
                self.access_to = scenario.satellites.first().map(|object| object.name.clone());
            }
            ui.horizontal(|ui| {
                ui.label(self.language.t("From"));
                let mut from = self.access_from.clone();
                egui::ComboBox::from_id_salt("access-from").selected_text(from.clone().unwrap_or_else(|| "—".to_string())).show_ui(ui, |ui| {
                    for name in &names {
                        ui.selectable_value(&mut from, Some(name.clone()), name);
                    }
                });
                self.access_from = from;
            });
            ui.horizontal(|ui| {
                ui.label(self.language.t("To"));
                let mut to = self.access_to.clone();
                egui::ComboBox::from_id_salt("access-to").selected_text(to.clone().unwrap_or_else(|| "—".to_string())).show_ui(ui, |ui| {
                    for name in &names {
                        ui.selectable_value(&mut to, Some(name.clone()), name);
                    }
                });
                self.access_to = to;
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.access_min_elevation_on, self.language.t("min elevation"));
                ui.add(egui::DragValue::new(&mut self.access_min_elevation).speed(0.5).suffix(" deg"));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.access_range_on, self.language.t("range"));
                ui.add(egui::DragValue::new(&mut self.access_range_min).speed(10.0).prefix(format!("{} ", self.language.t("min"))).suffix(" km"));
                ui.add(egui::DragValue::new(&mut self.access_range_max).speed(10.0).prefix(format!("{} ", self.language.t("max"))).suffix(" km"));
            });
            ui.checkbox(&mut self.access_los, self.language.t("line of sight (Earth occultation)"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.access_cone_on, self.language.t("cone"));
                ui.add(egui::DragValue::new(&mut self.access_cone_half).speed(0.5).suffix(format!(" ° {}", self.language.t("half-angle"))));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.access_rect_on, self.language.t("rect"));
                ui.add(egui::DragValue::new(&mut self.access_rect_width).speed(0.5).suffix(format!(" ° {}", self.language.t("half-width"))));
                ui.add(egui::DragValue::new(&mut self.access_rect_height).speed(0.5).suffix(format!(" ° {}", self.language.t("half-height"))));
            });
            ui.checkbox(&mut self.access_tracking, self.language.t("tracking"));
            if ui.button(self.language.t("Compute access")).clicked() {
                self.pending_access_compute = true;
            }
            ui.label(&self.access_status);
            for (index, (start, stop)) in self.access_windows.iter().enumerate().take(24) {
                let format_offset = |minutes: f64| {
                    stkcraft_time::TimeSpan::from_seconds_f64(minutes * 60.0)
                        .and_then(|span| scenario.epoch.checked_add(span))
                        .map(|epoch| format_clock(scenario, epoch))
                        .unwrap_or_else(|_| "—".into())
                };
                let start_text = format_offset(*start);
                let stop_text = format_offset(*stop);
                ui.label(format!("#{} {} → {} ({:.1} min)", index + 1, start_text, stop_text, stop - start));
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn remember_recent(&mut self, path: &Path) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::remember_recent",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let text = path.to_string_lossy().to_string();
            self.recent_projects.retain(|existing| existing != &text);
            self.recent_projects.insert(0, text);
            self.recent_projects.truncate(8);
            save_recent_projects(&self.recent_projects);
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn select_first_satellite(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::select_first_satellite",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let name =
                self.engine.lock().ok().and_then(|engine| {
                    engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone()))
                });
            self.selected = name;
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn new_scenario(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::new_scenario",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let name = self.language.t("New Scenario").to_string();
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("scenario.new", &json!({"name": name})) {
                Ok(_) => {
                    self.selected = None;
                    self.dirty = false;
                    self.save_path.clear();
                    self.status = self.language.t("New Scenario").to_string();
                }
                Err(err) => self.status = format!("{}: {err}", self.language.t("New Scenario")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn sample_scenario(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::sample_scenario",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let result = {
                let Ok(mut engine) = self.engine.lock() else {
                    return;
                };
                engine.execute("scenario.demo", &Default::default()).or_else(|_| engine.execute("scenario.sample", &Default::default()))
            };
            match result {
                Ok(_) => {
                    self.select_first_satellite();
                    self.dirty = false;
                    self.status = self.language.t("Load sample").to_string();
                }
                Err(err) => self.status = format!("{}: {err}", self.language.t("Load sample")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn open_path(&mut self, path: &std::path::Path) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::open_path",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let result = {
                let Ok(mut engine) = self.engine.lock() else {
                    return;
                };
                engine.execute("scenario.load", &json!({"path": path.to_string_lossy()}))
            };
            match result {
                Ok(info) => {
                    self.select_first_satellite();
                    self.dirty = false;
                    self.save_path = path.to_string_lossy().to_string();
                    self.remember_recent(path);
                    self.status = format!("{} {}", self.language.t("Open…"), path.display());
                    if let Some(bindings) = info.get("gmBindings").and_then(serde_json::Value::as_array) {
                        let failures: Vec<String> = bindings
                            .iter()
                            .filter_map(|binding| {
                                let status = binding.get("status")?.as_str()?;
                                (!status.starts_with("last check: content matched;"))
                                    .then(|| format!("{}: {status}", binding.get("variable").and_then(serde_json::Value::as_str).unwrap_or("?")))
                            })
                            .collect();
                        if !failures.is_empty() {
                            self.status = format!("{}: {}", self.language.t("PCK binding unavailable"), failures.join("; "));
                        }
                    }
                }
                Err(err) => self.status = format!("{}: {err}", self.language.t("Open…")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn save_to_path(&mut self, path: &std::path::Path) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::save_to_path",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let result = {
                let Ok(mut engine) = self.engine.lock() else {
                    return;
                };
                engine.execute("scenario.save", &json!({"path": path.to_string_lossy()}))
            };
            match result {
                Ok(result) => {
                    self.save_path = path.to_string_lossy().to_string();
                    self.remember_recent(path);
                    self.dirty = false;
                    self.status = format!(
                        "{} {} ({} bytes)",
                        self.language.t("Saved"),
                        path.display(),
                        result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0)
                    );
                }
                Err(err) => self.status = format!("{}: {err}", self.language.t("Save")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn save_current(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::save_current",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let path = self.save_path.trim().to_string();
            if path.is_empty() {
                self.save_as_dialog();
            } else {
                self.save_to_path(std::path::Path::new(&path));
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open_dialog(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::open_dialog",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if let Some(path) = rfd::FileDialog::new().add_filter("STKCraft", &["stkcraft"]).pick_file() {
                self.request_file(PendingFile::Open(path));
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_as_dialog(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::save_as_dialog",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if let Some(path) = rfd::FileDialog::new().add_filter("STKCraft", &["stkcraft"]).save_file() {
                self.request_file(PendingFile::SaveAs(path));
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    #[cfg(target_arch = "wasm32")]
    fn open_dialog(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::open_dialog",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.status = "Opening local files is not available on web yet".to_string();
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    #[cfg(target_arch = "wasm32")]
    fn save_as_dialog(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::save_as_dialog",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.status = "Saving local files is not available on web yet".to_string();
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn request_file(&mut self, action: PendingFile) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::request_file",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.pending_file = Some(action);
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn run_file_action(&mut self, action: PendingFile) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::run_file_action",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match action {
            PendingFile::New => self.new_scenario(),
            PendingFile::Sample => self.sample_scenario(),
            PendingFile::OpenDialog => self.open_dialog(),
            PendingFile::Open(path) => self.open_path(&path),
            PendingFile::Save => self.save_current(),
            PendingFile::SaveAsDialog => self.save_as_dialog(),
            PendingFile::SaveAs(path) => self.save_to_path(&path),
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn begin_create(&mut self, kind: CreateKind) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::begin_create",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true, "kind":format!("{:?}",kind)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.create_dialog = Some(CreateDialog::new(kind));
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn request_object_action(&mut self, action: ObjectAction) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::request_object_action",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.pending_object = Some(action);
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn confirm_delete_object(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::confirm_delete_object",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(name) = self.confirm_delete.take() else {
                return;
            };
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("object.delete", &json!({"name": name})) {
                Ok(_) => {
                    self.dirty = true;
                    if self.selected.as_deref() == Some(name.as_str()) {
                        self.selected = None;
                    }
                    self.hidden.remove(&name);
                    self.status = format!("{} {}", self.language.t("Delete"), name);
                }
                Err(err) => self.status = format!("{}: {err}", self.language.t("Delete")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn cancel_delete_object(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::cancel_delete_object",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.confirm_delete = None;
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn apply_object_action(&mut self, action: ObjectAction) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::apply_object_action",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match action {
            ObjectAction::Create(kind) => self.begin_create(kind),
            ObjectAction::Rename(name) => {
                self.rename_new_name = name.clone();
                self.rename_target = Some(name);
            }
            ObjectAction::Delete(name) => {
                self.confirm_delete = Some(name);
            }
            ObjectAction::ToggleHidden(name) => {
                if self.hidden.contains(&name) {
                    self.hidden.remove(&name);
                } else {
                    self.hidden.insert(name);
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn apply_create_dialog(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::apply_create_dialog",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(dialog) = self.create_dialog.clone() else {
                return;
            };
            let (id, params) = match dialog.kind {
                CreateKind::Satellite if dialog.use_tle => {
                    ("object.create.satellite", json!({"name": dialog.name, "body": body_slug(dialog.body), "tle": [dialog.tle1, dialog.tle2]}))
                }
                CreateKind::Satellite if dialog.use_spk => {
                    let Ok(spk_target) = dialog.spk_target.trim().parse::<i32>() else {
                        self.status = format!("{}: {}", self.language.t("Create object"), self.language.t("SPK target must be an integer"));
                        return;
                    };
                    ("object.create.satellite", json!({"name": dialog.name, "body": body_slug(dialog.body), "spkTarget": spk_target}))
                }
                CreateKind::Satellite => {
                    let elements = match dialog.elements.parse_for_body(self.language, dialog.body) {
                        Ok(elements) => elements,
                        Err(error) => {
                            self.status = format!("{}: {error}", self.language.t("Create object"));
                            return;
                        }
                    };
                    ("object.create.satellite", json!({"name": dialog.name, "body": body_slug(dialog.body), "orbit":elements}))
                }
                CreateKind::Facility => (
                    "object.create.facility",
                    json!({"name": dialog.name, "body": body_slug(dialog.body), "lat": dialog.lat, "lon": dialog.lon, "height": dialog.height}),
                ),
                CreateKind::Target => (
                    "object.create.target",
                    json!({"name": dialog.name, "body": body_slug(dialog.body), "lat": dialog.lat, "lon": dialog.lon, "height": dialog.height}),
                ),
                CreateKind::Sensor => (
                    "object.create.sensor",
                    json!({"name": dialog.name, "parent": dialog.parent, "halfAngleDeg": dialog.half, "azDeg": dialog.az, "elDeg": dialog.el}),
                ),
            };
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute(id, &params) {
                Ok(_) => {
                    self.selected = Some(dialog.name.clone());
                    self.dirty = true;
                    self.create_dialog = None;
                    self.status = format!("{} {}", self.language.t("Create"), dialog.name);
                }
                Err(err) => self.status = format!("{}: {err}", self.language.t("Create object")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn apply_rename(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::apply_rename",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(name) = self.rename_target.clone() else {
                return;
            };
            let new_name = self.rename_new_name.trim().to_string();
            if new_name.is_empty() {
                self.status = format!("{}: empty", self.language.t("Rename"));
                return;
            }
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("object.rename", &json!({"name": name, "newName": new_name})) {
                Ok(_) => {
                    if self.selected.as_deref() == Some(name.as_str()) {
                        self.selected = Some(new_name.clone());
                    }
                    self.hidden.remove(&name);
                    self.rename_target = None;
                    self.dirty = true;
                    self.status = format!("{} {}", self.language.t("Rename"), new_name);
                }
                Err(err) => self.status = format!("{}: {err}", self.language.t("Rename")),
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn ensure_brand(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::ensure_brand",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if self.brand_image.is_none() {
                match brand::load() {
                    Ok(image) => self.brand_image = Some(image),
                    #[cfg(target_arch = "wasm32")]
                    Err(stkcraft_render::ResourceError::Pending(_)) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
                    Err(_) => {}
                }
            }
            if self.brand_texture.is_none()
                && let Some(image) = &self.brand_image
            {
                self.brand_texture = Some(ctx.load_texture("stkcraft-albatross", brand::color_image(image), egui::TextureOptions::LINEAR));
            }
            if !self.brand_icon_sent
                && let Some(image) = &self.brand_image
            {
                let icon = std::sync::Arc::new(brand::icon_data(image));
                ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(icon)));
                self.brand_icon_sent = true;
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn open_scenario_edit(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::open_scenario_edit",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let Some(scenario) = &engine.scenario else {
                return;
            };
            self.scenario_edit = Some(ScenarioEditDraft {
                name: scenario.name.clone(),
                epoch: scenario.epoch.to_utc().map(|utc| utc.format("%Y-%m-%dT%H:%M:%S%.9fZ").to_string()).unwrap_or_default(),
                duration_minutes: scenario.stop.duration_since(scenario.start).map_or(f64::NAN, |span| span.seconds_f64() / 60.0),
                unit: scenario.display.length_unit,
                time_format: scenario.display.time_format,
                error: String::new(),
            });
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn save_scenario_edit(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::save_scenario_edit",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(draft) = self.scenario_edit.clone() else {
                return;
            };
            let params = serde_json::json!({
                "name": draft.name,
                "epoch": draft.epoch,
                "durationMinutes": draft.duration_minutes,
                "lengthUnit": draft.unit.symbol(),
                "timeFormat": draft.time_format.as_str(),
            });
            let result = {
                let Ok(mut engine) = self.engine.lock() else {
                    return;
                };
                engine.execute("scenario.set", &params)
            };
            match result {
                Ok(_) => {
                    self.dirty = true;
                    self.scenario_edit = None;
                    self.status = self.language.t("Scenario updated").to_string();
                }
                Err(error) => {
                    let mut draft = draft;
                    draft.error = error.to_string();
                    self.scenario_edit = Some(draft);
                    self.status = format!("{}: {error}", self.language.t("Scenario update failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn open_satellite_edit(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::open_satellite_edit",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(name) = self.selected.clone() else {
                return;
            };
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let Some(scenario) = &engine.scenario else {
                return;
            };
            let Some(satellite) = scenario.satellites.iter().find(|satellite| satellite.name == name) else {
                return;
            };
            self.satellite_edit = Some(SatelliteEditDraft::from_satellite(satellite));
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn save_satellite_edit(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::save_satellite_edit",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(draft) = self.satellite_edit.clone() else {
                return;
            };
            let mut params = serde_json::json!({
                "name": draft.name,
                "body": body_slug(draft.body),
            });
            if draft.use_tle {
                params["propagator"] = json!(draft.propagator.as_str());
                params["tle1"] = json!(draft.tle1);
                params["tle2"] = json!(draft.tle2);
            } else if draft.use_spk {
                let Ok(spk_target) = draft.spk_target.trim().parse::<i32>() else {
                    let mut draft = draft;
                    draft.error = self.language.t("SPK target must be an integer").to_string();
                    self.satellite_edit = Some(draft);
                    return;
                };
                params["spkTarget"] = json!(spk_target);
            } else {
                let elements = match draft.elements.parse_for_body(self.language, draft.body) {
                    Ok(elements) => elements,
                    Err(error) => {
                        let mut draft = draft;
                        draft.error = error;
                        self.satellite_edit = Some(draft);
                        return;
                    }
                };
                params["orbit"] = json!(elements);
            }
            let result = {
                let Ok(mut engine) = self.engine.lock() else {
                    return;
                };
                engine.execute("satellite.set", &params)
            };
            match result {
                Ok(_) => {
                    self.dirty = true;
                    self.satellite_edit = None;
                    self.status = self.language.t("Satellite updated").to_string();
                }
                Err(error) => {
                    let mut draft = draft;
                    draft.error = error.to_string();
                    self.satellite_edit = Some(draft);
                    self.status = format!("{}: {error}", self.language.t("Satellite update failed"));
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn draw_scenario_edit(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_scenario_edit", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(mut draft) = self.scenario_edit.clone() else {
                return;
            };
            let title = self.language.t("Edit scenario").to_string();
            let save_label = self.language.t("Save").to_string();
            let cancel_label = self.language.t("Cancel").to_string();
            let mut save = false;
            let mut cancel = false;
            egui::Window::new(title).collapsible(false).resizable(false).default_width(460.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(self.language.t("Name"));
                    ui.text_edit_singleline(&mut draft.name);
                });
                ui.horizontal(|ui| {
                    ui.label(self.language.t("Epoch (ISO)"));
                    ui.add(egui::TextEdit::singleline(&mut draft.epoch).desired_width(300.0));
                });
                ui.horizontal(|ui| {
                    ui.label(self.language.t("Duration (minutes)"));
                    ui.add(egui::DragValue::new(&mut draft.duration_minutes).speed(1.0).range(0.0..=100_000_000.0));
                });
                ui.horizontal(|ui| {
                    ui.label(self.language.t("Length unit"));
                    egui::ComboBox::from_id_salt("scenario-unit").selected_text(draft.unit.symbol()).show_ui(ui, |ui| {
                        for candidate in [LengthUnit::Km, LengthUnit::Mi, LengthUnit::Nmi] {
                            ui.selectable_value(&mut draft.unit, candidate, candidate.symbol());
                        }
                    });
                    ui.label(self.language.t("Time format"));
                    egui::ComboBox::from_id_salt("scenario-time-format").selected_text(draft.time_format.as_str()).show_ui(ui, |ui| {
                        for candidate in [TimeFormat::Iso, TimeFormat::UtcG, TimeFormat::Jd, TimeFormat::Mjd] {
                            ui.selectable_value(&mut draft.time_format, candidate, candidate.as_str());
                        }
                    });
                });
                if !draft.error.is_empty() {
                    ui.colored_label(Color32::from_rgb(235, 120, 120), &draft.error);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(save_label).clicked() {
                        save = true;
                    }
                    if ui.button(cancel_label).clicked() {
                        cancel = true;
                    }
                });
            });
            if cancel {
                self.scenario_edit = None;
            } else {
                self.scenario_edit = Some(draft);
                if save {
                    self.save_scenario_edit();
                }
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_satellite_edit(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_satellite_edit", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(mut draft) = self.satellite_edit.clone() else {
                return;
            };
            let title = self.language.t("Edit satellite").to_string();
            let save_label = self.language.t("Save").to_string();
            let ready = satellite_edit_ready(&draft);
            let cancel_label = self.language.t("Cancel").to_string();
            let mut save = false;
            let mut cancel = false;
            let gm_ids: Vec<i32> = self
                .engine
                .lock()
                .ok()
                .and_then(|engine| engine.scenario.as_ref().map(|scenario| scenario.gm_bindings.iter().map(|binding| binding.naif_id).collect()))
                .unwrap_or_default();
            egui::Window::new(title)
                .collapsible(false)
                .resizable(true)
                .default_width(700.0)
                .min_width(CREATE_DIALOG_MIN_WIDTH)
                .default_pos(egui::pos2(290.0, 100.0))
                .show(ctx, |ui| {
                    ui.set_min_width(CREATE_DIALOG_MIN_WIDTH - 20.0);
                    ui.label(format!("{}: {}", self.language.t("Name"), draft.name));
                    ui.horizontal(|ui| {
                        ui.label(self.language.t("Body"));
                        egui::ComboBox::from_id_salt("satellite-edit-body").selected_text(scenario_body_label(self.language, draft.body)).show_ui(
                            ui,
                            |ui| {
                                for body in BodyId::ALL {
                                    ui.selectable_value(&mut draft.body, body, scenario_body_label(self.language, body));
                                }
                            },
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.selectable_label(draft.use_tle, "TLE").clicked() {
                            draft.use_tle = true;
                            draft.use_spk = false;
                        }
                        if ui.selectable_label(!draft.use_tle && !draft.use_spk, self.language.t("Elements")).clicked() {
                            draft.use_tle = false;
                            draft.use_spk = false;
                        }
                        if ui.selectable_label(draft.use_spk, "SPK").clicked() {
                            draft.use_tle = false;
                            draft.use_spk = true;
                        }
                    });
                    if draft.use_tle {
                        ui.label(self.language.t("TLE line 1"));
                        ui.add(egui::TextEdit::singleline(&mut draft.tle1).font(egui::FontId::monospace(12.0)).desired_width(f32::INFINITY));
                        ui.label(self.language.t("TLE line 2"));
                        ui.add(egui::TextEdit::singleline(&mut draft.tle2).font(egui::FontId::monospace(12.0)).desired_width(f32::INFINITY));
                    } else {
                        if draft.use_spk {
                            ui.horizontal(|ui| {
                                ui.label(self.language.t("SPK target"));
                                ui.add(egui::TextEdit::singleline(&mut draft.spk_target).desired_width(120.0));
                            });
                        } else {
                            draft.elements.draw(ui, self.language, "satellite-edit-orbit-fields", gm_ids.contains(&draft.body.naif_id()));
                        }
                    }
                    if draft.use_tle {
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("Propagator"));
                            egui::ComboBox::from_id_salt("satellite-propagator").selected_text(draft.propagator.as_str()).show_ui(ui, |ui| {
                                for candidate in [Propagator::Sgp4, Propagator::TwoBody, Propagator::J2, Propagator::J4, Propagator::Hpop] {
                                    ui.selectable_value(&mut draft.propagator, candidate, candidate.as_str());
                                }
                            });
                        });
                    }
                    if !draft.error.is_empty() {
                        ui.colored_label(Color32::from_rgb(235, 120, 120), &draft.error);
                    }
                    if !ready {
                        ui.colored_label(Color32::from_rgb(220, 175, 120), self.language.t("Required orbital fields are missing"));
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(ready, egui::Button::new(save_label)).clicked() {
                            save = true;
                        }
                        if ui.button(cancel_label).clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                self.satellite_edit = None;
            } else {
                self.satellite_edit = Some(draft);
                if save {
                    self.save_satellite_edit();
                }
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_welcome(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_welcome",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut new_clicked = false;
            let mut open_clicked = false;
            let mut sample_clicked = false;
            let mut open_recent: Option<String> = None;
            ui.add_space(24.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(230.0);
                    if let Some(texture) = &self.brand_texture {
                        ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(72.0, 72.0)));
                    } else {
                        icons::show(ui, icons::Icon::Brand, 64.0, Color32::from_rgb(120, 190, 240));
                    }
                    ui.add_space(8.0);
                    ui.heading(egui::RichText::new("STKCraft").size(30.0));
                    ui.label(
                        egui::RichText::new(self.language.t("Space mission analysis, open and native"))
                            .size(13.0)
                            .color(Color32::from_rgb(150, 175, 200)),
                    );
                });
                ui.add_space(28.0);
                ui.vertical(|ui| {
                    ui.heading(egui::RichText::new(self.language.t("Welcome to STKCraft")).size(24.0));
                    ui.label(self.language.t("Create a new scenario, open a project, or load the sample."));
                    ui.add_space(12.0);
                    ui.horizontal_top(|ui| {
                        let cards = [
                            ("New", "Start a blank mission scenario", icons::Icon::Add, &mut new_clicked),
                            ("Open…", "Open an existing .stkcraft project", icons::Icon::Facility, &mut open_clicked),
                            ("Load sample", "Explore a ready-made demo scenario", icons::Icon::Satellite, &mut sample_clicked),
                        ];
                        for (title_key, desc_key, icon, clicked) in cards {
                            egui::Frame::group(ui.style()).inner_margin(12.0).show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(150.0);
                                    icons::show(ui, icon, 26.0, Color32::from_rgb(130, 190, 235));
                                    ui.add_space(4.0);
                                    ui.heading(egui::RichText::new(self.language.t(title_key)).size(18.0));
                                    ui.label(egui::RichText::new(self.language.t(desc_key)).small().color(Color32::from_rgb(150, 175, 200)));
                                    ui.add_space(4.0);
                                    if ui.button(self.language.t(title_key)).clicked() {
                                        *clicked = true;
                                    }
                                });
                            });
                        }
                    });
                });
                ui.add_space(28.0);
                ui.vertical(|ui| {
                    ui.set_width(210.0);
                    ui.label(egui::RichText::new(self.language.t("Capabilities")).strong());
                    for cap in [
                        "CCSDS-first navigation data",
                        "SPICE kernels and ephemerides",
                        "Access and coverage analysis",
                        "Local, private AI assistance",
                    ] {
                        ui.label(format!("· {}", self.language.t(cap)));
                    }
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new(self.language.t("Recent projects")).strong());
                    if self.recent_projects.is_empty() {
                        ui.label(egui::RichText::new("—").weak());
                    }
                    for path in self.recent_projects.clone().into_iter().take(5) {
                        let label = Path::new(&path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
                        if ui.link(label).on_hover_text(path.clone()).clicked() {
                            open_recent = Some(path);
                        }
                    }
                });
            });
            if new_clicked {
                self.request_file(PendingFile::New);
            }
            if open_clicked {
                self.request_file(PendingFile::OpenDialog);
            }
            if sample_clicked {
                self.request_file(PendingFile::Sample);
            }
            if let Some(path) = open_recent {
                self.request_file(PendingFile::Open(Path::new(&path).to_path_buf()));
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_universe_canvas(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_universe_canvas",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if self.applied_view != self.view {
                let target = match self.view {
                    View::Galaxy => "milky-way".to_string(),
                    View::SolarSystem => "solar-system".to_string(),
                    View::Globe => self.central_body.body_id().to_string(),
                    View::Map | View::Orbit2d => return,
                };
                self.focus_universe(&target);
                self.applied_view = self.view;
            }
            let rect = ui.available_rect_before_wrap();
            let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            let tokens = Tokens::get();
            painter.rect_filled(rect, 0.0, tokens.canvas);
            if rect.width() < 2.0 || rect.height() < 2.0 {
                return;
            }
            let width = rect.width().ceil().clamp(2.0, 4096.0) as u32;
            let height = rect.height().ceil().clamp(2.0, 4096.0) as u32;
            if response.hovered() {
                let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                if scroll.is_finite() && scroll.abs() > 0.0 {
                    self.universe.camera.dolly(f64::from(scroll) * 0.06);
                }
            }
            let delta = ui.input(|input| input.pointer.delta());
            if response.dragged_by(egui::PointerButton::Secondary) {
                self.universe.camera.pan(f64::from(delta.x), f64::from(delta.y), width, height);
            } else if response.dragged_by(egui::PointerButton::Primary) {
                self.universe.camera.orbit(f64::from(delta.x), f64::from(delta.y));
            }
            if response.hovered() && ui.input(|input| input.key_pressed(egui::Key::Home)) {
                self.reset_universe_camera();
            }
            let world = {
                let Ok(engine) = self.engine.lock() else { return };
                if let Some(error) = &self.spice_error {
                    painter.text(rect.center(), Align2::CENTER_CENTER, error, FontId::proportional(15.0), tokens.warn);
                    return;
                }
                if engine.scenario.is_some() && self.spice_epoch != engine.current_epoch().ok() {
                    ui.ctx().request_repaint();
                    return;
                }
                self.world_for_view(&engine)
            };
            let mut world = match world {
                Ok(world) => world,
                Err(err) => {
                    painter.text(rect.center(), Align2::CENTER_CENTER, err.to_string(), FontId::proportional(15.0), tokens.warn);
                    return;
                }
            };
            let focus = self.pending_body_focus.as_deref().unwrap_or(&self.universe.camera.target).to_string();
            if let Some(notice) = focus_notice(&world.notices, &focus) {
                let galley =
                    painter.layout(scene_notice_text(self.language, notice), FontId::proportional(14.0), tokens.warn, (rect.width() - 24.0).max(1.0));
                painter.galley(rect.center() - galley.size() * 0.5, galley, tokens.warn);
                return;
            }
            if self.frame_selected {
                if let Some(id) = self.selected.as_deref()
                    && let Err(err) = self.universe.camera.focus(id, &world)
                {
                    self.status = err.to_string();
                }
                self.frame_selected = false;
            }
            let minutes = self.engine.lock().ok().map(|engine| engine.minutes).unwrap_or(0.0);
            if let Some(access) = self.access_overlay().filter(|access| access.active_at(minutes))
                && let Err(err) = world.add_access(&access.from, &access.to, access.color)
            {
                self.status = err.to_string();
            }
            if let Err(err) = self.universe.camera.set_reference(self.display_frame, &world) {
                self.status = format!("Camera reference: {err}");
                painter.text(rect.center(), Align2::CENTER_CENTER, &self.status, FontId::proportional(14.0), tokens.warn);
                return;
            }
            let frame = match universe::prepare(&world, &self.universe.camera, width, height, self.selected.as_deref()) {
                Ok(frame) => frame,
                Err(err) => {
                    painter.text(rect.center(), Align2::CENTER_CENTER, err.to_string(), FontId::proportional(15.0), tokens.warn);
                    return;
                }
            };
            match self.universe.paint(&painter, rect, &frame, width, height) {
                Ok(true) => {}
                Ok(false) => {
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "3D renderer unavailable: no GPU attached",
                        FontId::proportional(14.0),
                        tokens.warn,
                    );
                }
                Err(err) => {
                    self.status = format!("3D renderer: {err}");
                }
            }
            if (response.clicked() || response.double_clicked())
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let local = pointer - rect.min;
                if let Some(anchor) = frame.pick(local.x, local.y) {
                    if universe::node(&anchor.id).is_some() {
                        self.pending_focus = Some(anchor.id.clone());
                    } else {
                        self.selected = Some(anchor.id.clone());
                        if response.double_clicked()
                            && let Err(err) = self.universe.camera.focus(&anchor.id, &world)
                        {
                            self.status = err.to_string();
                        }
                    }
                }
            }
            // Collision-free label placement is shared by the GUI and exported frame.
            // Keep original anchors for picking; the GPU owns the depth-tested selection ring.
            for anchor in frame.anchors.iter().filter(|anchor| anchor.label_visible) {
                let color = Color32::from_rgb(anchor.color[0], anchor.color[1], anchor.color[2]);
                if (anchor.label_x - anchor.x).hypot(anchor.label_y - anchor.y) > anchor.radius + 18.0 {
                    painter.line_segment(
                        [rect.min + egui::vec2(anchor.x, anchor.y), rect.min + egui::vec2(anchor.label_x, anchor.label_y)],
                        Stroke::new(0.75, color.gamma_multiply(0.45)),
                    );
                }
                let label = if let Some(body) = stkcraft_render::universe::node(&anchor.id).and_then(|node| node.body) {
                    self.language.t(body.name)
                } else {
                    anchor.label.as_str()
                };
                painter.text(rect.min + egui::vec2(anchor.label_x, anchor.label_y), Align2::LEFT_BOTTOM, label, FontId::proportional(11.0), color);
            }
            for label in &frame.reference_labels {
                painter.text(
                    rect.min + egui::vec2(label.x, label.y),
                    Align2::LEFT_BOTTOM,
                    &label.text,
                    FontId::proportional(11.0),
                    Color32::from_rgb(label.color[0], label.color[1], label.color[2]),
                );
            }
            self.scene_notes = prioritized_scene_notes(self.language, &frame.notices, &frame.notes, &focus);
            if self.view == View::SolarSystem {
                self.status = self.language.t("Solar System overview uses analytic ephemeris").to_string();
            }
            self.draw_status_window(ui.ctx());
            painter.text(
                egui::pos2(rect.right() - 10.0, rect.bottom() - 8.0),
                Align2::RIGHT_BOTTOM,
                self.language.t("Drag to orbit · right-drag to pan · scroll to zoom"),
                FontId::proportional(11.0),
                tokens.text_dim,
            );
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn world_for_view(&self, engine: &Engine) -> Result<WorldSnapshot, universe::UniverseError> {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::world_for_view",
            || serde_json::json!({"view":format!("{:?}",self.view),"minutes":stkcraft_trace::number(engine.minutes)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let verified = self.gm_validation.snapshot();
            let mission = verified.and_then(|snapshot| engine.mission_snapshot_from_validation(snapshot).ok());
            let options = SceneOptions {
                selected: self.selected.clone(),
                body_positions: if self.view == View::SolarSystem { Default::default() } else { self.spice_positions.clone() },
                epoch_et: self.spice_et,
                body_trajectories: if self.view == View::SolarSystem { Default::default() } else { self.body_trajectories.clone() },
                orbit_periods_minutes: mission.as_ref().map_or_else(|| engine.mission_orbit_periods(), |mission| mission.orbit_periods()),
                orbit_gm_sources: mission.as_ref().map_or_else(|| engine.mission_orbit_gm_bindings(), |mission| mission.orbit_gm_bindings()),
                ..SceneOptions::default()
            };
            let mut scenario = engine.scenario.clone().unwrap_or_else(|| {
                let mut scenario = Scenario::sample();
                scenario.satellites.clear();
                scenario.facilities.clear();
                scenario.targets.clear();
                scenario.sensors.clear();
                scenario
            });
            for name in &self.hidden {
                let _ = scenario.remove_object(name);
            }
            let result = if engine.scenario.is_some() {
                WorldSnapshot::build_with_resolvers(
                    &scenario,
                    engine.minutes,
                    &options,
                    &|name, frame, minutes| {
                        mission.as_ref().map_or_else(
                            || engine.interactive_mission_state(name, frame, minutes),
                            |mission| mission.mission_state(name, frame, minutes),
                        )
                    },
                    &|body, minutes| engine.mission_host_position(body, minutes),
                )
            } else {
                WorldSnapshot::build_with_resolvers(
                    &scenario,
                    engine.minutes,
                    &options,
                    &|name, frame, minutes| scenario.object_state(name, frame, minutes),
                    &|body, minutes| scenario.body_origin_icrf(body, minutes),
                )
            }?;
            let notices: Vec<_> = result
                .notices
                .iter()
                .map(|notice| match notice {
                    stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id } => (*body_id, *kernel_parent_id),
                })
                .collect();
            let view = match self.view {
                View::SolarSystem => "solar-system",
                View::Globe => "globe",
                View::Orbit2d => "orbit-2d",
                View::Map => "map",
                View::Galaxy => "galaxy",
            };
            engine.record_visualization(
                view,
                self.central_body.body_id(),
                [result.bodies.len(), result.objects.len(), result.paths.len()],
                &notices,
                result.notes.len(),
            );
            Ok(result)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","bodies":v.bodies.len(),"objects":v.objects.len(),"paths":v.paths.len(),"notices":v.notices.len()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    fn draw_status_window(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_status_window",
            || serde_json::json!({"open":self.status_window_open,"notes":self.scene_notes.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !self.status_window_open {
                return;
            }
            let mut open = self.status_window_open;
            egui::Window::new(self.language.t("Status"))
                .id(egui::Id::unique("status-window"))
                .open(&mut open)
                .default_pos(egui::pos2(300.0, 110.0))
                .default_size(egui::vec2(520.0, 300.0))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        if self.scene_notes.is_empty() {
                            ui.label(self.language.t("Status"));
                        } else {
                            for note in &self.scene_notes {
                                ui.label(note);
                            }
                        }
                    });
                });
            self.status_window_open = open;
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"open":self.status_window_open}));
        __result
    }

    fn draw_canvas(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_canvas",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let rect = ui.available_rect_before_wrap();
            if self.view == View::Orbit2d {
                self.draw_orbit2d_canvas(ui);
            } else if self.view != View::Map {
                self.draw_universe_canvas(ui);
            } else {
                self.draw_map_canvas(ui);
            }
            if let Some(snapshot) = self.gm_validation.snapshot()
                && self.engine.lock().ok().is_some_and(|engine| engine.mission_snapshot_from_validation(snapshot).is_ok())
            {
                ui.painter_at(rect).text(
                    rect.left_top() + egui::vec2(8.0, 8.0),
                    Align2::LEFT_TOP,
                    format!(
                        "{}: {} · {} · {}",
                        self.language.t("PCK snapshot checked at"),
                        snapshot.checked_utc(),
                        self.language.t("User-supplied source"),
                        self.language.t("Current source file state not checked")
                    ),
                    FontId::proportional(11.0),
                    Tokens::get().warn,
                );
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(status) = self.managed_kernels.as_ref().and_then(|manager| manager.status.as_ref()) {
                ui.painter_at(rect).text(
                    rect.left_bottom() + egui::vec2(8.0, -8.0),
                    Align2::LEFT_BOTTOM,
                    status,
                    FontId::proportional(11.0),
                    Tokens::get().warn,
                );
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_orbit2d_canvas(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_orbit2d_canvas",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let rect = ui.available_rect_before_wrap();
            let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, Tokens::get().canvas);
            if rect.width() < 2.0 || rect.height() < 2.0 {
                return;
            }
            if response.double_clicked() || ui.input(|input| input.key_pressed(egui::Key::Home)) {
                self.camera.reset();
            }
            if response.hovered() {
                let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                if scroll.is_finite() && scroll.abs() > 0.0 {
                    self.camera.zoom_by(-scroll.signum() * 0.5);
                    self.camera.zoom = self.camera.zoom.clamp(0.05, 1000.0);
                }
            }
            let world = {
                let Ok(engine) = self.engine.lock() else { return };
                if let Some(error) = &self.spice_error {
                    painter.text(rect.center(), Align2::CENTER_CENTER, error, FontId::proportional(15.0), Tokens::get().warn);
                    return;
                }
                if engine.scenario.is_some() && self.spice_epoch != engine.current_epoch().ok() {
                    ui.ctx().request_repaint();
                    return;
                }
                self.world_for_view(&engine)
            };
            let world = match world {
                Ok(world) => world,
                Err(error) => {
                    painter.text(rect.center(), Align2::CENTER_CENTER, error.to_string(), FontId::proportional(15.0), Tokens::get().warn);
                    return;
                }
            };
            if let Some(notice) = focus_notice(&world.notices, self.central_body.body_id()) {
                let color = Tokens::get().warn;
                let galley =
                    painter.layout(scene_notice_text(self.language, notice), FontId::proportional(14.0), color, (rect.width() - 24.0).max(1.0));
                painter.galley(rect.center() - galley.size() * 0.5, galley, color);
                return;
            }
            let scene = {
                stkcraft_render::orbit2d::build(
                    &world,
                    self.central_body.body_id(),
                    rect.width().ceil().clamp(2.0, 4096.0) as u32,
                    rect.height().ceil().clamp(2.0, 4096.0) as u32,
                    f64::from(self.camera.zoom),
                )
            };
            let scene = match scene {
                Ok(scene) => scene,
                Err(error) => {
                    painter.text(rect.center(), Align2::CENTER_CENTER, error.to_string(), FontId::proportional(15.0), Tokens::get().warn);
                    return;
                }
            };
            for line in &scene.lines {
                let color = Color32::from_rgb(line.color[0], line.color[1], line.color[2]);
                for pair in line.points.windows(2) {
                    if let [a, b] = pair {
                        painter.line_segment([rect.min + egui::vec2(a.0, a.1), rect.min + egui::vec2(b.0, b.1)], Stroke::new(line.width, color));
                    }
                }
            }
            for point in &scene.points {
                painter.circle_filled(
                    rect.min + egui::vec2(point.x, point.y),
                    point.radius,
                    Color32::from_rgb(point.color[0], point.color[1], point.color[2]),
                );
            }
            for label in &scene.labels {
                painter.text(
                    rect.min + egui::vec2(label.x, label.y),
                    Align2::LEFT_BOTTOM,
                    &label.text,
                    FontId::proportional(12.0),
                    Color32::from_rgb(label.color[0], label.color[1], label.color[2]),
                );
            }
            self.scene_notes = prioritized_scene_notes(self.language, &scene.notices, &scene.notes, self.central_body.body_id());
            self.draw_status_window(ui.ctx());
            if let Some(status) = &self.trajectory_cache.status {
                painter.text(
                    rect.right_bottom() - egui::vec2(8.0, 8.0),
                    Align2::RIGHT_BOTTOM,
                    status,
                    FontId::proportional(11.0),
                    Tokens::get().text_dim,
                );
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_map_canvas(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_map_canvas",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let rect = ui.available_rect_before_wrap();
            let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
            if response.double_clicked() || ui.input(|input| input.key_pressed(egui::Key::Home)) {
                self.camera.reset();
            }
            if response.hovered() {
                let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                if scroll.abs() > 0.0 {
                    self.zoom_scroll += scroll;
                    if self.zoom_scroll.abs() >= 20.0 {
                        // Wheel up means zoom in; the backend reports content movement, so invert.
                        // One notch is a gentle 1.4^0.5 (~18%) instead of a huge jump.
                        self.camera.zoom_by(-self.zoom_scroll.signum() * 0.5);
                        self.camera.zoom = self.camera.zoom.clamp(0.05, 6.0);
                        // Keep the central body's centre at the viewport centre while zooming.
                        self.camera.pan_x = 0.0;
                        self.camera.pan_y = 0.0;
                        self.zoom_scroll = 0.0;
                    }
                }
            }
            // Use the per-frame pointer delta, not drag_delta() (which is cumulative since press).
            let pointer_delta = ui.input(|input| input.pointer.delta());
            if response.dragged_by(egui::PointerButton::Secondary) {
                self.camera.pan_by(pointer_delta.x, pointer_delta.y);
            } else if response.dragged_by(egui::PointerButton::Primary) && matches!(self.view, View::Globe | View::SolarSystem | View::Galaxy) {
                self.camera.drag(pointer_delta.x, pointer_delta.y);
            }
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 10, 16));
            if rect.width() < 2.0 || rect.height() < 2.0 {
                return;
            }
            // Earth ground positions and access overlays cannot describe another host.
            if self.central_body != CentralBody::Earth {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{} · {}", self.body_label(self.central_body), self.language.t("unavailable")),
                    FontId::proportional(16.0),
                    Tokens::get().warn,
                );
                return;
            }
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let empty_mission = engine.scenario.as_ref().is_some_and(scenario_has_no_objects);
            // The empty workspace can explore a preview epoch without creating or editing a mission.
            let preview = (self.view == View::SolarSystem || (self.view == View::Globe && self.central_body_override)).then(|| {
                let mut preview = Scenario::sample();
                preview.satellites.clear();
                preview.facilities.clear();
                preview.targets.clear();
                preview.sensors.clear();
                preview
            });
            let Some(scenario) = engine.scenario.as_ref().or(preview.as_ref()) else {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    self.language.t("No scenario"),
                    FontId::proportional(18.0),
                    Color32::from_rgb(160, 180, 200),
                );
                return;
            };
            let mut filtered: Option<Scenario> = None;
            if !self.hidden.is_empty() {
                let mut visible = scenario.clone();
                for name in &self.hidden {
                    let _ = visible.remove_object(name);
                }
                filtered = Some(visible);
            }
            let scenario: &Scenario = filtered.as_ref().map_or(scenario, |visible| visible);
            let width = rect.width().max(1.0) as u32;
            let height = rect.height().max(1.0) as u32;
            let overlay = self.access_overlay();
            let mission = self.gm_validation.snapshot().and_then(|snapshot| engine.mission_snapshot_from_validation(snapshot).ok());
            let options = SceneOptions {
                selected: self.selected.clone(),
                label_avoidance: true,
                map_body: Some(self.central_body.body_id().to_string()),
                orbit_periods_minutes: mission.as_ref().map_or_else(|| engine.mission_orbit_periods(), |mission| mission.orbit_periods()),
                orbit_gm_sources: mission.as_ref().map_or_else(|| engine.mission_orbit_gm_bindings(), |mission| mission.orbit_gm_bindings()),
                ..SceneOptions::default()
            };
            self.frame_selected = false;
            let resolve = |name: &str, frame, t| {
                if engine.scenario.is_some() {
                    mission.as_ref().map_or_else(|| engine.interactive_mission_state(name, frame, t), |mission| mission.mission_state(name, frame, t))
                } else {
                    scenario.object_state(name, frame, t)
                }
            };
            let hosts = |body, t| {
                if engine.scenario.is_some() { engine.mission_host_position(body, t) } else { scenario.body_origin_icrf(body, t) }
            };
            let scene = build_map_with_options(scenario, engine.minutes, width, height, &options, &resolve, &hosts);
            if scene.resource_pending {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            let mut textures: Vec<(egui::TextureId, egui::Rect, bool)> = Vec::new();
            for image in &scene.images {
                if image.image_width == 0 || image.image_height == 0 || image.rgba.len() < 4 {
                    continue;
                }
                let key = scene_image_key(image);
                let texture_id = match self.image_textures.get(&key) {
                    Some(handle) => handle.id(),
                    None => {
                        let color = scene_image_texture(image);
                        let handle = ui.ctx().load_texture(format!("scene-image-{key}"), color, egui::TextureOptions::LINEAR);
                        let id = handle.id();
                        if self.image_textures.len() >= 24 {
                            self.image_textures.clear();
                        }
                        self.image_textures.insert(key, handle);
                        id
                    }
                };
                let target = egui::Rect::from_min_size(rect.min + egui::vec2(image.x, image.y), egui::vec2(image.width, image.height));
                textures.push((texture_id, target, image.background));
            }
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            for (texture, target, background) in &textures {
                if *background {
                    painter.image(*texture, *target, uv, Color32::WHITE);
                }
            }
            for (texture, target, background) in &textures {
                if !*background {
                    painter.image(*texture, *target, uv, Color32::WHITE);
                }
            }
            for line in &scene.lines {
                let color = Color32::from_rgb(line.color[0], line.color[1], line.color[2]);
                let stroke = Stroke::new(line.width.max(1.0), color);
                for pair in line.points.windows(2) {
                    if let [a, b] = pair {
                        painter
                            .line_segment([egui::pos2(rect.min.x + a.0, rect.min.y + a.1), egui::pos2(rect.min.x + b.0, rect.min.y + b.1)], stroke);
                    }
                }
            }
            for point in &scene.points {
                let color = Color32::from_rgb(point.color[0], point.color[1], point.color[2]);
                let center = egui::pos2(rect.min.x + point.x, rect.min.y + point.y);
                painter.circle_filled(center, point.radius, color);
                painter.circle_stroke(center, point.radius + 1.5, Stroke::new(1.0, Color32::from_rgb(235, 245, 255)));
            }
            let selected_position = self.selected.as_deref().and_then(|name| map_object_position(name, engine.minutes, width, height, &resolve).ok());
            let mut seen_labels: std::collections::HashSet<&str> = std::collections::HashSet::new();
            let astronomy = !matches!(self.central_body, CentralBody::Earth | CentralBody::Moon | CentralBody::Sun) && self.view == View::Globe;
            let close_view = self.camera.zoom >= 1.5;
            let detail_labels = close_view || astronomy;
            for label in &scene.labels {
                if !seen_labels.insert(label.text.as_str()) {
                    continue;
                }
                if !detail_labels
                    && self.selected.as_deref() != Some(label.text.as_str())
                    && !label.text.contains("AU")
                    && !label.text.contains("km")
                    && BodyCatalog::by_name(&label.text).is_none()
                {
                    continue;
                }
                if astronomy && self.camera.zoom < 0.9 && (label.text.contains("approx") || label.text.contains("近似")) {
                    continue;
                }
                let first_token = label.text.split_whitespace().next().unwrap_or("");
                let is_moon = BodyCatalog::by_name(first_token).map(|spec| spec.is_satellite()).unwrap_or(false);
                if is_moon && !close_view && self.selected.as_deref() != Some(label.text.as_str()) {
                    continue;
                }
                if let (Some(name), Some((sx, sy))) = (self.selected.as_deref(), selected_position)
                    && label.text == name
                {
                    painter.line_segment(
                        [egui::pos2(rect.min.x + label.x, rect.min.y + label.y), egui::pos2(rect.min.x + sx, rect.min.y + sy)],
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(200, 210, 225, 120)),
                    );
                }
                painter.text(
                    egui::pos2(rect.min.x + label.x, rect.min.y + label.y),
                    Align2::LEFT_BOTTOM,
                    &label.text,
                    FontId::proportional(12.0),
                    Color32::from_rgb(label.color[0], label.color[1], label.color[2]),
                );
            }
            if let Some(access) = overlay.as_ref().filter(|access| access.active_at(engine.minutes)) {
                let from = map_object_position(&access.from, engine.minutes, width, height, &resolve);
                let to = map_object_position(&access.to, engine.minutes, width, height, &resolve);
                if let (Ok(from), Ok(to)) = (from, to) {
                    let color = Color32::from_rgb(access.color[0], access.color[1], access.color[2]);
                    painter.line_segment(
                        [egui::pos2(rect.min.x + from.0, rect.min.y + from.1), egui::pos2(rect.min.x + to.0, rect.min.y + to.1)],
                        Stroke::new(2.0, color),
                    );
                    painter.text(
                        egui::pos2(rect.min.x + 0.5 * (from.0 + to.0) + 6.0, rect.min.y + 0.5 * (from.1 + to.1) - 6.0),
                        Align2::LEFT_BOTTOM,
                        "ACCESS",
                        FontId::proportional(11.0),
                        color,
                    );
                }
            }
            if let Some(name) = self.selected.as_deref() {
                let position = map_object_position(name, engine.minutes, width, height, &resolve);
                if let Ok((x, y)) = position {
                    painter.circle_stroke(egui::pos2(rect.min.x + x, rect.min.y + y), 9.0, Stroke::new(2.0, Color32::WHITE));
                }
            }
            self.scene_notes = prioritized_scene_notes(self.language, &scene.notices, &scene.notes, self.central_body.body_id());
            if empty_mission {
                let card = egui::Rect::from_center_size(rect.center(), egui::vec2(540.0, 96.0));
                painter.rect_filled(card, 8.0, Color32::from_rgba_unmultiplied(8, 14, 22, 220));
                painter.text(
                    rect.center() - egui::vec2(0.0, 18.0),
                    Align2::CENTER_CENTER,
                    self.language.t("Empty scenario"),
                    FontId::proportional(22.0),
                    Color32::from_rgb(190, 210, 230),
                );
                painter.text(
                    rect.center() + egui::vec2(0.0, 10.0),
                    Align2::CENTER_CENTER,
                    self.language.t("Add an object from the scenario tree to begin planning."),
                    FontId::proportional(13.0),
                    Color32::from_rgb(145, 170, 195),
                );
            }
            if matches!(self.view, View::Globe | View::SolarSystem | View::Galaxy) {
                painter.text(
                    egui::pos2(rect.right() - 10.0, rect.bottom() - 8.0),
                    Align2::RIGHT_BOTTOM,
                    self.language.t("Drag to orbit · right-drag to pan · scroll to zoom"),
                    FontId::proportional(11.0),
                    Color32::from_rgb(110, 135, 160),
                );
            }
        })();
        self.draw_status_window(ui.ctx());
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn refresh_spice_positions(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::refresh_spice_positions",
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(engine) = self.engine.lock() else { return };
            if engine.scenario.is_none() {
                self.spice_positions.clear();
                self.spice_status = "Ephemeris: analytic".to_string();
                self.spice_error = None;
                self.spice_epoch = None;
                self.spice_et = None;
                return;
            }
            match engine.scene_states() {
                Ok(states) => {
                    self.spice_positions = states.body_positions;
                    self.spice_et = states.epoch_et;
                    self.spice_error = None;
                    self.spice_epoch = engine.current_epoch().ok();
                    self.spice_status = if self.spice_positions.is_empty() {
                        "Ephemeris: analytic".to_string()
                    } else {
                        format!("SPICE: {} bodies", self.spice_positions.len())
                    };
                }
                Err(error) => {
                    self.spice_positions.clear();
                    self.spice_et = None;
                    self.spice_status = format!("SPICE: {error}");
                    self.spice_error = Some(error.to_string());
                    self.spice_epoch = None;
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true,"completed":true}),
        );
        __result
    }

    fn refresh_body_trajectories(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::refresh_body_trajectories",
            || serde_json::json!({"view":format!("{:?}",self.view), "dirty":self.dirty, "selected_present":self.selected.is_some(), "content_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if matches!(self.view, View::Map | View::Galaxy) || self.spice_positions.is_empty() {
                self.body_trajectories.clear();
                return;
            }
            let host_id = if self.view == View::SolarSystem { "sun" } else { self.central_body.body_id() };
            let mut hosts = vec![host_id.to_string()];
            if self.view == View::Globe
                && let Some(parent) = BodyCatalog::get(host_id).and_then(|body| body.parent)
            {
                hosts.push(parent.to_string());
            }
            let Ok(engine) = self.engine.lock() else { return };
            if self.spice_epoch != engine.current_epoch().ok() {
                self.body_trajectories.clear();
                ctx.request_repaint();
                return;
            }
            match engine.current_epoch().and_then(|epoch| engine.spice_et(epoch)) {
                Ok(epoch_et) => {
                    self.body_trajectories = self.trajectory_cache.update(&engine, &hosts, epoch_et, &self.spice_positions, ctx);
                }
                Err(error) => {
                    self.body_trajectories.clear();
                    self.trajectory_cache.status = Some(error.to_string());
                }
            }
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty,"selected_present":self.selected.is_some(),"notice_count":self.notes.len(),"content_redacted":true}),
        );
        __result
    }

    fn draw_tree(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_tree",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let scenario = self.engine.lock().ok().and_then(|engine| engine.scenario.clone());
            if let Some(scenario) = &scenario {
                ui.label(&scenario.name);
                if scenario_has_no_objects(scenario) {
                    ui.label(self.language.t("Empty scenario"));
                    ui.horizontal_wrapped(|ui| {
                        for (kind, label) in [
                            (CreateKind::Satellite, "Add satellite"),
                            (CreateKind::Facility, "Add facility"),
                            (CreateKind::Target, "Add target"),
                            (CreateKind::Sensor, "Add sensor"),
                        ] {
                            if ui.small_button(self.language.t(label)).clicked() {
                                self.create_dialog = Some(CreateDialog::new(kind));
                            }
                        }
                    });
                }
            }
            ui.separator();
            let rows = scenario.as_ref().map(object_tree).unwrap_or_default();
            self.draw_universe_node(ui, "milky-way", &rows, 0);
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_universe_node(&mut self, ui: &mut egui::Ui, id: &str, rows: &[TreeRow], depth: u8) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_universe_node",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height(), "depth":depth, "rows":rows.len(), "id_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            // Catalog ancestry is bounded even if future catalog data accidentally introduces a cycle.
            if depth > 16 {
                return;
            }
            let Some(node) = universe::node(id) else { return };
            let label = match node.body {
                Some(body) => {
                    let quality = if self.spice_positions.contains_key(id) { "kernel" } else { body.ephemeris_status() };
                    format!("{} · {}", self.language.t(body.name), self.language.t(quality))
                }
                None => {
                    if id == "milky-way" {
                        format!("{} · {}", self.language.t("Milky Way"), self.language.t("Schematic hierarchy"))
                    } else {
                        self.language.t("Solar System").to_string()
                    }
                }
            };
            let expanded = matches!(id, "milky-way" | "solar-system" | "sun" | "earth") || rows.iter().any(|row| body_slug(row.body) == id);
            let header = egui::CollapsingHeader::new(label).id_salt(("universe-node", id)).default_open(expanded).show(ui, |ui| {
                for child in universe::nodes().iter().filter(|child| child.parent == Some(id)) {
                    self.draw_universe_node(ui, child.id, rows, depth + 1);
                }
                for row in rows.iter().filter(|row| body_slug(row.body) == id) {
                    self.draw_mission_tree_row(ui, row);
                }
            });
            if header.header_response.clicked() {
                self.pending_focus = Some(id.to_string());
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_mission_tree_row(&mut self, ui: &mut egui::Ui, row: &TreeRow) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_mission_tree_row",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height(), "row_kind":row.kind.as_str(), "depth":row.depth, "row_name_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let name = row.name.clone();
            let hidden = self.hidden.contains(&name);
            let mut context_action: Option<ObjectAction> = None;
            let mut toggle = false;
            ui.horizontal(|ui| {
                ui.add_space(16.0 * row.depth as f32);
                let eye = if hidden { icons::Icon::Hidden } else { icons::Icon::Visible };
                if icons::button(ui, eye, 16.0, self.language.t(if hidden { "show" } else { "hide" })).clicked() {
                    toggle = true;
                }
                let color = Color32::from_rgb(kind_color(row.kind)[0], kind_color(row.kind)[1], kind_color(row.kind)[2]);
                icons::show(ui, icons::kind_icon(row.kind), 16.0, color);
                let label = match row.propagator {
                    Some(propagator) => format!("{} [{}]", row.name, propagator.as_str()),
                    None => row.name.clone(),
                };
                let text = if hidden { egui::RichText::new(label).weak() } else { egui::RichText::new(label) };
                let response = ui.selectable_label(self.selected.as_deref() == Some(name.as_str()), text);
                if response.clicked() {
                    self.selected = Some(name.clone());
                }
                if response.double_clicked() {
                    self.pending_focus = Some(name.clone());
                }
                response.context_menu(|ui| {
                    if ui.button(self.language.t("New satellite")).clicked() {
                        context_action = Some(ObjectAction::Create(CreateKind::Satellite));
                        ui.close();
                    }
                    if ui.button(self.language.t("New facility")).clicked() {
                        context_action = Some(ObjectAction::Create(CreateKind::Facility));
                        ui.close();
                    }
                    if ui.button(self.language.t("New target")).clicked() {
                        context_action = Some(ObjectAction::Create(CreateKind::Target));
                        ui.close();
                    }
                    if ui.button(self.language.t("New sensor")).clicked() {
                        context_action = Some(ObjectAction::Create(CreateKind::Sensor));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(self.language.t("Rename")).clicked() {
                        context_action = Some(ObjectAction::Rename(name.clone()));
                        ui.close();
                    }
                    if ui.button(self.language.t("Delete")).clicked() {
                        context_action = Some(ObjectAction::Delete(name.clone()));
                        ui.close();
                    }
                    if ui.button(self.language.t(if hidden { "show" } else { "hide" })).clicked() {
                        context_action = Some(ObjectAction::ToggleHidden(name.clone()));
                        ui.close();
                    }
                });
            });
            if toggle {
                self.hidden.remove(&name);
                if !hidden {
                    self.hidden.insert(name.clone());
                }
            }
            if let Some(action) = context_action {
                self.pending_object = Some(action);
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_properties(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_properties",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let Some(scenario) = &engine.scenario else {
                ui.label("No scenario loaded");
                return;
            };
            egui::CollapsingHeader::new(self.language.t("Scenario properties")).default_open(false).show(ui, |ui| {
                ui.label(format!("{}: {}", self.language.t("Name"), scenario.name));
                ui.label(format!(
                    "{}: {}",
                    self.language.t("Clock"),
                    engine.current_epoch().map(|epoch| format_clock(scenario, epoch)).unwrap_or_else(|_| "—".into())
                ));
                ui.label(format!("{}: {}", self.language.t("Start"), scenario.start.tai_seconds_f64()));
                ui.label(format!(
                    "{}: {:.1} min",
                    self.language.t("Duration"),
                    scenario.stop.duration_since(scenario.start).map_or(f64::NAN, |span| span.seconds_f64() / 60.0)
                ));
                ui.label(format!(
                    "{}: {}",
                    self.language.t("Central body"),
                    BodyId::parse(scenario.central_body.as_str())
                        .and_then(|body| BodyCatalog::get(body.name()))
                        .map(|spec| self.language.t(spec.name))
                        .unwrap_or_else(|| scenario.central_body.as_str())
                ));
                ui.label(format!("{}: {}", self.language.t("Display frame"), frame_label(self.language, self.display_frame)));
                ui.label(format!(
                    "{}: {}  {}: {}",
                    self.language.t("Units"),
                    scenario.display.length_unit.symbol(),
                    self.language.t("Time format"),
                    scenario.display.time_format.as_str()
                ));
                ui.label(format!("{}: {} v{}", self.language.t("Policy"), scenario.policy_id, scenario.policy_version));
                if ui.button(self.language.t("Edit scenario")).clicked() {
                    self.scenario_edit = Some(ScenarioEditDraft {
                        name: scenario.name.clone(),
                        epoch: scenario.epoch.to_utc().map(|utc| utc.format("%Y-%m-%dT%H:%M:%S%.9fZ").to_string()).unwrap_or_default(),
                        duration_minutes: scenario.stop.duration_since(scenario.start).map_or(f64::NAN, |span| span.seconds_f64() / 60.0),
                        unit: scenario.display.length_unit,
                        time_format: scenario.display.time_format,
                        error: String::new(),
                    });
                }
                for note in &self.notes {
                    ui.colored_label(Color32::from_rgb(220, 175, 120), note);
                }
            });
            ui.separator();
            let Some(name) = self.selected.clone() else {
                ui.label(egui::RichText::new(self.language.t("Nothing selected")).color(Color32::from_rgb(150, 175, 200)));
                let add_label = self.language.t("Add");
                ui.menu_button(add_label, |ui| {
                    if ui.button(self.language.t("New satellite")).clicked() {
                        self.pending_object = Some(ObjectAction::Create(CreateKind::Satellite));
                        ui.close();
                    }
                    if ui.button(self.language.t("New facility")).clicked() {
                        self.pending_object = Some(ObjectAction::Create(CreateKind::Facility));
                        ui.close();
                    }
                    if ui.button(self.language.t("New target")).clicked() {
                        self.pending_object = Some(ObjectAction::Create(CreateKind::Target));
                        ui.close();
                    }
                    if ui.button(self.language.t("New sensor")).clicked() {
                        self.pending_object = Some(ObjectAction::Create(CreateKind::Sensor));
                        ui.close();
                    }
                });
                return;
            };
            let Some(object) = scenario.object(&name) else {
                ui.label("Selected object is gone");
                return;
            };
            ui.label(egui::RichText::new(format!("{}  ({})", object.name(), kind_text(self.language, object.kind()))).strong());
            ui.separator();
            if self.edit_for.as_deref() != Some(object.name()) {
                self.edit_for = Some(object.name().to_string());
                match object {
                    ObjectRef::Facility(facility) => {
                        self.edit.lat = facility.lat_deg;
                        self.edit.lon = facility.lon_deg;
                        self.edit.height = facility.height_km;
                        self.edit.mask = facility.elevation_mask_deg;
                    }
                    ObjectRef::Target(target) => {
                        self.edit.lat = target.lat_deg;
                        self.edit.lon = target.lon_deg;
                        self.edit.height = target.height_km;
                        self.edit.mask = target.elevation_mask_deg;
                    }
                    ObjectRef::Sensor(sensor) => {
                        match &sensor.fov {
                            SensorFov::Cone { half_angle_deg } => {
                                self.edit.rect = false;
                                self.edit.half = *half_angle_deg;
                            }
                            SensorFov::Rectangular { half_width_deg, half_height_deg } => {
                                self.edit.rect = true;
                                self.edit.half_w = *half_width_deg;
                                self.edit.half_h = *half_height_deg;
                            }
                        }
                        match &sensor.boresight {
                            Boresight::Fixed { az_deg, el_deg } => {
                                self.edit.tracking = false;
                                self.edit.az = *az_deg;
                                self.edit.el = *el_deg;
                            }
                            Boresight::Tracking { target } => {
                                self.edit.tracking = true;
                                self.edit.target = target.clone();
                            }
                        }
                    }
                    ObjectRef::Satellite(_) => {}
                }
            }
            match object {
                ObjectRef::Satellite(satellite) => {
                    if ui.button(self.language.t("Edit satellite")).clicked() {
                        self.satellite_edit = Some(SatelliteEditDraft::from_satellite(satellite));
                    }
                    ui.label(format!("{}: {}", self.language.t("Body"), scenario_body_label(self.language, satellite.body)));
                    let orbit_type = if satellite.orbit_source.elements().is_some() {
                        "Elements"
                    } else if satellite.orbit_source.spk_target().is_some() {
                        "SPK"
                    } else {
                        "TLE"
                    };
                    ui.label(format!("{}: {}", self.language.t("Orbit type"), self.language.t(orbit_type)));
                    if let Some(orbit) = satellite.orbit_summary() {
                        ui.label(format!("{}: {:.3} deg", self.language.t("Inclination"), orbit.inclination_deg));
                        ui.label(format!("{}: {:.3} deg", self.language.t("RAAN"), orbit.raan_deg));
                        ui.label(format!("{}: {:.6}", self.language.t("Eccentricity"), orbit.eccentricity));
                        ui.label(format!("{}: {:.3} min", self.language.t("Period"), orbit.period_minutes));
                        ui.label(format!("{}: {}", self.language.t("Semi-major axis"), format_length(scenario, orbit.semi_major_axis_km)));
                    } else if let Some(elements) = satellite.orbit_source.elements() {
                        ui.label(format!("{}: {}", self.language.t("Semi-major axis"), format_length(scenario, elements.semi_major_axis_km)));
                        ui.label(format!("{}: {:.6}", self.language.t("Eccentricity"), elements.eccentricity));
                        ui.label(format!("{}: {:.3} deg", self.language.t("Inclination"), elements.inclination_deg));
                        ui.label(format!("{}: {:.3} deg", self.language.t("RAAN"), elements.raan_deg));
                        ui.label(format!("{}: {}", self.language.t("Epoch: TAI seconds since 2000-01-01T00:00:00 UTC"), elements.epoch_tai));
                        ui.label(format!("{}: ICRF", self.language.t("Frame")));
                        ui.label(self.language.t("unavailable"));
                    } else {
                        ui.label(self.language.t("unavailable"));
                    }
                    let mission = self.gm_validation.snapshot().and_then(|snapshot| engine.mission_snapshot_from_validation(snapshot).ok());
                    let state = mission.as_ref().map_or_else(
                        || engine.interactive_mission_state(&satellite.name, stkcraft_scenario::Frame::Icrf, engine.minutes),
                        |mission| mission.mission_state(&satellite.name, stkcraft_scenario::Frame::Icrf, engine.minutes),
                    );
                    if let (Ok(state), Ok(host)) = (state, engine.mission_host_position(satellite.body, engine.minutes)) {
                        ui.label(format!("{}: {}", self.language.t("Radius"), format_length(scenario, (state.position - host).norm())));
                    }
                    ui.separator();
                    if let Some((current_propagator, hpop)) = satellite.orbit_source.tle_model() {
                        ui.label(format!("{}: {}", self.language.t("Propagator"), current_propagator.as_str()));
                        let mut propagator = current_propagator;
                        egui::ComboBox::from_id_salt("Propagator").selected_text(propagator.as_str()).show_ui(ui, |ui| {
                            for candidate in [Propagator::Sgp4, Propagator::TwoBody, Propagator::J2, Propagator::J4, Propagator::Hpop] {
                                ui.selectable_value(&mut propagator, candidate, candidate.as_str());
                            }
                        });
                        if propagator != current_propagator {
                            self.pending_propagator = Some((satellite.name.clone(), propagator));
                        }
                        match hpop {
                            Some(hpop) => ui.label(format!(
                                "HPOP: degree {}, drag {}, srp {}, 3rd body {}, step {:.1} s",
                                hpop.gravity_degree, hpop.drag, hpop.srp, hpop.third_body, hpop.step_seconds
                            )),
                            None if current_propagator == Propagator::Hpop => ui.label("HPOP: defaults (degree 8, step 60 s)"),
                            None => ui.label(self.language.t("HPOP: not configured")),
                        };
                    }
                }
                ObjectRef::Facility(facility) => {
                    ui.label(format!("{}: {}", self.language.t("Body"), scenario_body_label(self.language, facility.body)));
                    ui.label(format!("height: {}", format_length(scenario, facility.height_km)));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.lat).speed(0.001).prefix("lat ").suffix(" deg"));
                        ui.add(egui::DragValue::new(&mut self.edit.lon).speed(0.001).prefix("lon ").suffix(" deg"));
                    });
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.height).speed(0.01).prefix("h ").suffix(" km"));
                        ui.add(egui::DragValue::new(&mut self.edit.mask).speed(0.1).prefix("mask ").suffix(" deg"));
                    });
                    if ui.button(self.language.t("Apply facility")).clicked() {
                        self.pending_edit = Some(PendingEdit::Facility {
                            name: facility.name.clone(),
                            lat: self.edit.lat,
                            lon: self.edit.lon,
                            height: self.edit.height,
                            mask: self.edit.mask,
                        });
                    }
                }
                ObjectRef::Target(target) => {
                    ui.label(format!("{}: {}", self.language.t("Body"), scenario_body_label(self.language, target.body)));
                    ui.label(format!("height: {}", format_length(scenario, target.height_km)));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.lat).speed(0.001).prefix("lat ").suffix(" deg"));
                        ui.add(egui::DragValue::new(&mut self.edit.lon).speed(0.001).prefix("lon ").suffix(" deg"));
                    });
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.height).speed(0.01).prefix("h ").suffix(" km"));
                        ui.add(egui::DragValue::new(&mut self.edit.mask).speed(0.1).prefix("mask ").suffix(" deg"));
                    });
                    if ui.button(self.language.t("Apply target")).clicked() {
                        self.pending_edit = Some(PendingEdit::Target {
                            name: target.name.clone(),
                            lat: self.edit.lat,
                            lon: self.edit.lon,
                            height: self.edit.height,
                            mask: self.edit.mask,
                        });
                    }
                }
                ObjectRef::Sensor(sensor) => {
                    ui.label(format!("parent: {}", sensor.parent));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.edit.rect, false, "Cone");
                        ui.selectable_value(&mut self.edit.rect, true, "Rectangular");
                    });
                    if self.edit.rect {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.edit.half_w).speed(0.1).prefix("half width ").suffix(" deg"));
                            ui.add(egui::DragValue::new(&mut self.edit.half_h).speed(0.1).prefix("half height ").suffix(" deg"));
                        });
                    } else {
                        ui.add(egui::DragValue::new(&mut self.edit.half).speed(0.1).prefix("half angle ").suffix(" deg"));
                    }
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.edit.tracking, false, "Fixed boresight");
                        ui.selectable_value(&mut self.edit.tracking, true, "Tracking");
                    });
                    if self.edit.tracking {
                        let targets: Vec<String> = scenario
                            .satellites
                            .iter()
                            .map(|object| object.name.clone())
                            .chain(scenario.facilities.iter().map(|object| object.name.clone()))
                            .chain(scenario.targets.iter().map(|object| object.name.clone()))
                            .collect();
                        egui::ComboBox::from_id_salt("tracking-target").selected_text(self.edit.target.clone()).show_ui(ui, |ui| {
                            for name in &targets {
                                ui.selectable_value(&mut self.edit.target, name.clone(), name);
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.edit.az).speed(0.1).prefix("az ").suffix(" deg"));
                            ui.add(egui::DragValue::new(&mut self.edit.el).speed(0.1).prefix("el ").suffix(" deg"));
                        });
                    }
                    if ui.button(self.language.t("Apply sensor")).clicked() {
                        self.pending_edit = Some(PendingEdit::Sensor {
                            name: sensor.name.clone(),
                            rect: self.edit.rect,
                            half: self.edit.half,
                            half_w: self.edit.half_w,
                            half_h: self.edit.half_h,
                            tracking: self.edit.tracking,
                            target: self.edit.target.clone(),
                            az: self.edit.az,
                            el: self.edit.el,
                        });
                    }
                }
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_legend(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_legend",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.heading(self.language.t("Legend"));
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let Some(scenario) = &engine.scenario else {
                return;
            };
            for kind in [ObjectKind::Satellite, ObjectKind::Facility, ObjectKind::Target, ObjectKind::Sensor] {
                ui.label(egui::RichText::new(kind_label(self.language, kind)).strong());
                let names: Vec<(String, [u8; 3])> = match kind {
                    ObjectKind::Satellite => scenario.satellites.iter().map(|object| (object.name.clone(), object.color)).collect(),
                    ObjectKind::Facility => scenario.facilities.iter().map(|object| (object.name.clone(), object.color)).collect(),
                    ObjectKind::Target => scenario.targets.iter().map(|object| (object.name.clone(), object.color)).collect(),
                    ObjectKind::Sensor => scenario.sensors.iter().map(|object| (object.name.clone(), object.color)).collect(),
                };
                if names.is_empty() {
                    ui.label(egui::RichText::new(format!("  {}", self.language.t("(none)"))).weak());
                }
                for (name, color) in names {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(color[0], color[1], color[2]));
                        if ui.selectable_label(self.selected.as_deref() == Some(name.as_str()), &name).clicked() {
                            self.selected = Some(name.clone());
                        }
                    });
                }
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }
}

impl StkApp {
    /// Draw the whole shell into a root Ui (also used by the headless test).
    fn draw_menubar(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_menubar",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            ui.horizontal(|ui| {
                let file = self.language.t("File");
                ui.menu_button(file, |ui| self.file_menu_ui(ui));
                let edit = self.language.t("Edit");
                ui.menu_button(edit, |ui| self.edit_menu_ui(ui));
                let view = self.language.t("View");
                ui.menu_button(view, |ui| self.view_menu_ui(ui));
                let scenario = self.language.t("Scenario");
                ui.menu_button(scenario, |ui| self.scenario_menu_ui(ui));
                let tools = self.language.t("Tools");
                ui.menu_button(tools, |ui| self.tools_menu_ui(ui));
                let help = self.language.t("Help");
                ui.menu_button(help, |ui| self.help_menu_ui(ui));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut language = self.language;
                    let current = self.language;
                    let language_label = |candidate: Language| {
                        if candidate == Language::Auto { current.t("Auto (system language)") } else { candidate.as_str() }
                    };
                    egui::ComboBox::from_id_salt("menubar-language").selected_text(language_label(language)).show_ui(ui, |ui| {
                        for candidate in Language::ALL {
                            ui.selectable_value(&mut language, candidate, language_label(candidate));
                        }
                    });
                    self.language = language;
                    ui.label(self.language.t("Language"));
                });
            });
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn file_menu_ui(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::file_menu_ui",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if ui.button(format!("{}\tCtrl+N", self.language.t("New"))).clicked() {
                self.request_file(PendingFile::New);
                ui.close();
            }
            if ui.button(format!("{}\tCtrl+O", self.language.t("Open…"))).clicked() {
                self.request_file(PendingFile::OpenDialog);
                ui.close();
            }
            if ui.button(format!("{}\tCtrl+S", self.language.t("Save"))).clicked() {
                self.request_file(PendingFile::Save);
                ui.close();
            }
            if ui.button(self.language.t("Save As")).clicked() {
                self.request_file(PendingFile::SaveAsDialog);
                ui.close();
            }
            ui.separator();
            if ui.button(self.language.t("Load sample")).clicked() {
                self.request_file(PendingFile::Sample);
                ui.close();
            }
            if ui.button(self.language.t("Import STK .sc")).clicked() {
                self.active_tab = RightTab::Tools;
                self.tools_window_open = true;
                self.tools_tab = ToolsTab::Import;
                ui.close();
            }
            ui.separator();
            if ui.button(self.language.t("Export PNG")).clicked() {
                self.pending_export_png = true;
                ui.close();
            }
            if ui.button(self.language.t("Exit")).clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn edit_menu_ui(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::edit_menu_ui",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if ui.button(format!("{}\tCtrl+Z", self.language.t("Undo"))).clicked() {
                self.undo();
                ui.close();
            }
            if ui.button(format!("{}\tCtrl+Y", self.language.t("Redo"))).clicked() {
                self.redo();
                ui.close();
            }
            ui.separator();
            if ui.button(format!("{}\tF2", self.language.t("Rename"))).clicked() {
                if let Some(name) = self.selected.clone() {
                    self.request_object_action(ObjectAction::Rename(name));
                }
                ui.close();
            }
            if ui.button(format!("{}\tDel", self.language.t("Delete"))).clicked() {
                if let Some(name) = self.selected.clone() {
                    self.request_object_action(ObjectAction::Delete(name));
                }
                ui.close();
            }
            ui.separator();
            if ui.button(format!("{}\tCtrl+K", self.language.t("Command palette"))).clicked() {
                self.palette_open = true;
                ui.close();
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn view_menu_ui(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::view_menu_ui",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            for (id, label, open) in [
                ("ui.window.tree", "Scenario tree", self.tree_window_open),
                ("ui.window.tools", "Properties", self.tools_window_open),
                ("ui.window.time", "Time", self.time_window_open),
            ] {
                if ui.selectable_label(open, self.language.t(label)).clicked() {
                    self.run_command(id);
                    ui.close();
                }
            }
            ui.separator();
            if ui.selectable_label(self.view == View::SolarSystem, self.language.t("Solar System")).clicked() {
                self.run_command("view.solar_system");
            }
            if ui.button(self.language.t("Inner Solar System")).clicked() {
                self.run_command("view.solar_inner");
            }
            ui.selectable_value(&mut self.view, View::Globe, self.language.t("3D Globe"));
            if ui.selectable_label(self.view == View::Orbit2d, self.language.t("2D Map")).clicked() {
                if self.view == View::SolarSystem {
                    self.central_body = CentralBody::Sun;
                }
                self.view = View::Orbit2d;
                self.camera.reset();
            }
            ui.selectable_value(&mut self.view, View::Map, format!("{} · Earth", self.language.t("2D Map")));
            ui.separator();
            for preset in [ViewPreset::Inertial, ViewPreset::EarthFixed, ViewPreset::TopDown] {
                let label = match preset {
                    ViewPreset::Inertial => self.language.t("Inertial"),
                    ViewPreset::EarthFixed => self.language.t("Earth-fixed"),
                    ViewPreset::TopDown => self.language.t("Top-down"),
                };
                if ui.button(label).clicked() {
                    self.apply_preset(preset);
                    ui.close();
                }
            }
            if ui.button(self.language.t("Reset camera")).clicked() {
                self.reset_universe_camera();
                ui.close();
            }
            if ui.add_enabled(self.selected.is_some(), egui::Button::new(self.language.t("Frame selected"))).clicked() {
                self.frame_selected = true;
                ui.close();
            }
            ui.separator();
            if ui.button(self.language.t("Zoom +")).clicked() {
                self.camera.zoom_in();
                self.universe.camera.dolly(1.0);
            }
            if ui.button(self.language.t("Zoom -")).clicked() {
                self.camera.zoom_out();
                self.universe.camera.dolly(-1.0);
            }
            ui.separator();
            ui.menu_button(self.language.t("Theme"), |ui| {
                let mut pref = self.theme_pref;
                for candidate in ThemePref::ALL {
                    let label = match candidate {
                        ThemePref::System => self.language.t("System"),
                        ThemePref::Light => self.language.t("Light"),
                        ThemePref::Dark => self.language.t("Dark"),
                    };
                    if ui.selectable_value(&mut pref, candidate, label).clicked() {
                        self.theme_pref = candidate;
                        theme::set_theme_pref(candidate);
                        theme::apply(ui.ctx(), candidate);
                        ui.close();
                    }
                }
            });
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn scenario_menu_ui(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::scenario_menu_ui",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if ui.button(self.language.t("New satellite")).clicked() {
                self.request_object_action(ObjectAction::Create(CreateKind::Satellite));
                ui.close();
            }
            if ui.button(self.language.t("New facility")).clicked() {
                self.request_object_action(ObjectAction::Create(CreateKind::Facility));
                ui.close();
            }
            if ui.button(self.language.t("New target")).clicked() {
                self.request_object_action(ObjectAction::Create(CreateKind::Target));
                ui.close();
            }
            if ui.button(self.language.t("New sensor")).clicked() {
                self.request_object_action(ObjectAction::Create(CreateKind::Sensor));
                ui.close();
            }
            ui.separator();
            if ui.button(self.language.t("Scenario properties")).clicked() {
                self.active_tab = RightTab::Properties;
                self.tools_window_open = true;
                ui.close();
            }
            if ui.button(self.language.t("Edit scenario")).clicked() {
                self.open_scenario_edit();
                ui.close();
            }
            if ui.button(self.language.t("Load sample")).clicked() {
                self.request_file(PendingFile::Sample);
                ui.close();
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn tools_menu_ui(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::tools_menu_ui",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            for tab in [RightTab::Access, RightTab::Report, RightTab::Tools] {
                if ui.selectable_label(self.active_tab == tab, self.language.t(tab.as_key())).clicked() {
                    self.active_tab = tab;
                    self.tools_window_open = true;
                    ui.close();
                }
            }
            ui.separator();
            for (tab, key) in [
                (ToolsTab::Import, "Import STK .sc"),
                (ToolsTab::Kernels, "SPICE Kernels"),
                (ToolsTab::Ai, "AI Assistant"),
                (ToolsTab::Standards, "Standards Library"),
                (ToolsTab::Knowledge, "Knowledge"),
            ] {
                if ui.button(self.language.t(key)).clicked() {
                    self.active_tab = RightTab::Tools;
                    self.tools_window_open = true;
                    self.tools_tab = tab;
                    ui.close();
                }
            }
            ui.separator();
            ui.menu_button(self.language.t("Units"), |ui| {
                for unit in [LengthUnit::Km, LengthUnit::Mi, LengthUnit::Nmi] {
                    if ui.button(unit.symbol()).clicked() {
                        self.set_unit(unit);
                        ui.close();
                    }
                }
            });
            ui.menu_button(self.language.t("Time"), |ui| {
                for format in [TimeFormat::Iso, TimeFormat::UtcG, TimeFormat::Jd, TimeFormat::Mjd] {
                    if ui.button(format.as_str()).clicked() {
                        self.set_time_format(format);
                        ui.close();
                    }
                }
            });
            if ui.button(format!("{}\tCtrl+Shift+P", self.language.t("Command palette"))).clicked() {
                self.palette_open = true;
                ui.close();
            }
            if ui.button(self.language.t("Export PNG")).clicked() {
                self.pending_export_png = true;
                ui.close();
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn help_menu_ui(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::help_menu_ui",
            || serde_json::json!({"view":format!("{:?}",self.view), "width":ui.available_width(), "height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if ui.button(format!("{}\tF1", self.language.t("Keyboard shortcuts"))).clicked() {
                self.shortcuts_open = true;
                ui.close();
            }
            if ui.button(self.language.t("About")).clicked() {
                self.about_open = true;
                ui.close();
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_forced_menu(&mut self, ctx: &egui::Context, menu: ForceMenu) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::draw_forced_menu",
            || serde_json::json!({"view":format!("{:?}",self.view), "menu":format!("{:?}",menu)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            egui::Area::new(egui::Id::unique(format!("forced-menu-{}", menu.name())))
                .fixed_pos(egui::pos2(menu.popup_x(), 28.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(menu.popup_width());
                        match menu {
                            ForceMenu::File => self.file_menu_ui(ui),
                            ForceMenu::Edit => self.edit_menu_ui(ui),
                            ForceMenu::View => self.view_menu_ui(ui),
                            ForceMenu::Scenario => self.scenario_menu_ui(ui),
                            ForceMenu::Tools => self.tools_menu_ui(ui),
                            ForceMenu::Help => self.help_menu_ui(ui),
                        }
                    });
                });
            let _ = self.language.t(menu.title_key());
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }
    fn draw_create_dialog(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_create_dialog", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(mut dialog) = self.create_dialog.clone() else {
                return;
            };
            let title = self.language.t("Create object").to_string();
            let create = self.language.t("Create").to_string();
            let ready = create_dialog_ready(&dialog);
            let cancel = self.language.t("Cancel").to_string();
            let mut apply = false;
            let mut close = false;
            let parents: Vec<String> = self
                .engine
                .lock()
                .map(|engine| {
                    engine
                        .scenario
                        .as_ref()
                        .map(|scenario| {
                            scenario
                                .facilities
                                .iter()
                                .map(|object| object.name.clone())
                                .chain(scenario.satellites.iter().map(|object| object.name.clone()))
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            let gm_ids: Vec<i32> = self
                .engine
                .lock()
                .ok()
                .and_then(|engine| engine.scenario.as_ref().map(|scenario| scenario.gm_bindings.iter().map(|binding| binding.naif_id).collect()))
                .unwrap_or_default();
            egui::Window::new(title)
                .collapsible(false)
                .resizable(true)
                .default_width(700.0)
                .min_width(CREATE_DIALOG_MIN_WIDTH)
                .default_pos(egui::pos2(290.0, 100.0))
                .show(ctx, |ui| {
                    ui.set_min_width(CREATE_DIALOG_MIN_WIDTH - 20.0);
                    ui.horizontal(|ui| {
                        ui.label(self.language.t("Name"));
                        ui.add(egui::TextEdit::singleline(&mut dialog.name).desired_width(f32::INFINITY));
                    });
                    match dialog.kind {
                        CreateKind::Satellite => {
                            ui.horizontal(|ui| {
                                ui.label(self.language.t("Body"));
                                egui::ComboBox::from_id_salt("create-satellite-body")
                                    .selected_text(scenario_body_label(self.language, dialog.body))
                                    .show_ui(ui, |ui| {
                                        for body in BodyId::ALL {
                                            ui.selectable_value(&mut dialog.body, body, scenario_body_label(self.language, body));
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                if ui.selectable_label(dialog.use_tle, "TLE").clicked() {
                                    dialog.use_tle = true;
                                    dialog.use_spk = false;
                                }
                                if ui.selectable_label(!dialog.use_tle && !dialog.use_spk, self.language.t("Elements")).clicked() {
                                    dialog.use_tle = false;
                                    dialog.use_spk = false;
                                }
                                if ui.selectable_label(dialog.use_spk, "SPK").clicked() {
                                    dialog.use_tle = false;
                                    dialog.use_spk = true;
                                }
                            });
                            if dialog.use_tle {
                                ui.label(self.language.t("TLE line 1"));
                                ui.add(egui::TextEdit::singleline(&mut dialog.tle1).font(egui::FontId::monospace(12.0)).desired_width(f32::INFINITY));
                                ui.label(self.language.t("TLE line 2"));
                                ui.add(egui::TextEdit::singleline(&mut dialog.tle2).font(egui::FontId::monospace(12.0)).desired_width(f32::INFINITY));
                            } else {
                                if dialog.use_spk {
                                    ui.horizontal(|ui| {
                                        ui.label(self.language.t("SPK target"));
                                        ui.add(egui::TextEdit::singleline(&mut dialog.spk_target).desired_width(120.0));
                                    });
                                } else {
                                    dialog.elements.draw(ui, self.language, "create-orbit-fields", gm_ids.contains(&dialog.body.naif_id()));
                                }
                            }
                        }
                        CreateKind::Facility | CreateKind::Target => {
                            ui.horizontal(|ui| {
                                ui.label(self.language.t("Body"));
                                egui::ComboBox::from_id_salt("create-ground-body")
                                    .selected_text(scenario_body_label(self.language, dialog.body))
                                    .show_ui(ui, |ui| {
                                        for body in BodyId::ALL {
                                            ui.selectable_value(&mut dialog.body, body, scenario_body_label(self.language, body));
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label(self.language.t("Latitude"));
                                ui.add(egui::DragValue::new(&mut dialog.lat).speed(0.01));
                                ui.label(self.language.t("Longitude"));
                                ui.add(egui::DragValue::new(&mut dialog.lon).speed(0.01));
                            });
                            ui.horizontal(|ui| {
                                ui.label(self.language.t("Height"));
                                ui.add(egui::DragValue::new(&mut dialog.height).speed(0.01));
                            });
                        }
                        CreateKind::Sensor => {
                            ui.horizontal(|ui| {
                                ui.label(self.language.t("Parent"));
                                egui::ComboBox::from_id_salt("sensor-parent").selected_text(dialog.parent.clone()).show_ui(ui, |ui| {
                                    for parent in &parents {
                                        ui.selectable_value(&mut dialog.parent, parent.clone(), parent);
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.label(self.language.t("Half angle"));
                                ui.add(egui::DragValue::new(&mut dialog.half).speed(0.1));
                                ui.label(self.language.t("Azimuth"));
                                ui.add(egui::DragValue::new(&mut dialog.az).speed(0.1));
                                ui.label(self.language.t("Elevation"));
                                ui.add(egui::DragValue::new(&mut dialog.el).speed(0.1));
                            });
                        }
                    }
                    ui.separator();
                    if !ready {
                        ui.colored_label(Color32::from_rgb(220, 175, 120), self.language.t("Name and required fields are missing"));
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(ready, egui::Button::new(create)).clicked() {
                            apply = true;
                        }
                        if ui.button(cancel).clicked() {
                            close = true;
                        }
                    });
                });
            self.create_dialog = Some(dialog);
            if close {
                self.create_dialog = None;
            }
            if apply {
                self.apply_create_dialog();
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_rename_dialog(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_rename_dialog", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(_target) = self.rename_target.clone() else {
                return;
            };
            let title = self.language.t("Rename object").to_string();
            let rename = self.language.t("Rename").to_string();
            let cancel = self.language.t("Cancel").to_string();
            let mut apply = false;
            let mut close = false;
            egui::Window::new(title).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(self.language.t("Name"));
                    ui.text_edit_singleline(&mut self.rename_new_name);
                });
                ui.horizontal(|ui| {
                    if ui.button(rename).clicked() {
                        apply = true;
                    }
                    if ui.button(cancel).clicked() {
                        close = true;
                    }
                });
            });
            if close {
                self.rename_target = None;
            }
            if apply {
                self.apply_rename();
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn linked_sensor_count(scenario: &Scenario, name: &str) -> usize {
        let __trace = stkcraft_trace::begin("ui::linked_sensor_count", || serde_json::json!({"sensors":scenario.sensors.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| scenario.sensors.iter().filter(|sensor| sensor.parent == name).count())();
        stkcraft_trace::finish(__trace, || serde_json::json!({"linked":__result}));
        __result
    }

    fn draw_exit_confirm(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_exit_confirm", || serde_json::json!({"open":self.confirm_exit}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !self.confirm_exit {
                return;
            }
            let mut close = false;
            let mut keep = false;
            egui::Modal::new(egui::Id::unique("exit-confirm-modal")).show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading(self.language.t("Unsaved changes"));
                ui.add_space(4.0);
                ui.label(self.language.t("Close STKCraft and lose unsaved changes?"));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(self.language.t("Close without saving")).clicked() {
                        close = true;
                    }
                    if ui.button(self.language.t("Keep editing")).clicked() {
                        keep = true;
                    }
                });
            });
            if close {
                self.allow_close = true;
                self.confirm_exit = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if keep {
                self.confirm_exit = false;
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"open":self.confirm_exit}));
        __result
    }

    fn draw_delete_confirm(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_delete_confirm", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(name) = self.confirm_delete.clone() else {
                return;
            };
            let title = self.language.t("Delete object?").to_string();
            let hint = self.language.t("This cannot be undone.").to_string();
            let linked = self
                .engine
                .lock()
                .ok()
                .and_then(|engine| engine.scenario.as_ref().map(|scenario| Self::linked_sensor_count(scenario, &name)))
                .unwrap_or(0);
            let delete = self.language.t("Delete").to_string();
            let cancel = self.language.t("Cancel").to_string();
            let mut confirm = false;
            let mut close = false;
            let response = egui::Modal::new(egui::Id::unique("delete-confirm-modal")).show(ctx, |ui| {
                ui.set_width(DELETE_CONFIRM_WIDTH);
                ui.heading(title);
                ui.add_space(4.0);
                ui.label(hint);
                ui.add_space(8.0);
                ui.label(egui::RichText::new(name).strong());
                if linked > 0 {
                    ui.add_space(6.0);
                    ui.colored_label(Color32::from_rgb(220, 175, 120), self.language.t("Linked sensors will also be deleted."));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(delete).clicked() {
                        confirm = true;
                    }
                    if ui.button(cancel).clicked() {
                        close = true;
                    }
                });
            });
            self.delete_modal_rect = Some(response.response.rect);
            if response.should_close() {
                close = true;
            }
            if confirm {
                self.confirm_delete_object();
            } else if close {
                self.cancel_delete_object();
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }
    fn draw_confirm_dialog(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_confirm_dialog", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(action) = self.confirm_discard.clone() else {
                return;
            };
            let title = self.language.t("Unsaved changes").to_string();
            let hint = self.language.t("Save before continuing?").to_string();
            let save = self.language.t("Save").to_string();
            let discard = self.language.t("Discard").to_string();
            let cancel = self.language.t("Cancel").to_string();
            let mut chosen: Option<&str> = None;
            egui::Window::new(title).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(hint);
                ui.horizontal(|ui| {
                    if ui.button(save).clicked() {
                        chosen = Some("save");
                    }
                    if ui.button(discard).clicked() {
                        chosen = Some("discard");
                    }
                    if ui.button(cancel).clicked() {
                        chosen = Some("cancel");
                    }
                });
            });
            match chosen {
                Some("save") => {
                    self.save_current();
                    if !self.dirty {
                        self.confirm_discard = None;
                        self.run_file_action(action);
                    }
                }
                Some("discard") => {
                    self.confirm_discard = None;
                    self.run_file_action(action);
                }
                Some("cancel") => self.confirm_discard = None,
                Some(_) => {}
                None => {}
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    fn draw_shortcuts(&mut self, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::StkApp::draw_shortcuts", || serde_json::json!({"view":format!("{:?}",self.view)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !self.shortcuts_open {
                return;
            }
            let title = self.language.t("Keyboard shortcuts").to_string();
            let close = self.language.t("Close").to_string();
            let lines = shortcut_lines(self.language);
            let mut open = true;
            egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                for line in lines {
                    ui.label(line);
                }
                ui.separator();
                if ui.button(close).clicked() {
                    self.shortcuts_open = false;
                }
            });
            if !open {
                self.shortcuts_open = false;
            }
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"completed":true,"view":format!("{:?}",self.view),"dirty":self.dirty}));
        __result
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::show",
            || serde_json::json!({"view":format!("{:?}",self.view),"width":ui.available_width(),"height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            theme::refresh(ui.ctx());
            let close_requested = ui.ctx().input(|input| input.viewport().close_requested());
            if close_requested && closing_needs_confirmation(self.dirty, self.allow_close) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm_exit = true;
            }
            if matches!(self.language.catalog_status(), i18n::CatalogStatus::Loading) {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            let style = ui.ctx().style_of(theme::active());
            ui.set_style((*style).clone());
            self.ensure_brand(ui.ctx());
            self.sync_engine_display();
            if self.playing {
                let dt = ui.ctx().input(|input| input.stable_dt) as f64;
                self.advance(dt);
                ui.ctx().request_repaint();
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Ok(mut engine) = self.engine.lock() {
                self.manual_spk_loader.update(&mut engine, ui.ctx());
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(manager) = &mut self.managed_kernels
                && let Ok(mut engine) = self.engine.lock()
                && engine.scenario.is_some()
            {
                let focus = if self.view == View::SolarSystem { "sun" } else { self.central_body.body_id() };
                manager.update(&mut engine, focus, ui.ctx());
            }
            self.refresh_kernels_if_changed();
            if let Ok(engine) = self.engine.lock() {
                self.gm_validation.update(&engine, ui.ctx());
            }
            self.refresh_spice_positions();
            if let Some(id) = self.pending_body_focus.clone()
                && self.spice_positions.contains_key(&id)
                && self.focus_universe(&id)
            {
                self.pending_body_focus = None;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(status) = self.managed_kernels.as_ref().and_then(|manager| manager.status.as_ref()) {
                self.spice_status = format!("{} · {}", self.spice_status, status);
            }
            self.refresh_body_trajectories(ui.ctx());
            let wants_keyboard = ui.ctx().egui_wants_keyboard_input();
            let (ctrl, undo_key, redo_key, redo_shift_key, palette_key, save_key, open_key, new_key) = ui.ctx().input(|input| {
                let ctrl = input.modifiers.command || input.modifiers.ctrl;
                (
                    ctrl,
                    ctrl && !input.modifiers.shift && input.key_pressed(egui::Key::Z),
                    ctrl && input.key_pressed(egui::Key::Y),
                    ctrl && input.modifiers.shift && input.key_pressed(egui::Key::Z),
                    ctrl && input.key_pressed(egui::Key::K),
                    ctrl && input.key_pressed(egui::Key::S),
                    ctrl && input.key_pressed(egui::Key::O),
                    ctrl && input.key_pressed(egui::Key::N),
                )
            });
            if palette_key {
                self.palette_open = !self.palette_open;
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::Escape)) {
                self.palette_open = false;
                self.about_open = false;
                self.shortcuts_open = false;
                self.create_dialog = None;
                self.rename_target = None;
            }
            if !wants_keyboard {
                if undo_key {
                    self.undo();
                }
                if redo_key || redo_shift_key {
                    self.redo();
                }
                if new_key {
                    self.request_file(PendingFile::New);
                }
                if open_key {
                    self.request_file(PendingFile::OpenDialog);
                }
                if save_key {
                    self.request_file(PendingFile::Save);
                }
                if ui.ctx().input(|input| input.key_pressed(egui::Key::F2))
                    && let Some(name) = self.selected.clone()
                {
                    self.request_object_action(ObjectAction::Rename(name));
                }
                if ui.ctx().input(|input| input.key_pressed(egui::Key::Delete))
                    && let Some(name) = self.selected.clone()
                {
                    self.request_object_action(ObjectAction::Delete(name));
                }
                if ui.ctx().input(|input| input.key_pressed(egui::Key::Space)) {
                    self.playing = !self.playing;
                }
                if ui.ctx().input(|input| input.key_pressed(egui::Key::F1)) {
                    self.shortcuts_open = true;
                }
            }
            let (range, can_undo, can_redo, has_scenario) = {
                let Ok(engine) = self.engine.lock() else {
                    return;
                };
                let range = engine.scenario.as_ref().map(time_range).unwrap_or((0.0, 1.0));
                (range, engine.can_undo(), engine.can_redo(), engine.scenario.is_some())
            };
            let _ = ctrl;

            egui::Panel::top("menubar").frame(egui::Frame::NONE.fill(Tokens::get().chrome).inner_margin(egui::Margin::symmetric(6, 3))).show(
                ui,
                |ui| {
                    self.draw_menubar(ui);
                },
            );

            egui::Panel::top("toolbar").frame(egui::Frame::NONE.fill(Tokens::get().chrome_dark).inner_margin(egui::Margin::symmetric(6, 3))).show(
                ui,
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let (play_icon, play_key) = if self.playing { (icons::Icon::Pause, "pause") } else { (icons::Icon::Play, "play") };
                        if icons::button(ui, play_icon, 18.0, self.language.t(play_key)).clicked() {
                            self.playing = !self.playing;
                        }
                        if ui.button(self.language.t("Reset time")).clicked()
                            && let Ok(mut engine) = self.engine.lock()
                        {
                            engine.minutes = range.0;
                        }
                        ui.separator();
                        let add_label = self.language.t("Add");
                        ui.menu_button(add_label, |ui| {
                            if ui.button(self.language.t("New satellite")).clicked() {
                                self.request_object_action(ObjectAction::Create(CreateKind::Satellite));
                                ui.close();
                            }
                            if ui.button(self.language.t("New facility")).clicked() {
                                self.request_object_action(ObjectAction::Create(CreateKind::Facility));
                                ui.close();
                            }
                            if ui.button(self.language.t("New target")).clicked() {
                                self.request_object_action(ObjectAction::Create(CreateKind::Target));
                                ui.close();
                            }
                            if ui.button(self.language.t("New sensor")).clicked() {
                                self.request_object_action(ObjectAction::Create(CreateKind::Sensor));
                                ui.close();
                            }
                        });
                        ui.separator();
                        if ui.selectable_label(self.view == View::SolarSystem, self.language.t("Solar System")).clicked() {
                            self.run_command("view.solar_system");
                        }
                        if ui.button(self.language.t("Inner Solar System")).clicked() {
                            self.run_command("view.solar_inner");
                        }
                        ui.selectable_value(&mut self.view, View::Globe, self.language.t("3D Globe"));
                        if ui.selectable_label(self.view == View::Orbit2d, self.language.t("2D Map")).clicked() {
                            if self.view == View::SolarSystem {
                                self.central_body = CentralBody::Sun;
                            }
                            self.view = View::Orbit2d;
                            self.camera.reset();
                        }
                        ui.selectable_value(&mut self.view, View::Galaxy, self.language.t("Galaxy"));
                        ui.separator();
                        let mut body = self.central_body;
                        let body_text = self.body_label(self.central_body);
                        egui::ComboBox::from_id_salt("toolbar-body").selected_text(body_text).show_ui(ui, |ui| {
                            ui.label(self.language.t("Star"));
                            if let Some(spec) = BodyCatalog::get("sun") {
                                if ui.selectable_label(body == CentralBody::Sun, body_option_text(self.language, CentralBody::Sun)).clicked() {
                                    body = CentralBody::Sun;
                                }
                                let _ = spec;
                            }
                            ui.separator();
                            ui.label(self.language.t("Planets"));
                            for spec in BodyCatalog::planets() {
                                let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                                if ui.selectable_label(body == candidate, self.body_label(candidate)).clicked() {
                                    body = candidate;
                                }
                            }
                            ui.separator();
                            ui.label(self.language.t("Dwarf planets"));
                            for spec in BodyCatalog::dwarf_planets() {
                                let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                                if ui.selectable_label(body == candidate, body_spec_text(self.language, spec)).clicked() {
                                    body = candidate;
                                }
                            }
                            ui.separator();
                            ui.label(self.language.t("Moons"));
                            for spec in BodyCatalog::satellites() {
                                let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                                if ui.selectable_label(body == candidate, body_spec_text(self.language, spec)).clicked() {
                                    body = candidate;
                                }
                            }
                        });
                        if body != self.central_body {
                            self.select_body(body);
                        }
                        let mut frame = self.display_frame;
                        egui::ComboBox::from_id_salt("toolbar-frame").selected_text(frame_label(self.language, frame)).show_ui(ui, |ui| {
                            for candidate in DisplayFrame::ALL {
                                ui.selectable_value(&mut frame, candidate, frame_label(self.language, candidate));
                            }
                        });
                        if frame != self.display_frame {
                            self.display_frame = frame;
                            self.apply_engine_display();
                        }
                        ui.separator();
                        if ui.add_enabled(can_undo, egui::Button::new(self.language.t("Undo"))).clicked() {
                            self.undo();
                        }
                        if ui.add_enabled(can_redo, egui::Button::new(self.language.t("Redo"))).clicked() {
                            self.redo();
                        }
                        ui.separator();
                        if icons::button(ui, icons::Icon::Target, 18.0, self.language.t("Reset camera")).clicked() {
                            self.reset_universe_camera();
                        }
                        if icons::button(ui, icons::Icon::View, 18.0, self.language.t("Scenario tree")).clicked() {
                            self.run_command("ui.window.tree");
                        }
                        if icons::button(ui, icons::Icon::Selected, 18.0, self.language.t("Properties")).clicked() {
                            self.run_command("ui.window.tools");
                        }
                        if icons::button(ui, icons::Icon::Time, 18.0, self.language.t("Time")).clicked() {
                            self.run_command("ui.window.time");
                        }
                        if icons::button(ui, icons::Icon::Warning, 18.0, self.language.t("Status")).clicked() {
                            self.status_window_open = !self.status_window_open;
                        }
                        if icons::button(ui, icons::Icon::Settings, 18.0, self.language.t("Tools")).clicked() {
                            self.active_tab = RightTab::Tools;
                            self.tools_window_open = true;
                        }
                    });
                },
            );

            if has_scenario && self.tree_window_open {
                let mut open = self.tree_window_open;
                egui::Window::new(self.language.t("Scenario tree"))
                    .id(egui::Id::unique("tree-window"))
                    .open(&mut open)
                    .default_pos(egui::pos2(12.0, 128.0))
                    .default_size(egui::vec2(260.0, 500.0))
                    .show(ui.ctx(), |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            self.draw_tree(ui);
                        });
                    });
                self.tree_window_open = open;
            }
            if has_scenario && self.tools_window_open {
                let mut open = self.tools_window_open;
                egui::Window::new(self.language.t(self.active_tab.as_key()))
                    .id(egui::Id::unique("tools-window"))
                    .open(&mut open)
                    .default_pos(egui::pos2(896.0, 128.0))
                    .default_size(egui::vec2(360.0, 500.0))
                    .show(ui.ctx(), |ui| {
                        ui.horizontal(|ui| {
                            for tab in RightTab::ALL {
                                ui.selectable_value(&mut self.active_tab, tab, self.language.t(tab.as_key()));
                            }
                        });
                        ui.separator();
                        {
                            let style = ui.style_mut();
                            style.spacing.scroll.floating = false;
                            style.spacing.scroll.bar_width = 10.0;
                            style.spacing.scroll.bar_inner_margin = 2.0;
                            style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(95, 125, 155);
                            style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(120, 165, 205);
                            style.visuals.extreme_bg_color = Color32::from_rgb(28, 36, 46);
                        }
                        let mut right_scroll = egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                            .id_salt("right-scroll");
                        if let Some(offset) = self.right_scroll_offset {
                            right_scroll = right_scroll.vertical_scroll_offset(offset);
                        }
                        right_scroll.show(ui, |ui| match self.active_tab {
                            RightTab::Properties => {
                                self.draw_properties(ui);
                                ui.separator();
                                self.draw_legend(ui);
                            }
                            RightTab::Access => self.draw_access(ui),
                            RightTab::Report => self.draw_report(ui),
                            RightTab::Tools => {
                                ui.horizontal_wrapped(|ui| {
                                    for tab in ToolsTab::ALL {
                                        ui.selectable_value(&mut self.tools_tab, tab, self.language.t(tab.label_key()));
                                    }
                                });
                                ui.separator();
                                match self.tools_tab {
                                    ToolsTab::Import => self.draw_import(ui),
                                    ToolsTab::Kernels => self.draw_kernels(ui),
                                    ToolsTab::Ai => self.draw_ai(ui),
                                    ToolsTab::Standards => self.draw_standards(ui),
                                    ToolsTab::Knowledge => self.draw_knowledge(ui),
                                }
                            }
                        });
                    });
                self.tools_window_open = open;
            }

            if self.time_window_open {
                let mut open = self.time_window_open;
                egui::Window::new(self.language.t("Time"))
                    .id(egui::Id::unique("time-window"))
                    .open(&mut open)
                    .default_pos(egui::pos2(300.0, 110.0))
                    .default_width(760.0)
                    .show(ui.ctx(), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(self.language.t("Time"));
                            let visuals = ui.visuals_mut();
                            visuals.widgets.inactive.bg_fill = Color32::from_rgb(38, 58, 78);
                            visuals.widgets.hovered.bg_fill = Color32::from_rgb(58, 88, 118);
                            visuals.selection.bg_fill = Color32::from_rgb(78, 138, 198);
                            let mut minutes = self.engine.lock().map(|engine| engine.minutes).unwrap_or(range.0);
                            let slider_width = (ui.available_width() - 180.0).max(120.0);
                            if ui.add_sized([slider_width, 18.0], egui::Slider::new(&mut minutes, range.0..=range.1).show_value(false)).changed()
                                && let Ok(mut engine) = self.engine.lock()
                            {
                                engine.minutes = minutes;
                            }
                            ui.label(if self.dirty { format!("● {}", self.language.t("Unsaved")) } else { String::new() });
                        });
                        ui.horizontal(|ui| {
                            if ui.button(self.language.t(if self.playing { "Pause" } else { "Play" })).clicked() {
                                self.playing = !self.playing;
                            }
                            ui.label(self.language.t("Speed"));
                            ui.add(egui::DragValue::new(&mut self.speed).range(0.1..=86_400.0).speed(1.0).suffix("×"));
                            if ui.button(self.language.t("Reset time")).clicked()
                                && let Ok(mut engine) = self.engine.lock()
                            {
                                engine.minutes = range.0;
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            let status = if self.status.is_empty() { self.language.t("Status").to_string() } else { self.status.clone() };
                            ui.colored_label(Color32::from_rgb(150, 180, 200), status);
                            ui.separator();
                            if let i18n::CatalogStatus::Unavailable(error) = self.language.catalog_status() {
                                ui.colored_label(Tokens::get().warn, format!("Language resource unavailable: {error}"));
                                ui.separator();
                            }
                            if let Ok(engine) = self.engine.lock()
                                && let Some(scenario) = &engine.scenario
                            {
                                ui.label(format!(
                                    "{}: {}",
                                    self.language.t("Objects"),
                                    scenario.satellites.len() + scenario.facilities.len() + scenario.targets.len() + scenario.sensors.len()
                                ));
                                ui.separator();
                            }
                            if let Some(selected) = &self.selected {
                                ui.label(format!("{}: {selected}", self.language.t("Selected")));
                                ui.separator();
                            }
                            ui.label(&self.spice_status);

                            ui.separator();

                            if let Ok(engine) = self.engine.lock()
                                && let Some(scenario) = &engine.scenario
                            {
                                ui.label(engine.current_epoch().map(|epoch| format_clock(scenario, epoch)).unwrap_or_else(|_| "—".into()));
                            }
                        });
                    });
                self.time_window_open = open;
            }

            egui::Panel::bottom("status-bar").show(ui, |ui| {
                ui.horizontal(|ui| {
                    let status = if self.status.trim().is_empty() { self.language.t("Status").to_string() } else { self.status.clone() };
                    let status_width = (ui.available_width() - 520.0).max(120.0);
                    ui.add_sized(egui::vec2(status_width, 16.0), egui::Label::new(status).truncate());
                    if self.dirty {
                        ui.colored_label(Color32::from_rgb(220, 175, 120), self.language.t("Unsaved"));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(format!("STKCraft v{}", env!("CARGO_PKG_VERSION")));
                        if let Ok(engine) = self.engine.lock()
                            && let Some(scenario) = &engine.scenario
                        {
                            ui.label(scenario.name.clone());
                        }
                    });
                });
            });

            egui::CentralPanel::default().show(ui, |ui| {
                if has_scenario || self.central_body_override || matches!(self.view, View::SolarSystem | View::Galaxy) {
                    if self.view != View::Map {
                        ui.horizontal_wrapped(|ui| {
                            let path = self
                                .engine
                                .lock()
                                .ok()
                                .map(|engine| menus::focus_path(&self.universe.camera.target, engine.scenario.as_ref()))
                                .unwrap_or_default();
                            for (index, (id, label)) in path.iter().enumerate() {
                                if index > 0 {
                                    ui.label("›");
                                }
                                let display = if let Some(body) = stkcraft_render::universe::node(id).and_then(|node| node.body) {
                                    self.language.t(body.name)
                                } else if id == "milky-way" {
                                    self.language.t("Milky Way")
                                } else if id == "solar-system" {
                                    self.language.t("Solar System")
                                } else {
                                    label.as_str()
                                };
                                if index + 1 == path.len() {
                                    ui.strong(display);
                                } else if ui.small_button(display).clicked() {
                                    self.pending_focus = Some(id.clone());
                                }
                            }
                        });
                    }
                    if !has_scenario {
                        ui.label(self.language.t("Preview epoch: 2026-01-01 UTC · create or open a scenario to set mission time"));
                    }
                    self.draw_canvas(ui);
                } else {
                    self.draw_welcome(ui);
                }
            });

            let ctx = ui.ctx().clone();
            if self.palette_open {
                self.draw_palette(&ctx);
            }
            if self.about_open {
                self.draw_about(&ctx);
            }
            self.draw_exit_confirm(&ctx);
            self.draw_create_dialog(&ctx);
            self.draw_scenario_edit(&ctx);
            self.draw_satellite_edit(&ctx);
            self.draw_rename_dialog(&ctx);
            self.draw_delete_confirm(&ctx);
            self.draw_confirm_dialog(&ctx);
            self.draw_shortcuts(&ctx);
            if let Some(menu) = self.force_menu {
                self.draw_forced_menu(&ctx, menu);
            }

            if let Some(id) = self.pending_focus.take() {
                self.run_command(&format!("view.focus.{id}"));
            }
            if let Some(body) = self.pending_body.take() {
                self.select_body(body);
            }
            if let Some(action) = self.pending_object.take() {
                self.apply_object_action(action);
            }
            if let Some(action) = self.pending_file.take() {
                let needs_confirm =
                    self.dirty && matches!(action, PendingFile::New | PendingFile::OpenDialog | PendingFile::Open(_) | PendingFile::Sample);
                if needs_confirm {
                    self.confirm_discard = Some(action);
                } else {
                    self.run_file_action(action);
                }
            }
            if self.pending_export_png {
                self.pending_export_png = false;
                self.export_png_to("ui-export.png", 1280, 800);
            }
            if self.pending_access_compute {
                self.pending_access_compute = false;
                if let (Some(from), Some(to)) = (self.access_from.clone(), self.access_to.clone()) {
                    self.compute_access(&from, &to, range.0, range.1);
                }
            }
            if let Some(edit) = self.pending_edit.take() {
                self.apply_edit(edit);
            }
            if let Some((name, propagator)) = self.pending_propagator.take() {
                self.set_propagator(&name, propagator);
            }

            self.ui_screenshot_frames = self.ui_screenshot_frames.saturating_add(1);
            if self.ui_screenshot.is_some() && self.ui_screenshot_start.is_none() {
                self.ui_screenshot_start = Some(ctx.input(|input| input.time));
            }
            let elapsed = self.ui_screenshot_start.map(|start| ctx.input(|input| input.time) - start).unwrap_or(0.0);
            #[cfg(not(target_arch = "wasm32"))]
            let kernel_loading = self.managed_kernels.as_ref().is_some_and(|manager| manager.is_pending());
            #[cfg(target_arch = "wasm32")]
            let kernel_loading = false;
            if !self.ui_screenshot_requested
                && self.ui_screenshot_frames >= 3
                && ((!self.trajectory_cache.is_pending() && !kernel_loading) || elapsed >= 60.0)
                && let Some(path) = self.ui_screenshot.clone()
            {
                self.ui_screenshot_requested = true;
                let ctx_for_close = ctx.clone();
                let target_size = self.ui_screenshot_size;
                ctx.request_screenshot(move |image| {
                    let width = image.size[0];
                    let height = image.size[1];
                    let mut rgba = Vec::with_capacity(width.saturating_mul(height).saturating_mul(4));
                    for pixel in &image.pixels {
                        rgba.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), pixel.a()]);
                    }
                    if let Some(buffer) = image::RgbaImage::from_raw(width as u32, height as u32, rgba) {
                        let saved = if let Some((target_width, target_height)) = target_size {
                            if target_width > 0 && target_height > 0 && (target_width, target_height) != (buffer.width(), buffer.height()) {
                                image::imageops::resize(&buffer, target_width, target_height, image::imageops::FilterType::Triangle)
                            } else {
                                buffer.clone()
                            }
                        } else {
                            buffer.clone()
                        };
                        let _ = saved.save(&path);
                    }
                    ctx_for_close.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"view":format!("{:?}",self.view)})
        });
        __result
    }
}
impl eframe::App for StkApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let __trace = stkcraft_trace::begin(
            "ui::StkApp::ui",
            || serde_json::json!({"view":format!("{:?}",self.view),"width":ui.available_width(),"height":ui.available_height()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.show(ui);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"view":format!("{:?}",self.view)})
        });
        __result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn engine_with_objects() -> Engine {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::engine_with_objects", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut engine = Engine::new();
            engine.execute("scenario.sample", &Default::default()).unwrap();
            if let Some(scenario) = engine.scenario.as_mut() {
                scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
                scenario.add_target("TARGET-1", 35.0, -120.0, 0.0, None).unwrap();
                scenario.add_sensor("STATION-SENSOR", "STATION", 30.0, 45.0, 10.0, None).unwrap();
            }
            engine
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn time_range_is_seven_days_for_sample() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::time_range_is_seven_days_for_sample", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let s = Scenario::sample();
            let (start, stop) = time_range(&s);
            assert!((start - 0.0).abs() < f64::EPSILON);
            assert!((stop - 10_080.0).abs() < 1.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn solar_overview_is_analytic_while_globe_keeps_kernel() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::solar_overview_is_analytic_while_globe_keeps_kernel", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.spice_positions.insert("sun".to_string(), Vec3::new(1.0e8, 0.0, 0.0));
            app.view = View::SolarSystem;
            let overview = {
                let engine = shared.lock().unwrap();
                app.world_for_view(&engine).unwrap()
            };
            assert!(overview.bodies.iter().all(|body| body.quality != stkcraft_render::universe::StateQuality::Kernel));
            app.view = View::Globe;
            let globe = {
                let engine = shared.lock().unwrap();
                app.world_for_view(&engine).unwrap()
            };
            assert!(globe.bodies.iter().any(|body| body.id == "sun" && body.quality == stkcraft_render::universe::StateQuality::Kernel));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn solar_overview_labels_survive_objects_in_the_real_world() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::solar_overview_labels_survive_objects_in_the_real_world", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.view = View::SolarSystem;
            let world = {
                let engine = shared.lock().unwrap();
                app.world_for_view(&engine).unwrap()
            };
            app.universe.camera.focus("solar-system", &world).unwrap();
            let frame = stkcraft_render::universe::prepare(&world, &app.universe.camera, 1280, 800, None).unwrap();
            for id in ["mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune"] {
                let anchor = frame.anchors.iter().find(|anchor| anchor.id == id).unwrap();
                assert!(anchor.label_visible, "{id} label is hidden in the app world");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn solar_empty_workspace_does_not_create_a_mission() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::solar_empty_workspace_does_not_create_a_mission", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = Arc::new(Mutex::new(Engine::new()));
            let mut app = StkApp::new(engine.clone());
            let ctx = egui::Context::default();
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            assert!(!output.shapes.is_empty());
            assert!(engine.lock().unwrap().scenario.is_none());
            output.textures_delta.clear();
            app.run_command("view.focus.earth");
            let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            assert!(!app.notes.iter().any(|note| note.contains("orbit tracks: analytic preview")));
            assert!(engine.lock().unwrap().scenario.is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn earth_fixed_camera_keeps_facility_projection_over_six_hours() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::earth_fixed_camera_keeps_facility_projection_over_six_hours", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.add_facility("REFERENCE-SITE", 18.0, 42.0, 0.0, None).unwrap();
            let mut app = StkApp::new(Arc::new(Mutex::new(Engine::new())));
            app.display_frame = DisplayFrame::Itrf;
            let mut projections = Vec::new();
            for minutes in [0.0, 360.0] {
                let world = WorldSnapshot::build_with_resolvers(
                    &scenario,
                    minutes,
                    &SceneOptions::new(),
                    &|name, frame, t| scenario.object_state(name, frame, t),
                    &|body, t| scenario.body_origin_icrf(body, t),
                )
                .unwrap();
                app.universe.camera.set_reference(app.display_frame, &world).unwrap();
                let site = world.objects.iter().find(|object| object.id == "REFERENCE-SITE").unwrap();
                let point = app.universe.camera.view(&world, 800, 600).unwrap().project(site.position).unwrap();
                projections.push(point);
            }
            let first = projections.first().unwrap();
            let last = projections.last().unwrap();
            assert!((first.0 - last.0).abs() < 1e-6, "fixed-site horizontal projection moved");
            assert!((first.1 - last.1).abs() < 1e-6, "fixed-site vertical projection moved");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn focus_on_missing_satellite_waits_for_its_ephemeris() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::focus_on_missing_satellite_waits_for_its_ephemeris", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut app = StkApp::new(Arc::new(Mutex::new(engine_with_objects())));
            app.set_focus("titan");
            assert_eq!(app.pending_body_focus.as_deref(), Some("titan"));
            app.set_focus("earth");
            assert!(app.pending_body_focus.is_none(), "a new focus cancels the pending one");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn focus_reports_incompatible_coordinate_scale_instead_of_generic_missing_body() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::focus_reports_incompatible_coordinate_scale_instead_of_generic_missing_body", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut app = StkApp::new(Arc::new(Mutex::new(engine_with_objects())));
            app.language = Language::En;
            app.spice_positions.insert("earth".into(), Vec3::new(1000.0, 2000.0, 3000.0));
            assert!(!app.focus_universe("moon"));
            assert!(app.status.contains("analytic coordinates cannot be combined"), "{}", app.status);
            assert!(app.status.contains("moon") && app.status.contains("earth"), "{}", app.status);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn structured_scale_notice_precedes_other_notes_in_both_views() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::structured_scale_notice_precedes_other_notes_in_both_views", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let options = SceneOptions::new().with_body_position("earth", Vec3::new(1000.0, 2000.0, 3000.0));
            let world = WorldSnapshot::build_with_resolvers(
                &scenario,
                0.0,
                &options,
                &|name, frame, minutes| scenario.object_state(name, frame, minutes),
                &|body, minutes| scenario.body_origin_icrf(body, minutes),
            )
            .unwrap();
            let scene = stkcraft_render::orbit2d::build(&world, "earth", 800, 400, 1.0).unwrap();
            let frame = universe::prepare(&world, &universe::Camera3d::default(), 800, 400, None).unwrap();
            let notes = (0..8).map(|i| format!("ordinary note {i}")).collect::<Vec<_>>();
            for notices in [&scene.notices, &frame.notices] {
                let shown = prioritized_scene_notes(Language::En, notices, &notes, "earth");
                assert!(shown.first().unwrap().contains("analytic coordinates cannot be combined"), "{shown:?}");
                assert!(shown.first().unwrap().contains("moon") && shown.first().unwrap().contains("earth"), "{shown:?}");
            }
            let other = stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id: "titan", kernel_parent_id: "saturn" };
            let moon = stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id: "moon", kernel_parent_id: "earth" };
            let mut many = vec![other; 7];
            many.push(moon);
            assert!(prioritized_scene_notes(Language::En, &many, &notes, "earth")[0].contains("moon"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn local_scene_notices_exclude_unrelated_bodies_and_global_summary_retains_all() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::local_scene_notices_exclude_unrelated_bodies_and_global_summary_retains_all", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            use stkcraft_render::SceneNotice::IncompatibleAnalyticBody as Notice;
            let notices = [
                Notice { body_id: "moon", kernel_parent_id: "earth" },
                Notice { body_id: "mars", kernel_parent_id: "sun" },
                Notice { body_id: "titan", kernel_parent_id: "saturn" },
                Notice { body_id: "jupiter", kernel_parent_id: "sun" },
                Notice { body_id: "uranus", kernel_parent_id: "sun" },
                Notice { body_id: "neptune", kernel_parent_id: "sun" },
            ];
            let notes = vec!["Saturn orbit trajectory".to_string()];
            let saturn = prioritized_scene_notes(Language::En, &notices, &notes, "saturn");
            assert!(saturn.iter().any(|line| line.contains("titan")));
            assert!(
                saturn
                    .iter()
                    .all(|line| !line.contains("mars") && !line.contains("jupiter") && !line.contains("uranus") && !line.contains("neptune"))
            );
            assert!(saturn.contains(&notes[0]));
            for focus in ["earth", "moon"] {
                let lines = prioritized_scene_notes(Language::En, &notices, &notes, focus);
                assert!(lines.iter().any(|line| line.contains("moon") && line.contains("earth")));
                assert!(lines.iter().all(|line| !line.contains("titan") && !line.contains("mars")));
                assert!(lines.contains(&notes[0]));
            }
            for focus in ["solar-system", "milky-way"] {
                let lines = prioritized_scene_notes(Language::En, &notices, &notes, focus);
                let summary = lines.join(" ");
                for body in ["moon", "mars", "titan", "jupiter", "uranus", "neptune"] {
                    assert!(summary.contains(body), "{focus} missing {body}: {summary}");
                }
                assert!(lines.contains(&notes[0]));
            }
            let many = vec![Notice { body_id: "moon", kernel_parent_id: "earth" }; 100];
            let lines = prioritized_scene_notes(Language::En, &many, &notes, "solar-system");
            assert!(lines[0].contains("Additional hidden bodies: 88"), "{lines:?}");
            assert!(lines[0].len() < 500, "summary must be bounded");
            assert!(lines.contains(&notes[0]));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn export_rejects_unpresented_structured_notice_before_overwriting() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::export_rejects_unpresented_structured_notice_before_overwriting", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            const HASH: &str = "a3f1fc4785ac43668274e4f1e7a3bc002c7003c57d427bcc9dec44f7e895af22";
            let mut engine = engine_with_objects();
            crate::time_fixture::load(&mut engine);
            let source = manual_spk_fixture("notice-export");
            engine.execute("kernel.load", &json!({"path":source,"sha256":HASH})).unwrap();
            let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
            app.language = Language::En;
            let destination = std::env::temp_dir().join(format!("stkcraft-notice-export-{}.png", std::process::id()));
            let original = b"existing image";
            std::fs::write(&destination, original).unwrap();
            for view in [View::Globe, View::SolarSystem, View::Orbit2d, View::Map] {
                app.view = view;
                app.export_png_to(&destination.to_string_lossy(), 320, 200);
                assert!(std::fs::read(&destination).unwrap() == original, "{view:?} overwrote an existing file");
                assert!(app.status.contains("analytic coordinates cannot be combined"), "{view:?}: {}", app.status);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hierarchy_navigation_preserves_mission_body_and_frame() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::hierarchy_navigation_preserves_mission_body_and_frame", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let before = shared.lock().unwrap().scenario.clone().unwrap();
            let mut app = StkApp::new(Arc::clone(&shared));
            for body in [CentralBody::Moon, CentralBody::Sun, CentralBody::Earth] {
                app.select_body(body);
                let guard = shared.lock().unwrap();
                let after = guard.scenario.as_ref().unwrap();
                assert_eq!(after.central_body, before.central_body, "camera focus changed mission body");
                assert_eq!(after.display_frame, before.display_frame, "camera focus changed mission frame");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn welcome_is_default_and_solar_navigation_preserves_mission_body() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::welcome_is_default_and_solar_navigation_preserves_mission_body", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = Arc::new(Mutex::new(engine_with_objects()));
            let before = engine.lock().unwrap().scenario.as_ref().unwrap().central_body;
            let mut app = StkApp::new(engine.clone());
            assert_eq!(app.view, View::Globe);
            app.run_command("view.solar_inner");
            assert!(app.camera.zoom > 10.0);
            app.run_command("view.solar_system");
            assert_eq!(app.camera.zoom, 1.0);
            app.run_command("view.focus.sun");
            assert_eq!(app.view, View::Globe);
            assert_eq!(app.central_body, CentralBody::Sun);
            app.run_command("view.solar_system");
            assert_eq!(engine.lock().unwrap().scenario.as_ref().unwrap().central_body, before);
            app.palette_query = "solar".to_string();
            assert!(app.filtered_commands().iter().any(|(id, _, _)| id == "view.solar_system"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn advance_wraps_within_range() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::advance_wraps_within_range", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let range = (0.0, 100.0);
            assert!((advance_minutes(0.0, 60.0, 1.0, range) - 1.0).abs() < 1e-9);
            assert!((advance_minutes(99.0, 120.0, 1.0, range) - 1.0).abs() < 1e-9);
            assert_eq!(advance_minutes(f64::NAN, 60.0, 1.0, range), 0.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn camera_drag_updates_orientation() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::camera_drag_updates_orientation", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut camera = Camera::default();
            let before = camera.yaw;
            camera.drag(10.0, 0.0);
            assert!((camera.yaw - before).abs() > 0.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn object_tree_groups_and_nests_sensors() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::object_tree_groups_and_nests_sensors", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let scenario = engine.scenario.as_ref().unwrap();
            let rows = object_tree(scenario);
            let satellites: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Satellite).collect();
            let facilities: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Facility).collect();
            let targets: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Target).collect();
            let sensors: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Sensor).collect();
            assert_eq!(satellites.len(), 2);
            assert!(satellites.iter().all(|row| row.propagator == Some(Propagator::Sgp4)));
            assert_eq!(facilities.len(), 1);
            assert_eq!(targets.len(), 1);
            assert_eq!(sensors.len(), 1);
            assert_eq!(sensors[0].depth, 1);
            let facility_index = rows.iter().position(|row| row.name == "STATION").unwrap();
            assert_eq!(rows[facility_index + 1].name, "STATION-SENSOR");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn display_unit_and_time_format_are_used() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::display_unit_and_time_format_are_used", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let mut scenario = engine.scenario.as_ref().unwrap().clone();
            scenario.display.length_unit = LengthUnit::Mi;
            assert!(format_length(&scenario, 100.0).contains("mi"));
            scenario.display.length_unit = LengthUnit::Km;
            assert!(format_length(&scenario, 100.0).contains("km"));
            scenario.display.time_format = TimeFormat::Jd;
            let jd = format_clock(&scenario, scenario.epoch);
            scenario.display.time_format = TimeFormat::Iso;
            let iso = format_clock(&scenario, scenario.epoch);
            assert!(jd.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-'));
            assert!(iso.contains('T') && iso.ends_with('Z'));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn save_and_load_round_trip() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::save_and_load_round_trip", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let dir = std::env::temp_dir().join("stkcraft-ui-save-test");
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("scenario.stkcraft");
            let mut app = StkApp::new(shared);
            app.save_to_path(&path);
            assert!(path.exists(), "{}", app.status);
            app.open_path(&path);
            assert!(app.status.contains(&app.language.t("Open…").to_string()), "{}", app.status);
            let _ = std::fs::remove_file(&path);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn display_refresh_does_not_log_background_scenario_queries() {
        let __trace =
            stkcraft_trace::begin(
                "crates::ui-egui::src::lib::display_refresh_does_not_log_background_scenario_queries",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = std::env::temp_dir().join(format!("stkcraft-ui-poll-log-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let mut engine = Engine::new();
            engine.set_diagnostics(stkcraft_engine::diagnostics::Diagnostics::open(&dir).unwrap());
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            for _ in 0..10 {
                app.sync_engine_display();
            }
            shared.lock().unwrap().execute("scenario.sample", &Default::default()).unwrap();
            for _ in 0..10 {
                app.sync_engine_display();
            }
            let mut content = String::new();
            for level in ["debug", "info", "warn", "error"] {
                for entry in std::fs::read_dir(dir.join(level)).unwrap() {
                    content.push_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap());
                }
            }
            assert!(!content.contains("scenario.info"), "background reads must not masquerade as user commands");
            assert!(content.contains("scenario.sample"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn selectors_update_engine_state() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::selectors_update_engine_state", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.display_frame = DisplayFrame::Itrf;
            app.central_body = CentralBody::Sun;
            app.access_from = Some("STATION".to_string());
            app.access_to = Some("ISS (ZARYA)".to_string());
            app.access_windows = vec![(0.0, 10_000.0)];
            app.language = Language::ZhHans;
            app.palette_open = true;
            app.about_open = true;
            app.apply_engine_display();
            assert!(app.status.starts_with("Display frame:"), "{}", app.status);
            app.sync_engine_display();
            assert_eq!(app.engine_display_frame.as_deref(), Some("itrf"));
            assert_eq!(app.engine_central_body.as_deref(), Some("earth"));
            assert!(app.eop_summary.starts_with("EOP:"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn display_state_parses_and_defaults() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::display_state_parses_and_defaults", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
            assert_eq!(app.display_frame, DisplayFrame::Icrf);
            assert_eq!(app.central_body, CentralBody::Earth);
            assert!(app.eop_summary.starts_with("EOP:"));
            app.display_frame = DisplayFrame::Teme;
            app.central_body = CentralBody::Moon;
            assert_eq!(parse_display_frame("itrf"), Some(DisplayFrame::Itrf));
            assert_eq!(parse_display_frame("teme"), Some(DisplayFrame::Teme));
            assert_eq!(parse_display_frame("fixed"), Some(DisplayFrame::Itrf));
            assert_eq!(parse_central_body("sun"), Some(CentralBody::Sun));
            assert_eq!(parse_central_body("earth"), Some(CentralBody::Earth));
            assert_eq!(parse_central_body("mars"), None);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn propagator_selection_updates_engine() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::propagator_selection_updates_engine", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.set_propagator("ISS (ZARYA)", Propagator::Hpop);
            assert!(app.status.contains("hpop"), "{}", app.status);
            let engine = shared.lock().unwrap();
            let satellite = engine.scenario.as_ref().unwrap().satellite("ISS (ZARYA)").unwrap();
            assert_eq!(satellite.orbit_source.tle_model().unwrap().0, Propagator::Hpop);
            assert!(satellite.orbit_source.tle_model().unwrap().1.is_some());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sensor_edit_updates_engine() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::sensor_edit_updates_engine", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.apply_edit(PendingEdit::Sensor {
                name: "STATION-SENSOR".to_string(),
                rect: true,
                half: 30.0,
                half_w: 12.0,
                half_h: 6.0,
                tracking: true,
                target: "TARGET-1".to_string(),
                az: 0.0,
                el: 0.0,
            });
            assert!(app.status.contains("sensor.set"), "{}", app.status);
            let engine = shared.lock().unwrap();
            let scenario = engine.scenario.as_ref().unwrap();
            let sensor = scenario.sensors.iter().find(|sensor| sensor.name == "STATION-SENSOR").unwrap();
            match sensor.fov {
                SensorFov::Rectangular { half_width_deg, half_height_deg } => {
                    assert!((half_width_deg - 12.0).abs() < 1e-9);
                    assert!((half_height_deg - 6.0).abs() < 1e-9);
                }
                _ => panic!("expected rectangular fov"),
            }
            assert!(matches!(&sensor.boresight, Boresight::Tracking { target } if target == "TARGET-1"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn facility_edit_updates_engine() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::facility_edit_updates_engine", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.apply_edit(PendingEdit::Facility { name: "STATION".to_string(), lat: 10.5, lon: 20.5, height: 0.5, mask: 5.0 });
            assert!(app.status.contains("facility.set"), "{}", app.status);
            let engine = shared.lock().unwrap();
            let facility = engine.scenario.as_ref().unwrap().facilities.iter().find(|facility| facility.name == "STATION").unwrap();
            assert!((facility.lat_deg - 10.5).abs() < 1e-12);
            assert!((facility.elevation_mask_deg - 5.0).abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn access_panel_computes_windows() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::access_panel_computes_windows", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.access_from = Some("STATION".to_string());
            app.access_to = Some("ISS (ZARYA)".to_string());
            app.access_min_elevation_on = true;
            app.access_min_elevation = 0.0;
            app.compute_access("STATION", "ISS (ZARYA)", 0.0, 2880.0);
            assert!(app.access_status.starts_with("Access:"), "{}", app.access_status);
            assert!(app.access_overlay().is_some());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn view_presets_zoom_and_png_export() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::view_presets_zoom_and_png_export", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.apply_preset(ViewPreset::EarthFixed);
            assert_eq!(app.display_frame, DisplayFrame::Itrf);
            assert!(app.status.contains("Earth-fixed"), "{}", app.status);
            app.camera.zoom_by(0.5);
            assert!(app.camera.zoom > 1.0);
            app.camera.pan_by(10.0, -5.0);
            assert!((app.camera.pan_x - 10.0).abs() < 1e-6);
            app.apply_preset(ViewPreset::TopDown);
            assert!(app.camera.pitch > 1.0);
            let path = std::env::temp_dir().join("stkcraft_m6_export_test.png");
            let text = path.to_string_lossy().to_string();
            app.export_png_to(&text, 320, 200);
            assert!(app.status.contains("Exported"), "{}", app.status);
            assert!(path.exists());
            app.view = View::Map;
            app.export_png_to(&text, 320, 200);
            assert!(app.status.contains("Exported"), "{}", app.status);
            let map = image::open(&path).unwrap().to_rgba8();
            assert_eq!(map.dimensions(), (320, 200));
            assert!(map.pixels().any(|pixel| pixel.0[2] > pixel.0[0]), "Earth map image is present");
            let _ = std::fs::remove_file(&path);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn interactive_export_rejects_unavailable_element_state() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::interactive_export_rejects_unavailable_element_state", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut engine = engine_with_objects();
            let scenario = engine.scenario.as_mut().unwrap();
            let epoch = scenario.epoch.tai_seconds_f64();
            scenario
                .add_satellite_orbit(
                    "Probe",
                    stkcraft_scenario::BodyId::Mars,
                    Some(stkcraft_scenario::OrbitElements {
                        dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
                        epoch_tai: stkcraft_time::Epoch::from_tai_seconds_f64(epoch).unwrap(),
                        frame: stkcraft_scenario::ElementFrame::Icrf,
                        semi_major_axis_km: 4000.0,
                        eccentricity: 0.0,
                        inclination_deg: 0.0,
                        raan_deg: 0.0,
                        arg_perigee_deg: 0.0,
                        true_anomaly_deg: 0.0,
                    }),
                    None,
                    None,
                )
                .unwrap();
            let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
            let path = std::env::temp_dir().join(format!("stkcraft-unavailable-export-{}.png", std::process::id()));
            app.export_png_to(&path.to_string_lossy(), 320, 200);
            assert!(app.status.contains(app.language.t("Interactive element export unavailable pending background PCK verification")));
            assert!(!path.exists());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn interactive_export_rejects_spk_satellite_and_sensor_without_overwriting() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::interactive_export_rejects_spk_satellite_and_sensor_without_overwriting", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut engine = engine_with_objects();
            let scenario = engine.scenario.as_mut().unwrap();
            scenario.add_satellite_orbit("SPK-PROBE", BodyId::Earth, None, Some(42), None).unwrap();
            scenario.add_sensor("SPK-SENSOR", "SPK-PROBE", 30.0, 45.0, 10.0, None).unwrap();
            let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
            app.language = Language::En;
            let path = std::env::temp_dir().join(format!("stkcraft-spk-export-{}.png", std::process::id()));
            let original = b"existing image contents";
            std::fs::write(&path, original).unwrap();
            for view in [View::Globe, View::SolarSystem, View::Map, View::Orbit2d] {
                app.view = view;
                app.export_png_to(&path.to_string_lossy(), 320, 200);
                assert!(std::fs::read(&path).unwrap() == original, "{view:?} overwrote an existing file");
                assert!(
                    app.status.contains("SPK mission object export unavailable until coordinate-scale-aware states are implemented"),
                    "{view:?}: {}",
                    app.status
                );
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn verified_element_orbit_appears_after_background_validation() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::verified_element_orbit_appears_after_background_validation", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut engine = engine_with_objects();
            let scenario = engine.scenario.as_mut().unwrap();
            let epoch = scenario.epoch.tai_seconds_f64();
            scenario
                .add_satellite_orbit(
                    "Probe",
                    stkcraft_scenario::BodyId::Earth,
                    Some(stkcraft_scenario::OrbitElements {
                        dynamical_convention: DynamicalConvention::GeocentricTtScaled,
                        epoch_tai: stkcraft_time::Epoch::from_tai_seconds_f64(epoch).unwrap(),
                        frame: stkcraft_scenario::ElementFrame::Icrf,
                        semi_major_axis_km: 4000.0,
                        eccentricity: 0.0,
                        inclination_deg: 0.0,
                        raan_deg: 0.0,
                        arg_perigee_deg: 0.0,
                        true_anomaly_deg: 0.0,
                    }),
                    None,
                    None,
                )
                .unwrap();
            let path = std::env::temp_dir().join(format!("stkcraft-ui-gm-{}.tpc", std::process::id()));
            std::fs::write(&path, b"KPL/PCK\n\\begindata\nBODY399_GM = 4000\n").unwrap();
            engine
                .execute(
                    "kernel.bind_gm",
                    &serde_json::json!({"body":399,"path":path,
            "sha256":"7688ef7b857c3e97aa5f75fa191ca215279d5c85b947a122f61cb480a2c0ad51","dynamicalConvention":"geocentricTtScaled"}),
                )
                .unwrap();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            let context = egui::Context::default();
            let mut visible = false;
            for _ in 0..500 {
                let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
                });
                output.textures_delta.clear();
                let engine = shared.lock().unwrap();
                if let Ok(world) = app.world_for_view(&engine) {
                    visible = world.objects.iter().any(|object| object.id == "Probe")
                        && world.paths.iter().any(|path| path.object_id.as_deref() == Some("Probe"))
                        && stkcraft_render::orbit2d::build(&world, "earth", 800, 400, 1.0)
                            .is_ok_and(|scene| scene.labels.iter().any(|label| label.text == "Probe"));
                }
                if visible {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(visible, "a validated user-supplied GM should produce the element state and track");
            assert!(app.focus_universe("Probe"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn report_panel_generates_previews_exports_and_reports_errors() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::report_panel_generates_previews_exports_and_reports_errors", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.report_kind = "orbit".to_string();
            app.report_target = "ISS (ZARYA)".to_string();
            app.report_format = "txt".to_string();
            app.generate_report();
            assert!(app.report_status.starts_with("Report:"), "{}", app.report_status);
            assert!(!app.report_content.is_empty());
            assert!(app.report_content.contains("ISS"));
            app.report_format = "csv".to_string();
            app.generate_report();
            assert!(app.report_content.contains(','), "{}", app.report_content);
            app.report_target = "MISSING".to_string();
            app.generate_report();
            assert!(app.report_status.starts_with("Report failed:"), "{}", app.report_status);
            app.report_target = "ISS (ZARYA)".to_string();
            let report_path = std::env::temp_dir().join("stkcraft_m7_report.txt");
            app.report_save_path = report_path.to_string_lossy().to_string();
            app.save_report();
            assert!(app.report_status.starts_with("Report saved:"), "{}", app.report_status);
            assert!(report_path.exists());
            let chart_path = std::env::temp_dir().join("stkcraft_m7_report.svg");
            app.report_chart_format = "svg".to_string();
            app.export_chart_to(&chart_path.to_string_lossy(), 320, 200);
            assert!(app.report_status.starts_with("Chart exported:"), "{}", app.report_status);
            assert!(chart_path.exists());
            let _ = std::fs::remove_file(&report_path);
            let _ = std::fs::remove_file(&chart_path);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn stk_import_scan_import_and_error_report() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::stk_import_scan_import_and_error_report", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let stamp = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("stkcraft-ui-sc-{}-{stamp}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
            dir.join("Demo.sc"),
            "stk.v.12.0\nBEGIN Scenario\n Name \"Imported Demo\"\n BeginTime \"1 Jan 2026 00:00:00.000\"\n EndTime \"1 Jan 2026 01:00:00.000\"\nEND Scenario\n",
        )
        .unwrap();
            std::fs::write(
            dir.join("Sat1.sat"),
            "stk.v.12.0\nBEGIN Satellite\n Name \"Sat1\"\n Propagator \"SGP4\"\n TLE1 \"1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999\"\n TLE2 \"2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345\"\nEND Satellite\n",
        )
        .unwrap();
            std::fs::write(
                dir.join("Gs.fac"),
                "stk.v.12.0\nBEGIN Facility\n Name \"Gs\"\n Latitude 10.0\n Longitude 20.0\n Height 0.2\nEND Facility\n",
            )
            .unwrap();
            std::fs::write(dir.join("Tgt.tgt"), "stk.v.12.0\nBEGIN Target\n Name \"Tgt\"\n Latitude -5.0\n Longitude 30.0\nEND Target\n").unwrap();
            std::fs::write(
                dir.join("Sensor1.sen"),
                "stk.v.12.0\nBEGIN Sensor\n Name \"Sensor1\"\n Parent \"Sat1\"\n HalfAngle 12.0\n Azimuth 10.0\n Elevation 5.0\nEND Sensor\n",
            )
            .unwrap();
            std::fs::write(dir.join("Workbook.wb"), "recorded only\n").unwrap();

            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.stk_import_path = dir.to_string_lossy().to_string();
            app.scan_stk_import(false);
            assert!(app.stk_import_status.starts_with("STK import:"), "{}", app.stk_import_status);
            assert!(app.stk_import_report.contains("Imported Demo"));
            assert!(app.stk_import_report.contains("fidelity: A"));
            assert!(app.stk_import_report.contains("Sat1"));
            assert!(app.stk_import_report.contains("workbook"));
            app.scan_stk_import(true);
            assert!(app.stk_import_status.contains("imported"), "{}", app.stk_import_status);
            {
                let engine = shared.lock().unwrap();
                assert_eq!(engine.scenario.as_ref().unwrap().name, "Imported Demo");
            }
            app.stk_import_path = dir.join("missing").to_string_lossy().to_string();
            app.scan_stk_import(false);
            assert!(app.stk_import_status.contains("failed"), "{}", app.stk_import_status);
            let _ = std::fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn kernel_panel_lists_and_reports_errors() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::kernel_panel_lists_and_reports_errors", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.refresh_kernels();
            assert_eq!(app.kernel_list_text, "No kernels loaded");
            assert!(app.kernel_status.contains('0'), "{}", app.kernel_status);
            app.kernel_path = std::env::temp_dir().join("stkcraft_missing_kernel.bsp").to_string_lossy().to_string();
            app.load_kernel();
            assert!(app.kernel_status.contains("failed"), "{}", app.kernel_status);
            app.query_kernel();
            assert!(app.kernel_status.contains("failed"), "{}", app.kernel_status);
            let path = std::env::temp_dir().join(format!("stkcraft-panel-{}.tpc", std::process::id()));
            std::fs::write(&path, "KPL/PCK\n\\begindata\nBODY499_GM = 4000\n").unwrap();
            app.kernel_path = path.to_string_lossy().into_owned();
            app.load_kernel();
            assert!(app.kernel_list_text.contains("pck") && app.kernel_list_text.contains("stkcraft-panel-"), "{}", app.kernel_list_text);
            let renamed_spk = std::env::temp_dir().join(format!("stkcraft-panel-renamed-{}.dat", std::process::id()));
            std::fs::write(&renamed_spk, b"DAF/SPK ").unwrap();
            app.kernel_path = renamed_spk.to_string_lossy().into_owned();
            app.load_kernel();
            assert_eq!(app.kernel_status, app.language.t("Use the manual SPK fields and expected SHA-256"));
            assert_eq!(shared.lock().unwrap().kernel_generation(), 1);
            assert!(app.kernel_state_text.is_empty());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn kernel_state_panel_displays_actual_source_and_scale_metadata() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::kernel_state_panel_displays_actual_source_and_scale_metadata", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            const HASH: &str = "a3f1fc4785ac43668274e4f1e7a3bc002c7003c57d427bcc9dec44f7e895af22";
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let managed = manual_spk_fixture("query-unused-managed");
            let prepared = Engine::prepare_verified_spk(&managed, HASH).unwrap();
            shared.lock().unwrap().install_verified_spk(prepared).unwrap();
            let path = manual_spk_fixture("query-source");
            shared.lock().unwrap().execute("kernel.load", &json!({"path":path,"sha256":HASH})).unwrap();
            let mut app = StkApp::new(shared);
            app.language = Language::En;
            app.kernel_target = 42;
            app.kernel_center = 0;
            app.query_kernel();
            assert!(app.kernel_state_text.contains("query-source"), "{}", app.kernel_state_text);
            assert!(app.kernel_state_text.contains(HASH), "{}", app.kernel_state_text);
            assert!(app.kernel_state_text.contains("user-supplied"), "{}", app.kernel_state_text);
            assert!(app.kernel_state_text.contains("TDB"), "{}", app.kernel_state_text);
            assert!(app.kernel_state_text.contains("unverified"), "{}", app.kernel_state_text);
            assert!(!app.kernel_state_text.contains("query-unused-managed"), "{}", app.kernel_state_text);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn kernel_load_command_opens_the_manual_kernel_panel() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::kernel_load_command_opens_the_manual_kernel_panel", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(shared);
            app.tools_window_open = false;
            app.active_tab = RightTab::Properties;
            app.run_command("kernel.load");
            assert!(app.tools_window_open && app.active_tab == RightTab::Tools && app.tools_tab == ToolsTab::Kernels);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn manual_spk_fixture(label: &str) -> std::path::PathBuf {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::manual_spk_fixture", || stkcraft_trace::json!({"label":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut bytes = vec![0_u8; 9 * 1024];
            bytes[..8].copy_from_slice(b"DAF/SPK ");
            for (offset, value) in [(8, 2_i32), (12, 6), (76, 2), (1064, 42), (1068, 0), (1072, 1), (1076, 9), (1080, 1025), (1084, 1041)] {
                bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            for (offset, value) in [(1040, 1.0_f64), (1048, -60.0), (1056, 60.0)] {
                bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            }
            for (index, value) in
                [0.0_f64, 1.0, 2.0, -60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0, 60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0].into_iter().enumerate()
            {
                let offset = 8192 + index * 8;
                bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            }
            let path = std::env::temp_dir().join(format!(
                "stkcraft-manual-{label}-{}-{}.bsp",
                std::process::id(),
                TEST_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::write(&path, bytes).unwrap();
            path
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_manual_spk_test(app: &mut StkApp, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::finish_manual_spk_test", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for _ in 0..500 {
                {
                    let mut engine = app.engine.lock().unwrap();
                    app.manual_spk_loader.update(&mut engine, ctx);
                }
                if !app.manual_spk_loader.is_pending() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            panic!("manual SPK worker did not finish within bounded test interval");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn manual_spk_wrong_hash_does_not_block_or_modify_engine() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::manual_spk_wrong_hash_does_not_block_or_modify_engine", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let ctx = egui::Context::default();
            app.manual_spk_path = manual_spk_fixture("bad-hash").to_string_lossy().into_owned();
            app.manual_spk_sha256 = "0".repeat(64);
            app.start_manual_spk(&ctx);
            assert!(app.manual_spk_loader.is_pending());
            assert_eq!(shared.try_lock().unwrap().kernel_generation(), 0);
            app.run_command("ui.window.tree");
            assert!(app.manual_spk_loader.is_pending());
            app.start_manual_spk(&ctx);
            finish_manual_spk_test(&mut app, &ctx);
            assert!(matches!(app.manual_spk_loader.status, manual_spk::Status::Failed(_)));
            assert_eq!(shared.lock().unwrap().kernel_generation(), 0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn manual_spk_rejects_stale_completion_after_another_load() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::manual_spk_rejects_stale_completion_after_another_load", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let ctx = egui::Context::default();
            app.manual_spk_path = manual_spk_fixture("stale").to_string_lossy().into_owned();
            app.manual_spk_sha256 = "a3f1fc4785ac43668274e4f1e7a3bc002c7003c57d427bcc9dec44f7e895af22".into();
            app.start_manual_spk(&ctx);
            let pck = std::env::temp_dir().join(format!("stkcraft-spk-stale-{}.tpc", std::process::id()));
            std::fs::write(&pck, "KPL/PCK\n\\begindata\nBODY499_GM = 4000\n").unwrap();
            shared.lock().unwrap().execute("kernel.load", &serde_json::json!({"path":pck,"expectedKind":"non-spk"})).unwrap();
            finish_manual_spk_test(&mut app, &ctx);
            assert!(matches!(app.manual_spk_loader.status, manual_spk::Status::Stale));
            assert_eq!(shared.lock().unwrap().kernel_generation(), 1);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn manual_spk_installs_after_managed_and_uses_captured_inputs() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::manual_spk_installs_after_managed_and_uses_captured_inputs", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            const HASH: &str = "a3f1fc4785ac43668274e4f1e7a3bc002c7003c57d427bcc9dec44f7e895af22";
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let managed = manual_spk_fixture("managed");
            let prepared = Engine::prepare_verified_spk(&managed, HASH).unwrap();
            shared.lock().unwrap().install_verified_spk(prepared).unwrap();
            let previous_snapshot = shared.lock().unwrap().prepare_gm_validation().unwrap().validate();
            let mut app = StkApp::new(Arc::clone(&shared));
            let ctx = egui::Context::default();
            let selected = manual_spk_fixture("selected");
            app.manual_spk_path = selected.to_string_lossy().into_owned();
            app.manual_spk_sha256 = HASH.into();
            app.start_manual_spk(&ctx);
            app.manual_spk_path = "changed-after-submit".into();
            app.manual_spk_sha256 = "0".repeat(64);
            app.start_manual_spk(&ctx);
            assert!(app.manual_spk_loader.is_pending());
            finish_manual_spk_test(&mut app, &ctx);
            match &app.manual_spk_loader.status {
                manual_spk::Status::Loaded { path, sha256 } => {
                    assert!(path.contains("selected") && !path.contains("changed-after-submit"));
                    assert_eq!(sha256, HASH);
                }
                other => panic!("unexpected manual SPK status: {other:?}"),
            }
            let list = shared.lock().unwrap().execute("kernel.list", &serde_json::Value::Null).unwrap();
            assert_eq!(list["kernels"][0]["loadOrigin"], "managed-catalog");
            assert_eq!(list["kernels"][1]["loadOrigin"], "user-supplied");
            assert!(list["kernels"][1]["path"].as_str().unwrap().contains("selected"));
            assert!(shared.lock().unwrap().mission_snapshot_from_validation(&previous_snapshot).is_err());
            app.refresh_kernels_if_changed();
            assert!(app.kernel_list_text.contains("selected"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn manual_spk_messages_exist_in_all_external_language_catalogs() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::manual_spk_messages_exist_in_all_external_language_catalogs", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/i18n");
            let keys = [
                "Manual SPK file",
                "Expected SPK SHA-256",
                "SHA-256 confirms content identity, not the source's authority",
                "Verify and load SPK",
                "Verifying user-provided SPK in background",
                "User-provided SPK loaded; SHA-256 confirms content, not source",
                "Loaded kernels changed during verification; retry SPK loading",
                "SPK load failed",
                "Manual SPK loading is unavailable on web",
                "Use the manual SPK fields and expected SHA-256",
                "Verified SPK path",
                "The path may later point to changed content",
                "Kernel path",
                "Kernel load origin",
                "Managed catalog",
                "Coordinate convention",
                "Velocity time scale",
                "No contributing kernels",
                "Kernel source metadata unavailable",
                "Unverified",
                "SPK mission object export unavailable until coordinate-scale-aware states are implemented",
                "Body hidden: analytic coordinates cannot be combined with the kernel parent coordinate scale",
                "Bodies hidden: analytic coordinates cannot be combined with kernel parent coordinate scales",
                "Additional hidden bodies",
            ];
            for language in ["en", "zh", "ko", "ja", "de", "es", "fr", "ru"] {
                let text = std::fs::read_to_string(root.join(format!("{language}.tsv"))).unwrap();
                for key in keys {
                    let values: Vec<_> = text
                        .lines()
                        .filter_map(|line| {
                            let mut cols = line.split('\t');
                            let _context = cols.next()?;
                            let source = cols.next()?;
                            let translated = cols.next()?;
                            (source == key).then_some(translated)
                        })
                        .collect();
                    assert_eq!(values.len(), 1, "{language}: missing or duplicate {key}");
                    assert!(!values[0].trim().is_empty(), "{language}: empty {key}");
                }
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn dynamical_convention_messages_exist_in_all_external_language_catalogs() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::dynamical_convention_messages_exist_in_all_external_language_catalogs", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/i18n");
            let keys = [
                "Dynamical convention",
                "Choose a dynamical convention",
                "TT time and TT-scaled geocentric coordinates/GM (Earth only)",
                "TDB time and TDB-scaled barycentric coordinates/GM",
                "User-declared convention; source authority is not verified",
                "Full GCRS/BCRS relativistic conversion is not implemented",
                "TDB element states and trajectories are currently unavailable",
                "TT dynamical convention requires an Earth host",
            ];
            for language in ["en", "zh", "ko", "ja", "de", "es", "fr", "ru"] {
                let text = std::fs::read_to_string(root.join(format!("{language}.tsv"))).unwrap();
                for key in keys {
                    let values: Vec<_> = text
                        .lines()
                        .filter_map(|line| {
                            let mut columns = line.split('\t');
                            let _context = columns.next()?;
                            let source = columns.next()?;
                            let translated = columns.next()?;
                            (source == key).then_some(translated)
                        })
                        .collect();
                    assert_eq!(values.len(), 1, "{language}: missing or duplicate {key}");
                    assert!(!values[0].trim().is_empty(), "{language}: empty {key}");
                }
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn kernel_panel_tracks_managed_kernel_installation() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::kernel_panel_tracks_managed_kernel_installation", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let context = egui::Context::default();
            let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            assert_eq!(app.kernel_list_text, app.language.t("No kernels loaded"));
            let mut bytes = vec![0_u8; 9 * 1024];
            bytes[..8].copy_from_slice(b"DAF/SPK ");
            for (offset, value) in [(8, 2_i32), (12, 6), (76, 2), (1064, 42), (1068, 0), (1072, 1), (1076, 9), (1080, 1025), (1084, 1041)] {
                bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            for (offset, value) in [(1040, 1.0_f64), (1048, -60.0), (1056, 60.0)] {
                bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            }
            for (index, value) in
                [0.0_f64, 1.0, 2.0, -60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0, 60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0].into_iter().enumerate()
            {
                let offset = 8192 + index * 8;
                bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            }
            let path = std::env::temp_dir().join(format!("stkcraft-managed-panel-{}.bsp", std::process::id()));
            std::fs::write(&path, bytes).unwrap();
            let prepared = Engine::prepare_verified_spk(&path, "a3f1fc4785ac43668274e4f1e7a3bc002c7003c57d427bcc9dec44f7e895af22").unwrap();
            shared.lock().unwrap().install_verified_spk(prepared).unwrap();
            let mut output = context.run_ui(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            assert!(app.kernel_list_text.contains("stkcraft-managed-panel-"), "{}", app.kernel_list_text);
            assert!(app.kernel_status.contains('1'), "{}", app.kernel_status);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn language_table_switches_between_english_and_chinese() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::language_table_switches_between_english_and_chinese", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(Language::En.t("Play"), "Play");
            assert_eq!(Language::ZhHans.t("Play"), "播放");
            assert_eq!(Language::En.t("About"), "About");
            assert_eq!(Language::ZhHans.t("About"), "关于");
            assert_eq!(Language::ZhHans.t("Clock"), "时钟");
            assert_eq!(Language::ZhHans.t("Drag to orbit · right-drag to pan · scroll to zoom"), "拖拽旋转 · 右键平移 · 滚轮缩放");
            assert_eq!(Language::ZhHans.t("Satellites"), "卫星");
            assert_eq!(Language::En.t("unknown_key"), "unknown_key");
            assert_ne!(Language::En.as_str(), Language::ZhHans.as_str());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn command_palette_filters_and_executes() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::command_palette_filters_and_executes", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.palette_query = "sample".to_string();
            let commands = app.filtered_commands();
            assert!(commands.iter().any(|(id, label, _)| id == "scenario.sample" && label == "Load Sample"));
            app.run_command("scenario.sample");
            assert!(app.status.contains("Load Sample"), "{}", app.status);
            assert!(shared.lock().unwrap().scenario.is_some());
            app.palette_query = "definitely-no-such-command".to_string();
            assert!(app.filtered_commands().is_empty());
            app.run_command("not.a.command");
            assert!(app.status.contains("failed"), "{}", app.status);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn report_kinds_follow_the_interface_language() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::report_kinds_follow_the_interface_language", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(report_kind_label(Language::ZhHans, "orbit"), "轨道报告");
            assert_eq!(report_kind_label(Language::ZhHans, "access"), "可见性报告");
            assert_eq!(report_kind_label(Language::ZhHans, "object"), "对象报告");
            assert_eq!(report_kind_label(Language::En, "orbit"), "Orbit report");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn shortcut_lines_follow_the_interface_language() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::shortcut_lines_follow_the_interface_language", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let zh = shortcut_lines(Language::ZhHans).join("\n");
            assert!(zh.contains("新建场景"), "{zh}");
            assert!(zh.contains("快捷键"), "{zh}");
            let en = shortcut_lines(Language::En).join("\n");
            assert!(en.contains("Ctrl+N") && en.contains("New scenario"), "{en}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn body_spec_labels_follow_the_interface_language() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::body_spec_labels_follow_the_interface_language", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let earth = stkcraft_render::BodyCatalog::get("earth").unwrap();
            let sun = stkcraft_render::BodyCatalog::get("sun").unwrap();
            assert_eq!(body_spec_text(Language::ZhHans, earth), "地球");
            assert_eq!(body_spec_text(Language::ZhHans, sun), "太阳");
            assert_eq!(body_spec_text(Language::En, earth), "Earth");
            assert_eq!(body_option_text(Language::ZhHans, CentralBody::Earth), "地球");
            assert_eq!(Language::ZhHans.t("Auto (system language)"), "自动（系统语言）");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn dirty_windows_require_close_confirmation_unless_allowed() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::dirty_windows_require_close_confirmation_unless_allowed", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(!closing_needs_confirmation(false, false));
            assert!(closing_needs_confirmation(true, false));
            assert!(!closing_needs_confirmation(true, true));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn report_defaults_stay_in_the_current_directory() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::report_defaults_stay_in_the_current_directory", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let app = StkApp::new(Arc::new(Mutex::new(engine_with_objects())));
            assert_eq!(app.report_save_path, "report.txt");
            assert!(!app.report_save_path.starts_with("dist/"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn about_lines_include_version_build_and_command_count() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::about_lines_include_version_build_and_command_count", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let app = StkApp::new(Arc::new(Mutex::new(engine)));
            let lines = app.about_lines();
            assert!(lines.first().is_some_and(|line| line.starts_with("STKCraft ")));
            assert!(lines.iter().any(|line| line.starts_with("Commit:")));
            assert!(lines.iter().any(|line| line.starts_with("Build date:")));
            assert!(lines.iter().any(|line| line.starts_with("Commands:")));
            for line in lines.iter().filter(|line| line.starts_with("Fonts:")) {
                assert!(!line.contains(std::path::MAIN_SEPARATOR), "About exposes a full font path: {line}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn ai_panel_requires_consent_and_can_use_mock_provider() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::ai_panel_requires_consent_and_can_use_mock_provider", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.refresh_ai_status();
            assert!(app.ai_status.contains("enabled=false"), "{}", app.ai_status);
            app.ai_question = "What is in the standards library?".to_string();
            app.ai_consent = false;
            app.ask_ai();
            assert!(app.ai_status.contains("consent"), "{}", app.ai_status);
            app.ai_consent = true;
            app.ask_ai();
            assert!(app.ai_status.contains("failed"), "{}", app.ai_status);
            app.enable_ai();
            app.ask_ai();
            assert!(app.ai_status.contains("AI:") && app.ai_status.contains("citations"), "{}", app.ai_status);
            assert!(!app.ai_answer.is_empty());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn standards_panel_mounts_searches_and_gets_documents() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::standards_panel_mounts_searches_and_gets_documents", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let stamp = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("stkcraft-ui-standards-{}-{stamp}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("notes.txt"), "orbit determination and access analysis notes").unwrap();
            std::fs::write(
                dir.join("readme.md"),
                "# Orbit
Orbit determination reference text",
            )
            .unwrap();

            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.search_standards();
            assert!(app.standards_status.contains("failed"), "{}", app.standards_status);
            app.standards_path = dir.to_string_lossy().to_string();
            app.mount_standards();
            assert!(app.standards_status.contains("Standards"), "{}", app.standards_status);
            app.standards_query = "orbit".to_string();
            app.search_standards();
            assert!(!app.standards_hits.is_empty(), "{}", app.standards_status);
            app.get_standard();
            assert!(app.standards_result.contains("Citation:"), "{}", app.standards_result);
            assert!(app.standards_result.contains("Excerpt:"), "{}", app.standards_result);
            app.standards_path = dir.join("missing").to_string_lossy().to_string();
            app.mount_standards();
            assert!(app.standards_status.contains("failed"), "{}", app.standards_status);
            let _ = std::fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn knowledge_panel_status_search_and_skill_detail() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::knowledge_panel_status_search_and_skill_detail", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.refresh_knowledge();
            assert!(app.knowledge_status.contains("Knowledge:"), "{}", app.knowledge_status);
            assert!(app.knowledge_status.contains("Commands"), "{}", app.knowledge_status);
            app.knowledge_query = "satellite".to_string();
            app.search_knowledge();
            assert!(app.knowledge_status.contains("hit"), "{}", app.knowledge_status);
            assert!(!app.knowledge_hits.is_empty(), "{}", app.knowledge_status);
            assert!(!app.knowledge_detail.is_empty(), "expected auto-loaded skill detail");
            assert!(app.knowledge_detail.contains("Commands:"), "{}", app.knowledge_detail);
            assert!(app.knowledge_detail.contains("Properties:"), "{}", app.knowledge_detail);
            assert!(app.knowledge_detail.contains("Constraints:"), "{}", app.knowledge_detail);
            assert!(app.knowledge_detail.contains("Formulas:"), "{}", app.knowledge_detail);
            app.load_knowledge_skill("NOPE");
            assert!(app.knowledge_status.contains("failed"), "{}", app.knowledge_status);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn welcome_state_loads_sample_and_requests_new() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::welcome_state_loads_sample_and_requests_new", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(Engine::new()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            assert!(shared.lock().unwrap().scenario.is_none());
            app.pending_file = Some(PendingFile::Sample);
            let mut output = ctx.run_ui(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            assert!(shared.lock().unwrap().scenario.is_some());
            assert_eq!(app.selected.as_deref(), Some("ISS (ZARYA)"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn create_mars_satellite_facility_and_group_tree_by_body() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::create_mars_satellite_facility_and_group_tree_by_body", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.create_dialog = Some(CreateDialog {
                kind: CreateKind::Satellite,
                name: "MARS-ORBITER".to_string(),
                body: BodyId::Mars,
                use_tle: false,
                elements: ElementDraft {
                    dynamical_convention: Some(DynamicalConvention::BarycentricTdbScaled),
                    epoch_tai: "0".into(),
                    sma_km: "5000".into(),
                    ecc: "0.01".into(),
                    inc_deg: "25".into(),
                    raan_deg: "40".into(),
                    argp_deg: "10".into(),
                    ta_deg: "5".into(),
                },
                ..CreateDialog::new(CreateKind::Satellite)
            });
            app.apply_create_dialog();
            {
                let engine = shared.lock().unwrap();
                let satellite = engine.scenario.as_ref().unwrap().satellites.iter().find(|satellite| satellite.name == "MARS-ORBITER").unwrap();
                assert_eq!(satellite.body, BodyId::Mars);
                assert!(satellite.orbit_source.elements().is_some());
            }
            app.create_dialog = Some(CreateDialog {
                kind: CreateKind::Facility,
                name: "MARS-BASE".to_string(),
                body: BodyId::Mars,
                lat: 4.5,
                lon: 137.0,
                height: 0.0,
                ..CreateDialog::new(CreateKind::Facility)
            });
            app.apply_create_dialog();
            let engine = shared.lock().unwrap();
            let scenario = engine.scenario.as_ref().unwrap();
            let facility = scenario.facilities.iter().find(|facility| facility.name == "MARS-BASE").unwrap();
            assert_eq!(facility.body, BodyId::Mars);
            let rows = object_tree(scenario);
            let mars_satellite = rows.iter().find(|row| row.name == "MARS-ORBITER").unwrap();
            assert_eq!(mars_satellite.body, BodyId::Mars);
            assert_eq!(mars_satellite.depth, 0);
            let mars_facility = rows.iter().find(|row| row.name == "MARS-BASE").unwrap();
            assert_eq!(mars_facility.body, BodyId::Mars);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn satellite_edit_requires_tle_or_spk_target() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::satellite_edit_requires_tle_or_spk_target", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut draft = SatelliteEditDraft {
                name: "SAT".into(),
                tle1: String::new(),
                tle2: String::new(),
                propagator: Propagator::Sgp4,
                body: BodyId::Earth,
                elements: ElementDraft::default(),
                spk_target: String::new(),
                use_spk: false,
                use_tle: true,
                error: String::new(),
            };
            assert!(!satellite_edit_ready(&draft));
            draft.tle1 = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999".into();
            draft.tle2 = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345".into();
            assert!(satellite_edit_ready(&draft));
            draft.use_tle = false;
            draft.use_spk = true;
            assert!(!satellite_edit_ready(&draft));
            draft.spk_target = "599".into();
            assert!(satellite_edit_ready(&draft));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn satellite_edit_switches_body_and_requires_tle_for_earth() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::satellite_edit_switches_body_and_requires_tle_for_earth", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.create_dialog = Some(CreateDialog {
                kind: CreateKind::Satellite,
                name: "MARS-ORBITER".to_string(),
                body: BodyId::Mars,
                use_tle: false,
                elements: ElementDraft {
                    dynamical_convention: Some(DynamicalConvention::BarycentricTdbScaled),
                    epoch_tai: "0".into(),
                    sma_km: "5000".into(),
                    ecc: "0.01".into(),
                    inc_deg: "25".into(),
                    raan_deg: "40".into(),
                    argp_deg: "10".into(),
                    ta_deg: "5".into(),
                },
                ..CreateDialog::new(CreateKind::Satellite)
            });
            app.apply_create_dialog();
            app.selected = Some("MARS-ORBITER".to_string());
            app.open_satellite_edit();
            assert_eq!(app.satellite_edit.as_ref().unwrap().body, BodyId::Mars);
            app.satellite_edit.as_mut().unwrap().elements.inc_deg = "30".into();
            app.save_satellite_edit();
            {
                let engine = shared.lock().unwrap();
                let satellite = engine.scenario.as_ref().unwrap().satellites.iter().find(|satellite| satellite.name == "MARS-ORBITER").unwrap();
                assert_eq!(satellite.body, BodyId::Mars);
                assert!((satellite.orbit_source.elements().unwrap().inclination_deg - 30.0).abs() < 1e-9);
            }
            app.open_satellite_edit();
            let draft = app.satellite_edit.as_mut().unwrap();
            draft.body = BodyId::Earth;
            draft.use_tle = true;
            draft.tle1 = "not a tle".to_string();
            draft.tle2 = "not a tle".to_string();
            app.save_satellite_edit();
            assert!(app.satellite_edit.as_ref().is_some_and(|draft| !draft.error.is_empty()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn element_draft_requires_each_field_and_preserves_explicit_zeros() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::element_draft_requires_each_field_and_preserves_explicit_zeros", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let complete = ElementDraft {
                dynamical_convention: Some(DynamicalConvention::BarycentricTdbScaled),
                epoch_tai: "0".into(),
                sma_km: "5000".into(),
                ecc: "0".into(),
                inc_deg: "0".into(),
                raan_deg: "0".into(),
                argp_deg: "0".into(),
                ta_deg: "0".into(),
            };
            assert!(complete.parse(Language::En).is_ok());
            for missing in 0..7 {
                let mut draft = complete.clone();
                match missing {
                    0 => draft.epoch_tai.clear(),
                    1 => draft.sma_km.clear(),
                    2 => draft.ecc.clear(),
                    3 => draft.inc_deg.clear(),
                    4 => draft.raan_deg.clear(),
                    5 => draft.argp_deg.clear(),
                    _ => draft.ta_deg.clear(),
                }
                assert!(draft.parse(Language::En).is_err(), "field {missing} must be entered");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn explicit_dynamical_convention_is_required_for_elements_and_gm_binding() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::explicit_dynamical_convention_is_required_for_elements_and_gm_binding", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut draft = ElementDraft {
                epoch_tai: "0".into(),
                sma_km: "7000".into(),
                ecc: "0".into(),
                inc_deg: "0".into(),
                raan_deg: "0".into(),
                argp_deg: "0".into(),
                ta_deg: "0".into(),
                ..ElementDraft::default()
            };
            assert!(draft.parse(Language::En).unwrap_err().contains("dynamical convention"));
            draft.dynamical_convention = Some(DynamicalConvention::GeocentricTtScaled);
            assert!(draft.parse_for_body(Language::En, BodyId::Mars).is_err());
            let elements = draft.parse_for_body(Language::En, BodyId::Earth).unwrap();
            assert_eq!(ElementDraft::from_elements(Some(elements)).dynamical_convention, draft.dynamical_convention);
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.language = Language::En;
            let before = shared.lock().unwrap().scenario.as_ref().unwrap().gm_bindings.clone();
            app.bind_kernel_gm();
            assert!(app.kernel_status.contains("dynamical convention"));
            assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().gm_bindings, before);
            app.kernel_gm_body = 499;
            app.kernel_gm_convention = Some(DynamicalConvention::GeocentricTtScaled);
            app.bind_kernel_gm();
            assert!(app.kernel_status.contains("Earth host"));
            assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().gm_bindings, before);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn gm_binding_sends_the_users_explicit_convention() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::gm_binding_sends_the_users_explicit_convention", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let path = std::env::temp_dir().join(format!("stkcraft-ui-explicit-gm-{}.tpc", std::process::id()));
            let bytes = b"KPL/PCK\n\\begindata\nBODY499_GM = 4000\n";
            std::fs::write(&path, bytes).unwrap();
            app.kernel_path = path.to_string_lossy().into_owned();
            app.kernel_gm_body = 499;
            app.kernel_gm_sha256 = "4094f625fbb0b86fc43cd8f8436666dcbc435d11ede14c7923552c7ee1cd17ac".into();
            app.kernel_gm_convention = Some(DynamicalConvention::BarycentricTdbScaled);
            app.bind_kernel_gm();
            let engine = shared.lock().unwrap();
            let binding = engine.scenario.as_ref().unwrap().gm_bindings.iter().find(|binding| binding.naif_id == 499).unwrap();
            assert_eq!(binding.dynamical_convention, DynamicalConvention::BarycentricTdbScaled);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn create_elements_requires_all_six_inputs() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::create_elements_requires_all_six_inputs", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let before = shared.lock().unwrap().scenario.as_ref().unwrap().to_json_bytes().unwrap();
            app.create_dialog = Some(CreateDialog {
                kind: CreateKind::Satellite,
                name: "MISSING-ELEMENTS".into(),
                body: BodyId::Mars,
                use_tle: false,
                elements: ElementDraft { epoch_tai: "0".into(), sma_km: "5000".into(), ..ElementDraft::default() },
                ..CreateDialog::new(CreateKind::Satellite)
            });
            app.apply_create_dialog();
            assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().to_json_bytes().unwrap(), before);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn changing_tle_to_elements_requires_all_six_inputs() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::changing_tle_to_elements_requires_all_six_inputs", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let name = shared.lock().unwrap().scenario.as_ref().unwrap().satellites[0].name.clone();
            let before = shared.lock().unwrap().scenario.as_ref().unwrap().to_json_bytes().unwrap();
            app.selected = Some(name);
            app.open_satellite_edit();
            let draft = app.satellite_edit.as_mut().unwrap();
            draft.use_tle = false;
            draft.use_spk = false;
            draft.elements.epoch_tai = "0".into();
            draft.elements.sma_km = "5000".into();
            app.save_satellite_edit();
            assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().to_json_bytes().unwrap(), before);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn earth_spk_creation_and_edit_keep_the_explicit_source() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::earth_spk_creation_and_edit_keep_the_explicit_source", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.create_dialog = Some(CreateDialog {
                kind: CreateKind::Satellite,
                name: "SPK-EARTH".to_string(),
                body: BodyId::Earth,
                use_tle: false,
                use_spk: true,
                spk_target: "-12345".to_string(),
                ..CreateDialog::new(CreateKind::Satellite)
            });
            app.apply_create_dialog();
            app.selected = Some("SPK-EARTH".to_string());
            app.open_satellite_edit();
            let draft = app.satellite_edit.as_mut().unwrap();
            assert!(draft.use_spk && !draft.use_tle);
            draft.spk_target = "-12346".to_string();
            app.save_satellite_edit();
            assert!(app.satellite_edit.is_none());
            let engine = shared.lock().unwrap();
            let satellite = engine.scenario.as_ref().unwrap().satellite("SPK-EARTH").unwrap();
            assert_eq!(satellite.orbit_source.spk_target(), Some(-12346));
            assert!(satellite.orbit_summary().is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn camera_body_switch_preserves_explicit_display_frame() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::camera_body_switch_preserves_explicit_display_frame", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(DisplayFrame::ALL.contains(&DisplayFrame::BodyFixed));
            assert_eq!(parse_display_frame("bodyfixed"), Some(DisplayFrame::BodyFixed));
            assert_eq!(parse_display_frame("body-fixed"), Some(DisplayFrame::BodyFixed));
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.display_frame = DisplayFrame::Itrf;
            app.select_body(CentralBody::Mars);
            assert_eq!(app.display_frame, DisplayFrame::Itrf);
            assert_eq!(app.central_body, CentralBody::Mars);
            app.select_body(CentralBody::Moon);
            assert_eq!(app.display_frame, DisplayFrame::Itrf);
            app.display_frame = DisplayFrame::BodyFixed;
            app.apply_engine_display();
            assert_eq!(app.display_frame, DisplayFrame::BodyFixed);
            assert!(app.status.contains("frame"), "{}", app.status);
            assert_eq!(frame_label(Language::ZhHans, DisplayFrame::BodyFixed), "天体固连");
            assert_eq!(frame_label(Language::De, DisplayFrame::BodyFixed), "Körperfest");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn create_dialog_and_file_menu_use_human_localized_labels() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::create_dialog_and_file_menu_use_human_localized_labels", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let min_width = CREATE_DIALOG_MIN_WIDTH;
            assert!(min_width >= 640.0);
            assert_eq!(Language::En.t("New"), "New");
            assert_eq!(Language::En.t("Open…"), "Open…");
            assert_eq!(Language::En.t("Save"), "Save");
            assert_eq!(Language::En.t("Save As"), "Save As");
            assert_eq!(Language::En.t("Load sample"), "Load sample");
            assert_eq!(Language::ZhHans.t("Save As"), "另存为");
            assert_eq!(Language::De.t("Save As"), "Speichern unter");
            assert_eq!(Language::Es.t("Save As"), "Guardar como");
            assert_eq!(Language::Fr.t("Save As"), "Enregistrer sous");
            assert_eq!(Language::Ja.t("Save As"), "名前を付けて保存");
            assert_eq!(Language::Ko.t("Save As"), "다른 이름으로 저장");
            assert_eq!(Language::Ru.t("Save As"), "Сохранить как");
            let dialog = CreateDialog::new(CreateKind::Satellite);
            assert!(dialog.tle1.is_empty(), "a new satellite must not acquire invented orbital data");
            assert!(dialog.tle2.is_empty(), "a new satellite must not acquire invented orbital data");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn create_dialog_requires_name_tle_or_sensor_parent() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::create_dialog_requires_name_tle_or_sensor_parent", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut satellite = CreateDialog::new(CreateKind::Satellite);
            assert!(!create_dialog_ready(&satellite), "empty satellite dialog is not ready");
            satellite.name = "SAT".into();
            assert!(!create_dialog_ready(&satellite), "name alone is not enough for a TLE satellite");
            satellite.tle1 = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999".into();
            satellite.tle2 = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345".into();
            assert!(create_dialog_ready(&satellite));
            let mut facility = CreateDialog::new(CreateKind::Facility);
            assert!(!create_dialog_ready(&facility));
            facility.name = "BASE".into();
            assert!(create_dialog_ready(&facility));
            let mut sensor = CreateDialog::new(CreateKind::Sensor);
            sensor.name = "SENSOR".into();
            assert!(!create_dialog_ready(&sensor), "sensor requires a parent");
            sensor.parent = "BASE".into();
            assert!(create_dialog_ready(&sensor));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn new_earth_satellite_requires_an_explicit_tle() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::new_earth_satellite_requires_an_explicit_tle", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.create_dialog = Some(CreateDialog { name: "NO-DATA".into(), ..CreateDialog::new(CreateKind::Satellite) });
            app.apply_create_dialog();
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NO-DATA").is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn object_create_rename_delete_actions_update_engine() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::object_create_rename_delete_actions_update_engine", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.create_dialog = Some(CreateDialog {
                kind: CreateKind::Facility,
                name: "NEWFAC".to_string(),
                lat: 1.0,
                lon: 2.0,
                height: 0.1,
                tle1: String::new(),
                tle2: String::new(),
                parent: String::new(),
                half: 30.0,
                az: 0.0,
                el: 0.0,
                ..CreateDialog::new(CreateKind::Facility)
            });
            app.apply_create_dialog();
            assert!(app.dirty, "{}", app.status);
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC").is_some());
            app.apply_object_action(ObjectAction::Rename("NEWFAC".to_string()));
            app.rename_new_name = "NEWFAC2".to_string();
            app.apply_rename();
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC2").is_some());
            app.apply_object_action(ObjectAction::Delete("NEWFAC2".to_string()));
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC2").is_some());
            assert_eq!(app.confirm_delete.as_deref(), Some("NEWFAC2"));
            app.confirm_delete_object();
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC2").is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn delete_confirm_modal_is_centered_sized_and_keeps_object() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::delete_confirm_modal_is_centered_sized_and_keeps_object", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.confirm_delete = Some("ISS (ZARYA)".to_string());
            let ctx = egui::Context::default();
            let screen = egui::vec2(900.0, 650.0);
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), ..Default::default() };
            for _ in 0..3 {
                let mut output = ctx.run_ui(input.clone(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
                });
                output.textures_delta.clear();
            }
            let rect = app.delete_modal_rect.expect("modal rect");
            assert!((rect.center().x - screen.x * 0.5).abs() < 2.0, "{rect:?}");
            assert!((rect.center().y - screen.y * 0.5).abs() < 2.0, "{rect:?}");
            assert!(rect.width() >= DELETE_CONFIRM_WIDTH - 2.0, "{rect:?}");
            assert!(rect.min.x >= 0.0 && rect.max.x <= screen.x, "{rect:?}");
            assert!(rect.min.y >= 0.0 && rect.max.y <= screen.y, "{rect:?}");
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("ISS (ZARYA)").is_some());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn all_menus_use_human_localized_labels_and_render() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::all_menus_use_human_localized_labels_and_render", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(ForceMenu::ALL.len(), 6);
            let keys = [
                "New",
                "Open…",
                "Save",
                "Save As",
                "Load sample",
                "Import STK .sc",
                "Export PNG",
                "Exit",
                "Undo",
                "Redo",
                "Rename",
                "Delete",
                "Command palette",
                "Solar System",
                "Inner Solar System",
                "3D Globe",
                "2D Map",
                "Inertial",
                "Earth-fixed",
                "Top-down",
                "Reset camera",
                "Frame selected",
                "Zoom +",
                "Zoom -",
                "Theme",
                "System",
                "Light",
                "Dark",
                "New satellite",
                "New facility",
                "New target",
                "New sensor",
                "Scenario properties",
                "Edit scenario",
                "Access",
                "Report",
                "Tools",
                "SPICE Kernels",
                "AI Assistant",
                "Standards Library",
                "Knowledge",
                "Units",
                "Time",
                "Keyboard shortcuts",
                "About",
            ];
            for key in keys {
                for language in Language::ALL {
                    let label = language.t(key);
                    assert!(!label.trim().is_empty(), "empty {key} for {}", language.code());
                    assert!(!label.contains('_'), "internal id in {key}: {label}");
                }
            }
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let ctx = egui::Context::default();
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
            for menu in ForceMenu::ALL {
                app.force_menu = Some(menu);
                let mut output = ctx.run_ui(input.clone(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
                });
                output.textures_delta.clear();
                assert_eq!(app.force_menu, Some(menu));
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn right_panel_scroll_area_renders_access_before_and_after_scroll() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::right_panel_scroll_area_renders_access_before_and_after_scroll", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let ctx = egui::Context::default();
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
            app.active_tab = RightTab::Access;
            app.tools_window_open = true;
            let (from, to) = {
                let engine = shared.lock().unwrap();
                let scenario = engine.scenario.as_ref().unwrap();
                (scenario.facilities[0].name.clone(), scenario.satellites[0].name.clone())
            };
            app.access_from = Some(from);
            app.access_to = Some(to);
            app.pending_access_compute = true;
            for _ in 0..2 {
                let mut output = ctx.run_ui(input.clone(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
                });
                output.textures_delta.clear();
            }
            assert!(!app.access_windows.is_empty());
            app.right_scroll_offset = Some(700.0);
            for _ in 0..2 {
                let mut output = ctx.run_ui(input.clone(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
                });
                output.textures_delta.clear();
            }
            assert!(!app.access_windows.is_empty());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn workspace_windows_start_open_and_are_independently_toggleable() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::workspace_windows_start_open_and_are_independently_toggleable", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(shared);
            assert!(app.tree_window_open);
            assert!(app.tools_window_open);
            assert!(!app.time_window_open);
            assert!(!app.status_window_open);
            app.status_window_open = true;
            assert!(app.status_window_open);
            app.status_window_open = false;
            app.run_command("ui.window.tree");
            assert!(!app.tree_window_open);
            app.run_command("ui.window.tree");
            app.run_command("ui.window.time");
            assert!(app.tree_window_open && app.tools_window_open && app.time_window_open);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn audit_states_render_and_expose_key_controls() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::audit_states_render_and_expose_key_controls", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let ctx = egui::Context::default();
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
            app.select_first_satellite();
            app.open_satellite_edit();
            let draft = app.satellite_edit.as_ref().expect("edit satellite dialog");
            assert_eq!(draft.body, BodyId::Earth);
            assert!(draft.tle1.chars().count() > 60);
            let mut output = ctx.run_ui(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();

            app.satellite_edit = None;
            app.active_tab = RightTab::Access;
            app.tools_window_open = true;
            let (from, to) = {
                let engine = shared.lock().unwrap();
                let scenario = engine.scenario.as_ref().unwrap();
                (scenario.facilities[0].name.clone(), scenario.satellites[0].name.clone())
            };
            app.access_from = Some(from);
            app.access_to = Some(to);
            app.pending_access_compute = true;
            for _ in 0..2 {
                let mut output = ctx.run_ui(input.clone(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
                });
                output.textures_delta.clear();
            }
            assert!(!app.access_windows.is_empty(), "{}", app.access_status);
            assert!(app.access_status.contains(":"), "{}", app.access_status);

            app.active_tab = RightTab::Report;
            app.report_kind = "orbit".to_string();
            app.report_target = "ISS (ZARYA)".to_string();
            app.report_format = "txt".to_string();
            app.generate_report();
            assert!(!app.report_content.is_empty(), "{}", app.report_status);
            let mut output = ctx.run_ui(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn empty_scenario_guidance_buttons_open_create_dialogs() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::empty_scenario_guidance_buttons_open_create_dialogs", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let shared = Arc::new(Mutex::new(Engine::new()));
            {
                let mut engine = shared.lock().unwrap();
                engine.execute("scenario.new", &serde_json::json!({"name": "Empty Scenario"})).unwrap();
                let names = engine.scenario.as_ref().unwrap().object_names();
                for name in names {
                    engine.execute("object.delete", &serde_json::json!({"name": name})).unwrap();
                }
                assert!(scenario_has_no_objects(engine.scenario.as_ref().unwrap()));
            }
            let mut app = StkApp::new(Arc::clone(&shared));
            app.view = View::Globe;
            for (kind, expected) in [
                (CreateKind::Satellite, CreateKind::Satellite),
                (CreateKind::Facility, CreateKind::Facility),
                (CreateKind::Target, CreateKind::Target),
                (CreateKind::Sensor, CreateKind::Sensor),
            ] {
                app.begin_create(kind);
                assert_eq!(app.create_dialog.as_ref().map(|dialog| dialog.kind), Some(expected));
                app.create_dialog = None;
            }
            let ctx = egui::Context::default();
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 650.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            app.create_dialog = Some(CreateDialog {
                kind: CreateKind::Facility,
                name: "FIRST-FAC".to_string(),
                lat: 10.0,
                lon: 20.0,
                height: 0.0,
                ..CreateDialog::new(CreateKind::Facility)
            });
            app.apply_create_dialog();
            assert!(!scenario_has_no_objects(shared.lock().unwrap().scenario.as_ref().unwrap()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn tools_subtabs_switch_and_preserve_panel_state() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::tools_subtabs_switch_and_preserve_panel_state", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(ToolsTab::ALL.len(), 5);
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.stk_import_path = "C:/imports/demo".to_string();
            app.kernel_path = "C:/kernels/naif".to_string();
            app.ai_question = "What is SPICE?".to_string();
            app.standards_query = "access".to_string();
            app.knowledge_query = "satellite".to_string();
            app.active_tab = RightTab::Tools;
            app.tools_window_open = true;
            let ctx = egui::Context::default();
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
            for tab in ToolsTab::ALL {
                app.tools_tab = tab;
                let mut output = ctx.run_ui(input.clone(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
                });
                output.textures_delta.clear();
                assert_eq!(app.tools_tab, tab);
            }
            assert_eq!(app.stk_import_path, "C:/imports/demo");
            assert_eq!(app.kernel_path, "C:/kernels/naif");
            assert_eq!(app.ai_question, "What is SPICE?");
            assert_eq!(app.standards_query, "access");
            assert_eq!(app.knowledge_query, "satellite");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn delete_warning_counts_linked_sensors() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::delete_warning_counts_linked_sensors", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let scenario = engine.scenario.as_ref().expect("scenario");
            assert_eq!(StkApp::linked_sensor_count(scenario, "STATION"), 1);
            assert_eq!(StkApp::linked_sensor_count(scenario, "ISS (ZARYA)"), 0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn workflow_create_edit_delete_cancel_save_open_and_recent() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::workflow_create_edit_delete_cancel_save_open_and_recent", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let stamp = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("stkcraft-workflow-{}-{stamp}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path1 = dir.join("workflow.stkcraft");
            let path2 = dir.join("save-as.stkcraft");
            let shared = Arc::new(Mutex::new(engine_with_objects()));
            let mut app = StkApp::new(Arc::clone(&shared));
            let tle = shared.lock().unwrap().scenario.as_ref().unwrap().satellites[0].orbit_source.tle().unwrap().clone();
            app.create_dialog = Some(CreateDialog {
                kind: CreateKind::Satellite,
                name: "FLOW-SAT".to_string(),
                tle1: tle.line1,
                tle2: tle.line2,
                ..CreateDialog::new(CreateKind::Satellite)
            });
            app.apply_create_dialog();
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some());
            app.selected = Some("FLOW-SAT".to_string());
            app.open_satellite_edit();
            app.satellite_edit.as_mut().unwrap().propagator = Propagator::J2;
            app.save_satellite_edit();
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().satellite("FLOW-SAT").is_ok());
            app.apply_object_action(ObjectAction::Delete("FLOW-SAT".to_string()));
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some());
            app.cancel_delete_object();
            assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some());
            app.save_to_path(&path1);
            assert!(path1.is_file(), "{}", app.status);
            assert_eq!(app.recent_projects.first().map(String::as_str), Some(path1.to_string_lossy().as_ref()));
            app.save_to_path(&path2);
            assert!(path2.is_file(), "{}", app.status);
            let shared2 = Arc::new(Mutex::new(Engine::new()));
            let mut reopened = StkApp::new(Arc::clone(&shared2));
            reopened.open_path(&path1);
            assert!(shared2.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some(), "{}", reopened.status);
            assert_eq!(
                shared2.lock().unwrap().scenario.as_ref().unwrap().satellite("FLOW-SAT").unwrap().orbit_source.tle_model().unwrap().0,
                Propagator::J2
            );
            assert!(reopened.recent_projects.iter().any(|entry| entry == &path1.to_string_lossy().to_string()));
            reopened.open_path(&path2);
            assert!(shared2.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_some());
            reopened.selected = Some("FLOW-SAT".to_string());
            reopened.apply_object_action(ObjectAction::Delete("FLOW-SAT".to_string()));
            reopened.confirm_delete_object();
            assert!(shared2.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_none());
            reopened.save_to_path(&path2);
            let shared3 = Arc::new(Mutex::new(Engine::new()));
            let mut reopened2 = StkApp::new(Arc::clone(&shared3));
            reopened2.open_path(&path2);
            assert!(shared3.lock().unwrap().scenario.as_ref().unwrap().object("FLOW-SAT").is_none());
            assert!(reopened2.recent_projects.iter().any(|entry| entry == &path2.to_string_lossy().to_string()));
            let _ = std::fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn dirty_file_action_opens_discard_confirmation() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::dirty_file_action_opens_discard_confirmation", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.dirty = true;
            app.pending_file = Some(PendingFile::New);
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            assert!(app.confirm_discard.is_some());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn scene_image_textures_are_limited_to_256px() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::scene_image_textures_are_limited_to_256px", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let large = SceneImage {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
                image_width: 512,
                image_height: 320,
                rgba: vec![200; 512 * 320 * 4],
                background: false,
            };
            let color = scene_image_texture(&large);
            assert!(color.size[0] <= 256 && color.size[1] <= 256, "texture must be limited to 256px");
            let key_a = scene_image_key(&large);
            let mut other = large.clone();
            other.background = true;
            assert_ne!(key_a, scene_image_key(&other));
            assert!(scene_image_texture(&SceneImage { image_width: 0, image_height: 0, rgba: Vec::new(), ..large }).size[0] == 0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn background_image_keys_are_stable_and_distinguish_panoramas() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::background_image_keys_are_stable_and_distinguish_panoramas", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut map = vec![0_u8; 1024 * 512 * 4];
            map[0] = 7;
            let first =
                SceneImage { x: 0.0, y: 0.0, width: 800.0, height: 400.0, image_width: 1024, image_height: 512, rgba: map.clone(), background: true };
            assert_eq!(scene_image_key(&first), scene_image_key(&first.clone()));
            let mut galaxy = first.clone();
            galaxy.rgba[0] = 9;
            assert_ne!(scene_image_key(&first), scene_image_key(&galaxy));
            let mut rotated = first.clone();
            rotated.rgba[4000] = 31;
            assert_ne!(scene_image_key(&first), scene_image_key(&rotated), "camera changes beyond the first row must refresh the sky");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn all_32_central_bodies_select_without_engine_body_set() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::all_32_central_bodies_select_without_engine_body_set", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            for body in CentralBody::ALL {
                app.select_body(body);
                assert_eq!(app.central_body, body);
            }
            app.select_body(CentralBody::Jupiter);
            assert!(app.status.contains("Body: Jupiter"), "{}", app.status);
            let engine = shared.lock().unwrap();
            assert!(matches!(
                engine.scenario.as_ref().unwrap().central_body,
                stkcraft_scenario::CentralBody::Earth | stkcraft_scenario::CentralBody::Moon | stkcraft_scenario::CentralBody::Sun
            ));
            assert_ne!(engine.scenario.as_ref().unwrap().central_body.as_str(), "jupiter");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn scene_objects_match_engine_states_at_multiple_times() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::scene_objects_match_engine_states_at_multiple_times", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut engine = engine_with_objects();
            for minutes in [0.0, 5.0] {
                engine.minutes = minutes;
                let options = universe_scene_options(&mut engine, None).unwrap();
                let scenario = engine.scenario.as_ref().unwrap();
                let world = WorldSnapshot::build_with_resolvers(
                    scenario,
                    minutes,
                    &options,
                    &|name, frame, t| engine.interactive_mission_state(name, frame, t),
                    &|body, t| engine.mission_host_position(body, t),
                )
                .unwrap();
                for object in &world.objects {
                    let state = engine.interactive_mission_state(&object.id, stkcraft_scenario::Frame::Icrf, minutes).unwrap();
                    assert!((object.position - state.position).norm() < 1e-8, "{}", object.id);
                }
                assert!(!world.paths.is_empty());
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn galaxy_view_switches_and_renders_milky_way() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::galaxy_view_switches_and_renders_milky_way", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.view = View::Galaxy;
            let scenario = shared.lock().unwrap().scenario.clone().unwrap();
            let world = WorldSnapshot::build_with_resolvers(
                &scenario,
                0.0,
                &SceneOptions::new(),
                &|name, frame, t| scenario.object_state(name, frame, t),
                &|body, t| scenario.body_origin_icrf(body, t),
            )
            .unwrap();
            app.universe.camera.focus("milky-way", &world).unwrap();
            let frame = universe::prepare(&world, &app.universe.camera, 800, 600, None).unwrap();
            assert!(!frame.batches.is_empty());
            assert!(frame.notes.iter().any(|note| note.contains("schematic")));
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            assert_eq!(app.view, View::Galaxy);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn spice_refresh_falls_back_without_kernels_and_loads_local_spk_when_available() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::spice_refresh_falls_back_without_kernels_and_loads_local_spk_when_available", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.refresh_spice_positions();
            assert!(app.spice_positions.is_empty());
            assert!(app.spice_status.contains("analytic"), "{}", app.spice_status);
            let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
            let spk = manifest.join("../../kernels/naif/de440s.bsp");
            if spk.is_file() {
                let spk = spk.canonicalize().unwrap_or(spk);
                {
                    let mut engine = shared.lock().unwrap();
                    crate::time_fixture::load(&mut engine);
                    engine
                        .execute(
                            "kernel.load",
                            &serde_json::json!({
                                "path": spk.to_string_lossy(),
                                "sha256": "c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2"
                            }),
                        )
                        .unwrap();
                }
                app.refresh_spice_positions();
                assert!(!app.spice_positions.is_empty(), "{}", app.spice_status);
                assert_eq!(app.spice_positions, shared.lock().unwrap().scene_states().unwrap().body_positions);
                assert!(app.spice_status.contains("SPICE"), "{}", app.spice_status);
                assert!(app.spice_positions.contains_key("moon"));
                assert!(app.spice_positions["moon"].norm() > 300_000.0);
                assert!(app.spice_positions.contains_key("earth"));
                app.playing = true;
                let ctx = egui::Context::default();
                let input =
                    egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
                let mut output = ctx.run_ui(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
                });
                output.textures_delta.clear();
                assert_eq!(app.spice_positions, shared.lock().unwrap().scene_states().unwrap().body_positions);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn solar_system_tree_nests_moons_under_their_parents() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::lib::solar_system_tree_nests_moons_under_their_parents", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let rows = solar_system_rows();
            let row = |name: &str| rows.iter().find(|(body, _, _)| body.as_str() == name).cloned();
            assert!(row("Moon").is_some_and(|(_, depth, parent)| depth == 1 && parent.as_deref() == Some("Earth")));
            assert!(row("Io").is_some_and(|(_, depth, parent)| depth == 1 && parent.as_deref() == Some("Jupiter")));
            assert!(row("Titan").is_some_and(|(_, depth, parent)| depth == 1 && parent.as_deref() == Some("Saturn")));
            assert!(row("Earth").is_some_and(|(_, depth, parent)| depth == 0 && parent.is_none()));
            assert!(row("Sun").is_some_and(|(_, depth, parent)| depth == 0 && parent.is_none()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn scenario_edit_updates_engine_and_reports_validation_errors() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::scenario_edit_updates_engine_and_reports_validation_errors", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(Arc::clone(&shared));
            app.open_scenario_edit();
            let draft = app.scenario_edit.as_mut().expect("scenario draft");
            draft.name = "Edited Scenario".to_string();
            draft.epoch = "2026-01-02T00:00:00.000Z".to_string();
            draft.duration_minutes = 120.0;
            draft.unit = LengthUnit::Mi;
            draft.time_format = TimeFormat::UtcG;
            app.save_scenario_edit();
            {
                let engine = shared.lock().unwrap();
                let scenario = engine.scenario.as_ref().unwrap();
                assert_eq!(scenario.name, "Edited Scenario");
                assert!((scenario.stop.tai_seconds_f64() - scenario.start.tai_seconds_f64() - 7200.0).abs() < 1e-6);
                assert_eq!(scenario.display.length_unit, LengthUnit::Mi);
                assert_eq!(scenario.display.time_format, TimeFormat::UtcG);
            }
            assert!(app.dirty);
            assert!(app.scenario_edit.is_none());
            app.open_scenario_edit();
            app.scenario_edit.as_mut().unwrap().epoch = "not a date".to_string();
            let before = shared.lock().unwrap().scenario.as_ref().unwrap().name.clone();
            app.save_scenario_edit();
            assert!(app.scenario_edit.as_ref().is_some_and(|draft| !draft.error.is_empty()));
            assert_eq!(shared.lock().unwrap().scenario.as_ref().unwrap().name, before);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn satellite_edit_updates_tle_and_propagator_with_error_feedback() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::satellite_edit_updates_tle_and_propagator_with_error_feedback", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let (name, line1, line2) = {
                let engine = shared.lock().unwrap();
                let satellite = engine.scenario.as_ref().unwrap().satellites.first().unwrap();
                (
                    satellite.name.clone(),
                    satellite.orbit_source.tle().map(|tle| tle.line1.clone()).unwrap_or_default(),
                    satellite.orbit_source.tle().map(|tle| tle.line2.clone()).unwrap_or_default(),
                )
            };
            let mut app = StkApp::new(Arc::clone(&shared));
            app.selected = Some(name.clone());
            app.open_satellite_edit();
            let draft = app.satellite_edit.as_mut().expect("satellite draft");
            draft.tle1 = "not a tle".to_string();
            draft.tle2 = "not a tle either".to_string();
            app.save_satellite_edit();
            assert!(app.satellite_edit.as_ref().is_some_and(|draft| !draft.error.is_empty()));
            app.satellite_edit.as_mut().unwrap().tle1 = line1;
            app.satellite_edit.as_mut().unwrap().tle2 = line2;
            app.satellite_edit.as_mut().unwrap().propagator = Propagator::J2;
            app.save_satellite_edit();
            {
                let engine = shared.lock().unwrap();
                let satellite = engine.scenario.as_ref().unwrap().satellites.iter().find(|satellite| satellite.name == name).unwrap();
                assert_eq!(satellite.orbit_source.tle_model().unwrap().0, Propagator::J2);
            }
            assert!(app.dirty);
            assert!(app.satellite_edit.is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn recent_projects_round_trip_caps_at_eight_and_ignores_bad_json() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::recent_projects_round_trip_caps_at_eight_and_ignores_bad_json", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = std::env::temp_dir().join(format!("stkcraft-recent-{}-{}", std::process::id(), TEST_COUNTER.fetch_add(1, Ordering::Relaxed)));
            let path = dir.join("recent.json");
            let projects: Vec<String> = (0..10).map(|index| format!("C:/missions/mission-{index}.stkcraft")).collect();
            assert!(save_recent_to(&path, &projects));
            let loaded = load_recent_from(&path);
            assert_eq!(loaded.len(), 8);
            assert_eq!(loaded[0], "C:/missions/mission-0.stkcraft");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode, 0o600);
            }
            std::fs::write(&path, b"not json").unwrap();
            assert!(load_recent_from(&path).is_empty());
            let bom = b"\xEF\xBB\xBF[\"C:/missions/bom.stkcraft\"]";
            std::fs::write(&path, bom).unwrap();
            assert_eq!(load_recent_from(&path), vec!["C:/missions/bom.stkcraft".to_string()]);
            let _ = std::fs::remove_dir_all(dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn shell_draws_both_views_with_grouped_tree() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::lib::shell_draws_both_views_with_grouped_tree", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let engine = engine_with_objects();
            let shared = Arc::new(Mutex::new(engine));
            let mut app = StkApp::new(shared);
            app.selected = Some("STATION".to_string());
            app.display_frame = DisplayFrame::Itrf;
            app.central_body = CentralBody::Sun;
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
            app.view = View::Map;
            let mut output = ctx.run_ui(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
            });
            output.textures_delta.clear();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
