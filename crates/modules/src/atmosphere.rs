//! SpaceEnv MCP contract and offline driver selection. Host owns the process, deadlines, input
//! provenance, authorization, and request/response correlation. No model,
//! coefficient table, session state or transport is linked into this crate.

pub mod gfz;
/// Identifies only the compatibility calculation in astro::drag_teme.
pub const LEGACY_ID: &str = "hpop.drag.legacy-exponential.spherical.v1";

pub fn legacy_profile() -> Value {
    let profile = json!({"id":LEGACY_ID,"status":"unverified","height":"spherical","external":false});
    function_result("modules::atmosphere::legacy_profile", || json!({"input":{},"output":profile,"error":false}));
    profile
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use serde_json::{Value, json};
use std::f64::consts::{FRAC_PI_2, PI};
use stkcraft_trace::function_result;

pub use crate::environment::{CAPABILITIES, VERSION, WORKFLOW};
use crate::environment::{Request, body, discover};
pub const NRL_TOOL: &str = "spaceenv_nrlmsise00";
pub const US_TOOL: &str = "spaceenv_us1976";
pub const NRL_DENSITY: &str = "effective_density_kg_m3";
pub const US_DENSITY: &str = "density_kg_m3";
pub const NRL_MAX_M: f64 = 1_000_000.;
pub const US_MAX_M: f64 = 70_000.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Nrlmsise00,
    Us1976,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ap {
    Daily(f64),
    /// Daily, current 3-hour, three previous 3-hour values, then the
    /// averages at 12–33 and 36–57 hours before the current interval.
    History([f64; 7]),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Activity {
    /// Previous UTC day, observed at the actual Sun-Earth distance.
    pub daily_f107_sfu: f64,
    /// Centred 81-day mean of observed flux.
    pub mean81_f107_sfu: f64,
    pub ap: Ap,
    pub local_apparent_solar_time_hours: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Us1976 { geometric_altitude_m: f64 },
    Nrlmsise00 { day_of_year: u32, utc_seconds: f64, latitude_rad: f64, longitude_rad: f64, altitude_m: f64, activity: Activity },
}

/// Verified protocol compatibility for one model, never a service grant.
#[derive(Clone, Copy, Debug)]
pub struct SpaceEnv {
    model: Model,
    provider_sha256: [u8; 32],
}

pub type DensityRequest = Request<Model>;

impl Model {
    /// Traced at discover, request and density_kg_m3.
    pub const fn tool(self) -> &'static str {
        match self {
            Self::Nrlmsise00 => NRL_TOOL,
            Self::Us1976 => US_TOOL,
        }
    }
}

impl SpaceEnv {
    /// Pass the tools/call results from one trusted, version-pinned session.
    /// The host must verify this digest against an independent pin before
    /// discovery. It covers the exact service artifact with its embedded data.
    pub fn discover(model: Model, provider_sha256: [u8; 32], workflow: &Value, capabilities: &Value) -> Option<Self> {
        let result = discover(model.tool(), provider_sha256, workflow, capabilities).map(|_| Self { model, provider_sha256 });
        function_result("modules::atmosphere::SpaceEnv::discover", || {
            json!({
                "input":{"tool":model.tool(),"version":VERSION,"provider_sha256":provider_sha256},"output":{"compatible":result.is_some()},"error":result.is_none()
            })
        });
        result
    }
    /// Traced at discovery. Keep this identity local to the trusted host.
    pub const fn provider_sha256(self) -> [u8; 32] {
        self.provider_sha256
    }

    /// Traced by discover and request.
    pub const fn model(self) -> Model {
        self.model
    }

    /// No implicit solar time, historical activity or altitude conversion.
    pub fn request(self, input: Input) -> Option<DensityRequest> {
        let result = (|| {
            let arguments = match (self.model, input) {
                (Model::Us1976, Input::Us1976 { geometric_altitude_m }) if (0.0..=US_MAX_M).contains(&geometric_altitude_m) => {
                    json!({"altitude_m":geometric_altitude_m})
                }
                (Model::Nrlmsise00, Input::Nrlmsise00 { day_of_year, utc_seconds, latitude_rad, longitude_rad, altitude_m, activity }) => {
                    let Activity { daily_f107_sfu, mean81_f107_sfu, ap, local_apparent_solar_time_hours } = activity;
                    if !(1..=366).contains(&day_of_year)
                        || !(0.0..86400.).contains(&utc_seconds)
                        || !(-FRAC_PI_2..=FRAC_PI_2).contains(&latitude_rad)
                        || !(-PI..=PI).contains(&longitude_rad)
                        || !(0.0..=NRL_MAX_M).contains(&altitude_m)
                        || !(0.0..24.).contains(&local_apparent_solar_time_hours)
                        || ![daily_f107_sfu, mean81_f107_sfu].iter().all(|v| v.is_finite() && *v > 0.)
                    {
                        return None;
                    }
                    let ap = match ap {
                        Ap::Daily(v) if v.is_finite() && v >= 0. => json!({"mode":"daily","value":v}),
                        Ap::History(v) if v.iter().all(|x| x.is_finite() && *x >= 0.) => json!({"mode":"history","value":v}),
                        _ => return None,
                    };
                    json!({"day_of_year":day_of_year,"utc_seconds":utc_seconds,
                        "latitude_rad":latitude_rad,"longitude_rad":longitude_rad,"altitude_m":altitude_m,
                        "local_apparent_solar_time_hours":local_apparent_solar_time_hours,"daily_f107_sfu":daily_f107_sfu,
                        "mean81_f107_sfu":mean81_f107_sfu,"ap":ap})
                }
                _ => return None,
            };
            Some(DensityRequest { tool: self.model.tool(), model: self.model, arguments })
        })();
        function_result("modules::atmosphere::SpaceEnv::request", || {
            json!({
                "input":{"tool":self.model.tool(),"version":VERSION,"arguments":result.as_ref().map(DensityRequest::arguments)},
                "output":{"prepared":result.is_some()},"error":result.is_none()
            })
        });
        result
    }
}

impl DensityRequest {
    /// Verify the actual model and echoed fields before using density.
    /// For NRLMSISE-00 drag use GTD7D including anomalous oxygen. Neither a
    /// missing GTD7D field nor a service error can fall back to GTD7.
    pub fn density_kg_m3(&self, reply: &Value) -> Option<f64> {
        let result = (|| {
            let data = body(reply)?;
            let mass = data.get(US_DENSITY)?.as_f64()?;
            if !mass.is_finite() || mass <= 0. {
                return None;
            }
            match self.model {
                Model::Us1976 if data.get("model")? == "US1976_subset" && data.get("altitude_m")? == self.arguments.get("altitude_m")? => Some(mass),
                Model::Nrlmsise00 if data.get("model")? == "NRLMSISE00" && data.get("explicit_input")? == &self.arguments => {
                    let effective = data.get(NRL_DENSITY)?.as_f64()?;
                    (effective.is_finite() && effective >= mass).then_some(effective)
                }
                _ => None,
            }
        })();
        function_result("modules::atmosphere::DensityRequest::density_kg_m3", || {
            json!({
                "input":{"tool":self.tool(),"version":VERSION,"altitude_m":self.arguments.get("altitude_m")},
                "output":{"density_kg_m3":result},"error":result.is_none()
            })
        });
        result
    }
}
