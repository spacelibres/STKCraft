//! Shared search and geometry contract. No scenario state or event search.
use serde_json::{Value, json};
use stkcraft_trace::function_result;

pub mod temporal;
pub use temporal::{TemporalFilter, TemporalPlan, WindowAction};
mod angles;
mod lighting;
pub use angles::{ANGLE_ACCESS_LEMMA, AngleFilter, angle_contract};
pub use lighting::{AccessEndpoint, LIGHTING_ACCESS_LEMMA, LightingCondition, LightingFilter, SunSource, lighting_contract};

pub const ADAPTIVE_ALGORITHM: &str = "access-v2";
pub const FIXED_ALGORITHM: &str = "access-v1";
pub const MAX_SAMPLES: u64 = 1_000_000;
pub const MAX_WINDOWS: usize = 10_000;
pub const DISCOVERY_LIMIT_S: f64 = 60.0;
/// Historic 1 mm allowance in scaled equatorial kilometres.
pub const LOS_ALLOWANCE_KM: f64 = 1e-6;

/// Nominal number of intervals. A final regular instant that rounds to
/// the preflight stop uses that observation rather than another probe.
pub fn grid_intervals(range_min: (f64, f64), step_s: f64) -> Option<u64> {
    let seconds = (range_min.1 - range_min.0) * 60.;
    let intervals = (seconds / step_s).ceil().max(1.);
    let result = if seconds.is_finite() && seconds > 0. && step_s.is_finite() && step_s > 0. && intervals <= MAX_SAMPLES as f64 {
        Some(intervals as u64)
    } else {
        None
    };
    function_result("modules::access::grid_intervals", || {
        json!({"input":{"range_min":range_min,"scale":"TAI","step_s":step_s},
        "output":{"grid_intervals":result},"error":result.is_none()})
    });
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Fixed,
    Adaptive,
}

impl SearchMode {
    /// The same pair identifies a solve in both the producer and replay.
    pub fn identity(self) -> (&'static str, &'static str) {
        let output = match self {
            Self::Fixed => ("fixed", FIXED_ALGORITHM),
            Self::Adaptive => ("adaptive", ADAPTIVE_ALGORITHM),
        };
        function_result(
            "modules::access::SearchMode::identity",
            || json!({"input":{"adaptive":self==Self::Adaptive},"output":{"mode":output.0,"algorithm":output.1}}),
        );
        output
    }
}

pub fn line_of_sight_contract() -> Value {
    let model = json!({"datum":"WGS84","allowanceKm":LOS_ALLOWANCE_KM,"metric":"scaledEquatorialRadius","tangent":"clear"});
    function_result("modules::access::line_of_sight_contract", || json!({"input":{"frame":"ECEF","allowance_km":LOS_ALLOWANCE_KM},"output":model}));
    model
}

/// Successful evaluations include preflight, discovery and refinement.
/// Counts measure work, not distinct instants or the number of events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GeometryUsage {
    #[serde(rename = "satelliteInverses")]
    pub satellite_inverses: u64,
    #[serde(rename = "localElevationTests")]
    pub local_elevations: u64,
    #[serde(rename = "stationRateTests")]
    pub station_rates: u64,
    #[serde(rename = "rangeRateFilterTests")]
    pub range_rate_filters: u64,
    #[serde(rename = "lineOfSightTests")]
    pub line_of_sight: u64,
    #[serde(rename = "conicTests")]
    pub conic: u64,
    #[serde(rename = "rectangularTests")]
    pub rectangular: u64,
    #[serde(rename = "nadirEvaluations")]
    pub nadir: u64,
    #[serde(rename = "coincidentProbes")]
    pub degenerate: u64,
    /// Each requested endpoint is classified once per probe, even on a zero-length ray.
    #[serde(rename = "lightingTests", default, skip_serializing_if = "lighting::is_zero")]
    pub lighting_tests: u64,
    #[serde(rename = "azimuthTests", default, skip_serializing_if = "lighting::is_zero")]
    pub azimuth_tests: u64,
    #[serde(rename = "orbitalAzimuthTests", default, skip_serializing_if = "lighting::is_zero")]
    pub orbital_azimuth_tests: u64,
    #[serde(rename = "sunGroundElevationTests", default, skip_serializing_if = "lighting::is_zero")]
    pub sun_ground_elevation_tests: u64,
}
