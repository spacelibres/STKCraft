//! Two-dimensional map primitives and PNG export, independent of the UI toolkit.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod textures;
#[cfg(not(target_arch = "wasm32"))]
pub use textures::load_kernel_catalog;
pub use textures::{TextureError as ResourceError, load_interface_image, load_language_catalog};
pub mod orbit2d;
mod trajectory_host_rule;
pub mod universe;
pub use trajectory_host_rule::{TrajectoryView, trajectory_hosts};

use std::collections::HashMap;
use std::path::Path;

use image::{Rgba, RgbaImage};
use stkcraft_math::Vec3;
use stkcraft_scenario::{BodyId, Propagator, Scenario};
#[cfg(test)]
use stkcraft_scenario::{Boresight, SensorFov};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid render size")]
    Size,
}

pub use stkcraft_ephem::catalog::{BODIES, BodyCatalog, BodySpec};

/// Display-only style for a catalog body. Physical data comes from the ephem catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyStyle {
    pub texture: Option<&'static str>,
    pub color: [u8; 3],
}

pub const BODY_STYLES: &[(&str, BodyStyle)] = &[
    ("sun", BodyStyle { texture: Some("sun.jpg"), color: [255, 220, 120] }),
    ("mercury", BodyStyle { texture: Some("mercury.jpg"), color: [180, 170, 150] }),
    ("venus", BodyStyle { texture: Some("venus.jpg"), color: [230, 190, 120] }),
    ("earth", BodyStyle { texture: Some("earth.jpg"), color: [70, 120, 190] }),
    ("mars", BodyStyle { texture: Some("mars.jpg"), color: [210, 110, 80] }),
    ("jupiter", BodyStyle { texture: Some("jupiter.jpg"), color: [220, 180, 140] }),
    ("saturn", BodyStyle { texture: Some("saturn.jpg"), color: [220, 200, 150] }),
    ("uranus", BodyStyle { texture: Some("uranus.jpg"), color: [170, 220, 225] }),
    ("neptune", BodyStyle { texture: Some("neptune.jpg"), color: [90, 130, 220] }),
    ("pluto", BodyStyle { texture: None, color: [190, 170, 150] }),
    ("moon", BodyStyle { texture: Some("moon.jpg"), color: [190, 190, 198] }),
    ("phobos", BodyStyle { texture: None, color: [145, 130, 120] }),
    ("deimos", BodyStyle { texture: None, color: [155, 140, 125] }),
    ("io", BodyStyle { texture: None, color: [230, 210, 120] }),
    ("europa", BodyStyle { texture: None, color: [210, 200, 180] }),
    ("ganymede", BodyStyle { texture: None, color: [170, 160, 150] }),
    ("callisto", BodyStyle { texture: None, color: [120, 110, 105] }),
    ("mimas", BodyStyle { texture: None, color: [200, 200, 195] }),
    ("enceladus", BodyStyle { texture: None, color: [230, 230, 225] }),
    ("tethys", BodyStyle { texture: None, color: [200, 200, 195] }),
    ("dione", BodyStyle { texture: None, color: [190, 190, 185] }),
    ("rhea", BodyStyle { texture: None, color: [180, 180, 175] }),
    ("titan", BodyStyle { texture: None, color: [220, 160, 70] }),
    ("hyperion", BodyStyle { texture: None, color: [170, 160, 145] }),
    ("iapetus", BodyStyle { texture: None, color: [150, 140, 125] }),
    ("miranda", BodyStyle { texture: None, color: [170, 175, 180] }),
    ("ariel", BodyStyle { texture: None, color: [180, 185, 190] }),
    ("umbriel", BodyStyle { texture: None, color: [130, 135, 140] }),
    ("titania", BodyStyle { texture: None, color: [160, 160, 165] }),
    ("oberon", BodyStyle { texture: None, color: [145, 140, 140] }),
    ("triton", BodyStyle { texture: None, color: [190, 200, 210] }),
    ("charon", BodyStyle { texture: None, color: [170, 165, 160] }),
    ("amalthea", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("himalia", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("elara", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("pasiphae", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("sinope", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("lysithea", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("carme", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("ananke", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("leda", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("thebe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("adrastea", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("metis", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("callirrhoe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("themisto", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("megaclite", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("taygete", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("chaldene", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("harpalyke", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("kalyke", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("iocaste", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("erinome", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("isonoe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("praxidike", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("autonoe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("thyone", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("hermippe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("aitne", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("eurydome", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("euanthe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("euporie", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("orthosie", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("sponde", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("kale", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("pasithee", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("hegemone", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("mneme", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("aoede", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("thelxinoe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("arche", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("kallichore", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("helike", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("carpo", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("eukelade", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("cyllene", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("kore", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("herse", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("dia", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("eirene", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("philophrosyne", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("eupheme", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("phoebe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("janus", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("epimetheus", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("helene", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("telesto", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("calypso", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("atlas", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("prometheus", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("pandora", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("pan", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("ymir", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("paaliaq", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("tarvos", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("ijiraq", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("suttungr", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("kiviuq", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("mundilfari", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("albiorix", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("skathi", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("erriapus", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("siarnaq", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("thrymr", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("narvi", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("methone", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("pallene", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("polydeuces", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("daphnis", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("aegir", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("bebhionn", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("bergelmir", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("bestla", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("farbauti", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("fenrir", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("fornjot", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("hati", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("hyrrokkin", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("kari", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("loge", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("skoll", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("surtur", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("anthe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("jarnsaxa", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("greip", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("tarqeq", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("aegaeon", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("puck", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("sycorax", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("portia", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("juliet", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("cressida", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("rosalind", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("belinda", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("desdemona", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("cordelia", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("ophelia", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("bianca", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("caliban", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("stephano", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("trinculo", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("francisco", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("margaret", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("ferdinand", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("perdita", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("mab", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("cupid", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("nereid", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("naiad", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("thalassa", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("despina", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("galatea", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("larissa", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("proteus", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("halimede", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("psamathe", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("sao", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("laomedeia", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("neso", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("hippocamp", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("nix", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("hydra", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("kerberos", BodyStyle { texture: None, color: [170, 166, 158] }),
    ("styx", BodyStyle { texture: None, color: [170, 166, 158] }),
];

pub fn body_style(id: &str) -> Option<BodyStyle> {
    BODY_STYLES.iter().find(|(style_id, _)| *style_id == id).map(|(_, style)| *style)
}

/// Orbital camera: yaw around the polar axis, pitch above/below the equator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { yaw: 0.6, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 }
    }
}

/// Camera/view presets exposed by the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewPreset {
    Inertial,
    EarthFixed,
    TopDown,
}

impl ViewPreset {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inertial => "Inertial",
            Self::EarthFixed => "Earth-fixed",
            Self::TopDown => "Top-down",
        }
    }

    pub fn camera(self) -> Camera {
        match self {
            Self::Inertial => Camera { yaw: 0.6, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 },
            Self::EarthFixed => Camera { yaw: 0.0, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 },
            Self::TopDown => Camera { yaw: 0.0, pitch: 1.45, zoom: 1.1, pan_x: 0.0, pan_y: 0.0 },
        }
    }
}

impl Camera {
    /// Drag by a screen-space delta: horizontal changes yaw, vertical changes pitch.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.yaw = (self.yaw + dx * 0.008).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + dy * 0.008).clamp(-1.45, 1.45);
    }

    /// Exponential zoom: one wheel step is x1.4 / /1.4, clamped to [1e-4, 1e2].
    pub fn zoom_by(&mut self, amount: f32) {
        if !amount.is_finite() {
            return;
        }
        let steps = amount.clamp(-8.0, 8.0);
        let factor = 1.4_f32.powf(steps);
        self.zoom = (self.zoom * factor).clamp(1e-4, 1e2);
    }

    pub fn zoom_in(&mut self) {
        self.zoom_by(1.0);
    }

    pub fn zoom_out(&mut self) {
        self.zoom_by(-1.0);
    }

    /// Pan the projected scene in screen pixels.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.pan_x = (self.pan_x + dx).clamp(-4000.0, 4000.0);
        self.pan_y = (self.pan_y + dy).clamp(-4000.0, 4000.0);
    }

    pub fn preset(&mut self, preset: ViewPreset) {
        *self = preset.camera();
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub points: Vec<(f32, f32)>,
    pub color: [u8; 3],
    pub width: f32,
}

/// Most samples in an OEM ground track or 3D path, both ends included.
pub const MAX_OEM_TRACK_SAMPLES: usize = 2_001;
/// Smallest spacing between OEM track samples, in seconds.
pub const MIN_OEM_TRACK_STEP_SECONDS: f64 = 10.0;

/// Sample times (minutes from the scenario epoch, TAI) for drawing an OEM satellite: its whole
/// useable coverage clipped to the scenario span, evenly spaced, at least 10 s apart and at most
/// `MAX_OEM_TRACK_SAMPLES` samples including both ends. The track does not move with the current
/// time. Errors are classes: `invalid_coverage`, `no_overlap` or `time_range`.
/// DEBUG contract `render::oem_track_minutes`: coverage and scenario span (TAI seconds) in; sample
/// count and first and last minute out, or the error class. Names and paths are never recorded.
pub fn oem_track_minutes(scenario: &Scenario, source: &stkcraft_scenario::OemSource) -> Result<Vec<f64>, &'static str> {
    let result = oem_track_minutes_untraced(scenario, source);
    stkcraft_trace::function_result("render::oem_track_minutes", || {
        let times = result.as_ref().ok();
        stkcraft_trace::json!({
            "input": {"coverage_start_tai_s": source.coverage_start_tai.seconds, "coverage_stop_tai_s": source.coverage_stop_tai.seconds,
                "scenario_start_tai_s": scenario.start.parts().ok().map(|parts| parts.seconds),
                "scenario_stop_tai_s": scenario.stop.parts().ok().map(|parts| parts.seconds), "time_scale": "TAI"},
            "output": {"samples": times.map(Vec::len), "first_minutes": times.and_then(|times| times.first().copied()),
                "last_minutes": times.and_then(|times| times.last().copied())},
            "error_class": result.as_ref().err().copied(),
        })
    });
    result
}

fn oem_track_minutes_untraced(scenario: &Scenario, source: &stkcraft_scenario::OemSource) -> Result<Vec<f64>, &'static str> {
    let (start, stop) = source.coverage().map_err(|_| "invalid_coverage")?;
    if start >= stop {
        return Err("invalid_coverage");
    }
    let from = start.max(scenario.start);
    let to = stop.min(scenario.stop);
    if from > to {
        return Err("no_overlap");
    }
    let first = from.duration_since(scenario.epoch).map_err(|_| "time_range")?.seconds_f64() / 60.0;
    let last = to.duration_since(scenario.epoch).map_err(|_| "time_range")?.seconds_f64() / 60.0;
    let span_seconds = to.duration_since(from).map_err(|_| "time_range")?.seconds_f64();
    if !(first.is_finite() && last.is_finite() && span_seconds.is_finite()) {
        return Err("time_range");
    }
    if span_seconds <= 0.0 {
        return Ok(vec![first]);
    }
    let most = (MAX_OEM_TRACK_SAMPLES - 1) as f64;
    let step = (span_seconds / most).max(MIN_OEM_TRACK_STEP_SECONDS);
    // Finite and clamped to [1, 2000], so the conversion cannot truncate or overflow.
    let intervals = (span_seconds / step).floor().clamp(1.0, most) as usize;
    let mut times = Vec::with_capacity(intervals + 1);
    for index in 0..intervals {
        times.push(first + (last - first) * index as f64 / intervals as f64);
    }
    times.push(last);
    Ok(times)
}

/// Push one run of map points as lines, split where the track wraps across the map edge.
fn push_track_lines(scene: &mut Scene, run: &[(f32, f32)], color: [u8; 3], width: f32, map_width: f32) {
    let mut part = Vec::new();
    for point in run {
        if part.last().is_some_and(|previous: &(f32, f32)| (previous.0 - point.0).abs() > map_width * 0.5) {
            if part.len() > 1 {
                scene.lines.push(Line { points: std::mem::take(&mut part), color, width });
            } else {
                part.clear();
            }
        }
        part.push(*point);
    }
    if part.len() > 1 {
        scene.lines.push(Line { points: part, color, width });
    }
}

#[derive(Clone, Debug)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: [u8; 3],
}

/// A screen-space text label (satellite name, graticule tick). The UI draws it; the
/// PNG renderer ignores labels because it has no font stack.
#[derive(Clone, Debug)]
pub struct Label {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub color: [u8; 3],
}

/// RGBA raster attached to a scene rectangle for textured globes and backgrounds.
#[derive(Clone, Debug)]
pub struct SceneImage {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub image_width: u32,
    pub image_height: u32,
    pub rgba: Vec<u8>,
    pub background: bool,
}

/// Reasons for unavailable scene content, separate from localized presentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneNotice {
    IncompatibleAnalyticBody {
        body_id: &'static str,
        kernel_parent_id: &'static str,
    },
    /// A loaded SPK describes `kernel_body_id` (the body itself or an ancestor below Earth) but
    /// has no chain to Earth at this epoch; the body is hidden rather than drawn analytically.
    KernelStateUnavailable {
        body_id: &'static str,
        kernel_body_id: &'static str,
    },
}

impl SceneNotice {
    /// Fixed reason code for diagnostics and refusals.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::IncompatibleAnalyticBody { .. } => "incompatible_analytic_body",
            Self::KernelStateUnavailable { .. } => "kernel_state_unavailable",
        }
    }

    /// The hidden body and the kernel body that decided it (parent or uncovered ancestor).
    pub fn bodies(&self) -> (&'static str, &'static str) {
        match self {
            Self::IncompatibleAnalyticBody { body_id, kernel_parent_id } => (body_id, kernel_parent_id),
            Self::KernelStateUnavailable { body_id, kernel_body_id } => (body_id, kernel_body_id),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub lines: Vec<Line>,
    pub points: Vec<Point>,
    pub labels: Vec<Label>,
    /// Map and background rasters for the UI texture layer.
    pub images: Vec<SceneImage>,
    /// Human-readable status notes produced while building (e.g. unavailable ephemeris).
    pub notes: Vec<String>,
    /// Structured notices for consumers to localize and display without text matching.
    pub notices: Vec<SceneNotice>,
    /// An external resource is being fetched and the view needs another frame.
    pub resource_pending: bool,
    /// Catalog ids drawn from the analytic ephemeris beside kernel bodies, with the same meaning as
    /// `WorldSnapshot::analytic_body_ids`; consumers label them. The 2D map lists its terminator Sun.
    pub analytic_bodies: Vec<&'static str>,
    /// EOP policy class of the scenario a map was built from (`Scenario::eop_source`), copied from the
    /// world by the 2D orbit view; empty for a scene built without a scenario, which is never labelled.
    pub eop_source: &'static str,
}

/// Source class of the Sun a 2D map draws its terminator from, decided from the same engine scene
/// inputs and by the same rule as `WorldSnapshot::analytic_body_ids`: `kernel` when an SPK chain
/// places the Sun, `kernel_unavailable` when a loaded SPK describes it without a chain at this
/// epoch (the host resolver refuses it), `analytic` beside other kernel bodies (to be labelled),
/// and `analytic_only` when no kernel body is present (nothing to label).
fn map_sun_source(options: &SceneOptions) -> &'static str {
    if options.body_positions.contains_key("sun") {
        "kernel"
    } else if options.kernel_unavailable_bodies.contains("sun") {
        "kernel_unavailable"
    } else if options.body_positions.is_empty() {
        "analytic_only"
    } else {
        "analytic"
    }
}

#[derive(Clone, Debug)]
pub struct SceneOptions {
    pub selected: Option<String>,
    pub label_avoidance: bool,
    /// Requested host for a 2D map; absent means the Earth map.
    pub map_body: Option<String>,
    /// Exact ICRF body positions (geocentric km) supplied by an SPK-backed engine or UI.
    pub body_positions: HashMap<String, Vec3>,
    /// ET associated with the same engine snapshot and external LSK model.
    pub epoch_et: Option<f64>,
    /// Source-tagged SPK samples relative to each body's dynamical host.
    pub body_trajectories: Vec<stkcraft_ephem::trajectory::BodyTrajectories>,
    /// Periods computed by the mission resolver using the selected dynamics model.
    pub orbit_periods_minutes: HashMap<String, f64>,
    pub orbit_gm_sources: HashMap<String, stkcraft_scenario::GmBinding>,
    /// Catalog ids a loaded SPK describes but cannot place at this epoch (from the same engine
    /// snapshot as `body_positions`); they and their descendants below Earth are never analytic.
    pub kernel_unavailable_bodies: std::collections::BTreeSet<String>,
}

/// The one default: the same as `SceneOptions::new()` (label avoidance on), so options built with
/// `..Default::default()` and with `new()` cannot differ.
impl Default for SceneOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneOptions {
    pub fn new() -> Self {
        Self {
            selected: None,
            label_avoidance: true,
            map_body: None,
            body_positions: HashMap::new(),
            epoch_et: None,
            body_trajectories: Vec::new(),
            orbit_periods_minutes: HashMap::new(),
            orbit_gm_sources: HashMap::new(),
            kernel_unavailable_bodies: std::collections::BTreeSet::new(),
        }
    }

    /// Options from one scene-input snapshot. Presentation fields (`selected`, `map_body`) keep
    /// their defaults for the caller to set. DEBUG contract `render::scene_options_from_inputs`:
    /// position, kernel-unavailable, trajectory, period and GM source counts and whether ET is set.
    /// Body and object names are never recorded.
    pub fn from_inputs(inputs: stkcraft_scenario::SceneInputs) -> Self {
        let stkcraft_scenario::SceneInputs {
            body_positions,
            epoch_et,
            kernel_unavailable_bodies,
            body_trajectories,
            orbit_periods_minutes,
            orbit_gm_sources,
        } = inputs;
        let options =
            Self { body_positions, epoch_et, kernel_unavailable_bodies, body_trajectories, orbit_periods_minutes, orbit_gm_sources, ..Self::new() };
        stkcraft_trace::function_result("render::scene_options_from_inputs", || {
            stkcraft_trace::json!({"output": {"body_count": options.body_positions.len(),
                "kernel_unavailable_count": options.kernel_unavailable_bodies.len(), "trajectories": options.body_trajectories.len(),
                "periods": options.orbit_periods_minutes.len(), "gm_bindings": options.orbit_gm_sources.len(),
                "has_epoch_et": options.epoch_et.is_some()}})
        });
        options
    }

    /// Mark a catalog body as kernel-described without a state at this epoch.
    pub fn with_kernel_unavailable_body(mut self, id: impl Into<String>) -> Self {
        self.kernel_unavailable_bodies.insert(id.into());
        self
    }

    pub fn with_map_body(mut self, id: impl Into<String>) -> Self {
        self.map_body = Some(id.into());
        self
    }

    /// Replace a catalog body position with an exact SPK-derived geocentric ICRF position.
    pub fn with_body_position(mut self, id: impl Into<String>, position: Vec3) -> Self {
        self.body_positions.insert(id.into(), position);
        self
    }

    pub fn body_position(&self, id: &str) -> Option<Vec3> {
        self.body_positions.get(id).copied()
    }
}

/// Display frame requested by the UI. Earth-fixed ITRF rotates the object positions;
/// the remaining frames are reported as approximations until the M2 frame chain lands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayFrame {
    #[default]
    Icrf,
    J2000,
    Gcrf,
    Itrf,
    BodyFixed,
    Tod,
    Mod,
    Teme,
}

impl DisplayFrame {
    pub const ALL: [Self; 8] = [Self::Icrf, Self::J2000, Self::Gcrf, Self::Itrf, Self::BodyFixed, Self::Tod, Self::Mod, Self::Teme];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Icrf => "ICRF",
            Self::J2000 => "J2000",
            Self::Gcrf => "GCRF",
            Self::Itrf => "ITRF",
            Self::BodyFixed => "Body-fixed",
            Self::Tod => "TOD",
            Self::Mod => "MOD",
            Self::Teme => "TEME",
        }
    }

    pub const fn engine_code(self) -> &'static str {
        match self {
            Self::Icrf => "icrf",
            Self::J2000 => "j2000",
            Self::Gcrf => "gcrf",
            Self::Itrf => "itrf",
            Self::BodyFixed => "bodyfixed",
            Self::Tod => "tod",
            Self::Mod => "mod",
            Self::Teme => "teme",
        }
    }

    pub const fn is_earth_fixed(self) -> bool {
        matches!(self, Self::Itrf | Self::BodyFixed)
    }

    pub const fn is_central_body_fixed(self) -> bool {
        matches!(self, Self::Itrf | Self::BodyFixed)
    }
}

/// Central body requested by the UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CentralBody {
    #[default]
    Earth,
    Sun,
    Moon,
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
    Pluto,
    Phobos,
    Deimos,
    Io,
    Europa,
    Ganymede,
    Callisto,
    Mimas,
    Enceladus,
    Tethys,
    Dione,
    Rhea,
    Titan,
    Hyperion,
    Iapetus,
    Miranda,
    Ariel,
    Umbriel,
    Titania,
    Oberon,
    Triton,
    Charon,
}

impl CentralBody {
    pub const ALL: [Self; 32] = [
        Self::Earth,
        Self::Sun,
        Self::Moon,
        Self::Mercury,
        Self::Venus,
        Self::Mars,
        Self::Jupiter,
        Self::Saturn,
        Self::Uranus,
        Self::Neptune,
        Self::Pluto,
        Self::Phobos,
        Self::Deimos,
        Self::Io,
        Self::Europa,
        Self::Ganymede,
        Self::Callisto,
        Self::Mimas,
        Self::Enceladus,
        Self::Tethys,
        Self::Dione,
        Self::Rhea,
        Self::Titan,
        Self::Hyperion,
        Self::Iapetus,
        Self::Miranda,
        Self::Ariel,
        Self::Umbriel,
        Self::Titania,
        Self::Oberon,
        Self::Triton,
        Self::Charon,
    ];

    /// Display name of the typed body (`BodyId::name`). A const mapping: its callers trace it.
    pub const fn as_str(self) -> &'static str {
        self.typed_body().name()
    }

    /// Lowercase catalogue id of the typed body, resolved by NAIF id in the ephemeris catalogue.
    /// Every variant has a catalogue row (tested); a missing row gives "", which no catalogue
    /// lookup accepts. A pure identity mapping used every frame: its callers trace it.
    pub fn engine_code(self) -> &'static str {
        catalog_id_for_naif(self.typed_body().naif_id()).unwrap_or("")
    }

    pub fn body_id(self) -> &'static str {
        self.engine_code()
    }

    /// Typed body for this variant; the 32 variants mirror `BodyId::ALL` one to one.
    /// A const mapping: its callers trace it.
    pub const fn typed_body(self) -> BodyId {
        match self {
            Self::Earth => BodyId::Earth,
            Self::Sun => BodyId::Sun,
            Self::Moon => BodyId::Moon,
            Self::Mercury => BodyId::Mercury,
            Self::Venus => BodyId::Venus,
            Self::Mars => BodyId::Mars,
            Self::Jupiter => BodyId::Jupiter,
            Self::Saturn => BodyId::Saturn,
            Self::Uranus => BodyId::Uranus,
            Self::Neptune => BodyId::Neptune,
            Self::Pluto => BodyId::Pluto,
            Self::Phobos => BodyId::Phobos,
            Self::Deimos => BodyId::Deimos,
            Self::Io => BodyId::Io,
            Self::Europa => BodyId::Europa,
            Self::Ganymede => BodyId::Ganymede,
            Self::Callisto => BodyId::Callisto,
            Self::Mimas => BodyId::Mimas,
            Self::Enceladus => BodyId::Enceladus,
            Self::Tethys => BodyId::Tethys,
            Self::Dione => BodyId::Dione,
            Self::Rhea => BodyId::Rhea,
            Self::Titan => BodyId::Titan,
            Self::Hyperion => BodyId::Hyperion,
            Self::Iapetus => BodyId::Iapetus,
            Self::Miranda => BodyId::Miranda,
            Self::Ariel => BodyId::Ariel,
            Self::Umbriel => BodyId::Umbriel,
            Self::Titania => BodyId::Titania,
            Self::Oberon => BodyId::Oberon,
            Self::Triton => BodyId::Triton,
            Self::Charon => BodyId::Charon,
        }
    }

    /// Variant for a typed body. Total: every `BodyId` has a variant. A const mapping: its callers trace it.
    pub const fn from_body_id(body: BodyId) -> Self {
        match body {
            BodyId::Earth => Self::Earth,
            BodyId::Sun => Self::Sun,
            BodyId::Moon => Self::Moon,
            BodyId::Mercury => Self::Mercury,
            BodyId::Venus => Self::Venus,
            BodyId::Mars => Self::Mars,
            BodyId::Jupiter => Self::Jupiter,
            BodyId::Saturn => Self::Saturn,
            BodyId::Uranus => Self::Uranus,
            BodyId::Neptune => Self::Neptune,
            BodyId::Pluto => Self::Pluto,
            BodyId::Phobos => Self::Phobos,
            BodyId::Deimos => Self::Deimos,
            BodyId::Io => Self::Io,
            BodyId::Europa => Self::Europa,
            BodyId::Ganymede => Self::Ganymede,
            BodyId::Callisto => Self::Callisto,
            BodyId::Mimas => Self::Mimas,
            BodyId::Enceladus => Self::Enceladus,
            BodyId::Tethys => Self::Tethys,
            BodyId::Dione => Self::Dione,
            BodyId::Rhea => Self::Rhea,
            BodyId::Titan => Self::Titan,
            BodyId::Hyperion => Self::Hyperion,
            BodyId::Iapetus => Self::Iapetus,
            BodyId::Miranda => Self::Miranda,
            BodyId::Ariel => Self::Ariel,
            BodyId::Umbriel => Self::Umbriel,
            BodyId::Titania => Self::Titania,
            BodyId::Oberon => Self::Oberon,
            BodyId::Triton => Self::Triton,
            BodyId::Charon => Self::Charon,
        }
    }

    /// Variant for the engine's display central body, through its typed body.
    pub const fn from_scenario(body: stkcraft_scenario::CentralBody) -> Self {
        Self::from_body_id(body.body_id())
    }

    /// Variant for an exact, case-sensitive catalogue id (`--body`, `view.focus.<id>`).
    /// Catalogue-only bodies such as Phoebe have no variant and give `None`.
    /// DEBUG contract `render::CentralBody::from_id`: the resolved NAIF id or null; the input text
    /// is never recorded.
    pub fn from_id(id: &str) -> Option<Self> {
        let result = Self::from_id_untraced(id);
        stkcraft_trace::function_result(
            "render::CentralBody::from_id",
            || stkcraft_trace::json!({"output": {"naif_id": result.map(|body| body.typed_body().naif_id())}}),
        );
        result
    }

    fn from_id_untraced(id: &str) -> Option<Self> {
        let spec = BodyCatalog::get(id)?;
        BodyId::ALL.into_iter().find(|body| body.naif_id() == spec.naif_id).map(Self::from_body_id)
    }
}

/// Catalogue id for a NAIF id: an untraced scan of the ephemeris catalogue for per-frame getters.
fn catalog_id_for_naif(naif_id: i32) -> Option<&'static str> {
    BODIES.iter().find(|spec| spec.naif_id == naif_id).map(|spec| spec.id)
}

fn engine_frame(frame: DisplayFrame) -> stkcraft_frames::Frame {
    match frame {
        DisplayFrame::Icrf => stkcraft_frames::Frame::Icrf,
        DisplayFrame::J2000 => stkcraft_frames::Frame::J2000,
        DisplayFrame::Gcrf => stkcraft_frames::Frame::Gcrf,
        DisplayFrame::Itrf => stkcraft_frames::Frame::Itrf,
        DisplayFrame::BodyFixed => stkcraft_frames::Frame::Icrf,
        DisplayFrame::Tod => stkcraft_frames::Frame::Tod,
        DisplayFrame::Mod => stkcraft_frames::Frame::Mod,
        DisplayFrame::Teme => stkcraft_frames::Frame::Teme,
    }
}

fn scenario_eop(scenario: &Scenario) -> stkcraft_frames::Eop {
    scenario.eop.clone().unwrap_or_default()
}

/// Access windows to draw as a link between two objects (UI overlay).
#[derive(Clone, Debug, Default)]
pub struct AccessOverlay {
    pub from: String,
    pub to: String,
    pub windows: Vec<(f64, f64)>,
    pub color: [u8; 3],
}

impl AccessOverlay {
    pub fn active_at(&self, minutes: f64) -> bool {
        self.windows.iter().any(|(start, stop)| minutes >= *start && minutes <= *stop)
    }
}

/// Scenario-relative minutes to an exact TAI epoch with checked arithmetic.
fn time_at(scenario: &Scenario, minutes: f64) -> Result<stkcraft_time::Epoch, stkcraft_time::TimeError> {
    let result = stkcraft_time::TimeSpan::from_seconds_f64(minutes * 60.0).and_then(|span| scenario.epoch.checked_add(span));
    stkcraft_trace::function_result("render::time_at", || {
        stkcraft_trace::json!({
            "input": {"minutes_after_scenario_epoch": minutes, "scenario_epoch_tai": scenario.epoch.parts().ok(), "time_scale": "TAI"},
            "output": {"epoch_tai": result.as_ref().ok().and_then(|epoch| epoch.parts().ok())},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

fn enu_basis(lat_deg: f64, lon_deg: f64) -> (Vec3, Vec3, Vec3) {
    let lat = lat_deg.to_radians();
    let lon = lon_deg.to_radians();
    let east = Vec3::new(-lon.sin(), lon.cos(), 0.0);
    let north = Vec3::new(-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos());
    let up = Vec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    (east, north, up)
}

fn sensor_direction(lat_deg: f64, lon_deg: f64, az_deg: f64, el_deg: f64) -> Vec3 {
    let az = az_deg.to_radians();
    let el = el_deg.to_radians();
    let (east, north, up) = enu_basis(lat_deg, lon_deg);
    let direction = east * (az.sin() * el.cos()) + north * (az.cos() * el.cos()) + up * el.sin();
    direction.normalized().unwrap_or(up)
}

fn perpendicular_basis(direction: Vec3) -> (Vec3, Vec3) {
    let reference = if direction.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let Some(u) = direction.cross(reference).normalized() else {
        return (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
    };
    let v = direction.cross(u).normalized().unwrap_or(Vec3::new(0.0, 1.0, 0.0));
    (u, v)
}

fn sensor_fov_2d(
    scene: &mut Scene,
    sensor: &stkcraft_scenario::Sensor,
    minutes: f64,
    width: u32,
    height: u32,
    resolver: &stkcraft_scenario::StateResolver<'_>,
) {
    let origin = match map_object_position(&sensor.name, minutes, width, height, resolver) {
        Ok(value) => value,
        Err(error) => {
            scene.notes.push(format!("{}: {error}", sensor.name));
            return;
        }
    };
    scene.points.push(Point { x: origin.0, y: origin.1, radius: 2.5, color: sensor.color });
    scene.labels.push(Label { x: origin.0, y: origin.1, text: sensor.name.clone(), color: sensor.color });
    scene.notes.push(format!("{}: ground footprint unavailable", sensor.name));
}

fn ground_objects_2d(scene: &mut Scene, scenario: &Scenario, minutes: f64, width: u32, height: u32, resolver: &stkcraft_scenario::StateResolver<'_>) {
    for facility in &scenario.facilities {
        match map_object_position(&facility.name, minutes, width, height, resolver) {
            Ok((x, y)) => {
                scene.points.push(Point { x, y, radius: 4.0, color: facility.color });
                scene.labels.push(Label { x, y, text: facility.name.clone(), color: facility.color });
            }
            Err(error) => scene.notes.push(format!("{}: {error}", facility.name)),
        }
    }
    for target in &scenario.targets {
        match map_object_position(&target.name, minutes, width, height, resolver) {
            Ok((x, y)) => {
                scene.points.push(Point { x, y, radius: 3.5, color: target.color });
                scene.labels.push(Label { x, y, text: target.name.clone(), color: target.color });
            }
            Err(error) => scene.notes.push(format!("{}: {error}", target.name)),
        }
    }
    for sensor in &scenario.sensors {
        sensor_fov_2d(scene, sensor, minutes, width, height, resolver);
    }
}

/// Screen position of any object in the 2D map view.
fn map_geodetic(name: &str, minutes: f64, resolver: &stkcraft_scenario::StateResolver<'_>) -> Result<(f64, f64), stkcraft_scenario::ScenarioError> {
    let state = stkcraft_scenario::resolve_checked(resolver, name, stkcraft_frames::Frame::Ecef, minutes)?;
    if state.parent_body != BodyId::Earth {
        return Err(stkcraft_scenario::ScenarioError::InvalidValue(format!("{name}: Earth map requires an Earth host")));
    }
    let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(state.position);
    if !lat.is_finite() || !lon.is_finite() {
        return Err(stkcraft_scenario::ScenarioError::InvalidValue(format!("{name}: invalid map coordinates")));
    }
    Ok((lat, lon))
}

pub fn map_object_position(
    name: &str,
    minutes: f64,
    width: u32,
    height: u32,
    resolver: &stkcraft_scenario::StateResolver<'_>,
) -> Result<(f32, f32), stkcraft_scenario::ScenarioError> {
    let (lat, lon) = map_geodetic(name, minutes, resolver)?;
    Ok(map_position(lat, lon, width, height))
}

fn add_access_2d(scene: &mut Scene, minutes: f64, access: &AccessOverlay, width: u32, height: u32, resolver: &stkcraft_scenario::StateResolver<'_>) {
    if !access.active_at(minutes) {
        return;
    }
    let from = map_object_position(&access.from, minutes, width, height, resolver);
    let to = map_object_position(&access.to, minutes, width, height, resolver);
    let (Ok((fx, fy)), Ok((tx, ty))) = (from, to) else {
        scene.notes.push("access endpoints unavailable on Earth map".into());
        return;
    };
    scene.lines.push(Line { points: vec![(fx, fy), (tx, ty)], color: access.color, width: 2.0 });
    scene.points.push(Point { x: fx, y: fy, radius: 3.5, color: access.color });
    scene.points.push(Point { x: tx, y: ty, radius: 3.5, color: access.color });
    scene.labels.push(Label { x: 0.5 * (fx + tx) + 6.0, y: 0.5 * (fy + ty) - 6.0, text: "ACCESS".to_string(), color: access.color });
}

/// Build the 2D map plus an access link when the current time is inside an access window.
pub fn build_map_with_access(
    scenario: &Scenario,
    minutes: f64,
    width: u32,
    height: u32,
    access: Option<&AccessOverlay>,
    resolver: &stkcraft_scenario::StateResolver<'_>,
    hosts: &universe::HostPositionResolver<'_>,
) -> Scene {
    let mut scene = build_map(scenario, minutes, width, height, resolver, hosts);
    if let Some(access) = access {
        add_access_2d(&mut scene, minutes, access, width, height, resolver);
        add_access_timeline(&mut scene, access, minutes, width, height);
        layout_labels(&mut scene, width, height, None);
    }
    scene
}

#[cfg(test)]
fn label_box(label: &Label) -> (f32, f32, f32, f32) {
    let width = label.text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>() + 6.0;
    (label.x, label.y - 15.0, width, 18.0)
}

fn rects_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

/// Greedy label layout: selected object first, then adjacent slots. Labels are never dropped.
pub fn layout_labels(scene: &mut Scene, width: u32, height: u32, selected: Option<&str>) {
    layout_labels_with_context(scene, width, height, selected, None);
}

type LaidOutLabel = (f32, f32, (f32, f32, f32, f32));

fn label_priority(label: &Label, selected: Option<&str>) -> u8 {
    if selected.is_some_and(|name| label.text == name) {
        0
    } else if label.color == [148, 170, 190] || label.text.contains("(approx)") {
        2
    } else {
        1
    }
}

/// Group labels that share the same anchor, lay each group out vertically with leader lines,
/// then place groups greedily with collision checks. Avoids the Earth centre when supplied.
pub fn layout_labels_with_context(scene: &mut Scene, width: u32, height: u32, selected: Option<&str>, avoid: Option<(f32, f32, f32)>) {
    let mut groups: Vec<(f32, f32, Vec<usize>)> = Vec::new();
    for (index, label) in scene.labels.iter().enumerate() {
        if label.x <= -9_000.0 || label.y <= -9_000.0 {
            continue;
        }
        if let Some(group) = groups.iter_mut().find(|(x, y, _)| (label.x - *x).hypot(label.y - *y) <= 5.0) {
            group.2.push(index);
        } else {
            groups.push((label.x, label.y, vec![index]));
        }
    }
    groups.sort_by_key(|(_, _, indices)| indices.iter().map(|index| label_priority(&scene.labels[*index], selected)).min().unwrap_or(1));
    let mut placed: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (anchor_x, anchor_y, indices) in groups {
        let width_px = indices
            .iter()
            .map(|index| {
                scene.labels[*index].text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>() + 10.0
            })
            .fold(0.0_f32, f32::max);
        let count = indices.len() as f32;
        let start_y = anchor_y - (count - 1.0) * 10.0;
        let mut candidates: Vec<(f32, f32, f32, f32)> = Vec::new();
        let right_x = anchor_x + 9.0;
        let left_x = anchor_x - width_px - 9.0;
        for dy in [-60.0, -42.0, -24.0, -8.0, 0.0, 16.0, 32.0, 48.0, 64.0] {
            candidates.push((right_x, start_y + dy, width_px, 0.0));
            candidates.push((left_x, start_y + dy, width_px, 0.0));
            for dx in [-64.0, -32.0, 0.0, 32.0, 64.0] {
                candidates.push((anchor_x + dx - width_px * 0.5, anchor_y + dy, width_px, 0.0));
            }
        }
        let mut chosen: Option<Vec<LaidOutLabel>> = None;
        for (base_x, base_y, group_width, _) in candidates {
            let mut boxes = Vec::with_capacity(indices.len());
            let mut fits = true;
            for (offset, index) in indices.iter().enumerate() {
                let label = &scene.labels[*index];
                let label_width = label.text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>() + 10.0;
                let x = base_x.clamp(4.0, (width as f32 - group_width - 4.0).max(4.0));
                let y = (base_y + offset as f32 * 20.0).clamp(22.0, (height as f32 - 4.0).max(22.0));
                let rect = (x, y - 15.0, label_width, 18.0);
                if let Some((cx, cy, radius)) = avoid {
                    let center_x = rect.0 + rect.2 * 0.5;
                    let center_y = rect.1 + rect.3 * 0.5;
                    if (center_x - cx).hypot(center_y - cy) < radius {
                        fits = false;
                        break;
                    }
                }
                if placed.iter().any(|existing| rects_overlap(rect, *existing)) {
                    fits = false;
                    break;
                }
                boxes.push((x, y, rect));
            }
            if fits {
                chosen = Some(boxes);
                break;
            }
        }
        if let Some(boxes) = chosen {
            for (index, (x, y, rect)) in indices.iter().zip(boxes) {
                let label = &mut scene.labels[*index];
                let anchor = (label.x, label.y);
                label.x = x;
                label.y = y;
                placed.push(rect);
                let leader_distance = (x - anchor.0).hypot(y - anchor.1);
                if (10.0..=40.0).contains(&leader_distance) {
                    scene.lines.push(Line { points: vec![(anchor.0, anchor.1), (x, y - 7.0)], color: label.color, width: 0.7 });
                }
            }
        } else {
            // Low-priority labels that cannot fit are moved off-canvas rather than overlapping.
            for index in indices {
                scene.labels[index].x = -10_000.0;
                scene.labels[index].y = -10_000.0;
            }
        }
    }
    scene.labels.sort_by_key(|label| label_priority(label, selected));
}

const CITIES: &[(&str, f64, f64)] = &[
    ("Beijing", 39.90, 116.40),
    ("Shanghai", 31.23, 121.47),
    ("Tokyo", 35.68, 139.69),
    ("Singapore", 1.35, 103.82),
    ("London", 51.51, -0.13),
    ("New York", 40.71, -74.01),
    ("Sao Paulo", -23.55, -46.63),
    ("Sydney", -33.87, 151.21),
    ("Nairobi", -1.29, 36.82),
    ("Moscow", 55.76, 37.62),
];

fn add_cities_2d(scene: &mut Scene, width: u32, height: u32) {
    for (name, lat_deg, lon_deg) in CITIES {
        let (x, y) = map_position(lat_deg.to_radians(), lon_deg.to_radians(), width, height);
        scene.points.push(Point { x, y, radius: 1.8, color: [150, 172, 190] });
        scene.labels.push(Label { x: x + 4.0, y: y - 4.0, text: (*name).to_string(), color: [148, 170, 190] });
    }
}

fn add_access_timeline(scene: &mut Scene, access: &AccessOverlay, minutes: f64, width: u32, height: u32) {
    if access.windows.is_empty() {
        return;
    }
    let start = access.windows.iter().map(|(start, _)| *start).fold(f64::INFINITY, f64::min);
    let stop = access.windows.iter().map(|(_, stop)| *stop).fold(f64::NEG_INFINITY, f64::max);
    if !start.is_finite() || !stop.is_finite() || stop <= start {
        return;
    }
    let margin = 14.0_f32;
    let bar_y = height as f32 - 8.0;
    let span = (width as f32 - 2.0 * margin).max(1.0);
    scene.lines.push(Line { points: vec![(margin, bar_y), (margin + span, bar_y)], color: [40, 58, 76], width: 2.0 });
    for (window_start, window_stop) in &access.windows {
        let x0 = margin + ((*window_start - start) / (stop - start)).clamp(0.0, 1.0) as f32 * span;
        let x1 = margin + ((*window_stop - start) / (stop - start)).clamp(0.0, 1.0) as f32 * span;
        scene.lines.push(Line { points: vec![(x0, bar_y), (x1.max(x0 + 1.0), bar_y)], color: access.color, width: 5.0 });
    }
    let marker_x = margin + ((minutes - start) / (stop - start)).clamp(0.0, 1.0) as f32 * span;
    scene.lines.push(Line { points: vec![(marker_x, bar_y - 5.0), (marker_x, bar_y + 5.0)], color: [240, 245, 250], width: 1.0 });
    scene.labels.push(Label { x: margin, y: bar_y - 10.0, text: "ACCESS WINDOWS".to_string(), color: access.color });
}

/// Convert a latitude/longitude pair (radians) into equirectangular map pixels.
/// Letterboxed 2:1 equirectangular map viewport inside the canvas.
pub fn map_viewport(width: u32, height: u32) -> (f32, f32, f32, f32) {
    let w = f64::from(width);
    let h = f64::from(height);
    let (map_w, map_h) = if w > 2.0 * h { (2.0 * h, h) } else { (w, w * 0.5) };
    (((w - map_w) * 0.5) as f32, ((h - map_h) * 0.5) as f32, map_w as f32, map_h as f32)
}

pub fn map_position(lat: f64, lon: f64, width: u32, height: u32) -> (f32, f32) {
    let (ox, oy, map_w, map_h) = map_viewport(width, height);
    let x = ox + (lon / (2.0 * std::f64::consts::PI) + 0.5) as f32 * map_w;
    let y = oy + (0.5 - lat / std::f64::consts::PI) as f32 * map_h;
    (x, y)
}

/// Equirectangular Earth background for the 2D map, decoded once.
fn map_background(width: u32, height: u32) -> Result<SceneImage, textures::TextureError> {
    static MAP_RGBA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    if MAP_RGBA.get().is_none() {
        let image = textures::load_texture("earth.jpg")?;
        let resized = image::imageops::resize(&image, 1024, 512, image::imageops::FilterType::Triangle);
        let _ = MAP_RGBA.set(resized.into_raw());
    }
    let rgba = MAP_RGBA.get().ok_or_else(|| textures::TextureError::Unavailable("earth.jpg: map cache unavailable".into()))?;
    let (x, y, w, h) = map_viewport(width, height);
    Ok(SceneImage { x, y, width: w, height: h, image_width: 1024, image_height: 512, rgba: rgba.clone(), background: true })
}

pub fn build_map(
    scenario: &Scenario,
    minutes: f64,
    width: u32,
    height: u32,
    resolver: &stkcraft_scenario::StateResolver<'_>,
    hosts: &universe::HostPositionResolver<'_>,
) -> Scene {
    build_map_with_options(scenario, minutes, width, height, &SceneOptions::new(), resolver, hosts)
}

/// Build the 2D map with selection highlighting and label layout options.
pub fn build_map_with_options(
    scenario: &Scenario,
    minutes: f64,
    width: u32,
    height: u32,
    options: &SceneOptions,
    resolver: &stkcraft_scenario::StateResolver<'_>,
    hosts: &universe::HostPositionResolver<'_>,
) -> Scene {
    let mut scene = Scene::default();
    if let Some(body) = options.map_body.as_deref().filter(|body| !body.eq_ignore_ascii_case("earth")) {
        scene.notes.push(format!("{body}: 2D map unavailable"));
        return scene;
    }
    match map_background(width, height) {
        Ok(background) => scene.images.push(background),
        #[cfg(target_arch = "wasm32")]
        Err(textures::TextureError::Pending(name)) => {
            scene.resource_pending = true;
            scene.notes.push(format!("Loading resource: {name}"));
        }
        Err(error) => scene.notes.push(error.to_string()),
    }
    scene.eop_source = scenario.eop_source();
    let tai = time_at(scenario, minutes).ok();
    // DEBUG contract `render::map_sun`: scenario TAI epoch in; the Sun's source class, whether its
    // state resolved, whether the terminator was drawn and the EOP class (provided or the zero
    // default) out. No object names or paths are recorded.
    let sun_source = map_sun_source(options);
    let mut sun_failure_noted = false;
    let sun_state = hosts(BodyId::Sun, minutes);
    let sun_state_available = sun_state.is_ok();
    let sun_ecef = match sun_state {
        Ok(position) => match tai {
            Some(tai) => {
                match stkcraft_frames::transform(stkcraft_frames::Frame::Icrf, stkcraft_frames::Frame::Ecef, position, tai, &scenario_eop(scenario)) {
                    Ok(direction) => direction.normalized(),
                    Err(error) => {
                        // Keep the reason instead of the generic note below.
                        scene.notes.push(format!("Sun direction unavailable on Earth map: {error}"));
                        sun_failure_noted = true;
                        None
                    }
                }
            }
            None => None,
        },
        Err(error) => {
            scene.notes.push(format!("Sun state unavailable: {error}"));
            None
        }
    };
    let terminator_drawn = sun_ecef.is_some();
    if terminator_drawn && sun_source == "analytic" {
        scene.analytic_bodies.push("sun");
    }
    stkcraft_trace::function_result("render::map_sun", || {
        stkcraft_trace::json!({
            "input": {"epoch_tai": tai.and_then(|tai| tai.parts().ok()), "time_scale": "TAI"},
            "output": {"source": sun_source, "sun_state_available": sun_state_available, "terminator_drawn": terminator_drawn,
                "eop": scene.eop_source},
        })
    });
    if let Some(sun) = sun_ecef {
        let mut points: Vec<(f32, f32)> = Vec::new();
        for lon_deg in (0..=360).step_by(2) {
            let lon = f64::from(lon_deg).to_radians();
            if sun.z.abs() < 1e-6 {
                continue;
            }
            let lat = (-(sun.x * lon.cos() + sun.y * lon.sin()) / sun.z).atan();
            let point = map_position(lat, lon, width, height);
            if let Some(previous) = points.last().copied() {
                if (point.0 - previous.0).abs() > width as f32 * 0.5 {
                    scene.lines.push(Line { points, color: [96, 148, 96], width: 1.6 });
                    points = Vec::new();
                }
            }
            points.push(point);
        }
        if points.len() > 1 {
            scene.lines.push(Line { points, color: [96, 148, 96], width: 1.6 });
        }
    } else if !sun_failure_noted {
        scene.notes.push("Sun direction unavailable on Earth map".into());
    }
    for lon_deg in (0..360).step_by(15) {
        let (x, _) = map_position(0.0, f64::from(lon_deg).to_radians(), width, height);
        let (_, oy, _, mh) = map_viewport(width, height);
        let color = if lon_deg == 0 { [54, 132, 186] } else { [26, 42, 58] };
        scene.lines.push(Line { points: vec![(x, oy), (x, oy + mh)], color, width: if lon_deg == 0 { 1.4 } else { 1.0 } });
        if lon_deg % 60 == 0 {
            scene.labels.push(Label { x: x + 3.0, y: height as f32 - 4.0, text: format!("{lon_deg}E"), color: [90, 120, 145] });
        }
    }
    for lat_deg in (-75..=75).step_by(15) {
        let (_, y) = map_position(f64::from(lat_deg).to_radians(), 0.0, width, height);
        let (ox, _, mw, _) = map_viewport(width, height);
        let color = if lat_deg == 0 { [54, 132, 186] } else { [26, 42, 58] };
        scene.lines.push(Line { points: vec![(ox, y), (ox + mw, y)], color, width: if lat_deg == 0 { 1.4 } else { 1.0 } });
        if lat_deg % 30 == 0 {
            scene.labels.push(Label { x: 3.0, y, text: format!("{lat_deg}N"), color: [90, 120, 145] });
        }
    }
    for sat in &scenario.satellites {
        let selected = options.selected.as_deref() == Some(sat.name.as_str());
        let mut points = Vec::new();
        let mut oem_runs: Vec<Vec<(f32, f32)>> = Vec::new();
        let period = sat
            .orbit_source
            .tle()
            .map(|tle| tle.period_minutes())
            .or_else(|| options.orbit_periods_minutes.get(&sat.name).copied())
            .unwrap_or(f64::NAN);
        let samples = if sat.orbit_source.tle_model().is_some_and(|(propagator, _)| propagator == Propagator::Hpop) { 48 } else { 240 };
        if sat.orbit_source.spk_target().is_some() {
            scene.notes.push(format!("{}: SPK ground track unavailable", sat.name));
        } else if let Some(source) = sat.orbit_source.oem() {
            // A sampled ephemeris has no period: draw its whole coverage inside the scenario span and
            // break the line wherever no state exists (gaps between OEM segments).
            match oem_track_minutes(scenario, source) {
                Ok(times) => {
                    let mut run = Vec::new();
                    let (mut failed, mut first_error) = (0_usize, None);
                    for t in times {
                        match map_object_position(&sat.name, t, width, height, resolver) {
                            Ok(point) => {
                                run.push(point);
                                points.push(point);
                            }
                            Err(error) => {
                                failed += 1;
                                if first_error.is_none() {
                                    first_error = Some(error.to_string());
                                }
                                if !run.is_empty() {
                                    oem_runs.push(std::mem::take(&mut run));
                                }
                            }
                        }
                    }
                    if !run.is_empty() {
                        oem_runs.push(run);
                    }
                    if points.is_empty() {
                        scene.notes.push(format!("{}: OEM ground track unavailable: {}", sat.name, first_error.unwrap_or_default()));
                    } else if failed > 0 {
                        scene.notes.push(format!("{}: OEM ground track has gaps without data", sat.name));
                    }
                }
                Err("no_overlap") => scene.notes.push(format!("{}: OEM ground track outside the scenario time span", sat.name)),
                Err(class) => scene.notes.push(format!("{}: OEM ground track unavailable: {class}", sat.name)),
            }
        } else if period.is_finite() && period > 0.0 {
            for i in 0..=samples {
                let t = minutes + period * f64::from(i) / f64::from(samples);
                match map_object_position(&sat.name, t, width, height, resolver) {
                    Ok(point) => points.push(point),
                    Err(error) => {
                        points.clear();
                        scene.notes.push(format!("{}: ground track unavailable: {error}", sat.name));
                        break;
                    }
                }
            }
        } else {
            scene.notes.push(format!("{}: ground track unavailable; no verified orbit period", sat.name));
        }
        let color = if selected { [250, 248, 236] } else { sat.color };
        let line_width = if selected { 2.6 } else { 1.4 };
        let map_width = map_viewport(width, height).2;
        if sat.orbit_source.oem().is_some() {
            for run in &oem_runs {
                push_track_lines(&mut scene, run, color, line_width, map_width);
            }
        } else {
            push_track_lines(&mut scene, &points, color, line_width, map_width);
        }
        for (index, point) in points.iter().enumerate() {
            if index % 12 == 0 {
                scene.points.push(Point { x: point.0, y: point.1, radius: 1.3, color: [sat.color[0] / 2, sat.color[1] / 2, sat.color[2] / 2] });
            }
        }
        if let Some(first) = points.first().copied() {
            scene.points.push(Point { x: first.0, y: first.1, radius: 2.5, color: [120, 220, 140] });
        }
        if let Some(last) = points.last().copied() {
            scene.points.push(Point { x: last.0, y: last.1, radius: 2.5, color: [220, 130, 130] });
        }
        match map_object_position(&sat.name, minutes, width, height, resolver) {
            Ok((x, y)) => {
                scene.points.push(Point {
                    x,
                    y,
                    radius: if selected { 5.6 } else { 4.0 },
                    color: if selected { [250, 248, 236] } else { sat.color },
                });
                if selected {
                    scene.points.push(Point { x, y, radius: 8.0, color: [120, 190, 240] });
                }
                scene.labels.push(Label { x, y, text: sat.name.clone(), color: if selected { [250, 248, 236] } else { sat.color } });
            }
            Err(error) => scene.notes.push(format!("{}: {error}", sat.name)),
        }
    }
    ground_objects_2d(&mut scene, scenario, minutes, width, height, resolver);
    add_cities_2d(&mut scene, width, height);
    if options.label_avoidance {
        layout_labels(&mut scene, width, height, options.selected.as_deref());
    }
    scene
}

fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x as u32 >= img.width() || y as u32 >= img.height() {
        return;
    }
    let alpha = alpha.clamp(0.0, 1.0);
    let base = img.get_pixel(x as u32, y as u32).0;
    let blend = |old: u8, new: u8| ((f32::from(old) * (1.0 - alpha) + f32::from(new) * alpha).round()).clamp(0.0, 255.0) as u8;
    img.put_pixel(x as u32, y as u32, Rgba([blend(base[0], color[0]), blend(base[1], color[1]), blend(base[2], color[2]), 255]));
}

/// Rasterise the scene into a PNG. Lines are drawn with a simple DDA and clipped to the canvas.
/// Labels use a simple built-in bitmap glyph set; the UI draws text separately.
pub fn render_png(scene: &Scene, width: u32, height: u32, path: &Path) -> Result<(), RenderError> {
    if width == 0 || height == 0 {
        return Err(RenderError::Size);
    }
    let mut img = RgbaImage::from_pixel(width, height, Rgba([6, 10, 16, 255]));
    for image in scene.images.iter().filter(|image| image.background) {
        draw_scene_image(&mut img, image);
    }
    for image in scene.images.iter().filter(|image| !image.background) {
        draw_scene_image(&mut img, image);
    }
    for line in &scene.lines {
        for pair in line.points.windows(2) {
            if let [a, b] = pair {
                draw_line(&mut img, *a, *b, line.color, line.width);
            }
        }
    }
    for p in &scene.points {
        draw_dot(&mut img, p);
    }
    for label in &scene.labels {
        draw_label(&mut img, label);
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    img.save(path)?;
    Ok(())
}

fn draw_scene_image(img: &mut RgbaImage, image: &SceneImage) {
    if image.image_width == 0 || image.image_height == 0 || image.width <= 0.0 || image.height <= 0.0 {
        return;
    }
    let expected = image.rgba.len() as u32;
    if expected != image.image_width * image.image_height * 4 {
        return;
    }
    let x0 = image.x.floor().max(0.0) as u32;
    let y0 = image.y.floor().max(0.0) as u32;
    let x1 = (image.x + image.width).ceil().min(img.width() as f32).max(0.0) as u32;
    let y1 = (image.y + image.height).ceil().min(img.height() as f32).max(0.0) as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let u = ((x as f32 - image.x) / image.width).clamp(0.0, 0.999);
            let v = ((y as f32 - image.y) / image.height).clamp(0.0, 0.999);
            let tx = (u * image.image_width as f32) as u32;
            let ty = (v * image.image_height as f32) as u32;
            let index = ((ty * image.image_width + tx) * 4) as usize;
            let source = [image.rgba[index], image.rgba[index + 1], image.rgba[index + 2]];
            let alpha = image.rgba[index + 3];
            if alpha == 0 {
                continue;
            }
            let base = img.get_pixel(x, y).0;
            let a = f32::from(alpha) / 255.0;
            img.put_pixel(
                x,
                y,
                Rgba([
                    (f32::from(base[0]) * (1.0 - a) + f32::from(source[0]) * a) as u8,
                    (f32::from(base[1]) * (1.0 - a) + f32::from(source[1]) * a) as u8,
                    (f32::from(base[2]) * (1.0 - a) + f32::from(source[2]) * a) as u8,
                    255,
                ]),
            );
        }
    }
}

const LABEL_SCALE: u32 = 2;

fn glyph(character: char) -> [u8; 7] {
    match character {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        'a' => [0b00000, 0b00000, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111],
        'b' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b11110],
        'c' => [0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110],
        'd' => [0b00001, 0b00001, 0b01101, 0b10011, 0b10001, 0b10001, 0b01111],
        'e' => [0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110],
        'f' => [0b00110, 0b01001, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000],
        'g' => [0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'h' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
        'i' => [0b00100, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110],
        'j' => [0b00010, 0b00000, 0b00110, 0b00010, 0b00010, 0b10010, 0b01100],
        'k' => [0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010],
        'l' => [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'm' => [0b00000, 0b00000, 0b11010, 0b10101, 0b10101, 0b10101, 0b10101],
        'n' => [0b00000, 0b00000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
        'o' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
        'p' => [0b00000, 0b00000, 0b11110, 0b10001, 0b11110, 0b10000, 0b10000],
        'q' => [0b00000, 0b01101, 0b10011, 0b10001, 0b01111, 0b00001, 0b00001],
        'r' => [0b00000, 0b00000, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000],
        's' => [0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110],
        't' => [0b01000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01001, 0b00110],
        'u' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        'v' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'w' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10101, 0b10101, 0b01010],
        'x' => [0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001],
        'y' => [0b00000, 0b00000, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'z' => [0b00000, 0b00000, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0b00110, 0b00110],
        ':' => [0, 0b00110, 0b00110, 0, 0b00110, 0b00110, 0],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        ' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

/// Most characters `draw_label` draws in one PNG label.
const LABEL_MAX_CHARS: usize = 64;
/// Most characters of one note that `note_labels` reads, which bounds the wrapping work.
const NOTE_MAX_CHARS: usize = 4096;
/// Vertical distance between stacked PNG note lines: the 20 px label box plus a 2 px gap.
pub const NOTE_LINE_PITCH: f32 = 22.0;

/// Width in pixels of one glyph in a PNG label (`draw_label`): ASCII 12 px, other characters 18 px.
fn label_char_width(character: char) -> f32 {
    if character.is_ascii() { 12.0 } else { 18.0 }
}

/// Splits one note into PNG label lines no wider than `max_width` px and no longer than
/// `LABEL_MAX_CHARS`, breaking at whitespace and hard-breaking a word that is too long. Runs only
/// inside the traced `render::note_labels` boundary.
fn wrap_note(note: &str, max_width: f32) -> Vec<String> {
    let fits = |text: &str| text.chars().count() <= LABEL_MAX_CHARS && text.chars().map(label_char_width).sum::<f32>() <= max_width;
    let note: String = note.chars().take(NOTE_MAX_CHARS).collect();
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in note.split_whitespace() {
        let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if fits(&candidate) {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for character in word.chars() {
            line.push(character);
            if !fits(&line) {
                line.pop();
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(character);
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Note labels for an exported PNG, in its top-left corner. At most `limit` notes; each note is
/// wrapped (`wrap_note`) to the image width less 16 px and its lines are stacked `NOTE_LINE_PITCH`
/// apart from a first baseline at 24 px, so the 20 px label boxes of `draw_label` never overlap. A
/// line whose box would pass the image bottom, and everything after it, is dropped. DEBUG contract
/// `render::note_labels`: note count, image size (px) and limit in; notes drawn whole, lines,
/// notes dropped and whether drawing stopped at the bottom out. Note text is never recorded.
pub fn note_labels(notes: &[String], width: u32, height: u32, limit: usize, color: [u8; 3]) -> Vec<Label> {
    let max_width = (width as f32 - 16.0).max(18.0);
    let mut labels = Vec::new();
    let mut whole = 0usize;
    let mut cut = false;
    let mut y = 24.0_f32;
    'notes: for note in notes.iter().take(limit) {
        for line in wrap_note(note, max_width) {
            if y + 3.0 > height as f32 {
                cut = true;
                break 'notes;
            }
            labels.push(Label { x: 8.0, y, text: line, color });
            y += NOTE_LINE_PITCH;
        }
        whole += 1;
    }
    stkcraft_trace::function_result("render::note_labels", || {
        stkcraft_trace::json!({"input": {"notes": notes.len(), "width_px": width, "height_px": height, "limit": limit},
            "output": {"whole_notes": whole, "lines": labels.len(), "dropped_notes": notes.len().saturating_sub(whole), "cut_at_bottom": cut}})
    });
    labels
}

fn draw_label(img: &mut RgbaImage, label: &Label) {
    let text_width = label.text.chars().take(LABEL_MAX_CHARS).map(label_char_width).sum::<f32>();
    let left = label.x.round() as i32 - 3;
    let top = label.y.round() as i32 - 17;
    let emphasized = label.color == [250, 248, 236] || label.color == [255, 255, 255];
    let city = label.color == [148, 170, 190];
    let alpha = if city { 0.38 } else { 0.62 };
    for y in top..top + 20 {
        for x in left..left + text_width as i32 + 6 {
            blend_pixel(img, x, y, [4, 8, 14], alpha);
        }
    }
    if emphasized {
        for x in left..left + text_width as i32 + 6 {
            blend_pixel(img, x, top, [120, 190, 240], 0.9);
            blend_pixel(img, x, top + 19, [120, 190, 240], 0.9);
        }
    }
    let mut x = label.x.round() as i32;
    let y = label.y.round() as i32 - 15;
    for character in label.text.chars().take(LABEL_MAX_CHARS) {
        let pattern = glyph(character);
        for (row, bits) in pattern.iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) != 0 {
                    for dy in 0..LABEL_SCALE as i32 {
                        for dx in 0..LABEL_SCALE as i32 {
                            put(img, x + column * LABEL_SCALE as i32 + dx, y + row as i32 * LABEL_SCALE as i32 + dy, label.color);
                        }
                    }
                }
            }
        }
        x += 6 * LABEL_SCALE as i32;
    }
}

fn draw_dot(img: &mut RgbaImage, p: &Point) {
    let r = p.radius.max(1.0) as i32;
    let cx = p.x.round() as i32;
    let cy = p.y.round() as i32;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                put(img, cx + dx, cy + dy, [235, 245, 255]);
            }
        }
    }
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r && (dx.abs() == r || dy.abs() == r) {
                put(img, cx + dx, cy + dy, p.color);
            }
        }
    }
    for dy in -(r - 1)..=(r - 1) {
        for dx in -(r - 1)..=(r - 1) {
            if dx * dx + dy * dy <= (r - 1) * (r - 1) {
                put(img, cx + dx, cy + dy, p.color);
            }
        }
    }
}

fn draw_line(img: &mut RgbaImage, a: (f32, f32), b: (f32, f32), color: [u8; 3], width: f32) {
    let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) / 1.0).max(1.0) as i32;
    let w = (width.max(1.0) as i32) - 1;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = a.0 + (b.0 - a.0) * t;
        let y = a.1 + (b.1 - a.1) * t;
        for ox in -w..=w {
            for oy in -w..=w {
                put(img, x.round() as i32 + ox, y.round() as i32 + oy, color);
            }
        }
    }
}

fn put(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 3]) {
    if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
        img.put_pixel(x as u32, y as u32, Rgba([color[0], color[1], color[2], 255]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_map(scenario: &Scenario, minutes: f64, width: u32, height: u32) -> Scene {
        build_map(scenario, minutes, width, height, &|name, frame, t| scenario.object_state(name, frame, t), &|body, t| {
            scenario.body_origin_icrf(body, t)
        })
    }

    fn test_map_with_access(scenario: &Scenario, minutes: f64, width: u32, height: u32, access: Option<&AccessOverlay>) -> Scene {
        build_map_with_access(scenario, minutes, width, height, access, &|name, frame, t| scenario.object_state(name, frame, t), &|body, t| {
            scenario.body_origin_icrf(body, t)
        })
    }

    #[test]
    fn non_earth_map_never_displays_earth_data() {
        let scenario = Scenario::sample();
        let options = SceneOptions::new().with_map_body("mars");
        let scene = build_map_with_options(
            &scenario,
            0.0,
            800,
            400,
            &options,
            &|name, frame, time| scenario.object_state(name, frame, time),
            &|body, time| scenario.body_origin_icrf(body, time),
        );
        assert!(scene.images.is_empty());
        assert!(scene.lines.is_empty());
        assert!(scene.points.is_empty());
        assert!(scene.notes.iter().any(|note| note.contains("mars") && note.contains("unavailable")));
    }

    #[test]
    fn map_uses_selected_kernel_states_and_rejects_non_earth_hosts() {
        let mut scenario = Scenario::sample();
        scenario.satellites.truncate(1);
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        scenario.satellites[0].orbit_source = stkcraft_scenario::OrbitSource::Spk(-42);
        let name = scenario.satellites[0].name.clone();
        let resolve = |_: &str, frame, _: f64| {
            Ok(stkcraft_scenario::ObjectState {
                position: stkcraft_frames::geodetic_to_ecef(0.0, 0.0, 400.0),
                velocity: Vec3::ZERO,
                frame,
                parent_body: BodyId::Earth,
            })
        };
        let hosts = |body, t| scenario.body_origin_icrf(body, t);
        let scene = build_map_with_options(&scenario, 0.0, 800, 400, &SceneOptions::new(), &resolve, &hosts);
        let expected = map_position(0.0, 0.0, 800, 400);
        assert!(scene.labels.iter().any(|label| label.text == name));
        assert!(scene.points.iter().any(|point| (point.x - expected.0).abs() < 1e-3 && (point.y - expected.1).abs() < 1e-3));
        assert_eq!(map_object_position(&name, 0.0, 800, 400, &resolve).unwrap(), expected);
        let wrong_host = |name: &str, frame, t| {
            let mut state = resolve(name, frame, t)?;
            state.parent_body = BodyId::Mars;
            Ok(state)
        };
        let scene = build_map_with_options(&scenario, 0.0, 800, 400, &SceneOptions::new(), &wrong_host, &hosts);
        assert!(!scene.labels.iter().any(|label| label.text == name));
        assert!(scene.notes.iter().any(|note| note.contains("Earth")));
    }

    #[test]
    fn map_places_an_oem_satellite_but_notes_its_track_instead_of_fabricating_one() {
        let mut scenario = Scenario::sample();
        scenario.satellites.truncate(1);
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        scenario.satellites[0].orbit_source = stkcraft_scenario::OrbitSource::Oem(stkcraft_scenario::OemSource {
            path: "C:/data/sat.oem".into(),
            sha256: "ab".repeat(32),
            source_kind: stkcraft_scenario::OemSource::SOURCE_KIND.into(),
            coverage_start_tai: stkcraft_time::EpochParts { seconds: 0, nanoseconds: 0 },
            coverage_stop_tai: stkcraft_time::EpochParts { seconds: 3600, nanoseconds: 0 },
            segments: 1,
        });
        let name = scenario.satellites[0].name.clone();
        let resolve = |_: &str, frame, _: f64| {
            Ok(stkcraft_scenario::ObjectState {
                position: stkcraft_frames::geodetic_to_ecef(0.0, 0.0, 400.0),
                velocity: Vec3::ZERO,
                frame,
                parent_body: BodyId::Earth,
            })
        };
        let hosts = |body, t| scenario.body_origin_icrf(body, t);
        let scene = build_map_with_options(&scenario, 0.0, 800, 400, &SceneOptions::new(), &resolve, &hosts);
        let color = scenario.satellites[0].color;
        assert!(!scene.lines.iter().any(|line| line.color == color), "no ground track is drawn for a sampled ephemeris");
        assert!(scene.notes.iter().any(|note| note.contains(&name) && note.contains("OEM ground track")), "{:?}", scene.notes);
        assert!(scene.labels.iter().any(|label| label.text == name), "the satellite itself is still placed");
    }

    fn scenario_spanning(minutes: f64) -> Scenario {
        let mut scenario = Scenario::sample();
        scenario.start = scenario.epoch;
        scenario.stop = scenario.epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(minutes * 60.0).unwrap()).unwrap();
        scenario
    }

    fn oem_window(scenario: &Scenario, start_minutes: f64, stop_minutes: f64) -> stkcraft_scenario::OemSource {
        let at =
            |minutes: f64| scenario.epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(minutes * 60.0).unwrap()).unwrap().parts().unwrap();
        stkcraft_scenario::OemSource {
            path: "C:/data/sat.oem".into(),
            sha256: "ab".repeat(32),
            source_kind: stkcraft_scenario::OemSource::SOURCE_KIND.into(),
            coverage_start_tai: at(start_minutes),
            coverage_stop_tai: at(stop_minutes),
            segments: 2,
        }
    }

    #[test]
    fn oem_track_minutes_cover_the_overlap_with_a_bounded_step() {
        let scenario = scenario_spanning(120.0);
        let times = oem_track_minutes(&scenario, &oem_window(&scenario, 0.0, 60.0)).unwrap();
        assert_eq!(times.len(), 361, "one hour at the 10 s floor");
        assert_eq!(times[0], 0.0);
        assert!((times[360] - 60.0).abs() < 1e-9);
        assert!(times.windows(2).all(|pair| (pair[1] - pair[0] - 10.0 / 60.0).abs() < 1e-9));
        let clipped = oem_track_minutes(&scenario, &oem_window(&scenario, -30.0, 200.0)).unwrap();
        assert_eq!(clipped.first(), Some(&0.0), "clipped to the scenario start");
        assert!((clipped.last().unwrap() - 120.0).abs() < 1e-9, "clipped to the scenario stop");
        let long = scenario_spanning(14_400.0);
        let times = oem_track_minutes(&long, &oem_window(&long, 0.0, 14_400.0)).unwrap();
        assert_eq!(times.len(), MAX_OEM_TRACK_SAMPLES);
        assert!((times.last().unwrap() - 14_400.0).abs() < 1e-9);
        assert_eq!(oem_track_minutes(&scenario, &oem_window(&scenario, 130.0, 150.0)), Err("no_overlap"));
        let mut reversed = oem_window(&scenario, 10.0, 20.0);
        std::mem::swap(&mut reversed.coverage_start_tai, &mut reversed.coverage_stop_tai);
        assert_eq!(oem_track_minutes(&scenario, &reversed), Err("invalid_coverage"));
    }

    #[derive(Default)]
    struct OemTraceCapture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for OemTraceCapture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn oem_track_minutes_traces_counts_and_classes_but_never_paths() {
        let scenario = scenario_spanning(120.0);
        let sink = std::sync::Arc::new(OemTraceCapture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert!(oem_track_minutes(&scenario, &oem_window(&scenario, 0.0, 60.0)).is_ok());
        assert!(oem_track_minutes(&scenario, &oem_window(&scenario, 130.0, 150.0)).is_err());
        drop(guard);
        let records: Vec<_> = sink.0.lock().unwrap().iter().filter(|record| record["function"] == "render::oem_track_minutes").cloned().collect();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["output"]["samples"], 361);
        assert!(records[0]["error_class"].is_null());
        assert_eq!(records[1]["error_class"], "no_overlap");
        assert!(records.iter().all(|record| !record.to_string().contains("sat.oem")));
    }

    #[test]
    fn map_draws_the_oem_coverage_and_breaks_the_track_at_gaps() {
        let mut scenario = scenario_spanning(120.0);
        scenario.satellites.truncate(1);
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        scenario.satellites[0].orbit_source = stkcraft_scenario::OrbitSource::Oem(oem_window(&scenario, 0.0, 60.0));
        let name = scenario.satellites[0].name.clone();
        let color = scenario.satellites[0].color;
        let resolve = |_: &str, frame, t: f64| {
            if t > 20.0 && t < 30.0 {
                return Err(stkcraft_scenario::ScenarioError::InvalidValue("outside OEM coverage".into()));
            }
            Ok(stkcraft_scenario::ObjectState {
                position: stkcraft_frames::geodetic_to_ecef(0.0, t * 0.001, 400.0),
                velocity: Vec3::ZERO,
                frame,
                parent_body: BodyId::Earth,
            })
        };
        let hosts = |body, t| scenario.body_origin_icrf(body, t);
        let scene = build_map_with_options(&scenario, 0.0, 800, 400, &SceneOptions::new(), &resolve, &hosts);
        assert_eq!(scene.lines.iter().filter(|line| line.color == color).count(), 2, "one line before and one after the gap");
        assert!(scene.notes.iter().any(|note| note.contains(&name) && note.contains("gaps")), "{:?}", scene.notes);
        assert!(scene.labels.iter().any(|label| label.text == name));

        let none = |_: &str, _, _: f64| Err(stkcraft_scenario::ScenarioError::InvalidValue("OEM file unavailable".into()));
        let scene = build_map_with_options(&scenario, 0.0, 800, 400, &SceneOptions::new(), &none, &hosts);
        assert!(!scene.lines.iter().any(|line| line.color == color));
        assert!(scene.notes.iter().any(|note| note.contains(&name) && note.contains("OEM ground track unavailable")), "{:?}", scene.notes);
    }

    #[test]
    fn map_omits_incomplete_ground_tracks_and_fabricated_sensor_footprints() {
        let mut scenario = Scenario::sample();
        scenario.satellites.truncate(1);
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        let name = scenario.satellites[0].name.clone();
        scenario.add_sensor("SENSOR", &name, 20.0, 0.0, 0.0, None).unwrap();
        let resolve = |name: &str, frame, t: f64| {
            if name != "SENSOR" && t > 1.0 && t < 10.0 {
                return Err(stkcraft_scenario::ScenarioError::InvalidValue("sample missing".into()));
            }
            scenario.object_state(name, frame, t)
        };
        let hosts = |body, t| scenario.body_origin_icrf(body, t);
        let scene = build_map_with_options(&scenario, 0.0, 800, 400, &SceneOptions::new(), &resolve, &hosts);
        assert!(scene.labels.iter().any(|label| label.text == name));
        assert!(scene.labels.iter().any(|label| label.text == "SENSOR"));
        assert!(!scene.lines.iter().any(|line| line.color == scenario.satellites[0].color));
        assert!(scene.notes.iter().any(|note| note.contains("ground track unavailable")));
        assert!(scene.notes.iter().any(|note| note.contains("ground footprint unavailable")));
    }

    #[test]
    fn ground_track_does_not_connect_across_the_map_seam() {
        let mut scenario = Scenario::sample();
        scenario.satellites.truncate(1);
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        let resolver = |_: &str, frame, t: f64| {
            Ok(stkcraft_scenario::ObjectState {
                position: stkcraft_frames::geodetic_to_ecef(0.0, if t < 1.0 { 179.0_f64.to_radians() } else { -179.0_f64.to_radians() }, 400.0),
                velocity: Vec3::ZERO,
                frame,
                parent_body: BodyId::Earth,
            })
        };
        let hosts = |body, t| scenario.body_origin_icrf(body, t);
        let scene = build_map_with_options(&scenario, 0.0, 1600, 300, &SceneOptions::new(), &resolver, &hosts);
        let track: Vec<_> = scene.lines.iter().filter(|line| line.color == scenario.satellites[0].color).collect();
        assert!(!track.is_empty());
        for line in track {
            assert!(line.points.windows(2).all(|pair| (pair[0].0 - pair[1].0).abs() <= map_viewport(1600, 300).2 * 0.5));
        }
    }

    #[test]
    fn map_has_earth_background_image() {
        let scenario = Scenario::sample();
        let map = test_map(&scenario, 0.0, 800, 400);
        let background = map.images.iter().find(|image| image.background).expect("map background");
        assert_eq!((background.width, background.height), (800.0, 400.0));
        assert_eq!((background.image_width, background.image_height), (1024, 512));
        assert_eq!(background.rgba.len(), 1024 * 512 * 4);
    }

    #[test]
    fn map_has_graticule_and_ground_track() {
        let s = Scenario::sample();
        let scene = test_map(&s, 10.0, 800, 400);
        assert!(scene.lines.len() > 24);
        assert!(!scene.points.is_empty());
        assert!(scene.labels.len() > 10);
        let (x, y) = map_position(0.0, 0.0, 800, 400);
        assert!((x - 400.0).abs() < 0.5 && (y - 200.0).abs() < 0.5);
    }

    #[test]
    fn ground_objects_and_sensor_fov_render() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
        scenario.add_target("TARGET-1", 35.0, -120.0, 0.0, None).unwrap();
        scenario.add_sensor("STATION-SENSOR", "STATION", 30.0, 45.0, 10.0, None).unwrap();
        let map = test_map(&scenario, 0.0, 800, 400);
        assert!(map.points.len() >= scenario.total_objects());
        assert!(map.labels.len() >= scenario.total_objects());
        for name in ["STATION", "TARGET-1", "STATION-SENSOR", "ISS (ZARYA)"] {
            assert!(map_object_position(name, 0.0, 800, 400, &|name, frame, t| scenario.object_state(name, frame, t)).is_ok());
        }
    }

    #[test]
    fn cone_rect_and_tracking_sensor_fovs_render() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
        scenario.add_target("TGT", 30.0, -81.0, 0.0, None).unwrap();
        scenario
            .add_sensor_with_fov("CONE", "STATION", SensorFov::Cone { half_angle_deg: 30.0 }, Boresight::Fixed { az_deg: 45.0, el_deg: 10.0 }, None)
            .unwrap();
        scenario
            .add_sensor_with_fov(
                "RECT",
                "STATION",
                SensorFov::Rectangular { half_width_deg: 20.0, half_height_deg: 10.0 },
                Boresight::Tracking { target: "TGT".to_string() },
                None,
            )
            .unwrap();
        let map = test_map(&scenario, 0.0, 800, 400);
        assert!(map.labels.iter().any(|label| label.text == "CONE"));
        assert!(map.labels.iter().any(|label| label.text == "RECT"));
        assert!(map.lines.len() > 30);
    }

    #[test]
    fn access_link_is_drawn_inside_windows_only() {
        let scenario = Scenario::sample();
        let overlay =
            AccessOverlay { from: "ISS (ZARYA)".to_string(), to: "GPS BIIR-5".to_string(), windows: vec![(0.0, 10.0)], color: [110, 220, 255] };
        let map = test_map_with_access(&scenario, 5.0, 800, 400, Some(&overlay));
        assert!(map.labels.iter().any(|label| label.text == "ACCESS"));
        let inactive = test_map_with_access(&scenario, 20.0, 800, 400, Some(&overlay));
        assert!(!inactive.labels.iter().any(|label| label.text == "ACCESS"));
    }

    #[test]
    fn terminator_night_shading_and_map_ticks_exist() {
        let scenario = Scenario::sample();
        let map = test_map(&scenario, 0.0, 800, 400);
        assert!(map.lines.iter().any(|line| line.color == [96, 148, 96]));
        assert!(map.points.len() > scenario.satellites.len() * 2);
    }

    #[test]
    fn map_labels_do_not_overlap() {
        let scenario = Scenario::sample();
        let scene = test_map(&scenario, 0.0, 900, 450);
        let boxes: Vec<(f32, f32, f32, f32)> = scene.labels.iter().map(label_box).collect();
        for (index, left) in boxes.iter().enumerate() {
            for right in boxes.iter().skip(index + 1) {
                assert!(!rects_overlap(*left, *right), "map labels overlap: {:?} / {:?}", left, right);
            }
        }
    }

    #[test]
    fn camera_zoom_is_exponential_and_clamped() {
        let mut camera = Camera::default();
        camera.zoom_in();
        assert!((camera.zoom - 1.4).abs() < 1e-6);
        camera.zoom_out();
        assert!((camera.zoom - 1.0).abs() < 1e-6);
        camera.zoom_by(100.0);
        assert!(camera.zoom <= 1e2);
        camera.zoom_by(-100.0);
        assert!(camera.zoom >= 1e-4);
        camera.reset();
        assert_eq!(camera.zoom, 1.0);
    }

    #[test]
    fn map_cities_and_access_timeline_exist() {
        let scenario = Scenario::sample();
        let map = test_map(&scenario, 0.0, 900, 450);
        assert!(map.labels.iter().any(|label| label.text == "Beijing"));
        let overlay = AccessOverlay {
            from: "ISS (ZARYA)".to_string(),
            to: "GPS BIIR-5".to_string(),
            windows: vec![(0.0, 10.0), (20.0, 30.0)],
            color: [110, 220, 255],
        };
        let active = test_map_with_access(&scenario, 5.0, 900, 450, Some(&overlay));
        assert!(active.labels.iter().any(|label| label.text == "ACCESS WINDOWS"));
        assert!(active.lines.iter().any(|line| line.width >= 4.0));
    }

    #[test]
    fn unverified_procedural_body_images_are_not_used() {
        for id in ["pluto", "phobos", "deimos", "io", "europa", "titan", "triton", "charon"] {
            assert_eq!(body_style(id).unwrap().texture, None, "{id} must not use an invented surface map");
        }
    }

    #[test]
    fn body_catalog_and_available_ephemerides() {
        let planets = BodyCatalog::planets().count();
        assert_eq!(planets, 8, "eight major planets; Pluto is a dwarf planet");
        assert!(BodyCatalog::dwarf_planets().any(|body| body.id == "pluto"));
        assert!(BodyCatalog::satellites().count() >= 22);
        for required in ["sun", "earth", "jupiter", "saturn", "moon", "phobos", "io", "titan", "ariel", "triton", "charon"] {
            assert!(BodyCatalog::get(required).is_some(), "missing {required}");
        }
        let earth = BodyCatalog::get("earth").unwrap();
        assert!((earth.radius_km - 6378.137).abs() < 1e-9);
        let t = stkcraft_time::Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let moon = stkcraft_ephem::universe::position("moon", t).unwrap().position_km.norm();
        assert!((350_000.0..410_000.0).contains(&moon));
        let jupiter = stkcraft_ephem::universe::position("jupiter", t).unwrap().position_km.norm() / 149_597_870.7;
        assert!((3.8..6.5).contains(&jupiter));
        assert!(stkcraft_ephem::universe::position("phobos", t).is_err());
        assert_eq!(CentralBody::from_id("jupiter"), Some(CentralBody::Jupiter));
    }

    #[test]
    fn central_body_variants_map_one_to_one_onto_typed_bodies() {
        // UI-visible output pinned byte for byte; production derives it from the typed catalogue.
        let golden = [
            (CentralBody::Earth, "Earth", "earth"),
            (CentralBody::Sun, "Sun", "sun"),
            (CentralBody::Moon, "Moon", "moon"),
            (CentralBody::Mercury, "Mercury", "mercury"),
            (CentralBody::Venus, "Venus", "venus"),
            (CentralBody::Mars, "Mars", "mars"),
            (CentralBody::Jupiter, "Jupiter", "jupiter"),
            (CentralBody::Saturn, "Saturn", "saturn"),
            (CentralBody::Uranus, "Uranus", "uranus"),
            (CentralBody::Neptune, "Neptune", "neptune"),
            (CentralBody::Pluto, "Pluto", "pluto"),
            (CentralBody::Phobos, "Phobos", "phobos"),
            (CentralBody::Deimos, "Deimos", "deimos"),
            (CentralBody::Io, "Io", "io"),
            (CentralBody::Europa, "Europa", "europa"),
            (CentralBody::Ganymede, "Ganymede", "ganymede"),
            (CentralBody::Callisto, "Callisto", "callisto"),
            (CentralBody::Mimas, "Mimas", "mimas"),
            (CentralBody::Enceladus, "Enceladus", "enceladus"),
            (CentralBody::Tethys, "Tethys", "tethys"),
            (CentralBody::Dione, "Dione", "dione"),
            (CentralBody::Rhea, "Rhea", "rhea"),
            (CentralBody::Titan, "Titan", "titan"),
            (CentralBody::Hyperion, "Hyperion", "hyperion"),
            (CentralBody::Iapetus, "Iapetus", "iapetus"),
            (CentralBody::Miranda, "Miranda", "miranda"),
            (CentralBody::Ariel, "Ariel", "ariel"),
            (CentralBody::Umbriel, "Umbriel", "umbriel"),
            (CentralBody::Titania, "Titania", "titania"),
            (CentralBody::Oberon, "Oberon", "oberon"),
            (CentralBody::Triton, "Triton", "triton"),
            (CentralBody::Charon, "Charon", "charon"),
        ];
        assert_eq!(golden.len(), CentralBody::ALL.len());
        for (index, (central, title, lower)) in golden.into_iter().enumerate() {
            assert_eq!(CentralBody::ALL.get(index).copied(), Some(central), "UI order");
            assert_eq!(central.as_str(), title);
            assert_eq!(central.engine_code(), lower);
            assert_eq!(central.body_id(), lower);
            assert_eq!(central.as_str(), central.typed_body().name());
            assert_eq!(central.engine_code(), stkcraft_scenario::body_slug(central.typed_body()));
            assert_eq!(Some(central.engine_code()), central.typed_body().catalog_body().map(|spec| spec.id));
            assert_eq!(CentralBody::from_id(lower), Some(central));
        }
        for body in BodyId::ALL {
            let central = CentralBody::from_body_id(body);
            assert_eq!(central.typed_body(), body);
            assert!(!central.engine_code().is_empty(), "{body:?} has a catalogue row");
        }
        for display in stkcraft_scenario::CentralBody::ALL {
            let central = CentralBody::from_scenario(display);
            assert_eq!(central.typed_body(), display.body_id());
            assert_eq!(central.engine_code(), display.as_str());
        }
        let accepted = BodyCatalog::all().iter().filter(|spec| CentralBody::from_id(spec.id).is_some()).count();
        assert_eq!(accepted, 32, "only the 32 typed bodies are central bodies");
        for rejected in ["phoebe", "amalthea", "Earth", "EARTH", " earth", "earth ", ""] {
            assert_eq!(CentralBody::from_id(rejected), None, "{rejected:?}");
        }
        assert_eq!(catalog_id_for_naif(i32::MIN), None);
    }

    #[derive(Default)]
    struct CentralTrace(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for CentralTrace {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn central_body_parse_trace_records_only_the_resolved_naif_id() {
        let sink = std::sync::Arc::new(CentralTrace::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert_eq!(CentralBody::from_id("titan"), Some(CentralBody::Titan));
        assert_eq!(CentralBody::from_id("Secret Moon Name"), None);
        drop(guard);
        let records = sink.0.lock().unwrap();
        let traced: Vec<_> = records.iter().filter(|record| record["function"] == "render::CentralBody::from_id").collect();
        assert_eq!(traced.len(), 2);
        assert_eq!(traced[0]["output"]["naif_id"], 606);
        assert!(traced[1]["output"]["naif_id"].is_null());
        for record in &traced {
            let text = record.to_string();
            assert!(!text.contains("titan") && !text.contains("Secret"), "input text in trace: {text}");
        }
    }

    #[test]
    fn catalog_contains_full_named_satellite_set() {
        assert!(BodyCatalog::all().len() >= 150, "catalog only has {}", BodyCatalog::all().len());
        assert!(BodyCatalog::satellites().count() >= 140);
        for required in ["amalthea", "himalia", "phoebe", "janus", "puck", "proteus", "nereid", "nix", "hydra", "styx"] {
            let body = BodyCatalog::get(required).unwrap_or_else(|| panic!("missing {required}"));
            assert!(body.parent.is_some());
            assert!(body.naif_id > 0);
        }
        let mut ids: Vec<&str> = BodyCatalog::all().iter().map(|body| body.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), BodyCatalog::all().len(), "catalog ids must be unique");
        let major = BodyCatalog::get("amalthea").unwrap();
        assert_eq!(major.ephemeris_status(), "unavailable");
        let unknown = BodyCatalog::get("leda").unwrap();
        assert_eq!(unknown.ephemeris_status(), "unavailable");
        assert_eq!(BodyCatalog::get("earth").unwrap().ephemeris_status(), "analytic");
        assert!(BodyCatalog::get("jupiter").unwrap().is_planet());
        assert!(BodyCatalog::get("pluto").unwrap().is_dwarf_planet());
    }

    #[test]
    fn body_styles_reference_only_existing_external_textures() {
        assert_eq!(BODY_STYLES.len(), BODIES.len());
        for (id, style) in BODY_STYLES {
            let spec = BodyCatalog::get(id).unwrap_or_else(|| panic!("style id {id} has no physical row"));
            assert_eq!(spec.id, *id);
            if let Some(texture) = style.texture {
                assert_eq!(texture, format!("{id}.jpg"), "texture key changed for {id}");
                assert!(textures::NAMES.contains(&texture), "no external resource for {id}");
            }
            assert!(style.color.iter().any(|channel| *channel > 0));
        }
        assert_eq!(body_style("earth").map(|style| style.color), Some([70, 120, 190]));
        assert_eq!(body_style("titan").and_then(|style| style.texture), None);
        assert_eq!(body_style("styx").and_then(|style| style.texture), None);
        assert!(body_style("not-a-body").is_none());
    }

    const GAP_NOTE: &str = "SECRET-SAT: invalid value: SECRET-SAT: no OEM data between segments from 2026-11-08T01:00:00.000Z to \
                            2026-11-08T01:20:00.000Z (OEM coverage 2026-11-08T00:00:00.000Z to 2026-11-08T03:00:00.000Z)";

    /// Exported notes wrap inside the image, keep every word (both gap ends), stack without their
    /// 20 px boxes overlapping, respect the cap and stop before the bottom.
    #[test]
    fn export_notes_wrap_stack_and_stop_at_the_bottom() {
        let color = [235, 185, 95];
        let gap = vec![GAP_NOTE.to_string()];
        let joined = |labels: &[Label]| labels.iter().map(|label| label.text.as_str()).collect::<Vec<_>>().join(" ");
        let lines = note_labels(&gap, 640, 480, 4, color);
        assert!(lines.len() >= 3, "{lines:?}");
        assert_eq!(joined(&lines), GAP_NOTE, "no text lost");
        for label in &lines {
            let width: f32 = label.text.chars().map(label_char_width).sum();
            assert!(label.x + width <= 632.0 && label.text.chars().count() <= LABEL_MAX_CHARS, "{label:?}");
            assert!(label.y - 17.0 >= 0.0, "{label:?}");
        }
        for pair in lines.windows(2) {
            assert!(pair[1].y - pair[0].y >= 21.0, "label boxes overlap: {lines:?}");
        }
        let wide = note_labels(&gap, 2000, 480, 4, color);
        assert!(wide.iter().all(|label| label.text.chars().count() <= LABEL_MAX_CHARS), "{wide:?}");
        assert_eq!(joined(&wide), GAP_NOTE);
        let six: Vec<String> = ["one", "two", "three", "four", "five", "six"].iter().map(|note| note.to_string()).collect();
        assert_eq!(note_labels(&six, 640, 480, 4, color).len(), 4);
        let short = note_labels(&gap, 640, 60, 4, color);
        assert!(!short.is_empty() && short.len() < lines.len(), "{short:?}");
        assert!(short.iter().all(|label| label.y + 3.0 <= 60.0), "{short:?}");
        // Rows 27-28 lie between the first two label boxes and stay the canvas background.
        let scene = Scene { labels: note_labels(&gap, 640, 200, 4, color), ..Default::default() };
        let dir = std::env::temp_dir().join(format!("stkcraft-note-labels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.png");
        render_png(&scene, 640, 200, &path).unwrap();
        let image = image::open(&path).unwrap().to_rgba8();
        for row in [27, 28] {
            assert_eq!(image.get_pixel(20, row).0, [6, 10, 16, 255], "row {row} between the first two notes");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_note_trace_records_counts_but_never_text() {
        let sink = std::sync::Arc::new(OemTraceCapture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let notes: Vec<String> = [GAP_NOTE, "two", "three", "four", "five", "six"].iter().map(|note| note.to_string()).collect();
        let _ = note_labels(&notes, 640, 480, 4, [235, 185, 95]);
        let _ = note_labels(&notes, 640, 60, 4, [235, 185, 95]);
        drop(guard);
        let records: Vec<_> = sink.0.lock().unwrap().iter().filter(|record| record["function"] == "render::note_labels").cloned().collect();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["input"]["notes"], 6);
        assert_eq!(records[0]["output"]["whole_notes"], 4);
        assert_eq!(records[0]["output"]["dropped_notes"], 2);
        assert_eq!(records[0]["output"]["cut_at_bottom"], false);
        assert_eq!(records[1]["output"]["cut_at_bottom"], true);
        assert!(records.iter().all(|record| !record.to_string().contains("SECRET")), "{records:?}");
    }

    #[test]
    fn render_png_writes_a_png() {
        let s = Scenario::sample();
        let scene = test_map(&s, 0.0, 320, 200);
        let dir = std::env::temp_dir().join("stkcraft-render-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scene.png");
        render_png(&scene, 320, 200, &path).unwrap();
        let image = image::open(&path).unwrap();
        assert_eq!(image.width(), 320);
        assert_eq!(image.height(), 200);
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod map_sun_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[derive(Default)]
    struct MapTrace(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for MapTrace {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    const TERMINATOR: [u8; 3] = [96, 148, 96];

    fn map(scenario: &Scenario, options: &SceneOptions, sun_fails: bool) -> Scene {
        let hosts = |body: BodyId, t: f64| {
            if sun_fails && body == BodyId::Sun {
                return Err(stkcraft_scenario::ScenarioError::InvalidValue("no kernel chain".into()));
            }
            scenario.body_origin_icrf(body, t)
        };
        build_map_with_options(scenario, 0.0, 800, 400, options, &|name, frame, t| scenario.object_state(name, frame, t), &hosts)
    }

    fn terminator(scene: &Scene) -> bool {
        scene.lines.iter().any(|line| line.color == TERMINATOR)
    }

    #[test]
    fn map_labels_an_analytic_sun_only_beside_kernel_bodies() {
        let mut scenario = Scenario::sample();
        scenario.eop = None;
        let kernel_earth_moon =
            SceneOptions::new().with_body_position("earth", Vec3::ZERO).with_body_position("moon", Vec3::new(384_400.0, 0.0, 0.0));
        let sink = std::sync::Arc::new(MapTrace::default());
        let guard = stkcraft_trace::install(sink.clone());
        let analytic = map(&scenario, &kernel_earth_moon, false);
        let kernel = map(&scenario, &kernel_earth_moon.clone().with_body_position("sun", Vec3::new(1.5e8, 0.0, 0.0)), false);
        scenario.eop = Some(Default::default());
        let all_analytic = map(&scenario, &SceneOptions::new(), false);
        let unavailable = map(&scenario, &kernel_earth_moon.clone().with_kernel_unavailable_body("sun"), true);
        drop(guard);
        assert!(terminator(&analytic) && terminator(&kernel) && terminator(&all_analytic), "terminator drawn from a resolved Sun");
        assert_eq!(analytic.analytic_bodies, vec!["sun"], "analytic Sun beside kernel Earth and Moon is listed");
        assert!(kernel.analytic_bodies.is_empty(), "a kernel Sun is not analytic");
        assert!(all_analytic.analytic_bodies.is_empty(), "without kernel bodies nothing is labelled");
        assert!(!terminator(&unavailable) && unavailable.analytic_bodies.is_empty());
        assert!(unavailable.notes.iter().any(|note| note.contains("Sun state unavailable")), "{:?}", unavailable.notes);
        let records: Vec<_> = sink.0.lock().unwrap().iter().filter(|record| record["function"] == "render::map_sun").cloned().collect();
        assert_eq!(records.len(), 4, "{records:?}");
        let sources: Vec<String> = records.iter().map(|record| record["output"]["source"].as_str().unwrap().to_string()).collect();
        assert_eq!(sources, ["analytic", "kernel", "analytic_only", "kernel_unavailable"]);
        let drawn: Vec<bool> = records.iter().map(|record| record["output"]["terminator_drawn"].as_bool().unwrap()).collect();
        assert_eq!(drawn, [true, true, true, false]);
        assert_eq!(records[3]["output"]["sun_state_available"], false);
        assert_eq!(records[0]["output"]["eop"], "zero_default");
        assert_eq!(records[2]["output"]["eop"], "provided");
        assert_eq!(analytic.eop_source, "zero_default", "the scene names the class it was built with");
        assert_eq!(all_analytic.eop_source, "provided");
        let mut moon = SceneOptions::new();
        moon.map_body = Some("moon".into());
        assert_eq!(map(&scenario, &moon, false).eop_source, "", "an unavailable map is no Earth-rotation result");
        assert_eq!(Scene::default().eop_source, "");
        assert_eq!(records[0]["input"]["time_scale"], "TAI");
        for record in &records {
            let text = record.to_string();
            assert!(!text.contains("ISS") && !text.contains("GPS") && !text.contains("no kernel chain"), "name or error text in trace: {text}");
        }
    }
}

#[cfg(test)]
mod scene_options_from_inputs_tests {
    use super::*;

    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn default_equals_new_and_from_inputs_keeps_every_input() {
        let default = SceneOptions::default();
        assert!(default.label_avoidance, "one default, with label avoidance on");
        assert_eq!(format!("{default:?}"), format!("{:?}", SceneOptions::new()));
        let binding = stkcraft_scenario::GmBinding {
            dynamical_convention: stkcraft_scenario::DynamicalConvention::GeocentricTtScaled,
            naif_id: 399,
            path: "earth.tpc".into(),
            sha256: "0".repeat(64),
            variable: "BODY399_GM".into(),
            gm_bits: format!("{:016x}", 4000.0_f64.to_bits()),
            source_kind: "user-supplied".into(),
        };
        let trajectories = stkcraft_ephem::trajectory::BodyTrajectories {
            host_id: "earth".into(),
            epoch_et: 12.5,
            trajectories: Vec::new(),
            unavailable: Vec::new(),
        };
        let inputs = stkcraft_scenario::SceneInputs {
            body_positions: [("moon".to_string(), Vec3::new(1.0, 2.0, 3.0))].into(),
            epoch_et: Some(12.5),
            kernel_unavailable_bodies: ["titan".to_string()].into(),
            body_trajectories: vec![trajectories],
            orbit_periods_minutes: [("SAT-A".to_string(), 92.5)].into(),
            orbit_gm_sources: [("SAT-A".to_string(), binding)].into(),
        };
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let options = SceneOptions::from_inputs(inputs.clone());
        drop(guard);
        assert_eq!(options.body_positions, inputs.body_positions);
        assert_eq!(options.epoch_et, inputs.epoch_et);
        assert_eq!(options.kernel_unavailable_bodies, inputs.kernel_unavailable_bodies);
        assert_eq!(options.body_trajectories, inputs.body_trajectories);
        assert_eq!(options.orbit_periods_minutes, inputs.orbit_periods_minutes);
        assert_eq!(options.orbit_gm_sources, inputs.orbit_gm_sources);
        assert!(options.label_avoidance && options.selected.is_none() && options.map_body.is_none());
        let records = sink.0.lock().unwrap();
        let traced: Vec<_> = records.iter().filter(|record| record["function"] == "render::scene_options_from_inputs").collect();
        assert_eq!(traced.len(), 1, "{traced:?}");
        let output = &traced[0]["output"];
        for key in ["body_count", "kernel_unavailable_count", "trajectories", "periods", "gm_bindings"] {
            assert_eq!(output[key], 1, "{key}: {output}");
        }
        assert_eq!(output["has_epoch_et"], true);
        let text = traced[0].to_string();
        assert!(!text.contains("moon") && !text.contains("titan") && !text.contains("SAT-A") && !text.contains("earth.tpc"), "{text}");
    }
}
