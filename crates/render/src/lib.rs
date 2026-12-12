//! Two-dimensional map primitives and PNG export, independent of the UI toolkit.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod textures;
#[cfg(not(target_arch = "wasm32"))]
pub use textures::load_kernel_catalog;
pub use textures::{TextureError as ResourceError, load_interface_image, load_language_catalog};
pub mod orbit2d;
pub mod universe;

use std::collections::HashMap;
use std::path::Path;

use image::{Rgba, RgbaImage};
use stkcraft_math::Vec3;
use stkcraft_scenario::{BodyId, Propagator, Scenario};
#[cfg(test)]
use stkcraft_scenario::{Boresight, SensorFov};
use stkcraft_time::TaiSeconds;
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
    let __trace = stkcraft_trace::begin("render::body_style", || stkcraft_trace::json!({"id_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| BODY_STYLES.iter().find(|(style_id, _)| *style_id == id).map(|(_, style)| *style))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some(v) => stkcraft_trace::json!({"found":true,"rgb":v.color,"texture":v.texture}),
            None => stkcraft_trace::json!({"found":false}),
        }
    });
    __result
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
        let __trace = stkcraft_trace::begin("render::Camera::default", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { yaw: 0.6, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"yaw":value.yaw,"pitch":value.pitch,"zoom":value.zoom,"pan_x":value.pan_x,"pan_y":value.pan_y})
        });
        __result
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
        let __trace = stkcraft_trace::begin("render::ViewPreset::camera", || stkcraft_trace::json!({"preset":self.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::Inertial => Camera { yaw: 0.6, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 },
            Self::EarthFixed => Camera { yaw: 0.0, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 },
            Self::TopDown => Camera { yaw: 0.0, pitch: 1.45, zoom: 1.1, pan_x: 0.0, pan_y: 0.0 },
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"yaw":value.yaw,"pitch":value.pitch,"zoom":value.zoom,"pan_x":value.pan_x,"pan_y":value.pan_y})
        });
        __result
    }
}

impl Camera {
    /// Drag by a screen-space delta: horizontal changes yaw, vertical changes pitch.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        let __trace = stkcraft_trace::begin(
            "render::Camera::drag",
            || stkcraft_trace::json!({"dx":stkcraft_trace::number(f64::from(dx)),"dy":stkcraft_trace::number(f64::from(dy)),"yaw":self.yaw,"pitch":self.pitch,"zoom":self.zoom,"pan_x":self.pan_x,"pan_y":self.pan_y}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !dx.is_finite() || !dy.is_finite() {
                return;
            }
            self.yaw = (self.yaw + dx * 0.008).rem_euclid(std::f32::consts::TAU);
            self.pitch = (self.pitch + dy * 0.008).clamp(-1.45, 1.45);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"yaw":self.yaw,"pitch":self.pitch,"zoom":self.zoom,"pan_x":self.pan_x,"pan_y":self.pan_y})
        });
        __result
    }

    /// Exponential zoom: one wheel step is x1.4 / /1.4, clamped to [1e-4, 1e2].
    pub fn zoom_by(&mut self, amount: f32) {
        let __trace = stkcraft_trace::begin(
            "render::Camera::zoom_by",
            || stkcraft_trace::json!({"amount":stkcraft_trace::number(f64::from(amount)),"zoom":self.zoom}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !amount.is_finite() {
                return;
            }
            let steps = amount.clamp(-8.0, 8.0);
            let factor = 1.4_f32.powf(steps);
            self.zoom = (self.zoom * factor).clamp(1e-4, 1e2);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"zoom":self.zoom})
        });
        __result
    }

    pub fn zoom_in(&mut self) {
        let __trace = stkcraft_trace::begin("render::Camera::zoom_in", || stkcraft_trace::json!({"zoom":self.zoom}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.zoom_by(1.0);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"zoom":self.zoom})
        });
        __result
    }

    pub fn zoom_out(&mut self) {
        let __trace = stkcraft_trace::begin("render::Camera::zoom_out", || stkcraft_trace::json!({"zoom":self.zoom}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.zoom_by(-1.0);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"zoom":self.zoom})
        });
        __result
    }

    /// Pan the projected scene in screen pixels.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        let __trace = stkcraft_trace::begin(
            "render::Camera::pan_by",
            || stkcraft_trace::json!({"dx":stkcraft_trace::number(f64::from(dx)),"dy":stkcraft_trace::number(f64::from(dy)),"pan_x":self.pan_x,"pan_y":self.pan_y}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !dx.is_finite() || !dy.is_finite() {
                return;
            }
            self.pan_x = (self.pan_x + dx).clamp(-4000.0, 4000.0);
            self.pan_y = (self.pan_y + dy).clamp(-4000.0, 4000.0);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"pan_x":self.pan_x,"pan_y":self.pan_y})
        });
        __result
    }

    pub fn preset(&mut self, preset: ViewPreset) {
        let __trace = stkcraft_trace::begin(
            "render::Camera::preset",
            || stkcraft_trace::json!({"preset":preset.as_str(),"yaw":self.yaw,"pitch":self.pitch,"zoom":self.zoom,"pan_x":self.pan_x,"pan_y":self.pan_y}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            *self = preset.camera();
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"yaw":self.yaw,"pitch":self.pitch,"zoom":self.zoom,"pan_x":self.pan_x,"pan_y":self.pan_y})
        });
        __result
    }

    pub fn reset(&mut self) {
        let __trace = stkcraft_trace::begin(
            "render::Camera::reset",
            || stkcraft_trace::json!({"yaw":self.yaw,"pitch":self.pitch,"zoom":self.zoom,"pan_x":self.pan_x,"pan_y":self.pan_y}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            *self = Self::default();
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"yaw":self.yaw,"pitch":self.pitch,"zoom":self.zoom,"pan_x":self.pan_x,"pan_y":self.pan_y})
        });
        __result
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub points: Vec<(f32, f32)>,
    pub color: [u8; 3],
    pub width: f32,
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
    IncompatibleAnalyticBody { body_id: &'static str, kernel_parent_id: &'static str },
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
}

#[derive(Clone, Debug, Default)]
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
}

impl SceneOptions {
    pub fn new() -> Self {
        let __trace = stkcraft_trace::begin("render::SceneOptions::new", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            selected: None,
            label_avoidance: true,
            map_body: None,
            body_positions: HashMap::new(),
            epoch_et: None,
            body_trajectories: Vec::new(),
            orbit_periods_minutes: HashMap::new(),
            orbit_gm_sources: HashMap::new(),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"label_avoidance":value.label_avoidance,"positions":value.body_positions.len()})
        });
        __result
    }

    pub fn with_map_body(mut self, id: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin(
            "render::SceneOptions::with_map_body",
            || stkcraft_trace::json!({"id_redacted":true,"positions":self.body_positions.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.map_body = Some(id.into());
            self
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"map_body_present":value.map_body.is_some(),"positions":value.body_positions.len()})
        });
        __result
    }

    /// Replace a catalog body position with an exact SPK-derived geocentric ICRF position.
    pub fn with_body_position(mut self, id: impl Into<String>, position: Vec3) -> Self {
        let __trace = stkcraft_trace::begin(
            "render::SceneOptions::with_body_position",
            || stkcraft_trace::json!({"id_redacted":true,"position_km":[position.x,position.y,position.z],"positions":self.body_positions.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.body_positions.insert(id.into(), position);
            self
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"positions":value.body_positions.len()})
        });
        __result
    }

    pub fn body_position(&self, id: &str) -> Option<Vec3> {
        let __trace = stkcraft_trace::begin("render::SceneOptions::body_position", || stkcraft_trace::json!({"id_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.body_positions.get(id).copied())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Some(v) => stkcraft_trace::json!({"present":true,"position_km":[v.x,v.y,v.z]}),
                None => stkcraft_trace::json!({"present":false}),
            }
        });
        __result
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

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Earth => "Earth",
            Self::Sun => "Sun",
            Self::Moon => "Moon",
            Self::Mercury => "Mercury",
            Self::Venus => "Venus",
            Self::Mars => "Mars",
            Self::Jupiter => "Jupiter",
            Self::Saturn => "Saturn",
            Self::Uranus => "Uranus",
            Self::Neptune => "Neptune",
            Self::Pluto => "Pluto",
            Self::Phobos => "Phobos",
            Self::Deimos => "Deimos",
            Self::Io => "Io",
            Self::Europa => "Europa",
            Self::Ganymede => "Ganymede",
            Self::Callisto => "Callisto",
            Self::Mimas => "Mimas",
            Self::Enceladus => "Enceladus",
            Self::Tethys => "Tethys",
            Self::Dione => "Dione",
            Self::Rhea => "Rhea",
            Self::Titan => "Titan",
            Self::Hyperion => "Hyperion",
            Self::Iapetus => "Iapetus",
            Self::Miranda => "Miranda",
            Self::Ariel => "Ariel",
            Self::Umbriel => "Umbriel",
            Self::Titania => "Titania",
            Self::Oberon => "Oberon",
            Self::Triton => "Triton",
            Self::Charon => "Charon",
        }
    }

    pub const fn engine_code(self) -> &'static str {
        match self {
            Self::Earth => "earth",
            Self::Sun => "sun",
            Self::Moon => "moon",
            Self::Mercury => "mercury",
            Self::Venus => "venus",
            Self::Mars => "mars",
            Self::Jupiter => "jupiter",
            Self::Saturn => "saturn",
            Self::Uranus => "uranus",
            Self::Neptune => "neptune",
            Self::Pluto => "pluto",
            Self::Phobos => "phobos",
            Self::Deimos => "deimos",
            Self::Io => "io",
            Self::Europa => "europa",
            Self::Ganymede => "ganymede",
            Self::Callisto => "callisto",
            Self::Mimas => "mimas",
            Self::Enceladus => "enceladus",
            Self::Tethys => "tethys",
            Self::Dione => "dione",
            Self::Rhea => "rhea",
            Self::Titan => "titan",
            Self::Hyperion => "hyperion",
            Self::Iapetus => "iapetus",
            Self::Miranda => "miranda",
            Self::Ariel => "ariel",
            Self::Umbriel => "umbriel",
            Self::Titania => "titania",
            Self::Oberon => "oberon",
            Self::Triton => "triton",
            Self::Charon => "charon",
        }
    }

    pub const fn body_id(self) -> &'static str {
        self.engine_code()
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let __trace = stkcraft_trace::begin("render::CentralBody::from_id", || stkcraft_trace::json!({"id_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match id {
            "earth" => Some(Self::Earth),
            "sun" => Some(Self::Sun),
            "moon" => Some(Self::Moon),
            "mercury" => Some(Self::Mercury),
            "venus" => Some(Self::Venus),
            "mars" => Some(Self::Mars),
            "jupiter" => Some(Self::Jupiter),
            "saturn" => Some(Self::Saturn),
            "uranus" => Some(Self::Uranus),
            "neptune" => Some(Self::Neptune),
            "pluto" => Some(Self::Pluto),
            "phobos" => Some(Self::Phobos),
            "deimos" => Some(Self::Deimos),
            "io" => Some(Self::Io),
            "europa" => Some(Self::Europa),
            "ganymede" => Some(Self::Ganymede),
            "callisto" => Some(Self::Callisto),
            "mimas" => Some(Self::Mimas),
            "enceladus" => Some(Self::Enceladus),
            "tethys" => Some(Self::Tethys),
            "dione" => Some(Self::Dione),
            "rhea" => Some(Self::Rhea),
            "titan" => Some(Self::Titan),
            "hyperion" => Some(Self::Hyperion),
            "iapetus" => Some(Self::Iapetus),
            "miranda" => Some(Self::Miranda),
            "ariel" => Some(Self::Ariel),
            "umbriel" => Some(Self::Umbriel),
            "titania" => Some(Self::Titania),
            "oberon" => Some(Self::Oberon),
            "triton" => Some(Self::Triton),
            "charon" => Some(Self::Charon),
            _ => None,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"body":value.map(|v|format!("{:?}",v))})
        });
        __result
    }
}

fn engine_frame(frame: DisplayFrame) -> stkcraft_frames::Frame {
    stkcraft_trace::function(
        "render::engine_frame",
        || stkcraft_trace::json!({"display_frame":format!("{:?}",frame)}),
        || match frame {
            DisplayFrame::Icrf => stkcraft_frames::Frame::Icrf,
            DisplayFrame::J2000 => stkcraft_frames::Frame::J2000,
            DisplayFrame::Gcrf => stkcraft_frames::Frame::Gcrf,
            DisplayFrame::Itrf => stkcraft_frames::Frame::Itrf,
            DisplayFrame::BodyFixed => stkcraft_frames::Frame::Icrf,
            DisplayFrame::Tod => stkcraft_frames::Frame::Tod,
            DisplayFrame::Mod => stkcraft_frames::Frame::Mod,
            DisplayFrame::Teme => stkcraft_frames::Frame::Teme,
        },
        |value| stkcraft_trace::json!({"frame":value.as_str()}),
    )
}

fn scenario_eop(scenario: &Scenario) -> stkcraft_frames::Eop {
    stkcraft_trace::function(
        "render::scenario_eop",
        || stkcraft_trace::json!({"eop_present":scenario.eop.is_some()}),
        || scenario.eop.clone().unwrap_or_default(),
        |value| stkcraft_trace::json!({"ut1_minus_utc_s":value.ut1_minus_utc_s,"xp_arcsec":value.xp_arcsec,"yp_arcsec":value.yp_arcsec}),
    )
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
        stkcraft_trace::function(
            "render::active_at",
            || stkcraft_trace::json!({"minutes":stkcraft_trace::number(minutes),"windows":self.windows.iter().take(64).collect::<Vec<_>>(),"truncated":self.windows.len()>64}),
            || self.windows.iter().any(|(start, stop)| minutes >= *start && minutes <= *stop),
            |value| stkcraft_trace::json!({"active":value}),
        )
    }
}

fn time_at(scenario: &Scenario, minutes: f64) -> TaiSeconds {
    stkcraft_trace::function(
        "render::time_at",
        || stkcraft_trace::json!({"minutes":stkcraft_trace::number(minutes),"epoch_tai_seconds":scenario.epoch.tai_seconds_f64()}),
        || TaiSeconds(scenario.epoch.tai_seconds_f64() + minutes * 60.0),
        |value| stkcraft_trace::json!({"tai_seconds":stkcraft_trace::number(value.0)}),
    )
}

fn enu_basis(lat_deg: f64, lon_deg: f64) -> (Vec3, Vec3, Vec3) {
    stkcraft_trace::function(
        "render::enu_basis",
        || stkcraft_trace::json!({"lat_deg":stkcraft_trace::number(lat_deg),"lon_deg":stkcraft_trace::number(lon_deg)}),
        || {
            let lat = lat_deg.to_radians();
            let lon = lon_deg.to_radians();
            let east = Vec3::new(-lon.sin(), lon.cos(), 0.0);
            let north = Vec3::new(-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos());
            let up = Vec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
            (east, north, up)
        },
        |value| stkcraft_trace::json!({"east":[value.0.x,value.0.y,value.0.z],"north":[value.1.x,value.1.y,value.1.z],"up":[value.2.x,value.2.y,value.2.z]}),
    )
}

fn sensor_direction(lat_deg: f64, lon_deg: f64, az_deg: f64, el_deg: f64) -> Vec3 {
    stkcraft_trace::function(
        "render::sensor_direction",
        || stkcraft_trace::json!({"lat_deg":stkcraft_trace::number(lat_deg),"lon_deg":stkcraft_trace::number(lon_deg),"az_deg":stkcraft_trace::number(az_deg),"el_deg":stkcraft_trace::number(el_deg)}),
        || {
            let az = az_deg.to_radians();
            let el = el_deg.to_radians();
            let (east, north, up) = enu_basis(lat_deg, lon_deg);
            let direction = east * (az.sin() * el.cos()) + north * (az.cos() * el.cos()) + up * el.sin();
            direction.normalized().unwrap_or(up)
        },
        |value| stkcraft_trace::json!({"direction":[value.x,value.y,value.z]}),
    )
}

fn perpendicular_basis(direction: Vec3) -> (Vec3, Vec3) {
    stkcraft_trace::function(
        "render::perpendicular_basis",
        || stkcraft_trace::json!({"direction":[direction.x,direction.y,direction.z]}),
        || {
            let reference = if direction.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
            let Some(u) = direction.cross(reference).normalized() else {
                return (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
            };
            let v = direction.cross(u).normalized().unwrap_or(Vec3::new(0.0, 1.0, 0.0));
            (u, v)
        },
        |value| stkcraft_trace::json!({"u":[value.0.x,value.0.y,value.0.z],"v":[value.1.x,value.1.y,value.1.z]}),
    )
}

fn sensor_fov_2d(
    scene: &mut Scene,
    sensor: &stkcraft_scenario::Sensor,
    minutes: f64,
    width: u32,
    height: u32,
    resolver: &stkcraft_scenario::StateResolver<'_>,
) {
    let __trace = stkcraft_trace::begin(
        "render::lib::sensor_fov_2d",
        || stkcraft_trace::json!({"name_redacted":true,"minutes":minutes,"width":width,"height":height}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"lines":scene.lines.len(),"points":scene.points.len(),"labels":scene.labels.len(),"notices":scene.notices.len()})
    });
    __result
}

fn ground_objects_2d(scene: &mut Scene, scenario: &Scenario, minutes: f64, width: u32, height: u32, resolver: &stkcraft_scenario::StateResolver<'_>) {
    let __trace = stkcraft_trace::begin(
        "render::lib::ground_objects_2d",
        || stkcraft_trace::json!({"facilities":scenario.facilities.len(),"targets":scenario.targets.len(),"sensors":scenario.sensors.len(),"minutes":minutes,"width":width,"height":height}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"lines":scene.lines.len(),"points":scene.points.len(),"labels":scene.labels.len(),"notices":scene.notices.len()})
    });
    __result
}

/// Screen position of any object in the 2D map view.
fn map_geodetic(name: &str, minutes: f64, resolver: &stkcraft_scenario::StateResolver<'_>) -> Result<(f64, f64), stkcraft_scenario::ScenarioError> {
    stkcraft_trace::function(
        "render::map_geodetic",
        || stkcraft_trace::json!({"name_redacted":true,"minutes":stkcraft_trace::number(minutes)}),
        || {
            let state = stkcraft_scenario::resolve_checked(resolver, name, stkcraft_frames::Frame::Ecef, minutes)?;
            if state.parent_body != BodyId::Earth {
                return Err(stkcraft_scenario::ScenarioError::InvalidValue(format!("{name}: Earth map requires an Earth host")));
            }
            let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(state.position);
            if !lat.is_finite() || !lon.is_finite() {
                return Err(stkcraft_scenario::ScenarioError::InvalidValue(format!("{name}: invalid map coordinates")));
            }
            Ok((lat, lon))
        },
        |value| match value {
            Ok((lat, lon)) => stkcraft_trace::json!({"status":"ok","latitude_rad":lat,"longitude_rad":lon}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
}

pub fn map_object_position(
    name: &str,
    minutes: f64,
    width: u32,
    height: u32,
    resolver: &stkcraft_scenario::StateResolver<'_>,
) -> Result<(f32, f32), stkcraft_scenario::ScenarioError> {
    stkcraft_trace::function(
        "render::map_object_position",
        || stkcraft_trace::json!({"name_redacted":true,"minutes":stkcraft_trace::number(minutes),"width":width,"height":height}),
        || {
            let (lat, lon) = map_geodetic(name, minutes, resolver)?;
            Ok(map_position(lat, lon, width, height))
        },
        |value| match value {
            Ok((x, y)) => stkcraft_trace::json!({"status":"ok","screen_x":x,"screen_y":y}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        },
    )
}

fn add_access_2d(scene: &mut Scene, minutes: f64, access: &AccessOverlay, width: u32, height: u32, resolver: &stkcraft_scenario::StateResolver<'_>) {
    let __trace = stkcraft_trace::begin(
        "render::lib::add_access_2d",
        || stkcraft_trace::json!({"minutes":minutes,"width":width,"height":height,"windows":access.windows.len(),"names_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"lines":scene.lines.len(),"points":scene.points.len(),"labels":scene.labels.len(),"notices":scene.notices.len()})
    });
    __result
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
    let __trace = stkcraft_trace::begin(
        "render::lib::build_map_with_access",
        || stkcraft_trace::json!({"objects":scenario.total_objects(),"minutes":minutes,"width":width,"height":height,"access_present":access.is_some()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut scene = build_map(scenario, minutes, width, height, resolver, hosts);
        if let Some(access) = access {
            add_access_2d(&mut scene, minutes, access, width, height, resolver);
            add_access_timeline(&mut scene, access, minutes, width, height);
            layout_labels(&mut scene, width, height, None);
        }
        scene
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"lines":value.lines.len(),"points":value.points.len(),"labels":value.labels.len(),"images":value.images.len(),"notices":value.notices.len(),"resource_pending":value.resource_pending})
    });
    __result
}

#[cfg(test)]
fn label_box(label: &Label) -> (f32, f32, f32, f32) {
    let __trace = stkcraft_trace::begin("render::lib::label_box", || stkcraft_trace::json!({"x":label.x,"y":label.y,"text_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let width = label.text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>() + 6.0;
        (label.x, label.y - 15.0, width, 18.0)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"box":value})
    });
    __result
}

fn rects_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    stkcraft_trace::function(
        "render::rects_overlap",
        || stkcraft_trace::json!({"first":a,"second":b}),
        || a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1,
        |value| stkcraft_trace::json!({"overlap":value}),
    )
}

/// Greedy label layout: selected object first, then adjacent slots. Labels are never dropped.
pub fn layout_labels(scene: &mut Scene, width: u32, height: u32, selected: Option<&str>) {
    let __trace = stkcraft_trace::begin(
        "render::lib::layout_labels",
        || stkcraft_trace::json!({"width":width,"height":height,"labels":scene.labels.len(),"selected_redacted":selected.is_some()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        layout_labels_with_context(scene, width, height, selected, None);
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"lines":scene.lines.len(),"points":scene.points.len(),"labels":scene.labels.len(),"notices":scene.notices.len()})
    });
    __result
}

type LaidOutLabel = (f32, f32, (f32, f32, f32, f32));

fn label_priority(label: &Label, selected: Option<&str>) -> u8 {
    let __trace =
        stkcraft_trace::begin("render::lib::label_priority", || stkcraft_trace::json!({"selected_redacted":selected.is_some(),"text_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if selected.is_some_and(|name| label.text == name) {
            0
        } else if label.color == [148, 170, 190] || label.text.contains("(approx)") {
            2
        } else {
            1
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"priority":value})
    });
    __result
}

/// Group labels that share the same anchor, lay each group out vertically with leader lines,
/// then place groups greedily with collision checks. Avoids the Earth centre when supplied.
pub fn layout_labels_with_context(scene: &mut Scene, width: u32, height: u32, selected: Option<&str>, avoid: Option<(f32, f32, f32)>) {
    let __trace = stkcraft_trace::begin(
        "render::lib::layout_labels_with_context",
        || stkcraft_trace::json!({"width":width,"height":height,"labels":scene.labels.len(),"selected_redacted":selected.is_some(),"avoid":avoid}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"lines":scene.lines.len(),"points":scene.points.len(),"labels":scene.labels.len(),"notices":scene.notices.len()})
    });
    __result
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
    let __trace = stkcraft_trace::begin("render::lib::add_cities_2d", || stkcraft_trace::json!({"width":width,"height":height}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        for (name, lat_deg, lon_deg) in CITIES {
            let (x, y) = map_position(lat_deg.to_radians(), lon_deg.to_radians(), width, height);
            scene.points.push(Point { x, y, radius: 1.8, color: [150, 172, 190] });
            scene.labels.push(Label { x: x + 4.0, y: y - 4.0, text: (*name).to_string(), color: [148, 170, 190] });
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"lines":scene.lines.len(),"points":scene.points.len(),"labels":scene.labels.len(),"notices":scene.notices.len()})
    });
    __result
}

fn add_access_timeline(scene: &mut Scene, access: &AccessOverlay, minutes: f64, width: u32, height: u32) {
    let __trace = stkcraft_trace::begin(
        "render::lib::add_access_timeline",
        || stkcraft_trace::json!({"minutes":minutes,"width":width,"height":height,"windows":access.windows.len(),"names_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"lines":scene.lines.len(),"points":scene.points.len(),"labels":scene.labels.len(),"notices":scene.notices.len()})
    });
    __result
}

/// Convert a latitude/longitude pair (radians) into equirectangular map pixels.
/// Letterboxed 2:1 equirectangular map viewport inside the canvas.
pub fn map_viewport(width: u32, height: u32) -> (f32, f32, f32, f32) {
    let __trace = stkcraft_trace::begin("render::lib::map_viewport", || stkcraft_trace::json!({"width":width,"height":height}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let w = f64::from(width);
        let h = f64::from(height);
        let (map_w, map_h) = if w > 2.0 * h { (2.0 * h, h) } else { (w, w * 0.5) };
        (((w - map_w) * 0.5) as f32, ((h - map_h) * 0.5) as f32, map_w as f32, map_h as f32)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"viewport":value})
    });
    __result
}

pub fn map_position(lat: f64, lon: f64, width: u32, height: u32) -> (f32, f32) {
    let __trace = stkcraft_trace::begin(
        "render::lib::map_position",
        || stkcraft_trace::json!({"latitude_rad":stkcraft_trace::number(lat),"longitude_rad":stkcraft_trace::number(lon),"width":width,"height":height}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let (ox, oy, map_w, map_h) = map_viewport(width, height);
        let x = ox + (lon / (2.0 * std::f64::consts::PI) + 0.5) as f32 * map_w;
        let y = oy + (0.5 - lat / std::f64::consts::PI) as f32 * map_h;
        (x, y)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"screen":value})
    });
    __result
}

/// Equirectangular Earth background for the 2D map, decoded once.
fn map_background(width: u32, height: u32) -> Result<SceneImage, textures::TextureError> {
    let __trace = stkcraft_trace::begin("render::lib::map_background", || stkcraft_trace::json!({"width":width,"height":height}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        static MAP_RGBA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        if MAP_RGBA.get().is_none() {
            let image = textures::load_texture("earth.jpg")?;
            let resized = image::imageops::resize(&image, 1024, 512, image::imageops::FilterType::Triangle);
            let _ = MAP_RGBA.set(resized.into_raw());
        }
        let rgba = MAP_RGBA.get().ok_or_else(|| textures::TextureError::Unavailable("earth.jpg: map cache unavailable".into()))?;
        let (x, y, w, h) = map_viewport(width, height);
        Ok(SceneImage { x, y, width: w, height: h, image_width: 1024, image_height: 512, rgba: rgba.clone(), background: true })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","image_width":v.image_width,"image_height":v.image_height,"bytes":v.rgba.len()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

pub fn build_map(
    scenario: &Scenario,
    minutes: f64,
    width: u32,
    height: u32,
    resolver: &stkcraft_scenario::StateResolver<'_>,
    hosts: &universe::HostPositionResolver<'_>,
) -> Scene {
    let __trace = stkcraft_trace::begin(
        "render::lib::build_map",
        || stkcraft_trace::json!({"objects":scenario.total_objects(),"minutes":minutes,"width":width,"height":height}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| build_map_with_options(scenario, minutes, width, height, &SceneOptions::new(), resolver, hosts))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"lines":value.lines.len(),"points":value.points.len(),"labels":value.labels.len(),"images":value.images.len(),"notices":value.notices.len(),"resource_pending":value.resource_pending})
    });
    __result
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
    let __trace = stkcraft_trace::begin(
        "render::lib::build_map_with_options",
        || stkcraft_trace::json!({"objects":scenario.total_objects(),"minutes":minutes,"width":width,"height":height,"map_body_present":options.map_body.is_some()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
        let tai = time_at(scenario, minutes);
        let sun_ecef = match hosts(BodyId::Sun, minutes) {
            Ok(position) => {
                stkcraft_frames::transform(stkcraft_frames::Frame::Icrf, stkcraft_frames::Frame::Ecef, position, tai, &scenario_eop(scenario))
                    .ok()
                    .and_then(|direction| direction.normalized())
            }
            Err(error) => {
                scene.notes.push(format!("Sun state unavailable: {error}"));
                None
            }
        };
        if let Some(sun) = sun_ecef {
            let mut points: Vec<(f32, f32)> = Vec::new();
            for lon_deg in (0..=360).step_by(2) {
                let lon = f64::from(lon_deg).to_radians();
                if sun.z.abs() < 1e-6 {
                    continue;
                }
                let lat = (-(sun.x * lon.cos() + sun.y * lon.sin()) / sun.z).atan();
                let point = map_position(lat, lon, width, height);
                if let Some(previous) = points.last().copied()
                    && (point.0 - previous.0).abs() > width as f32 * 0.5
                {
                    scene.lines.push(Line { points, color: [96, 148, 96], width: 1.6 });
                    points = Vec::new();
                }
                points.push(point);
            }
            if points.len() > 1 {
                scene.lines.push(Line { points, color: [96, 148, 96], width: 1.6 });
            }
        } else {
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
            let period = sat
                .orbit_source
                .tle()
                .map(|tle| tle.period_minutes())
                .or_else(|| options.orbit_periods_minutes.get(&sat.name).copied())
                .unwrap_or(f64::NAN);
            let samples = if sat.orbit_source.tle_model().is_some_and(|(propagator, _)| propagator == Propagator::Hpop) { 48 } else { 240 };
            if sat.orbit_source.spk_target().is_some() {
                scene.notes.push(format!("{}: SPK ground track unavailable", sat.name));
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
            let mut part = Vec::new();
            for point in &points {
                if part.last().is_some_and(|previous: &(f32, f32)| (previous.0 - point.0).abs() > map_viewport(width, height).2 * 0.5) {
                    if part.len() > 1 {
                        scene.lines.push(Line { points: std::mem::take(&mut part), color, width: line_width });
                    } else {
                        part.clear();
                    }
                }
                part.push(*point);
            }
            if part.len() > 1 {
                scene.lines.push(Line { points: part, color, width: line_width });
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"lines":value.lines.len(),"points":value.points.len(),"labels":value.labels.len(),"images":value.images.len(),"notices":value.notices.len(),"resource_pending":value.resource_pending})
    });
    __result
}

fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 3], alpha: f32) {
    let __trace = stkcraft_trace::begin(
        "render::raster::blend_pixel",
        || stkcraft_trace::json!({"width":img.width(),"height":img.height(),"x":x,"y":y,"rgb":color,"alpha":alpha}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if x < 0 || y < 0 || x as u32 >= img.width() || y as u32 >= img.height() {
            return;
        }
        let alpha = alpha.clamp(0.0, 1.0);
        let base = img.get_pixel(x as u32, y as u32).0;
        let blend = |old: u8, new: u8| ((f32::from(old) * (1.0 - alpha) + f32::from(new) * alpha).round()).clamp(0.0, 255.0) as u8;
        img.put_pixel(x as u32, y as u32, Rgba([blend(base[0], color[0]), blend(base[1], color[1]), blend(base[2], color[2]), 255]));
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"width":img.width(),"height":img.height()})
    });
    __result
}

/// Rasterise the scene into a PNG. Lines are drawn with a simple DDA and clipped to the canvas.
/// Labels use a simple built-in bitmap glyph set; the UI draws text separately.
pub fn render_png(scene: &Scene, width: u32, height: u32, path: &Path) -> Result<(), RenderError> {
    let __trace = stkcraft_trace::begin(
        "render::raster::render_png",
        || stkcraft_trace::json!({"lines":scene.lines.len(),"points":scene.points.len(),"images":scene.images.len(),"width":width,"height":height,"path_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        img.save(path)?;
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn draw_scene_image(img: &mut RgbaImage, image: &SceneImage) {
    let __trace = stkcraft_trace::begin(
        "render::raster::draw_scene_image",
        || stkcraft_trace::json!({"image_width":img.width(),"image_height":img.height(),"resource_width":image.image_width,"resource_height":image.image_height}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"image_width":img.width(),"image_height":img.height()})
    });
    __result
}

const LABEL_SCALE: u32 = 2;

fn glyph(character: char) -> [u8; 7] {
    let __trace = stkcraft_trace::begin("render::raster::glyph", || stkcraft_trace::json!({"character_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match character {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"output_rows":value.len(),"glyph_redacted":true})
    });
    __result
}

fn draw_label(img: &mut RgbaImage, label: &Label) {
    let __trace = stkcraft_trace::begin(
        "render::raster::draw_label",
        || stkcraft_trace::json!({"x":label.x,"y":label.y,"text_redacted":true,"image_width":img.width(),"image_height":img.height()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let text_width = label.text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>();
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
        for character in label.text.chars().take(64) {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"image_width":img.width(),"image_height":img.height()})
    });
    __result
}

fn draw_dot(img: &mut RgbaImage, p: &Point) {
    let __trace = stkcraft_trace::begin(
        "render::raster::draw_dot",
        || stkcraft_trace::json!({"x":p.x,"y":p.y,"radius":p.radius,"rgb":p.color,"image_width":img.width(),"image_height":img.height()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"image_width":img.width(),"image_height":img.height()})
    });
    __result
}

fn draw_line(img: &mut RgbaImage, a: (f32, f32), b: (f32, f32), color: [u8; 3], width: f32) {
    let __trace = stkcraft_trace::begin(
        "render::raster::draw_line",
        || stkcraft_trace::json!({"first":a,"last":b,"rgb":color,"width":width,"image_width":img.width(),"image_height":img.height()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"image_width":img.width(),"image_height":img.height()})
    });
    __result
}

fn put(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 3]) {
    let __trace = stkcraft_trace::begin(
        "render::raster::put",
        || stkcraft_trace::json!({"x":x,"y":y,"rgb":color,"image_width":img.width(),"image_height":img.height()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
            img.put_pixel(x as u32, y as u32, Rgba([color[0], color[1], color[2], 255]));
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"image_width":img.width(),"image_height":img.height()})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_map(scenario: &Scenario, minutes: f64, width: u32, height: u32) -> Scene {
        let __trace = stkcraft_trace::begin(
            "crates::render::src::lib::test_map",
            || stkcraft_trace::json!({"minutes":stkcraft_trace::number(minutes), "width":width, "height":height}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            build_map(scenario, minutes, width, height, &|name, frame, t| scenario.object_state(name, frame, t), &|body, t| {
                scenario.body_origin_icrf(body, t)
            })
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn test_map_with_access(scenario: &Scenario, minutes: f64, width: u32, height: u32, access: Option<&AccessOverlay>) -> Scene {
        let __trace = stkcraft_trace::begin(
            "crates::render::src::lib::test_map_with_access",
            || stkcraft_trace::json!({"minutes":stkcraft_trace::number(minutes), "width":width, "height":height}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            build_map_with_access(scenario, minutes, width, height, access, &|name, frame, t| scenario.object_state(name, frame, t), &|body, t| {
                scenario.body_origin_icrf(body, t)
            })
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn non_earth_map_never_displays_earth_data() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::non_earth_map_never_displays_earth_data", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn map_uses_selected_kernel_states_and_rejects_non_earth_hosts() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::map_uses_selected_kernel_states_and_rejects_non_earth_hosts", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
                    body: scenario.central_body,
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn map_omits_incomplete_ground_tracks_and_fabricated_sensor_footprints() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::map_omits_incomplete_ground_tracks_and_fabricated_sensor_footprints", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn ground_track_does_not_connect_across_the_map_seam() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::lib::ground_track_does_not_connect_across_the_map_seam", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
                    body: scenario.central_body,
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn map_has_earth_background_image() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::map_has_earth_background_image", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let map = test_map(&scenario, 0.0, 800, 400);
            let background = map.images.iter().find(|image| image.background).expect("map background");
            assert_eq!((background.width, background.height), (800.0, 400.0));
            assert_eq!((background.image_width, background.image_height), (1024, 512));
            assert_eq!(background.rgba.len(), 1024 * 512 * 4);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn map_has_graticule_and_ground_track() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::map_has_graticule_and_ground_track", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let s = Scenario::sample();
            let scene = test_map(&s, 10.0, 800, 400);
            assert!(scene.lines.len() > 24);
            assert!(!scene.points.is_empty());
            assert!(scene.labels.len() > 10);
            let (x, y) = map_position(0.0, 0.0, 800, 400);
            assert!((x - 400.0).abs() < 0.5 && (y - 200.0).abs() < 0.5);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn ground_objects_and_sensor_fov_render() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::ground_objects_and_sensor_fov_render", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn cone_rect_and_tracking_sensor_fovs_render() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::cone_rect_and_tracking_sensor_fovs_render", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
            scenario.add_target("TGT", 30.0, -81.0, 0.0, None).unwrap();
            scenario
                .add_sensor_with_fov(
                    "CONE",
                    "STATION",
                    SensorFov::Cone { half_angle_deg: 30.0 },
                    Boresight::Fixed { az_deg: 45.0, el_deg: 10.0 },
                    None,
                )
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn access_link_is_drawn_inside_windows_only() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::access_link_is_drawn_inside_windows_only", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let overlay =
                AccessOverlay { from: "ISS (ZARYA)".to_string(), to: "GPS BIIR-5".to_string(), windows: vec![(0.0, 10.0)], color: [110, 220, 255] };
            let map = test_map_with_access(&scenario, 5.0, 800, 400, Some(&overlay));
            assert!(map.labels.iter().any(|label| label.text == "ACCESS"));
            let inactive = test_map_with_access(&scenario, 20.0, 800, 400, Some(&overlay));
            assert!(!inactive.labels.iter().any(|label| label.text == "ACCESS"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn terminator_night_shading_and_map_ticks_exist() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::terminator_night_shading_and_map_ticks_exist", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let map = test_map(&scenario, 0.0, 800, 400);
            assert!(map.lines.iter().any(|line| line.color == [96, 148, 96]));
            assert!(map.points.len() > scenario.satellites.len() * 2);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn map_labels_do_not_overlap() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::map_labels_do_not_overlap", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let scene = test_map(&scenario, 0.0, 900, 450);
            let boxes: Vec<(f32, f32, f32, f32)> = scene.labels.iter().map(label_box).collect();
            for (index, left) in boxes.iter().enumerate() {
                for right in boxes.iter().skip(index + 1) {
                    assert!(!rects_overlap(*left, *right), "map labels overlap: {:?} / {:?}", left, right);
                }
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn camera_zoom_is_exponential_and_clamped() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::camera_zoom_is_exponential_and_clamped", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn map_cities_and_access_timeline_exist() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::map_cities_and_access_timeline_exist", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn unverified_procedural_body_images_are_not_used() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::unverified_procedural_body_images_are_not_used", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for id in ["pluto", "phobos", "deimos", "io", "europa", "titan", "triton", "charon"] {
                assert_eq!(body_style(id).unwrap().texture, None, "{id} must not use an invented surface map");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn body_catalog_and_available_ephemerides() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::body_catalog_and_available_ephemerides", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let planets = BodyCatalog::planets().count();
            assert_eq!(planets, 8, "eight major planets; Pluto is a dwarf planet");
            assert!(BodyCatalog::dwarf_planets().any(|body| body.id == "pluto"));
            assert!(BodyCatalog::satellites().count() >= 22);
            for required in ["sun", "earth", "jupiter", "saturn", "moon", "phobos", "io", "titan", "ariel", "triton", "charon"] {
                assert!(BodyCatalog::get(required).is_some(), "missing {required}");
            }
            let earth = BodyCatalog::get("earth").unwrap();
            assert!((earth.radius_km - 6378.137).abs() < 1e-9);
            let t = TaiSeconds(800_000_000.0);
            let moon = stkcraft_ephem::universe::position("moon", t).unwrap().position_km.norm();
            assert!((350_000.0..410_000.0).contains(&moon));
            let jupiter = stkcraft_ephem::universe::position("jupiter", t).unwrap().position_km.norm() / 149_597_870.7;
            assert!((3.8..6.5).contains(&jupiter));
            assert!(stkcraft_ephem::universe::position("phobos", t).is_err());
            assert_eq!(CentralBody::from_id("jupiter"), Some(CentralBody::Jupiter));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn catalog_contains_full_named_satellite_set() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::catalog_contains_full_named_satellite_set", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn body_styles_reference_only_existing_external_textures() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::lib::body_styles_reference_only_existing_external_textures", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn render_png_writes_a_png() {
        let __trace = stkcraft_trace::begin("crates::render::src::lib::render_png_writes_a_png", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
