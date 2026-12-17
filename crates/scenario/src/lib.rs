//! Scenario, object tree and the versioned .stkcraft JSON file.
//!
//! Only the current schema is accepted; older files are rejected without modification.
//! Hostile input remains bounded and validated before any file is touched.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use stkcraft_astro::{AstroError, Tle, propagate as astro_propagate};
pub use stkcraft_frames::{Eop, Frame};
use stkcraft_math::Vec3;
use stkcraft_time::{Epoch, EpochParts, TimeSpan, utc_date};
use thiserror::Error;

/// Current .stkcraft schema version. Schema 13 adds the `oem` orbit source.
pub const SCENARIO_SCHEMA_VERSION: u32 = 13;
/// Schema 12: identical to 13 except that it has no `oem` orbit source. It is read and migrated;
/// saving always writes `SCENARIO_SCHEMA_VERSION`.
pub const PREVIOUS_SCENARIO_SCHEMA_VERSION: u32 = 12;
/// Schema 11: no `oem` orbit source, and the display central body could only be Earth, Sun or
/// Moon. It is read and migrated; saving always writes `SCENARIO_SCHEMA_VERSION`.
pub const LEGACY_SCENARIO_SCHEMA_VERSION: u32 = 11;
/// Most distinct OEM files one scenario may reference.
pub const MAX_OEM_SOURCES: usize = 16;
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
    /// A catalogue body (named by its static catalogue id) that has no typed dynamical support.
    #[error("body {0} is in the catalogue but is not supported as a dynamical owner")]
    UnsupportedOwner(String),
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
    /// Every typed body, Earth, Sun and Moon first (the UI order of `render::CentralBody`).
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

    /// Catalogue id of the body; also its project-file name (`body_slug` of `body_id`).
    pub const fn as_str(self) -> &'static str {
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

    /// Typed body shown as this display central body. A const mapping: its callers trace it.
    pub const fn body_id(self) -> BodyId {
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

    /// Whether schema 11 could store this central body: it allowed only Earth, Sun and Moon, so a
    /// schema-11 file naming another body is corrupt rather than migrated.
    pub const fn allowed_in_schema_11(self) -> bool {
        matches!(self, Self::Earth | Self::Sun | Self::Moon)
    }

    /// Parse a display central body name, ignoring ASCII case and surrounding whitespace.
    /// Any of the 32 typed bodies is a display central body; any other name returns `None`.
    /// The input is untrusted text, so only its length is traced.
    pub fn parse(value: &str) -> Option<Self> {
        let body = Self::ALL.into_iter().find(|body| body.as_str().eq_ignore_ascii_case(value.trim()));
        stkcraft_trace::function_result("scenario::CentralBody::parse", || {
            stkcraft_trace::json!({
                "input": {"chars": value.chars().count()},
                "output": {"central_body": body.map(Self::as_str), "naif_id": body.map(|body| body.body_id().naif_id())},
            })
        });
        body
    }
}

/// Position of one object after propagation, in the requested frame.
/// The state carries only the dynamical owner; the scenario's display central body is a view
/// setting (`Scenario::central_body`) and is deliberately not part of a mission state.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub frame: Frame,
    /// Dynamical owner (parent body) of the object.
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

/// Inputs of one rendered scene, taken from one engine snapshot: kernel body positions, bodies a
/// loaded SPK describes but cannot place, ET, body trajectories, orbit periods and GM sources.
/// Every view, export and screenshot builds its render options from one of these
/// (`Engine::scene_inputs`, or the GUI view's cached inputs), so no entry assembles its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneInputs {
    pub body_positions: std::collections::HashMap<String, Vec3>,
    pub epoch_et: Option<f64>,
    pub kernel_unavailable_bodies: std::collections::BTreeSet<String>,
    pub body_trajectories: Vec<stkcraft_ephem::trajectory::BodyTrajectories>,
    pub orbit_periods_minutes: std::collections::HashMap<String, f64>,
    pub orbit_gm_sources: std::collections::HashMap<String, GmBinding>,
}

/// Lower-case body name used by the JSON project format and command results.
pub fn body_slug(body: BodyId) -> String {
    body.name().to_ascii_lowercase()
}
/// Classical osculating elements in a host-centered ICRF-aligned frame at an explicit TAI epoch.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ElementFrame {
    Icrf,
}

/// Explicit user-declared time parameter and compatible coordinate/GM scaling.
/// This declaration performs no relativistic conversion or source authentication.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DynamicalConvention {
    GeocentricTtScaled,
    BarycentricTdbScaled,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OrbitElements {
    pub dynamical_convention: DynamicalConvention,
    pub epoch_tai: Epoch,
    pub frame: ElementFrame,
    pub semi_major_axis_km: f64,
    pub eccentricity: f64,
    pub inclination_deg: f64,
    pub raan_deg: f64,
    pub arg_perigee_deg: f64,
    pub true_anomaly_deg: f64,
}

impl OrbitElements {
    pub fn validate(&self) -> Result<(), ScenarioError> {
        self.epoch_tai.parts()?;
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
pub enum OrbitSource {
    Tle {
        tle: Tle,
        propagator: Propagator,
        hpop: Option<HpopOptions>,
    },
    Elements(OrbitElements),
    Spk(i32),
    /// An imported CCSDS OEM. The scenario keeps only the file identity; the engine verifies the
    /// file and evaluates it. The satellite's `body` is the OEM center.
    Oem(OemSource),
}

/// Identity of an external CCSDS OEM file used as an orbit source: the canonical path, the pinned
/// SHA-256 of its bytes, its useable coverage (TAI) and segment count. The file is referenced, never
/// embedded, and is never read or written by this crate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OemSource {
    pub path: String,
    pub sha256: String,
    pub source_kind: String,
    pub coverage_start_tai: EpochParts,
    pub coverage_stop_tai: EpochParts,
    pub segments: u32,
}

impl OemSource {
    pub const SOURCE_KIND: &'static str = "user-supplied";
    /// Matches the OEM parser's segment cap.
    pub const MAX_SEGMENTS: u32 = 1_000;

    /// First and last useable TAI epochs.
    pub fn coverage(&self) -> Result<(Epoch, Epoch), ScenarioError> {
        Ok((Epoch::from_parts(self.coverage_start_tai)?, Epoch::from_parts(self.coverage_stop_tai)?))
    }

    /// Check the identity and bounds. DEBUG contract `scenario::OemSource::validate`: segment
    /// count, path length and the first 12 hex digits of the hash in; the coverage length in
    /// seconds and the failing field out. The path itself is never recorded.
    pub fn validate(&self) -> Result<(), ScenarioError> {
        let result = self.validate_untraced();
        stkcraft_trace::function_result("scenario::OemSource::validate", || {
            stkcraft_trace::json!({
                "input": {"segments": self.segments, "path_bytes": self.path.len(), "sha256_prefix": self.sha256.get(..12)},
                "output": {"coverage_seconds": self.coverage().ok().and_then(|(start, stop)| stop.duration_since(start).ok()).map(TimeSpan::seconds_f64)},
                "error_field": result.as_ref().err().map(|(field, _)| *field),
            })
        });
        result.map_err(|(_, error)| error)
    }

    fn validate_untraced(&self) -> Result<(), (&'static str, ScenarioError)> {
        validate_scenario_path(Path::new(&self.path)).map_err(|error| ("path", error))?;
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(("sha256", ScenarioError::Corrupt("OEM SHA-256 must be 64 lowercase hexadecimal digits".into())));
        }
        if self.source_kind != Self::SOURCE_KIND {
            return Err(("source_kind", ScenarioError::Corrupt("OEM source kind must be user-supplied".into())));
        }
        if self.segments == 0 || self.segments > Self::MAX_SEGMENTS {
            return Err(("segments", ScenarioError::Corrupt("OEM segment count is out of range".into())));
        }
        let (start, stop) = self.coverage().map_err(|error| ("coverage", error))?;
        if start >= stop {
            return Err(("coverage", ScenarioError::Corrupt("OEM coverage must start before it stops".into())));
        }
        Ok(())
    }
}

impl OrbitSource {
    pub fn oem(&self) -> Option<&OemSource> {
        if let Self::Oem(source) = self { Some(source) } else { None }
    }
    pub fn tle(&self) -> Option<&Tle> {
        if let Self::Tle { tle, .. } = self { Some(tle) } else { None }
    }
    pub fn tle_model(&self) -> Option<(Propagator, Option<HpopOptions>)> {
        if let Self::Tle { propagator, hpop, .. } = self { Some((*propagator, *hpop)) } else { None }
    }
    pub fn elements(&self) -> Option<OrbitElements> {
        if let Self::Elements(value) = self { Some(*value) } else { None }
    }
    pub fn spk_target(&self) -> Option<i32> {
        if let Self::Spk(value) = self { Some(*value) } else { None }
    }
}

#[derive(Clone, Debug)]
pub struct Satellite {
    pub name: String,
    pub body: BodyId,
    pub orbit_source: OrbitSource,
    pub color: [u8; 3],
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
    pub fn orbit_summary(&self) -> Option<OrbitSummary> {
        let tle = self.orbit_source.tle()?;
        Some(OrbitSummary {
            inclination_deg: tle.inclination_deg,
            raan_deg: tle.raan_deg,
            eccentricity: tle.eccentricity,
            arg_perigee_deg: tle.arg_perigee_deg,
            mean_anomaly_deg: tle.mean_anomaly_deg,
            mean_motion_rev_per_day: tle.mean_motion_rev_day,
            semi_major_axis_km: tle.semi_major_axis_km(),
            period_minutes: tle.period_minutes(),
        })
    }
}

#[derive(Clone, Debug)]
pub struct ScenarioIdentity(Arc<()>);

impl PartialEq for ScenarioIdentity {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for ScenarioIdentity {}

#[derive(Debug)]
pub struct Scenario {
    identity: ScenarioIdentity,
    pub name: String,
    pub epoch: Epoch,
    pub start: Epoch,
    pub stop: Epoch,
    pub policy_id: String,
    pub policy_version: u32,
    pub central_body: CentralBody,
    pub display_frame: Frame,
    pub eop: Option<Eop>,
    pub display: DisplaySettings,
    pub access: AccessSettings,
    pub gm_bindings: Vec<GmBinding>,
    pub satellites: Vec<Satellite>,
    pub facilities: Vec<Facility>,
    pub targets: Vec<Target>,
    pub sensors: Vec<Sensor>,
}

impl Clone for Scenario {
    fn clone(&self) -> Self {
        Self {
            identity: ScenarioIdentity(Arc::new(())),
            name: self.name.clone(),
            epoch: self.epoch,
            start: self.start,
            stop: self.stop,
            policy_id: self.policy_id.clone(),
            policy_version: self.policy_version,
            central_body: self.central_body,
            display_frame: self.display_frame,
            eop: self.eop.clone(),
            display: self.display,
            access: self.access,
            gm_bindings: self.gm_bindings.clone(),
            satellites: self.satellites.clone(),
            facilities: self.facilities.clone(),
            targets: self.targets.clone(),
            sensors: self.sensors.clone(),
        }
    }
}

/// Immutable identity of the exact external PCK variable used by a host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GmBinding {
    pub dynamical_convention: DynamicalConvention,
    pub naif_id: i32,
    pub path: String,
    pub sha256: String,
    pub variable: String,
    pub source_kind: String,
    /// Binary64 bit pattern encoded as 16 hexadecimal digits, in km^3/s^2.
    pub gm_bits: String,
}

impl GmBinding {
    pub fn validate(&self) -> Result<f64, ScenarioError> {
        if self.dynamical_convention == DynamicalConvention::GeocentricTtScaled && self.naif_id != BodyId::Earth.naif_id() {
            return Err(ScenarioError::InvalidValue("geocentric TT-scaled GM requires Earth host".into()));
        }
        if self.path.is_empty()
            || self.path.len() > 4096
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || self.variable != format!("BODY{}_GM", self.naif_id)
            || self.source_kind != "user-supplied"
            || self.gm_bits.len() != 16
        {
            return Err(ScenarioError::Corrupt("invalid PCK GM binding identity".into()));
        }
        let bits = u64::from_str_radix(&self.gm_bits, 16).map_err(|_| ScenarioError::Corrupt("invalid PCK GM bit pattern".into()))?;
        let gm = f64::from_bits(bits);
        if !gm.is_finite() || gm <= 0.0 {
            return Err(ScenarioError::Corrupt("PCK GM must be finite and positive".into()));
        }
        Ok(gm)
    }
}

/// Validate externally supplied GM binding identities and resource bounds.
pub fn validate_gm_bindings(bindings: &[GmBinding]) -> Result<(), ScenarioError> {
    const MAX_GM_BINDINGS: usize = 32;
    const MAX_GM_FILES: usize = 4;
    if bindings.len() > MAX_GM_BINDINGS {
        return Err(ScenarioError::Corrupt("too many host GM bindings".into()));
    }
    let mut ids = HashSet::new();
    let mut paths = HashSet::new();
    for binding in bindings {
        binding.validate()?;
        validate_scenario_path(Path::new(&binding.path))?;
        if !stkcraft_ephem::BodyCatalog::all().iter().any(|body| body.naif_id == binding.naif_id) {
            return Err(ScenarioError::Corrupt("unsupported GM host NAIF ID".into()));
        }
        paths.insert(&binding.path);
        if paths.len() > MAX_GM_FILES {
            return Err(ScenarioError::Corrupt("too many distinct PCK files".into()));
        }
        if !ids.insert(binding.naif_id) {
            return Err(ScenarioError::Corrupt("duplicate PCK GM body binding".into()));
        }
    }
    Ok(())
}

/// Check the declared dynamical contract without converting coordinates or constants.
pub fn validate_element_binding(body: BodyId, elements: &OrbitElements, bindings: &[GmBinding]) -> Result<(), ScenarioError> {
    if elements.dynamical_convention == DynamicalConvention::GeocentricTtScaled && body != BodyId::Earth {
        return Err(ScenarioError::InvalidValue("geocentric TT-scaled elements require Earth host".into()));
    }
    if let Some(binding) = bindings.iter().find(|binding| binding.naif_id == body.naif_id()) {
        if binding.dynamical_convention != elements.dynamical_convention {
            return Err(ScenarioError::InvalidValue("element and GM dynamical conventions differ".into()));
        }
    }
    Ok(())
}

fn validate_satellite_conventions(satellites: &[Satellite], bindings: &[GmBinding]) -> Result<(), ScenarioError> {
    for satellite in satellites {
        if let OrbitSource::Elements(elements) = &satellite.orbit_source {
            validate_element_binding(satellite.body, elements, bindings)?;
        }
    }
    Ok(())
}

/// Policy id/version a new scenario stamps from the time crate.
pub fn default_policy() -> (String, u32) {
    (stkcraft_time::leap_second_policy().0, SCENARIO_POLICY_VERSION)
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
struct ScenarioFile {
    schema_version: u32,
    name: String,
    epoch_tai: EpochParts,
    start_tai: EpochParts,
    stop_tai: EpochParts,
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
    gm_bindings: Vec<GmBinding>,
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

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum OrbitFile {
    Tle { tle: [String; 2], propagator: Propagator, hpop: Option<HpopOptions> },
    Elements { elements: OrbitElements },
    Spk { target: i32 },
    Oem { oem: OemSource },
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ObjectFile {
    kind: String,
    name: String,
    color: [u8; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orbit_source: Option<OrbitFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lat_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lon_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height_km: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    elevation_mask_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fov: Option<SensorFovFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boresight: Option<BoresightFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<String>,
}

/// Schema version read, load class and result of `Scenario::load_schema`.
type SchemaLoad = (Option<u32>, &'static str, Result<Scenario, ScenarioError>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionPeek {
    schema_version: u32,
}

impl Scenario {
    /// EOP policy behind every Earth-rotation result of this scenario: `provided` when `eop.set` gave
    /// values, `zero_default` when UT1-UTC = 0 and no polar motion are used because none was set.
    /// Replies, views, exports, screenshots and report files all label results by this one rule.
    /// DEBUG contract `scenario::eop_source`: whether EOP is set in; the class out. EOP values are
    /// never recorded.
    pub fn eop_source(&self) -> &'static str {
        let has_eop = self.eop.is_some();
        let source = if has_eop { "provided" } else { "zero_default" };
        stkcraft_trace::function_result(
            "scenario::eop_source",
            || stkcraft_trace::json!({"input": {"has_eop": has_eop}, "output": {"source": source}}),
        );
        source
    }

    /// An opaque identity retained by the caller; clones and loaded scenarios receive new identities.
    pub fn identity(&self) -> ScenarioIdentity {
        self.identity.clone()
    }
    pub fn set_gm_binding(&mut self, binding: GmBinding) -> Result<(), ScenarioError> {
        let mut bindings = self.gm_bindings.clone();
        bindings.retain(|item| item.naif_id != binding.naif_id);
        bindings.push(binding);
        validate_gm_bindings(&bindings)?;
        validate_satellite_conventions(&self.satellites, &bindings)?;
        self.gm_bindings = bindings;
        Ok(())
    }
    /// A blank scenario: no satellites, facilities, targets or sensors.
    pub fn empty(name: &str) -> Self {
        let epoch = utc_date(2026, 1, 1).and_then(Epoch::from_utc).unwrap_or_default();
        let (policy_id, policy_version) = default_policy();
        Self {
            identity: ScenarioIdentity(Arc::new(())),
            name: name.to_string(),
            epoch,
            start: epoch,
            stop: epoch.checked_add(TimeSpan::from_nanoseconds(604_800_000_000_000)).unwrap_or(epoch),
            policy_id,
            policy_version,
            central_body: CentralBody::Earth,
            display_frame: Frame::Icrf,
            eop: None,
            display: DisplaySettings::default(),
            access: AccessSettings::default(),
            gm_bindings: Vec::new(),
            satellites: Vec::new(),
            facilities: Vec::new(),
            targets: Vec::new(),
            sensors: Vec::new(),
        }
    }

    pub fn sample() -> Self {
        // Historical public GP elements retrieved from CelesTrak on 2026-11-09.
        // They are an example at the listed epoch, not live satellite positions.
        let epoch = utc_date(2026, 11, 8).and_then(Epoch::from_utc).unwrap_or_default();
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
                orbit_source: OrbitSource::Tle { tle, propagator: Propagator::Sgp4, hpop: None },
                color: [80, 200, 255],
            });
        }
        if let Ok(tle) = gps {
            satellites.push(Satellite {
                name: tle.name.clone(),
                body: BodyId::Earth,
                orbit_source: OrbitSource::Tle { tle, propagator: Propagator::Sgp4, hpop: None },
                color: [255, 190, 90],
            });
        }
        let (policy_id, policy_version) = default_policy();
        Self {
            identity: ScenarioIdentity(Arc::new(())),
            name: "Sample Scenario (historical TLE: 2026-11-08)".to_string(),
            epoch,
            start: epoch,
            stop: epoch.checked_add(TimeSpan::from_nanoseconds(604_800_000_000_000)).unwrap_or(epoch),
            policy_id,
            policy_version,
            central_body: CentralBody::Earth,
            display_frame: Frame::Icrf,
            eop: None,
            display: DisplaySettings::default(),
            access: AccessSettings::default(),
            gm_bindings: Vec::new(),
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
            orbit_source: OrbitSource::Tle { tle, propagator: Propagator::Sgp4, hpop: None },
            color,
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
        if let Some(elements) = elements.as_ref() {
            elements.validate()?;
            validate_element_binding(body, elements, &self.gm_bindings)?;
        }
        let orbit_source = match (elements, spk_target) {
            (Some(elements), None) => OrbitSource::Elements(elements),
            (None, Some(target)) => OrbitSource::Spk(target),
            _ => return Err(ScenarioError::InvalidValue("exactly one orbit source is required".to_string())),
        };
        let color = color.unwrap_or_else(|| self.next_color());
        self.satellites.push(Satellite { name: name.to_string(), body, orbit_source, color });
        self.satellites.last().ok_or_else(|| ScenarioError::Corrupt("satellite disappeared".to_string()))
    }

    /// Create a satellite whose orbit source is an imported CCSDS OEM; `body` is the OEM center.
    /// Only the file identity is stored: the engine reads, verifies and evaluates the file.
    /// DEBUG contract `scenario::Scenario::add_satellite_oem`: body NAIF id, segment count and
    /// satellite count in; success out. Names and paths are never recorded.
    pub fn add_satellite_oem(&mut self, name: &str, body: BodyId, source: OemSource, color: Option<[u8; 3]>) -> Result<&Satellite, ScenarioError> {
        let (segments, before) = (source.segments, self.satellites.len());
        let result = self.add_satellite_oem_untraced(name, body, source, color);
        stkcraft_trace::function_result("scenario::Scenario::add_satellite_oem", || {
            stkcraft_trace::json!({
                "input": {"body_naif_id": body.naif_id(), "segments": segments, "satellites": before},
                "output": {"added": result.is_ok()},
            })
        });
        result?;
        self.satellites.last().ok_or_else(|| ScenarioError::Corrupt("satellite disappeared".to_string()))
    }

    fn add_satellite_oem_untraced(&mut self, name: &str, body: BodyId, source: OemSource, color: Option<[u8; 3]>) -> Result<(), ScenarioError> {
        self.ensure_new_name(name)?;
        self.ensure_capacity()?;
        source.validate()?;
        let distinct = {
            let mut paths: HashSet<&str> =
                self.satellites.iter().filter_map(|satellite| satellite.orbit_source.oem()).map(|oem| oem.path.as_str()).collect();
            paths.insert(source.path.as_str());
            paths.len()
        };
        if distinct > MAX_OEM_SOURCES {
            return Err(ScenarioError::InvalidValue(format!("a scenario may reference at most {MAX_OEM_SOURCES} OEM files")));
        }
        let color = color.unwrap_or_else(|| self.next_color());
        self.satellites.push(Satellite { name: name.to_string(), body, orbit_source: OrbitSource::Oem(source), color });
        Ok(())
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
        Ok(ObjectState { position, velocity, frame, parent_body })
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
        Ok(ObjectState { position, velocity, frame: Frame::Fixed, parent_body })
    }

    /// Body-fixed position of a surface object (facility, target, or a sensor on a facility)
    /// straight from its stored latitude, longitude and height: Earth uses the WGS84 geodetic
    /// conversion that defines its ECEF position, other bodies their reference ellipsoid. Returns
    /// `Ok(None)` for satellites and sensors on satellites, which move relative to the body.
    pub fn surface_body_fixed(&self, name: &str) -> Result<Option<(BodyId, Vec3)>, ScenarioError> {
        let result = self.surface_body_fixed_untraced(name);
        // Object names and stored coordinates are user data; only the owner and result are traced.
        stkcraft_trace::function_result("Scenario::surface_body_fixed", || {
            let output = match &result {
                Ok(Some((body, p))) => {
                    stkcraft_trace::json!({"surface": true, "owner_naif_id": body.naif_id(), "frame": "bodyfixed", "units": "km", "position_km": [p.x, p.y, p.z]})
                }
                Ok(None) => stkcraft_trace::json!({"surface": false}),
                Err(_) => stkcraft_trace::Value::Null,
            };
            let error = result.as_ref().err().map(|error| match error {
                ScenarioError::UnknownObject(_) => "unknown_object",
                ScenarioError::InvalidParent(_) => "invalid_parent",
                _ => "invalid_value",
            });
            stkcraft_trace::json!({"output": output, "error_class": error})
        });
        result
    }

    fn surface_body_fixed_untraced(&self, name: &str) -> Result<Option<(BodyId, Vec3)>, ScenarioError> {
        let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
        let (body, lat_deg, lon_deg, height_km) = match object {
            ObjectRef::Satellite(_) => return Ok(None),
            ObjectRef::Facility(facility) => (facility.body, facility.lat_deg, facility.lon_deg, facility.height_km),
            ObjectRef::Target(target) => (target.body, target.lat_deg, target.lon_deg, target.height_km),
            ObjectRef::Sensor(sensor) => match self.object(&sensor.parent) {
                Some(ObjectRef::Satellite(_)) => return Ok(None),
                Some(ObjectRef::Facility(facility)) => (facility.body, facility.lat_deg, facility.lon_deg, facility.height_km),
                _ => return Err(ScenarioError::InvalidParent(sensor.parent.clone())),
            },
        };
        if ![lat_deg, lon_deg, height_km].iter().all(|value| value.is_finite()) {
            return Err(ScenarioError::InvalidValue("surface coordinates must be finite".to_string()));
        }
        let position = if body == BodyId::Earth {
            stkcraft_frames::geodetic_to_ecef(lat_deg.to_radians(), lon_deg.to_radians(), height_km)
        } else {
            Self::surface_offset(body, lat_deg, lon_deg, height_km)
        };
        Ok(Some((body, position)))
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
        if matches!(object, ObjectRef::Satellite(satellite) if satellite.orbit_source.spk_target().is_some()) {
            return Err(ScenarioError::InvalidValue(format!("{name}: selected SPK state requires a kernel-aware service")));
        }
        // The scenario never reads files: an OEM state needs the engine's verified OEM service.
        if matches!(object, ObjectRef::Satellite(satellite) if satellite.orbit_source.oem().is_some()) {
            return Err(ScenarioError::InvalidValue(format!("{name}: OEM state requires the verified OEM service")));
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
                    let _ = satellite;
                    return Err(ScenarioError::InvalidValue(format!("{name}: verified host GM is unavailable")));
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
            return Err(ScenarioError::InvalidValue(format!("{}: verified host GM is unavailable", satellite.name)));
        }
        let (model, hpop) = satellite.orbit_source.tle_model().ok_or_else(|| ScenarioError::NoState(satellite.name.clone()))?;
        let propagator = match model {
            Propagator::Sgp4 => stkcraft_astro::Propagator::Sgp4,
            Propagator::TwoBody => stkcraft_astro::Propagator::TwoBody,
            Propagator::J2 => stkcraft_astro::Propagator::J2,
            Propagator::J4 => stkcraft_astro::Propagator::J4,
            Propagator::Hpop => stkcraft_astro::Propagator::Hpop(hpop.unwrap_or_default().into_astro()),
        };
        let time = self.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
        let tle = satellite.orbit_source.tle().ok_or_else(|| ScenarioError::NoState(satellite.name.clone()))?;
        let tle_epoch = stkcraft_astro::tle_epoch_tai(tle)?;
        // The public scenario time is relative to its epoch; every TLE propagator,
        // including HPOP's force model, is anchored to the TLE reference instant.
        let tle_minutes = time.duration_since(tle_epoch)?.seconds_f64() / 60.0;
        Ok(astro_propagate(tle, &propagator, tle_minutes)?.position_km)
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

    /// Scenario-relative minutes to a TAI instant: the f64 boundary into the exact epoch.
    fn time_at(&self, minutes: f64) -> Result<Epoch, ScenarioError> {
        let instant = if minutes.is_finite() {
            TimeSpan::from_seconds_f64(minutes * 60.0).and_then(|span| self.epoch.checked_add(span)).map_err(ScenarioError::from)
        } else {
            Err(ScenarioError::InvalidValue("time is not finite".to_string()))
        };
        stkcraft_trace::function_result("Scenario::time_at", || {
            stkcraft_trace::json!({
                "input": {"minutes_after_scenario_epoch": minutes, "scenario_epoch_tai": self.epoch.parts().ok(), "time_scale": "TAI"},
                "output": {"epoch_tai": instant.as_ref().ok().and_then(|epoch| epoch.parts().ok())},
                "error_class": instant.as_ref().err().map(|_| if minutes.is_finite() { "out_of_range" } else { "non_finite" }),
            })
        });
        instant
    }

    /// Serialise and validate the current .stkcraft JSON form before saving it.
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
        validate_gm_bindings(&self.gm_bindings)?;
        validate_satellite_conventions(&self.satellites, &self.gm_bindings)?;
        let mut objects = Vec::with_capacity(self.total_objects());
        for satellite in &self.satellites {
            objects.push(ObjectFile {
                kind: "satellite".to_string(),
                name: satellite.name.clone(),
                color: satellite.color,
                body: Some(body_slug(satellite.body)),
                orbit_source: Some(match &satellite.orbit_source {
                    OrbitSource::Tle { tle, propagator, hpop } => {
                        OrbitFile::Tle { tle: [tle.line1.clone(), tle.line2.clone()], propagator: *propagator, hpop: *hpop }
                    }
                    OrbitSource::Elements(elements) => OrbitFile::Elements { elements: *elements },
                    OrbitSource::Spk(target) => OrbitFile::Spk { target: *target },
                    OrbitSource::Oem(source) => OrbitFile::Oem { oem: source.clone() },
                }),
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
        let file = ScenarioFile {
            schema_version: SCENARIO_SCHEMA_VERSION,
            name: self.name.clone(),
            epoch_tai: self.epoch.parts()?,
            start_tai: self.start.parts()?,
            stop_tai: self.stop.parts()?,
            policy_id: self.policy_id.clone(),
            policy_version: self.policy_version,
            central_body: self.central_body,
            display_frame: self.display_frame.as_str().to_string(),
            eop: self.eop.as_ref().map(|eop| EopFile::from_eop(eop.clone())),
            display: self.display,
            access: self.access,
            gm_bindings: self.gm_bindings.clone(),
            objects,
        };
        let bytes = serde_json::to_vec(&file).map_err(|err| ScenarioError::Corrupt(err.to_string()))?;
        if bytes.len() as u64 > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge { size: bytes.len() as u64, limit: MAX_SCENARIO_BYTES });
        }
        // Public scenario fields can be changed by library callers; reject invalid models before
        // an atomic save can replace a readable project with one the loader would reject.
        Self::from_json_bytes(&bytes)?;
        Ok(bytes)
    }

    /// Parse the current schema (13) or migrate schema 12 or 11. Neither older schema has the `oem`
    /// orbit source, and schema 11 also limits the display central body to Earth, Sun or Moon. Other
    /// schemas are rejected; input bytes are never changed.
    /// DEBUG contract `scenario::load_schema`: the schema version in; the class (`current`,
    /// `migrated_from_12`, `migrated_from_11`, `unsupported`, `corrupt`, `too_large` or `invalid`)
    /// and the central body NAIF id out. Names, paths and error text are never recorded.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, ScenarioError> {
        let (version, class, result) = Self::load_schema(bytes);
        stkcraft_trace::function_result("scenario::load_schema", || {
            stkcraft_trace::json!({
                "input": {"schema_version": version},
                "output": {"class": class, "central_body_naif_id": result.as_ref().ok().map(|scenario| scenario.central_body.body_id().naif_id())},
            })
        });
        result
    }

    fn load_schema(bytes: &[u8]) -> SchemaLoad {
        if bytes.len() as u64 > MAX_SCENARIO_BYTES {
            return (None, "too_large", Err(ScenarioError::TooLarge { size: bytes.len() as u64, limit: MAX_SCENARIO_BYTES }));
        }
        let peek: VersionPeek = match serde_json::from_slice(bytes) {
            Ok(peek) => peek,
            Err(err) => return (None, "corrupt", Err(ScenarioError::Corrupt(err.to_string()))),
        };
        let version = peek.schema_version;
        let class = if version == SCENARIO_SCHEMA_VERSION {
            "current"
        } else if version == PREVIOUS_SCENARIO_SCHEMA_VERSION {
            "migrated_from_12"
        } else if version == LEGACY_SCENARIO_SCHEMA_VERSION {
            "migrated_from_11"
        } else {
            return (Some(version), "unsupported", Err(ScenarioError::UnsupportedSchema(version)));
        };
        let file: ScenarioFile = match serde_json::from_slice(bytes) {
            Ok(file) => file,
            Err(err) => return (Some(version), "corrupt", Err(ScenarioError::Corrupt(err.to_string()))),
        };
        if version == LEGACY_SCENARIO_SCHEMA_VERSION && !file.central_body.allowed_in_schema_11() {
            return (
                Some(version),
                "corrupt",
                Err(ScenarioError::Corrupt(format!("schema 11 allows only earth, sun or moon as central body, not {}", file.central_body.as_str()))),
            );
        }
        if version != SCENARIO_SCHEMA_VERSION && file.objects.iter().any(|object| matches!(object.orbit_source, Some(OrbitFile::Oem { .. }))) {
            return (Some(version), "corrupt", Err(ScenarioError::Corrupt(format!("schema {version} has no OEM orbit source"))));
        }
        match Self::from_file(file) {
            Ok(scenario) => (Some(version), class, Ok(scenario)),
            Err(error) => (Some(version), "invalid", Err(error)),
        }
    }

    fn from_file(file: ScenarioFile) -> Result<Self, ScenarioError> {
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
            Epoch::from_parts(file.epoch_tai)?,
            Epoch::from_parts(file.start_tai)?,
            Epoch::from_parts(file.stop_tai)?,
            file.policy_id,
            file.policy_version,
            file.central_body,
            display_frame,
            eop,
            file.display,
            file.access,
            file.gm_bindings,
            file.objects,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        name: String,
        epoch: Epoch,
        start: Epoch,
        stop: Epoch,
        policy_id: String,
        policy_version: u32,
        central_body: CentralBody,
        display_frame: Frame,
        eop: Option<Eop>,
        display: DisplaySettings,
        access: AccessSettings,
        gm_bindings: Vec<GmBinding>,
        objects: Vec<ObjectFile>,
    ) -> Result<Self, ScenarioError> {
        validate_object_name(&name).map_err(|_| ScenarioError::Corrupt("invalid scenario name".to_string()))?;
        validate_scenario_times(epoch, start, stop)?;
        validate_policy(&policy_id, policy_version)?;
        if let Some(eop) = eop.as_ref() {
            eop.validate()?;
        }
        access.validate()?;
        validate_gm_bindings(&gm_bindings)?;
        if objects.len() > MAX_OBJECTS {
            return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
        }
        let mut names = HashSet::with_capacity(objects.len());
        let mut satellites = Vec::new();
        let mut facilities = Vec::new();
        let mut targets = Vec::new();
        let mut sensors = Vec::new();
        let mut oem_paths: HashSet<String> = HashSet::new();
        for object in objects {
            validate_object_name(&object.name)?;
            if !names.insert(object.name.clone()) {
                return Err(ScenarioError::DuplicateObject(object.name));
            }
            match object.kind.as_str() {
                "satellite" => {
                    reject_fields(&object, true, false, false, false)?;
                    reject_ground_extras(&object)?;
                    reject_sensor_extras(&object)?;
                    let body = parse_object_body(object.body.as_deref())?;
                    let orbit_source = match object.orbit_source.ok_or_else(|| ScenarioError::Corrupt("satellite is missing orbitSource".into()))? {
                        OrbitFile::Tle { tle: lines, propagator, hpop } if body == BodyId::Earth => {
                            if lines[0].len() > MAX_TLE_LINE_BYTES || lines[1].len() > MAX_TLE_LINE_BYTES {
                                return Err(ScenarioError::Corrupt("TLE line too long".into()));
                            }
                            if let Some(hpop) = hpop {
                                hpop.validate()?;
                            }
                            if hpop.is_some() && propagator != Propagator::Hpop {
                                return Err(ScenarioError::Corrupt("HPOP options require HPOP propagator".into()));
                            }
                            OrbitSource::Tle { tle: Tle::parse(&object.name, &lines[0], &lines[1])?, propagator, hpop }
                        }
                        OrbitFile::Elements { elements } => {
                            elements.validate()?;
                            OrbitSource::Elements(elements)
                        }
                        OrbitFile::Spk { target } => OrbitSource::Spk(target),
                        OrbitFile::Oem { oem } => {
                            oem.validate()?;
                            oem_paths.insert(oem.path.clone());
                            if oem_paths.len() > MAX_OEM_SOURCES {
                                return Err(ScenarioError::Corrupt("too many distinct OEM files".into()));
                            }
                            OrbitSource::Oem(oem)
                        }
                        _ => return Err(ScenarioError::Corrupt("TLE requires Earth host".into())),
                    };
                    satellites.push(Satellite { name: object.name, body, orbit_source, color: object.color });
                }
                "facility" => {
                    reject_fields(&object, false, true, false, false)?;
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
                    reject_fields(&object, false, false, true, false)?;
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
                    reject_fields(&object, false, false, false, true)?;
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
        validate_satellite_conventions(&satellites, &gm_bindings)?;
        Ok(Self {
            identity: ScenarioIdentity(Arc::new(())),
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
            gm_bindings,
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
    if object.orbit_source.is_some() { Err(ScenarioError::Corrupt(format!("unexpected satellite field for object {}", object.name))) } else { Ok(()) }
}

fn reject_fields(object: &ObjectFile, satellite: bool, ground: bool, target: bool, sensor: bool) -> Result<(), ScenarioError> {
    let unexpected_ground = !ground && !target && (object.lat_deg.is_some() || object.lon_deg.is_some() || object.height_km.is_some());
    let unexpected_tle = !satellite && object.orbit_source.is_some();
    let unexpected_parent = !sensor && object.parent.is_some();
    let unexpected_body = sensor && object.body.is_some();
    if unexpected_ground || unexpected_tle || unexpected_parent || unexpected_body {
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
        Some(text) => parse_owner_body(text).map_err(|error| match error {
            OwnerBodyError::Unknown => ScenarioError::Corrupt(format!("unknown body {text}")),
            OwnerBodyError::Unsupported(id) => ScenarioError::UnsupportedOwner(id.to_string()),
        }),
        None => Err(ScenarioError::Corrupt("object is missing body".into())),
    }
}

/// Why a body name cannot be used as a dynamical owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerBodyError {
    /// The name is in neither the typed hierarchy nor the body catalogue.
    Unknown,
    /// A catalogue body, named by its static catalogue id, outside the 32 typed owners.
    Unsupported(&'static str),
}

/// Parse a dynamical owner name (ASCII case and surrounding whitespace ignored). Only the 32 typed
/// bodies can own objects; a catalogue body such as Phoebe is reported as unsupported, not unknown.
/// The input is untrusted text, so only its length is traced.
pub fn parse_owner_body(text: &str) -> Result<BodyId, OwnerBodyError> {
    let trimmed = text.trim();
    let result = match BodyId::parse(trimmed) {
        Some(body) => Ok(body),
        None => match stkcraft_ephem::BodyCatalog::all()
            .iter()
            .find(|spec| spec.id.eq_ignore_ascii_case(trimmed) || spec.name.eq_ignore_ascii_case(trimmed))
        {
            Some(spec) => Err(OwnerBodyError::Unsupported(spec.id)),
            None => Err(OwnerBodyError::Unknown),
        },
    };
    stkcraft_trace::function_result("scenario::parse_owner_body", || match &result {
        Ok(body) => stkcraft_trace::json!({"input": {"chars": text.chars().count()}, "output": {"owner_naif_id": body.naif_id()}}),
        Err(OwnerBodyError::Unsupported(id)) => stkcraft_trace::json!({
            "input": {"chars": text.chars().count()},
            "error": "unsupported owner",
            "catalog_id": id,
            "catalog_naif_id": stkcraft_ephem::BodyCatalog::get(id).map(|spec| spec.naif_id),
        }),
        Err(OwnerBodyError::Unknown) => stkcraft_trace::json!({"input": {"chars": text.chars().count()}, "error": "unknown body"}),
    });
    result
}

pub fn orbital_elements_state(elements: &OrbitElements, mu: f64, elapsed_seconds: f64) -> Result<(Vec3, Vec3), ScenarioError> {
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
    let rotation = stkcraft_frames::perifocal_to_icrf(
        elements.raan_deg.to_radians(),
        elements.inclination_deg.to_radians(),
        elements.arg_perigee_deg.to_radians(),
    );
    let (position, velocity) = (rotation.mul_vec(Vec3::new(xv, yv, 0.0)), rotation.mul_vec(Vec3::new(vx, vy, 0.0)));
    if [position, velocity].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
        return Err(ScenarioError::InvalidValue("orbit state is not finite".into()));
    }
    Ok((position, velocity))
}
fn parse_sensor_fields(object: &ObjectFile) -> Result<(SensorFov, Boresight), ScenarioError> {
    let fov = object.fov.as_ref().ok_or_else(|| ScenarioError::Corrupt("sensor is missing fov".into()))?;
    let boresight = object.boresight.as_ref().ok_or_else(|| ScenarioError::Corrupt("sensor is missing boresight".into()))?;
    Ok((fov_from_file(fov)?, boresight_from_file(boresight)?))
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

fn validate_scenario_times(_epoch: Epoch, start: Epoch, stop: Epoch) -> Result<(), ScenarioError> {
    if start > stop {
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
    fn element_and_gm_require_explicit_dynamical_convention() {
        let elements = serde_json::json!({"epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","semiMajorAxisKm":7000.0,"eccentricity":0.0,
            "inclinationDeg":0.0,"raanDeg":0.0,"argPerigeeDeg":0.0,"trueAnomalyDeg":0.0});
        assert!(serde_json::from_value::<super::OrbitElements>(elements).is_err(), "missing element convention must not be guessed");
        let binding = serde_json::json!({"naifId":399,"path":"gm.tpc","sha256":"0".repeat(64),"variable":"BODY399_GM",
            "gmBits":format!("{:016x}", 1.0_f64.to_bits()),"sourceKind":"user-supplied"});
        assert!(serde_json::from_value::<super::GmBinding>(binding).is_err(), "missing GM convention must not be guessed");
    }

    #[test]
    fn convention_contract_rejects_unknown_mismatch_and_non_earth_tt() {
        use super::{BodyId, DynamicalConvention as Convention, ElementFrame, GmBinding, OrbitElements, Scenario};
        let make_elements = |convention| OrbitElements {
            dynamical_convention: convention,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
            frame: ElementFrame::Icrf,
            semi_major_axis_km: 7000.0,
            eccentricity: 0.0,
            inclination_deg: 0.0,
            raan_deg: 0.0,
            arg_perigee_deg: 0.0,
            true_anomaly_deg: 0.0,
        };
        let make_binding = |id, convention| GmBinding {
            dynamical_convention: convention,
            naif_id: id,
            path: "gm.tpc".into(),
            sha256: "0".repeat(64),
            variable: format!("BODY{id}_GM"),
            gm_bits: format!("{:016x}", 1.0_f64.to_bits()),
            source_kind: "user-supplied".into(),
        };
        let mut scenario = Scenario::empty("contract");
        assert!(scenario.add_satellite_orbit("bad", BodyId::Mars, Some(make_elements(Convention::GeocentricTtScaled)), None, None).is_err());
        assert!(scenario.set_gm_binding(make_binding(499, Convention::GeocentricTtScaled)).is_err());
        scenario.add_satellite_orbit("earth-orbiter", BodyId::Earth, Some(make_elements(Convention::GeocentricTtScaled)), None, None).unwrap();
        assert!(scenario.set_gm_binding(make_binding(399, Convention::BarycentricTdbScaled)).is_err());
        assert!(scenario.gm_bindings.is_empty());
        scenario.set_gm_binding(make_binding(399, Convention::GeocentricTtScaled)).unwrap();
        let encoded = scenario.to_json_bytes().unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(saved["schemaVersion"], SCENARIO_SCHEMA_VERSION);
        assert_eq!(saved["gmBindings"][0]["dynamicalConvention"], "geocentricTtScaled");
        assert!(Scenario::from_json_bytes(&encoded).is_ok());
        let mut bad = saved.clone();
        bad["gmBindings"][0]["dynamicalConvention"] = serde_json::json!("barycentricTdbScaled");
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&bad).unwrap()).is_err());
        bad["gmBindings"][0]["dynamicalConvention"] = serde_json::json!("unknown");
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&bad).unwrap()).is_err());
        bad["gmBindings"][0].as_object_mut().unwrap().remove("dynamicalConvention");
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&bad).unwrap()).is_err());
    }

    #[test]
    fn all_prior_schemas_are_rejected_without_modifying_input_bytes() {
        let scenario = super::Scenario::sample();
        let original: serde_json::Value = serde_json::from_slice(&scenario.to_json_bytes().unwrap()).unwrap();
        for version in 1..=10 {
            let mut value = original.clone();
            value["schemaVersion"] = serde_json::json!(version);
            let bytes = serde_json::to_vec(&value).unwrap();
            let before = bytes.clone();
            assert!(matches!(super::Scenario::from_json_bytes(&bytes), Err(super::ScenarioError::UnsupportedSchema(v)) if v == version));
            assert_eq!(bytes, before);
        }
    }
    #[test]
    fn schema_8_is_rejected_without_compatibility_migration() {
        let scenario = super::Scenario::sample();
        let mut value: serde_json::Value = serde_json::from_slice(&scenario.to_json_bytes().unwrap()).unwrap();
        value["schemaVersion"] = serde_json::json!(8);
        assert!(matches!(super::Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()), Err(super::ScenarioError::UnsupportedSchema(8))));
    }

    #[test]
    fn gm_binding_caps_distinct_files_and_preserves_previous_entries() {
        let mut scenario = super::Scenario::sample();
        for (index, id) in [399, 301, 499, 599].into_iter().enumerate() {
            scenario
                .set_gm_binding(super::GmBinding {
                    dynamical_convention: super::DynamicalConvention::BarycentricTdbScaled,
                    naif_id: id,
                    path: format!("pck-{index}.tpc"),
                    sha256: "0".repeat(64),
                    variable: format!("BODY{id}_GM"),
                    gm_bits: format!("{:016x}", 1.0_f64.to_bits()),
                    source_kind: "user-supplied".into(),
                })
                .unwrap();
        }
        let before = scenario.gm_bindings.clone();
        let fifth = super::GmBinding {
            dynamical_convention: super::DynamicalConvention::BarycentricTdbScaled,
            naif_id: 699,
            path: "fifth.tpc".into(),
            sha256: "0".repeat(64),
            variable: "BODY699_GM".into(),
            gm_bits: format!("{:016x}", 1.0_f64.to_bits()),
            source_kind: "user-supplied".into(),
        };
        assert!(scenario.set_gm_binding(fifth).unwrap_err().to_string().contains("too many distinct"));
        assert_eq!(scenario.gm_bindings, before);
    }

    #[test]
    fn elliptical_elements_start_at_the_specified_true_anomaly() {
        let elements = super::OrbitElements {
            dynamical_convention: super::DynamicalConvention::GeocentricTtScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
            frame: super::ElementFrame::Icrf,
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
        let tiny = super::OrbitElements {
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
            frame: ElementFrame::Icrf,
            semi_major_axis_km: 1e-300,
            ..elements
        };
        assert!(super::orbital_elements_state(&tiny, mu, 1.0).is_err());
        assert!(super::orbital_elements_state(&elements, mu, f64::NAN).is_err());
    }
    use super::*;

    #[test]
    fn selected_spk_never_falls_back_to_the_saved_tle_or_sensor_parent() {
        let mut scenario = Scenario::sample();
        let satellite = scenario.satellites.first_mut().unwrap();
        let name = satellite.name.clone();
        satellite.orbit_source = OrbitSource::Spk(-4321);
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
        assert!(iss.orbit_source.tle().unwrap().line1.contains("26312.17541007"));
        assert!(gps.orbit_source.tle().unwrap().line1.contains("26312.06320080"));
        assert!(gps.orbit_source.tle().unwrap().line1.starts_with("1 26407"));
        let expected = utc_date(2026, 11, 8).and_then(Epoch::from_utc).unwrap();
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
        assert!(text.contains("\"schemaVersion\":13"));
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
    fn v1_file_is_rejected() {
        let v1 = format!(
            "{{\"schemaVersion\":1,\"name\":\"Legacy\",\"epochTai\":0.0,\"startTai\":0.0,\"stopTai\":60.0,\"satellites\":[{{\"name\":\"LEGACY-SAT\",\"color\":[1,2,3],\"tle\":[\"{}\",\"{}\"]}}]}}",
            l1(),
            l2()
        );
        assert!(matches!(Scenario::from_json_bytes(v1.as_bytes()), Err(ScenarioError::UnsupportedSchema(1))));
    }

    #[test]
    fn schema_uses_one_tagged_source_and_rejects_extra_source_fields() {
        let scenario = Scenario::sample();
        let mut value: serde_json::Value = serde_json::from_slice(&scenario.to_json_bytes().unwrap()).unwrap();
        let satellite = &mut value["objects"][0];
        assert_eq!(satellite["orbitSource"]["type"], "tle");
        assert!(satellite.get("tle").is_none());
        satellite["orbitSource"]["target"] = serde_json::json!(-42);
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn schema_rejects_legacy_top_level_spk_target() {
        let scenario = Scenario::sample();
        let mut value: serde_json::Value = serde_json::from_slice(&scenario.to_json_bytes().unwrap()).unwrap();
        value["objects"][0]["spkTarget"] = serde_json::json!(-42);
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn schema_rejects_a_sensor_body_that_conflicts_with_its_parent() {
        let scenario = sample_with_all();
        let mut value: serde_json::Value = serde_json::from_slice(&scenario.to_json_bytes().unwrap()).unwrap();
        let sensor = value["objects"].as_array_mut().unwrap().iter_mut().find(|object| object["kind"] == "sensor").unwrap();
        sensor["body"] = serde_json::json!("mars");
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn untyped_catalogue_owner_is_unsupported_not_unknown() {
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
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert_eq!(parse_owner_body(" Mars "), Ok(BodyId::Mars));
        assert_eq!(parse_owner_body("TITAN"), Ok(BodyId::Titan));
        assert_eq!(parse_owner_body(" PHOEBE "), Err(OwnerBodyError::Unsupported("phoebe")));
        assert_eq!(parse_owner_body("Janus"), Err(OwnerBodyError::Unsupported("janus")));
        for unknown in ["xyz", "", "Saturn VI", "milky-way"] {
            assert_eq!(parse_owner_body(unknown), Err(OwnerBodyError::Unknown), "{unknown}");
        }
        drop(guard);
        let records = sink.0.lock().unwrap();
        let traced: Vec<_> = records.iter().filter(|record| record["function"] == "scenario::parse_owner_body").collect();
        assert!(traced.iter().any(|record| record["output"]["owner_naif_id"] == 499));
        assert!(traced.iter().any(|record| record["error"] == "unsupported owner" && record["catalog_naif_id"] == 609));
        assert!(traced.iter().any(|record| record["error"] == "unknown body" && record["input"]["chars"] == 3));
        assert!(traced.iter().all(|record| !record.to_string().contains("PHOEBE") && !record.to_string().contains("xyz")), "raw input is not traced");
        drop(records);

        let scenario = sample_with_all();
        let mut value: serde_json::Value = serde_json::from_slice(&scenario.to_json_bytes().unwrap()).unwrap();
        let facility = value["objects"].as_array_mut().unwrap().iter_mut().find(|object| object["kind"] == "facility").unwrap();
        facility["body"] = serde_json::json!("phoebe");
        let error = Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).unwrap_err();
        assert!(matches!(&error, ScenarioError::UnsupportedOwner(id) if id == "phoebe"), "{error}");
        let facility = value["objects"].as_array_mut().unwrap().iter_mut().find(|object| object["kind"] == "facility").unwrap();
        facility["body"] = serde_json::json!("xyz");
        let error = Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).unwrap_err();
        assert!(matches!(&error, ScenarioError::Corrupt(message) if message.contains("unknown body")), "{error}");
    }

    #[test]
    fn serialization_rejects_an_invalid_tle_host() {
        let mut scenario = Scenario::sample();
        scenario.satellites[0].body = BodyId::Mars;
        assert!(scenario.to_json_bytes().is_err(), "saving must not produce a project that the reader rejects");
    }

    #[test]
    fn source_file_requires_explicit_host() {
        let scenario = Scenario::sample();
        let mut value: serde_json::Value = serde_json::from_slice(&scenario.to_json_bytes().unwrap()).unwrap();
        value["objects"][0].as_object_mut().unwrap().remove("body");
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn earth_spk_source_round_trips_without_tle_model_and_rejects_conflicts() {
        let mut scenario = Scenario::sample();
        scenario.add_satellite_orbit("EARTH-PROBE", BodyId::Earth, None, Some(-42), None).unwrap();
        let bytes = scenario.to_json_bytes().unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let objects = value["objects"].as_array_mut().unwrap();
        let object = objects.iter_mut().find(|object| object["name"] == "EARTH-PROBE").unwrap();
        assert_eq!(object["orbitSource"]["type"], "spk");
        assert_eq!(object["orbitSource"]["target"], -42);
        assert!(object["orbitSource"].get("propagator").is_none());
        let back = Scenario::from_json_bytes(&bytes).unwrap();
        let source = &back.satellite("EARTH-PROBE").unwrap().orbit_source;
        assert_eq!(source.spk_target(), Some(-42));
        assert!(source.tle_model().is_none());
        object["orbitSource"]["propagator"] = serde_json::json!("sgp4");
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn unsupported_schema_unknown_fields_and_kinds_are_rejected() {
        let scenario = sample_with_all();
        let text = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
        let unsupported = text.replace("\"schemaVersion\":13", "\"schemaVersion\":99");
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
            Tle::parse_strict(&satellite.name, &satellite.orbit_source.tle().unwrap().line1, &satellite.orbit_source.tle().unwrap().line2).unwrap();
            assert_eq!(satellite.orbit_source.tle().unwrap().epoch_year, 2026);
            assert!((312.0..313.0).contains(&satellite.orbit_source.tle().unwrap().epoch_day));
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
        scenario.epoch = Epoch::from_utc(utc_date(2024, 1, 1).unwrap()).unwrap().checked_add(TimeSpan::from_seconds_f64(43_200.0).unwrap()).unwrap();
        for propagator in [Propagator::Sgp4, Propagator::TwoBody, Propagator::J2, Propagator::J4, Propagator::Hpop] {
            if let OrbitSource::Tle { propagator: model, .. } = &mut scenario.satellites[0].orbit_source {
                *model = propagator;
            }
            let first = scenario.object_state("SYNTHETIC", Frame::Icrf, 30.0).unwrap();
            let mut shifted = scenario.clone();
            shifted.epoch = shifted.epoch.checked_add(TimeSpan::from_seconds_f64(6.0 * 3_600.0).unwrap()).unwrap();
            let second = shifted.object_state("SYNTHETIC", Frame::Icrf, -330.0).unwrap();
            assert!((first.position - second.position).norm() < 1e-8, "{propagator:?}: same TAI must yield the same state");
            assert!((first.velocity - second.velocity).norm() < 1e-8);
            let reference = astro_propagate(
                scenario.satellites[0].orbit_source.tle().unwrap(),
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

    #[test]
    fn tle_propagation_keeps_a_one_nanosecond_epoch_difference() {
        let mut scenario = Scenario::empty("nanosecond");
        scenario
            .add_satellite(
                "SYNTHETIC",
                "1 25544U 98067A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345",
                None,
            )
            .unwrap();
        scenario.epoch = Epoch::from_utc(utc_date(2024, 1, 1).unwrap()).unwrap().checked_add(TimeSpan::from_seconds_f64(43_200.0).unwrap()).unwrap();
        let first = scenario.object_state("SYNTHETIC", Frame::Teme, 0.0).unwrap();
        scenario.epoch = scenario.epoch.checked_add(TimeSpan::from_nanoseconds(1)).unwrap();
        let second = scenario.object_state("SYNTHETIC", Frame::Teme, 0.0).unwrap();
        let displacement = (first.position - second.position).norm();
        assert!(displacement > 1e-10 && displacement < 1e-7, "one nanosecond displacement: {displacement} km");
    }

    fn eop() -> Eop {
        Eop { ut1_minus_utc_s: 0.1, xp_arcsec: 0.2, yp_arcsec: -0.3, source: "scenario".to_string(), version: "1".to_string() }
    }

    #[test]
    fn display_central_body_parses_to_typed_bodies_and_traces() {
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
        // All 32 bodies parse outside the traced scope: the trace keeps 16 records per function.
        for body in CentralBody::ALL {
            assert_eq!(CentralBody::parse(body.as_str()), Some(body));
            assert_eq!(CentralBody::parse(&body.as_str().to_ascii_uppercase()), Some(body));
        }
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert_eq!(CentralBody::parse(" Moon "), Some(CentralBody::Moon));
        assert_eq!(CentralBody::parse(" TITAN "), Some(CentralBody::Titan));
        for bad in ["", "earth2", "phoebe", "amalthea"] {
            assert_eq!(CentralBody::parse(bad), None, "{bad}");
        }
        drop(guard);
        assert_eq!(CentralBody::ALL.len(), 32);
        assert_eq!(CentralBody::ALL[..3].iter().map(|body| body.body_id().naif_id()).collect::<Vec<_>>(), [399, 10, 301], "Earth, Sun, Moon first");
        for body in BodyId::ALL {
            let matches: Vec<_> = CentralBody::ALL.into_iter().filter(|central| central.body_id() == body).collect();
            assert_eq!(matches.len(), 1, "{body:?} is a display central body exactly once");
            assert_eq!(matches[0].as_str(), body_slug(body));
            assert_eq!(serde_json::to_value(matches[0]).unwrap(), serde_json::json!(body_slug(body)), "project-file name of {body:?}");
            assert_eq!(matches[0].allowed_in_schema_11(), matches!(body, BodyId::Earth | BodyId::Sun | BodyId::Moon));
        }
        let records = sink.0.lock().unwrap();
        let parsed: Vec<_> = records.iter().filter(|record| record["function"] == "scenario::CentralBody::parse").collect();
        assert!(parsed.iter().any(|record| record["output"]["central_body"] == "moon" && record["output"]["naif_id"] == 301));
        assert!(parsed.iter().any(|record| record["input"]["chars"] == 8 && record["output"]["central_body"].is_null()));
        assert!(parsed.iter().all(|record| !record.to_string().contains("phoebe")), "raw input text is not traced");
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
        assert_eq!(icrf.parent_body, BodyId::Earth);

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
        assert_eq!(icrf.parent_body, BodyId::Earth);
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
    fn v2_file_is_rejected() {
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
        assert!(matches!(Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()), Err(ScenarioError::UnsupportedSchema(2))));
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
            let OrbitSource::Tle { propagator: model, hpop, .. } = &mut satellite.orbit_source else {
                return;
            };
            *model = propagator;
            *hpop = if propagator == Propagator::Hpop {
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
    fn schema_v9_round_trips_propagator_and_hpop() {
        let mut scenario = Scenario::sample();
        let name = satellite(&mut scenario);
        if let Some(satellite) = scenario.satellites.iter_mut().find(|satellite| satellite.name == name) {
            let OrbitSource::Tle { propagator, hpop, .. } = &mut satellite.orbit_source else {
                return;
            };
            *propagator = Propagator::Hpop;
            *hpop = Some(HpopOptions { gravity_degree: 4, drag: true, srp: false, third_body: true, step_seconds: 45.0, ..HpopOptions::default() });
        }
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":13"));
        assert!(text.contains("\"propagator\":\"hpop\""));
        assert!(text.contains("\"hpop\":{"));

        let back = Scenario::from_json_bytes(&bytes).unwrap();
        let satellite = back.satellite(&name).unwrap();
        assert_eq!(satellite.orbit_source.tle_model().unwrap().0, Propagator::Hpop);
        let hpop = satellite.orbit_source.tle_model().unwrap().1.expect("hpop options");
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
            let OrbitSource::Tle { propagator, hpop, .. } = &mut satellite.orbit_source else {
                return;
            };
            *propagator = Propagator::Hpop;
            *hpop = Some(options);
        }
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        for key in ["dragCd", "srpCr", "areaM2", "massKg"] {
            assert!(text.contains(&format!("\"{key}\":")));
        }
        let back = Scenario::from_json_bytes(&bytes).unwrap();
        assert_eq!(back.satellite(&name).unwrap().orbit_source.tle_model().unwrap().1, Some(options));

        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if let Some(hpop) = value["objects"]
            .as_array_mut()
            .and_then(|objects| objects.iter_mut().find(|object| object["name"] == name))
            .and_then(|object| object["orbitSource"]["hpop"].as_object_mut())
        {
            for key in ["dragCd", "srpCr", "areaM2", "massKg", "integrator", "relTol"] {
                hpop.remove(key);
            }
        }
        let old_v4 = serde_json::to_vec(&value).unwrap();
        let migrated = Scenario::from_json_bytes(&old_v4).unwrap();
        let loaded = migrated.satellite(&name).unwrap().orbit_source.tle_model().unwrap().1.expect("hpop");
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
    fn v3_file_is_rejected() {
        let mut scenario = Scenario::sample();
        let name = satellite(&mut scenario);
        if let Some(satellite) = scenario.satellites.iter_mut().find(|satellite| satellite.name == name) {
            if let OrbitSource::Tle { propagator, .. } = &mut satellite.orbit_source {
                *propagator = Propagator::J4;
            }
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
        assert!(matches!(Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()), Err(ScenarioError::UnsupportedSchema(3))));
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
        assert!(text.contains("\"schemaVersion\":13"));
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
    fn v4_file_is_rejected() {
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
        assert!(matches!(Scenario::from_json_bytes(&v4), Err(ScenarioError::UnsupportedSchema(4))));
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
    fn access_settings_round_trip_and_v5_rejected() {
        let mut scenario = Scenario::sample();
        scenario.access = AccessSettings { step_seconds: 10.0, tolerance_seconds: 0.5 };
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":13"));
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
        assert!(matches!(Scenario::from_json_bytes(&v5), Err(ScenarioError::UnsupportedSchema(5))));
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
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
            frame: ElementFrame::Icrf,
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

        assert!(scenario.object_state("MARS-ORBITER", Frame::Icrf, 0.0).unwrap_err().to_string().contains("verified host GM is unavailable"));
        let facility_state = scenario.object_state("MARS-BASE", Frame::Icrf, 0.0).unwrap();
        assert!(facility_state.position.norm() > 1_000.0);
        assert!(scenario.object_state("MARS-BASE", Frame::Ecef, 0.0).is_err());

        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":13"));
        assert!(text.contains("\"body\":\"mars\""));
        assert!(text.contains("\"orbitSource\""));
        let loaded = Scenario::from_json_bytes(&bytes).unwrap();
        let satellite = loaded.satellite("MARS-ORBITER").unwrap();
        assert_eq!(satellite.body, BodyId::Mars);
        assert!(satellite.orbit_source.elements().is_some());
        assert_eq!(loaded.facilities[0].body, BodyId::Mars);
    }

    #[test]
    fn v6_file_is_rejected() {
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
        assert!(matches!(Scenario::from_json_bytes(&serde_json::to_vec(&value).unwrap()), Err(ScenarioError::UnsupportedSchema(6))));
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
        let time = scenario.epoch;
        let geo = scenario.object_state_in_origin(&name, Frame::Icrf, 0.0, Origin::Geocentric).unwrap();
        let eop = scenario.eop.clone().unwrap_or_default();
        let expected = stkcraft_frames::transform(Frame::Icrf, Frame::Itrf, geo.position, time, &eop).unwrap();
        let fixed = scenario.object_state_body_fixed(&name, 0.0).unwrap();
        assert_eq!(fixed.frame, Frame::Fixed);
        assert_eq!(fixed.parent_body, BodyId::Earth);
        assert!((fixed.position - expected).norm() < 1e-9);

        let elements = OrbitElements {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
            frame: ElementFrame::Icrf,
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
        assert!(mars.object_state_body_fixed("MARS-ORBITER", 0.0).unwrap_err().to_string().contains("verified host GM is unavailable"));
        let base = mars.object_state_body_fixed("MARS-BASE", 0.0).unwrap();
        let expected_base = Scenario::surface_offset(BodyId::Mars, 10.0, 20.0, 0.5);
        assert!((base.position - expected_base).norm() < 1e-6);
    }
}

#[cfg(test)]
mod trace_tests {
    use super::*;
    use std::sync::Mutex;
    use stkcraft_trace::{Sink, Value};

    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);

    impl Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    fn time_at_traces(run: impl FnOnce(&Scenario)) -> Vec<Value> {
        let scenario = Scenario::sample();
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        run(&scenario);
        drop(guard);
        let records = sink.0.lock().unwrap();
        records.iter().filter(|record| record["function"] == "Scenario::time_at").cloned().collect()
    }

    #[test]
    fn time_at_traces_exact_input_and_output_epochs() {
        let traces = time_at_traces(|scenario| {
            let name = scenario.satellites[0].name.clone();
            scenario.object_state(&name, Frame::Icrf, 1.5).unwrap();
        });
        let expected = Scenario::sample().epoch.checked_add(TimeSpan::from_nanoseconds(90_000_000_000)).unwrap().parts().unwrap();
        let trace = traces.iter().find(|trace| trace["input"]["minutes_after_scenario_epoch"] == 1.5).unwrap();
        assert_eq!(trace["input"]["time_scale"], "TAI");
        assert_eq!(trace["output"]["epoch_tai"]["seconds"], expected.seconds);
        assert_eq!(trace["output"]["epoch_tai"]["nanoseconds"], expected.nanoseconds);
        assert!(trace["error_class"].is_null());
    }

    #[test]
    fn time_at_traces_failures_without_inventing_output() {
        let traces = time_at_traces(|scenario| {
            let name = scenario.satellites[0].name.clone();
            assert!(scenario.object_state(&name, Frame::Icrf, f64::NAN).is_err());
            assert!(scenario.object_state(&name, Frame::Icrf, 1e300).is_err());
        });
        let classes: Vec<_> = traces.iter().map(|trace| trace["error_class"].clone()).collect();
        assert_eq!(classes, [Value::from("non_finite"), Value::from("out_of_range")]);
        assert!(traces.iter().all(|trace| trace["output"]["epoch_tai"].is_null()));
        assert!(traces[0]["input"]["minutes_after_scenario_epoch"].is_null(), "NaN has no JSON number form");
    }
}

#[cfg(test)]
mod eop_source_rule_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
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
    fn eop_source_names_the_zero_default_and_traces_only_the_class() {
        let mut scenario = Scenario::sample();
        scenario.eop = None;
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert_eq!(scenario.eop_source(), "zero_default");
        scenario.eop = Some(Eop { ut1_minus_utc_s: -0.4123, ..Default::default() });
        assert_eq!(scenario.eop_source(), "provided");
        drop(guard);
        let records: Vec<_> = sink.0.lock().unwrap().iter().filter(|record| record["function"] == "scenario::eop_source").cloned().collect();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["input"]["has_eop"], false);
        assert_eq!(records[0]["output"]["source"], "zero_default");
        assert_eq!(records[1]["input"]["has_eop"], true);
        assert_eq!(records[1]["output"]["source"], "provided");
        assert!(records.iter().all(|record| !record.to_string().contains("0.4123")), "EOP values are not traced");
    }
}

#[cfg(test)]
mod schema_12_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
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

    fn document(schema: u32, central_body: &str) -> Vec<u8> {
        let mut value: serde_json::Value = serde_json::from_slice(&Scenario::sample().to_json_bytes().unwrap()).unwrap();
        value["schemaVersion"] = serde_json::json!(schema);
        value["centralBody"] = serde_json::json!(central_body);
        serde_json::to_vec(&value).unwrap()
    }

    #[test]
    fn every_typed_body_round_trips_as_a_schema_13_central_body() {
        for body in CentralBody::ALL {
            let mut scenario = Scenario::sample();
            scenario.central_body = body;
            let bytes = scenario.to_json_bytes().unwrap();
            let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(saved["schemaVersion"], 13);
            assert_eq!(saved["centralBody"], body.as_str());
            assert_eq!(Scenario::from_json_bytes(&bytes).unwrap().central_body, body);
        }
    }

    #[test]
    fn schema_11_and_12_files_migrate_and_save_as_schema_13() {
        // Fixtures first: building them saves (and so loads) a scenario, which is traced too.
        let old = document(11, "moon");
        let before = old.clone();
        let fixtures =
            [document(11, "mars"), document(12, "mars"), document(12, "phoebe"), document(10, "earth"), document(14, "earth"), document(13, "mars")];
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let migrated = Scenario::from_json_bytes(&old);
        let [legacy_mars, previous_mars, unknown, older, newer, current_mars] = fixtures.map(|bytes| Scenario::from_json_bytes(&bytes));
        drop(guard);
        let migrated = migrated.unwrap();
        assert_eq!(old, before, "the input bytes are never modified");
        assert_eq!(migrated.central_body, CentralBody::Moon);
        let resaved: serde_json::Value = serde_json::from_slice(&migrated.to_json_bytes().unwrap()).unwrap();
        assert_eq!(resaved["schemaVersion"], 13, "a migrated file is saved as schema 13");
        assert!(matches!(legacy_mars, Err(ScenarioError::Corrupt(ref text)) if text.contains("schema 11")), "{legacy_mars:?}");
        let previous_mars = previous_mars.unwrap();
        assert_eq!(previous_mars.central_body, CentralBody::Mars);
        let resaved: serde_json::Value = serde_json::from_slice(&previous_mars.to_json_bytes().unwrap()).unwrap();
        assert_eq!(resaved["schemaVersion"], 13, "a schema 12 file is saved as schema 13");
        assert_eq!(current_mars.unwrap().central_body, CentralBody::Mars);
        assert!(matches!(unknown, Err(ScenarioError::Corrupt(_))), "{unknown:?}");
        assert!(matches!(older, Err(ScenarioError::UnsupportedSchema(10))));
        assert!(matches!(newer, Err(ScenarioError::UnsupportedSchema(14))));
        let records: Vec<_> = sink.0.lock().unwrap().iter().filter(|record| record["function"] == "scenario::load_schema").cloned().collect();
        let classes: Vec<&str> = records.iter().map(|record| record["output"]["class"].as_str().unwrap()).collect();
        assert_eq!(classes, ["migrated_from_11", "corrupt", "migrated_from_12", "corrupt", "unsupported", "unsupported", "current"]);
        let versions: Vec<u64> = records.iter().map(|record| record["input"]["schema_version"].as_u64().unwrap()).collect();
        assert_eq!(versions, [11, 11, 12, 12, 10, 14, 13]);
        assert_eq!(records[0]["output"]["central_body_naif_id"], 301);
        assert_eq!(records[2]["output"]["central_body_naif_id"], 499);
        assert_eq!(records[6]["output"]["central_body_naif_id"], 499);
        assert!(records[1]["output"]["central_body_naif_id"].is_null());
        for record in &records {
            let text = record.to_string();
            assert!(!text.contains("phoebe") && !text.contains("ISS") && !text.contains("allows only"), "text in trace: {text}");
        }
    }
}

#[cfg(test)]
mod oem_source_tests {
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

    fn source(path: &str) -> OemSource {
        OemSource {
            path: path.to_string(),
            sha256: "ab".repeat(32),
            source_kind: OemSource::SOURCE_KIND.to_string(),
            coverage_start_tai: EpochParts { seconds: 820_540_837, nanoseconds: 0 },
            coverage_stop_tai: EpochParts { seconds: 820_627_237, nanoseconds: 500 },
            segments: 2,
        }
    }

    #[test]
    fn oem_satellites_round_trip_in_schema_13_and_are_never_evaluated_here() {
        let mut scenario = Scenario::sample();
        scenario.add_satellite_oem("OEM-1", BodyId::Earth, source("C:/data/sat.oem"), None).unwrap();
        let bytes = scenario.to_json_bytes().unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved["schemaVersion"], 13);
        let object = saved["objects"].as_array().unwrap().iter().find(|object| object["name"] == "OEM-1").unwrap();
        assert_eq!(object["orbitSource"]["type"], "oem");
        assert_eq!(object["orbitSource"]["oem"]["sha256"], "ab".repeat(32));
        assert_eq!(object["orbitSource"]["oem"]["segments"], 2);
        let loaded = Scenario::from_json_bytes(&bytes).unwrap();
        let satellite = loaded.satellites.iter().find(|satellite| satellite.name == "OEM-1").unwrap();
        assert_eq!(satellite.orbit_source.oem(), Some(&source("C:/data/sat.oem")));
        assert!(satellite.orbit_source.spk_target().is_none() && satellite.orbit_source.elements().is_none());
        let error = loaded.object_state("OEM-1", Frame::Icrf, 0.0).unwrap_err();
        assert!(error.to_string().contains("verified OEM service"), "{error}");

        for schema in [11, 12] {
            let mut old: serde_json::Value = saved.clone();
            old["schemaVersion"] = serde_json::json!(schema);
            let error = Scenario::from_json_bytes(&serde_json::to_vec(&old).unwrap()).unwrap_err();
            assert!(matches!(error, ScenarioError::Corrupt(ref text) if text.contains("no OEM orbit source")), "schema {schema}: {error:?}");
        }
    }

    #[test]
    fn invalid_oem_identities_are_refused_without_changing_the_scenario() {
        let mut bad = Vec::new();
        let mut upper = source("C:/data/sat.oem");
        upper.sha256 = "AB".repeat(32);
        bad.push(upper);
        let mut short = source("C:/data/sat.oem");
        short.sha256.pop();
        bad.push(short);
        let mut kind = source("C:/data/sat.oem");
        kind.source_kind = "bundled".to_string();
        bad.push(kind);
        for segments in [0, OemSource::MAX_SEGMENTS + 1] {
            let mut wrong = source("C:/data/sat.oem");
            wrong.segments = segments;
            bad.push(wrong);
        }
        let mut reversed = source("C:/data/sat.oem");
        reversed.coverage_stop_tai = reversed.coverage_start_tai;
        bad.push(reversed);
        bad.push(source("C:/data/../escape.oem"));
        bad.push(source(""));
        let mut scenario = Scenario::sample();
        let before = scenario.satellites.len();
        for (index, oem) in bad.into_iter().enumerate() {
            assert!(oem.validate().is_err(), "case {index} must be invalid");
            assert!(scenario.add_satellite_oem(&format!("BAD-{index}"), BodyId::Earth, oem, None).is_err(), "case {index}");
            assert_eq!(scenario.satellites.len(), before);
        }

        for index in 0..MAX_OEM_SOURCES {
            scenario.add_satellite_oem(&format!("OEM-{index}"), BodyId::Earth, source(&format!("C:/data/sat-{index}.oem")), None).unwrap();
        }
        scenario.add_satellite_oem("OEM-shared", BodyId::Earth, source("C:/data/sat-0.oem"), None).unwrap();
        let error = scenario.add_satellite_oem("OEM-extra", BodyId::Earth, source("C:/data/sat-extra.oem"), None).unwrap_err();
        assert!(error.to_string().contains("at most 16 OEM files"), "{error}");
        assert!(scenario.to_json_bytes().is_ok(), "sixteen distinct files are allowed");
    }

    #[test]
    fn oem_identity_traces_never_record_the_path() {
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let mut scenario = Scenario::sample();
        scenario.add_satellite_oem("SECRET-SAT", BodyId::Earth, source("C:/secret-folder/sat.oem"), None).unwrap();
        let mut bad = source("C:/secret-folder/sat.oem");
        bad.segments = 0;
        assert!(bad.validate().is_err());
        drop(guard);
        let records = sink.0.lock().unwrap().clone();
        let validations: Vec<_> = records.iter().filter(|record| record["function"] == "scenario::OemSource::validate").collect();
        assert_eq!(validations.len(), 2);
        assert_eq!(validations[0]["input"]["segments"], 2);
        assert_eq!(validations[0]["input"]["sha256_prefix"], "abababababab");
        assert!((validations[0]["output"]["coverage_seconds"].as_f64().unwrap() - 86_400.0000005).abs() < 1e-6);
        assert!(validations[0]["error_field"].is_null());
        assert_eq!(validations[1]["error_field"], "segments");
        let added: Vec<_> = records.iter().filter(|record| record["function"] == "scenario::Scenario::add_satellite_oem").collect();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0]["input"]["body_naif_id"], 399);
        assert_eq!(added[0]["output"]["added"], true);
        for record in records {
            let text = record.to_string();
            assert!(!text.contains("secret-folder") && !text.contains("SECRET-SAT"), "text in trace: {text}");
        }
    }
}
