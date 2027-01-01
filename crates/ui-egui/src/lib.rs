//! Thin egui shell: panels read engine state and call engine commands; no business logic here.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::Path;

mod analysis;
mod daily_eop;
use analysis::{AerMode, AnalysisIntent, PanelAnalysis, ReportDraft, ReportOutput};
mod brand;
pub mod i18n;
pub mod icons;
use icons::{Icon, action as tool};
mod menus;
// `StkApp` methods grouped by panel live in `panels/<panel>.rs`.
mod panels;
mod seek;
mod selection;
mod timeline;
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
#[cfg(test)]
#[path = "../../../tests/support/naif.rs"]
mod naif_test_data;
mod theme;

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
#[path = "../../engine/tests/support/time_fixture.rs"]
mod time_fixture;
mod trajectories;

pub use fonts::install as install_fonts;
pub use theme::{ThemePref, Tokens};

/// Load the same external albatross used by the UI for the native window icon.
pub fn application_icon() -> Option<egui::IconData> {
    brand::load().ok().map(|image| brand::icon_data(&image))
}

/// Install the product font stack and visual tokens on a fresh egui context.
pub fn install_appearance(ctx: &egui::Context) {
    theme::install(ctx);
    let _ = fonts::install(ctx);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    SolarSystem,
    Globe,
    Map,
    Orbit2d,
    Galaxy,
}

impl View {
    /// The trajectory view class whose hosts `stkcraft_render::trajectory_hosts` gives: the map and
    /// the galaxy draw no body trajectories.
    pub(crate) fn trajectory_view(self) -> stkcraft_render::TrajectoryView {
        match self {
            View::SolarSystem => stkcraft_render::TrajectoryView::SolarSystem,
            View::Globe => stkcraft_render::TrajectoryView::Globe,
            View::Orbit2d => stkcraft_render::TrajectoryView::Orbit2d,
            View::Map | View::Galaxy => stkcraft_render::TrajectoryView::None,
        }
    }

    /// Stable view name for diagnostics and traces.
    pub(crate) fn trace_name(self) -> &'static str {
        match self {
            View::SolarSystem => "solar-system",
            View::Globe => "globe",
            View::Orbit2d => "orbit-2d",
            View::Map => "map",
            View::Galaxy => "galaxy",
        }
    }
}

/// Playback bounds are signed minutes from the epoch, like analysis commands.
pub fn time_range(scenario: &Scenario) -> (f64, f64) {
    let offsets = scenario.analysis_minutes();
    let range = offsets.as_ref().copied().ok().filter(|(start, stop)| start <= stop).unwrap_or((0.0, 0.0));
    stkcraft_trace::function_result("ui::time_range", || {
        json!({
            "input":{"time_scale":"TAI","offsets_minutes":offsets.ok()},"output":{"range_minutes":range}
        })
    });
    range
}

/// Advance the clock by a wall-clock delta, speed multiplier and playback range.
pub fn advance_minutes(minutes: f64, dt_seconds: f64, speed: f64, range: (f64, f64)) -> f64 {
    let span = range.1 - range.0;
    let next = minutes + dt_seconds * speed / 60.0;
    let valid = span.is_finite() && span > 0.0 && (next - range.0).is_finite();
    let result = if valid {
        let wrapped = range.0 + (next - range.0).rem_euclid(span);
        if wrapped < range.1 { wrapped } else { range.0 }
    } else if range.0.is_finite() {
        range.0
    } else {
        0.0
    };
    stkcraft_trace::function_result("ui::advance_minutes", || {
        json!({
            "input":{"minutes":minutes,"dt_s":dt_seconds,"speed":speed,"range_minutes":range,"time_scale":"TAI"},
            "output":{"minutes":result,"valid":valid}
        })
    });
    result
}

// Unit tests open and save temporary projects in parallel. They must never
// read or replace desktop history, even when a developer set an override.
// Persistence tests pass their private file directly to load/save_recent_*.
#[cfg(test)]
fn recent_settings_path() -> Option<std::path::PathBuf> {
    None
}

#[cfg(not(test))]
fn recent_settings_path() -> Option<std::path::PathBuf> {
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
}

fn load_recent_from(path: &std::path::Path) -> Vec<String> {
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
            if let Some(path) = value.as_str() {
                if !path.trim().is_empty() && !projects.iter().any(|existing| existing == path) {
                    projects.push(path.to_string());
                }
            }
        }
    }
    projects.truncate(8);
    projects
}

/// Saves the recent-project list (at most 8 entries) as JSON, owner-only on unix. DEBUG contract
/// `ui::save_recent_to`: the project count in; whether it was saved, the entries written and the
/// failing stage (`create_dir`, `serialize` or `write`) out. Paths and project names are never
/// recorded.
fn save_recent_to(path: &std::path::Path, projects: &[String]) -> bool {
    let values: Vec<&str> = projects.iter().take(8).map(String::as_str).collect();
    let result = write_recent_file(path, &values);
    stkcraft_trace::function_result("ui::save_recent_to", || {
        stkcraft_trace::json!({"input": {"projects": projects.len()},
            "output": {"saved": result.is_ok(), "entries": if result.is_ok() { values.len() } else { 0 }},
            "error_class": result.err()})
    });
    result.is_ok()
}

/// The file work of `save_recent_to`: creates the folder, writes the JSON and makes it owner-only
/// on unix, returning the failing stage as an error. DEBUG contract `ui::write_recent_file`: the
/// entry count in; whether it was written, or the failing stage (`create_dir`, `serialize` or
/// `write`), out. Paths and project names are never recorded.
fn write_recent_file(path: &std::path::Path, values: &[&str]) -> Result<(), &'static str> {
    let result: Result<(), &'static str> = 'write: {
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                break 'write Err("create_dir");
            }
        }
        let Ok(bytes) = serde_json::to_vec_pretty(values) else {
            break 'write Err("serialize");
        };
        if std::fs::write(path, bytes).is_err() {
            break 'write Err("write");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    };
    stkcraft_trace::function_result(
        "ui::write_recent_file",
        || stkcraft_trace::json!({"input": {"entries": values.len()}, "output": {"written": result.is_ok()}, "error_class": result.err()}),
    );
    result
}

fn load_recent_projects() -> Vec<String> {
    recent_settings_path().map(|path| load_recent_from(&path)).unwrap_or_default()
}

fn save_recent_projects(projects: &[String]) -> bool {
    recent_settings_path().map(|path| save_recent_to(&path, projects)).unwrap_or(false)
}

fn scenario_has_no_objects(scenario: &Scenario) -> bool {
    scenario.total_objects() == 0
}

/// One row of the grouped object tree; sensors are depth 1 under their parent.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    pub object_id: u32,
    pub name: String,
    pub kind: ObjectKind,
    pub depth: usize,
    /// Satellite propagator shown next to the object name.
    pub propagator: Option<Propagator>,
    /// Structural groups can span multiple bodies and have no dynamical owner.
    pub body: Option<BodyId>,
}

/// Flatten the scenario into grouped rows: satellites (with child sensors), facilities
/// (with child sensors), targets, then any orphan sensors.
pub fn object_tree(scenario: &Scenario) -> Vec<TreeRow> {
    let mut rows = Vec::with_capacity(scenario.total_objects());
    let mut children = std::collections::HashMap::<u32, Vec<_>>::new();
    for sensor in &scenario.sensors {
        children.entry(sensor.parent_id()).or_default().push(sensor);
    }
    for body in BodyId::ALL {
        for satellite in scenario.satellites.iter().filter(|satellite| satellite.body == body) {
            let object_id = ObjectRef::Satellite(satellite).id();
            rows.push(TreeRow {
                object_id,
                name: satellite.name.clone(),
                kind: ObjectKind::Satellite,
                depth: 0,
                propagator: satellite.orbit_source.tle_model().map(|(propagator, _)| propagator),
                body: Some(body),
            });
            for sensor in children.remove(&object_id).into_iter().flatten() {
                rows.push(TreeRow {
                    object_id: ObjectRef::Sensor(sensor).id(),
                    name: sensor.name.clone(),
                    kind: ObjectKind::Sensor,
                    depth: 1,
                    propagator: None,
                    body: Some(body),
                });
            }
        }
        for facility in scenario.facilities.iter().filter(|facility| facility.body == body) {
            let object_id = ObjectRef::Facility(facility).id();
            rows.push(TreeRow { object_id, name: facility.name.clone(), kind: ObjectKind::Facility, depth: 0, propagator: None, body: Some(body) });
            for sensor in children.remove(&object_id).into_iter().flatten() {
                rows.push(TreeRow {
                    object_id: ObjectRef::Sensor(sensor).id(),
                    name: sensor.name.clone(),
                    kind: ObjectKind::Sensor,
                    depth: 1,
                    propagator: None,
                    body: Some(body),
                });
            }
        }
        for target in scenario.targets.iter().filter(|target| target.body == body) {
            rows.push(TreeRow {
                object_id: ObjectRef::Target(target).id(),
                name: target.name.clone(),
                kind: ObjectKind::Target,
                depth: 0,
                propagator: None,
                body: Some(body),
            });
        }
    }
    for sensor in &scenario.sensors {
        if children.contains_key(&sensor.parent_id()) {
            rows.push(TreeRow {
                object_id: ObjectRef::Sensor(sensor).id(),
                name: sensor.name.clone(),
                kind: ObjectKind::Sensor,
                depth: 0,
                propagator: None,
                body: Some(BodyId::Earth),
            });
        }
    }
    for object in scenario.objects() {
        if matches!(object, ObjectRef::Constellation(_) | ObjectRef::Chain(_)) {
            rows.push(TreeRow { object_id: object.id(), name: object.name().into(), kind: object.kind(), depth: 0, propagator: None, body: None });
        }
    }
    stkcraft_trace::function_result("ui::object_tree", || {
        json!({"input":{"objects":scenario.total_objects(),"sensors":scenario.sensors.len()},
        "output":{"rows":rows.len(),"missing_parents":children.len()},"error":!children.is_empty()})
    });
    rows
}

/// Render a length in the scenario display unit.
pub fn format_length(scenario: &Scenario, km: f64) -> String {
    let unit = scenario.display.length_unit;
    format!("{:.3} {}", unit.from_km(km), unit.symbol())
}

/// Format the current engine time according to the scenario display format.
pub fn format_clock(scenario: &Scenario, epoch: stkcraft_time::Epoch) -> String {
    let format = match scenario.display.time_format {
        TimeFormat::Iso => stkcraft_time::TimeFormat::Iso8601,
        TimeFormat::UtcG => stkcraft_time::TimeFormat::UtcG,
        TimeFormat::Jd => stkcraft_time::TimeFormat::JulianDate,
        TimeFormat::Mjd => stkcraft_time::TimeFormat::Mjd,
    };
    stkcraft_time::format_epoch(epoch, format).unwrap_or_else(|_| "—".to_string())
}

fn scenario_body_label(body: BodyId) -> &'static str {
    body.name()
}

fn kind_label(language: Language, kind: ObjectKind) -> &'static str {
    let label = match kind {
        ObjectKind::Satellite => language.t("Satellites"),
        ObjectKind::Facility => language.t("Facilities"),
        ObjectKind::Target => language.t("Targets"),
        ObjectKind::Sensor => language.t("Sensors"),
        ObjectKind::Chain => language.t("Chains"),
        ObjectKind::Constellation => language.t("Constellations"),
    };
    stkcraft_trace::function_result("ui::kind_label", || json!({"input":{"language":language.code(),"kind":kind.as_str()},"output":{"label":label}}));
    label
}

fn requested_body_from_args() -> Option<CentralBody> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--body" {
            let value = args.next()?;
            return CentralBody::from_id(&value.to_ascii_lowercase());
        }
    }
    None
}

fn kind_text(language: Language, kind: ObjectKind) -> &'static str {
    let label = match kind {
        ObjectKind::Satellite => language.t("Satellite"),
        ObjectKind::Facility => language.t("Facility"),
        ObjectKind::Target => language.t("Target"),
        ObjectKind::Sensor => language.t("Sensor"),
        ObjectKind::Chain => language.t("Chain"),
        ObjectKind::Constellation => language.t("Constellation"),
    };
    stkcraft_trace::function_result("ui::kind_text", || json!({"input":{"language":language.code(),"kind":kind.as_str()},"output":{"label":label}}));
    label
}

/// Synchronous scene options from `Engine::scene_inputs` (scene states plus orbit data from
/// `Engine::scene_orbit_inputs`). DEBUG contract `ui::universe_scene_options`: GM source class (verified or
/// none), whether a scenario is loaded, kernel generation and scenario epoch (TAI) in; body,
/// kernel-unavailable, orbit period and GM source counts out, or an error class. Object names,
/// paths and error texts are never recorded.
pub fn universe_scene_options(
    engine: &Engine,
    selected: Option<String>,
    mission: Option<&stkcraft_engine::MissionSnapshot<'_>>,
) -> Result<SceneOptions, stkcraft_engine::EngineError> {
    traced_scene_options(engine, selected, mission, &[])
}

fn traced_scene_options(
    engine: &Engine,
    selected: Option<String>,
    mission: Option<&stkcraft_engine::MissionSnapshot<'_>>,
    hosts: &[&str],
) -> Result<SceneOptions, stkcraft_engine::EngineError> {
    let result = universe_scene_options_untraced(engine, selected, mission, hosts);
    stkcraft_trace::function_result("ui::universe_scene_options", || {
        let input = json!({"gm_source": if mission.is_some() { "verified" } else { "none" }, "has_scenario": engine.scenario.is_some(),
            "kernel_generation": engine.kernel_generation(), "epoch_tai": engine.current_epoch().ok().and_then(|epoch| epoch.parts().ok()),
            "time_scale": "TAI"});
        match &result {
            Ok(options) => json!({"input": input, "output": {"body_count": options.body_positions.len(),
                "kernel_unavailable_count": options.kernel_unavailable_bodies.len(), "periods": options.orbit_periods_minutes.len(),
                "gm_bindings": options.orbit_gm_sources.len()}}),
            Err(error) => json!({"input": input, "error_class": scene_error_class(error)}),
        }
    });
    result
}

fn scene_error_class(error: &stkcraft_engine::EngineError) -> &'static str {
    match error {
        stkcraft_engine::EngineError::NoScenario => "no_scenario",
        stkcraft_engine::EngineError::InvalidParams(_) => "invalid_params",
        stkcraft_engine::EngineError::Scenario(_) => "scenario",
        _ => "other",
    }
}

fn universe_scene_options_untraced(
    engine: &Engine,
    selected: Option<String>,
    mission: Option<&stkcraft_engine::MissionSnapshot<'_>>,
    hosts: &[&str],
) -> Result<SceneOptions, stkcraft_engine::EngineError> {
    if engine.scenario.is_none() {
        return Ok(SceneOptions { selected, ..SceneOptions::default() });
    }
    let mut options = SceneOptions::from_inputs(engine.scene_inputs(mission, hosts)?);
    options.selected = selected;
    Ok(options)
}

/// Synchronous scene options with body trajectories sampled about `hosts` (the headless
/// screenshot), from the same `Engine::scene_inputs` and traced as `ui::universe_scene_options`.
pub fn universe_scene_options_with_tracks(
    engine: &Engine,
    selected: Option<String>,
    mission: Option<&stkcraft_engine::MissionSnapshot<'_>>,
    hosts: &[&str],
) -> Result<SceneOptions, stkcraft_engine::EngineError> {
    traced_scene_options(engine, selected, mission, hosts)
}

fn scene_image_key(image: &SceneImage) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    image.image_width.hash(&mut hasher);
    image.image_height.hash(&mut hasher);
    image.background.hash(&mut hasher);
    image.rgba.hash(&mut hasher);
    hasher.finish()
}

fn scene_image_texture(image: &SceneImage) -> egui::ColorImage {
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
}

#[cfg(test)]
fn solar_system_rows() -> Vec<(CentralBody, usize, Option<String>)> {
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
}

fn body_spec_text(language: Language, spec: &stkcraft_render::BodySpec) -> String {
    if spec.ephemeris_status() == "unavailable" { format!("{} ({})", spec.name, language.t("unavailable")) } else { spec.name.to_string() }
}

fn body_option_text(language: Language, body: CentralBody) -> String {
    match BodyCatalog::get(body.body_id()) {
        Some(spec) => body_spec_text(language, spec),
        None => body.as_str().to_string(),
    }
}

/// Engine display central body (`centralBody`) to the UI body, through the typed conversion.
fn parse_central_body(value: &str) -> Option<CentralBody> {
    stkcraft_scenario::CentralBody::parse(value).map(CentralBody::from_scenario)
}

fn parse_display_frame(value: &str) -> Option<DisplayFrame> {
    match value.to_ascii_lowercase().as_str() {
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
    }
}

fn frame_label(language: Language, frame: DisplayFrame) -> String {
    if frame == DisplayFrame::BodyFixed { language.t("Body-fixed").to_string() } else { frame.as_str().to_string() }
}

fn kind_color(kind: ObjectKind) -> Color32 {
    let t = Tokens::get();
    let color = match kind {
        ObjectKind::Satellite => t.hover,
        ObjectKind::Facility => t.tracks[0],
        ObjectKind::Target => t.tracks[1],
        ObjectKind::Sensor => t.tracks[3],
        ObjectKind::Chain => t.tracks[3],
        ObjectKind::Constellation => t.tracks[2],
    };
    stkcraft_trace::function_result("ui::kind_color", || json!({"input":{"kind":format!("{kind:?}")},"output":{"rgba":color.to_array()}}));
    color
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointingMode {
    Fixed,
    Tracking,
    NadirEci,
    NadirEcf,
}

#[derive(Clone, Debug)]
pub enum PendingEdit {
    Constellation { name: String, member_ids: Vec<u32> },
    Facility { name: String, lat: f64, lon: f64, height: f64, mask: f64 },
    Target { name: String, lat: f64, lon: f64, height: f64, mask: f64 },
    Sensor { name: String, rect: bool, half: f64, half_w: f64, half_h: f64, pointing: PointingMode, target: String, az: f64, el: f64 },
}

#[derive(Clone, Debug)]
pub struct ScenarioEditDraft {
    pub name: String,
    pub epoch: String,
    pub start_utc: String,
    pub stop_utc: String,
    pub use_duration: bool,
    pub revision: stkcraft_engine::SceneRevision,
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
    }
    fn parse(&self, language: Language) -> Result<OrbitElements, String> {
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
    }
    fn parse_for_body(&self, language: Language, body: BodyId) -> Result<OrbitElements, String> {
        let elements = self.parse(language)?;
        if elements.dynamical_convention == DynamicalConvention::GeocentricTtScaled && body != BodyId::Earth {
            return Err(language.t("TT dynamical convention requires an Earth host").to_string());
        }
        Ok(elements)
    }
    fn draw(&mut self, ui: &mut egui::Ui, language: Language, id: &str, gm_bound: bool) {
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
    }
}

fn draw_dynamical_convention(
    ui: &mut egui::Ui,
    language: Language,
    id: impl std::hash::Hash + std::fmt::Debug,
    selection: &mut Option<DynamicalConvention>,
) {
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
}

fn scene_notice_text(language: Language, notice: &stkcraft_render::SceneNotice) -> String {
    match notice {
        stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id } => format!(
            "{} ({body_id}; {kernel_parent_id})",
            language.t("Body hidden: analytic coordinates cannot be combined with the kernel parent coordinate scale")
        ),
        stkcraft_render::SceneNotice::KernelStateUnavailable { body_id, kernel_body_id } => {
            format!("{} ({body_id}; {kernel_body_id})", language.t("Body hidden: a loaded kernel describes this body but has no state at this epoch"))
        }
    }
}

fn focus_notice<'a>(notices: &'a [stkcraft_render::SceneNotice], focus: &str) -> Option<&'a stkcraft_render::SceneNotice> {
    notices.iter().find(|notice| notice.bodies().0 == focus)
}

const MAX_SHOWN_BODIES: usize = 12;

/// A capped, comma-separated list with a localized overflow count.
fn capped_body_list(language: Language, items: &[String], overflow_key: &'static str) -> String {
    let shown = items.iter().take(MAX_SHOWN_BODIES).cloned().collect::<Vec<_>>().join(", ");
    let extra = items.len().saturating_sub(MAX_SHOWN_BODIES);
    if extra == 0 { shown } else { format!("{shown}; {}: {extra}", language.t(overflow_key)) }
}

/// Scene status lines in priority order: hidden bodies per reason (one line each), the label of
/// bodies drawn from the analytic ephemeris beside kernel bodies, then the first unstructured notes.
fn prioritized_scene_notes(
    language: Language,
    notices: &[stkcraft_render::SceneNotice],
    analytic: &[&'static str],
    eop_source: &str,
    orientation: Option<&stkcraft_scenario::OrientationAt>,
    notes: &[String],
    focus: &str,
) -> Vec<String> {
    let global = matches!(focus, "solar-system" | "milky-way");
    let relevant = |notice: &&stkcraft_render::SceneNotice| {
        let (body, kernel_body) = notice.bodies();
        global || body == focus || kernel_body == focus
    };
    let mut result = Vec::new();
    for (reason, heading) in [
        ("kernel_state_unavailable", "Bodies hidden: loaded kernels describe these bodies but have no state at this epoch"),
        ("incompatible_analytic_body", "Bodies hidden: analytic coordinates cannot be combined with kernel parent coordinate scales"),
    ] {
        let group: Vec<_> = notices.iter().filter(relevant).filter(|notice| notice.reason() == reason).collect();
        match group.as_slice() {
            [] => {}
            [notice] => result.push(scene_notice_text(language, notice)),
            _ => {
                let items: Vec<String> = group
                    .iter()
                    .map(|notice| {
                        let (body, kernel_body) = notice.bodies();
                        format!("{body} / {kernel_body}")
                    })
                    .collect();
                result.push(format!("{}: {}", language.t(heading), capped_body_list(language, &items, "Additional hidden bodies")));
            }
        }
    }
    if let Some(line) = eop_scene_label(language, eop_source, orientation) {
        result.push(line);
    }
    if !analytic.is_empty() {
        let items: Vec<String> = analytic.iter().map(|id| (*id).to_string()).collect();
        result.push(format!(
            "{}: {}",
            language.t("Analytic ephemeris, accuracy unverified"),
            capped_body_list(language, &items, "Additional analytic bodies")
        ));
    }
    result.extend(notes.iter().take(5usize.saturating_sub(result.len())).cloned());
    stkcraft_trace::function_result("ui::prioritized_scene_notes", || {
        stkcraft_trace::json!({
            "input":{"language":language.code(),"notices":notices.len(),"analytic":analytic.len(),"notes":notes.len(),"global":global,
            "epoch_tai":orientation.map(|o|o.epoch_tai)},"output":{"lines":result.len()}
        })
    });
    result
}

/// Keep the Earth orientation line ahead of analytic ephemeris labels.
fn export_scene_labels(
    language: Language,
    analytic: &[&'static str],
    eop_source: &str,
    orientation: Option<&stkcraft_scenario::OrientationAt>,
) -> Vec<String> {
    let lines = prioritized_scene_notes(language, &[], analytic, eop_source, orientation, &[], "solar-system");
    stkcraft_trace::function_result("ui::export_scene_labels", || {
        stkcraft_trace::json!({
            "input":{"language":language.code(),"analytic":analytic.len(),"epoch_tai":orientation.map(|o|o.epoch_tai)},
            "output":{"lines":lines.len()}
        })
    });
    lines
}

/// Localization key of the line shown wherever a result used the zero-EOP default.
const ZERO_EOP_LABEL: &str = "EOP: zero default (UT1-UTC = 0, no polar motion; accuracy unverified); set with eop.set";

/// The point label is independent of the timeline's interval and velocity support.
fn eop_scene_label(language: Language, eop_source: &str, orientation: Option<&stkcraft_scenario::OrientationAt>) -> Option<String> {
    let line = match (eop_source, orientation) {
        ("zero_default", _) => Some(language.t(ZERO_EOP_LABEL).to_string()),
        ("provided", Some(o)) => o.quality.as_ref().map(|quality| {
            let time = stkcraft_time::Epoch::from_parts(o.epoch_tai)
                .and_then(|t| t.to_utc())
                .map(|t| t.format("%Y-%m-%d %H:%M:%S%.f UTC").to_string())
                .unwrap_or_else(|_| format!("{} s + {} ns TAI", o.epoch_tai.seconds, o.epoch_tai.nanoseconds));
            let flag = |p| language.t(if p { "P · Predicted" } else { "I · Bulletin A" });
            let flags = if quality.polar_predicted == quality.ut1_predicted {
                format!("xp/yp + UT1  {}", flag(quality.polar_predicted))
            } else {
                format!("xp/yp  {}  |  UT1  {}", flag(quality.polar_predicted), flag(quality.ut1_predicted))
            };
            format!("IERS A  |  {time}  |  {flags}")
        }),
        _ => None,
    };
    stkcraft_trace::function_result("ui::eop_scene_label", || {
        let class = match eop_source {
            "provided" => "provided",
            "zero_default" => "zero_default",
            "" => "none",
            _ => "other",
        };
        stkcraft_trace::json!({"input": {"eop_source": class,"epoch_tai":orientation.map(|o|o.epoch_tai),"quality":orientation.and_then(|o|o.quality.as_ref()),"language":language.code()}, "output": {"shown": line.is_some()}})
    });
    line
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

impl SatelliteEditDraft {
    fn from_satellite(satellite: &stkcraft_scenario::Satellite) -> Self {
        Self {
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
        }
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
    pointing: PointingMode,
    target: String,
    az: f64,
    el: f64,
}

impl Default for EditBuffers {
    fn default() -> Self {
        stkcraft_trace::function_result("ui::EditBuffers::default", || json!({"input":{},"output":{"mode":"fixed","rect":false}}));
        Self {
            lat: 0.0,
            lon: 0.0,
            height: 0.0,
            mask: 0.0,
            rect: false,
            half: 30.0,
            half_w: 20.0,
            half_h: 10.0,
            pointing: PointingMode::Fixed,
            target: String::new(),
            az: 0.0,
            el: 0.0,
        }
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
        match self {
            Self::Properties => "Properties",
            Self::Access => "Access",
            Self::Report => "Report",
            Self::Tools => "Tools",
        }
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
        let value = value.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|menu| menu.name() == value)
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
    Constellation,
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

impl CreateDialog {
    fn new(kind: CreateKind) -> Self {
        Self {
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
        }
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

/// A completed access belongs to one scene and one ordered pair with its
/// enabled constraints. A valid empty run is distinct from no run.
#[derive(Clone)]
struct AccessRun {
    evidence: Option<stkcraft_engine::intervals::Evidence>,
    filters: stkcraft_scenario::timeline::TrackFilters,
    revision: stkcraft_engine::SceneRevision,
    constraints: Vec<serde_json::Value>,
    overlay: AccessOverlay,
    events: Arc<Vec<serde_json::Value>>,
    spans: Arc<Vec<stkcraft_engine::intervals::Span>>,
    duration_minutes: f64,
}

struct WindowCapture {
    path: std::path::PathBuf,
    receipt: std::sync::mpsc::SyncSender<Result<(), &'static str>>,
}

impl WindowCapture {
    fn finish(self, engine: &Mutex<Engine>, image: &egui::ColorImage, target_size: Option<(u32, u32)>) {
        let _trace = engine.lock().ok().and_then(|live| live.debug_trace_scope());
        let result = (|| {
            const SIZE_ERROR: &str = "invalid screenshot dimensions";
            let [width, height] = image.size;
            let w = u32::try_from(width).map_err(|_| SIZE_ERROR)?;
            let h = u32::try_from(height).map_err(|_| SIZE_ERROR)?;
            let (tw, th) = target_size.unwrap_or((w, h));
            // Limit both the image and the intermediate buffer of the two-pass resize.
            let valid = |x: u32, y: u32| x > 0 && y > 0 && x <= 16_384 && y <= 16_384 && u64::from(x) * u64::from(y) <= 16_777_216;
            if !valid(w, h) || !valid(tw, th) || !valid(w, th) || !valid(tw, h) || width.checked_mul(height) != Some(image.pixels.len()) {
                return Err(SIZE_ERROR);
            }
            let mut buffer = image::RgbaImage::new(w, h);
            for (dest, src) in buffer.pixels_mut().zip(&image.pixels) {
                *dest = image::Rgba(src.to_array());
            }
            if (w, h) != (tw, th) {
                buffer = image::imageops::resize(&buffer, tw, th, image::imageops::FilterType::Triangle);
            }
            // The callback can run after a new kernel or scenario has been installed.
            let live = engine.lock().map_err(|_| "screenshot engine unavailable")?;
            live.check_source_output(&self.path).map_err(|_| "screenshot output failed source verification")?;
            buffer.save(&self.path).map_err(|_| "could not save window screenshot")
        })();
        stkcraft_trace::function_result("ui::WindowCapture::finish", || {
            json!({
                "input":{"frame_px":image.size,"requested_px":target_size},
                "output":{"written":result.is_ok()},"error":result.err()
            })
        });
        let _ = self.receipt.try_send(result);
    }
}

struct ReferenceHit {
    path: String,
    title: String,
    snippet: String,
    sha256: String,
    page: Option<u64>,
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
    binding: Option<selection::Binding>,
    pick_press: Option<(stkcraft_scenario::ScenarioIdentity, u32)>,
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
    eop_input: daily_eop::Input,
    notes: Vec<String>,
    pending_propagator: Option<(String, Propagator)>,
    edit: EditBuffers,
    edit_for: Option<String>,
    pending_edit: Option<(stkcraft_engine::SceneRevision, PendingEdit)>,
    access_from: Option<String>,
    access_to: Option<String>,
    access_min_elevation: f64,
    access_min_elevation_on: bool,
    access_range_min: f64,
    access_range_max: f64,
    access_range_on: bool,
    rate_min_on: bool,
    rate_max_on: bool,
    rate_min_km_s: f64,
    rate_max_km_s: f64,
    access_los: bool,
    access_temporal: Vec<stkcraft_scenario::timeline::TemporalFilter>,
    access_lighting: stkcraft_scenario::timeline::TrackLighting,
    from_azimuth_deg: Option<[f64; 2]>,
    to_azimuth_deg: Option<[f64; 2]>,
    access_cone_on: bool,
    access_cone_half: f64,
    access_rect_on: bool,
    access_rect_width: f64,
    access_rect_height: f64,
    access_tracking: bool,
    access_run: Option<AccessRun>,
    access_draft: Option<(stkcraft_engine::SceneRevision, stkcraft_scenario::AccessSettings)>,
    access_page: usize,
    access_status: String,
    startup_analysis: Option<RightTab>,
    panel_analysis: Option<PanelAnalysis>,
    pending_export_png: bool,
    report_kind: String,
    lighting_analytic: bool,
    report_target: String,
    report_access_to: String,
    report_use_access: bool,
    report_format: String,
    report_sample_s: f64,
    orbit_sample_s: Option<f64>,
    orbit_velocity: bool,
    lla_view: usize,
    aer_mode: AerMode,
    report_content: String,
    report_preview: Option<(stkcraft_engine::SceneRevision, ReportDraft)>,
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
    standards_revision: u64,
    standards_query: String,
    standards_hits: Vec<ReferenceHit>,
    standards_selected: Option<usize>,
    standards_result: String,
    knowledge_status: String,
    knowledge_query: String,
    knowledge_hits: Vec<(String, String, String)>,
    knowledge_selected: Option<String>,
    knowledge_detail: String,
    ui_screenshot: Option<WindowCapture>,
    ui_screenshot_size: Option<(u32, u32)>,
    ui_screenshot_frames: u32,
    ui_screenshot_start: Option<f64>,
    active_tab: RightTab,
    windows: stkcraft_render::workspace::Layout,
    scene_chrome_height: f32,
    #[cfg(test)]
    last_scene_rect: Option<egui::Rect>,
    timeline: timeline::TimelineState,
    reset_press: Option<stkcraft_engine::SceneRevision>,
    tools_tab: ToolsTab,
    create_dialog: Option<CreateDialog>,
    rename_target: Option<(String, stkcraft_engine::SceneRevision)>,
    rename_new_name: String,
    pending_object: Option<ObjectAction>,
    pending_file: Option<PendingFile>,
    confirm_discard: Option<PendingFile>,
    confirm_delete: Option<(String, stkcraft_engine::SceneRevision)>,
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
    /// Kernel-described bodies without a state at the refreshed epoch (same engine snapshot).
    spice_kernel_unavailable: std::collections::BTreeSet<String>,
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
        // The GUI verifies PCK GM in the background and publishes it to the engine, so views,
        // panels and an in-process control channel share one GM snapshot and the UI thread never
        // reads PCK files.
        if let Ok(mut guard) = engine.lock() {
            guard.enable_published_gm();
        }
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
            binding: None,
            pick_press: None,
            frame_selected: false,
            zoom_scroll: 0.0,
            save_path: "stkcraft-save.stkcraft".to_string(),
            status: String::new(),
            central_body: CentralBody::Earth,
            central_body_override: false,
            display_frame: DisplayFrame::Icrf,
            engine_central_body: None,
            engine_display_frame: None,
            eop_summary: "EOP: —".to_string(),
            eop_input: daily_eop::Input::default(),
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
            rate_min_on: false,
            rate_max_on: false,
            rate_min_km_s: 0.,
            rate_max_km_s: 0.,
            access_los: false,
            access_temporal: Vec::new(),
            access_lighting: Default::default(),
            from_azimuth_deg: None,
            to_azimuth_deg: None,
            access_cone_on: false,
            access_cone_half: 30.0,
            access_rect_on: false,
            access_rect_width: 20.0,
            access_rect_height: 10.0,
            access_tracking: false,
            access_run: None,
            access_draft: None,
            access_page: 0,
            access_status: "Access: not computed".to_string(),
            startup_analysis: None,
            panel_analysis: None,
            pending_export_png: false,
            report_kind: "orbit".to_string(),
            lighting_analytic: false,
            report_target: String::new(),
            report_access_to: String::new(),
            report_use_access: true,
            report_format: "txt".to_string(),
            report_sample_s: 60.0,
            orbit_sample_s: None,
            orbit_velocity: false,
            lla_view: 0,
            aer_mode: AerMode::Geometry,
            report_content: String::new(),
            report_preview: None,
            report_status: "Report: idle".to_string(),
            report_save_path: "dist/report.txt".to_string(),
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
            standards_revision: 0,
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
            ui_screenshot_frames: 0,
            ui_screenshot_start: None,
            active_tab: RightTab::Properties,
            windows: Default::default(),
            scene_chrome_height: 0.,
            #[cfg(test)]
            last_scene_rect: None,
            timeline: timeline::TimelineState::default(),
            reset_press: None,
            tools_tab: ToolsTab::Import,
            create_dialog: None,
            rename_target: None,
            rename_new_name: String::new(),
            pending_object: None,
            pending_file: None,
            confirm_discard: None,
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
            spice_kernel_unavailable: std::collections::BTreeSet::new(),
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
                stkcraft_trace::function_result("ui::StkApp::new", || json!({"input":{"engine":false},"error":"lock"}));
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
                app.windows.inspector = true;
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
                            stkcraft_trace::function_result("ui::StkApp::new", || json!({"input":{"empty":true},"error":"lock"}));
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
                "solar-system" => app.view = View::SolarSystem,
                "file-menu" => app.force_menu = Some(ForceMenu::File),
                "edit-menu" => app.force_menu = Some(ForceMenu::Edit),
                "view-menu" => app.force_menu = Some(ForceMenu::View),
                "scenario-menu" => app.force_menu = Some(ForceMenu::Scenario),
                "tools-menu" => app.force_menu = Some(ForceMenu::Tools),
                "help-menu" => app.force_menu = Some(ForceMenu::Help),
                "delete-confirm" => {
                    app.select_first_satellite();
                    if let Some(name) = app.selected.clone() {
                        app.apply_object_action(ObjectAction::Delete(name));
                    }
                }
                "create-mars-satellite" => {
                    let mut dialog = CreateDialog::new(CreateKind::Satellite);
                    dialog.name = "MARS-NEW".to_string();
                    dialog.body = BodyId::Mars;
                    dialog.use_tle = false;
                    app.create_dialog = Some(dialog);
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
                "access-panel"
                | "timeline"
                | "timeline-selection"
                | "timeline-intervals"
                | "timeline-coincidence"
                | "timeline-aer"
                | "timeline-aer-rates"
                | "timeline-aer-summary"
                | "timeline-orbit"
                | "timeline-report" => {
                    app.timeline.startup_orbit = state == "timeline-orbit";
                    app.timeline.startup_report = state == "timeline-report";
                    app.timeline.startup_intervals = match state.as_str() {
                        "timeline-intervals" => Some("ui.timeline.gaps"),
                        "timeline-coincidence" => Some("ui.timeline.coincidence"),
                        _ => None,
                    };
                    app.aer_mode = match state.as_str() {
                        "timeline-aer-rates" => AerMode::Rates,
                        "timeline-aer-summary" => AerMode::Summary,
                        _ => AerMode::Geometry,
                    };
                    app.timeline.startup_aer = state.starts_with("timeline-aer");
                    app.windows.timeline = state != "access-panel";
                    if app.windows.timeline {
                        app.timeline.startup_stations = true;
                        app.access_min_elevation_on = false;
                        app.access_los = true;
                    }
                    app.active_tab = if matches!(
                        state.as_str(),
                        "timeline-selection"
                            | "timeline-intervals"
                            | "timeline-coincidence"
                            | "timeline-aer"
                            | "timeline-aer-rates"
                            | "timeline-aer-summary"
                            | "timeline-orbit"
                            | "timeline-report"
                    ) {
                        app.windows.inspector = true;
                        app.windows.tree = true;
                        RightTab::Properties
                    } else {
                        RightTab::Access
                    };
                    if let Ok(engine) = app.engine.lock() {
                        if let Some(scenario) = &engine.scenario {
                            app.access_from = scenario.facilities.first().map(|facility| facility.name.clone());
                            app.access_to = scenario.satellites.first().map(|satellite| satellite.name.clone());
                        }
                    }
                    app.startup_analysis = Some(RightTab::Access);
                }
                "access-panel-scrolled" => {
                    app.active_tab = RightTab::Access;
                    if let Ok(engine) = app.engine.lock() {
                        if let Some(scenario) = &engine.scenario {
                            app.access_from = scenario.facilities.first().map(|facility| facility.name.clone());
                            app.access_to = scenario.satellites.first().map(|satellite| satellite.name.clone());
                        }
                    }
                    app.startup_analysis = Some(RightTab::Access);
                    app.right_scroll_offset = Some(700.0);
                }
                "report-panel" => {
                    app.active_tab = RightTab::Report;
                    if let Ok(engine) = app.engine.lock() {
                        if let Some(scenario) = &engine.scenario {
                            app.report_target = scenario.satellites.first().map(|satellite| satellite.name.clone()).unwrap_or_default();
                        }
                    }
                    app.report_kind = "orbit".to_string();
                    app.report_format = "txt".to_string();
                    app.startup_analysis = Some(RightTab::Report);
                }
                "galaxy" => app.view = View::Galaxy,
                _ => {}
            }
        }
        if let Ok(menu) = std::env::var("STKCRAFT_FORCE_MENU") {
            app.force_menu = ForceMenu::parse(&menu);
        }
        app.forget_missing_selection();
        let _trace = app.engine.lock().ok().and_then(|e| e.debug_trace_scope());
        stkcraft_trace::function_result(
            "ui::StkApp::new",
            || json!({"input":{"engine":true},"output":{"selected":app.selected.is_some(),"timeline":app.windows.timeline,"aer_mode":format!("{:?}",app.aer_mode),"startup_interval_command":app.timeline.startup_intervals,"queued_analysis":app.startup_analysis.map(RightTab::as_key)}}),
        );
        app
    }

    /// Select the central body for the 3D scene. The app's --body argument is read here because
    /// the app (outside this crate) maps only Earth/Moon/Sun; the catalog knows all 32 bodies.
    pub fn set_central_body(&mut self, body: CentralBody) {
        let requested = requested_body_from_args().unwrap_or(body);
        self.select_body(requested);
    }

    fn select_body(&mut self, body: CentralBody) {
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
    }

    /// Bind the window's wgpu device to the shared physical scene renderer.
    pub fn attach_gpu(&mut self, state: Option<eframe::egui_wgpu::RenderState>) {
        self.universe.attach(state);
    }

    fn focus_universe(&mut self, id: &str) -> bool {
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
    }

    /// Navigate without changing scenario metadata or its time/propagation settings.
    pub fn set_focus(&mut self, id: &str) {
        self.run_command(&format!("view.focus.{}", id.to_ascii_lowercase()));
    }

    /// Configure the external NAIF directory; files are verified and loaded on demand.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_kernel_directory(&mut self, path: std::path::PathBuf) {
        let _scope = self.engine.try_lock().ok().and_then(|e| e.debug_trace_scope());
        let replaced = self.managed_kernels.is_some();
        // Retire the previous worker even if the newly selected root is
        // unavailable. It must never publish into the new selection.
        self.managed_kernels = match managed_kernels::ManagedKernels::new(path) {
            Ok(manager) => Some(manager),
            Err(error) => {
                self.status = format!("Kernel catalog: {error}");
                None
            }
        };
        stkcraft_trace::function_result("ui::StkApp::set_kernel_directory", || {
            stkcraft_trace::json!({
                "input":{"replaced":replaced},"output":{"configured":self.managed_kernels.is_some()},
                "error":self.managed_kernels.is_none().then_some("directory_or_catalog")
            })
        });
    }

    fn reset_universe_camera(&mut self) {
        let target = self.universe.camera.target.clone();
        let reset = self.universe.camera.navigate(universe::CameraInput::Home).is_ok();
        let focused = reset && self.focus_universe(&target);
        self.camera.reset();
        stkcraft_trace::function_result("ui::StkApp::reset_universe_camera", || {
            json!({
                "input":{"earth":target=="earth"},"output":{"focused":focused,"distance_km":self.universe.camera.distance_km},"error":!focused
            })
        });
    }

    /// Human label for a body, reporting missing ephemeris when no SPICE state is available.
    fn body_label(&self, body: CentralBody) -> String {
        let Some(spec) = BodyCatalog::get(body.body_id()) else { return body.as_str().to_string() };
        if self.spice_positions.contains_key(spec.id) {
            spec.name.to_string()
        } else if spec.ephemeris_status() == "unavailable" {
            format!("{} ({})", spec.name, self.language.t("unavailable"))
        } else {
            spec.name.to_string()
        }
    }

    /// Set the camera yaw/pitch (used by screenshot/review automation).
    pub fn set_camera_angles(&mut self, yaw: f32, pitch: f32) {
        if yaw.is_finite() {
            self.camera.yaw = yaw.rem_euclid(std::f32::consts::TAU);
            self.universe.camera.yaw = f64::from(self.camera.yaw);
        }
        if pitch.is_finite() {
            self.camera.pitch = pitch.clamp(-1.45, 1.45);
            self.universe.camera.pitch = f64::from(self.camera.pitch);
        }
    }

    /// Set the camera zoom (used by screenshot/review automation).
    pub fn set_zoom(&mut self, zoom: f32) {
        if zoom.is_finite() {
            let previous_zoom = self.camera.zoom;
            self.camera.zoom = zoom.clamp(1e-4, 1e2);
            self.universe.camera.distance_km *= f64::from(previous_zoom) / f64::from(self.camera.zoom);
        }
    }

    /// Request a full-window UI screenshot after the next frame, then close the app.
    pub fn set_ui_screenshot(&mut self, path: std::path::PathBuf) -> std::sync::mpsc::Receiver<Result<(), &'static str>> {
        let _trace = self.engine.lock().ok().and_then(|engine| engine.debug_trace_scope());
        let (receipt, receiver) = std::sync::mpsc::sync_channel(1);
        let previous = self.ui_screenshot.replace(WindowCapture { path, receipt });
        stkcraft_trace::function_result(
            "ui::StkApp::set_ui_screenshot",
            || json!({"input":{"requested_px":self.ui_screenshot_size,"replaced":previous.is_some()},"output":{"queued":true}}),
        );
        receiver
    }

    fn advance(&mut self, dt_seconds: f64) {
        let Ok(mut engine) = self.engine.lock() else {
            self.playing = false;
            stkcraft_trace::function_result("ui::StkApp::advance", || json!({"input":{"dt_s":dt_seconds},"error":"lock"}));
            return;
        };
        let _scope = engine.debug_trace_scope();
        let before = engine.minutes;
        let range = self.timeline.playback_bounds(&engine, self.windows.timeline);
        let valid = range.filter(|_| dt_seconds.is_finite() && dt_seconds >= 0. && self.speed.is_finite() && (dt_seconds * self.speed).is_finite());
        if let Some(((start, stop), looping)) = valid {
            let base = if looping && !(start..=stop).contains(&before) { start } else { before };
            engine.minutes = advance_minutes(base, dt_seconds, self.speed, (start, stop));
        } else {
            self.playing = false;
        }
        stkcraft_trace::function_result("ui::StkApp::advance", || {
            json!({
                "input":{"dt_s":dt_seconds,"speed":self.speed,"minutes":before,"range_min":range.map(|r|r.0),"looping":range.map(|r|r.1),"time_scale":"TAI"},
                "output":{"minutes":engine.minutes,"playing":self.playing},"error":valid.is_none()
            })
        });
    }

    fn undo(&mut self) {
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
    }

    fn redo(&mut self) {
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
    }

    fn forget_missing_selection(&mut self) {
        let shared = self.engine.clone();
        let e = shared.lock();
        if let Ok(engine) = &e {
            self.refresh_selection(engine.scenario.as_ref());
        }
        stkcraft_trace::function_result(
            "ui::forget_missing_selection",
            || json!({"input":{"engine":e.is_ok()},"output":{"selected":self.selected.is_some()},"error":e.is_err()}),
        );
    }

    fn set_unit(&mut self, unit: LengthUnit) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute("units.set", &json!({ "lengthUnit": unit.symbol() })) {
            Ok(_) => format!("Unit: {}", unit.symbol()),
            Err(err) => format!("Unit: {err}"),
        };
    }

    fn set_time_format(&mut self, format: TimeFormat) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute("time.format", &json!({ "format": format.as_str() })) {
            Ok(_) => format!("Time format: {}", format.as_str()),
            Err(err) => format!("Time format: {err}"),
        };
    }

    /// Refresh body, frame and orientation from the active project.
    fn sync_engine_display(&mut self) {
        let snapshot = self.engine.lock().ok().and_then(|mut e| e.scenario_display_snapshot().ok());
        stkcraft_trace::function_result("ui::StkApp::sync_engine_display", || {
            json!({
                "input":{"source":"scenario"},"output":{"daily_eop":snapshot.as_ref().and_then(|s|s.pointer("/eop/sha256")),
                    "rotation":snapshot.as_ref().and_then(|s|s.pointer("/eop/rotationModel"))},
                "error":snapshot.is_none()
            })
        });
        let Some(info) = snapshot else {
            self.eop_input = daily_eop::Input::default();
            self.eop_summary = "EOP: —".into();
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
            Some(daily) if daily.get("product").is_some() => {
                if daily.get("loaded").is_some_and(|v| v == true) {
                    format!(
                        "IERS A · {}\n{} → {}",
                        if daily.get("rotationModel").and_then(serde_json::Value::as_str) == Some(stkcraft_scenario::CIO_MODEL) {
                            "CIO"
                        } else {
                            "P03 · GAST"
                        },
                        daily.pointer("/coverage/firstUtc").and_then(serde_json::Value::as_str).unwrap_or("?"),
                        daily.pointer("/coverage/lastUtc").and_then(serde_json::Value::as_str).unwrap_or("?")
                    )
                } else {
                    self.language.t("EOP · Rebind file").to_string()
                }
            }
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
            _ => "EOP: 0 · UT1−UTC = 0 s · xp = yp = 0″".to_string(),
        };
    }

    /// Explicit display-frame changes never modify the mission central body.
    fn apply_engine_display(&mut self) {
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
    }

    fn apply_edit(&mut self, (expected, edit): (stkcraft_engine::SceneRevision, PendingEdit)) {
        let (id, params) = match edit {
            PendingEdit::Constellation { name, member_ids } => ("constellation.set", json!({"name":name,"memberIds":member_ids})),
            PendingEdit::Facility { name, lat, lon, height, mask } => {
                ("facility.set", serde_json::json!({"name": name, "latDeg": lat, "lonDeg": lon, "heightKm": height, "elevationMaskDeg": mask}))
            }
            PendingEdit::Target { name, lat, lon, height, mask } => {
                ("target.set", serde_json::json!({"name": name, "latDeg": lat, "lonDeg": lon, "heightKm": height, "elevationMaskDeg": mask}))
            }
            PendingEdit::Sensor { name, rect, half, half_w, half_h, pointing, target, az, el } => {
                let mut params = serde_json::json!({"name": name});
                if rect {
                    params["fovType"] = serde_json::json!("rect");
                    params["halfWidthDeg"] = serde_json::json!(half_w);
                    params["halfHeightDeg"] = serde_json::json!(half_h);
                } else {
                    params["fovType"] = serde_json::json!("cone");
                    params["halfAngleDeg"] = serde_json::json!(half);
                }
                let law = match pointing {
                    PointingMode::Fixed => {
                        params["azDeg"] = json!(az);
                        params["elDeg"] = json!(el);
                        Boresight::Fixed { az_deg: az, el_deg: el }
                    }
                    PointingMode::Tracking => {
                        params["target"] = json!(target);
                        Boresight::Tracking { target }
                    }
                    PointingMode::NadirEci => Boresight::NadirEci,
                    PointingMode::NadirEcf => Boresight::NadirEcf,
                };
                params["boresight"] = json!(law.mode());
                ("sensor.set", params)
            }
        };
        // The property panel releases the lock before frame-end command dispatch.
        // A same-name replacement must never receive the old object's draft.
        let (status, outcome) = match self.engine.lock() {
            Err(_) => (self.language.t("Inputs changed. Run again.").into(), "lock"),
            Ok(engine) if engine.scene_revision().as_ref() != Some(&expected) => (self.language.t("Inputs changed. Run again.").into(), "stale"),
            Ok(mut engine) => match engine.execute(id, &params) {
                Ok(_) => {
                    self.dirty = true;
                    (format!("Applied {id}"), "applied")
                }
                Err(err) => (format!("{id} failed: {err}"), "rejected"),
            },
        };
        self.status = status;
        stkcraft_trace::function_result("ui::apply_edit", || {
            json!({"input":{"command":id,"mode":params.get("boresight"),"angles":"deg","length":"km"},
            "output":{"outcome":outcome,"dirty":self.dirty},"error":outcome!="applied"})
        });
    }

    fn set_propagator(&mut self, name: &str, propagator: Propagator) {
        // The command owns all default force and integration settings.
        let params = serde_json::json!({"name": name, "propagator": propagator.as_str()});
        let result = match self.engine.lock() {
            Ok(mut engine) => engine.execute("propagator.set", &params).map_err(|err| err.to_string()),
            Err(_) => Err("engine unavailable".to_owned()),
        };
        stkcraft_trace::function_result("ui::StkApp::set_propagator", || {
            json!({"input":{"model":propagator},"output":result.as_ref().ok().map(|v|json!({"model":v.get("propagator"),"hpop":v.get("hpop")})),
                "error":result.is_err()})
        });
        self.status = match result {
            Ok(_) => {
                self.dirty = true;
                format!("Propagator: {} ({})", name, propagator.as_str())
            }
            Err(err) => format!("propagator.set failed: {err}"),
        };
    }

    fn apply_preset(&mut self, preset: ViewPreset) {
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
    }
}

impl StkApp {
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let _trace = self.engine.lock().ok().and_then(|engine| engine.debug_trace_scope());
        theme::refresh(ui.ctx());
        if matches!(self.language.catalog_status(), i18n::CatalogStatus::Loading) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        let style = ui.ctx().style_of(theme::active());
        ui.set_style((*style).clone());
        self.ensure_brand(ui.ctx());
        self.forget_missing_selection();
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
        if let Some(manager) = &mut self.managed_kernels {
            if let Ok(mut engine) = self.engine.lock() {
                if engine.scenario.is_some() {
                    let focus = if self.view == View::SolarSystem { "sun" } else { self.central_body.body_id() };
                    manager.update(&mut engine, focus, ui.ctx());
                }
            }
        }
        self.refresh_kernels_if_changed();
        if let Ok(mut engine) = self.engine.lock() {
            self.gm_validation.update(&mut engine, ui.ctx());
        }
        self.refresh_spice_positions();
        if let Some(id) = self.pending_body_focus.clone() {
            if self.spice_positions.contains_key(&id) && self.focus_universe(&id) {
                self.pending_body_focus = None;
            }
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
            self.windows.maximized = false;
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
            if ui.ctx().input(|input| input.key_pressed(egui::Key::F2)) {
                if let Some(name) = self.selected.clone() {
                    self.request_object_action(ObjectAction::Rename(name));
                }
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::Delete)) {
                if let Some(name) = self.selected.clone() {
                    self.request_object_action(ObjectAction::Delete(name));
                }
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::Space)) {
                self.playing = !self.playing;
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::F1)) {
                self.shortcuts_open = true;
            }
        }
        let (range, revision, can_undo, can_redo) = {
            let Ok(engine) = self.engine.lock() else {
                stkcraft_trace::function_result("ui::StkApp::show", || json!({"input":{"engine":false},"error":"lock"}));
                return;
            };
            let range = engine.scenario.as_ref().map(time_range).unwrap_or((0.0, 1.0));
            (range, engine.scene_revision(), engine.can_undo(), engine.can_redo())
        };
        let has_scenario = revision.is_some();
        let _ = ctrl;

        let narrow = ui.available_width() < 760.;
        let work_area = ui.available_rect_before_wrap();
        let ctx = ui.ctx().clone();
        let has_canvas = has_scenario || self.central_body_override || matches!(self.view, View::SolarSystem | View::Galaxy);
        let inset = egui::vec2(12., 10.);
        let full = self.windows.maximized && has_canvas;
        let chrome =
            egui::Area::new(egui::Id::unique("workspace-chrome")).fixed_pos(work_area.min + inset).order(egui::Order::Foreground).show(&ctx, |ui| {
                if full {
                    if tool(ui, Icon::Fullscreen, self.language.t("Restore workspace"), true, true).clicked() {
                        self.run_command("ui.window.focus");
                    }
                    return;
                }
                ui.set_width((work_area.width() - 2. * inset.x).max(1.));
                ui.spacing_mut().item_spacing.y = 0.;
                egui::Frame::NONE.fill(Tokens::get().chrome).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
                    self.draw_menubar(ui);
                });
                egui::Frame::NONE.fill(Tokens::get().chrome_dark).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    theme::tool_row(ui, "workspace-tools", |ui| {
                        let (play_icon, play_key) = if self.playing { (Icon::Pause, "Pause playback") } else { (Icon::Play, "Play") };
                        if icons::button(ui, play_icon, 18.0, self.language.t(play_key)).clicked() {
                            self.playing = !self.playing;
                        }
                        let reset = tool(ui, Icon::Reset, self.language.t("Reset time"), has_scenario, false);
                        if ui.input(|i| i.pointer.primary_pressed()) {
                            self.reset_press = revision.clone();
                        }
                        if reset.clicked()
                            && let Ok(mut engine) = self.engine.lock()
                            && let Err(error) = seek::seek(&mut engine, self.reset_press.as_ref().or(revision.as_ref()), range.0, &mut self.playing)
                        {
                            self.status = error.to_string();
                        }
                        if !ui.input(|i| i.pointer.primary_down()) {
                            self.reset_press = None;
                        }
                        ui.separator();
                        let add_label = self.language.t("Add");
                        egui::Popup::menu(&icons::button(ui, Icon::Add, 18., add_label)).show(|ui| {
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
                            if ui.button(self.language.t("New constellation")).clicked() {
                                self.request_object_action(ObjectAction::Create(CreateKind::Constellation));
                                ui.close();
                            }
                        });
                        ui.separator();
                        for (icon, label, current) in [
                            (Icon::System, "Solar System", self.view == View::SolarSystem),
                            (Icon::Sun, "Inner Solar System", false),
                            (Icon::Globe, "3D Globe", self.view == View::Globe),
                            (Icon::Map, "2D Map", matches!(self.view, View::Map | View::Orbit2d)),
                            (Icon::Galaxy, "Galaxy", self.view == View::Galaxy),
                        ] {
                            if tool(ui, icon, self.language.t(label), true, current).clicked() {
                                match icon {
                                    Icon::System => {
                                        self.run_command("view.solar_system");
                                    }
                                    Icon::Sun => {
                                        self.run_command("view.solar_inner");
                                    }
                                    Icon::Globe => self.view = View::Globe,
                                    Icon::Map => {
                                        if self.view == View::SolarSystem {
                                            self.central_body = CentralBody::Sun;
                                        }
                                        self.view = View::Orbit2d;
                                        self.camera.reset();
                                    }
                                    _ => self.view = View::Galaxy,
                                }
                            }
                        }
                        ui.separator();
                        let mut body = self.central_body;
                        let body_text = self.body_label(self.central_body);
                        egui::ComboBox::from_id_salt("toolbar-body").width(if narrow { 80. } else { 106. }).selected_text(body_text).show_ui(
                            ui,
                            |ui| {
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
                            },
                        );
                        if body != self.central_body {
                            self.select_body(body);
                        }
                        let mut frame = self.display_frame;
                        egui::ComboBox::from_id_salt("toolbar-frame")
                            .width(if narrow { 80. } else { 106. })
                            .selected_text(frame_label(self.language, frame))
                            .show_ui(ui, |ui| {
                                for candidate in DisplayFrame::ALL {
                                    ui.selectable_value(&mut frame, candidate, frame_label(self.language, candidate));
                                }
                            });
                        if frame != self.display_frame {
                            self.display_frame = frame;
                            self.apply_engine_display();
                        }
                        ui.separator();
                        if tool(ui, Icon::Undo, &format!("{} · Ctrl+Z", self.language.t("Undo")), can_undo, false).clicked() {
                            self.undo();
                        }
                        if tool(ui, Icon::Redo, &format!("{} · Ctrl+Y", self.language.t("Redo")), can_redo, false).clicked() {
                            self.redo();
                        }
                        ui.separator();
                        if matches!(self.view, View::Map | View::Orbit2d)
                            && icons::button(ui, icons::Icon::Target, 18.0, self.language.t("Reset camera")).clicked()
                        {
                            self.run_command("ui.camera.home");
                        }
                        if tool(ui, Icon::Tree, self.language.t("Scenario tree"), true, self.windows.tree).clicked() {
                            self.run_command("ui.window.tree");
                        }
                        if tool(ui, Icon::Properties, self.language.t("Properties"), true, self.windows.inspector).clicked() {
                            self.run_command("ui.window.tools");
                        }
                        if tool(ui, Icon::Timeline, self.language.t("Timeline"), true, self.windows.timeline).clicked() {
                            self.run_command("ui.window.time");
                        }
                        if tool(ui, Icon::Settings, self.language.t("Tools"), true, self.windows.inspector && self.active_tab == RightTab::Tools)
                            .clicked()
                        {
                            self.active_tab = RightTab::Tools;
                            self.windows.inspector = true;
                        }
                        if self.windows.timeline && tool(ui, Icon::Height, self.language.t("Timeline height"), true, self.windows.expanded).clicked()
                        {
                            self.run_command("ui.window.height");
                        }
                        if has_canvas && tool(ui, Icon::Fullscreen, self.language.t("Focus scene"), true, false).clicked() {
                            self.run_command("ui.window.focus");
                        }
                    });
                    if has_canvas {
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
                                    if index + 1 == path.len() {
                                        ui.strong(label);
                                    } else if ui.selectable_label(false, label).clicked() {
                                        self.pending_focus = Some(id.clone());
                                    }
                                }
                            });
                        }
                        if !has_scenario {
                            ui.label(self.language.t("Preview epoch: 2026-01-01 UTC · create or open a scenario to set mission time"));
                        }
                    }
                });
            });
        let top = ((chrome.response.rect.bottom() - work_area.top() + 8.).min(work_area.height() * 0.5)).max(0.);
        self.scene_chrome_height = top;
        // Leave the model / EOP warning visible above all movable title bars.
        let top = if has_canvas { (top + 34.).min(work_area.height() * 0.5) } else { top };
        let allowed = egui::Rect::from_min_max(work_area.min + egui::vec2(0., top), work_area.max);
        let frame = egui::Frame::window(ui.style()).fill(Tokens::get().panel);
        use stkcraft_render::workspace::Panel;
        let layout = self.windows;
        let placement = |panel| layout.bounds(panel, work_area.width() as i32, work_area.height() as i32, top.ceil() as i32);
        let remember = |state: &mut stkcraft_render::workspace::Layout, panel, response: Option<egui::InnerResponse<Option<()>>>| {
            if let Some(shown) = response
                && let Some(b) = placement(panel)
                && ctx.input(|i| i.pointer.primary_down() && i.pointer.delta() != egui::Vec2::ZERO)
            {
                let pos = shown.response.rect.min - work_area.min;
                if pos.is_finite() && ((pos.x - b.x as f32).abs() > 0.5 || (pos.y - b.y as f32).abs() > 0.5) {
                    state.place(panel, Some((pos.x.round() as i32, pos.y.round() as i32)));
                }
            }
        };
        let floating = |panel, id: &'static str, title: &str| {
            let mut window = egui::Window::new(title)
                .id(egui::Id::unique(id))
                .frame(frame)
                // Let the shared layout position this window again after DPI changes.
                .drag_area(egui::WindowDrag::Anywhere)
                .constrain_to(allowed)
                .resizable(true)
                .max_size((allowed.size() - egui::vec2(22., 46.)).max(egui::vec2(60., 60.)));
            if let Some(b) = placement(panel) {
                window =
                    window.current_pos(work_area.min + egui::vec2(b.x as f32, b.y as f32)).default_size(egui::vec2(b.width as f32, b.height as f32));
            }
            window
        };
        #[cfg(not(target_arch = "wasm32"))]
        let kernel_loading = has_scenario
            && self
                .managed_kernels
                .as_ref()
                .is_some_and(|manager| manager.is_pending(if self.view == View::SolarSystem { "sun" } else { self.central_body.body_id() }));
        #[cfg(target_arch = "wasm32")]
        let kernel_loading = false;
        if self.panel_analysis.is_some() || self.startup_analysis.is_some() {
            egui::Area::new(egui::Id::unique("workspace-progress")).fixed_pos(allowed.min).order(egui::Order::Foreground).show(&ctx, |ui| {
                ui.set_width(allowed.width());
                self.draw_analysis(ui, kernel_loading);
            });
        }
        let has_pins = self.timeline.has_tracks();
        if self.windows.timeline && !full {
            let mut open = true;
            let response =
                floating(Panel::Timeline, if layout.expanded { "time-window-expanded" } else { "time-window" }, self.language.t("Timeline"))
                    .open(&mut open)
                    .show(&ctx, |ui| {
                        egui::ScrollArea::vertical().id_salt("time-body").auto_shrink([false, false]).show(ui, |ui| {
                            self.draw_timeline(ui);
                            ui.collapsing(self.language.t("Status"), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(&self.status);
                                    if let i18n::CatalogStatus::Unavailable(error) = self.language.catalog_status() {
                                        ui.colored_label(Tokens::get().warn, format!("Language resource unavailable: {error}"));
                                    }
                                    if let Ok(engine) = self.engine.lock()
                                        && let Some(scene) = &engine.scenario
                                    {
                                        ui.label(format!("{}: {}", self.language.t("Objects"), scene.total_objects()));
                                    }
                                    if let Some(selected) = &self.selected {
                                        ui.label(format!("{}: {selected}", self.language.t("Selected")));
                                    }
                                    ui.label(&self.spice_status);
                                    ui.label(self.language.t("Ctrl+K command palette"));
                                    if icons::button(ui, Icon::Keyboard, 18., self.language.t("Keyboard shortcuts")).clicked() {
                                        self.shortcuts_open = true;
                                    }
                                    ui.label(format!("v{}", env!("CARGO_PKG_VERSION")));
                                })
                            });
                        });
                    });
            remember(&mut self.windows, Panel::Timeline, response);
            if !open {
                self.run_command("ui.window.time");
            }
        }
        if self.windows.tree && !full {
            let mut open = true;
            let response = floating(Panel::Tree, "tree-window", self.language.t("Scenario tree")).open(&mut open).show(ui.ctx(), |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.draw_tree(ui);
                });
            });
            remember(&mut self.windows, Panel::Tree, response);
            self.windows.tree = open;
        }
        if self.windows.inspector && !full {
            let mut open = self.windows.inspector;
            let title = self.language.t(self.active_tab.as_key());
            let contents = |ui: &mut egui::Ui| {
                ui.horizontal_wrapped(|ui| {
                    for tab in RightTab::ALL {
                        let icon = match tab {
                            RightTab::Properties => Icon::Properties,
                            RightTab::Access => Icon::Access,
                            RightTab::Report => Icon::Report,
                            RightTab::Tools => Icon::Settings,
                        };
                        if tool(ui, icon, self.language.t(tab.as_key()), true, self.active_tab == tab).clicked() {
                            self.active_tab = tab;
                        }
                    }
                });
                ui.separator();
                {
                    let style = ui.style_mut();
                    style.spacing.scroll.floating = false;
                    style.spacing.scroll.bar_width = 10.0;
                    style.spacing.scroll.bar_inner_margin = 2.0;
                    let tokens = Tokens::get();
                    style.visuals.widgets.inactive.bg_fill = tokens.control;
                    style.visuals.widgets.hovered.bg_fill = tokens.control_hover;
                    style.visuals.extreme_bg_color = tokens.field;
                }
                let mut right_scroll = egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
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
            };
            let response = floating(Panel::Inspector, "tools-window", title).open(&mut open).show(&ctx, contents);
            remember(&mut self.windows, Panel::Inspector, response);
            self.windows.inspector = open;
        }

        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            if has_canvas {
                #[cfg(test)]
                {
                    self.last_scene_rect = Some(ui.available_rect_before_wrap());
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
            self.export_png_to("dist/ui-export.png", 1280, 800);
        }
        if let Some(edit) = self.pending_edit.take() {
            self.apply_edit(edit);
        }
        if let Some((name, propagator)) = self.pending_propagator.take() {
            self.set_propagator(&name, propagator);
        }
        // Only the initial panel preset waits for managed kernels. An explicit
        // submission always binds to the visible scene and is never replayed.
        if !kernel_loading && let Some(tab) = self.startup_analysis.take() {
            if tab == RightTab::Report {
                self.generate_report();
            } else if std::mem::take(&mut self.timeline.startup_stations) {
                // Only the explicit timeline demonstration preset replays on startup.
                let name = self.engine.lock().ok().and_then(|e| e.scenario.as_ref()?.timeline_views().first().map(|v| v.name.clone()));
                if let Some(name) = name {
                    self.timeline.view_name = name;
                    self.run_command("ui.timeline.replay");
                } else {
                    self.run_command("ui.timeline.stations");
                }
            } else if let (Some(from), Some(to)) = (self.access_from.clone(), self.access_to.clone()) {
                self.compute_access(&from, &to);
            }
            ctx.request_repaint();
        }
        // Process this frame's edits and cancellation before a worker can publish.
        let was_running = self.panel_analysis.is_some();
        self.poll_analysis(&ctx);

        stkcraft_trace::function_result("ui::StkApp::show", || {
            json!({
                "input":{"has_scenario":has_scenario,"range_minutes":range,"time_scale":"TAI"},
                "output":{"docked":false,"focus":full,"width_pt":work_area.width(),"narrow":narrow,"work_height_pt":work_area.height(),"tools_open":self.windows.inspector,"timeline_open":self.windows.timeline,"has_pins":has_pins,"window_height_pt":ctx.content_rect().height(),"playing":self.playing,"view":self.view.trace_name(),
                   "analysis_running":self.panel_analysis.is_some(),"startup_waiting":self.startup_analysis.is_some()}
            })
        });
        self.ui_screenshot_frames = self.ui_screenshot_frames.saturating_add(1);
        if self.ui_screenshot.is_some() && self.ui_screenshot_start.is_none() {
            self.ui_screenshot_start = Some(ctx.input(|input| input.time));
        }
        let elapsed = self.ui_screenshot_start.map(|start| ctx.input(|input| input.time) - start).unwrap_or(0.0);
        if !was_running && self.ui_screenshot_frames >= 3 && ((!self.trajectory_cache.is_pending() && !kernel_loading) || elapsed >= 60.0) {
            if let Some(request) = self.ui_screenshot.take() {
                let ctx_for_close = ctx.clone();
                let target_size = self.ui_screenshot_size;
                let engine = Arc::clone(&self.engine);
                ctx.request_screenshot(move |image| {
                    request.finish(&engine, &image, target_size);
                    ctx_for_close.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
        }
    }
}
impl eframe::App for StkApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
#[path = "unit_tests/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "unit_tests/timeline_tests.rs"]
mod timeline_tests;

#[cfg(test)]
#[path = "unit_tests/export_snapshot_tests.rs"]
mod export_snapshot_tests;
