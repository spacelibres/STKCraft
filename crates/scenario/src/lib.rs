//! Scenario, object tree and the versioned .stkcraft JSON file.
//!
//! Only the current schema is accepted; older files are rejected without modification.
//! Hostile input remains bounded and validated before any file is touched.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use stkcraft_astro::{AstroError, Tle, propagate as astro_propagate};
pub use stkcraft_frames::{CIO_MODEL, EQUINOX_MODEL, EarthRotation, Eop, Frame};
use stkcraft_math::Vec3;
use stkcraft_time::{Epoch, EpochParts, TimeSpan, utc_date};
use thiserror::Error;

pub mod chain;
pub use chain::Chain;
pub mod constellation;
pub use constellation::Constellation;
mod earth_orientation;
pub use earth_orientation::{DailyEop, DailyQuality, OrientationAt};
mod state_identity;
pub mod timeline;
pub use state_identity::{StateIdentity, StateInputs, StateOrigin};

/// Schema 14 binds sensor edges to scenario-local IDs. Older files have no identities.
pub const SCENARIO_SCHEMA_VERSION: u32 = 14;
/// Cap distinct file + policy identities to bound reads and in-memory ephemerides.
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
    Constellation,
    Chain,
}

impl ObjectKind {
    /// The runtime trace boundary is `ObjectRef::kind`. This constant lookup performs no I/O.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Satellite => "satellite",
            Self::Facility => "facility",
            Self::Target => "target",
            Self::Sensor => "sensor",
            Self::Constellation => "constellation",
            Self::Chain => "chain",
        }
    }
}

use stkcraft_astro::HpopConfig;
pub use stkcraft_astro::{Integrator as HpopIntegrator, PropagatorKind as Propagator};

/// Source-compatible project view of the shared HPOP configuration.
/// Only the Rust step field differs. The wire schema is owned by HpopConfig.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "HpopConfig", into = "HpopConfig")]
pub struct HpopOptions {
    pub gravity_degree: u8,
    pub drag: bool,
    pub srp: bool,
    pub third_body: bool,
    pub step_seconds: f64,
    pub drag_cd: f64,
    pub srp_cr: f64,
    pub area_m2: f64,
    pub mass_kg: f64,
    pub integrator: HpopIntegrator,
    pub rel_tol: f64,
}

impl From<HpopConfig> for HpopOptions {
    fn from(config: HpopConfig) -> Self {
        let HpopConfig { gravity_degree, drag, srp, third_body, step_s, drag_cd, srp_cr, area_m2, mass_kg, integrator, rel_tol } = config;
        let options = Self { gravity_degree, drag, srp, third_body, step_seconds: step_s, drag_cd, srp_cr, area_m2, mass_kg, integrator, rel_tol };
        // Never serialize HpopOptions in a conversion trace. Its serializer calls into_astro.
        stkcraft_trace::function_result(
            "scenario::HpopOptions::from",
            || stkcraft_trace::json!({"input":config,"output":{"step_seconds":options.step_seconds},"error":false}),
        );
        options
    }
}

impl From<HpopOptions> for HpopConfig {
    fn from(options: HpopOptions) -> Self {
        let config = options.into_astro();
        stkcraft_trace::function_result(
            "scenario::HpopConfig::from",
            || stkcraft_trace::json!({"input":{"step_seconds":options.step_seconds},"output":config,"error":false}),
        );
        config
    }
}

impl Default for HpopOptions {
    fn default() -> Self {
        let config = HpopConfig::default();
        let options = Self::from(config);
        stkcraft_trace::function_result("scenario::HpopOptions::default", || stkcraft_trace::json!({"input":{},"output":config,"error":false}));
        options
    }
}

impl HpopOptions {
    pub const MAX_GRAVITY_DEGREE: u8 = HpopConfig::MAX_GRAVITY_DEGREE;
    pub const MIN_STEP_SECONDS: f64 = HpopConfig::MIN_PROJECT_STEP_S;
    pub const MAX_STEP_SECONDS: f64 = HpopConfig::MAX_PROJECT_STEP_S;

    pub fn validate(&self) -> Result<(), ScenarioError> {
        let config = self.into_astro();
        let result = config.validate_project();
        stkcraft_trace::function_result(
            "scenario::HpopOptions::validate",
            || stkcraft_trace::json!({"input":config,"output":{"valid":result.is_ok()},"error":result.err()}),
        );
        result.map_err(|reason| ScenarioError::InvalidValue(reason.to_string()))
    }

    pub fn into_astro(self) -> HpopConfig {
        let Self { gravity_degree, drag, srp, third_body, step_seconds, drag_cd, srp_cr, area_m2, mass_kg, integrator, rel_tol } = self;
        let config =
            HpopConfig { gravity_degree, drag, srp, third_body, step_s: step_seconds, drag_cd, srp_cr, area_m2, mass_kg, integrator, rel_tol };
        stkcraft_trace::function_result(
            "scenario::HpopOptions::into_astro",
            || stkcraft_trace::json!({"input":{"step_seconds":step_seconds},"output":config,"error":false}),
        );
        config
    }
}

stkcraft_ephem::declare_central_body! {
    /// Display central body saved in the project.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
}

impl CentralBody {
    pub const fn as_str(self) -> &'static str {
        self.typed_body().catalog_id()
    }

    pub const fn body_id(self) -> BodyId {
        self.typed_body()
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

/// Position (km) and velocity (km per TAI second) of one identified sample.
/// Display central body and display units do not change the state.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectState {
    pub identity: StateIdentity,
    pub position: Vec3,
    pub velocity: Vec3,
    pub frame: Frame,
    /// Dynamical owner (parent body) of the object.
    pub parent_body: BodyId,
}

/// Epoch-specific state lookup supplied by the caller's selected data sources.
pub type StateResolver<'a> = dyn Fn(&str, Frame, f64) -> Result<ObjectState, ScenarioError> + 'a;

/// Check the frame and numerical fields independently of sample identity.
fn resolve_checked(resolver: &StateResolver<'_>, name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
    let result = resolver(name, frame, minutes).and_then(|state| {
        if state.frame != frame {
            return Err(ScenarioError::InvalidValue(format!("state resolver returned the wrong frame for {name}")));
        }
        if [state.position, state.velocity].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
            return Err(ScenarioError::InvalidValue(format!("state resolver returned non-finite values for {name}")));
        }
        Ok(state)
    });
    stkcraft_trace::function_result("scenario::resolve_checked", || {
        stkcraft_trace::json!({
            "input":{"frame":frame.as_str(),"minutes":minutes,"time_scale":"TAI","units":["km","km/s"]},
            "output":{"object_id":result.as_ref().ok().map(|s|s.identity.object_id)},"error":result.is_err()
        })
    });
    result
}

/// A frame describes the axes. The resolved object's dynamical owner must
/// independently agree with its definition, regardless of the display centre.
pub fn resolve_for_body(
    scenario: &Scenario,
    resolver: &StateResolver<'_>,
    name: &str,
    frame: Frame,
    minutes: f64,
    expected: BodyId,
) -> Result<ObjectState, ScenarioError> {
    let resolved = resolve_checked(resolver, name, frame, minutes);
    let actual = resolved.as_ref().ok().map(|s| s.parent_body.naif_id());
    let result = resolved.and_then(|state| {
        if state.parent_body != expected || state.identity.parent_body != expected {
            return Err(ScenarioError::InvalidValue("state resolver returned the wrong host".into()));
        }
        state.identity.check(&scenario.state_identity(name, minutes)?)?;
        Ok(state)
    });
    stkcraft_trace::function_result("scenario::resolve_for_body", || {
        stkcraft_trace::json!({
            "input":{"expected_host_naif_id":expected.naif_id(),"frame":frame.as_str(),"minutes":minutes,
                     "time_scale":"TAI","position_unit":"km","velocity_unit":"km/s"},
            "output":{"resolved_host_naif_id":actual},
            "error":result.as_ref().err().map(|_|match actual {
                None => "state_unavailable",
                Some(id) if id != expected.naif_id() => "host_mismatch",
                Some(_) => "identity_mismatch"
            })
        })
    });
    result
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
    let code = body.catalog_id();
    stkcraft_trace::function_result(
        "scenario::body_slug",
        || stkcraft_trace::json!({"input":{"naif_id":body.naif_id()},"output":{"catalog_id":code}}),
    );
    code.to_owned()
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

#[derive(Clone, Debug, PartialEq)]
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

/// Zero-based OEM segment and sample indices used to evaluate a single epoch.
/// One sample identifies an exact point, even if the segment has a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OemSample {
    pub segment_index: usize,
    pub window_start: usize,
    pub window_size: usize,
    pub model: Option<OemPolicy>,
    pub user_selected: bool,
}

/// Explicit fallback for segments that declare neither method nor degree.
/// This is user configuration, never a claim about the source product.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OemPolicy {
    pub method: OemMethod,
    pub degree: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum OemMethod {
    Linear,
    Lagrange,
    Hermite,
}

/// Identity of an external CCSDS OEM file used as an orbit source: the canonical path, the pinned
/// SHA-256 of its bytes, its useable coverage (TAI) and segment count. The file is referenced, never
/// embedded, and is never read or written by this crate.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OemSource {
    pub path: String,
    pub sha256: String,
    pub source_kind: String,
    pub coverage_start_tai: EpochParts,
    pub coverage_stop_tai: EpochParts,
    pub segments: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_interpolation: Option<OemPolicy>,
}

/// Canonical spelling shared by portable OEM identities, daily EOP selections
/// and host-side indexes. An identifier alone never verifies a file's bytes.
pub fn is_canonical_source_digest(value: &str) -> bool {
    let valid = value.len() == 64 && value.bytes().all(|byte| matches!(byte,b'0'..=b'9' | b'a'..=b'f'));
    stkcraft_trace::function_result("scenario::is_canonical_source_digest", || {
        stkcraft_trace::json!({
            "input":{"bytes":value.len(),"algorithm":"SHA-256"},"output":{"canonical":valid},"error":!valid
        })
    });
    valid
}

impl OemSource {
    /// A portable reference names content only. It must never be opened as a relative path.
    pub const DETACHED_PREFIX: &'static str = "unbound-oem-";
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
        let result: Result<_, (&'static str, ScenarioError)> = (|| {
            validate_scenario_path(Path::new(&self.path)).map_err(|error| ("path", error))?;
            if !is_canonical_source_digest(&self.sha256) {
                return Err(("sha256", ScenarioError::Corrupt("OEM SHA-256 must be 64 lowercase hexadecimal digits".into())));
            }
            if self.source_kind != Self::SOURCE_KIND {
                return Err(("source_kind", ScenarioError::Corrupt("OEM source kind must be user-supplied".into())));
            }
            if self.segments == 0 || self.segments > Self::MAX_SEGMENTS {
                return Err(("segments", ScenarioError::Corrupt("OEM segment count is out of range".into())));
            }
            let (start, stop) = self.coverage().map_err(|error| ("coverage", error))?;
            // Only a single exact sample may have zero duration.
            if start > stop || (start == stop && (self.segments != 1 || self.missing_interpolation.is_some())) {
                return Err(("coverage", ScenarioError::Corrupt("invalid OEM coverage".into())));
            }
            if let Some(OemPolicy { method, degree }) = self.missing_interpolation {
                // Match the bounded numerical kernel before reading a referenced file.
                let valid = match method {
                    OemMethod::Linear => degree == 1,
                    OemMethod::Lagrange => (1..=63).contains(&degree),
                    OemMethod::Hermite => (3..=63).contains(&degree) && degree % 2 == 1,
                };
                if !valid {
                    return Err(("missingInterpolation", ScenarioError::Corrupt("invalid OEM interpolation degree".into())));
                }
            }
            Ok(())
        })();
        stkcraft_trace::function_result("scenario::OemSource::validate", || {
            stkcraft_trace::json!({
                "input": {"segments": self.segments, "path_bytes": self.path.len(), "missing_interpolation":self.missing_interpolation,
                    "sha256_prefix": self.sha256.get(..12).filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))},
                "output": {"coverage_seconds": self.coverage().ok().and_then(|(start, stop)| stop.duration_since(start).ok()).map(TimeSpan::seconds_f64)},
                "error_field": result.as_ref().err().map(|(field, _)| *field),
            })
        });
        result.map_err(|(_, error)| error)
    }
}

impl OrbitSource {
    pub fn oem(&self) -> Option<&OemSource> {
        if let Self::Oem(source) = self { Some(source) } else { None }
    }
    pub fn tle(&self) -> Option<&Tle> {
        if let Self::Tle { tle, .. } = self { Some(tle) } else { None }
    }
    /// Return the configuration used for computation, including defaults
    /// when a stored HPOP source omits its options. Never edit the source.
    pub fn resolved_tle_model(&self) -> Option<(Propagator, Option<HpopOptions>)> {
        let stored = self.tle_model();
        let result = stored.map(|(kind, options)| (kind, (kind == Propagator::Hpop).then(|| options.unwrap_or_default())));
        stkcraft_trace::function_result("scenario::OrbitSource::resolved_tle_model", || {
            stkcraft_trace::json!({"input":{"model":stored.map(|(p,_)|p),"explicit":stored.is_some_and(|(_,o)|o.is_some())},
                "output":{"tle":result.is_some(),"hpop":result.and_then(|(_,o)|o).map(HpopOptions::into_astro)},"error":false})
        });
        result
    }

    /// Stored options, preserving omission for editing and saving.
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

#[derive(Clone, Debug, PartialEq)]
pub struct Satellite {
    object_id: u32,
    pub name: String,
    pub body: BodyId,
    pub orbit_source: OrbitSource,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facility {
    object_id: u32,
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
    object_id: u32,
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

/// Sensor pointing law. Nadir profiles use the geocentric vertical.
#[derive(Clone, Debug, PartialEq)]
pub enum Boresight {
    Fixed {
        az_deg: f64,
        el_deg: f64,
    },
    Tracking {
        target: String,
    },
    /// Height follows transverse inertial velocity.
    NadirEci,
    /// Height follows transverse Earth-fixed coordinate velocity.
    NadirEcf,
}

impl Boresight {
    pub fn mode(&self) -> &'static str {
        let mode = match self {
            Self::Fixed { .. } => "fixed",
            Self::Tracking { .. } => "tracking",
            Self::NadirEci => "nadirEci",
            Self::NadirEcf => "nadirEcf",
        };
        stkcraft_trace::function_result("scenario::Boresight::mode", || stkcraft_trace::json!({"input":{"law":mode},"output":{"mode":mode}}));
        mode
    }

    pub fn target(&self) -> Option<&str> {
        let result = match self {
            Self::Tracking { target } => Some(target.as_str()),
            _ => None,
        };
        stkcraft_trace::function_result(
            "scenario::Boresight::target",
            || stkcraft_trace::json!({"input":{"mode":self.mode()},"output":{"has_target":result.is_some()}}),
        );
        result
    }

    /// Stable model identity shared by the solver, reports and diagnostics.
    pub fn axes_model(&self) -> &'static str {
        let model = if self.velocity_frame().is_some() { stkcraft_frames::NADIR_AXES_MODEL } else { stkcraft_frames::SENSOR_AXES_MODEL };
        stkcraft_trace::function_result(
            "scenario::Boresight::axes_model",
            || stkcraft_trace::json!({"input":{"mode":self.mode()},"output":{"model":model}}),
        );
        model
    }

    /// Coordinate frame in which to differentiate position for a nadir law.
    pub fn velocity_frame(&self) -> Option<Frame> {
        let frame = match self {
            Self::NadirEci => Some(Frame::Icrf),
            Self::NadirEcf => Some(Frame::Ecef),
            _ => None,
        };
        stkcraft_trace::function_result(
            "scenario::Boresight::velocity_frame",
            || stkcraft_trace::json!({"input":{"mode":self.mode()},"output":{"frame":frame.map(Frame::as_str)}}),
        );
        frame
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sensor {
    object_id: u32,
    pub name: String,
    parent_id: u32,
    target_id: Option<u32>,
    /// Display mirror of the parent. Native projects store only its ID.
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
    fn new(object_id: u32, name: String, parent: String, ids: (u32, Option<u32>), fov: SensorFov, boresight: Boresight, color: [u8; 3]) -> Self {
        let (parent_id, target_id) = ids;
        let mut sensor = Self { object_id, name, parent_id, target_id, parent, fov, boresight, color, half_angle_deg: 0.0, az_deg: 0.0, el_deg: 0.0 };
        sensor.sync_legacy();
        stkcraft_trace::function_result("scenario::Sensor::new", || {
            stkcraft_trace::json!({
                "input":{"object_id":object_id,"parent_id":parent_id,"target_id":target_id},
                "output":{"half_angle_deg":sensor.half_angle_deg,"mode":sensor.boresight.mode()}
            })
        });
        sensor
    }

    pub fn parent_id(&self) -> u32 {
        stkcraft_trace::function_result("scenario::Sensor::parent_id", || {
            stkcraft_trace::json!({
                "input":{"object_id":self.object_id},"output":{"parent_id":self.parent_id}
            })
        });
        self.parent_id
    }

    pub fn target_id(&self) -> Option<u32> {
        stkcraft_trace::function_result("scenario::Sensor::target_id", || {
            stkcraft_trace::json!({
                "input":{"object_id":self.object_id},"output":{"target_id":self.target_id}
            })
        });
        self.target_id
    }

    fn resolve_links<'a>(&self, by_id: impl Fn(u32) -> Option<ObjectRef<'a>>) -> Result<SensorLinks<'a>, ScenarioError> {
        let result = if self.target_id.is_some() != self.boresight.target().is_some() {
            Err(ScenarioError::InvalidValue("sensor tracking mode conflicts with targetId".into()))
        } else {
            checked_sensor_links(&self.parent, &self.boresight, |name| {
                let id = if name == self.parent { self.parent_id } else { self.target_id? };
                by_id(id).filter(|v| v.name() == name)
            })
        };
        stkcraft_trace::function_result("scenario::Sensor::resolve_links", || {
            stkcraft_trace::json!({
                "input":{"object_id":self.object_id,"parent_id":self.parent_id,"target_id":self.target_id},
                "output":{"resolved":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    fn sync_legacy(&mut self) {
        self.half_angle_deg = self.fov.half_angle_deg();
        let (az, el) = match &self.boresight {
            Boresight::Fixed { az_deg, el_deg } => (*az_deg, *el_deg),
            // Only fixed pointing has constant legacy angles.
            _ => (0.0, 0.0),
        };
        self.az_deg = az;
        self.el_deg = el;
        stkcraft_trace::function_result("scenario::Sensor::sync_legacy", || {
            stkcraft_trace::json!({
                "input":{"object_id":self.object_id,"mode":self.boresight.mode()},
                "output":{"legacy_az_deg":az,"legacy_el_deg":el,"legacy_half_angle_deg":self.half_angle_deg}
            })
        });
    }
}

/// Links are borrowed from one immutable view. Both leaves are non-sensors,
/// so following either edge is bounded even for a manually altered scenario.
#[derive(Clone, Copy, Debug)]
pub struct SensorLinks<'a> {
    pub parent: ObjectRef<'a>,
    pub tracking: Option<ObjectRef<'a>>,
}

fn checked_sensor_links<'a>(
    parent: &str,
    boresight: &Boresight,
    lookup: impl Fn(&str) -> Option<ObjectRef<'a>>,
) -> Result<SensorLinks<'a>, ScenarioError> {
    let result = (|| {
        validate_object_name(parent)?;
        let host = match lookup(parent) {
            Some(object @ (ObjectRef::Satellite(_) | ObjectRef::Facility(_))) => object,
            _ => return Err(ScenarioError::InvalidParent(parent.to_owned())),
        };
        if boresight.velocity_frame().is_some() && !matches!(host,ObjectRef::Satellite(s) if s.body==BodyId::Earth) {
            return Err(ScenarioError::InvalidValue("geocentric nadir requires an Earth satellite".into()));
        }
        let tracking = if let Some(name) = boresight.target() {
            validate_object_name(name)?;
            // This vector is identically zero at every epoch, independent of propagation.
            if name == parent {
                return Err(ScenarioError::InvalidValue("sensor cannot track its own parent".into()));
            }
            match lookup(name) {
                Some(ObjectRef::Sensor(_) | ObjectRef::Constellation(_) | ObjectRef::Chain(_)) => {
                    return Err(ScenarioError::InvalidParent(name.to_owned()));
                }
                None => return Err(ScenarioError::UnknownObject(name.to_owned())),
                Some(target) => Some(target),
            }
        } else {
            None
        };
        Ok(SensorLinks { parent: host, tracking })
    })();
    stkcraft_trace::function_result("scenario::checked_sensor_links", || {
        stkcraft_trace::json!({
            "input":{"mode":boresight.mode(),"tracking":boresight.target().is_some()},
            "output":result.as_ref().ok().map(|l|stkcraft_trace::json!({"parent":l.parent.kind(),"target":l.tracking.map(ObjectRef::kind)})),
            "error":result.as_ref().err().map(|e|match e {
                ScenarioError::UnknownObject(_) => "missing_target",
                ScenarioError::InvalidParent(_) => "invalid_link",
                ScenarioError::InvalidName(_) => "invalid_name",
                _ if boresight.velocity_frame().is_some() => "invalid_nadir_parent",
                _ => "tracking_parent",
            })
        })
    });
    result
}

/// Read-only view of one object in the tree.
#[derive(Clone, Copy, Debug)]
pub enum ObjectRef<'a> {
    Satellite(&'a Satellite),
    Facility(&'a Facility),
    Target(&'a Target),
    Sensor(&'a Sensor),
    Constellation(&'a Constellation),
    Chain(&'a Chain),
}

impl<'a> ObjectRef<'a> {
    /// Positive and unique within this project, independent of vector order and display name.
    pub fn id(self) -> u32 {
        let id = match self {
            Self::Satellite(v) => v.object_id,
            Self::Facility(v) => v.object_id,
            Self::Target(v) => v.object_id,
            Self::Sensor(v) => v.object_id,
            Self::Constellation(v) => v.object_id,
            Self::Chain(v) => v.object_id,
        };
        stkcraft_trace::function_result("scenario::ObjectRef::id", || {
            stkcraft_trace::json!({
                "input":{"kind":self.kind()},"output":{"object_id":id}
            })
        });
        id
    }

    pub fn name(self) -> &'a str {
        let name = match self {
            Self::Satellite(object) => &object.name,
            Self::Facility(object) => &object.name,
            Self::Target(object) => &object.name,
            Self::Sensor(object) => &object.name,
            Self::Constellation(object) => &object.name,
            Self::Chain(object) => &object.name,
        };
        // Display names can contain private mission identifiers. Trace only the UTF-8 length.
        stkcraft_trace::function_result(
            "scenario::ObjectRef::name",
            || stkcraft_trace::json!({"input":{"object_id":self.id()},"output":{"name_bytes":name.len()}}),
        );
        name
    }

    pub fn kind(self) -> ObjectKind {
        let (kind, id) = match self {
            Self::Satellite(o) => (ObjectKind::Satellite, o.object_id),
            Self::Facility(o) => (ObjectKind::Facility, o.object_id),
            Self::Target(o) => (ObjectKind::Target, o.object_id),
            Self::Sensor(o) => (ObjectKind::Sensor, o.object_id),
            Self::Constellation(o) => (ObjectKind::Constellation, o.object_id),
            Self::Chain(o) => (ObjectKind::Chain, o.object_id),
        };
        stkcraft_trace::function_result(
            "scenario::ObjectRef::kind",
            || stkcraft_trace::json!({"input":{"object_id":id},"output":{"kind":kind.as_str()}}),
        );
        kind
    }

    pub fn parent(self) -> Option<&'a str> {
        let parent = match self {
            Self::Satellite(_) | Self::Facility(_) | Self::Target(_) | Self::Constellation(_) | Self::Chain(_) => None,
            Self::Sensor(object) => Some(object.parent.as_str()),
        };
        stkcraft_trace::function_result(
            "scenario::ObjectRef::parent",
            || stkcraft_trace::json!({"input":{"object_id":self.id()},"output":{"has_parent":parent.is_some(),"parent_bytes":parent.map(str::len)}}),
        );
        parent
    }

    pub fn color(self) -> [u8; 3] {
        let color = match self {
            Self::Satellite(object) => object.color,
            Self::Facility(object) => object.color,
            Self::Target(object) => object.color,
            Self::Sensor(object) => object.color,
            Self::Constellation(object) => object.color,
            Self::Chain(object) => object.color,
        };
        stkcraft_trace::function_result(
            "scenario::ObjectRef::color",
            || stkcraft_trace::json!({"input":{"object_id":self.id()},"output":{"rgb":color}}),
        );
        color
    }

    pub fn info(self) -> ObjectInfo {
        let object_id = self.id();
        stkcraft_trace::function_result("scenario::ObjectRef::info", || {
            stkcraft_trace::json!({
                "input":{"object_id":object_id},"output":{"kind":self.kind(),"has_parent":self.parent().is_some()}
            })
        });
        ObjectInfo { object_id, name: self.name().to_string(), kind: self.kind(), parent: self.parent().map(str::to_string), color: self.color() }
    }
}

/// Stable description of an object, used by commands and by rename/remove results.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectInfo {
    pub object_id: u32,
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
        let source = self.orbit_source.tle();
        let summary = source.and_then(|tle| {
            let orbit = tle.mean_orbit().ok()?;
            Some(OrbitSummary {
                inclination_deg: tle.inclination_deg,
                raan_deg: tle.raan_deg,
                eccentricity: tle.eccentricity,
                arg_perigee_deg: tle.arg_perigee_deg,
                mean_anomaly_deg: tle.mean_anomaly_deg,
                mean_motion_rev_per_day: tle.mean_motion_rev_day,
                semi_major_axis_km: orbit.semi_major_axis_km,
                period_minutes: orbit.period_minutes,
            })
        });
        stkcraft_trace::function_result("scenario::Satellite::orbit_summary", || {
            stkcraft_trace::json!({
                "input":{"tle":source.is_some(),"rev_day":source.map(|t|t.mean_motion_rev_day)},
                "output":summary.as_ref().map(|v|stkcraft_trace::json!({"a_km":v.semi_major_axis_km,"period_minutes":v.period_minutes})),
                "error":source.is_some() && summary.is_none()
            })
        });
        summary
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

/// Namespace of persistent object IDs. History follows the document, but
/// a fresh open of even the same bytes creates an independent namespace.
/// Never use this as a state or cache revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectScope(ScenarioIdentity);

#[derive(Debug)]
pub struct Scenario {
    identity: ScenarioIdentity,
    object_scope: ObjectScope,
    // Separate from the scene instance so refreshing external data cannot
    // reset the UI or invalidate object references. Never serialized.
    state_sources: Option<ScenarioIdentity>,
    // Persists after deleting the newest object. Never derive this counter from live rows.
    last_object_id: u32,
    pub name: String,
    pub epoch: Epoch,
    pub start: Epoch,
    pub stop: Epoch,
    pub policy_id: String,
    pub policy_version: u32,
    pub central_body: CentralBody,
    pub display_frame: Frame,
    pub eop: Option<Eop>,
    daily: Option<DailyEop>,
    daily_table: Option<Arc<stkcraft_frames::Finals2000A>>,
    rotation: EarthRotation,
    pub display: DisplaySettings,
    pub access: AccessSettings,
    timeline_views: Vec<timeline::TimelineView>,
    constellations: Vec<Constellation>,
    chains: Vec<Chain>,
    pub gm_bindings: Vec<GmBinding>,
    pub satellites: Vec<Satellite>,
    pub facilities: Vec<Facility>,
    pub targets: Vec<Target>,
    pub sensors: Vec<Sensor>,
}

impl Clone for Scenario {
    fn clone(&self) -> Self {
        stkcraft_trace::function_result("scenario::Scenario::clone", || {
            stkcraft_trace::json!({
                "input":{"objects":self.total_objects()},"output":{"last_object_id":self.last_object_id,"views":self.timeline_views.len()}
            })
        });
        Self {
            identity: ScenarioIdentity(Arc::new(())),
            object_scope: self.object_scope.clone(),
            state_sources: None,
            last_object_id: self.last_object_id,
            name: self.name.clone(),
            epoch: self.epoch,
            start: self.start,
            stop: self.stop,
            policy_id: self.policy_id.clone(),
            policy_version: self.policy_version,
            central_body: self.central_body,
            display_frame: self.display_frame,
            eop: self.eop.clone(),
            daily: self.daily.clone(),
            daily_table: self.daily_table.clone(),
            rotation: self.rotation.clone(),
            display: self.display,
            access: self.access,
            timeline_views: self.timeline_views.clone(),
            constellations: self.constellations.clone(),
            chains: self.chains.clone(),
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
    /// Companion to OemSource::DETACHED_PREFIX for portable GM identities.
    pub const DETACHED_PREFIX: &'static str = "unbound-gm-";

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

/// Maximum number of body variables and distinct PCK inputs per project.
pub const MAX_GM_BINDINGS: usize = 32;
pub const MAX_GM_FILES: usize = 4;

/// Validate externally supplied GM binding identities and resource bounds.
pub fn validate_gm_bindings(bindings: &[GmBinding]) -> Result<(), ScenarioError> {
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

// Omission preserves old files. An explicit null or a misspelled model
// must not silently change the dynamics of a saved mission.
fn read_rotation<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    let result = String::deserialize(input)
        .and_then(|model| if model == CIO_MODEL { Ok(Some(model)) } else { Err(serde::de::Error::custom("unsupported Earth rotation")) });
    stkcraft_trace::function_result("scenario::read_rotation", || {
        stkcraft_trace::json!({
            "input":{"present":true},"output":{"model":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ScenarioFile {
    schema_version: u32,
    last_object_id: u32,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    finals2000a: Option<DailyEop>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "read_rotation")]
    earth_rotation: Option<String>,
    display: DisplaySettings,
    #[serde(default)]
    access: AccessSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "timeline::bounded::<_, _, {timeline::MAX_VIEWS}>")]
    timeline_views: Vec<timeline::TimelineView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "timeline::bounded::<_,_,{constellation::MAX_GROUPS}>")]
    constellations: Vec<Constellation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "timeline::bounded::<_,_,{chain::MAX_CHAINS}>")]
    chains: Vec<Chain>,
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
    target_id: Option<u32>,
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
    object_id: u32,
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
    parent_id: Option<u32>,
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
    /// EOP policy behind every Earth-rotation result of this scenario: `provided` for an explicit constant
    /// or a selected daily table, `zero_default` when UT1-UTC = 0 and no polar motion are used because none was set.
    /// Replies, views, exports, screenshots and report files all label results by this one rule.
    /// DEBUG contract `scenario::eop_source`: whether EOP is set in; the class out. EOP values are
    /// never recorded.
    pub fn eop_source(&self) -> &'static str {
        let has_eop = self.eop.is_some() || self.daily.is_some();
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

    /// A clone has fresh identity and cache handles. Compare only the inputs,
    /// including changes made in place by an embedding application.
    pub fn same_analysis_inputs(&self, other: &Self) -> bool {
        let equal = self.epoch == other.epoch
            && self.start == other.start
            && self.stop == other.stop
            && self.access == other.access
            && self.central_body == other.central_body
            && self.eop == other.eop
            && self.daily == other.daily
            && self.rotation.model() == other.rotation.model()
            && self.daily_table.is_some() == other.daily_table.is_some()
            && self.display == other.display
            && self.display_frame == other.display_frame
            && self.name == other.name
            && self.policy_id == other.policy_id
            && self.policy_version == other.policy_version
            && self.last_object_id == other.last_object_id
            && self.gm_bindings == other.gm_bindings
            && self.facilities == other.facilities
            && self.targets == other.targets
            && self.sensors == other.sensors
            && self.constellations == other.constellations
            && self.chains == other.chains
            && self.satellites == other.satellites;
        stkcraft_trace::function_result("scenario::Scenario::same_analysis_inputs", || {
            stkcraft_trace::json!({
                "input":{"snapshot_objects":self.total_objects(),"current_objects":other.total_objects(),"time_scale":"TAI"},
                "output":{"equal":equal}
            })
        });
        equal
    }

    /// Signed TAI offsets for consumers using minutes from the scenario epoch.
    /// Subtract before conversion so short intervals retain subsecond precision.
    pub fn analysis_minutes(&self) -> Result<(f64, f64), stkcraft_time::TimeError> {
        let result = self
            .start
            .duration_since(self.epoch)
            .and_then(|start| self.stop.duration_since(self.epoch).map(|stop| (start.seconds_f64() / 60.0, stop.seconds_f64() / 60.0)));
        stkcraft_trace::function_result("scenario::Scenario::analysis_minutes", || {
            stkcraft_trace::json!({
                "input":{"time_scale":"TAI","epoch":self.epoch.parts().ok(),"start":self.start.parts().ok(),"stop":self.stop.parts().ok()},
                "output":{"offsets_minutes":result.as_ref().ok()},"error":result.as_ref().err().map(|_| "out_of_range")
            })
        });
        result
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
        stkcraft_trace::function_result("scenario::Scenario::empty", || {
            stkcraft_trace::json!({
                "input":{"name_bytes":name.len()},"output":{"last_object_id":0,"objects":0}
            })
        });
        let epoch = utc_date(2026, 1, 1).and_then(Epoch::from_utc).unwrap_or_default();
        let (policy_id, policy_version) = default_policy();
        Self {
            identity: ScenarioIdentity(Arc::new(())),
            object_scope: ObjectScope(ScenarioIdentity(Arc::new(()))),
            state_sources: None,
            last_object_id: 0,
            name: name.to_string(),
            epoch,
            start: epoch,
            stop: epoch.checked_add(TimeSpan::from_nanoseconds(604_800_000_000_000)).unwrap_or(epoch),
            policy_id,
            policy_version,
            central_body: CentralBody::Earth,
            display_frame: Frame::Icrf,
            eop: None,
            daily: None,
            daily_table: None,
            rotation: EarthRotation::Equinox,
            display: DisplaySettings::default(),
            access: AccessSettings::default(),
            timeline_views: Vec::new(),
            constellations: Vec::new(),
            chains: Vec::new(),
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
                object_id: 1,
                name: tle.name.clone(),
                body: BodyId::Earth,
                orbit_source: OrbitSource::Tle { tle, propagator: Propagator::Sgp4, hpop: None },
                color: [80, 200, 255],
            });
        }
        if let Ok(tle) = gps {
            satellites.push(Satellite {
                object_id: 2,
                name: tle.name.clone(),
                body: BodyId::Earth,
                orbit_source: OrbitSource::Tle { tle, propagator: Propagator::Sgp4, hpop: None },
                color: [255, 190, 90],
            });
        }
        let (policy_id, policy_version) = default_policy();
        stkcraft_trace::function_result("scenario::Scenario::sample", || {
            stkcraft_trace::json!({
                "input":{"source":"historical_gp_2026_11_08"},"output":{"satellites":satellites.len(),"last_object_id":2},"error":satellites.len()!=2
            })
        });
        Self {
            identity: ScenarioIdentity(Arc::new(())),
            object_scope: ObjectScope(ScenarioIdentity(Arc::new(()))),
            state_sources: None,
            last_object_id: 2,
            name: "Sample Scenario (historical TLE: 2026-11-08)".to_string(),
            epoch,
            start: epoch,
            stop: epoch.checked_add(TimeSpan::from_nanoseconds(604_800_000_000_000)).unwrap_or(epoch),
            policy_id,
            policy_version,
            central_body: CentralBody::Earth,
            display_frame: Frame::Icrf,
            eop: None,
            daily: None,
            daily_table: None,
            rotation: EarthRotation::Equinox,
            display: DisplaySettings::default(),
            access: AccessSettings::default(),
            timeline_views: Vec::new(),
            constellations: Vec::new(),
            chains: Vec::new(),
            gm_bindings: Vec::new(),
            satellites,
            facilities: Vec::new(),
            targets: Vec::new(),
            sensors: Vec::new(),
        }
    }

    pub fn total_objects(&self) -> usize {
        let count =
            self.satellites.len() + self.facilities.len() + self.targets.len() + self.sensors.len() + self.constellations.len() + self.chains.len();
        stkcraft_trace::function_result("scenario::Scenario::total_objects", || {
            stkcraft_trace::json!({"input":{"satellites":self.satellites.len(),"facilities":self.facilities.len(),"targets":self.targets.len(),
            "sensors":self.sensors.len(),"constellations":self.constellations.len(),"chains":self.chains.len()},"output":{"count":count}})
        });
        count
    }

    pub fn has_name(&self, name: &str) -> bool {
        self.object(name).is_some()
    }

    pub fn object_names(&self) -> Vec<String> {
        self.objects().iter().map(|object| object.name().to_string()).collect()
    }

    /// Physical objects and sensors first, then structural groups in creation order.
    pub fn objects(&self) -> Vec<ObjectRef<'_>> {
        let mut objects = Vec::with_capacity(self.total_objects());
        objects.extend(self.satellites.iter().map(ObjectRef::Satellite));
        objects.extend(self.facilities.iter().map(ObjectRef::Facility));
        objects.extend(self.targets.iter().map(ObjectRef::Target));
        objects.extend(self.sensors.iter().map(ObjectRef::Sensor));
        objects.extend(self.constellations.iter().map(ObjectRef::Constellation));
        objects.extend(self.chains.iter().map(ObjectRef::Chain));
        stkcraft_trace::function_result(
            "scenario::Scenario::objects",
            || stkcraft_trace::json!({"input":{"constellations":self.constellations.len(),"chains":self.chains.len()},"output":{"count":objects.len()}}),
        );
        objects
    }

    pub fn object_scope(&self) -> ObjectScope {
        stkcraft_trace::function_result(
            "scenario::Scenario::object_scope",
            || stkcraft_trace::json!({"input":{"objects":self.total_objects()},"output":{"last_object_id":self.last_object_id}}),
        );
        self.object_scope.clone()
    }

    pub fn object_by_id(&self, id: u32) -> Option<ObjectRef<'_>> {
        let object = self
            .satellites
            .iter()
            .map(ObjectRef::Satellite)
            .chain(self.facilities.iter().map(ObjectRef::Facility))
            .chain(self.targets.iter().map(ObjectRef::Target))
            .chain(self.sensors.iter().map(ObjectRef::Sensor))
            .chain(self.constellations.iter().map(ObjectRef::Constellation))
            .chain(self.chains.iter().map(ObjectRef::Chain))
            .find(|o| o.id() == id);
        stkcraft_trace::function_result(
            "scenario::Scenario::object_by_id",
            || stkcraft_trace::json!({"input":{"object_id":id,"objects":self.total_objects()},"output":{"found":object.is_some()},"error":object.is_none()}),
        );
        object
    }

    pub fn object(&self, name: &str) -> Option<ObjectRef<'_>> {
        let found = self
            .satellites
            .iter()
            .find(|object| object.name == name)
            .map(ObjectRef::Satellite)
            .or_else(|| self.facilities.iter().find(|o| o.name == name).map(ObjectRef::Facility))
            .or_else(|| self.targets.iter().find(|o| o.name == name).map(ObjectRef::Target))
            .or_else(|| self.sensors.iter().find(|o| o.name == name).map(ObjectRef::Sensor))
            .or_else(|| self.constellations.iter().find(|o| o.name == name).map(ObjectRef::Constellation))
            .or_else(|| self.chains.iter().find(|o| o.name == name).map(ObjectRef::Chain));
        stkcraft_trace::function_result(
            "scenario::Scenario::object",
            || stkcraft_trace::json!({"input":{"name_bytes":name.len()},"output":{"found":found.is_some(),"object_id":found.map(ObjectRef::id)}}),
        );
        found
    }

    pub fn satellite(&self, name: &str) -> Result<&Satellite, ScenarioError> {
        self.satellites.iter().find(|object| object.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))
    }

    fn allocate_object_id(&mut self) -> Result<u32, ScenarioError> {
        let next = self.last_object_id.checked_add(1);
        stkcraft_trace::function_result("scenario::Scenario::allocate_object_id", || {
            stkcraft_trace::json!({
                "input":{"last_object_id":self.last_object_id},"output":{"object_id":next},"error":next.is_none()
            })
        });
        let next = next.ok_or_else(|| ScenarioError::InvalidValue("scenario object IDs exhausted".into()))?;
        self.last_object_id = next;
        Ok(next)
    }

    /// When restoring a snapshot from this scenario's history, also reserve IDs
    /// from the discarded branch. An undo must not make them available again.
    pub fn retain_object_ids_from(&mut self, newer: &Scenario) {
        let previous = self.last_object_id;
        self.last_object_id = previous.max(newer.last_object_id);
        stkcraft_trace::function_result("scenario::Scenario::retain_object_ids_from", || {
            stkcraft_trace::json!({
                "input":{"previous":previous,"other":newer.last_object_id},"output":{"last_object_id":self.last_object_id}
            })
        });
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
        let result = (|| {
            self.ensure_new_name(name)?;
            self.ensure_capacity()?;
            if line1.len() > MAX_TLE_LINE_BYTES || line2.len() > MAX_TLE_LINE_BYTES {
                return Err(ScenarioError::Corrupt("TLE line too long".to_string()));
            }
            let tle = Tle::parse(name, line1, line2)?;
            let color = color.unwrap_or_else(|| self.next_color());
            let object_id = self.allocate_object_id()?;
            self.satellites.push(Satellite {
                object_id,
                name: name.to_string(),
                body: BodyId::Earth,
                orbit_source: OrbitSource::Tle { tle, propagator: Propagator::Sgp4, hpop: None },
                color,
            });
            Ok::<_, ScenarioError>(object_id)
        })();
        stkcraft_trace::function_result("scenario::Scenario::add_satellite", || {
            stkcraft_trace::json!({
                "input":{"source":"tle","line1_bytes":line1.len(),"line2_bytes":line2.len()},"output":{"object_id":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result?;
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
        let result = (|| {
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
            let object_id = self.allocate_object_id()?;
            self.satellites.push(Satellite { object_id, name: name.to_string(), body, orbit_source, color });
            Ok::<_, ScenarioError>(object_id)
        })();
        stkcraft_trace::function_result("scenario::Scenario::add_satellite_orbit", || {
            stkcraft_trace::json!({
                "input":{"body_naif_id":body.naif_id(),"elements":elements.is_some(),"spk_target":spk_target},"output":{"object_id":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result?;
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
        let segments = source.segments;
        let result = (|| {
            self.ensure_new_name(name)?;
            self.ensure_capacity()?;
            source.validate()?;
            let distinct = {
                let mut sources: HashSet<_> = self.satellites.iter().filter_map(|sat| sat.orbit_source.oem()).collect();
                sources.insert(&source);
                sources.len()
            };
            if distinct > MAX_OEM_SOURCES {
                return Err(ScenarioError::InvalidValue(format!("a scenario may reference at most {MAX_OEM_SOURCES} OEM source identities")));
            }
            let color = color.unwrap_or_else(|| self.next_color());
            let object_id = self.allocate_object_id()?;
            self.satellites.push(Satellite { object_id, name: name.to_string(), body, orbit_source: OrbitSource::Oem(source), color });
            Ok::<_, ScenarioError>(object_id)
        })();
        stkcraft_trace::function_result("scenario::Scenario::add_satellite_oem_untraced", || {
            stkcraft_trace::json!({
                "input":{"body_naif_id":body.naif_id(),"segments":segments},"output":{"object_id":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result.map(|_| ())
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
        let result = (|| {
            self.ensure_new_name(name)?;
            self.ensure_capacity()?;
            validate_ground_position(lat_deg, lon_deg, height_km)?;
            let color = color.unwrap_or_else(|| self.next_color());
            let object_id = self.allocate_object_id()?;
            self.facilities.push(Facility { object_id, name: name.to_string(), body, lat_deg, lon_deg, height_km, elevation_mask_deg: 0.0, color });
            Ok::<_, ScenarioError>(object_id)
        })();
        stkcraft_trace::function_result("scenario::Scenario::add_facility_on_body", || {
            stkcraft_trace::json!({
                "input":{"body_naif_id":body.naif_id(),"units":["deg","km"],"position_valid":validate_ground_position(lat_deg,lon_deg,height_km).is_ok()},"output":{"object_id":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result?;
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
        let result = (|| {
            self.ensure_new_name(name)?;
            self.ensure_capacity()?;
            validate_ground_position(lat_deg, lon_deg, height_km)?;
            let color = color.unwrap_or_else(|| self.next_color());
            let object_id = self.allocate_object_id()?;
            self.targets.push(Target { object_id, name: name.to_string(), body, lat_deg, lon_deg, height_km, elevation_mask_deg: 0.0, color });
            Ok::<_, ScenarioError>(object_id)
        })();
        stkcraft_trace::function_result("scenario::Scenario::add_target_on_body", || {
            stkcraft_trace::json!({
                "input":{"body_naif_id":body.naif_id(),"units":["deg","km"],"position_valid":validate_ground_position(lat_deg,lon_deg,height_km).is_ok()},"output":{"object_id":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result?;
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
        let result = self.add_facility_on_body(name, BodyId::Earth, lat_deg, lon_deg, height_km, color);
        stkcraft_trace::function_result("scenario::Scenario::add_facility", || {
            stkcraft_trace::json!({
                "input":{"body_naif_id":BodyId::Earth.naif_id(),"units":["deg","km"],"position_valid":validate_ground_position(lat_deg,lon_deg,height_km).is_ok()},
                "output":{"object_id":result.as_ref().ok().map(|v|v.object_id)},"error":result.is_err()
            })
        });
        result
    }

    pub fn add_target(&mut self, name: &str, lat_deg: f64, lon_deg: f64, height_km: f64, color: Option<[u8; 3]>) -> Result<&Target, ScenarioError> {
        let result = self.add_target_on_body(name, BodyId::Earth, lat_deg, lon_deg, height_km, color);
        stkcraft_trace::function_result("scenario::Scenario::add_target", || {
            stkcraft_trace::json!({
                "input":{"body_naif_id":BodyId::Earth.naif_id(),"units":["deg","km"],"position_valid":validate_ground_position(lat_deg,lon_deg,height_km).is_ok()},
                "output":{"object_id":result.as_ref().ok().map(|v|v.object_id)},"error":result.is_err()
            })
        });
        result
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
        let count = self.total_objects();
        let tracking = boresight.target().is_some();
        let half_angle_deg = fov.half_angle_deg();
        let result = (|| {
            self.ensure_new_name(name)?;
            self.ensure_capacity()?;
            validate_fov(&fov)?;
            validate_boresight(&boresight)?;
            let links = self.sensor_links(parent, &boresight)?;
            let ids = (links.parent.id(), links.tracking.map(ObjectRef::id));
            let object_id = self.allocate_object_id()?;
            let color = color.unwrap_or_else(|| self.next_color());
            self.sensors.push(Sensor::new(object_id, name.to_owned(), parent.to_owned(), ids, fov, boresight, color));
            Ok::<_, ScenarioError>(())
        })();
        let result = result.and_then(|()| self.sensors.last().ok_or_else(|| ScenarioError::Corrupt("sensor disappeared".into())));
        stkcraft_trace::function_result("scenario::Scenario::add_sensor_with_fov", || {
            stkcraft_trace::json!({
                "input":{"objects_before":count,"tracking":tracking,"half_angle_deg":half_angle_deg},
                "output":{"created":result.is_ok(),"object_id":result.as_ref().ok().map(|v|v.object_id)}, "error":result.is_err()
            })
        });
        result
    }

    /// Validate all links before changing either the aperture or the pointing.
    pub fn set_sensor(&mut self, name: &str, fov: SensorFov, boresight: Boresight) -> Result<ObjectInfo, ScenarioError> {
        let tracking = boresight.target().is_some();
        let half_angle_deg = fov.half_angle_deg();
        let result = (|| {
            validate_fov(&fov)?;
            validate_boresight(&boresight)?;
            let (index, current) =
                self.sensors.iter().enumerate().find(|(_, s)| s.name == name).ok_or_else(|| ScenarioError::UnknownObject(name.to_owned()))?;
            self.bound_sensor_links(current)?;
            let links = self.sensor_links(&current.parent, &boresight)?;
            let target_id = links.tracking.map(ObjectRef::id);
            let sensor = self.sensors.get_mut(index).ok_or_else(|| ScenarioError::UnknownObject(name.to_owned()))?;
            sensor.fov = fov;
            sensor.target_id = target_id;
            sensor.boresight = boresight;
            sensor.sync_legacy();
            Ok::<_, ScenarioError>(ObjectRef::Sensor(sensor).info())
        })();
        stkcraft_trace::function_result("scenario::Scenario::set_sensor", || {
            stkcraft_trace::json!({
                "input":{"tracking":tracking,"half_angle_deg":half_angle_deg},"output":{"updated":result.is_ok()},"error":result.is_err()
            })
        });
        result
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
        let result = (|| {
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
            Ok::<_, ScenarioError>(ObjectRef::Facility(facility).info())
        })();
        stkcraft_trace::function_result("scenario::Scenario::set_facility", || {
            stkcraft_trace::json!({
            "input":{"units":["deg","km"],"position_valid":validate_ground_position(lat_deg,lon_deg,height_km).is_ok(),"mask_valid":validate_elevation_mask(elevation_mask_deg).is_ok()},"output":{"object_id":result.as_ref().ok().map(|v|v.object_id)},"error":result.is_err()
            })
        });
        result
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
        let result = (|| {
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
            Ok::<_, ScenarioError>(ObjectRef::Target(target).info())
        })();
        stkcraft_trace::function_result("scenario::Scenario::set_target", || {
            stkcraft_trace::json!({
            "input":{"units":["deg","km"],"position_valid":validate_ground_position(lat_deg,lon_deg,height_km).is_ok(),"mask_valid":validate_elevation_mask(elevation_mask_deg).is_ok()},"output":{"object_id":result.as_ref().ok().map(|v|v.object_id)},"error":result.is_err()
            })
        });
        result
    }

    pub fn set_access_settings(&mut self, access: AccessSettings) -> Result<AccessSettings, ScenarioError> {
        access.validate()?;
        self.access = access;
        Ok(access)
    }

    /// Resolve a stored edge by its ID and check the display mirrors. A stale name
    /// must never substitute a different object after removal and re-creation.
    pub fn bound_sensor_links(&self, sensor: &Sensor) -> Result<SensorLinks<'_>, ScenarioError> {
        let result = sensor.resolve_links(|id| {
            self.satellites
                .iter()
                .find(|v| v.object_id == id)
                .map(ObjectRef::Satellite)
                .or_else(|| self.facilities.iter().find(|v| v.object_id == id).map(ObjectRef::Facility))
                .or_else(|| self.targets.iter().find(|v| v.object_id == id).map(ObjectRef::Target))
                // Some state providers still take names. Refuse a shadowed label
                // before they can resolve it to a different row in a mutated scene.
                .filter(|v| self.object(v.name()).is_some_and(|named| named.id() == id))
        });
        stkcraft_trace::function_result("scenario::Scenario::bound_sensor_links", || {
            stkcraft_trace::json!({
                "input":{"object_id":sensor.object_id,"parent_id":sensor.parent_id,"target_id":sensor.target_id},
                "output":{"resolved":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    /// Resolve a zero-offset Earth satellite's geocentric pointing axes in ECEF.
    /// Use the coordinate derivative from the selected state source. Rotating
    /// the ICRF velocity as a free vector preserves the inertial constraint.
    pub fn nadir_sensor_axes(&self, name: &str, minutes: f64, resolver: &StateResolver<'_>) -> Result<stkcraft_frames::SensorAxes, ScenarioError> {
        let sensor = self.object(name);
        let result = (|| {
            let Some(ObjectRef::Sensor(s)) = sensor else { return Err(ScenarioError::InvalidValue("expected a nadir sensor".into())) };
            self.bound_sensor_links(s)?;
            let frame = s.boresight.velocity_frame().ok_or_else(|| ScenarioError::InvalidValue("expected velocity-constrained nadir".into()))?;
            let state = resolve_for_body(self, resolver, name, frame, minutes, BodyId::Earth)?;
            let (p, v) = if frame == Frame::Icrf {
                let t = state.identity.epoch_tai;
                let eop = self.eop_at(t)?;
                let rotate = |v| self.rotation.transform_at(frame, Frame::Ecef, v, t, |_| Ok::<_, ScenarioError>(eop.clone()));
                (rotate(state.position)?, rotate(state.velocity)?)
            } else {
                (state.position, state.velocity)
            };
            stkcraft_frames::SensorAxes::nadir(p, v, frame)
                .ok_or_else(|| ScenarioError::InvalidValue("nadir requires nonzero radius and transverse velocity".into()))
        })();
        stkcraft_trace::function_result("scenario::Scenario::nadir_sensor_axes", || {
            stkcraft_trace::json!({
                "input":{"object_id":sensor.map(ObjectRef::id),"minutes":minutes,"time_scale":"TAI","mode":sensor.and_then(|o|if let ObjectRef::Sensor(s)=o{Some(s.boresight.mode())}else{None})},
                "output":{"frame":"ecef","axes_model":stkcraft_frames::NADIR_AXES_MODEL,"resolved":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    /// Resolve user-entered names when creating or explicitly retargeting a sensor.
    pub fn sensor_links(&self, parent: &str, boresight: &Boresight) -> Result<SensorLinks<'_>, ScenarioError> {
        let result = checked_sensor_links(parent, boresight, |name| self.object(name));
        stkcraft_trace::function_result("scenario::Scenario::sensor_links", || {
            stkcraft_trace::json!({
                "input":{"tracking":boresight.target().is_some()},"output":{"resolved":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    /// Remove the object and all sensors attached to or tracking that specific ID.
    pub fn remove_object(&mut self, name: &str) -> Result<Vec<ObjectInfo>, ScenarioError> {
        let result = (|| {
            let info = self.object(name).map(ObjectRef::info).ok_or_else(|| ScenarioError::UnknownObject(name.to_owned()))?;
            let id = info.object_id;
            let mut removed = vec![info];
            self.satellites.retain(|v| v.object_id != id);
            self.facilities.retain(|v| v.object_id != id);
            self.targets.retain(|v| v.object_id != id);
            self.sensors.retain(|v| {
                if v.parent_id == id || v.target_id == Some(id) {
                    removed.push(ObjectRef::Sensor(v).info());
                    return false;
                }
                v.object_id != id
            });
            self.constellations.retain(|c| c.object_id != id);
            let gone: HashSet<_> = removed.iter().map(|o| o.object_id).collect();
            // Never reconnect a deleted relay by name, or silently change the available paths.
            self.chains.retain(|chain| {
                if chain.object_id == id {
                    return false;
                }
                if chain.definition.connections.iter().any(|e| gone.contains(&e.from_id) || gone.contains(&e.to_id)) {
                    removed.push(ObjectRef::Chain(chain).info());
                    return false;
                }
                true
            });
            for group in &mut self.constellations {
                group.member_ids.retain(|id| !gone.contains(id));
            }
            self.prune_timeline_views(&removed);
            Ok::<_, ScenarioError>(removed)
        })();
        stkcraft_trace::function_result("scenario::Scenario::remove_object", || {
            stkcraft_trace::json!({
                "input":{"name_bytes":name.len()},
                "output":{"object_id":result.as_ref().ok().and_then(|v|v.first()).map(|v|v.object_id),"removed":result.as_ref().ok().map(Vec::len),"views":self.timeline_views.len()},"error":result.is_err()
            })
        });
        result
    }

    /// M0-compatible satellite removal follows the same cascade as object.remove.
    pub fn remove_satellite(&mut self, name: &str) -> Result<Satellite, ScenarioError> {
        let result = (|| {
            let satellite = self.satellite(name)?.clone();
            self.remove_object(name)?;
            Ok::<_, ScenarioError>(satellite)
        })();
        stkcraft_trace::function_result("scenario::Scenario::remove_satellite", || {
            stkcraft_trace::json!({
                "input":{"name_bytes":name.len()},
                "output":{"object_id":result.as_ref().ok().map(|v|v.object_id)},"error":result.is_err()
            })
        });
        result
    }

    /// Rename an object; sensors follow a renamed satellite/facility parent.
    pub fn rename_object(&mut self, name: &str, new_name: &str) -> Result<ObjectInfo, ScenarioError> {
        let result = (|| {
            if name == new_name {
                return self.object(name).map(ObjectRef::info).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()));
            }
            let (kind, id) = self.object(name).map(|v| (v.kind(), v.id())).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
            validate_object_name(new_name)?;
            if self.has_name(new_name) {
                return Err(ScenarioError::DuplicateObject(new_name.to_string()));
            }
            match kind {
                ObjectKind::Chain => {
                    if let Some(chain) = self.chains.iter_mut().find(|g| g.object_id == id) {
                        chain.name = new_name.to_string();
                    }
                }
                ObjectKind::Constellation => {
                    if let Some(group) = self.constellations.iter_mut().find(|g| g.object_id == id) {
                        group.name = new_name.to_string();
                    }
                }
                ObjectKind::Satellite => {
                    if let Some(object) = self.satellites.iter_mut().find(|object| object.object_id == id) {
                        object.name = new_name.to_string();
                    }
                }
                ObjectKind::Facility => {
                    if let Some(object) = self.facilities.iter_mut().find(|object| object.object_id == id) {
                        object.name = new_name.to_string();
                    }
                }
                ObjectKind::Target => {
                    if let Some(object) = self.targets.iter_mut().find(|object| object.object_id == id) {
                        object.name = new_name.to_string();
                    }
                }
                ObjectKind::Sensor => {
                    if let Some(object) = self.sensors.iter_mut().find(|object| object.object_id == id) {
                        object.name = new_name.to_string();
                    }
                }
            }
            if matches!(kind, ObjectKind::Satellite | ObjectKind::Facility) {
                for sensor in &mut self.sensors {
                    if sensor.parent_id == id {
                        sensor.parent = new_name.to_string();
                    }
                }
            }
            for sensor in &mut self.sensors {
                if let Boresight::Tracking { target } = &mut sensor.boresight {
                    if sensor.target_id == Some(id) {
                        *target = new_name.to_string();
                    }
                }
            }
            self.object(new_name).map(ObjectRef::info).ok_or_else(|| ScenarioError::Corrupt("renamed object disappeared".to_string()))
        })();
        stkcraft_trace::function_result("scenario::Scenario::rename_object", || {
            stkcraft_trace::json!({
                "input":{"name_bytes":name.len(),"new_name_bytes":new_name.len()},
                "output":{"object_id":result.as_ref().ok().map(|v|v.object_id)},"error":result.is_err()
            })
        });
        result
    }

    /// ICRF position (km) for any object at minutes after the scenario epoch.
    pub fn state_eci(&self, name: &str, minutes: f64) -> Result<Vec3, ScenarioError> {
        self.object_state(name, Frame::Icrf, minutes).map(|state| state.position)
    }

    fn object_parent_body(&self, object: ObjectRef<'_>) -> Result<BodyId, ScenarioError> {
        let result = (|| match object {
            ObjectRef::Satellite(satellite) => Ok(satellite.body),
            ObjectRef::Constellation(group) => Err(ScenarioError::NoState(group.name.clone())),
            ObjectRef::Chain(group) => Err(ScenarioError::NoState(group.name.clone())),
            ObjectRef::Facility(facility) => Ok(facility.body),
            ObjectRef::Target(target) => Ok(target.body),
            ObjectRef::Sensor(sensor) => match self.bound_sensor_links(sensor)?.parent {
                ObjectRef::Satellite(v) => Ok(v.body),
                ObjectRef::Facility(v) => Ok(v.body),
                _ => Err(ScenarioError::InvalidParent(sensor.parent.clone())),
            },
        })();
        stkcraft_trace::function_result("scenario::Scenario::object_parent_body", || {
            stkcraft_trace::json!({
            "input":{"object_id":object.id(),"kind":object.kind()},"output":{"parent_naif_id":result.as_ref().ok().map(|body|body.naif_id())},"error":result.is_err()
            })
        });
        result
    }

    fn surface_offset(body: BodyId, lat_deg: f64, lon_deg: f64, height_km: f64) -> Result<Vec3, ScenarioError> {
        use stkcraft_mathlib::formulas::frames::{geodetic_to_ecef, spheroid_to_fixed};
        let (a, b) = body.surface_axes_km();
        let result = (|| {
            // Site fields are public and may have changed since insertion. Check
            // before both fixed and inertial use, even on a sensor's parent.
            validate_ground_position(lat_deg, lon_deg, height_km)?;
            let (lat, lon) = (lat_deg.to_radians(), lon_deg.to_radians());
            let [x, y, z] = if body == BodyId::Earth { geodetic_to_ecef(lat, lon, height_km) } else { spheroid_to_fixed(lat, lon, height_km, a, b) }
                .ok_or_else(|| ScenarioError::InvalidValue("invalid body-fixed site coordinates".into()))?;
            Ok(Vec3::new(x, y, z))
        })();
        stkcraft_trace::function_result("scenario::Scenario::surface_offset", || {
            stkcraft_trace::json!({"input":{"owner_naif_id":body.naif_id(),"axes_km":[a,b],"units":["deg","deg","km"],
                "source":"stkcraft-geocalc","coordinates_finite":([lat_deg,lon_deg,height_km].into_iter().all(f64::is_finite))},
                "output":{"frame":"bodyfixed","units":"km","resolved":result.is_ok()},"error":result.is_err()})
        });
        result
    }
    /// Position (km) of an object in the requested frame, using the scenario EOP when present.
    pub fn object_state(&self, name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
        self.object_state_in_origin(name, frame, minutes, Origin::Geocentric)
    }

    /// Use the native SGP4, two-body and HPOP velocities. The secular J2/J4
    /// propagators return instantaneous two-body velocities that omit the
    /// changing orbital angles, so retain the full position derivative there.
    /// Standalone HPOP uses analytic preview positions for the Sun and Moon.
    pub fn object_state_in_origin(&self, name: &str, frame: Frame, minutes: f64, origin: Origin) -> Result<ObjectState, ScenarioError> {
        let result = self.object_state_with_ephemeris(name, frame, minutes, origin, stkcraft_astro::LunisolarSource::AnalyticPreview);
        stkcraft_trace::function_result("scenario::Scenario::object_state_in_origin", || {
            stkcraft_trace::json!({
                "input":{"frame":frame.as_str(),"origin":origin.name(),"minutes":minutes,"time_scale":"TAI"},
                "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"object_id":s.identity.object_id,
                    "owner_naif_id":s.parent_body.naif_id(),"epoch_tai":s.identity.epoch_tai.parts().ok(),"units":["km","km/s"]})),
                "error":result.is_err()
            })
        });
        result
    }

    /// Host-supplied planetary positions apply only to geocentric HPOP
    /// and its mounted sensors. Reject modes which would ignore the source.
    pub fn object_state_with_ephemeris(
        &self,
        name: &str,
        frame: Frame,
        minutes: f64,
        origin: Origin,
        source: stkcraft_astro::LunisolarSource<'_>,
    ) -> Result<ObjectState, ScenarioError> {
        let result: Result<ObjectState, ScenarioError> = (|| {
            let mut identity = self.state_identity(name, minutes)?;
            identity.origin = StateOrigin::Global(origin);
            let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
            let parent_body = self.object_parent_body(object)?;
            let terminal = match object {
                ObjectRef::Sensor(sensor) => self.bound_sensor_links(sensor)?.parent,
                other => other,
            };
            if matches!(source, stkcraft_astro::LunisolarSource::De440s { .. })
                && !(origin == Origin::Geocentric
                    && matches!(terminal,ObjectRef::Satellite(sat)
                    if matches!(sat.orbit_source.resolved_tle_model(),Some((Propagator::Hpop,Some(options))) if options.srp || options.third_body)))
            {
                return Err(ScenarioError::InvalidValue("DE440s force source requires geocentric lunisolar HPOP".into()));
            }
            let dt = 0.5 / 60.0;
            let (position, velocity) = if let ObjectRef::Satellite(satellite) = terminal
                && matches!(satellite.orbit_source, OrbitSource::Tle { propagator: Propagator::Sgp4 | Propagator::TwoBody | Propagator::Hpop, .. })
                && origin == Origin::Geocentric
            {
                let state = self.satellite_teme_state(satellite, identity.epoch_tai, source)?;
                self.rotation
                    .transform_state_at(Frame::Teme, frame, state.position_km, state.velocity_km_s, identity.epoch_tai, |t| self.eop_at(t))?
            } else if origin == Origin::Geocentric
                && parent_body == BodyId::Earth
                && let ObjectRef::Satellite(satellite) = terminal
                && matches!(satellite.orbit_source, OrbitSource::Tle { propagator: Propagator::J2 | Propagator::J4, .. })
            {
                // Evaluate the full secular derivative on exact TAI offsets.
                // Adding a fractional minute to a large elapsed time can round across a daily knot.
                let at = |tai| -> Result<Vec3, ScenarioError> {
                    let p = self.satellite_teme_state(satellite, tai, source)?.position_km;
                    self.rotation.transform_at(Frame::Teme, frame, p, tai, |t| self.eop_at(t))
                };
                let tai = identity.epoch_tai;
                let half = stkcraft_frames::ROTATION_HALF_STEP;
                (at(tai)?, at(tai.checked_add(half)?)? - at(tai.checked_sub(half)?)?)
            } else if origin == Origin::Geocentric
                && parent_body == BodyId::Earth
                && let Some((_, site)) = self.surface_body_fixed(name)?
            {
                self.rotation.transform_state_at(Frame::Ecef, frame, site, Vec3::ZERO, identity.epoch_tai, |t| self.eop_at(t))?
            } else {
                let position = self.position_in_frame_in_origin(name, frame, minutes, origin)?;
                let before = self.position_in_frame_in_origin(name, frame, minutes - dt, origin)?;
                let after = self.position_in_frame_in_origin(name, frame, minutes + dt, origin)?;
                (position, after - before)
            };
            Ok(ObjectState { identity, position, velocity, frame, parent_body })
        })();
        stkcraft_trace::function_result("scenario::Scenario::object_state_with_ephemeris", || {
            stkcraft_trace::json!({
                "input":{"frame":frame.as_str(),"origin":origin.name(),"minutes":minutes,"time_scale":"TAI","ephemeris":source.name()},
                "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"object_id":s.identity.object_id,
                    "owner_naif_id":s.parent_body.naif_id(),"epoch_tai":s.identity.epoch_tai.parts().ok(),"units":["km","km/s"]})),
                "error":result.is_err()
            })
        });
        result
    }

    /// Body-fixed state relative to the owner. Frame::Fixed alone cannot identify the origin.
    pub fn object_state_body_fixed(&self, name: &str, minutes: f64) -> Result<ObjectState, ScenarioError> {
        let result: Result<ObjectState, ScenarioError> = (|| {
            if let Some(site) = self.surface_state_body_fixed(name, minutes)? {
                return Ok(site);
            }
            let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
            let parent_body = self.object_parent_body(object)?;
            let mut state = if parent_body == BodyId::Earth {
                self.object_state(name, Frame::Itrf, minutes)?
            } else {
                let position = self.body_fixed_position(name, minutes)?;
                let dt_minutes = 0.5 / 60.0;
                let before = self.body_fixed_position(name, minutes - dt_minutes)?;
                let after = self.body_fixed_position(name, minutes + dt_minutes)?;
                ObjectState { identity: self.state_identity(name, minutes)?, position, velocity: after - before, frame: Frame::Fixed, parent_body }
            };
            state.frame = Frame::Fixed;
            state.identity.origin = StateOrigin::BodyFixed(parent_body);
            Ok(state)
        })();
        stkcraft_trace::function_result("scenario::Scenario::object_state_body_fixed", || {
            stkcraft_trace::json!({
                "input":{"frame":"bodyfixed","minutes":minutes,"time_scale":"TAI"},
                "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"object_id":s.identity.object_id,
                    "owner_naif_id":s.parent_body.naif_id(),"epoch_tai":s.identity.epoch_tai.parts().ok(),"units":["km","km/s"]})),
                "error":result.is_err()
            })
        });
        result
    }

    /// A stationary site has zero velocity in its owner's axes. Do not subtract
    /// two large translated inertial positions or sample adjacent epochs.
    pub fn surface_state_body_fixed(&self, name: &str, minutes: f64) -> Result<Option<ObjectState>, ScenarioError> {
        let result: Result<Option<ObjectState>, ScenarioError> = (|| {
            let Some((body, position)) = self.surface_body_fixed(name)? else { return Ok(None) };
            let mut identity = self.state_identity(name, minutes)?;
            if body != BodyId::Earth {
                // Without a defined rotation (e.g. Titan), no body-fixed frame can be reported.
                BodyFrame::body_fixed(body)
                    .rotation_from_icrf(identity.epoch_tai)
                    .map_err(|error| ScenarioError::InvalidValue(format!("body-fixed frame: {error}")))?;
            }
            identity.origin = StateOrigin::BodyFixed(body);
            Ok(Some(ObjectState { identity, position, velocity: Vec3::ZERO, frame: Frame::Fixed, parent_body: body }))
        })();
        stkcraft_trace::function_result("scenario::Scenario::surface_state_body_fixed", || {
            stkcraft_trace::json!({"input":{"name_bytes":name.len(),"minutes_tai":minutes},"output":{
                "surface":result.as_ref().ok().map(Option::is_some),"frame":"bodyfixed","units":["km","km/TAI s"],
                "owner_naif_id":result.as_ref().ok().and_then(Option::as_ref).map(|s|s.parent_body.naif_id())},"error":result.is_err()})
        });
        result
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
                Ok(Some((body, _))) => {
                    stkcraft_trace::json!({"surface": true, "owner_naif_id": body.naif_id(), "frame": "bodyfixed", "units": "km"})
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
        let result = (|| {
            let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
            let (body, lat_deg, lon_deg, height_km) = match object {
                ObjectRef::Constellation(_) | ObjectRef::Chain(_) => return Err(ScenarioError::NoState(name.to_string())),
                ObjectRef::Satellite(_) => return Ok(None),
                ObjectRef::Facility(facility) => (facility.body, facility.lat_deg, facility.lon_deg, facility.height_km),
                ObjectRef::Target(target) => (target.body, target.lat_deg, target.lon_deg, target.height_km),
                ObjectRef::Sensor(sensor) => match self.bound_sensor_links(sensor)?.parent {
                    ObjectRef::Satellite(_) => return Ok(None),
                    ObjectRef::Facility(facility) => (facility.body, facility.lat_deg, facility.lon_deg, facility.height_km),
                    _ => return Err(ScenarioError::InvalidParent(sensor.parent.clone())),
                },
            };
            let position = Self::surface_offset(body, lat_deg, lon_deg, height_km)?;
            Ok(Some((body, position)))
        })();
        stkcraft_trace::function_result("scenario::Scenario::surface_body_fixed_untraced", || {
            stkcraft_trace::json!({
            "input":{"name_bytes":name.len()},"output":{"surface":result.as_ref().ok().map(Option::is_some),"frame":"bodyfixed","units":"km"},"error":result.is_err()
            })
        });
        result
    }

    fn body_fixed_position(&self, name: &str, minutes: f64) -> Result<Vec3, ScenarioError> {
        let result: Result<Vec3, ScenarioError> = (|| {
            let time = self.time_at(minutes)?;
            let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
            let parent_body = self.object_parent_body(object)?;
            let global = self.position_in_frame(name, Frame::Icrf, minutes)?;
            let origin = self.body_origin_icrf(parent_body, minutes)?;
            let relative = global - origin;
            if parent_body == BodyId::Earth {
                return self.rotation.transform_at(Frame::Icrf, Frame::Itrf, relative, time, |t| self.eop_at(t));
            }
            BodyFrame::body_fixed(parent_body)
                .transform_from_icrf(relative, time)
                .map_err(|error| ScenarioError::InvalidValue(format!("body-fixed frame: {error}")))
        })();
        stkcraft_trace::function_result(
            "scenario::Scenario::body_fixed_position",
            || stkcraft_trace::json!({"input":{"name_bytes":name.len(),"minutes_tai":minutes},"output":result.as_ref().ok().map(|p|stkcraft_trace::json!({"frame":"bodyfixed","km":[p.x,p.y,p.z]})),"error":result.is_err()}),
        );
        result
    }
    fn position_in_frame(&self, name: &str, frame: Frame, minutes: f64) -> Result<Vec3, ScenarioError> {
        self.position_in_frame_in_origin(name, frame, minutes, Origin::Geocentric)
    }

    fn position_in_frame_in_origin(&self, name: &str, frame: Frame, minutes: f64, origin: Origin) -> Result<Vec3, ScenarioError> {
        let result = (|| {
            let time = self.time_at(minutes)?;
            let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))?;
            let object = match object {
                ObjectRef::Sensor(sensor) => self.bound_sensor_links(sensor)?.parent,
                terminal => terminal,
            };
            // Scenario has no kernel graph. An explicitly selected SPK must be
            // resolved by a kernel-aware service; stored TLE/elements are not a fallback.
            if matches!(object, ObjectRef::Satellite(satellite) if satellite.orbit_source.spk_target().is_some()) {
                return Err(ScenarioError::InvalidValue(format!("{name}: selected SPK state requires a kernel-aware service")));
            }
            // The scenario never reads files: an OEM state needs the engine's verified OEM service.
            if matches!(object, ObjectRef::Satellite(satellite) if satellite.orbit_source.oem().is_some()) {
                return Err(ScenarioError::InvalidValue(format!("{name}: OEM state requires the verified OEM service")));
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
                let (_, site) =
                    self.surface_body_fixed(name)?.ok_or_else(|| ScenarioError::InvalidValue(format!("{name}: verified host GM is unavailable")))?;
                let relative = BodyFrame::body_fixed(parent_body)
                    .transform_to_icrf(site, time)
                    .map_err(|error| ScenarioError::InvalidValue(format!("body-fixed frame: {error}")))?;
                return Ok(origin + relative);
            }
            let (from, position) = if let ObjectRef::Satellite(satellite) = object {
                (Frame::Teme, self.satellite_teme_state(satellite, time, stkcraft_astro::LunisolarSource::AnalyticPreview)?.position_km)
            } else {
                let (_, site) = self.surface_body_fixed(name)?.ok_or_else(|| ScenarioError::NoState(name.to_string()))?;
                (Frame::Ecef, site)
            };
            self.rotation.transform_at(from, frame, position, time, |t| self.eop_at(t))
        })();
        stkcraft_trace::function_result("scenario::Scenario::position_in_frame_in_origin", || {
            stkcraft_trace::json!({
            "input":{"name_bytes":name.len(),"minutes":minutes,"time_scale":"TAI","frame":frame.as_str(),"origin":origin.name()},
                "output":{"resolved":result.is_ok(),"units":"km"},"error":result.is_err()
            })
        });
        result
    }
    /// Geodetic latitude and longitude in degrees, ellipsoidal height in km.
    /// Offsets are elapsed TAI minutes. Sites preserve their stored meridian.
    /// A satellite on the axis uses the zero meridian by convention. The
    /// geocentre and failed inverse projections have no valid subpoint.
    pub fn object_subpoint(&self, name: &str, minutes: f64) -> Result<(f64, f64, f64), ScenarioError> {
        let mut inverse = false;
        let result = (|| {
            self.time_at(minutes)?.parts()?;
            let (lat, lon, h) = match self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.to_string()))? {
                ObjectRef::Satellite(_) => {
                    let p = self.position_in_frame(name, Frame::Ecef, minutes)?;
                    inverse = true;
                    let [lat, lon, h] = stkcraft_mathlib::formulas::frames::ecef_to_geodetic(p.x, p.y, p.z)
                        .ok_or_else(|| ScenarioError::InvalidValue("WGS84 inverse failed at this position".into()))?;
                    return Ok((lat.to_degrees(), lon.to_degrees(), h));
                }
                ObjectRef::Facility(f) => (f.lat_deg, f.lon_deg, f.height_km),
                ObjectRef::Target(t) => (t.lat_deg, t.lon_deg, t.height_km),
                ObjectRef::Sensor(_) | ObjectRef::Constellation(_) | ObjectRef::Chain(_) => return Err(ScenarioError::NoState(name.to_string())),
            };
            validate_ground_position(lat, lon, h)?;
            Ok((lat, lon, h))
        })();
        stkcraft_trace::function_result("scenario::Scenario::object_subpoint", || {
            stkcraft_trace::json!({
                "input":{"object_id":self.object(name).map(ObjectRef::id),"minutes":minutes,"time_scale":"TAI",
                    "inverse_ecef_wgs84":inverse},
                "output":result.as_ref().ok().map(|(lat,lon,h)|stkcraft_trace::json!({"lat_deg":lat,"lon_deg":lon,"height_km":h})),
                "error":result.is_err()
            })
        });
        result
    }

    fn satellite_teme_state(
        &self,
        satellite: &Satellite,
        time: Epoch,
        source: stkcraft_astro::LunisolarSource<'_>,
    ) -> Result<stkcraft_astro::State, ScenarioError> {
        let result: Result<stkcraft_astro::State, ScenarioError> = (|| {
            if satellite.body != BodyId::Earth {
                return Err(ScenarioError::InvalidValue(format!("{}: verified host GM is unavailable", satellite.name)));
            }
            let (model, hpop) = satellite.orbit_source.resolved_tle_model().ok_or_else(|| ScenarioError::NoState(satellite.name.clone()))?;
            let propagator = stkcraft_astro::Propagator::from_kind(model, hpop.map(HpopOptions::into_astro))?;
            let tle = satellite.orbit_source.tle().ok_or_else(|| ScenarioError::NoState(satellite.name.clone()))?;
            let tle_epoch = stkcraft_astro::tle_epoch_tai(tle)?;
            // The public scenario time is relative to its epoch; every TLE propagator,
            // including HPOP's force model, is anchored to the TLE reference instant.
            let tle_minutes = time.duration_since(tle_epoch)?.seconds_f64() / 60.0;
            if let stkcraft_astro::Propagator::Hpop(config) = &propagator
                && (config.drag || config.srp || config.third_body || stkcraft_astro::HpopConfig::EGM96_DEGREES.contains(&config.gravity_degree))
            {
                // Keep actionable rebind / prediction errors at the scenario boundary.
                let failed = std::cell::Cell::new(None);
                let at = |t| {
                    self.eop_at(t).map_err(|error| {
                        failed.set(Some(error));
                        stkcraft_frames::FrameError::InvalidEop("HPOP EOP unavailable")
                    })
                };
                return stkcraft_astro::propagate_hpop_from_sources(tle, config, tle_minutes, &self.rotation, &at, None, source)
                    .map_err(|error| failed.take().unwrap_or(ScenarioError::from(error)));
            }
            Ok(astro_propagate(tle, &propagator, tle_minutes)?)
        })();
        stkcraft_trace::function_result("scenario::Scenario::satellite_teme_state", || {
            stkcraft_trace::json!({
                "input":{"object_id":satellite.object_id,"epoch_tai":time.parts().ok(),
                    "model":satellite.orbit_source.tle_model().map(|(p,_)|p.as_str()),"ephemeris":source.name(),"rotation":self.rotation.model(),"eop_provided":self.eop.is_some()||self.daily.is_some()},
                "output":{"resolved":result.is_ok(),"frame":"teme","units":["km","km/TAI s"]},"error":result.is_err()
            })
        });
        result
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
    pub fn time_at(&self, minutes: f64) -> Result<Epoch, ScenarioError> {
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

    /// Replace file references on a copy before exchange. A receiver can reject
    /// a non-portable document by checking whether this changed any field.
    /// Validate before editing so a bad digest cannot become a path fragment.
    pub fn detach_source_paths(&mut self) -> Result<bool, ScenarioError> {
        let result = (|| {
            if self.satellites.len() > MAX_OBJECTS {
                return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
            }
            validate_gm_bindings(&self.gm_bindings)?;
            // A Rust caller may have edited public satellite fields since decoding.
            // Check the same cache budget before rewriting paths or reading any files.
            let mut identities = HashSet::new();
            for source in self.satellites.iter().filter_map(|s| s.orbit_source.oem()) {
                source.validate()?;
                identities.insert(source);
                if identities.len() > MAX_OEM_SOURCES {
                    return Err(ScenarioError::Corrupt("too many distinct OEM source identities".into()));
                }
            }
            let mut changed = false;
            for sat in &mut self.satellites {
                if let OrbitSource::Oem(source) = &mut sat.orbit_source {
                    let reference = format!("{}{}", OemSource::DETACHED_PREFIX, source.sha256);
                    changed |= source.path != reference;
                    source.path = reference;
                }
            }
            for binding in &mut self.gm_bindings {
                let reference = format!("{}{}", GmBinding::DETACHED_PREFIX, binding.sha256);
                changed |= binding.path != reference;
                binding.path = reference;
            }
            if changed {
                self.invalidate_state_sources();
            }
            Ok(changed)
        })();
        stkcraft_trace::function_result("scenario::Scenario::detach_source_paths", || {
            stkcraft_trace::json!({"input":{"satellites":self.satellites.len(),"gm_bindings":self.gm_bindings.len()},
                "output":{"changed":result.as_ref().ok()},"error":result.is_err()})
        });
        result
    }

    /// Serialise and validate the current .stkcraft JSON form before saving it.
    pub fn to_json_bytes(&self) -> Result<Vec<u8>, ScenarioError> {
        let result = (|| {
            if self.total_objects() > MAX_OBJECTS {
                return Err(ScenarioError::TooManyObjects { limit: MAX_OBJECTS });
            }
            validate_scenario_times(self.epoch, self.start, self.stop)?;
            validate_policy(&self.policy_id, self.policy_version)?;
            if self.daily.is_some() && self.eop.is_some() {
                return Err(ScenarioError::InvalidValue("conflicting EOP sources".into()));
            }
            if let Some(eop) = self.eop.as_ref() {
                eop.validate()?;
            }
            self.access.validate()?;
            validate_gm_bindings(&self.gm_bindings)?;
            validate_satellite_conventions(&self.satellites, &self.gm_bindings)?;
            let mut objects = Vec::with_capacity(self.total_objects());
            for satellite in &self.satellites {
                objects.push(ObjectFile {
                    object_id: satellite.object_id,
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
                    object_id: facility.object_id,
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
                    object_id: target.object_id,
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
            // A single index prevents a quadratic scan when validating a large sensor set.
            let index: HashMap<_, _> = self.objects().into_iter().map(|v| (v.id(), v)).collect();
            for sensor in &self.sensors {
                sensor.resolve_links(|id| index.get(&id).copied())?;
                objects.push(ObjectFile {
                    object_id: sensor.object_id,
                    kind: "sensor".to_string(),
                    name: sensor.name.clone(),
                    color: sensor.color,
                    parent_id: Some(sensor.parent_id),
                    fov: Some(fov_file(&sensor.fov)),
                    boresight: Some(boresight_file(sensor)),
                    ..ObjectFile::default()
                });
            }
            let file = ScenarioFile {
                schema_version: SCENARIO_SCHEMA_VERSION,
                last_object_id: self.last_object_id,
                name: self.name.clone(),
                epoch_tai: self.epoch.parts()?,
                start_tai: self.start.parts()?,
                stop_tai: self.stop.parts()?,
                policy_id: self.policy_id.clone(),
                policy_version: self.policy_version,
                central_body: self.central_body,
                display_frame: self.display_frame.as_str().to_string(),
                eop: self.eop.as_ref().map(|eop| EopFile::from_eop(eop.clone())),
                finals2000a: self.daily.clone(),
                earth_rotation: match self.rotation {
                    EarthRotation::Equinox => None,
                    EarthRotation::Iers2010(_) => Some(stkcraft_frames::CIO_MODEL.to_owned()),
                },
                display: self.display,
                access: self.access,
                timeline_views: self.timeline_views.clone(),
                constellations: self.constellations.clone(),
                chains: self.chains.clone(),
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
        })();
        stkcraft_trace::function_result("scenario::Scenario::to_json_bytes", || {
            stkcraft_trace::json!({
            "input":{"objects":self.total_objects(),"last_object_id":self.last_object_id,"views":self.timeline_views.len()},"output":{"schema_version":SCENARIO_SCHEMA_VERSION,"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()
            })
        });
        result
    }

    /// Parse only the current schema. Never infer new identities from an older project.
    /// The version probe records a safe class before any graph is installed.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, ScenarioError> {
        let (version, class, result) = Self::load_schema(bytes);
        stkcraft_trace::function_result("scenario::load_schema", || {
            stkcraft_trace::json!({
                "input": {"schema_version": version},
                "output": {"class": class, "central_body_naif_id": result.as_ref().ok().map(|scenario| scenario.central_body.body_id().naif_id())},
            })
        });
        stkcraft_trace::function_result("scenario::Scenario::from_json_bytes", || {
            stkcraft_trace::json!({
            "input":{"bytes":bytes.len()},"output":{"schema_version":result.as_ref().ok().map(|_|SCENARIO_SCHEMA_VERSION)},"error":result.is_err()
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
        if version != SCENARIO_SCHEMA_VERSION {
            return (Some(version), "unsupported", Err(ScenarioError::UnsupportedSchema(version)));
        }
        let file: ScenarioFile = match serde_json::from_slice(bytes) {
            Ok(file) => file,
            Err(err) => return (Some(version), "corrupt", Err(ScenarioError::Corrupt(err.to_string()))),
        };
        match Self::from_file(file) {
            Ok(scenario) => (Some(version), "current", Ok(scenario)),
            Err(error) => (Some(version), "invalid", Err(error)),
        }
    }

    fn from_file(file: ScenarioFile) -> Result<Self, ScenarioError> {
        let result = (|| {
            let display_frame = Frame::parse(&file.display_frame)?;
            let eop = match file.eop {
                Some(eop) => {
                    let eop = eop.to_eop();
                    eop.validate()?;
                    Some(eop)
                }
                None => None,
            };
            let mut scene = Self::from_parts(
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
                file.last_object_id,
                file.objects,
            )?;
            if let Some(d) = file.finals2000a {
                if scene.eop.is_some() || !is_canonical_source_digest(&d.sha256) {
                    return Err(ScenarioError::Corrupt("conflicting EOP sources or invalid finals2000A digest".into()));
                }
                scene.daily = Some(d);
            }
            if file.earth_rotation.is_some() {
                if scene.daily.is_none() {
                    return Err(ScenarioError::Corrupt("missing daily EOP binding for Earth rotation".into()));
                }
                scene.rotation = EarthRotation::Iers2010(None);
            }
            scene.restore_constellations(file.constellations)?;
            scene.restore_chains(file.chains)?;
            for view in file.timeline_views {
                if scene.timeline_views.iter().any(|v| v.name == view.name) {
                    return Err(ScenarioError::Corrupt("duplicate timeline view".into()));
                }
                scene.set_timeline_view(view)?;
            }
            Ok(scene)
        })();
        stkcraft_trace::function_result("scenario::Scenario::from_file", || {
            stkcraft_trace::json!({
            "input":{"schema_version":file.schema_version,"last_object_id":file.last_object_id},"output":{"objects":result.as_ref().ok().map(Scenario::total_objects),"views":result.as_ref().ok().map(|s|s.timeline_views.len())},"error":result.is_err()
            })
        });
        result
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
        last_object_id: u32,
        objects: Vec<ObjectFile>,
    ) -> Result<Self, ScenarioError> {
        let count = objects.len();
        let result = (|| {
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
            let mut satellites = Vec::new();
            let mut facilities = Vec::new();
            let mut targets = Vec::new();
            // Only live IDs are indexed. A hostile lastObjectId must never size an allocation.
            let mut names = HashSet::with_capacity(count);
            let mut ids = HashSet::with_capacity(count);
            for object in &objects {
                validate_object_name(&object.name)?;
                if !names.insert(object.name.as_str()) {
                    return Err(ScenarioError::DuplicateObject(object.name.clone()));
                }
                if object.object_id == 0 || object.object_id > last_object_id || !ids.insert(object.object_id) {
                    return Err(ScenarioError::Corrupt("invalid or duplicate objectId".into()));
                }
            }
            let mut pending_sensors = Vec::new();
            let mut oem_sources: HashSet<OemSource> = HashSet::new();
            for object in objects {
                match object.kind.as_str() {
                    "satellite" => {
                        reject_fields(&object, true, false, false, false)?;
                        reject_ground_extras(&object)?;
                        reject_sensor_extras(&object)?;
                        let body = parse_object_body(object.body.as_deref())?;
                        let orbit_source =
                            match object.orbit_source.ok_or_else(|| ScenarioError::Corrupt("satellite is missing orbitSource".into()))? {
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
                                    oem_sources.insert(oem.clone());
                                    if oem_sources.len() > MAX_OEM_SOURCES {
                                        return Err(ScenarioError::Corrupt("too many distinct OEM source identities".into()));
                                    }
                                    OrbitSource::Oem(oem)
                                }
                                _ => return Err(ScenarioError::Corrupt("TLE requires Earth host".into())),
                            };
                        satellites.push(Satellite { object_id: object.object_id, name: object.name, body, orbit_source, color: object.color });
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
                            object_id: object.object_id,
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
                            object_id: object.object_id,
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
                        pending_sensors.push(object);
                    }
                    other => return Err(ScenarioError::Corrupt(format!("unknown object kind {other}"))),
                }
            }
            validate_satellite_conventions(&satellites, &gm_bindings)?;
            // No sensor can reference another sensor. Resolve the pending rows against
            // terminals only so cycles and dangling IDs fail without recursion.
            let mut index = HashMap::with_capacity(count);
            index.extend(satellites.iter().map(|v| (v.object_id, ObjectRef::Satellite(v))));
            index.extend(facilities.iter().map(|v| (v.object_id, ObjectRef::Facility(v))));
            index.extend(targets.iter().map(|v| (v.object_id, ObjectRef::Target(v))));
            let mut sensors = Vec::with_capacity(pending_sensors.len());
            for object in pending_sensors {
                sensors.push(parse_sensor_fields(object, &index)?);
            }
            let scenario = Self {
                identity: ScenarioIdentity(Arc::new(())),
                object_scope: ObjectScope(ScenarioIdentity(Arc::new(()))),
                state_sources: None,
                last_object_id,
                name,
                epoch,
                start,
                stop,
                policy_id,
                policy_version,
                central_body,
                display_frame,
                eop,
                daily: None,
                daily_table: None,
                rotation: EarthRotation::Equinox,
                display,
                access,
                timeline_views: Vec::new(),
                constellations: Vec::new(),
                chains: Vec::new(),
                gm_bindings,
                satellites,
                facilities,
                targets,
                sensors,
            };
            Ok(scenario)
        })();
        stkcraft_trace::function_result("scenario::Scenario::from_parts", || {
            stkcraft_trace::json!({
                "input":{"objects":count,"last_object_id":last_object_id,"time_scale":"TAI","central_body_naif_id":central_body.body_id().naif_id()},
                "output":{"sensors":result.as_ref().ok().map(|s|s.sensors.len())},"error":result.is_err()
            })
        });
        result
    }

    /// Protect original data across project, report and raster writes. Checking
    /// just the output spelling would miss symlinks, hard links and renamed copies.
    /// Never follow paths supplied by the project to perform this check.
    pub fn check_oem_output(&self, path: &Path) -> Result<(), ScenarioError> {
        use sha2::{Digest, Sha256};
        let mut inspected = false;
        let sources = self.satellites.iter().filter_map(|s| s.orbit_source.oem());
        let result = (|| {
            if sources.clone().next().is_none() && self.gm_bindings.is_empty() && self.daily.is_none() {
                return Ok(());
            }
            let refused = || ScenarioError::InvalidValue("output would overwrite a referenced OEM source".into());
            let gm_refused = || ScenarioError::InvalidValue("output would overwrite a bound PCK source".into());
            let target = match fs::canonicalize(path) {
                Ok(target) => target,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(e.into()),
            };
            if sources.clone().any(|s| Path::new(&s.path) == target) {
                return Err(refused());
            }
            if self.gm_bindings.iter().any(|b| Path::new(&b.path) == target) {
                return Err(gm_refused());
            }
            let metadata = target.metadata()?;
            if !metadata.is_file() {
                return Err(ScenarioError::InvalidValue("output must be a regular file".into()));
            }
            // Only hash the requested output if it can be a pinned OEM, EOP or
            // text PCK copy. Never open an untrusted binding to check aliases.
            const MAX_OEM_BYTES: u64 = 8 * 1024 * 1024;
            const MAX_PCK_BYTES: u64 = 16 * 1024 * 1024;
            let limit = if self.gm_bindings.is_empty() { MAX_OEM_BYTES } else { MAX_PCK_BYTES };
            if metadata.len() <= limit {
                inspected = true;
                let mut input = File::open(target)?.take(limit + 1);
                let mut hash = Sha256::new();
                let mut buffer = [0u8; 8192];
                loop {
                    let n = input.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    hash.update(buffer.get(..n).ok_or_else(refused)?);
                }
                let digest = format!("{:x}", hash.finalize());
                if stkcraft_frames::CIO_TABLES.iter().any(|(_, expected)| *expected == digest) {
                    return Err(ScenarioError::InvalidValue("output would overwrite an IERS rotation source".into()));
                }
                if self.daily.as_ref().is_some_and(|d| d.sha256 == digest) {
                    return Err(ScenarioError::InvalidValue("output would overwrite a daily EOP source".into()));
                }
                if sources.clone().any(|s| s.sha256 == digest) {
                    return Err(refused());
                }
                if self.gm_bindings.iter().any(|b| b.sha256.eq_ignore_ascii_case(&digest)) {
                    return Err(gm_refused());
                }
            }
            Ok(())
        })();
        stkcraft_trace::function_result("scenario::Scenario::check_oem_output", || {
            stkcraft_trace::json!({
                "input":{"path_bytes":path.as_os_str().len(),"oem_satellites":sources.count(),"daily_eop":self.daily.is_some(),"gm_bindings":self.gm_bindings.len()},
                "output":{"checked_digest":inspected,"allowed":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    /// Save atomically: write a sibling temporary file, fsync, then rename over path.
    pub fn save_to_path(&self, path: &Path) -> Result<u64, ScenarioError> {
        let result: Result<u64, ScenarioError> = (|| {
            validate_scenario_path(path)?;
            self.check_oem_output(path)?;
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
        })();
        stkcraft_trace::function_result("scenario::Scenario::save_to_path", || {
            stkcraft_trace::json!({
                "input":{"path_bytes":path.as_os_str().len(),"objects":self.total_objects()},
                "output":{"bytes":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result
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
    let unexpected_parent = !sensor && object.parent_id.is_some();
    let unexpected_body = sensor && object.body.is_some();
    let invalid = unexpected_ground || unexpected_tle || unexpected_parent || unexpected_body;
    stkcraft_trace::function_result("scenario::reject_fields", || {
        stkcraft_trace::json!({
            "input":{"object_id":object.object_id,"sensor":sensor,"satellite":satellite,"ground":ground,"target":target},
            "output":{"valid":!invalid},"error":invalid
        })
    });
    if invalid { Err(ScenarioError::Corrupt(format!("unexpected field for object {}", object.name))) } else { Ok(()) }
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

fn boresight_file(sensor: &Sensor) -> BoresightFile {
    let result = match &sensor.boresight {
        Boresight::Fixed { az_deg, el_deg } => {
            BoresightFile { mode: "fixed".into(), az_deg: Some(*az_deg), el_deg: Some(*el_deg), ..BoresightFile::default() }
        }
        Boresight::NadirEci | Boresight::NadirEcf => BoresightFile { mode: sensor.boresight.mode().into(), ..BoresightFile::default() },
        Boresight::Tracking { .. } => BoresightFile { mode: "tracking".into(), target_id: sensor.target_id, ..BoresightFile::default() },
    };
    stkcraft_trace::function_result("scenario::boresight_file", || {
        stkcraft_trace::json!({
            "input":{"object_id":sensor.object_id,"mode":sensor.boresight.mode()},
            "output":{"target_id":result.target_id,"fixed_angles_deg":result.az_deg.is_some()&&result.el_deg.is_some()}
        })
    });
    result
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
    let result = (|| {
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
        let m0 = stkcraft_mathlib::formulas::orbit::true_to_mean(e, true_anomaly)
            .ok_or_else(|| ScenarioError::InvalidValue("unresolved elliptic anomaly at epoch".into()))?;
        let mean = mean_motion.mul_add(elapsed_seconds, m0);
        let [x, y, z, vx, vy, vz] = stkcraft_mathlib::formulas::orbit::elements_to_state(
            a,
            e,
            elements.inclination_deg.to_radians(),
            elements.raan_deg.to_radians(),
            elements.arg_perigee_deg.to_radians(),
            mean,
            mu,
        )
        .ok_or_else(|| ScenarioError::InvalidValue("invalid or unresolved elliptic state".into()))?;
        Ok((Vec3::new(x, y, z), Vec3::new(vx, vy, vz)))
    })();
    stkcraft_trace::function_result("scenario::orbital_elements_state", || {
        stkcraft_trace::json!({
            "input":{"formula":"orbit.twobody.elements","frame":elements.frame,"convention":elements.dynamical_convention,
            "epoch_tai":elements.epoch_tai,"elapsed_seconds":elapsed_seconds,"mu_km3_s2":mu,"a_km":elements.semi_major_axis_km,
            "e":elements.eccentricity,"inclination_deg":elements.inclination_deg,"node_deg":elements.raan_deg,
            "periapsis_deg":elements.arg_perigee_deg,"true_anomaly_deg":elements.true_anomaly_deg},
            "output":result.as_ref().ok().map(|(p,v)|stkcraft_trace::json!({"position_km":[p.x,p.y,p.z],"velocity_km_s":[v.x,v.y,v.z]})),
            "error":result.is_err()
        })
    });
    result
}
fn parse_sensor_fields(object: ObjectFile, index: &HashMap<u32, ObjectRef<'_>>) -> Result<Sensor, ScenarioError> {
    let object_id = object.object_id;
    let parent = object.parent_id;
    let target = object.boresight.as_ref().and_then(|b| b.target_id);
    let result = (|| {
        let parent_id = parent.ok_or_else(|| ScenarioError::Corrupt("sensor is missing parentId".into()))?;
        let host = index.get(&parent_id).ok_or_else(|| ScenarioError::InvalidParent(parent_id.to_string()))?;
        let fov = fov_from_file(object.fov.as_ref().ok_or_else(|| ScenarioError::Corrupt("sensor is missing fov".into()))?)?;
        let pointing = object.boresight.as_ref().ok_or_else(|| ScenarioError::Corrupt("sensor is missing boresight".into()))?;
        let boresight = boresight_from_file(pointing, index)?;
        validate_fov(&fov)?;
        validate_boresight(&boresight)?;
        let sensor = Sensor::new(object_id, object.name, host.name().to_owned(), (parent_id, target), fov, boresight, object.color);
        sensor.resolve_links(|id| index.get(&id).copied())?;
        Ok::<_, ScenarioError>(sensor)
    })();
    stkcraft_trace::function_result("scenario::parse_sensor_fields", || {
        stkcraft_trace::json!({
            "input":{"object_id":object_id,"parent_id":parent,"target_id":target},
            "output":{"loaded":result.is_ok()},"error":result.is_err()
        })
    });
    result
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

fn boresight_from_file(file: &BoresightFile, index: &HashMap<u32, ObjectRef<'_>>) -> Result<Boresight, ScenarioError> {
    let result = (|| match file.mode.to_ascii_lowercase().as_str() {
        "fixed" => {
            if file.target_id.is_some() {
                return Err(ScenarioError::Corrupt("fixed boresight must not carry targetId".to_string()));
            }
            let az_deg = file.az_deg.ok_or_else(|| ScenarioError::Corrupt("fixed boresight is missing azDeg".to_string()))?;
            let el_deg = file.el_deg.ok_or_else(|| ScenarioError::Corrupt("fixed boresight is missing elDeg".to_string()))?;
            Ok(Boresight::Fixed { az_deg, el_deg })
        }
        "tracking" => {
            if file.az_deg.is_some() || file.el_deg.is_some() {
                return Err(ScenarioError::Corrupt("tracking boresight must not carry azDeg/elDeg".to_string()));
            }
            let id = file.target_id.ok_or_else(|| ScenarioError::Corrupt("tracking boresight is missing targetId".into()))?;
            let target = index.get(&id).ok_or_else(|| ScenarioError::UnknownObject(id.to_string()))?.name().to_owned();
            Ok(Boresight::Tracking { target })
        }
        mode @ ("nadireci" | "nadirecf") => {
            if file.az_deg.is_some() || file.el_deg.is_some() || file.target_id.is_some() {
                return Err(ScenarioError::Corrupt("nadir cannot carry targetId or azDeg/elDeg".into()));
            }
            Ok(if mode == "nadireci" { Boresight::NadirEci } else { Boresight::NadirEcf })
        }
        other => Err(ScenarioError::Corrupt(format!("unknown boresight mode {other}"))),
    })();
    stkcraft_trace::function_result("scenario::boresight_from_file", || {
        stkcraft_trace::json!({
            "input":{"target_id":file.target_id,"has_az_deg":file.az_deg.is_some(),"has_el_deg":file.el_deg.is_some()},
            "output":{"mode":result.as_ref().ok().map(Boresight::mode)},"error":result.is_err()
        })
    });
    result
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
    let result = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .and_then(|file| {
            // Close the native handle on both paths before renaming or removing the file.
            let written = {
                let mut file = file;
                file.write_all(bytes).and_then(|()| file.sync_all())
            };
            let committed = written.and_then(|()| commit_scenario_file(temp, path, |from, to| fs::rename(from, to)));
            if committed.is_err() {
                let _ = fs::remove_file(temp);
            }
            committed
        })
        .map_err(ScenarioError::Io);
    stkcraft_trace::function_result(
        "scenario::write_scenario_bytes",
        || stkcraft_trace::json!({"input":{"bytes":bytes.len()},"output":{"committed":result.is_ok()},"error":result.is_err()}),
    );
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
        for version in 1..SCENARIO_SCHEMA_VERSION {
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
    fn elliptic_epoch_quadrature_recovers_the_semilatus_rectum() {
        // At true anomaly ±π/2, x=0 and |y|=p for every elliptic orbit.
        for e in [0.999_999_9, 1. - 2.0_f64.powi(-42), 1.0 - f64::EPSILON / 2.] {
            let p = 2.0 * stkcraft_math::WGS84_A_KM;
            for direction in [-1., 1.] {
                let elements = super::OrbitElements {
                    dynamical_convention: super::DynamicalConvention::GeocentricTtScaled,
                    epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
                    frame: super::ElementFrame::Icrf,
                    semi_major_axis_km: p / ((1. - e) * (1. + e)),
                    eccentricity: e,
                    inclination_deg: 0.,
                    raan_deg: 0.,
                    arg_perigee_deg: 0.,
                    true_anomaly_deg: direction * 90.,
                };
                let (pos, vel) = super::orbital_elements_state(&elements, stkcraft_math::WGS84_MU_KM3_S2, 0.).unwrap();
                let v = (stkcraft_math::WGS84_MU_KM3_S2 / p).sqrt();
                assert!(pos.x.abs() < 1e-12 * p && (pos.y - direction * p).abs() < 1e-12 * p, "{pos:?}");
                assert!((vel.x + direction * v).abs() < 1e-12 * v && (vel.y - e * v).abs() < 1e-12 * v, "{vel:?}");
            }
        }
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
        assert!(text.contains("\"schemaVersion\":14"));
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
        let unsupported = text.replace("\"schemaVersion\":14", "\"schemaVersion\":99");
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
        let mut missing_parent: serde_json::Value = serde_json::from_str(&text).unwrap();
        let sensor = missing_parent["objects"].as_array_mut().unwrap().iter_mut().find(|row| row["kind"] == "sensor").unwrap();
        sensor["parentId"] = u32::MAX.into();
        assert!(matches!(Scenario::from_json_bytes(&serde_json::to_vec(&missing_parent).unwrap()), Err(ScenarioError::InvalidParent(_))));

        let bad_lat = text.replace("\"latDeg\":10.0", "\"latDeg\":100.0");
        assert!(matches!(Scenario::from_json_bytes(bad_lat.as_bytes()), Err(ScenarioError::InvalidValue(_))));

        let bad_policy = text.replace("\"policyVersion\":1", "\"policyVersion\":0");
        assert!(matches!(Scenario::from_json_bytes(bad_policy.as_bytes()), Err(ScenarioError::Corrupt(_))));
    }

    #[test]
    fn staging_reports_success_and_failed_replacement_without_exposing_paths() {
        #[derive(Default)]
        struct Writes(std::sync::Mutex<Vec<stkcraft_trace::Value>>);
        impl stkcraft_trace::Sink for Writes {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _: &'static str, record: stkcraft_trace::Value) {
                if record["function"] == "scenario::write_scenario_bytes" {
                    self.0.lock().unwrap().push(record);
                }
            }
        }
        let dir = temp_dir();
        let temp = dir.join("private.tmp");
        let saved = dir.join("private.stkcraft");
        let bytes = Scenario::sample().to_json_bytes().unwrap();
        let sink = std::sync::Arc::new(Writes::default());
        let guard = stkcraft_trace::install(sink.clone());
        write_scenario_bytes(&temp, &saved, &bytes).unwrap();
        assert!(write_scenario_bytes(&temp, &dir, &bytes).is_err());
        drop(guard);
        assert!(!temp.exists());
        assert_eq!(fs::read(&saved).unwrap(), bytes);
        fs::remove_file(saved).unwrap();
        fs::remove_dir(dir).unwrap();
        let rows = sink.0.lock().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["input"]["bytes"], bytes.len());
        assert_eq!(rows[0]["output"]["committed"], true);
        assert_eq!(rows[1]["error"], true);
        assert!(rows.iter().all(|r| !r.to_string().contains("private")));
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
    fn orbit_summary_does_not_fabricate_a_period_or_axis() {
        let mut scenario = Scenario::sample();
        let sat = scenario.satellites.first_mut().unwrap();
        let summary = sat.orbit_summary().unwrap();
        let OrbitSource::Tle { tle, .. } = &mut sat.orbit_source else { panic!("sample needs TLE") };
        assert_eq!(summary.period_minutes, tle.period_minutes());
        assert_eq!(summary.semi_major_axis_km, tle.semi_major_axis_km());
        tle.mean_motion_rev_day = 0.;
        assert!(sat.orbit_summary().is_none());
    }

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
            if !matches!(propagator, Propagator::J2 | Propagator::J4) {
                assert_eq!(teme.velocity, reference.velocity_km_s);
            }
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
        assert_eq!(body_slug(BodyId::Titan), "titan");
        for bad in ["", "earth2", "phoebe", "amalthea"] {
            assert_eq!(CentralBody::parse(bad), None, "{bad}");
        }
        drop(guard);
        assert_eq!(CentralBody::ALL.len(), 32);
        assert_eq!(CentralBody::ALL[..3].iter().map(|body| body.body_id().naif_id()).collect::<Vec<_>>(), [399, 10, 301], "Earth, Sun, Moon first");
        for body in BodyId::ALL {
            let matches: Vec<_> = CentralBody::ALL.into_iter().filter(|central| central.body_id() == body).collect();
            assert_eq!(matches.len(), 1, "{body:?} is a display central body exactly once");
            assert_eq!(matches[0], CentralBody::from_body_id(body));
            assert_eq!(matches[0].as_str(), body_slug(body));
            assert_eq!(serde_json::to_value(matches[0]).unwrap(), serde_json::json!(body_slug(body)), "project-file name of {body:?}");
        }
        let records = sink.0.lock().unwrap();
        let slug = records.iter().find(|record| record["function"] == "scenario::body_slug").unwrap();
        assert_eq!(slug["input"]["naif_id"], 606);
        assert_eq!(slug["output"]["catalog_id"], "titan");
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
    fn surface_contract_has_no_host_round_trip_or_spurious_velocity() {
        let mut scene = Scenario::sample();
        scene.add_facility_on_body("Site", BodyId::Mars, 47., -117., 0.5, None).unwrap();
        scene.add_sensor("Mount", "Site", 20., 0., 90., None).unwrap();
        scene.add_target_on_body("Mark", BodyId::Mars, 47., -117., 0.5, None).unwrap();
        let (_, fixed) = scene.surface_body_fixed("Site").unwrap().unwrap();
        for name in ["Site", "Mount", "Mark"] {
            for minutes in [-60., 0., 7., 900.] {
                let state = scene.object_state_body_fixed(name, minutes).unwrap();
                assert_eq!(state.velocity, Vec3::ZERO);
                assert_eq!(state.position, fixed);
                assert_eq!(state.identity.origin, StateOrigin::BodyFixed(BodyId::Mars));
                assert_eq!(state.identity.epoch_tai, scene.time_at(minutes).unwrap());
            }
        }
    }

    #[test]
    fn surface_contract_refuses_mutated_sites_before_inertial_rotation() {
        let mut scene = Scenario::sample();
        scene.add_facility_on_body("Site", BodyId::Mars, 41., 5., 1., None).unwrap();
        scene.add_sensor("Mount", "Site", 20., 0., 90., None).unwrap();
        scene.add_target_on_body("Mark", BodyId::Mars, 41., 5., 1., None).unwrap();
        scene.facilities.last_mut().unwrap().lat_deg = 91.;
        scene.targets.last_mut().unwrap().lon_deg = 181.;
        for name in ["Site", "Mount", "Mark"] {
            assert!(scene.surface_body_fixed(name).is_err());
            assert!(scene.object_state(name, Frame::Icrf, 0.).is_err(), "{name}");
            assert!(scene.object_state_body_fixed(name, 0.).is_err());
        }
    }

    #[test]
    fn non_earth_sites_follow_the_reference_ellipsoid() {
        let equator = Scenario::surface_offset(BodyId::Saturn, 0.0, 0.0, 0.0).unwrap();
        let north = Scenario::surface_offset(BodyId::Saturn, 90.0, 0.0, 0.0).unwrap();
        assert!((equator.x - 60_268.0).abs() < 1e-9);
        assert!((north.z - 54_364.0).abs() < 1e-9);
        let elevated = Scenario::surface_offset(BodyId::Saturn, 90.0, 0.0, 0.5).unwrap();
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
    fn mission_identity_rejects_reused_ids_changed_model_and_stale_eop() {
        let mut scene = Scenario::sample();
        let name = scene.satellites[0].name.clone();
        let state = scene.object_state(&name, Frame::Icrf, 0.0).unwrap();
        let resolve = |scene: &Scenario| resolve_for_body(scene, &|_, _, _| Ok(state.clone()), &name, Frame::Icrf, 0.0, BodyId::Earth);
        assert!(resolve(&scene).is_ok());
        assert!(resolve(&scene.clone()).unwrap_err().to_string().contains("wrong scenario"));
        scene.eop = Some(Eop::default());
        assert!(resolve(&scene).unwrap_err().to_string().contains("wrong source"));
        scene.eop = None;
        let OrbitSource::Tle { propagator, .. } = &mut scene.satellites[0].orbit_source else { panic!("sample satellite") };
        *propagator = Propagator::J2;
        assert!(resolve(&scene).unwrap_err().to_string().contains("wrong source"));
        let OrbitSource::Tle { propagator, tle, .. } = &mut scene.satellites[0].orbit_source else { panic!("sample satellite") };
        *propagator = Propagator::Sgp4;
        tle.bstar += 1e-8;
        assert!(resolve(&scene).unwrap_err().to_string().contains("wrong source"));
        assert!(scene.state_identity(&name, f64::NAN).is_err());
    }

    #[test]
    fn sensor_inherits_host_state_and_unsupported_frames_report() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("FAC", 0.0, 0.0, 0.0, None).unwrap();
        scenario.add_sensor("SENSOR", "FAC", 10.0, 0.0, 0.0, None).unwrap();
        let sensor = scenario.object_state("SENSOR", Frame::Icrf, 0.0).unwrap();
        let facility = scenario.object_state("FAC", Frame::Icrf, 0.0).unwrap();
        assert_ne!(sensor.identity.object_id, facility.identity.object_id);
        assert_eq!(sensor.identity.position_source_id, facility.identity.object_id);
        assert_eq!(sensor.position, facility.position);
        assert_eq!(sensor.velocity, facility.velocity);
        assert_eq!(sensor.frame, facility.frame);
        assert_eq!(sensor.parent_body, facility.parent_body);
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
        assert!(text.contains("\"schemaVersion\":14"));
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
    fn mission_foundation_tracking_requires_a_distinct_object() {
        let mut scenario = scenario_with_all();
        let before = scenario.to_json_bytes().unwrap();
        for parent in ["STATION", "ISS (ZARYA)"] {
            let pointing = Boresight::Tracking { target: parent.to_owned() };
            assert!(scenario.add_sensor_with_fov("SELF", parent, SensorFov::Cone { half_angle_deg: 10.0 }, pointing, None).is_err());
        }
        assert_eq!(scenario.to_json_bytes().unwrap(), before);
    }

    #[test]
    fn mission_foundation_load_checks_links_independently_of_file_order() {
        use serde_json::{Value, json};
        let scenario = scenario_with_all();
        let before = scenario.to_json_bytes().unwrap();
        let mut file: Value = serde_json::from_slice(&before).unwrap();
        file["objects"].as_array_mut().unwrap().reverse();
        let valid = Scenario::from_json_bytes(&serde_json::to_vec(&file).unwrap()).unwrap();
        assert_eq!(valid.object("RECT").unwrap().parent(), Some("STATION"));
        for (parent, target) in [
            ("STATION", "STATION"),
            ("STATION", "CONE"),
            ("STATION", "absent"),
            ("RECT", "TARGET-1"),
            ("TARGET-1", "STATION"),
            ("absent", "TARGET-1"),
        ] {
            let mut bad = file.clone();
            let item = bad["objects"].as_array_mut().unwrap().iter_mut().find(|o| o["name"] == "RECT").unwrap();
            let id = |label| valid.object(label).map(ObjectRef::id).unwrap_or(u32::MAX);
            item["parentId"] = json!(id(parent));
            item["boresight"]["targetId"] = json!(id(target));
            let bytes = serde_json::to_vec(&bad).unwrap();
            assert!(Scenario::from_json_bytes(&bytes).is_err(), "{parent} -> {target}");
        }
        let objects = file["objects"].as_array_mut().unwrap();
        objects.push(objects.first().unwrap().clone());
        assert!(matches!(Scenario::from_json_bytes(&serde_json::to_vec(&file).unwrap()), Err(ScenarioError::DuplicateObject(_))));
    }

    #[test]
    fn fov_and_boresight_round_trip() {
        let scenario = scenario_with_all();
        let bytes = scenario.to_json_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("\"schemaVersion\":14"));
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
        assert!(text.contains("\"schemaVersion\":14"));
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
                let expected = Scenario::surface_offset(BodyId::Mars, lat, lon, height).unwrap();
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
        assert!(text.contains("\"schemaVersion\":14"));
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
        let expected_base = Scenario::surface_offset(BodyId::Mars, 10.0, 20.0, 0.5).unwrap();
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

    #[test]
    fn mission_foundation_traces_success_and_refusal_without_object_text() {
        let mut scenario = Scenario::sample();
        let station = "PRIVATE-STATION";
        let aim = "PRIVATE-TARGET";
        scenario.add_facility(station, 0.0, 0.0, 0.0, None).unwrap();
        scenario.add_target(aim, 1.0, 2.0, 0.0, None).unwrap();
        let tracking = |name: &str| Boresight::Tracking { target: name.to_owned() };
        let cone = SensorFov::Cone { half_angle_deg: 10.0 };
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert!(scenario.add_sensor_with_fov("PRIVATE-BAD", station, cone.clone(), tracking(station), None).is_err());
        scenario.add_sensor("PRIVATE-S", station, 10.0, 0.0, 90.0, None).unwrap();
        scenario.set_sensor("PRIVATE-S", cone.clone(), tracking(aim)).unwrap();
        assert!(scenario.set_sensor("PRIVATE-S", cone, tracking(station)).is_err());
        let valid = scenario.to_json_bytes().unwrap();
        let mut invalid: Value = serde_json::from_slice(&valid).unwrap();
        let sensor = invalid["objects"].as_array_mut().unwrap().last_mut().unwrap();
        sensor["boresight"]["targetId"] = sensor["parentId"].clone();
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&invalid).unwrap()).is_err());
        drop(guard);
        let records = sink.0.lock().unwrap();
        for function in [
            "scenario::Scenario::sensor_links",
            "scenario::Scenario::set_sensor",
            "scenario::Scenario::add_sensor_with_fov",
            "scenario::Scenario::from_parts",
        ] {
            for failed in [false, true] {
                assert!(records.iter().any(|r| r["function"] == function && r["error"] == failed), "{function} failed={failed}");
            }
        }
        assert!(records.iter().any(|r| r["function"] == "scenario::checked_sensor_links" && r["error"] == "tracking_parent"));
        assert!(records.iter().any(|r| r["function"] == "scenario::checked_sensor_links" && r["output"]["target"] == "target"));
        assert!(records.iter().all(|r| !r.to_string().contains("PRIVATE-")));
    }

    #[test]
    fn subpoint_contract_rejects_unrepresentable_epochs_and_invalid_public_sites() {
        let mut scenario = Scenario::sample();
        let station = "PRIVATE-AXIS";
        scenario.add_facility(station, 90., 90., 0., None).unwrap();
        scenario.add_target("PRIVATE-AIM", 0., 0., 0., None).unwrap();
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert_eq!(scenario.object_subpoint(station, 0.).unwrap(), (90., 90., 0.));
        for minutes in [f64::NAN, f64::INFINITY, f64::MAX] {
            assert!(scenario.object_subpoint(station, minutes).is_err());
            assert!(scenario.object_subpoint("PRIVATE-AIM", minutes).is_err());
        }
        assert!(scenario.surface_body_fixed(station).unwrap().unwrap().1.z.is_finite());
        assert!(scenario.surface_state_body_fixed(station, 0.).unwrap().is_some());
        scenario.facilities.iter_mut().find(|f| f.name == station).unwrap().lat_deg = 180.;
        assert!(scenario.object_subpoint(station, 0.).is_err());
        assert!(scenario.surface_body_fixed(station).is_err());
        assert!(scenario.surface_state_body_fixed(station, 0.).is_err());
        scenario.targets.iter_mut().find(|t| t.name == "PRIVATE-AIM").unwrap().height_km = f64::NAN;
        assert!(scenario.object_subpoint("PRIVATE-AIM", 0.).is_err());
        drop(guard);
        let rows = sink.0.lock().unwrap();
        for name in [
            "scenario::Scenario::object_subpoint",
            "scenario::Scenario::surface_body_fixed_untraced",
            "scenario::Scenario::surface_offset",
            "scenario::Scenario::surface_state_body_fixed",
        ] {
            for failed in [false, true] {
                assert!(rows.iter().any(|v| v["function"] == name && v["error"] == failed), "{name} failed={failed}");
            }
        }
        assert!(!rows.iter().any(|v| v.to_string().contains("PRIVATE-")));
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
mod schema_14_tests {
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
    fn persistent_object_identity_survives_reordering_rename_and_reuse() {
        let mut scene = Scenario::sample();
        let (host, aim) = (scene.satellites[0].name.clone(), scene.satellites[1].name.clone());
        scene
            .add_sensor_with_fov("Track", &host, SensorFov::Cone { half_angle_deg: 10.0 }, Boresight::Tracking { target: aim.clone() }, None)
            .unwrap();
        let mut wire: serde_json::Value = serde_json::from_slice(&scene.to_json_bytes().unwrap()).unwrap();
        let objects = wire["objects"].as_array_mut().unwrap();
        let host_id = objects[0]["objectId"].as_u64().unwrap();
        let target_id = objects[1]["objectId"].as_u64().unwrap();
        let sensor_id = objects[2]["objectId"].as_u64().unwrap();
        assert!(0 < host_id && host_id < target_id && target_id < sensor_id);
        assert_eq!(objects[2]["parentId"], host_id);
        assert_eq!(objects[2]["boresight"]["targetId"], target_id);
        assert!(objects[2].get("parent").is_none() && objects[2]["boresight"].get("target").is_none());
        objects[0]["name"] = "Renamed".into();
        objects[1]["name"] = host.clone().into();
        objects.reverse();
        let mut scene = Scenario::from_json_bytes(&serde_json::to_vec(&wire).unwrap()).unwrap();
        assert_eq!(scene.sensors[0].parent, "Renamed");
        assert_eq!(scene.sensors[0].boresight.target(), Some(host.as_str()));
        scene.rename_object("Renamed", &aim).unwrap();
        assert_eq!(scene.sensors[0].parent, aim);
        assert_eq!(scene.remove_object(&host).unwrap().len(), 2);
        let deleted = scene.to_json_bytes().unwrap();
        let mut restored = Scenario::from_json_bytes(&deleted).unwrap();
        let tle = restored.satellites[0].orbit_source.tle().unwrap().clone();
        restored.add_satellite(&host, &tle.line1, &tle.line2, None).unwrap();
        let after: serde_json::Value = serde_json::from_slice(&restored.to_json_bytes().unwrap()).unwrap();
        assert!(after["objects"][1]["objectId"].as_u64().unwrap() > sensor_id);
        assert_eq!(after["objects"][1]["objectId"], after["lastObjectId"]);
        assert_eq!(after["objects"][0]["objectId"], host_id);
        assert!(restored.sensors.is_empty());
    }

    #[test]
    fn persistent_object_identity_refuses_damaged_files_and_exhaustion() {
        let scene = Scenario::sample();
        let original: serde_json::Value = serde_json::from_slice(&scene.to_json_bytes().unwrap()).unwrap();
        for id in [serde_json::Value::Null, 0.into(), 1.into(), 3.into(), (-1).into(), 1.5.into(), (u64::from(u32::MAX) + 1).into()] {
            let mut bad = original.clone();
            bad["objects"][1]["objectId"] = id;
            assert!(Scenario::from_json_bytes(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
        let mut exhausted = original;
        exhausted["lastObjectId"] = u32::MAX.into();
        let mut scene = Scenario::from_json_bytes(&serde_json::to_vec(&exhausted).unwrap()).unwrap();
        let before = scene.to_json_bytes().unwrap();
        assert!(scene.add_sensor("No IDs left", "ISS (ZARYA)", 10.0, 0.0, 0.0, None).is_err());
        assert_eq!(scene.to_json_bytes().unwrap(), before);
    }

    #[test]
    fn persistent_object_identity_rejects_shadowed_labels_in_public_fields() {
        let mut scene = Scenario::sample();
        let first = scene.satellites[0].name.clone();
        let second = scene.satellites[1].name.clone();
        scene.add_sensor("Track", &second, 10.0, 0.0, 0.0, None).unwrap();
        assert!(scene.bound_sensor_links(&scene.sensors[0]).is_ok());
        scene.satellites[0].name = second;
        assert!(scene.bound_sensor_links(&scene.sensors[0]).is_err());
        scene.satellites[0].name = first;
        assert!(scene.bound_sensor_links(&scene.sensors[0]).is_ok());
    }

    #[test]
    fn persistent_object_identity_diagnostics_omit_site_coordinates() {
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let mut scene = Scenario::sample();
        let gps = scene.satellites[1].name.clone();
        scene.add_facility("PRIVATE-SITE", 35.426, -116.890, 1.0, None).unwrap();
        assert!(scene.add_facility("PRIVATE-SITE", 35.426, -116.890, 1.0, None).is_err());
        scene
            .add_sensor_with_fov(
                "PRIVATE-SENSOR",
                "PRIVATE-SITE",
                SensorFov::Cone { half_angle_deg: 45.0 },
                Boresight::Tracking { target: gps },
                None,
            )
            .unwrap();
        let original = scene.to_json_bytes().unwrap();
        let loaded = Scenario::from_json_bytes(&original).unwrap();
        let state = loaded.object_state("PRIVATE-SENSOR", Frame::Icrf, 0.0).unwrap();
        let position = loaded.position_in_frame_in_origin("PRIVATE-SENSOR", Frame::Icrf, 0.0, Origin::Geocentric).unwrap();
        assert_eq!(state.position, position);
        scene.sensors[0].parent = "PRIVATE-UNBOUND".into();
        assert!(scene.to_json_bytes().is_err());
        assert!(scene.object_state("PRIVATE-SENSOR", Frame::Icrf, 0.0).is_err());
        // Identity resolution now rejects this before the lower position path.
        assert!(scene.position_in_frame_in_origin("PRIVATE-SENSOR", Frame::Icrf, 0.0, Origin::Geocentric).is_err());
        drop(guard);
        let records = sink.0.lock().unwrap();
        for name in ["add_facility", "to_json_bytes", "position_in_frame_in_origin", "bound_sensor_links", "state_identity", "object_state_in_origin"]
        {
            for failed in [true, false] {
                assert!(
                    records.iter().any(|r| r["function"] == format!("scenario::Scenario::{name}") && r["error"] == failed),
                    "{name} error {failed}"
                );
            }
        }
        let text = serde_json::to_string(&*records).unwrap();
        // Frame transforms have their own numerical trace contract. The scenario
        // layer must not add a second positional log linked to object IDs.
        for record in records.iter().filter(|r| r["function"].as_str().is_some_and(|name| name.starts_with("scenario::"))) {
            assert!(!record.to_string().contains("position_km"));
        }
        for key in ["PRIVATE-", "35.426", "-116.89"] {
            assert!(!text.contains(key), "unexpected site detail: {key}");
        }
    }

    #[test]
    fn persistent_object_identity_never_rebinds_or_saves_a_stale_label() {
        let mut scene = Scenario::sample();
        let (host, aim) = (scene.satellites[0].name.clone(), scene.satellites[1].name.clone());
        scene.add_sensor("Track", &host, 10.0, 0.0, 0.0, None).unwrap();
        scene.sensors[0].parent = aim;
        assert!(scene.object_state("Track", Frame::Icrf, 0.0).is_err());
        assert!(scene.to_json_bytes().is_err());
    }

    #[test]
    fn every_typed_body_round_trips_as_a_schema_14_central_body() {
        for body in CentralBody::ALL {
            let mut scenario = Scenario::sample();
            scenario.central_body = body;
            let bytes = scenario.to_json_bytes().unwrap();
            let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(saved["schemaVersion"], 14);
            assert_eq!(saved["centralBody"], body.as_str());
            assert_eq!(Scenario::from_json_bytes(&bytes).unwrap().central_body, body);
        }
    }

    #[test]
    fn version_probe_rejects_all_legacy_and_future_schemas_before_reading_objects() {
        let fixtures =
            [document(11, "moon"), document(12, "mars"), document(13, "earth"), document(15, "earth"), document(14, "phoebe"), document(14, "mars")];
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        for (expected, bytes) in [11, 12, 13, 15].into_iter().zip(&fixtures) {
            assert!(matches!(Scenario::from_json_bytes(bytes),Err(ScenarioError::UnsupportedSchema(v)) if v==expected));
        }
        assert!(matches!(Scenario::from_json_bytes(&fixtures[4]), Err(ScenarioError::Corrupt(_))));
        assert_eq!(Scenario::from_json_bytes(&fixtures[5]).unwrap().central_body, CentralBody::Mars);
        drop(guard);
        let records: Vec<_> = sink.0.lock().unwrap().iter().filter(|record| record["function"] == "scenario::load_schema").cloned().collect();
        let classes: Vec<&str> = records.iter().map(|record| record["output"]["class"].as_str().unwrap()).collect();
        assert_eq!(classes, ["unsupported", "unsupported", "unsupported", "unsupported", "corrupt", "current"]);
        let versions: Vec<u64> = records.iter().map(|record| record["input"]["schema_version"].as_u64().unwrap()).collect();
        assert_eq!(versions, [11, 12, 13, 15, 14, 14]);
        assert!(records[..5].iter().all(|r| r["output"]["central_body_naif_id"].is_null()));
        assert_eq!(records[5]["output"]["central_body_naif_id"], 499);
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
            missing_interpolation: None,
            segments: 2,
        }
    }

    #[test]
    fn oem_satellites_round_trip_in_schema_14_and_are_never_evaluated_here() {
        let mut scenario = Scenario::sample();
        scenario.add_satellite_oem("OEM-1", BodyId::Earth, source("C:/data/sat.oem"), None).unwrap();
        let bytes = scenario.to_json_bytes().unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved["schemaVersion"], 14);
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

        for schema in [11, 12, 13] {
            let mut old: serde_json::Value = saved.clone();
            old["schemaVersion"] = serde_json::json!(schema);
            let error = Scenario::from_json_bytes(&serde_json::to_vec(&old).unwrap()).unwrap_err();
            assert!(matches!(error, ScenarioError::UnsupportedSchema(v) if v == schema), "schema {schema}: {error:?}");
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
        for (method, degree) in [(OemMethod::Hermite, 4), (OemMethod::Linear, 2), (OemMethod::Lagrange, 64)] {
            let mut wrong = source("C:/data/sat.oem");
            wrong.missing_interpolation = Some(OemPolicy { method, degree });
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
        assert!(error.to_string().contains("at most 16 OEM source identities"), "{error}");
        assert!(scenario.to_json_bytes().is_ok(), "sixteen distinct files are allowed");
    }

    #[test]
    fn oem_cache_budget_includes_every_policy_even_for_one_file() {
        let mut scenario = Scenario::sample();
        let with_degree = |degree| {
            let mut s = source("C:/data/one.oem");
            s.missing_interpolation = Some(OemPolicy { method: OemMethod::Lagrange, degree });
            s
        };
        for degree in 1..=16 {
            scenario.add_satellite_oem(&format!("Policy-{degree}"), BodyId::Earth, with_degree(degree), None).unwrap();
        }
        scenario.add_satellite_oem("Repeat", BodyId::Earth, with_degree(1), None).unwrap();
        let bytes = scenario.to_json_bytes().unwrap();
        assert!(Scenario::from_json_bytes(&bytes).is_ok());
        assert!(scenario.add_satellite_oem("Excess", BodyId::Earth, with_degree(17), None).is_err());
        let mut file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let shared = file["objects"].as_array_mut().unwrap().iter_mut().find(|o| o["name"] == "Repeat").unwrap();
        shared["orbitSource"]["oem"]["missingInterpolation"]["degree"] = serde_json::json!(17);
        let bytes = serde_json::to_vec(&file).unwrap();
        assert!(Scenario::from_json_bytes(&bytes).unwrap_err().to_string().contains("too many distinct OEM"));
    }

    #[test]
    fn portable_source_digest_spelling_is_shared_without_echoing_values() {
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert!(is_canonical_source_digest(&"0a".repeat(32)));
        for invalid in ["A".repeat(64), "0".repeat(63), "0".repeat(65), "é".repeat(32), "z".repeat(64)] {
            assert!(!is_canonical_source_digest(&invalid));
        }
        drop(guard);
        let records = sink.0.lock().unwrap();
        let checks: Vec<_> = records.iter().filter(|r| r["function"] == "scenario::is_canonical_source_digest").collect();
        assert_eq!(checks.len(), 6);
        assert_eq!(checks[0]["output"]["canonical"], true);
        assert!(checks[1..].iter().all(|r| r["error"] == true));
        assert!(!checks.iter().any(|r| r.to_string().contains(&"0a".repeat(32))));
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
