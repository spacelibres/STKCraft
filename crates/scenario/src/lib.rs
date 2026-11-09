//! Scenario, object tree and the versioned .stkcraft JSON file.
//!
//! M1 adds Facility/Target/Sensor, display settings, the leap-second policy stamp and schema v2
//! (with automatic v1 migration). Hostile input stays bounded: size, object count, names, finite
//! numbers, finite ranges, parent kinds and a path-escape check before any file is touched.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use stkcraft_astro::{AstroError, Tle, propagate as astro_propagate};
pub use stkcraft_frames::{Eop, Frame};
use stkcraft_math::Vec3;
use stkcraft_time::{TaiSeconds, tai_from_utc, utc_date};
use thiserror::Error;

/// Current .stkcraft schema version. v1 (M0), v2 (M1) and v3 (M2) are migrated on load.
pub const SCENARIO_SCHEMA_VERSION: u32 = 7;
/// Schema version of the M0 file, accepted read-only and migrated to v3.
pub const LEGACY_SCENARIO_SCHEMA_VERSION: u32 = 1;
/// Schema version of the M1 file, accepted read-only and migrated to v4.
pub const LEGACY_M1_SCENARIO_SCHEMA_VERSION: u32 = 2;
/// Schema version of the M2 file, accepted read-only and migrated to v5.
pub const LEGACY_M2_SCENARIO_SCHEMA_VERSION: u32 = 3;
/// Schema version of the M3 file, accepted read-only and migrated to v6.
pub const LEGACY_M3_SCENARIO_SCHEMA_VERSION: u32 = 4;
/// Schema version of the M4 file, accepted read-only and migrated to v7.
pub const LEGACY_M4_SCENARIO_SCHEMA_VERSION: u32 = 5;
/// Schema version of the M5 file, accepted read-only and migrated to v7.
pub const LEGACY_M5_SCENARIO_SCHEMA_VERSION: u32 = 6;
/// Version of the leap-second policy recorded in a scenario file.
pub const SCENARIO_POLICY_VERSION: u32 = 1;
/// Largest scenario file accepted, in bytes.
pub const MAX_SCENARIO_BYTES: u64 = 8 * 1024 * 1024;
/// Upper bound on all objects in one scenario (defensive; project files are user input).
pub const MAX_OBJECTS: usize = 10_000;
/// Upper bound on an object name in characters.
pub const MAX_OBJECT_NAME_CHARS: usize = 128;
/// Upper bound on a stored TLE line in bytes (TLE lines are 69 chars; room for longer sources).
pub const MAX_TLE_LINE_BYTES: usize = 256;

const MAX_POLICY_ID_CHARS: usize = 64;
const DEFAULT_COLORS: [[u8; 3]; 6] = [[80, 200, 255], [255, 190, 90], [120, 230, 150], [230, 140, 255], [255, 120, 120], [200, 200, 120]];
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Error)]
pub enum ScenarioError {
    #[error("unknown object {0}")]
    UnknownObject(String),
    #[error("object {0} already exists")]
    DuplicateObject(String),
    #[error("invalid object name: {0}")]
    InvalidName(String),
    #[error("invalid value: {0}")]
    InvalidValue(String),
    #[error("invalid parent object {0}")]
    InvalidParent(String),
    #[error("object {0} has no state")]
    NoState(String),
    #[error(transparent)]
    Time(#[from] stkcraft_time::TimeError),
    #[error(transparent)]
    Frames(#[from] stkcraft_frames::FrameError),
    #[error("object limit {limit} exceeded")]
    TooManyObjects { limit: usize },
    #[error(transparent)]
    Astro(#[from] AstroError),
    #[error("scenario has no start epoch")]
    NoEpoch,
    #[error("scenario file is too large: {size} bytes (limit {limit})")]
    TooLarge { size: u64, limit: u64 },
    #[error("invalid scenario file: {0}")]
    Corrupt(String),
    #[error("unsupported scenario schema version {0}")]
    UnsupportedSchema(u32),
    #[error("path is not allowed: {0}")]
    PathEscape(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    Satellite,
    Facility,
    Target,
    Sensor,
}

impl ObjectKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Satellite => "satellite",
            Self::Facility => "facility",
            Self::Target => "target",
            Self::Sensor => "sensor",
        }
    }
}

/// Propagation model selected for a satellite. Serialised as a lowercase string.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Propagator {
    #[default]
    Sgp4,
    TwoBody,
    J2,
    J4,
    Hpop,
}

impl Propagator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sgp4 => "sgp4",
            Self::TwoBody => "twobody",
            Self::J2 => "j2",
            Self::J4 => "j4",
            Self::Hpop => "hpop",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "sgp4" => Some(Self::Sgp4),
            "twobody" | "two_body" | "two-body" => Some(Self::TwoBody),
            "j2" => Some(Self::J2),
            "j4" => Some(Self::J4),
            "hpop" => Some(Self::Hpop),
            _ => None,
        }
    }
}

/// HPOP numerical integrator choice, serialised as a lowercase string in schema v4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HpopIntegrator {
    #[default]
    Rk4,
    Rkf45,
}

impl HpopIntegrator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rk4 => "rk4",
            Self::Rkf45 => "rkf45",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "rk4" => Some(Self::Rk4),
            "rkf45" | "rkf" | "rkf45_adaptive" => Some(Self::Rkf45),
            _ => None,
        }
    }
}

/// HPOP force-model options. M3 stores them with the satellite and validates the ranges; the
/// numerical force model is owned by the astro crate.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HpopOptions {
    pub gravity_degree: u8,
    pub drag: bool,
    pub srp: bool,
    pub third_body: bool,
    pub step_seconds: f64,
    #[serde(default = "default_drag_cd")]
    pub drag_cd: f64,
    #[serde(default = "default_srp_cr")]
    pub srp_cr: f64,
    #[serde(default = "default_area_m2")]
    pub area_m2: f64,
    #[serde(default = "default_mass_kg")]
    pub mass_kg: f64,
    #[serde(default)]
    pub integrator: HpopIntegrator,
    #[serde(default = "default_rel_tol")]
    pub rel_tol: f64,
}

fn default_rel_tol() -> f64 {
    1e-9
}

fn default_drag_cd() -> f64 {
    2.2
}

fn default_srp_cr() -> f64 {
    1.5
}

fn default_area_m2() -> f64 {
    20.0
}

fn default_mass_kg() -> f64 {
    1_000.0
}

impl Default for HpopOptions {
    fn default() -> Self {
        Self {
            gravity_degree: 4,
            drag: false,
            srp: false,
            third_body: false,
            step_seconds: 10.0,
            drag_cd: default_drag_cd(),
            srp_cr: default_srp_cr(),
            area_m2: default_area_m2(),
            mass_kg: default_mass_kg(),
            integrator: HpopIntegrator::Rk4,
            rel_tol: default_rel_tol(),
        }
    }
}

impl HpopOptions {
    pub const MAX_GRAVITY_DEGREE: u8 = 8;
    pub const MIN_STEP_SECONDS: f64 = 0.1;
    pub const MAX_STEP_SECONDS: f64 = 3_600.0;

    pub fn validate(&self) -> Result<(), ScenarioError> {
        if ![0, 2, 4, 8].contains(&self.gravity_degree) {
            return Err(ScenarioError::InvalidValue("gravityDegree must be 0, 2, 4 or 8".to_string()));
        }
        if !self.step_seconds.is_finite() || !(Self::MIN_STEP_SECONDS..=Self::MAX_STEP_SECONDS).contains(&self.step_seconds) {
            return Err(ScenarioError::InvalidValue(format!(
                "stepSeconds must be finite and within [{}, {}]",
                Self::MIN_STEP_SECONDS,
                Self::MAX_STEP_SECONDS
            )));
        }
        if !self.drag_cd.is_finite() || !(0.0..=5.0).contains(&self.drag_cd) {
            return Err(ScenarioError::InvalidValue("dragCd must be finite and within [0, 5]".to_string()));
        }
        if !self.srp_cr.is_finite() || !(0.0..=5.0).contains(&self.srp_cr) {
            return Err(ScenarioError::InvalidValue("srpCr must be finite and within [0, 5]".to_string()));
        }
        if !self.area_m2.is_finite() || self.area_m2 <= 0.0 || self.area_m2 > 1_000_000.0 {
            return Err(ScenarioError::InvalidValue("areaM2 must be finite and within (0, 1000000]".to_string()));
        }
        if !self.mass_kg.is_finite() || self.mass_kg <= 0.0 || self.mass_kg > 1_000_000_000.0 {
            return Err(ScenarioError::InvalidValue("massKg must be finite and within (0, 1000000000]".to_string()));
        }
        if !self.rel_tol.is_finite() || !(1e-14..=1e-3).contains(&self.rel_tol) {
            return Err(ScenarioError::InvalidValue("relTol must be finite and within [1e-14, 1e-3]".to_string()));
        }
        Ok(())
    }

    pub fn into_astro(self) -> stkcraft_astro::HpopConfig {
        stkcraft_astro::HpopConfig {
            gravity_degree: self.gravity_degree,
            drag: self.drag,
            srp: self.srp,
            third_body: self.third_body,
            step_s: self.step_seconds,
            drag_cd: self.drag_cd,
            srp_cr: self.srp_cr,
            area_m2: self.area_m2,
            mass_kg: self.mass_kg,
            integrator: match self.integrator {
                HpopIntegrator::Rk4 => stkcraft_astro::Integrator::Rk4,
                HpopIntegrator::Rkf45 => stkcraft_astro::Integrator::Rkf45,
            },
            rel_tol: self.rel_tol,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CentralBody {
    #[default]
    Earth,
    Sun,
    Moon,
}

impl CentralBody {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Earth => "earth",
            Self::Sun => "sun",
            Self::Moon => "moon",
        }
    }
}

/// Position of one object after propagation, in the requested frame and central body.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub frame: Frame,
    pub body: CentralBody,
    /// Parent body of the object (Earth for legacy scenarios).
    pub parent_body: BodyId,
}

/// Epoch-specific state lookup supplied by the caller's selected data sources.
pub type StateResolver<'a> = dyn Fn(&str, Frame, f64) -> Result<ObjectState, ScenarioError> + 'a;

/// Reject a resolver that returned an incompatible or non-finite state before analysis.
pub fn resolve_checked(resolver: &StateResolver<'_>, name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
    let state = resolver(name, frame, minutes)?;
    if state.frame != frame {
        return Err(ScenarioError::InvalidValue(format!("state resolver returned the wrong frame for {name}")));
    }
    if [state.position, state.velocity].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
        return Err(ScenarioError::InvalidValue(format!("state resolver returned non-finite values for {name}")));
    }
    Ok(state)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LengthUnit {
    #[default]
    Km,
    Mi,
    Nmi,
}

impl LengthUnit {
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Km => "km",
            Self::Mi => "mi",
            Self::Nmi => "nmi",
        }
    }

    /// Convert kilometres to this display unit.
    pub fn from_km(self, km: f64) -> f64 {
        match self {
            Self::Km => km,
            Self::Mi => km * 0.621_371_192_237_334,
            // International nautical mile is exactly 1,852 m (NIST SP 811, section 5).
            Self::Nmi => km / 1.852,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    #[default]
    Iso,
    UtcG,
    Jd,
    Mjd,
}

impl TimeFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Iso => "iso",
            Self::UtcG => "utcg",
            Self::Jd => "jd",
            Self::Mjd => "mjd",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplaySettings {
    pub length_unit: LengthUnit,
    pub time_format: TimeFormat,
}

/// Access sampling settings. step/tolerance are in seconds and shared by every access request
/// unless the command overrides them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AccessSettings {
    pub step_seconds: f64,
    pub tolerance_seconds: f64,
}

impl Default for AccessSettings {
    fn default() -> Self {
        Self { step_seconds: 60.0, tolerance_seconds: 1.0 }
    }
}

impl AccessSettings {
    pub const MIN_STEP_SECONDS: f64 = 0.001;
    pub const MAX_STEP_SECONDS: f64 = 86_400.0;
    pub const MIN_TOLERANCE_SECONDS: f64 = 0.001;
    pub const MAX_TOLERANCE_SECONDS: f64 = 86_400.0;

    pub fn validate(&self) -> Result<(), ScenarioError> {
        if !self.step_seconds.is_finite() || !(Self::MIN_STEP_SECONDS..=Self::MAX_STEP_SECONDS).contains(&self.step_seconds) {
            return Err(ScenarioError::InvalidValue(format!(
                "stepSeconds must be finite and within [{}, {}]",
                Self::MIN_STEP_SECONDS,
                Self::MAX_STEP_SECONDS
            )));
        }
        if !self.tolerance_seconds.is_finite() || !(Self::MIN_TOLERANCE_SECONDS..=self.step_seconds).contains(&self.tolerance_seconds) {
            return Err(ScenarioError::InvalidValue("toleranceSeconds must be finite, positive and <= stepSeconds".to_string()));
        }
        Ok(())
    }
}

/// Parent body of an object. The analytical body catalogue lives in `stkcraft-ephem`; the
/// scenario only stores its name in the project file so old v7 files keep loading.
pub use stkcraft_ephem::BodyId;
pub use stkcraft_ephem::{BodyFrame, GlobalOrigin, Origin};

/// Lower-case body name used by the JSON project format and command results.
pub fn body_slug(body: BodyId) -> String {
    body.name().to_ascii_lowercase()
}
/// Classical osculating elements for a non-Earth satellite. Angles are degrees and the state is
/// evaluated in the parent body's inertial ICRF-aligned frame at the scenario epoch.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OrbitElements {
    pub semi_major_axis_km: f64,
    pub eccentricity: f64,
    pub inclination_deg: f64,
    pub raan_deg: f64,
    pub arg_perigee_deg: f64,
    pub true_anomaly_deg: f64,
}

impl OrbitElements {
    pub fn validate(&self) -> Result<(), ScenarioError> {
        if !self.semi_major_axis_km.is_finite() || self.semi_major_axis_km <= 0.0 {
            return Err(ScenarioError::InvalidValue("semiMajorAxisKm must be finite and positive".to_string()));
        }
        if !self.eccentricity.is_finite() || !(0.0..1.0).contains(&self.eccentricity) {
            return Err(ScenarioError::InvalidValue("eccentricity must be finite and within [0, 1)".to_string()));
        }
        for (name, value) in [
            ("inclinationDeg", self.inclination_deg),
            ("raanDeg", self.raan_deg),
            ("argPerigeeDeg", self.arg_perigee_deg),
            ("trueAnomalyDeg", self.true_anomaly_deg),
        ] {
            if !value.is_finite() {
                return Err(ScenarioError::InvalidValue(format!("{name} must be finite")));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Satellite {
    pub name: String,
    pub body: BodyId,
    /// Earth-compatible TLE mirror. Non-Earth satellites keep a synthetic mirror derived from elements.
    pub tle: Tle,
    /// Non-Earth orbit elements, or None for Earth TLE satellites.
    pub elements: Option<OrbitElements>,
    /// Optional NAIF SPK target id for a non-Earth satellite; relative to the parent body.
    pub spk_target: Option<i32>,
    pub color: [u8; 3],
    pub propagator: Propagator,
    pub hpop: Option<HpopOptions>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facility {
    pub name: String,
    pub body: BodyId,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub height_km: f64,
    pub elevation_mask_deg: f64,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub name: String,
    pub body: BodyId,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub height_km: f64,
    pub elevation_mask_deg: f64,
    pub color: [u8; 3],
}

/// Sensor field of view. Angles are half-angles in degrees.
#[derive(Clone, Debug, PartialEq)]
pub enum SensorFov {
    Cone { half_angle_deg: f64 },
    Rectangular { half_width_deg: f64, half_height_deg: f64 },
}

impl SensorFov {
    pub fn shape(&self) -> &'static str {
        match self {
            Self::Cone { .. } => "cone",
            Self::Rectangular { .. } => "rect",
        }
    }

    pub fn half_angle_deg(&self) -> f64 {
        match self {
            Self::Cone { half_angle_deg } => *half_angle_deg,
            Self::Rectangular { half_width_deg, half_height_deg } => half_width_deg.max(*half_height_deg),
        }
    }
}

/// Sensor boresight direction: fixed az/el or tracking another object.
#[derive(Clone, Debug, PartialEq)]
pub enum Boresight {
    Fixed { az_deg: f64, el_deg: f64 },
    Tracking { target: String },
}

impl Boresight {
    pub fn mode(&self) -> &'static str {
        match self {
            Self::Fixed { .. } => "fixed",
            Self::Tracking { .. } => "tracking",
        }
    }

    pub fn target(&self) -> Option<&str> {
        match self {
            Self::Tracking { target } => Some(target),
            Self::Fixed { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sensor {
    pub name: String,
    pub parent: String,
    pub fov: SensorFov,
    pub boresight: Boresight,
    pub color: [u8; 3],
    // Legacy mirrors kept for the renderer/UI (and M0-M3 callers); always synchronised with
    // fov/boresight by Sensor::new and Scenario::set_sensor.
    pub half_angle_deg: f64,
    pub az_deg: f64,
    pub el_deg: f64,
}

impl Sensor {
    pub fn new(name: String, parent: String, fov: SensorFov, boresight: Boresight, color: [u8; 3]) -> Self {
        let half_angle_deg = fov.half_angle_deg();
        let (az_deg, el_deg) = match &boresight {
            Boresight::Fixed { az_deg, el_deg } => (*az_deg, *el_deg),
            Boresight::Tracking { .. } => (0.0, 0.0),
        };
        Self { name, parent, fov, boresight, color, half_angle_deg, az_deg, el_deg }
    }

    fn sync_legacy(&mut self) {
        self.half_angle_deg = self.fov.half_angle_deg();
        let (az, el) = match &self.boresight {
            Boresight::Fixed { az_deg, el_deg } => (*az_deg, *el_deg),
            Boresight::Tracking { .. } => (0.0, 0.0),
        };
        self.az_deg = az;
        self.el_deg = el;
    }
}

/// Read-only view of one object in the tree.
#[derive(Clone, Copy, Debug)]
pub enum ObjectRef<'a> {
    Satellite(&'a Satellite),
    Facility(&'a Facility),
    Target(&'a Target),
    Sensor(&'a Sensor),
}

impl<'a> ObjectRef<'a> {
    pub fn name(self) -> &'a str {
        match self {
            Self::Satellite(object) => &object.name,
            Self::Facility(object) => &object.name,
            Self::Target(object) => &object.name,
            Self::Sensor(object) => &object.name,
        }
    }

    pub fn kind(self) -> ObjectKind {
        match self {
            Self::Satellite(_) => ObjectKind::Satellite,
            Self::Facility(_) => ObjectKind::Facility,
            Self::Target(_) => ObjectKind::Target,
            Self::Sensor(_) => ObjectKind::Sensor,
        }
    }

    pub fn parent(self) -> Option<&'a str> {
        match self {
            Self::Satellite(_) | Self::Facility(_) | Self::Target(_) => None,
            Self::Sensor(object) => Some(&object.parent),
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Self::Satellite(object) => object.color,
            Self::Facility(object) => object.color,
            Self::Target(object) => object.color,
            Self::Sensor(object) => object.color,
        }
    }

    pub fn info(self) -> ObjectInfo {
        ObjectInfo { name: self.name().to_string(), kind: self.kind(), parent: self.parent().map(str::to_string), color: self.color() }
    }
}

/// Stable description of an object, used by commands and by rename/remove results.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectInfo {
    pub name: String,
    pub kind: ObjectKind,
    pub parent: Option<String>,
    pub color: [u8; 3],
}

/// Orbit parameters exposed by object.list; read-only summary of the TLE.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrbitSummary {
    pub inclination_deg: f64,
    pub raan_deg: f64,
    pub eccentricity: f64,
    pub arg_perigee_deg: f64,
    pub mean_anomaly_deg: f64,
    pub mean_motion_rev_per_day: f64,
    pub semi_major_axis_km: f64,
    pub period_minutes: f64,
}

impl Satellite {
    pub fn orbit_summary(&self) -> OrbitSummary {
        if let Some(elements) = self.elements {
            let mean_motion = (self.body.mu_km3_s2() / elements.semi_major_axis_km.powi(3)).sqrt() * 86_400.0 / std::f64::consts::TAU;
            return OrbitSummary {
                inclination_deg: elements.inclination_deg,
                raan_deg: elements.raan_deg,
                eccentricity: elements.eccentricity,
                arg_perigee_deg: elements.arg_perigee_deg,
                mean_anomaly_deg: elements.true_anomaly_deg,
                mean_motion_rev_per_day: mean_motion,
                semi_major_axis_km: elements.semi_major_axis_km,
                period_minutes: if mean_motion.abs() > f64::EPSILON { 1_440.0 / mean_motion } else { 0.0 },
            };
        }
        OrbitSummary {
            inclination_deg: self.tle.inclination_deg,
            raan_deg: self.tle.raan_deg,
            eccentricity: self.tle.eccentricity,
            arg_perigee_deg: self.tle.arg_perigee_deg,
            mean_anomaly_deg: self.tle.mean_anomaly_deg,
            mean_motion_rev_per_day: self.tle.mean_motion_rev_day,
            semi_major_axis_km: self.tle.semi_major_axis_km(),
            period_minutes: self.tle.period_minutes(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scenario {
    pub name: String,
    pub epoch: TaiSeconds,
    pub start: TaiSeconds,
    pub stop: TaiSeconds,
    pub policy_id: String,
    pub policy_version: u32,
    pub central_body: CentralBody,
    pub display_frame: Frame,
    pub eop: Option<Eop>,
    pub display: DisplaySettings,
    pub access: AccessSettings,
    pub satellites: Vec<Satellite>,
    pub facilities: Vec<Facility>,
    pub targets: Vec<Target>,
    pub sensors: Vec<Sensor>,
}

/// Policy id/version a new scenario stamps from the time crate.
pub fn default_policy() -> (String, u32) {
    (stkcraft_time::leap_second_policy().0, SCENARIO_POLICY_VERSION)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct V2File {
    schema_version: u32,
    name: String,
    epoch_tai: f64,
    start_tai: f64,
    stop_tai: f64,
    policy_id: String,
    policy_version: u32,
    display: DisplaySettings,
    objects: Vec<ObjectFile>,
}

fn default_frame_name() -> String {
    "icrf".to_string()
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct EopFile {
    ut1_minus_utc_s: f64,
    xp_arcsec: f64,
    yp_arcsec: f64,
}

impl EopFile {
    fn from_eop(eop: Eop) -> Self {
        Self { ut1_minus_utc_s: eop.ut1_minus_utc_s, xp_arcsec: eop.xp_arcsec, yp_arcsec: eop.yp_arcsec }
    }

    fn to_eop(self) -> Eop {
        Eop {
            ut1_minus_utc_s: self.ut1_minus_utc_s,
            xp_arcsec: self.xp_arcsec,
            yp_arcsec: self.yp_arcsec,
            source: "scenario".to_string(),
            version: "1".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct V6File {
    schema_version: u32,
    name: String,
    epoch_tai: f64,
    start_tai: f64,
    stop_tai: f64,
    policy_id: String,
    policy_version: u32,
    #[serde(default)]
    central_body: CentralBody,
    #[serde(default = "default_frame_name")]
    display_frame: String,
    #[serde(default)]
    eop: Option<EopFile>,
    display: DisplaySettings,
    #[serde(default)]
    access: AccessSettings,
    objects: Vec<ObjectFile>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SensorFovFile {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    half_angle_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    half_width_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    half_height_deg: Option<f64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BoresightFile {
    mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    az_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    el_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ObjectFile {
    kind: String,
    name: String,
    color: [u8; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tle: Option<[String; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lat_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lon_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height_km: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    half_angle_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    az_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    el_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    propagator: Option<Propagator>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hpop: Option<HpopOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    elevation_mask_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fov: Option<SensorFovFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boresight: Option<BoresightFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orbit: Option<OrbitElements>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spk_target: Option<i32>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct V1File {
    schema_version: u32,
    name: String,
    epoch_tai: f64,
    start_tai: f64,
    stop_tai: f64,
    satellites: Vec<V1Satellite>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct V1Satellite {
    name: String,
    color: [u8; 3],
    tle: [String; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionPeek {
    schema_version: u32,
}

impl Scenario {
    /// A blank scenario: no satellites, facilities, targets or sensors.
    pub fn empty(name: &str) -> Self {
        let epoch = utc_date(2026, 1, 1).and_then(tai_from_utc).unwrap_or_default();
        let (policy_id, policy_version) = default_policy();
        Self {
            name: name.to_string(),
            epoch,
            start: epoch,
            stop: TaiSeconds(epoch.0 + 7.0 * 86_400.0),
            policy_id,
            policy_version,
            central_body: CentralBody::Earth,
            display_frame: Frame::Icrf,
            eop: None,
            display: DisplaySettings::default(),
            access: AccessSettings::default(),
            satellites: Vec::new(),
            facilities: Vec::new(),
            targets: Vec::new(),
            sensors: Vec::new(),
        }
    }

    pub fn sample() -> Self {
        // Historical public GP elements retrieved from CelesTrak on 2026-11-09.
        // They are an example at the listed epoch, not live satellite positions.
        let epoch = utc_date(2026, 11, 8).and_then(tai_from_utc).unwrap_or_default();
        let iss = Tle::parse(
            "ISS (ZARYA)",
            "1 25544U 98067A   26312.17541007  .00012511  00000+0  23266-3 0  9990",
            "2 25544  51.6320 307.5621 0007219   1.6306 358.4705 15.49256954594075",
        );
        let gps = Tle::parse(
            "GPS BIIR-5",
            "1 26407U 00040A   26312.06320080  .00000016  00000+0  00000+0 0  9991",
            "2 26407  54.8263 209.4537 0115269 305.0011 182.1874  2.00558916192833",
        );
        let mut satellites = Vec::new();
        if let Ok(tle) = iss {
            satellites.push(Satellite {
                name: tle.name.clone(),
                body: BodyId::Earth,
                tle,
                elements: None,
                spk_target: None,
                color: [80, 200, 255],
                propagator: Propagator::Sgp4,
                hpop: None,
            });
        }
        if let Ok(tle) = gps {
            satellites.push(Satellite {
                name: tle.name.clone(),
                body: BodyId::Earth,
                tle,
                elements: None,
                spk_target: None,
                color: [255, 190, 90],
                propagator: Propagator::Sgp4,
                hpop: None,
            });
        }
        let (policy_id, policy_version) = default_policy();
        Self {
            name: "Sample Scenario (historical TLE: 2026-11-08)".to_string(),
            epoch,
            start: epoch,
            stop: TaiSeconds(epoch.0 + 7.0 * 86_400.0),
            policy_id,
            policy_version,
            central_body: CentralBody::Earth,
            display_frame: Frame::Icrf,
            eop: None,
            display: DisplaySettings::default(),
            access: AccessSettings::default(),
            satellites,
            facilities: Vec::new(),
            targets: Vec::new(),
            sensors: Vec::new(),
        }
    }

    pub fn total_objects(&self) -> usize {
        self.satellites.len() + self.facilities.len() + self.targets.len() + self.sensors.len()
    }

    pub fn has_name(&self, name: &str) -> bool {
        self.object(name).is_some()
    }

    pub fn object_names(&self) -> Vec<String> {
        self.objects().iter().map(|object| object.name().to_string()).collect()
    }

    /// Objects grouped by kind: satellites, facilities, targets, then sensors.
    pub fn objects(&self) -> Vec<ObjectRef<'_>> {
        let mut objects = Vec::with_capacity(self.total_objects());
        objects.extend(self.satellites.iter().map(ObjectRef::Satellite));
        objects.extend(self.facilities.iter().map(ObjectRef::Facility));
        objects.extend(self.targets.iter().map(ObjectRef::Target));
        objects.extend(self.sensors.iter().map(ObjectRef::Sensor));
        objects
    }

    pub fn object(&self, name: &str) -> Option<ObjectRef<'_>> {
        if let Some(object) = self.satellites.iter().find(|object| object.name == name) {
            return Some(ObjectRef::Satellite(object));
        }
        if let Some(object) = self.facilities.iter().find(|object| object.name == name) {
            return Some(ObjectRef::Facility(object));
        }
        if let Some(object) = self.targets.iter().find(|object| object.name == name) {
            return Some(ObjectRef::Target(object));
        }
        self.sensors.iter().find(|object| object.name == name).map(ObjectRef::Sensor)
    }

    pub fn satellite(&self, name: &str) -> Result<&Satellite, ScenarioError> {
        self.satellites.iter().find(|object| object.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))
    }

    fn next_color(&self) -> [u8; 3] {
        DEFAULT_COLORS[self.total_objects() % DEFAULT_COLORS.len()]
    }

    fn ensure_capacity(&self) -> Result<(), ScenarioError> {
        if self.total_objects() >= MAX_OBJECTS {
            return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
        }
        Ok(())
    }

    fn ensure_new_name(&self, name: &str) -> Result<(), ScenarioError> {
        validate_object_name(name)?;
        if self.has_name(name) {
            return Err(ScenarioError::DuplicateObject(name.to_string()));
        }
        Ok(())
    }

    /// Reconfigure a satellite's parent body and non-Earth orbit representation.
    pub fn configure_satellite_orbit(
        &mut self,
        name: &str,
        body: BodyId,
        elements: Option<OrbitElements>,
        spk_target: Option<i32>,
    ) -> Result<(), ScenarioError> {
        if let Some(elements) = elements.as_ref() {
            elements.validate()?;
        }
        if body == BodyId::Earth {
            if elements.is_some() || spk_target.is_some() {
                return Err(ScenarioError::InvalidValue("Earth satellites use a TLE, not orbit/spkTarget".to_string()));
            }
        } else if elements.is_none() && spk_target.is_none() {
            return Err(ScenarioError::InvalidValue("non-Earth satellite needs orbit elements or an SPK target".to_string()));
        }
        let satellite =
            self.satellites.iter_mut().find(|satellite| satellite.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        satellite.body = body;
        satellite.elements = elements;
        satellite.spk_target = spk_target;
        if body != BodyId::Earth {
            satellite.tle = synthetic_tle(name, body, elements);
            satellite.propagator = Propagator::TwoBody;
            satellite.hpop = None;
        }
        Ok(())
    }
    /// Create a satellite from two TLE lines. The name must be unique and path-safe.
    pub fn add_satellite(&mut self, name: &str, line1: &str, line2: &str, color: Option<[u8; 3]>) -> Result<&Satellite, ScenarioError> {
        self.ensure_new_name(name)?;
        self.ensure_capacity()?;
        if line1.len() > MAX_TLE_LINE_BYTES || line2.len() > MAX_TLE_LINE_BYTES {
            return Err(ScenarioError::Corrupt("TLE line too long".to_string()));
        }
        let tle = Tle::parse(name, line1, line2)?;
        let color = color.unwrap_or_else(|| self.next_color());
        self.satellites.push(Satellite {
            name: name.to_string(),
            body: BodyId::Earth,
            tle,
            elements: None,
            spk_target: None,
            color,
            propagator: Propagator::Sgp4,
            hpop: None,
        });
        self.satellites.last().ok_or_else(|| ScenarioError::Corrupt("satellite disappeared".to_string()))
    }

    /// Create a non-Earth satellite from classical elements and/or an SPK target id.
    pub fn add_satellite_orbit(
        &mut self,
        name: &str,
        body: BodyId,
        elements: Option<OrbitElements>,
        spk_target: Option<i32>,
        color: Option<[u8; 3]>,
    ) -> Result<&Satellite, ScenarioError> {
        self.ensure_new_name(name)?;
        self.ensure_capacity()?;
        if body == BodyId::Earth {
            return Err(ScenarioError::InvalidValue("Earth satellites use add_satellite with a TLE".to_string()));
        }
        if let Some(elements) = elements.as_ref() {
            elements.validate()?;
        }
        if elements.is_none() && spk_target.is_none() {
            return Err(ScenarioError::InvalidValue("non-Earth satellite needs orbit elements or an SPK target".to_string()));
        }
        let tle = synthetic_tle(name, body, elements);
        let color = color.unwrap_or_else(|| self.next_color());
        self.satellites.push(Satellite {
            name: name.to_string(),
            body,
            tle,
            elements,
            spk_target,
            color,
            propagator: Propagator::TwoBody,
            hpop: None,
        });
        self.satellites.last().ok_or_else(|| ScenarioError::Corrupt("satellite disappeared".to_string()))
    }

    pub fn add_facility_on_body(
        &mut self,
        name: &str,
        body: BodyId,
        lat_deg: f64,
        lon_deg: f64,
        height_km: f64,
        color: Option<[u8; 3]>,
    ) -> Result<&Facility, ScenarioError> {
        self.ensure_new_name(name)?;
        self.ensure_capacity()?;
        validate_ground_position(lat_deg, lon_deg, height_km)?;
        let color = color.unwrap_or_else(|| self.next_color());
        self.facilities.push(Facility { name: name.to_string(), body, lat_deg, lon_deg, height_km, elevation_mask_deg: 0.0, color });
        self.facilities.last().ok_or_else(|| ScenarioError::Corrupt("facility disappeared".to_string()))
    }

    pub fn add_target_on_body(
        &mut self,
        name: &str,
        body: BodyId,
        lat_deg: f64,
        lon_deg: f64,
        height_km: f64,
        color: Option<[u8; 3]>,
    ) -> Result<&Target, ScenarioError> {
        self.ensure_new_name(name)?;
        self.ensure_capacity()?;
        validate_ground_position(lat_deg, lon_deg, height_km)?;
        let color = color.unwrap_or_else(|| self.next_color());
        self.targets.push(Target { name: name.to_string(), body, lat_deg, lon_deg, height_km, elevation_mask_deg: 0.0, color });
        self.targets.last().ok_or_else(|| ScenarioError::Corrupt("target disappeared".to_string()))
    }
    pub fn add_facility(
        &mut self,
        name: &str,
        lat_deg: f64,
        lon_deg: f64,
        height_km: f64,
        color: Option<[u8; 3]>,
    ) -> Result<&Facility, ScenarioError> {
        self.ensure_new_name(name)?;
        self.ensure_capacity()?;
        validate_ground_position(lat_deg, lon_deg, height_km)?;
        let color = color.unwrap_or_else(|| self.next_color());
        self.facilities.push(Facility { name: name.to_string(), body: BodyId::Earth, lat_deg, lon_deg, height_km, elevation_mask_deg: 0.0, color });
        self.facilities.last().ok_or_else(|| ScenarioError::Corrupt("facility disappeared".to_string()))
    }

    pub fn add_target(&mut self, name: &str, lat_deg: f64, lon_deg: f64, height_km: f64, color: Option<[u8; 3]>) -> Result<&Target, ScenarioError> {
        self.ensure_new_name(name)?;
        self.ensure_capacity()?;
        validate_ground_position(lat_deg, lon_deg, height_km)?;
        let color = color.unwrap_or_else(|| self.next_color());
        self.targets.push(Target { name: name.to_string(), body: BodyId::Earth, lat_deg, lon_deg, height_km, elevation_mask_deg: 0.0, color });
        self.targets.last().ok_or_else(|| ScenarioError::Corrupt("target disappeared".to_string()))
    }

    /// M0-M3 sensor creation shorthand: cone field of view with a fixed boresight.
    pub fn add_sensor(
        &mut self,
        name: &str,
        parent: &str,
        half_angle_deg: f64,
        az_deg: f64,
        el_deg: f64,
        color: Option<[u8; 3]>,
    ) -> Result<&Sensor, ScenarioError> {
        self.add_sensor_with_fov(name, parent, SensorFov::Cone { half_angle_deg }, Boresight::Fixed { az_deg, el_deg }, color)
    }

    pub fn add_sensor_with_fov(
        &mut self,
        name: &str,
        parent: &str,
        fov: SensorFov,
        boresight: Boresight,
        color: Option<[u8; 3]>,
    ) -> Result<&Sensor, ScenarioError> {
        self.ensure_new_name(name)?;
        self.ensure_capacity()?;
        validate_object_name(parent)?;
        if !self.satellites.iter().any(|object| object.name == parent) && !self.facilities.iter().any(|object| object.name == parent) {
            return Err(ScenarioError::InvalidParent(parent.to_string()));
        }
        validate_fov(&fov)?;
        validate_boresight(&boresight)?;
        if let Boresight::Tracking { target } = &boresight {
            self.validate_tracking_target(target)?;
        }
        let color = color.unwrap_or_else(|| self.next_color());
        self.sensors.push(Sensor::new(name.to_string(), parent.to_string(), fov, boresight, color));
        self.sensors.last().ok_or_else(|| ScenarioError::Corrupt("sensor disappeared".to_string()))
    }

    /// Update an existing sensor's FOV and/or boresight (already resolved by the caller).
    pub fn set_sensor(&mut self, name: &str, fov: SensorFov, boresight: Boresight) -> Result<ObjectInfo, ScenarioError> {
        validate_fov(&fov)?;
        validate_boresight(&boresight)?;
        if let Boresight::Tracking { target } = &boresight {
            self.validate_tracking_target(target)?;
        }
        let sensor = self.sensors.iter_mut().find(|sensor| sensor.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        sensor.fov = fov;
        sensor.boresight = boresight;
        sensor.sync_legacy();
        Ok(object_info_sensor(sensor))
    }

    pub fn set_facility(
        &mut self,
        name: &str,
        lat_deg: f64,
        lon_deg: f64,
        height_km: f64,
        elevation_mask_deg: f64,
        color: Option<[u8; 3]>,
    ) -> Result<ObjectInfo, ScenarioError> {
        validate_ground_position(lat_deg, lon_deg, height_km)?;
        validate_elevation_mask(elevation_mask_deg)?;
        let facility =
            self.facilities.iter_mut().find(|facility| facility.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        facility.lat_deg = lat_deg;
        facility.lon_deg = lon_deg;
        facility.height_km = height_km;
        facility.elevation_mask_deg = elevation_mask_deg;
        if let Some(color) = color {
            facility.color = color;
        }
        let info = ObjectInfo { name: facility.name.clone(), kind: ObjectKind::Facility, parent: None, color: facility.color };
        Ok(info)
    }

    pub fn set_target(
        &mut self,
        name: &str,
        lat_deg: f64,
        lon_deg: f64,
        height_km: f64,
        elevation_mask_deg: f64,
        color: Option<[u8; 3]>,
    ) -> Result<ObjectInfo, ScenarioError> {
        validate_ground_position(lat_deg, lon_deg, height_km)?;
        validate_elevation_mask(elevation_mask_deg)?;
        let target = self.targets.iter_mut().find(|target| target.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        target.lat_deg = lat_deg;
        target.lon_deg = lon_deg;
        target.height_km = height_km;
        target.elevation_mask_deg = elevation_mask_deg;
        if let Some(color) = color {
            target.color = color;
        }
        let info = ObjectInfo { name: target.name.clone(), kind: ObjectKind::Target, parent: None, color: target.color };
        Ok(info)
    }

    pub fn set_access_settings(&mut self, access: AccessSettings) -> Result<AccessSettings, ScenarioError> {
        access.validate()?;
        self.access = access;
        Ok(access)
    }

    fn validate_tracking_target(&self, target: &str) -> Result<(), ScenarioError> {
        validate_object_name(target)?;
        match self.object(target).map(ObjectRef::kind) {
            Some(ObjectKind::Satellite | ObjectKind::Facility | ObjectKind::Target) => Ok(()),
            Some(ObjectKind::Sensor) => Err(ScenarioError::InvalidParent(target.to_string())),
            None => Err(ScenarioError::UnknownObject(target.to_string())),
        }
    }

    /// Remove an object; removing a satellite/facility also removes its sensors.
    pub fn remove_object(&mut self, name: &str) -> Result<Vec<ObjectInfo>, ScenarioError> {
        let info = self.object(name).map(ObjectRef::info).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        let children: Vec<ObjectInfo> =
            self.sensors.iter().filter(|sensor| sensor.parent == name || sensor.boresight.target() == Some(name)).map(object_info_sensor).collect();
        match info.kind {
            ObjectKind::Satellite => self.satellites.retain(|object| object.name != name),
            ObjectKind::Facility => self.facilities.retain(|object| object.name != name),
            ObjectKind::Target => self.targets.retain(|object| object.name != name),
            ObjectKind::Sensor => self.sensors.retain(|object| object.name != name),
        }
        self.sensors.retain(|sensor| sensor.parent != name && sensor.boresight.target() != Some(name));
        let mut removed = Vec::with_capacity(1 + children.len());
        removed.push(info);
        removed.extend(children);
        Ok(removed)
    }

    /// M0-compatible satellite removal; child sensors are removed with it.
    pub fn remove_satellite(&mut self, name: &str) -> Result<Satellite, ScenarioError> {
        if self.object(name).map(ObjectRef::kind) != Some(ObjectKind::Satellite) {
            return Err(ScenarioError::UnknownObject(name.to_string()));
        }
        self.sensors.retain(|sensor| sensor.parent != name && sensor.boresight.target() != Some(name));
        let index = self.satellites.iter().position(|object| object.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        Ok(self.satellites.remove(index))
    }

    /// Rename an object; sensors follow a renamed satellite/facility parent.
    pub fn rename_object(&mut self, name: &str, new_name: &str) -> Result<ObjectInfo, ScenarioError> {
        if name == new_name {
            return self.object(name).map(ObjectRef::info).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()));
        }
        let kind = self.object(name).map(ObjectRef::kind).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        validate_object_name(new_name)?;
        if self.has_name(new_name) {
            return Err(ScenarioError::DuplicateObject(new_name.to_string()));
        }
        match kind {
            ObjectKind::Satellite => {
                if let Some(object) = self.satellites.iter_mut().find(|object| object.name == name) {
                    object.name = new_name.to_string();
                }
            }
            ObjectKind::Facility => {
                if let Some(object) = self.facilities.iter_mut().find(|object| object.name == name) {
                    object.name = new_name.to_string();
                }
            }
            ObjectKind::Target => {
                if let Some(object) = self.targets.iter_mut().find(|object| object.name == name) {
                    object.name = new_name.to_string();
                }
            }
            ObjectKind::Sensor => {
                if let Some(object) = self.sensors.iter_mut().find(|object| object.name == name) {
                    object.name = new_name.to_string();
                }
            }
        }
        if matches!(kind, ObjectKind::Satellite | ObjectKind::Facility) {
            for sensor in &mut self.sensors {
                if sensor.parent == name {
                    sensor.parent = new_name.to_string();
                }
            }
        }
        for sensor in &mut self.sensors {
            if let Boresight::Tracking { target } = &mut sensor.boresight {
                if target == name {
                    *target = new_name.to_string();
                }
            }
        }
        self.object(new_name).map(ObjectRef::info).ok_or_else(|| ScenarioError::Corrupt("renamed object disappeared".to_string()))
    }

    /// ICRF position (km) for any object at minutes after the scenario epoch.
    pub fn state_eci(&self, name: &str, minutes: f64) -> Result<Vec3, ScenarioError> {
        self.object_state(name, Frame::Icrf, minutes).map(|state| state.position)
    }

    fn object_parent_body(&self, object: ObjectRef<'_>) -> Result<BodyId, ScenarioError> {
        match object {
            ObjectRef::Satellite(satellite) => Ok(satellite.body),
            ObjectRef::Facility(facility) => Ok(facility.body),
            ObjectRef::Target(target) => Ok(target.body),
            ObjectRef::Sensor(sensor) => self
                .satellites
                .iter()
                .find(|host| host.name == sensor.parent)
                .map(|host| host.body)
                .or_else(|| self.facilities.iter().find(|host| host.name == sensor.parent).map(|host| host.body))
                .ok_or_else(|| ScenarioError::InvalidParent(sensor.parent.clone())),
        }
    }

    fn surface_offset(body: BodyId, lat_deg: f64, lon_deg: f64, height_km: f64) -> Vec3 {
        let lat = lat_deg.to_radians();
        let lon = lon_deg.to_radians();
        let (a, b) = body.reference_ellipsoid_km().unwrap_or((body.radius_km(), body.radius_km()));
        let e2 = 1.0 - b * b / (a * a);
        let n = a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
        Vec3::new((n + height_km) * lat.cos() * lon.cos(), (n + height_km) * lat.cos() * lon.sin(), (n * (1.0 - e2) + height_km) * lat.sin())
    }
    /// Position (km) of an object in the requested frame, using the scenario EOP when present.
    pub fn object_state(&self, name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
        self.object_state_in_origin(name, frame, minutes, Origin::Geocentric)
    }

    /// User-defined non-Earth Kepler orbit relative to its host in ICRF axes.
    /// This contains no host ephemeris or origin translation.
    pub fn host_relative_orbit_state(&self, name: &str, minutes: f64) -> Result<(Vec3, Vec3), ScenarioError> {
        let satellite = self.satellite(name)?;
        if satellite.body == BodyId::Earth || satellite.spk_target.is_some() {
            return Err(ScenarioError::InvalidValue(format!("{name}: no selected host-relative elements")));
        }
        let elements = satellite.elements.ok_or_else(|| ScenarioError::NoState(name.to_string()))?;
        elements.validate()?;
        let time = self.time_at(minutes)?;
        let (position, velocity) = orbital_elements_state(&elements, satellite.body.mu_km3_s2(), time.0 - self.epoch.0)?;
        if [position, velocity].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
            return Err(ScenarioError::InvalidValue(format!("{name}: non-finite host-relative orbit state")));
        }
        Ok((position, velocity))
    }

    /// Object state in a global origin (geocentric default, or heliocentric). Non-ICRF frames
    /// are only valid for geocentric Earth objects.
    pub fn object_state_in_origin(&self, name: &str, frame: Frame, minutes: f64, origin: Origin) -> Result<ObjectState, ScenarioError> {
        let position = self.position_in_frame_in_origin(name, frame, minutes, origin)?;
        let dt_minutes = 0.5 / 60.0;
        let before = self.position_in_frame_in_origin(name, frame, minutes - dt_minutes, origin)?;
        let after = self.position_in_frame_in_origin(name, frame, minutes + dt_minutes, origin)?;
        let velocity = (after - before).scale(1.0); // km / s over the 1 s central difference
        let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        let parent_body = self.object_parent_body(object)?;
        Ok(ObjectState { position, velocity, frame, body: self.central_body, parent_body })
    }

    /// Body-fixed state of an object relative to its parent body. The returned `frame` is
    /// `Frame::Fixed` as a marker (the frames crate has no generic body-fixed variant); callers
    /// should label it with the object's parent body. Earth uses the renderer's ITRF/EOP path;
    /// other bodies use the ephem IAU body-fixed attitude.
    pub fn object_state_body_fixed(&self, name: &str, minutes: f64) -> Result<ObjectState, ScenarioError> {
        let position = self.body_fixed_position(name, minutes)?;
        let dt_minutes = 0.5 / 60.0;
        let before = self.body_fixed_position(name, minutes - dt_minutes)?;
        let after = self.body_fixed_position(name, minutes + dt_minutes)?;
        let velocity = after - before;
        let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        let parent_body = self.object_parent_body(object)?;
        Ok(ObjectState { position, velocity, frame: Frame::Fixed, body: self.central_body, parent_body })
    }

    fn body_fixed_position(&self, name: &str, minutes: f64) -> Result<Vec3, ScenarioError> {
        let time = self.time_at(minutes)?;
        let eop = self.eop.clone().unwrap_or_default();
        let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        let parent_body = self.object_parent_body(object)?;
        let global = self.position_in_frame(name, Frame::Icrf, minutes)?;
        let origin = self.body_origin_icrf(parent_body, minutes)?;
        let relative = global - origin;
        if parent_body == BodyId::Earth {
            return Ok(stkcraft_frames::transform(Frame::Icrf, Frame::Itrf, relative, time, &eop)?);
        }
        BodyFrame::body_fixed(parent_body)
            .transform_from_icrf(relative, time)
            .map_err(|error| ScenarioError::InvalidValue(format!("body-fixed frame: {error}")))
    }
    fn position_in_frame(&self, name: &str, frame: Frame, minutes: f64) -> Result<Vec3, ScenarioError> {
        self.position_in_frame_in_origin(name, frame, minutes, Origin::Geocentric)
    }

    fn position_in_frame_in_origin(&self, name: &str, frame: Frame, minutes: f64, origin: Origin) -> Result<Vec3, ScenarioError> {
        let time = self.time_at(minutes)?;
        let eop = self.eop.clone().unwrap_or_default();
        let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        // Scenario has no kernel graph. An explicitly selected SPK must be
        // resolved by a kernel-aware service; stored TLE/elements are not a fallback.
        if matches!(object, ObjectRef::Satellite(satellite) if satellite.spk_target.is_some()) {
            return Err(ScenarioError::InvalidValue(format!("{name}: selected SPK state requires a kernel-aware service")));
        }
        if let ObjectRef::Sensor(sensor) = object {
            let host = self.object(&sensor.parent).ok_or_else(|| ScenarioError::InvalidParent(sensor.parent.clone()))?;
            // Only a satellite or facility may host a sensor, bounding attachment traversal to one step.
            if !matches!(host, ObjectRef::Satellite(_) | ObjectRef::Facility(_)) {
                return Err(ScenarioError::InvalidParent(sensor.parent.clone()));
            }
            return self.position_in_frame_in_origin(&sensor.parent, frame, minutes, origin);
        }
        let parent_body = self.object_parent_body(object)?;
        if origin == Origin::Ssb {
            return Err(ScenarioError::InvalidValue("solar-system barycentric origin is not implemented".to_string()));
        }
        if origin != Origin::Geocentric {
            if frame != Frame::Icrf {
                return Err(ScenarioError::InvalidValue("heliocentric states support only the ICRF frame".to_string()));
            }
            // Heliocentric = geocentric ICRF + Earth's heliocentric position (Earth_helio = -Sun_geo).
            let earth_origin = self.body_origin(BodyId::Earth, origin, minutes)?;
            return Ok(self.position_in_frame(name, Frame::Icrf, minutes)? + earth_origin);
        }
        if parent_body != BodyId::Earth {
            if frame != Frame::Icrf {
                return Err(ScenarioError::InvalidValue("non-Earth objects support only the ICRF frame".to_string()));
            }
            let origin = self.body_origin_icrf(parent_body, minutes)?;
            let relative = match object {
                ObjectRef::Satellite(satellite) => {
                    let Some(elements) = satellite.elements else {
                        return Err(ScenarioError::NoState(name.to_string()));
                    };
                    orbital_elements_state(&elements, parent_body.mu_km3_s2(), time.0 - self.epoch.0)?.0
                }
                ObjectRef::Facility(facility) => BodyFrame::body_fixed(parent_body)
                    .transform_to_icrf(Self::surface_offset(parent_body, facility.lat_deg, facility.lon_deg, facility.height_km), time)
                    .map_err(|error| ScenarioError::InvalidValue(format!("body-fixed frame: {error}")))?,
                ObjectRef::Target(target) => BodyFrame::body_fixed(parent_body)
                    .transform_to_icrf(Self::surface_offset(parent_body, target.lat_deg, target.lon_deg, target.height_km), time)
                    .map_err(|error| ScenarioError::InvalidValue(format!("body-fixed frame: {error}")))?,
                ObjectRef::Sensor(_) => return Err(ScenarioError::NoState(name.to_string())),
            };
            return Ok(origin + relative);
        }
        match object {
            ObjectRef::Satellite(satellite) => {
                let teme = self.satellite_position(satellite, minutes)?;
                Ok(stkcraft_frames::transform(Frame::Teme, frame, teme, time, &eop)?)
            }
            ObjectRef::Facility(facility) => {
                let ecef = stkcraft_frames::geodetic_to_ecef(facility.lat_deg.to_radians(), facility.lon_deg.to_radians(), facility.height_km);
                Ok(stkcraft_frames::transform(Frame::Ecef, frame, ecef, time, &eop)?)
            }
            ObjectRef::Target(target) => {
                let ecef = stkcraft_frames::geodetic_to_ecef(target.lat_deg.to_radians(), target.lon_deg.to_radians(), target.height_km);
                Ok(stkcraft_frames::transform(Frame::Ecef, frame, ecef, time, &eop)?)
            }
            ObjectRef::Sensor(_) => Err(ScenarioError::NoState(name.to_string())),
        }
    }
    /// Geodetic subpoint (latitude, longitude, altitude km) at minutes after the epoch.
    /// Geodetic latitude and longitude in degrees, and height in kilometres.
    pub fn object_subpoint(&self, name: &str, minutes: f64) -> Result<(f64, f64, f64), ScenarioError> {
        match self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))? {
            ObjectRef::Satellite(_) => {
                let ecef = self.position_in_frame(name, Frame::Ecef, minutes)?;
                let (lat, lon, height) = stkcraft_frames::ecef_to_geodetic(ecef);
                Ok((lat.to_degrees(), lon.to_degrees(), height))
            }
            ObjectRef::Facility(facility) => Ok((facility.lat_deg, facility.lon_deg, facility.height_km)),
            ObjectRef::Target(target) => Ok((target.lat_deg, target.lon_deg, target.height_km)),
            ObjectRef::Sensor(_) => Err(ScenarioError::NoState(name.to_string())),
        }
    }

    fn satellite_position(&self, satellite: &Satellite, minutes: f64) -> Result<Vec3, ScenarioError> {
        if satellite.body != BodyId::Earth {
            let Some(elements) = satellite.elements else {
                return Err(ScenarioError::NoState(satellite.name.clone()));
            };
            let time = self.time_at(minutes)?;
            return Ok(orbital_elements_state(&elements, satellite.body.mu_km3_s2(), time.0 - self.epoch.0)?.0);
        }
        let propagator = match satellite.propagator {
            Propagator::Sgp4 => stkcraft_astro::Propagator::Sgp4,
            Propagator::TwoBody => stkcraft_astro::Propagator::TwoBody,
            Propagator::J2 => stkcraft_astro::Propagator::J2,
            Propagator::J4 => stkcraft_astro::Propagator::J4,
            Propagator::Hpop => stkcraft_astro::Propagator::Hpop(satellite.hpop.unwrap_or_default().into_astro()),
        };
        let time = self.time_at(minutes)?;
        let tle_epoch = stkcraft_astro::tle_epoch_tai(&satellite.tle)?;
        // The public scenario time is relative to its epoch; every TLE propagator,
        // including HPOP's force model, is anchored to the TLE reference instant.
        let tle_minutes = (time.0 - tle_epoch.0) / 60.0;
        Ok(astro_propagate(&satellite.tle, &propagator, tle_minutes)?.position_km)
    }

    /// Position (km) of a parent body at the scenario time in the requested global origin.
    pub fn body_origin(&self, body: BodyId, origin: Origin, minutes: f64) -> Result<Vec3, ScenarioError> {
        let time = self.time_at(minutes)?;
        body.state(origin, time).map(|state| state.position_icrf_km).map_err(|error| ScenarioError::InvalidValue(format!("body position: {error}")))
    }

    /// Geocentric convenience wrapper used by existing callers.
    pub fn body_origin_icrf(&self, body: BodyId, minutes: f64) -> Result<Vec3, ScenarioError> {
        self.body_origin(body, Origin::Geocentric, minutes)
    }

    fn time_at(&self, minutes: f64) -> Result<TaiSeconds, ScenarioError> {
        if !minutes.is_finite() {
            return Err(ScenarioError::InvalidValue("time is not finite".to_string()));
        }
        let seconds = self.epoch.0 + minutes * 60.0;
        if !seconds.is_finite() {
            return Err(ScenarioError::InvalidValue("time is out of range".to_string()));
        }
        Ok(TaiSeconds(seconds))
    }

    /// Serialise to the current (v3) .stkcraft JSON form.
    pub fn to_json_bytes(&self) -> Result<Vec<u8>, ScenarioError> {
        if self.total_objects() > MAX_OBJECTS {
            return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
        }
        validate_scenario_times(self.epoch, self.start, self.stop)?;
        validate_policy(&self.policy_id, self.policy_version)?;
        if let Some(eop) = self.eop.as_ref() {
            eop.validate()?;
        }
        self.access.validate()?;
        let mut objects = Vec::with_capacity(self.total_objects());
        for satellite in &self.satellites {
            objects.push(ObjectFile {
                kind: "satellite".to_string(),
                name: satellite.name.clone(),
                color: satellite.color,
                body: Some(body_slug(satellite.body)),
                tle: if satellite.body == BodyId::Earth { Some([satellite.tle.line1.clone(), satellite.tle.line2.clone()]) } else { None },
                orbit: satellite.elements,
                spk_target: satellite.spk_target,
                propagator: Some(satellite.propagator),
                hpop: satellite.hpop,
                ..ObjectFile::default()
            });
        }
        for facility in &self.facilities {
            objects.push(ObjectFile {
                kind: "facility".to_string(),
                name: facility.name.clone(),
                color: facility.color,
                body: Some(body_slug(facility.body)),
                lat_deg: Some(facility.lat_deg),
                lon_deg: Some(facility.lon_deg),
                height_km: Some(facility.height_km),
                elevation_mask_deg: Some(facility.elevation_mask_deg),
                ..ObjectFile::default()
            });
        }
        for target in &self.targets {
            objects.push(ObjectFile {
                kind: "target".to_string(),
                name: target.name.clone(),
                color: target.color,
                body: Some(body_slug(target.body)),
                lat_deg: Some(target.lat_deg),
                lon_deg: Some(target.lon_deg),
                height_km: Some(target.height_km),
                elevation_mask_deg: Some(target.elevation_mask_deg),
                ..ObjectFile::default()
            });
        }
        for sensor in &self.sensors {
            objects.push(ObjectFile {
                kind: "sensor".to_string(),
                name: sensor.name.clone(),
                color: sensor.color,
                parent: Some(sensor.parent.clone()),
                fov: Some(fov_file(&sensor.fov)),
                boresight: Some(boresight_file(&sensor.boresight)),
                ..ObjectFile::default()
            });
        }
        let file = V6File {
            schema_version: SCENARIO_SCHEMA_VERSION,
            name: self.name.clone(),
            epoch_tai: self.epoch.0,
            start_tai: self.start.0,
            stop_tai: self.stop.0,
            policy_id: self.policy_id.clone(),
            policy_version: self.policy_version,
            central_body: self.central_body,
            display_frame: self.display_frame.as_str().to_string(),
            eop: self.eop.as_ref().map(|eop| EopFile::from_eop(eop.clone())),
            display: self.display,
            access: self.access,
            objects,
        };
        let bytes = serde_json::to_vec(&file).map_err(|err| ScenarioError::Corrupt(err.to_string()))?;
        if bytes.len() as u64 > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: bytes.len() as u64, limit: MAX_SCENARIO_BYTES });
        }
        Ok(bytes)
    }

    /// Parse a v3 document, or migrate a v2 (M1) or v1 (satellites-only) document.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, ScenarioError> {
        if bytes.len() as u64 > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: bytes.len() as u64, limit: MAX_SCENARIO_BYTES });
        }
        let peek: VersionPeek = serde_json::from_slice(bytes).map_err(|err| ScenarioError::Corrupt(err.to_string()))?;
        match peek.schema_version {
            SCENARIO_SCHEMA_VERSION
            | LEGACY_M5_SCENARIO_SCHEMA_VERSION
            | LEGACY_M4_SCENARIO_SCHEMA_VERSION
            | LEGACY_M3_SCENARIO_SCHEMA_VERSION
            | LEGACY_M2_SCENARIO_SCHEMA_VERSION => {
                let file: V6File = serde_json::from_slice(bytes).map_err(|err| ScenarioError::Corrupt(err.to_string()))?;
                Self::from_v3(file)
            }
            LEGACY_M1_SCENARIO_SCHEMA_VERSION => {
                let file: V2File = serde_json::from_slice(bytes).map_err(|err| ScenarioError::Corrupt(err.to_string()))?;
                Self::from_v2(file)
            }
            LEGACY_SCENARIO_SCHEMA_VERSION => {
                let file: V1File = serde_json::from_slice(bytes).map_err(|err| ScenarioError::Corrupt(err.to_string()))?;
                Self::from_v1(file)
            }
            version => Err(ScenarioError::UnsupportedSchema(version)),
        }
    }

    fn from_v1(file: V1File) -> Result<Self, ScenarioError> {
        validate_object_name(&file.name).map_err(|_| ScenarioError::Corrupt("invalid scenario name".to_string()))?;
        let epoch = TaiSeconds(file.epoch_tai);
        let start = TaiSeconds(file.start_tai);
        let stop = TaiSeconds(file.stop_tai);
        validate_scenario_times(epoch, start, stop)?;
        if file.satellites.len() > MAX_OBJECTS {
            return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
        }
        let mut names = HashSet::with_capacity(file.satellites.len());
        let mut satellites = Vec::with_capacity(file.satellites.len());
        for satellite in file.satellites {
            validate_object_name(&satellite.name)?;
            if !names.insert(satellite.name.clone()) {
                return Err(ScenarioError::DuplicateObject(satellite.name));
            }
            if satellite.tle[0].len() > MAX_TLE_LINE_BYTES || satellite.tle[1].len() > MAX_TLE_LINE_BYTES {
                return Err(ScenarioError::Corrupt("TLE line too long".to_string()));
            }
            let tle = Tle::parse(&satellite.name, &satellite.tle[0], &satellite.tle[1])?;
            satellites.push(Satellite {
                name: satellite.name,
                body: BodyId::Earth,
                tle,
                elements: None,
                spk_target: None,
                color: satellite.color,
                propagator: Propagator::Sgp4,
                hpop: None,
            });
        }
        let (policy_id, policy_version) = default_policy();
        Ok(Self {
            name: file.name,
            epoch,
            start,
            stop,
            policy_id,
            policy_version,
            central_body: CentralBody::Earth,
            display_frame: Frame::Icrf,
            eop: None,
            display: DisplaySettings::default(),
            access: AccessSettings::default(),
            satellites,
            facilities: Vec::new(),
            targets: Vec::new(),
            sensors: Vec::new(),
        })
    }

    fn from_v2(file: V2File) -> Result<Self, ScenarioError> {
        Self::from_parts(
            file.name,
            TaiSeconds(file.epoch_tai),
            TaiSeconds(file.start_tai),
            TaiSeconds(file.stop_tai),
            file.policy_id,
            file.policy_version,
            CentralBody::Earth,
            Frame::Icrf,
            None,
            file.display,
            AccessSettings::default(),
            file.objects,
        )
    }

    fn from_v3(file: V6File) -> Result<Self, ScenarioError> {
        let display_frame = Frame::parse(&file.display_frame)?;
        let eop = match file.eop {
            Some(eop) => {
                let eop = eop.to_eop();
                eop.validate()?;
                Some(eop)
            }
            None => None,
        };
        Self::from_parts(
            file.name,
            TaiSeconds(file.epoch_tai),
            TaiSeconds(file.start_tai),
            TaiSeconds(file.stop_tai),
            file.policy_id,
            file.policy_version,
            file.central_body,
            display_frame,
            eop,
            file.display,
            file.access,
            file.objects,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        name: String,
        epoch: TaiSeconds,
        start: TaiSeconds,
        stop: TaiSeconds,
        policy_id: String,
        policy_version: u32,
        central_body: CentralBody,
        display_frame: Frame,
        eop: Option<Eop>,
        display: DisplaySettings,
        access: AccessSettings,
        objects: Vec<ObjectFile>,
    ) -> Result<Self, ScenarioError> {
        validate_object_name(&name).map_err(|_| ScenarioError::Corrupt("invalid scenario name".to_string()))?;
        validate_scenario_times(epoch, start, stop)?;
        validate_policy(&policy_id, policy_version)?;
        if let Some(eop) = eop.as_ref() {
            eop.validate()?;
        }
        access.validate()?;
        if objects.len() > MAX_OBJECTS {
            return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
        }
        let mut names = HashSet::with_capacity(objects.len());
        let mut satellites = Vec::new();
        let mut facilities = Vec::new();
        let mut targets = Vec::new();
        let mut sensors = Vec::new();
        for object in objects {
            validate_object_name(&object.name)?;
            if !names.insert(object.name.clone()) {
                return Err(ScenarioError::DuplicateObject(object.name));
            }
            match object.kind.as_str() {
                "satellite" => {
                    reject_fields(&object, true, false, false, true, false)?;
                    reject_ground_extras(&object)?;
                    reject_sensor_extras(&object)?;
                    let body = parse_object_body(object.body.as_deref())?;
                    let elements = object.orbit;
                    if let Some(elements) = elements.as_ref() {
                        elements.validate()?;
                    }
                    let spk_target = object.spk_target;
                    if let Some(hpop) = object.hpop {
                        hpop.validate()?;
                    }
                    let tle = if body == BodyId::Earth {
                        if elements.is_some() || spk_target.is_some() {
                            return Err(ScenarioError::Corrupt("Earth satellites use TLE, not orbit/spkTarget".to_string()));
                        }
                        let tle = object.tle.ok_or_else(|| ScenarioError::Corrupt("satellite is missing tle".to_string()))?;
                        if tle[0].len() > MAX_TLE_LINE_BYTES || tle[1].len() > MAX_TLE_LINE_BYTES {
                            return Err(ScenarioError::Corrupt("TLE line too long".to_string()));
                        }
                        Tle::parse(&object.name, &tle[0], &tle[1])?
                    } else {
                        if object.tle.is_some() {
                            return Err(ScenarioError::Corrupt("non-Earth satellites must not store a TLE".to_string()));
                        }
                        if elements.is_none() && spk_target.is_none() {
                            return Err(ScenarioError::Corrupt("non-Earth satellite needs orbit or spkTarget".to_string()));
                        }
                        synthetic_tle(&object.name, body, elements)
                    };
                    satellites.push(Satellite {
                        name: object.name,
                        body,
                        tle,
                        elements,
                        spk_target,
                        color: object.color,
                        propagator: object.propagator.unwrap_or_default(),
                        hpop: object.hpop,
                    });
                }
                "facility" => {
                    reject_fields(&object, false, true, false, false, false)?;
                    reject_satellite_fields(&object)?;
                    reject_sensor_extras(&object)?;
                    let (lat, lon, height) = ground_fields(&object)?;
                    validate_ground_position(lat, lon, height)?;
                    let elevation_mask_deg = object.elevation_mask_deg.unwrap_or(0.0);
                    validate_elevation_mask(elevation_mask_deg)?;
                    facilities.push(Facility {
                        name: object.name,
                        body: parse_object_body(object.body.as_deref())?,
                        lat_deg: lat,
                        lon_deg: lon,
                        height_km: height,
                        elevation_mask_deg,
                        color: object.color,
                    });
                }
                "target" => {
                    reject_fields(&object, false, false, true, false, false)?;
                    reject_satellite_fields(&object)?;
                    reject_sensor_extras(&object)?;
                    let (lat, lon, height) = ground_fields(&object)?;
                    validate_ground_position(lat, lon, height)?;
                    let elevation_mask_deg = object.elevation_mask_deg.unwrap_or(0.0);
                    validate_elevation_mask(elevation_mask_deg)?;
                    targets.push(Target {
                        name: object.name,
                        body: parse_object_body(object.body.as_deref())?,
                        lat_deg: lat,
                        lon_deg: lon,
                        height_km: height,
                        elevation_mask_deg,
                        color: object.color,
                    });
                }
                "sensor" => {
                    reject_fields(&object, false, false, false, false, true)?;
                    reject_satellite_fields(&object)?;
                    reject_ground_extras(&object)?;
                    let parent = object.parent.clone().ok_or_else(|| ScenarioError::Corrupt("sensor is missing parent".to_string()))?;
                    validate_object_name(&parent)?;
                    let (fov, boresight) = parse_sensor_fields(&object)?;
                    sensors.push(Sensor::new(object.name, parent, fov, boresight, object.color));
                }
                other => return Err(ScenarioError::Corrupt(format!("unknown object kind {other}"))),
            }
        }
        for sensor in &sensors {
            if !satellites.iter().any(|object| object.name == sensor.parent) && !facilities.iter().any(|object| object.name == sensor.parent) {
                return Err(ScenarioError::InvalidParent(sensor.parent.clone()));
            }
            if let Boresight::Tracking { target } = &sensor.boresight {
                let is_valid_kind = satellites.iter().any(|object| object.name == *target)
                    || facilities.iter().any(|object| object.name == *target)
                    || targets.iter().any(|object| object.name == *target);
                if !is_valid_kind {
                    if sensors.iter().any(|object| object.name == *target) {
                        return Err(ScenarioError::InvalidParent(target.clone()));
                    }
                    return Err(ScenarioError::UnknownObject(target.clone()));
                }
            }
        }
        Ok(Self {
            name,
            epoch,
            start,
            stop,
            policy_id,
            policy_version,
            central_body,
            display_frame,
            eop,
            display,
            access,
            satellites,
            facilities,
            targets,
            sensors,
        })
    }

    /// Save atomically: write a sibling temporary file, fsync, then rename over path.
    pub fn save_to_path(&self, path: &Path) -> Result<u64, ScenarioError> {
        validate_scenario_path(path)?;
        let bytes = self.to_json_bytes()?;
        let size = bytes.len() as u64;
        if size > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size, limit: MAX_SCENARIO_BYTES });
        }
        let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let name = path.file_name().ok_or_else(|| ScenarioError::PathEscape(path.display().to_string()))?;
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".{}.{}.{}.tmp", name.to_string_lossy(), std::process::id(), counter));
        write_scenario_bytes(&temp, path, &bytes)?;
        Ok(size)
    }

    /// Load a .stkcraft document, rejecting oversized or path-escaping files.
    pub fn load_from_path(path: &Path) -> Result<Self, ScenarioError> {
        validate_scenario_path(path)?;
        let metadata = fs::metadata(path)?;
        if metadata.len() > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: metadata.len(), limit: MAX_SCENARIO_BYTES });
        }
        let file = File::open(path)?;
        let mut bytes = Vec::new();
        file.take(MAX_SCENARIO_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: bytes.len() as u64, limit: MAX_SCENARIO_BYTES });
        }
        Self::from_json_bytes(&bytes)
    }
}

fn object_info_sensor(sensor: &Sensor) -> ObjectInfo {
    ObjectInfo { name: sensor.name.clone(), kind: ObjectKind::Sensor, parent: Some(sensor.parent.clone()), color: sensor.color }
}

fn reject_ground_extras(object: &ObjectFile) -> Result<(), ScenarioError> {
    if object.elevation_mask_deg.is_some() {
        Err(ScenarioError::Corrupt(format!("unexpected elevationMaskDeg for object {}", object.name)))
    } else {
        Ok(())
    }
}

fn reject_sensor_extras(object: &ObjectFile) -> Result<(), ScenarioError> {
    if object.fov.is_some() || object.boresight.is_some() {
        Err(ScenarioError::Corrupt(format!("unexpected fov/boresight for object {}", object.name)))
    } else {
        Ok(())
    }
}

fn reject_satellite_fields(object: &ObjectFile) -> Result<(), ScenarioError> {
    if object.propagator.is_some() || object.hpop.is_some() {
        Err(ScenarioError::Corrupt(format!("unexpected satellite field for object {}", object.name)))
    } else {
        Ok(())
    }
}

fn reject_fields(
    object: &ObjectFile,
    satellite: bool,
    ground: bool,
    target: bool,
    _legacy_satellite: bool,
    sensor: bool,
) -> Result<(), ScenarioError> {
    let unexpected_ground = !ground && !target && (object.lat_deg.is_some() || object.lon_deg.is_some() || object.height_km.is_some());
    let unexpected_tle = !satellite && object.tle.is_some();
    let unexpected_parent = !sensor && object.parent.is_some();
    let unexpected_angles = !sensor && (object.half_angle_deg.is_some() || object.az_deg.is_some() || object.el_deg.is_some());
    if unexpected_ground || unexpected_tle || unexpected_parent || unexpected_angles {
        Err(ScenarioError::Corrupt(format!("unexpected field for object {}", object.name)))
    } else {
        Ok(())
    }
}

fn ground_fields(object: &ObjectFile) -> Result<(f64, f64, f64), ScenarioError> {
    let lat = object.lat_deg.ok_or_else(|| ScenarioError::Corrupt("ground object is missing latDeg".to_string()))?;
    let lon = object.lon_deg.ok_or_else(|| ScenarioError::Corrupt("ground object is missing lonDeg".to_string()))?;
    let height = object.height_km.ok_or_else(|| ScenarioError::Corrupt("ground object is missing heightKm".to_string()))?;
    Ok((lat, lon, height))
}

fn fov_file(fov: &SensorFov) -> SensorFovFile {
    match fov {
        SensorFov::Cone { half_angle_deg } => {
            SensorFovFile { kind: "cone".to_string(), half_angle_deg: Some(*half_angle_deg), ..SensorFovFile::default() }
        }
        SensorFov::Rectangular { half_width_deg, half_height_deg } => SensorFovFile {
            kind: "rect".to_string(),
            half_width_deg: Some(*half_width_deg),
            half_height_deg: Some(*half_height_deg),
            ..SensorFovFile::default()
        },
    }
}

fn boresight_file(boresight: &Boresight) -> BoresightFile {
    match boresight {
        Boresight::Fixed { az_deg, el_deg } => {
            BoresightFile { mode: "fixed".to_string(), az_deg: Some(*az_deg), el_deg: Some(*el_deg), ..BoresightFile::default() }
        }
        Boresight::Tracking { target } => BoresightFile { mode: "tracking".to_string(), target: Some(target.clone()), ..BoresightFile::default() },
    }
}

fn parse_object_body(text: Option<&str>) -> Result<BodyId, ScenarioError> {
    match text {
        Some(text) => BodyId::parse(text).ok_or_else(|| ScenarioError::Corrupt(format!("unknown body {text}"))),
        None => Ok(BodyId::Earth),
    }
}

fn synthetic_tle(name: &str, body: BodyId, elements: Option<OrbitElements>) -> Tle {
    let elements = elements.unwrap_or(OrbitElements {
        semi_major_axis_km: body.reference_ellipsoid_km().map_or(body.radius_km(), |(equatorial, _)| equatorial) + 1_000.0,
        eccentricity: 0.0,
        inclination_deg: 0.0,
        raan_deg: 0.0,
        arg_perigee_deg: 0.0,
        true_anomaly_deg: 0.0,
    });
    let mean_motion_rev_day = (body.mu_km3_s2() / elements.semi_major_axis_km.powi(3)).sqrt() * 86_400.0 / std::f64::consts::TAU;
    Tle {
        name: name.to_string(),
        line1: "non-Earth orbit (elements)".to_string(),
        line2: "non-Earth orbit (elements)".to_string(),
        epoch_year: 2000,
        epoch_day: 1.0,
        inclination_deg: elements.inclination_deg,
        raan_deg: elements.raan_deg,
        eccentricity: elements.eccentricity,
        arg_perigee_deg: elements.arg_perigee_deg,
        mean_anomaly_deg: elements.true_anomaly_deg,
        mean_motion_rev_day,
        bstar: 0.0,
    }
}

fn orbital_elements_state(elements: &OrbitElements, mu: f64, elapsed_seconds: f64) -> Result<(Vec3, Vec3), ScenarioError> {
    elements.validate()?;
    if !mu.is_finite() || mu <= 0.0 || !elapsed_seconds.is_finite() {
        return Err(ScenarioError::InvalidValue("invalid orbit parameters or elapsed time".into()));
    }
    let a = elements.semi_major_axis_km;
    let e = elements.eccentricity;
    let mean_motion = (mu / a.powi(3)).sqrt();
    if !mean_motion.is_finite() || mean_motion <= 0.0 {
        return Err(ScenarioError::InvalidValue("orbit mean motion is not finite and positive".into()));
    }
    // Convert the supplied true anomaly to eccentric and then mean anomaly at
    // the epoch before advancing it: JPL Mission Planning Guide, Eqs. 7-49–51.
    let true_anomaly = elements.true_anomaly_deg.to_radians();
    let eccentric_at_epoch = ((1.0 - e * e).sqrt() * true_anomaly.sin()).atan2(e + true_anomaly.cos());
    let raw_mean = eccentric_at_epoch - e * eccentric_at_epoch.sin() + mean_motion * elapsed_seconds;
    if !raw_mean.is_finite() {
        return Err(ScenarioError::InvalidValue("orbit mean anomaly is not finite".into()));
    }
    let mut mean_anomaly = raw_mean % std::f64::consts::TAU;
    if mean_anomaly > std::f64::consts::PI {
        mean_anomaly -= std::f64::consts::TAU;
    } else if mean_anomaly < -std::f64::consts::PI {
        mean_anomaly += std::f64::consts::TAU;
    }
    // Kepler's elliptic equation is monotone. Keep every Newton step inside
    // its root bracket so high-eccentricity cases cannot diverge silently.
    let (mut lo, mut hi) = (-std::f64::consts::PI, std::f64::consts::PI);
    let mut ecc_anom = mean_anomaly;
    for _ in 0..80 {
        let residual = ecc_anom - e * ecc_anom.sin() - mean_anomaly;
        if residual == 0.0 {
            break;
        }
        if residual > 0.0 {
            hi = ecc_anom
        } else {
            lo = ecc_anom
        }
        if hi - lo < 1e-14 {
            ecc_anom = (lo + hi) * 0.5;
            break;
        }
        let candidate = ecc_anom - residual / (1.0 - e * ecc_anom.cos());
        ecc_anom = if candidate > lo && candidate < hi { candidate } else { (lo + hi) * 0.5 };
    }
    let xv = a * (ecc_anom.cos() - e);
    let yv = a * (1.0 - e * e).max(0.0).sqrt() * ecc_anom.sin();
    let radius = a * (1.0 - e * ecc_anom.cos());
    if !radius.is_finite() || radius <= 0.0 {
        return Err(ScenarioError::InvalidValue("orbit radius is not finite and positive".into()));
    }
    let factor = (mu * a).sqrt() / radius;
    let vx = -factor * ecc_anom.sin();
    let vy = factor * (1.0 - e * e).max(0.0).sqrt() * ecc_anom.cos();
    let omega = elements.arg_perigee_deg.to_radians();
    let node = elements.raan_deg.to_radians();
    let inclination = elements.inclination_deg.to_radians();
    let (so, co) = omega.sin_cos();
    let (sn, cn) = node.sin_cos();
    let (si, ci) = inclination.sin_cos();
    let rotate = |x: f64, y: f64| {
        Vec3::new(
            (cn * co - sn * so * ci) * x + (-cn * so - sn * co * ci) * y,
            (sn * co + cn * so * ci) * x + (-sn * so + cn * co * ci) * y,
            so * si * x + co * si * y,
        )
    };
    let (position, velocity) = (rotate(xv, yv), rotate(vx, vy));
    if [position, velocity].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
        return Err(ScenarioError::InvalidValue("orbit state is not finite".into()));
    }
    Ok((position, velocity))
}
fn parse_sensor_fields(object: &ObjectFile) -> Result<(SensorFov, Boresight), ScenarioError> {
    let has_legacy = object.half_angle_deg.is_some() || object.az_deg.is_some() || object.el_deg.is_some();
    match (&object.fov, &object.boresight) {
        (Some(fov), Some(boresight)) => {
            if has_legacy {
                return Err(ScenarioError::Corrupt("sensor mixes fov/boresight with legacy halfAngleDeg/azDeg/elDeg".to_string()));
            }
            let fov = fov_from_file(fov)?;
            let boresight = boresight_from_file(boresight)?;
            Ok((fov, boresight))
        }
        (None, None) => {
            // v4 and older sensors carried a cone half-angle and fixed az/el directly.
            let half = object.half_angle_deg.ok_or_else(|| ScenarioError::Corrupt("sensor is missing halfAngleDeg".to_string()))?;
            let az = object.az_deg.ok_or_else(|| ScenarioError::Corrupt("sensor is missing azDeg".to_string()))?;
            let el = object.el_deg.ok_or_else(|| ScenarioError::Corrupt("sensor is missing elDeg".to_string()))?;
            let fov = SensorFov::Cone { half_angle_deg: half };
            let boresight = Boresight::Fixed { az_deg: az, el_deg: el };
            validate_fov(&fov)?;
            validate_boresight(&boresight)?;
            Ok((fov, boresight))
        }
        _ => Err(ScenarioError::Corrupt("sensor must have both fov and boresight or neither".to_string())),
    }
}

fn fov_from_file(file: &SensorFovFile) -> Result<SensorFov, ScenarioError> {
    match file.kind.to_ascii_lowercase().as_str() {
        "cone" => {
            if file.half_width_deg.is_some() || file.half_height_deg.is_some() {
                return Err(ScenarioError::Corrupt("cone fov must not carry halfWidthDeg/halfHeightDeg".to_string()));
            }
            let half = file.half_angle_deg.ok_or_else(|| ScenarioError::Corrupt("cone fov is missing halfAngleDeg".to_string()))?;
            Ok(SensorFov::Cone { half_angle_deg: half })
        }
        "rect" | "rectangular" => {
            if file.half_angle_deg.is_some() {
                return Err(ScenarioError::Corrupt("rectangular fov must not carry halfAngleDeg".to_string()));
            }
            let half_width_deg = file.half_width_deg.ok_or_else(|| ScenarioError::Corrupt("rectangular fov is missing halfWidthDeg".to_string()))?;
            let half_height_deg =
                file.half_height_deg.ok_or_else(|| ScenarioError::Corrupt("rectangular fov is missing halfHeightDeg".to_string()))?;
            Ok(SensorFov::Rectangular { half_width_deg, half_height_deg })
        }
        other => Err(ScenarioError::Corrupt(format!("unknown fov type {other}"))),
    }
}

fn boresight_from_file(file: &BoresightFile) -> Result<Boresight, ScenarioError> {
    match file.mode.to_ascii_lowercase().as_str() {
        "fixed" => {
            if file.target.is_some() {
                return Err(ScenarioError::Corrupt("fixed boresight must not carry target".to_string()));
            }
            let az_deg = file.az_deg.ok_or_else(|| ScenarioError::Corrupt("fixed boresight is missing azDeg".to_string()))?;
            let el_deg = file.el_deg.ok_or_else(|| ScenarioError::Corrupt("fixed boresight is missing elDeg".to_string()))?;
            Ok(Boresight::Fixed { az_deg, el_deg })
        }
        "tracking" => {
            if file.az_deg.is_some() || file.el_deg.is_some() {
                return Err(ScenarioError::Corrupt("tracking boresight must not carry azDeg/elDeg".to_string()));
            }
            let target = file.target.clone().ok_or_else(|| ScenarioError::Corrupt("tracking boresight is missing target".to_string()))?;
            Ok(Boresight::Tracking { target })
        }
        other => Err(ScenarioError::Corrupt(format!("unknown boresight mode {other}"))),
    }
}

fn validate_fov(fov: &SensorFov) -> Result<(), ScenarioError> {
    match fov {
        SensorFov::Cone { half_angle_deg } => {
            if !half_angle_deg.is_finite() || *half_angle_deg <= 0.0 || *half_angle_deg > 180.0 {
                return Err(ScenarioError::InvalidValue("halfAngleDeg must be finite and within (0, 180]".to_string()));
            }
        }
        SensorFov::Rectangular { half_width_deg, half_height_deg } => {
            for (name, value) in [("halfWidthDeg", *half_width_deg), ("halfHeightDeg", *half_height_deg)] {
                if !value.is_finite() || value <= 0.0 || value > 180.0 {
                    return Err(ScenarioError::InvalidValue(format!("{name} must be finite and within (0, 180]")));
                }
            }
        }
    }
    Ok(())
}

fn validate_boresight(boresight: &Boresight) -> Result<(), ScenarioError> {
    if let Boresight::Fixed { az_deg, el_deg } = boresight {
        if !az_deg.is_finite() || !(-360.0..=360.0).contains(az_deg) {
            return Err(ScenarioError::InvalidValue("azDeg must be finite and within [-360, 360]".to_string()));
        }
        if !el_deg.is_finite() || !(-90.0..=90.0).contains(el_deg) {
            return Err(ScenarioError::InvalidValue("elDeg must be finite and within [-90, 90]".to_string()));
        }
    }
    Ok(())
}

fn validate_elevation_mask(elevation_mask_deg: f64) -> Result<(), ScenarioError> {
    if !elevation_mask_deg.is_finite() || !(0.0..=90.0).contains(&elevation_mask_deg) {
        return Err(ScenarioError::InvalidValue("elevationMaskDeg must be finite and within [0, 90]".to_string()));
    }
    Ok(())
}

fn validate_ground_position(lat_deg: f64, lon_deg: f64, height_km: f64) -> Result<(), ScenarioError> {
    if !lat_deg.is_finite() || !(-90.0..=90.0).contains(&lat_deg) {
        return Err(ScenarioError::InvalidValue("latitude must be finite and in [-90, 90]".to_string()));
    }
    if !lon_deg.is_finite() || !(-180.0..=180.0).contains(&lon_deg) {
        return Err(ScenarioError::InvalidValue("longitude must be finite and in [-180, 180]".to_string()));
    }
    if !height_km.is_finite() || !(-1.0..=100_000.0).contains(&height_km) {
        return Err(ScenarioError::InvalidValue("height must be finite and in [-1, 100000] km".to_string()));
    }
    Ok(())
}

fn validate_scenario_times(epoch: TaiSeconds, start: TaiSeconds, stop: TaiSeconds) -> Result<(), ScenarioError> {
    if !epoch.0.is_finite() || !start.0.is_finite() || !stop.0.is_finite() {
        return Err(ScenarioError::Corrupt("scenario time is not finite".to_string()));
    }
    if start.0 > stop.0 {
        return Err(ScenarioError::Corrupt("scenario start is after stop".to_string()));
    }
    Ok(())
}

fn validate_policy(policy_id: &str, policy_version: u32) -> Result<(), ScenarioError> {
    if policy_id.trim().is_empty() || policy_id.chars().count() > MAX_POLICY_ID_CHARS || policy_id.chars().any(char::is_control) {
        return Err(ScenarioError::Corrupt("invalid policy id".to_string()));
    }
    if policy_version == 0 {
        return Err(ScenarioError::Corrupt("policy version must be positive".to_string()));
    }
    Ok(())
}

/// Object names are also tree path segments, so slash, backslash and control characters are refused.
pub fn validate_object_name(name: &str) -> Result<(), ScenarioError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_OBJECT_NAME_CHARS {
        return Err(ScenarioError::InvalidName(name.to_string()));
    }
    if trimmed != name || name == "." || name == ".." {
        return Err(ScenarioError::InvalidName(name.to_string()));
    }
    if name.chars().any(|character| character.is_control() || character == '/' || character == '\\') {
        return Err(ScenarioError::InvalidName(name.to_string()));
    }
    Ok(())
}

fn write_scenario_bytes(temp: &Path, path: &Path, bytes: &[u8]) -> Result<(), ScenarioError> {
    // Ownership starts only after create_new succeeds. Never remove another
    // writer's staging file when name creation fails or a stale path exists.
    let mut file = OpenOptions::new().write(true).create_new(true).open(temp)?;
    let result = (|| -> Result<(), ScenarioError> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        commit_scenario_file(temp, path, |from, to| fs::rename(from, to)).map_err(ScenarioError::Io)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn commit_scenario_file(temp: &Path, path: &Path, mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>) -> std::io::Result<()> {
    // std::fs::rename replaces existing files on supported native platforms.
    // If it fails, never delete the saved project to retry: a second failure
    // would destroy the only valid copy. The caller can report the original error.
    rename(temp, path)
}

/// Reject empty, unnamed and parent-directory paths before any file is touched.
pub fn validate_scenario_path(path: &Path) -> Result<(), ScenarioError> {
    if path.as_os_str().is_empty() || path.file_name().is_none() {
        return Err(ScenarioError::PathEscape(path.display().to_string()));
    }
    if path.as_os_str().len() > 4_096 {
        return Err(ScenarioError::PathEscape("path too long".to_string()));
    }
    if path.components().any(|component| matches!(component, Component::ParentDir)) {
        return Err(ScenarioError::PathEscape(path.display().to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn elliptical_elements_start_at_the_specified_true_anomaly() {
        let elements = super::OrbitElements {
            semi_major_axis_km: 8_000.0,
            eccentricity: 0.5,
            inclination_deg: 0.0,
            raan_deg: 0.0,
            arg_perigee_deg: 0.0,
            true_anomaly_deg: 90.0,
        };
        let mu = 398_600.441_8;
        let (position, velocity) = super::orbital_elements_state(&elements, mu, 0.0).unwrap();
        // Independent conic and vis-viva component equations for nu = 90 degrees.
        let p = elements.semi_major_axis_km * (1.0 - elements.eccentricity.powi(2));
        let scale = (mu / p).sqrt();
        assert!((position.x).abs() < 1e-8 && (position.y - p).abs() < 1e-8, "{position:?}");
        assert!((velocity.x + scale).abs() < 1e-10 && (velocity.y - elements.eccentricity * scale).abs() < 1e-10, "{velocity:?}");
        let e0 = (1.0_f64 - 0.5_f64.powi(2)).sqrt().atan2(0.5);
        let mean0 = e0 - 0.5 * e0.sin();
        let elapsed = (std::f64::consts::PI - mean0) / (mu / elements.semi_major_axis_km.powi(3)).sqrt();
        let (apoapsis, _) = super::orbital_elements_state(&elements, mu, elapsed).unwrap();
        assert!((apoapsis.x + 12_000.0).abs() < 1e-8 && apoapsis.y.abs() < 1e-8, "{apoapsis:?}");
        for eccentricity in [0.0_f64, 0.5, 0.99, 0.999] {
            for anomaly in [0.1_f64, 90.0, 179.0, 270.0, 359.9] {
                let elements = super::OrbitElements { eccentricity, true_anomaly_deg: anomaly, ..elements };
                let (position, _) = super::orbital_elements_state(&elements, mu, 0.0).unwrap();
                let angle = anomaly.to_radians();
                let radius = elements.semi_major_axis_km * (1.0 - eccentricity * eccentricity) / (1.0 + eccentricity * angle.cos());
                let expected = super::Vec3::new(radius * angle.cos(), radius * angle.sin(), 0.0);
                assert!((position - expected).norm() < 1e-6, "e={eccentricity} nu={anomaly}: {position:?} != {expected:?}");
            }
        }
        for eccentricity in [0.9_f64, 0.99, 0.999, 0.999_999] {
            let elements = super::OrbitElements { eccentricity, true_anomaly_deg: 0.0, ..elements };
            let mean_motion = (mu / elements.semi_major_axis_km.powi(3)).sqrt();
            for mean in [0.001_f64, std::f64::consts::PI / 200.0, 0.05, 0.1, 0.2, 1.0, 2.0, 3.0] {
                let (position, _) = super::orbital_elements_state(&elements, mu, mean / mean_motion).unwrap();
                let eccentric = (position.y / (elements.semi_major_axis_km * (1.0 - eccentricity * eccentricity).sqrt()))
                    .atan2(position.x / elements.semi_major_axis_km + eccentricity);
                assert!(
                    (eccentric - eccentricity * eccentric.sin() - mean).abs() < 1e-10,
                    "Kepler residual for e={eccentricity} M={mean}: {eccentric}"
                );
            }
        }
        let tiny = super::OrbitElements { semi_major_axis_km: 1e-300, ..elements };
        assert!(super::orbital_elements_state(&tiny, mu, 1.0).is_err());
        assert!(super::orbital_elements_state(&elements, mu, f64::NAN).is_err());
    }
    use super::*;

    #[test]
    fn selected_spk_never_falls_back_to_the_saved_tle_or_sensor_parent() {
        let mut scenario = Scenario::sample();
        let satellite = scenario.satellites.first_mut().unwrap();
        let name = satellite.name.clone();
        satellite.spk_target = Some(-4321);
        scenario.add_sensor("SPK_SENSOR", &name, 30.0, 0.0, 0.0, None).unwrap();
        for object in [name.as_str(), "SPK_SENSOR"] {
            let error = scenario.object_state(object, Frame::Icrf, 0.0).unwrap_err().to_string();
            assert!(error.contains("SPK"), "missing explicit SPK diagnostic: {error}");
        }
    }
    use std::path::PathBuf;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stkcraft-scenario-m1-{}-{}", std::process::id(), TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn l1() -> &'static str {
        "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999"
    }

    fn l2() -> &'static str {
        "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345"
    }

    fn sample_with_all() -> Scenario {
        let mut scenario = Scenario::sample();
        scenario.add_facility("STATION", 10.0, 20.0, 0.5, Some([1, 2, 3])).unwrap();
        scenario.add_target("TARGET-1", -10.0, 30.0, 0.1, None).unwrap();
        scenario.add_sensor("SENSOR-1", "STATION", 45.0, 10.0, 5.0, Some([4, 5, 6])).unwrap();
        scenario
    }

    #[test]
    fn sample_has_objects_and_policy() {
        let scenario = Scenario::sample();
        assert!(!scenario.satellites.is_empty());
        assert!(!scenario.policy_id.is_empty());
        assert_eq!(scenario.policy_version, SCENARIO_POLICY_VERSION);
        assert_eq!(scenario.display, DisplaySettings::default());
    }

    #[test]
    fn sample_real_satellites_use_documented_historical_tles_near_scenario_epoch() {
        let scenario = Scenario::sample();
        let iss = scenario.satellite("ISS (ZARYA)").unwrap();
        let gps = scenario.satellite("GPS BIIR-5").unwrap();
        assert!(iss.tle.line1.contains("26312.17541007"));
        assert!(gps.tle.line1.contains("26312.06320080"));
        assert!(gps.tle.line1.starts_with("1 26407"));
        let expected = utc_date(2026, 11, 8).and_then(tai_from_utc).unwrap();
        assert_eq!(scenario.epoch, expected);
    }

    #[test]
    fn object_tree_has_kinds_and_parents() {
        let scenario = sample_with_all();
        let objects = scenario.objects();
        let kinds: Vec<ObjectKind> = objects.iter().map(|object| object.kind()).collect();
        assert_eq!(kinds.first(), Some(&ObjectKind::Satellite));
        assert!(kinds.contains(&ObjectKind::Facility));
        assert!(kinds.contains(&ObjectKind::Target));
        assert!(kinds.contains(&ObjectKind::Sensor));
        let sensor = scenario.object("SENSOR-1").expect("sensor");
        assert_eq!(sensor.kind(), ObjectKind::Sensor);
        assert_eq!(sensor.parent(), Some("STATION"));
        assert!(scenario.object("NOPE").is_none());
        assert_eq!(scenario.total_objects(), objects.len());
    }

    #[test]
    fn add_rename_remove_and_parent_updates() {
        let mut scenario = sample_with_all();
        scenario.rename_object("STATION", "STATION-2").unwrap();
        assert_eq!(scenario.object("SENSOR-1").and_then(|object| object.parent()), Some("STATION-2"));
        assert!(scenario.object("STATION").is_none());
        assert!(matches!(scenario.rename_object("TARGET-1", "STATION-2"), Err(ScenarioError::DuplicateObject(_))));

        let removed = scenario.remove_object("STATION-2").unwrap();
        let names: Vec<&str> = removed.iter().map(|object| object.name.as_str()).collect();
        assert_eq!(names.first(), Some(&"STATION-2"));
        assert!(names.contains(&"SENSOR-1"));
        assert!(scenario.object("STATION-2").is_none());
        assert!(scenario.object("SENSOR-1").is_none());
        assert!(scenario.remove_object("STATION-2").is_err());
    }

    #[test]
    fn unique_names_and_hostile_values_are_rejected() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("FAC", 0.0, 0.0, 0.0, None).unwrap();
        assert!(matches!(scenario.add_target("FAC", 0.0, 0.0, 0.0, None), Err(ScenarioError::DuplicateObject(_))));
        assert!(scenario.add_facility("BAD-LAT", 91.0, 0.0, 0.0, None).is_err());
        assert!(scenario.add_facility("BAD-LON", 0.0, 181.0, 0.0, None).is_err());
        assert!(scenario.add_facility("BAD-H", 0.0, 0.0, f64::NAN, None).is_err());
        assert!(scenario.add_sensor("S1", "NOPE", 10.0, 0.0, 0.0, None).is_err());
        assert!(scenario.add_sensor("S2", "FAC", 0.0, 0.0, 0.0, None).is_err());
        assert!(scenario.add_sensor("S3", "FAC", 181.0, 0.0, 0.0, None).is_err());
        assert!(scenario.add_target("T1", 0.0, 0.0, 1.0, None).is_ok());
        assert!(scenario.add_sensor("S4", "T1", 10.0, 0.0, 0.0, None).is_err());
        assert!(scenario.add_target("BAD/NAME", 0.0, 0.0, 0.0, None).is_err());
    }

    #[test]
    fn v2_round_trip_preserves_objects_and_settings() {
        let mut scenario = sample_with_all();
        scenario.display.length_unit = LengthUnit::Mi;
        scenario.display.time_format = TimeFormat::Jd;
        scenario.policy_id = "TEST-POLICY".to_string();
        scenario.policy_version = 7;
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":7"));
        assert!(text.contains("\"objects\""));
        assert!(text.contains("\"policyId\":\"TEST-POLICY\""));
        let back = Scenario::from_json_bytes(&bytes).unwrap();
        assert_eq!(back.total_objects(), scenario.total_objects());
        assert_eq!(back.display, scenario.display);
        assert_eq!(back.policy_id, "TEST-POLICY");
        assert_eq!(back.policy_version, 7);
        assert_eq!(back.object("SENSOR-1").and_then(|object| object.parent()), Some("STATION"));
        assert_eq!(back.object("STATION").map(|object| object.color()), Some([1, 2, 3]));
    }

    #[test]
    fn v1_file_is_migrated_to_v7() {
        let v1 = format!(
            "{{\"schemaVersion\":1,\"name\":\"Legacy\",\"epochTai\":0.0,\"startTai\":0.0,\"stopTai\":60.0,\"satellites\":[{{\"name\":\"LEGACY-SAT\",\"color\":[1,2,3],\"tle\":[\"{}\",\"{}\"]}}]}}",
            l1(),
            l2()
        );
        let scenario = Scenario::from_json_bytes(v1.as_bytes()).unwrap();
        assert_eq!(scenario.name, "Legacy");
        assert_eq!(scenario.satellites.len(), 1);
        assert_eq!(scenario.policy_version, SCENARIO_POLICY_VERSION);
        assert_eq!(scenario.display, DisplaySettings::default());
        let v2 = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
        assert!(v2.contains("\"schemaVersion\":7"));
        assert!(v2.contains("\"kind\":\"satellite\""));
    }

    #[test]
    fn unsupported_schema_unknown_fields_and_kinds_are_rejected() {
        let scenario = sample_with_all();
        let text = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
        let unsupported = text.replace("\"schemaVersion\":7", "\"schemaVersion\":99");
        assert!(matches!(Scenario::from_json_bytes(unsupported.as_bytes()), Err(ScenarioError::UnsupportedSchema(99))));

        let unknown_top = text.replacen("{", "{\"unknown\":true,", 1);
        assert!(matches!(Scenario::from_json_bytes(unknown_top.as_bytes()), Err(ScenarioError::Corrupt(_))));

        let unknown_kind = text.replace("\"kind\":\"facility\"", "\"kind\":\"ufo\"");
        assert!(matches!(Scenario::from_json_bytes(unknown_kind.as_bytes()), Err(ScenarioError::Corrupt(_))));

        let unknown_field = text.replace("\"kind\":\"facility\",", "\"kind\":\"facility\",\"evil\":true,");
        assert!(matches!(Scenario::from_json_bytes(unknown_field.as_bytes()), Err(ScenarioError::Corrupt(_))));
    }

    #[test]
    fn v2_parent_and_range_validation() {
        let scenario = sample_with_all();
        let text = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
        let missing_parent = text.replace("\"parent\":\"STATION\"", "\"parent\":\"NOPE\"");
        assert!(matches!(Scenario::from_json_bytes(missing_parent.as_bytes()), Err(ScenarioError::InvalidParent(_))));

        let bad_lat = text.replace("\"latDeg\":10.0", "\"latDeg\":100.0");
        assert!(matches!(Scenario::from_json_bytes(bad_lat.as_bytes()), Err(ScenarioError::InvalidValue(_))));

        let bad_policy = text.replace("\"policyVersion\":1", "\"policyVersion\":0");
        assert!(matches!(Scenario::from_json_bytes(bad_policy.as_bytes()), Err(ScenarioError::Corrupt(_))));
    }

    #[test]
    fn failed_staging_must_not_remove_another_writers_temporary_file() {
        let dir = temp_dir();
        let old = dir.join("shared.stkcraft");
        let temp = dir.join("shared.tmp");
        fs::write(&old, b"saved").unwrap();
        fs::write(&temp, b"another writer").unwrap();
        assert!(write_scenario_bytes(&temp, &old, b"replacement").is_err());
        assert_eq!(fs::read(&temp).ok().as_deref(), Some(b"another writer".as_slice()));
        assert_eq!(fs::read(&old).unwrap(), b"saved");
    }

    #[test]
    fn failed_save_commit_preserves_the_previous_project() {
        let dir = temp_dir();
        let old = dir.join("previous.stkcraft");
        let temp = dir.join("pending.tmp");
        let saved = b"previous saved project";
        fs::write(&old, saved).unwrap();
        fs::write(&temp, b"new project").unwrap();
        let result = commit_scenario_file(&temp, &old, |_, _| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)));
        assert!(result.is_err());
        assert_eq!(fs::read(&old).ok().as_deref(), Some(saved.as_slice()), "failed replacement must preserve the old project");
        assert_eq!(fs::read(&temp).unwrap(), b"new project");
    }

    #[test]
    fn save_load_overwrite_and_path_escape() {
        let dir = temp_dir();
        let path = dir.join("mission.stkcraft");
        let scenario = sample_with_all();
        scenario.save_to_path(&path).unwrap();
        assert_eq!(Scenario::load_from_path(&path).unwrap().total_objects(), scenario.total_objects());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        let mut updated = scenario.clone();
        updated.name = "Updated".to_string();
        updated.save_to_path(&path).unwrap();
        assert_eq!(Scenario::load_from_path(&path).unwrap().name, "Updated");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        let escape = dir.join("..").join("escape.stkcraft");
        assert!(matches!(scenario.save_to_path(&escape), Err(ScenarioError::PathEscape(_))));
        assert!(matches!(Scenario::load_from_path(&escape), Err(ScenarioError::PathEscape(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn oversized_and_corrupt_files_are_rejected() {
        let dir = temp_dir();
        let huge = dir.join("huge.stkcraft");
        let file = File::create(&huge).unwrap();
        file.set_len(MAX_SCENARIO_BYTES + 1).unwrap();
        assert!(matches!(Scenario::load_from_path(&huge), Err(ScenarioError::TooLarge { .. })));
        assert!(matches!(Scenario::from_json_bytes(b"{not json"), Err(ScenarioError::Corrupt(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nautical_mile_symbol_and_project_serialization_are_unambiguous() {
        assert_eq!(LengthUnit::Nmi.symbol(), "nmi");
        assert_eq!(serde_json::to_string(&LengthUnit::Nmi).unwrap(), "\"nmi\"");
        assert_eq!(serde_json::from_str::<LengthUnit>("\"nmi\"").unwrap(), LengthUnit::Nmi);
        assert!(serde_json::from_str::<LengthUnit>("\"nm\"").is_err());
        assert!((LengthUnit::Nmi.from_km(1.852) - 1.0).abs() < 1e-14);
        let mut scenario = Scenario::sample();
        scenario.display.length_unit = LengthUnit::Nmi;
        let bytes = scenario.to_json_bytes().unwrap();
        assert_eq!(Scenario::from_json_bytes(&bytes).unwrap().display.length_unit, LengthUnit::Nmi);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("\"lengthUnit\":\"nmi\""));
        let ambiguous = text.replace("\"lengthUnit\":\"nmi\"", "\"lengthUnit\":\"nm\"");
        assert!(Scenario::from_json_bytes(ambiguous.as_bytes()).is_err());
    }

    #[test]
    fn length_unit_conversion_is_consistent() {
        assert_eq!(LengthUnit::Km.from_km(1000.0), 1000.0);
        assert!((LengthUnit::Mi.from_km(1000.0) - 621.371_192).abs() < 1e-6);
        assert!((LengthUnit::Nmi.from_km(1000.0) - 539.956_803).abs() < 1e-6);
        assert_eq!(LengthUnit::Km.symbol(), "km");
        assert_eq!(LengthUnit::Mi.symbol(), "mi");
        assert_eq!(LengthUnit::Nmi.symbol(), "nmi");
    }
}

#[cfg(test)]
mod m2_tests {
    use super::*;

    #[test]
    fn sample_tles_have_valid_checksums_and_match_the_scenario_epoch() {
        let scenario = Scenario::sample();
        for satellite in &scenario.satellites {
            Tle::parse_strict(&satellite.name, &satellite.tle.line1, &satellite.tle.line2).unwrap();
            assert_eq!(satellite.tle.epoch_year, 2026);
            assert!((312.0..313.0).contains(&satellite.tle.epoch_day));
        }
    }

    #[test]
    fn tle_states_use_absolute_time_independent_of_scenario_epoch() {
        let mut scenario = Scenario::empty("epoch invariance");
        scenario
            .add_satellite(
                "SYNTHETIC",
                "1 25544U 98067A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345",
                None,
            )
            .unwrap();
        // This synthetic TLE's epoch is independently known: 2024-01-01 12:00 UTC.
        scenario.epoch = TaiSeconds(tai_from_utc(utc_date(2024, 1, 1).unwrap()).unwrap().0 + 43_200.0);
        for propagator in [Propagator::Sgp4, Propagator::TwoBody, Propagator::J2, Propagator::J4, Propagator::Hpop] {
            scenario.satellites[0].propagator = propagator;
            let first = scenario.object_state("SYNTHETIC", Frame::Icrf, 30.0).unwrap();
            let mut shifted = scenario.clone();
            shifted.epoch.0 += 6.0 * 3_600.0;
            let second = shifted.object_state("SYNTHETIC", Frame::Icrf, -330.0).unwrap();
            assert!((first.position - second.position).norm() < 1e-8, "{propagator:?}: same TAI must yield the same state");
            assert!((first.velocity - second.velocity).norm() < 1e-8);
            let reference = astro_propagate(
                &scenario.satellites[0].tle,
                &match propagator {
                    Propagator::Sgp4 => stkcraft_astro::Propagator::Sgp4,
                    Propagator::TwoBody => stkcraft_astro::Propagator::TwoBody,
                    Propagator::J2 => stkcraft_astro::Propagator::J2,
                    Propagator::J4 => stkcraft_astro::Propagator::J4,
                    Propagator::Hpop => stkcraft_astro::Propagator::Hpop(HpopOptions::default().into_astro()),
                },
                30.0,
            )
            .unwrap();
            let teme = shifted.object_state("SYNTHETIC", Frame::Teme, -330.0).unwrap();
            assert!((teme.position - reference.position_km).norm() < 1e-8);
        }
    }

    fn eop() -> Eop {
        Eop { ut1_minus_utc_s: 0.1, xp_arcsec: 0.2, yp_arcsec: -0.3, source: "scenario".to_string(), version: "1".to_string() }
    }

    #[test]
    fn satellite_teme_to_icrf_is_finite_and_reasonable() {
        let scenario = Scenario::sample();
        let name = scenario.satellites.first().map(|satellite| satellite.name.clone()).unwrap_or_default();
        let icrf = scenario.object_state(&name, Frame::Icrf, 0.0).unwrap();
        assert!(icrf.position.x.is_finite() && icrf.position.y.is_finite() && icrf.position.z.is_finite());
        let radius = icrf.position.norm();
        assert!((6_000.0..100_000.0).contains(&radius), "radius {radius}");
        assert_eq!(icrf.frame, Frame::Icrf);
        assert_eq!(icrf.body, CentralBody::Earth);

        let ecef = scenario.object_state(&name, Frame::Ecef, 0.0).unwrap();
        assert!(ecef.position.norm() > 6_000.0);
        let back = stkcraft_frames::transform(Frame::Ecef, Frame::Icrf, ecef.position, scenario.epoch, &Eop::default()).unwrap();
        assert!((back - icrf.position).norm() < 1e-6, "round trip mismatch");
    }

    #[test]
    fn non_earth_sites_follow_the_reference_ellipsoid() {
        let equator = Scenario::surface_offset(BodyId::Saturn, 0.0, 0.0, 0.0);
        let north = Scenario::surface_offset(BodyId::Saturn, 90.0, 0.0, 0.0);
        assert!((equator.x - 60_268.0).abs() < 1e-9);
        assert!((north.z - 54_364.0).abs() < 1e-9);
        let elevated = Scenario::surface_offset(BodyId::Saturn, 90.0, 0.0, 0.5);
        assert!((elevated.z - 54_364.5).abs() < 1e-9);
    }

    #[test]
    fn facility_ecef_state_round_trips() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("FAC", 10.0, 20.0, 0.5, None).unwrap();
        let expected = stkcraft_frames::geodetic_to_ecef(10.0_f64.to_radians(), 20.0_f64.to_radians(), 0.5);
        let ecef = scenario.object_state("FAC", Frame::Ecef, 0.0).unwrap();
        assert!((ecef.position - expected).norm() < 1e-9, "ecef mismatch: {:?} vs {:?}", ecef.position, expected);
        let icrf = scenario.object_state("FAC", Frame::Icrf, 0.0).unwrap();
        assert!((icrf.position.norm() - expected.norm()).abs() < 1e-9);
        assert_eq!(icrf.body, CentralBody::Earth);
    }

    #[test]
    fn eop_is_validated_and_round_trips() {
        let mut scenario = Scenario::sample();
        scenario.central_body = CentralBody::Moon;
        scenario.display_frame = Frame::Ecef;
        scenario.eop = Some(eop());
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"centralBody\":\"moon\""));
        assert!(text.contains("\"displayFrame\":\"ecef\""));
        assert!(text.contains("\"eop\":{"));
        let back = Scenario::from_json_bytes(&bytes).unwrap();
        assert_eq!(back.central_body, CentralBody::Moon);
        assert_eq!(back.display_frame, Frame::Ecef);
        let back_eop = back.eop.unwrap();
        assert!((back_eop.ut1_minus_utc_s - 0.1).abs() < 1e-12);
        assert!((back_eop.xp_arcsec - 0.2).abs() < 1e-12);
        assert!((back_eop.yp_arcsec + 0.3).abs() < 1e-12);

        let bad = Eop { ut1_minus_utc_s: 20.0, xp_arcsec: 0.0, yp_arcsec: 0.0, source: "test".to_string(), version: "1".to_string() };
        assert!(bad.validate().is_err());
        let bad_polar = Eop { ut1_minus_utc_s: 0.0, xp_arcsec: 5.0, yp_arcsec: 0.0, source: "test".to_string(), version: "1".to_string() };
        assert!(bad_polar.validate().is_err());
        scenario.eop = Some(bad);
        assert!(scenario.to_json_bytes().is_err());
    }

    #[test]
    fn v2_file_migrates_to_v7_defaults() {
        let scenario = Scenario::sample();
        let v6 = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&v6).unwrap();
        value["schemaVersion"] = serde_json::json!(2);
        if let Some(map) = value.as_object_mut() {
            map.remove("centralBody");
            map.remove("displayFrame");
            map.remove("eop");
            map.remove("access");
        }
        for object in value["objects"].as_array_mut().unwrap() {
            if let Some(map) = object.as_object_mut() {
                map.remove("propagator");
                map.remove("hpop");
            }
        }
        let migrated = Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(migrated.central_body, CentralBody::Earth);
        assert_eq!(migrated.display_frame, Frame::Icrf);
        assert!(migrated.eop.is_none());
        assert_eq!(migrated.total_objects(), scenario.total_objects());
        let saved = String::from_utf8(migrated.to_json_bytes().unwrap()).unwrap();
        assert!(saved.contains("\"schemaVersion\":7"));
    }

    #[test]
    fn sensor_inherits_host_state_and_unsupported_frames_report() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("FAC", 0.0, 0.0, 0.0, None).unwrap();
        scenario.add_sensor("SENSOR", "FAC", 10.0, 0.0, 0.0, None).unwrap();
        assert_eq!(scenario.object_state("SENSOR", Frame::Icrf, 0.0).unwrap(), scenario.object_state("FAC", Frame::Icrf, 0.0).unwrap());
        assert!(matches!(scenario.object_state("NOPE", Frame::Icrf, 0.0), Err(ScenarioError::UnknownObject(_))));
        assert!(scenario.object_state("FAC", Frame::Ned, 0.0).is_err());
    }
}

#[cfg(test)]
mod m3_tests {
    use super::*;

    fn satellite(scenario: &mut Scenario) -> String {
        scenario.satellites.first().map(|satellite| satellite.name.clone()).unwrap_or_default()
    }

    fn set_propagator(scenario: &mut Scenario, name: &str, propagator: Propagator) {
        if let Some(satellite) = scenario.satellites.iter_mut().find(|satellite| satellite.name == name) {
            satellite.propagator = propagator;
            satellite.hpop = if propagator == Propagator::Hpop {
                Some(HpopOptions { drag: true, srp: true, third_body: true, step_seconds: 30.0, ..HpopOptions::default() })
            } else {
                None
            };
        }
    }

    #[test]
    fn every_propagator_produces_finite_state_and_velocity() {
        let mut scenario = Scenario::sample();
        let name = satellite(&mut scenario);
        for propagator in [Propagator::Sgp4, Propagator::TwoBody, Propagator::J2, Propagator::J4, Propagator::Hpop] {
            set_propagator(&mut scenario, &name, propagator);
            let state = scenario.object_state(&name, Frame::Icrf, 1.0).unwrap();
            for value in [state.position.x, state.position.y, state.position.z, state.velocity.x, state.velocity.y, state.velocity.z] {
                assert!(value.is_finite(), "propagator {propagator:?} produced a non-finite value");
            }
            assert!((5_000.0..100_000.0).contains(&state.position.norm()), "propagator {propagator:?} radius {}", state.position.norm());
            assert!(state.velocity.norm() < 20.0, "propagator {propagator:?} velocity {}", state.velocity.norm());
        }
    }

    #[test]
    fn hpop_options_are_validated() {
        assert!(HpopOptions::default().validate().is_ok());
        let high_degree = HpopOptions { gravity_degree: 9, ..HpopOptions::default() };
        assert!(high_degree.validate().is_err());
        let bad_step = HpopOptions { step_seconds: 0.0, ..HpopOptions::default() };
        assert!(bad_step.validate().is_err());
        let big_step = HpopOptions { step_seconds: 4_000.0, ..HpopOptions::default() };
        assert!(big_step.validate().is_err());
        let nan_step = HpopOptions { step_seconds: f64::NAN, ..HpopOptions::default() };
        assert!(nan_step.validate().is_err());
    }

    #[test]
    fn subpoint_is_in_range() {
        let scenario = Scenario::sample();
        let name = scenario.satellites.first().map(|satellite| satellite.name.clone()).unwrap_or_default();
        let (lat, lon, alt) = scenario.object_subpoint(&name, 1.0).unwrap();
        let ecef = scenario.position_in_frame(&name, Frame::Ecef, 1.0).unwrap();
        let (expected_lat, expected_lon, _) = stkcraft_frames::ecef_to_geodetic(ecef);
        assert!((lat - expected_lat.to_degrees()).abs() < 1e-10);
        assert!((lon - expected_lon.to_degrees()).abs() < 1e-10);
        assert!((-90.0..=90.0).contains(&lat));
        assert!((-180.0..=180.0).contains(&lon));
        assert!(alt > 100.0 && alt < 10_000.0, "altitude {alt}");
        let mut with_facility = scenario;
        with_facility.add_facility("FAC", 10.0, 20.0, 0.5, None).unwrap();
        let (lat, lon, alt) = with_facility.object_subpoint("FAC", 0.0).unwrap();
        assert!((lat - 10.0).abs() < 1e-12 && (lon - 20.0).abs() < 1e-12 && (alt - 0.5).abs() < 1e-12);
        assert!(with_facility.object_subpoint("NOPE", 0.0).is_err());
    }

    #[test]
    fn schema_v7_round_trips_propagator_and_hpop() {
        let mut scenario = Scenario::sample();
        let name = satellite(&mut scenario);
        if let Some(satellite) = scenario.satellites.iter_mut().find(|satellite| satellite.name == name) {
            satellite.propagator = Propagator::Hpop;
            satellite.hpop =
                Some(HpopOptions { gravity_degree: 4, drag: true, srp: false, third_body: true, step_seconds: 45.0, ..HpopOptions::default() });
        }
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":7"));
        assert!(text.contains("\"propagator\":\"hpop\""));
        assert!(text.contains("\"hpop\":{"));

        let back = Scenario::from_json_bytes(&bytes).unwrap();
        let satellite = back.satellite(&name).unwrap();
        assert_eq!(satellite.propagator, Propagator::Hpop);
        let hpop = satellite.hpop.expect("hpop options");
        assert_eq!(hpop.gravity_degree, 4);
        assert!(hpop.drag);
        assert!(!hpop.srp);
        assert!(hpop.third_body);
        assert!((hpop.step_seconds - 45.0).abs() < 1e-12);
    }

    #[test]
    fn hpop_config_defaults_and_round_trip() {
        let defaults = HpopOptions::default();
        assert_eq!(defaults.gravity_degree, 4);
        assert!((defaults.step_seconds - 10.0).abs() < 1e-12);
        assert!((defaults.drag_cd - 2.2).abs() < 1e-12);
        assert!((defaults.srp_cr - 1.5).abs() < 1e-12);
        assert!((defaults.area_m2 - 20.0).abs() < 1e-12);
        assert!((defaults.mass_kg - 1_000.0).abs() < 1e-12);
        assert_eq!(defaults.integrator, HpopIntegrator::Rk4);
        assert!((defaults.rel_tol - 1e-9).abs() < 1e-20);
        assert!(defaults.validate().is_ok());

        let mut scenario = Scenario::sample();
        let name = satellite(&mut scenario);
        let options = HpopOptions {
            gravity_degree: 8,
            drag: true,
            srp: true,
            third_body: false,
            step_seconds: 30.0,
            drag_cd: 2.5,
            srp_cr: 1.2,
            area_m2: 12.5,
            mass_kg: 750.0,
            integrator: HpopIntegrator::Rkf45,
            rel_tol: 1e-10,
        };
        if let Some(satellite) = scenario.satellites.iter_mut().find(|satellite| satellite.name == name) {
            satellite.propagator = Propagator::Hpop;
            satellite.hpop = Some(options);
        }
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        for key in ["dragCd", "srpCr", "areaM2", "massKg"] {
            assert!(text.contains(&format!("\"{key}\":")));
        }
        let back = Scenario::from_json_bytes(&bytes).unwrap();
        assert_eq!(back.satellite(&name).unwrap().hpop, Some(options));

        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if let Some(hpop) = value["objects"]
            .as_array_mut()
            .and_then(|objects| objects.iter_mut().find(|object| object["name"] == name))
            .and_then(|object| object["hpop"].as_object_mut())
        {
            for key in ["dragCd", "srpCr", "areaM2", "massKg", "integrator", "relTol"] {
                hpop.remove(key);
            }
        }
        let old_v4 = serde_json::to_vec(&value).unwrap();
        let migrated = Scenario::from_json_bytes(&old_v4).unwrap();
        let loaded = migrated.satellite(&name).unwrap().hpop.expect("hpop");
        assert!((loaded.drag_cd - 2.2).abs() < 1e-12);
        assert!((loaded.srp_cr - 1.5).abs() < 1e-12);
        assert!((loaded.area_m2 - 20.0).abs() < 1e-12);
        assert!((loaded.mass_kg - 1_000.0).abs() < 1e-12);
        assert_eq!(loaded.integrator, HpopIntegrator::Rk4);
        assert!((loaded.rel_tol - 1e-9).abs() < 1e-20);
    }

    #[test]
    fn hpop_physical_parameters_are_range_checked() {
        for bad in [
            HpopOptions { drag_cd: -1.0, ..HpopOptions::default() },
            HpopOptions { drag_cd: 11.0, ..HpopOptions::default() },
            HpopOptions { srp_cr: -0.1, ..HpopOptions::default() },
            HpopOptions { srp_cr: 10.5, ..HpopOptions::default() },
            HpopOptions { area_m2: -1.0, ..HpopOptions::default() },
            HpopOptions { area_m2: 2_000_000.0, ..HpopOptions::default() },
            HpopOptions { mass_kg: 0.0, ..HpopOptions::default() },
            HpopOptions { mass_kg: 2_000_000_000.0, ..HpopOptions::default() },
            HpopOptions { drag_cd: f64::NAN, ..HpopOptions::default() },
            HpopOptions { rel_tol: 0.0, ..HpopOptions::default() },
            HpopOptions { rel_tol: 1e-2, ..HpopOptions::default() },
            HpopOptions { rel_tol: f64::NAN, ..HpopOptions::default() },
        ] {
            assert!(bad.validate().is_err(), "bad options must be rejected: {bad:?}");
        }
    }

    #[test]
    fn schema_v3_file_migrates_to_v7_with_sgp4() {
        let mut scenario = Scenario::sample();
        let name = satellite(&mut scenario);
        if let Some(satellite) = scenario.satellites.iter_mut().find(|satellite| satellite.name == name) {
            satellite.propagator = Propagator::J4;
        }
        let v4 = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&v4).unwrap();
        value["schemaVersion"] = serde_json::json!(3);
        for object in value["objects"].as_array_mut().unwrap() {
            if let Some(map) = object.as_object_mut() {
                map.remove("propagator");
                map.remove("hpop");
            }
        }
        let migrated = Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        for satellite in &migrated.satellites {
            assert_eq!(satellite.propagator, Propagator::Sgp4);
            assert!(satellite.hpop.is_none());
        }
        let saved = String::from_utf8(migrated.to_json_bytes().unwrap()).unwrap();
        assert!(saved.contains("\"schemaVersion\":7"));
    }
}

#[cfg(test)]
mod m4_tests {
    use super::*;

    fn scenario_with_all() -> Scenario {
        let mut scenario = Scenario::sample();
        scenario.add_facility("STATION", 10.0, 20.0, 0.5, Some([1, 2, 3])).unwrap();
        scenario.add_target("TARGET-1", -10.0, 30.0, 0.1, None).unwrap();
        scenario
            .add_sensor_with_fov(
                "CONE",
                "STATION",
                SensorFov::Cone { half_angle_deg: 45.0 },
                Boresight::Fixed { az_deg: 10.0, el_deg: 5.0 },
                Some([4, 5, 6]),
            )
            .unwrap();
        scenario
            .add_sensor_with_fov(
                "RECT",
                "STATION",
                SensorFov::Rectangular { half_width_deg: 20.0, half_height_deg: 10.0 },
                Boresight::Tracking { target: "TARGET-1".to_string() },
                None,
            )
            .unwrap();
        scenario
    }

    #[test]
    fn fov_and_boresight_round_trip() {
        let scenario = scenario_with_all();
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":7"));
        assert!(text.contains("\"fov\":{"));
        assert!(text.contains("\"boresight\":{"));
        let back = Scenario::from_json_bytes(&bytes).unwrap();
        let cone = back.sensors.iter().find(|sensor| sensor.name == "CONE").expect("cone");
        assert_eq!(cone.fov, SensorFov::Cone { half_angle_deg: 45.0 });
        assert_eq!(cone.boresight, Boresight::Fixed { az_deg: 10.0, el_deg: 5.0 });
        assert_eq!(cone.half_angle_deg, 45.0);
        assert_eq!(cone.az_deg, 10.0);
        let rect = back.sensors.iter().find(|sensor| sensor.name == "RECT").expect("rect");
        assert_eq!(rect.fov, SensorFov::Rectangular { half_width_deg: 20.0, half_height_deg: 10.0 });
        assert_eq!(rect.boresight, Boresight::Tracking { target: "TARGET-1".to_string() });
        assert_eq!(rect.half_angle_deg, 20.0);
        let station = back.facilities.iter().find(|facility| facility.name == "STATION").expect("station");
        assert_eq!(station.elevation_mask_deg, 0.0);
    }

    #[test]
    fn fov_and_tracking_are_validated() {
        let mut scenario = scenario_with_all();
        assert!(
            scenario
                .add_sensor_with_fov("BAD1", "STATION", SensorFov::Cone { half_angle_deg: 0.0 }, Boresight::Fixed { az_deg: 0.0, el_deg: 0.0 }, None)
                .is_err()
        );
        assert!(
            scenario
                .add_sensor_with_fov(
                    "BAD2",
                    "STATION",
                    SensorFov::Rectangular { half_width_deg: -1.0, half_height_deg: 10.0 },
                    Boresight::Fixed { az_deg: 0.0, el_deg: 0.0 },
                    None
                )
                .is_err()
        );
        assert!(
            scenario
                .add_sensor_with_fov(
                    "BAD3",
                    "STATION",
                    SensorFov::Cone { half_angle_deg: 10.0 },
                    Boresight::Fixed { az_deg: 0.0, el_deg: 91.0 },
                    None
                )
                .is_err()
        );
        assert!(
            scenario
                .add_sensor_with_fov(
                    "BAD4",
                    "STATION",
                    SensorFov::Cone { half_angle_deg: 10.0 },
                    Boresight::Tracking { target: "NOPE".to_string() },
                    None
                )
                .is_err()
        );
        assert!(
            scenario
                .add_sensor_with_fov(
                    "BAD5",
                    "STATION",
                    SensorFov::Cone { half_angle_deg: 10.0 },
                    Boresight::Tracking { target: "CONE".to_string() },
                    None
                )
                .is_err()
        );
        scenario
            .set_sensor(
                "CONE",
                SensorFov::Rectangular { half_width_deg: 5.0, half_height_deg: 4.0 },
                Boresight::Tracking { target: "TARGET-1".to_string() },
            )
            .unwrap();
        let cone = scenario.sensors.iter().find(|sensor| sensor.name == "CONE").expect("cone");
        assert_eq!(cone.half_angle_deg, 5.0);
        assert_eq!(cone.az_deg, 0.0);
        assert_eq!(cone.boresight.target(), Some("TARGET-1"));
    }

    #[test]
    fn facility_and_target_setters_validate() {
        let mut scenario = scenario_with_all();
        scenario.set_facility("STATION", 11.0, 21.0, 0.6, 10.0, Some([9, 8, 7])).unwrap();
        let station = scenario.facilities.iter().find(|facility| facility.name == "STATION").expect("station");
        assert!((station.lat_deg - 11.0).abs() < 1e-12);
        assert!((station.elevation_mask_deg - 10.0).abs() < 1e-12);
        assert_eq!(station.color, [9, 8, 7]);
        assert!(scenario.set_facility("STATION", 11.0, 21.0, 0.6, 91.0, None).is_err());
        assert!(scenario.set_target("TARGET-1", 0.0, 0.0, 1.0, 5.0, None).is_ok());
        assert!(scenario.set_target("NOPE", 0.0, 0.0, 1.0, 0.0, None).is_err());
    }

    #[test]
    fn v4_sensor_migrates_to_cone_and_fixed() {
        let scenario = scenario_with_all();
        let v5 = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&v5).unwrap();
        value["schemaVersion"] = serde_json::json!(4);
        if let Some(objects) = value["objects"].as_array_mut() {
            for object in objects {
                if object.get("kind").and_then(serde_json::Value::as_str) == Some("sensor") {
                    let fov = object.get("fov").cloned().unwrap_or(serde_json::Value::Null);
                    let boresight = object.get("boresight").cloned().unwrap_or(serde_json::Value::Null);
                    object["halfAngleDeg"] = fov.get("halfAngleDeg").cloned().unwrap_or(serde_json::Value::Null);
                    object["azDeg"] = boresight.get("azDeg").cloned().unwrap_or(serde_json::Value::Null);
                    object["elDeg"] = boresight.get("elDeg").cloned().unwrap_or(serde_json::Value::Null);
                    if let Some(map) = object.as_object_mut() {
                        map.remove("fov");
                        map.remove("boresight");
                    }
                } else if matches!(object.get("kind").and_then(serde_json::Value::as_str), Some("facility" | "target")) {
                    if let Some(map) = object.as_object_mut() {
                        map.remove("elevationMaskDeg");
                    }
                }
            }
        }
        // A v4 file cannot express a tracking boresight, so drop the tracking sensor when
        // constructing the legacy fixture; the fixed sensor still exercises the migration.
        if let Some(objects) = value["objects"].as_array_mut() {
            objects.retain(|object| object.get("name").and_then(serde_json::Value::as_str) != Some("RECT"));
        }
        let v4 = serde_json::to_vec(&value).unwrap();
        let migrated = Scenario::from_json_bytes(&v4).unwrap();
        let cone = migrated.sensors.iter().find(|sensor| sensor.name == "CONE").expect("cone");
        assert_eq!(cone.fov, SensorFov::Cone { half_angle_deg: 45.0 });
        assert_eq!(cone.boresight, Boresight::Fixed { az_deg: 10.0, el_deg: 5.0 });
        let station = migrated.facilities.iter().find(|facility| facility.name == "STATION").expect("station");
        assert_eq!(station.elevation_mask_deg, 0.0);
        let saved = String::from_utf8(migrated.to_json_bytes().unwrap()).unwrap();
        assert!(saved.contains("\"schemaVersion\":7"));
    }

    #[test]
    fn tracking_sensor_follows_rename_and_cascades_on_remove() {
        let mut scenario = scenario_with_all();
        scenario.rename_object("TARGET-1", "TARGET-2").unwrap();
        let rect = scenario.sensors.iter().find(|sensor| sensor.name == "RECT").expect("rect");
        assert_eq!(rect.boresight.target(), Some("TARGET-2"));
        let removed = scenario.remove_object("TARGET-2").unwrap();
        assert!(removed.iter().any(|object| object.name == "RECT"));
        assert!(scenario.object("RECT").is_none());
    }
}

#[cfg(test)]
mod m5_tests {
    use super::*;

    #[test]
    fn access_settings_defaults_and_validation() {
        let defaults = AccessSettings::default();
        assert!((defaults.step_seconds - 60.0).abs() < 1e-12);
        assert!((defaults.tolerance_seconds - 1.0).abs() < 1e-12);
        assert!(defaults.validate().is_ok());
        for bad in [
            AccessSettings { step_seconds: 0.0, tolerance_seconds: 0.5 },
            AccessSettings { step_seconds: f64::NAN, tolerance_seconds: 0.5 },
            AccessSettings { step_seconds: 60.0, tolerance_seconds: 0.0 },
            AccessSettings { step_seconds: 60.0, tolerance_seconds: 61.0 },
            AccessSettings { step_seconds: 60.0, tolerance_seconds: f64::NAN },
        ] {
            assert!(bad.validate().is_err(), "bad access settings must be rejected: {bad:?}");
        }
    }

    #[test]
    fn access_settings_round_trip_and_v5_migration() {
        let mut scenario = Scenario::sample();
        scenario.access = AccessSettings { step_seconds: 10.0, tolerance_seconds: 0.5 };
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":7"));
        assert!(text.contains("\"access\":{"));
        assert!(text.contains("\"stepSeconds\":10.0"));
        let back = Scenario::from_json_bytes(&bytes).unwrap();
        assert_eq!(back.access, scenario.access);

        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["schemaVersion"] = serde_json::json!(5);
        if let Some(map) = value.as_object_mut() {
            map.remove("access");
        }
        let v5 = serde_json::to_vec(&value).unwrap();
        let migrated = Scenario::from_json_bytes(&v5).unwrap();
        assert_eq!(migrated.access, AccessSettings::default());
    }

    #[test]
    fn scenario_can_update_access_settings() {
        let mut scenario = Scenario::sample();
        let settings = scenario.set_access_settings(AccessSettings { step_seconds: 30.0, tolerance_seconds: 2.0 }).unwrap();
        assert!((settings.step_seconds - 30.0).abs() < 1e-12);
        assert_eq!(scenario.access.tolerance_seconds, 2.0);
        assert!(scenario.set_access_settings(AccessSettings { step_seconds: 30.0, tolerance_seconds: 31.0 }).is_err());
    }
}

#[cfg(test)]
mod body_tests {
    use super::*;

    #[test]
    fn non_earth_surface_sites_rotate_and_sensors_inherit_host_state() {
        let mut scenario = Scenario::sample();
        scenario.add_facility_on_body("MARS-BASE", BodyId::Mars, 10.0, 20.0, 0.5, None).unwrap();
        scenario.add_target_on_body("MARS-TARGET", BodyId::Mars, -5.0, 30.0, 0.0, None).unwrap();
        scenario.add_sensor("MARS-SENSOR", "MARS-BASE", 20.0, 0.0, 90.0, None).unwrap();
        for (name, lat, lon, height) in [("MARS-BASE", 10.0, 20.0, 0.5), ("MARS-TARGET", -5.0, 30.0, 0.0)] {
            for minutes in [0.0, 300.0] {
                let fixed = scenario.object_state_body_fixed(name, minutes).unwrap();
                let expected = Scenario::surface_offset(BodyId::Mars, lat, lon, height);
                assert!((fixed.position - expected).norm() < 1e-6, "surface site must stay fixed on its host");
            }
        }
        let base = scenario.object_state("MARS-BASE", Frame::Icrf, 20.0).unwrap();
        let sensor = scenario.object_state("MARS-SENSOR", Frame::Icrf, 20.0).unwrap();
        assert_eq!(sensor.parent_body, BodyId::Mars);
        assert_eq!(sensor.position, base.position);
        assert_eq!(sensor.velocity, base.velocity);
    }

    #[test]
    fn non_earth_objects_round_trip_and_report_global_state() {
        let mut scenario = Scenario::sample();
        let elements = OrbitElements {
            semi_major_axis_km: 8_000.0,
            eccentricity: 0.02,
            inclination_deg: 25.0,
            raan_deg: 40.0,
            arg_perigee_deg: 60.0,
            true_anomaly_deg: 10.0,
        };
        scenario.add_satellite_orbit("MARS-ORBITER", BodyId::Mars, Some(elements), None, None).unwrap();
        scenario.add_facility_on_body("MARS-BASE", BodyId::Mars, 10.0, 20.0, 0.5, None).unwrap();
        scenario.add_target_on_body("MARS-TARGET", BodyId::Mars, -5.0, 30.0, 0.0, None).unwrap();

        let satellite_state = scenario.object_state("MARS-ORBITER", Frame::Icrf, 0.0).unwrap();
        assert_eq!(satellite_state.parent_body, BodyId::Mars);
        assert!(satellite_state.position.norm().is_finite());
        assert!(satellite_state.position.norm() > 1_000.0);
        let facility_state = scenario.object_state("MARS-BASE", Frame::Icrf, 0.0).unwrap();
        assert!(facility_state.position.norm() > 1_000.0);
        assert!(scenario.object_state("MARS-BASE", Frame::Ecef, 0.0).is_err());

        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":7"));
        assert!(text.contains("\"body\":\"mars\""));
        assert!(text.contains("\"orbit\""));
        let loaded = Scenario::from_json_bytes(&bytes).unwrap();
        let satellite = loaded.satellite("MARS-ORBITER").unwrap();
        assert_eq!(satellite.body, BodyId::Mars);
        assert!(satellite.elements.is_some());
        assert_eq!(loaded.facilities[0].body, BodyId::Mars);
    }

    #[test]
    fn v6_file_migrates_to_v7_with_earth_bodies() {
        let scenario = Scenario::sample();
        let mut value: serde_json::Value = serde_json::from_slice(&scenario.to_json_bytes().unwrap()).unwrap();
        value["schemaVersion"] = serde_json::json!(6);
        if let Some(objects) = value.get_mut("objects").and_then(|objects| objects.as_array_mut()) {
            for object in objects {
                if let Some(map) = object.as_object_mut() {
                    map.remove("body");
                    map.remove("orbit");
                    map.remove("spkTarget");
                }
            }
        }
        let loaded = Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(loaded.satellites[0].body, BodyId::Earth);
        assert_eq!(loaded.satellites[0].elements, None);
        assert!(String::from_utf8(loaded.to_json_bytes().unwrap()).unwrap().contains("\"schemaVersion\":7"));
    }
    #[test]
    fn heliocentric_states_differ_by_the_sun_origin() {
        let scenario = Scenario::sample();
        let name = scenario.satellites[0].name.clone();
        let geo = scenario.object_state_in_origin(&name, Frame::Icrf, 0.0, Origin::Geocentric).unwrap();
        let helio = scenario.object_state_in_origin(&name, Frame::Icrf, 0.0, Origin::Heliocentric).unwrap();
        let sun_geo = scenario.body_origin(BodyId::Sun, Origin::Geocentric, 0.0).unwrap();
        assert!(((helio.position - geo.position) + sun_geo).norm() < 1e-9);
        assert_eq!(helio.parent_body, BodyId::Earth);
        assert_eq!(geo.parent_body, BodyId::Earth);
        assert!(scenario.object_state_in_origin(&name, Frame::Ecef, 0.0, Origin::Heliocentric).is_err());
        assert!(scenario.object_state_in_origin(&name, Frame::Icrf, 0.0, Origin::Ssb).is_err());
    }
    #[test]
    fn body_fixed_states_match_render_rotation_rules() {
        let scenario = Scenario::sample();
        let name = scenario.satellites[0].name.clone();
        let time = TaiSeconds(scenario.epoch.0);
        let geo = scenario.object_state_in_origin(&name, Frame::Icrf, 0.0, Origin::Geocentric).unwrap();
        let eop = scenario.eop.clone().unwrap_or_default();
        let expected = stkcraft_frames::transform(Frame::Icrf, Frame::Itrf, geo.position, time, &eop).unwrap();
        let fixed = scenario.object_state_body_fixed(&name, 0.0).unwrap();
        assert_eq!(fixed.frame, Frame::Fixed);
        assert_eq!(fixed.parent_body, BodyId::Earth);
        assert!((fixed.position - expected).norm() < 1e-9);

        let elements = OrbitElements {
            semi_major_axis_km: 8_000.0,
            eccentricity: 0.02,
            inclination_deg: 25.0,
            raan_deg: 40.0,
            arg_perigee_deg: 60.0,
            true_anomaly_deg: 10.0,
        };
        let mut mars = Scenario::sample();
        mars.add_satellite_orbit("MARS-ORBITER", BodyId::Mars, Some(elements), None, None).unwrap();
        mars.add_facility_on_body("MARS-BASE", BodyId::Mars, 10.0, 20.0, 0.5, None).unwrap();
        let time = TaiSeconds(mars.epoch.0);
        let geo = mars.object_state_in_origin("MARS-ORBITER", Frame::Icrf, 0.0, Origin::Geocentric).unwrap();
        let parent = mars.body_origin(BodyId::Mars, Origin::Geocentric, 0.0).unwrap();
        let expected = BodyFrame::body_fixed(BodyId::Mars).transform_from_icrf(geo.position - parent, time).unwrap();
        let fixed = mars.object_state_body_fixed("MARS-ORBITER", 0.0).unwrap();
        assert!((fixed.position - expected).norm() < 1e-9);
        let base = mars.object_state_body_fixed("MARS-BASE", 0.0).unwrap();
        let expected_base = Scenario::surface_offset(BodyId::Mars, 10.0, 20.0, 0.5);
        assert!((base.position - expected_base).norm() < 1e-6);
    }
}
