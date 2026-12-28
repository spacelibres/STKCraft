//! Contract for TLE propagation. No force evaluation or session state here.
//! Projects and commands share identifiers. Parsers accept legacy spellings,
//! but only canonical names are serialized into project files.
pub mod egm96;
pub mod lunisolar;

use serde::{Deserialize, Serialize};
use stkcraft_trace::{function_result, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PropagatorKind {
    #[default]
    Sgp4,
    TwoBody,
    J2,
    J4,
    Hpop,
}

impl PropagatorKind {
    pub const ALL: [Self; 5] = [Self::Sgp4, Self::TwoBody, Self::J2, Self::J4, Self::Hpop];

    // Constant names are observed at the parser and catalog boundaries.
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
        let key = text.trim();
        let result = if key.eq_ignore_ascii_case("two_body") || key.eq_ignore_ascii_case("two-body") {
            Some(Self::TwoBody)
        } else {
            Self::ALL.into_iter().find(|item| key.eq_ignore_ascii_case(item.as_str()))
        };
        function_result(
            "modules::PropagatorKind::parse",
            || json!({"input":{"bytes":text.len()},"output":{"model":result.map(Self::as_str)},"error":result.is_none()}),
        );
        result
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Integrator {
    #[default]
    Rk4,
    Rkf45,
}

impl Integrator {
    pub const ALL: [Self; 2] = [Self::Rk4, Self::Rkf45];

    // Constant names are observed at the parser and catalog boundaries.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rk4 => "rk4",
            Self::Rkf45 => "rkf45",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let key = text.trim();
        let result = if key.eq_ignore_ascii_case("rkf") || key.eq_ignore_ascii_case("rkf45_adaptive") {
            Some(Self::Rkf45)
        } else {
            Self::ALL.into_iter().find(|item| key.eq_ignore_ascii_case(item.as_str()))
        };
        function_result(
            "modules::Integrator::parse",
            || json!({"input":{"bytes":text.len()},"output":{"integrator":result.map(Self::as_str)},"error":result.is_none()}),
        );
        result
    }
}

/// HPOP options. Degree 2 uses analytic J2. Degrees 4 and 8 use truncated EGM96.
/// Keep the first five fields mandatory in explicit project configurations.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HpopConfig {
    pub gravity_degree: u8,
    pub drag: bool,
    pub srp: bool,
    pub third_body: bool,
    #[serde(rename = "stepSeconds")]
    pub step_s: f64,
    #[serde(default = "default_drag_cd")]
    pub drag_cd: f64,
    #[serde(default = "default_srp_cr")]
    pub srp_cr: f64,
    #[serde(default = "default_area_m2")]
    pub area_m2: f64,
    #[serde(default = "default_mass_kg")]
    pub mass_kg: f64,
    #[serde(default = "default_integrator")]
    pub integrator: Integrator,
    #[serde(default = "default_rel_tol")]
    pub rel_tol: f64,
}

// Serde field defaults are constant projections. The resulting complete
// configuration is observed by validate_project when the project is loaded.
const fn default_drag_cd() -> f64 {
    HpopConfig::DEFAULT.drag_cd
}
const fn default_srp_cr() -> f64 {
    HpopConfig::DEFAULT.srp_cr
}
const fn default_area_m2() -> f64 {
    HpopConfig::DEFAULT.area_m2
}
const fn default_mass_kg() -> f64 {
    HpopConfig::DEFAULT.mass_kg
}
const fn default_integrator() -> Integrator {
    HpopConfig::DEFAULT.integrator
}
const fn default_rel_tol() -> f64 {
    HpopConfig::DEFAULT.rel_tol
}

impl Default for HpopConfig {
    fn default() -> Self {
        function_result("modules::HpopConfig::default", || json!({"input":{},"output":Self::DEFAULT,"error":false}));
        Self::DEFAULT
    }
}

impl HpopConfig {
    pub const DEFAULT: Self = Self {
        gravity_degree: 4,
        drag: false,
        srp: false,
        third_body: false,
        step_s: 10.0,
        drag_cd: 2.2,
        srp_cr: 1.5,
        area_m2: 20.0,
        mass_kg: 1_000.0,
        integrator: Integrator::Rk4,
        rel_tol: 1e-9,
    };
    /// Rotation and stage velocity for project drag, independent of the density profile.
    pub const DRAG_FRAME_MODEL: &str = "hpop.drag.itrf.scenario.v1";
    pub const MAX_GRAVITY_DEGREE: u8 = 8;
    pub const EGM96_DEGREES: [u8; 2] = [4, Self::MAX_GRAVITY_DEGREE];
    pub const GRAVITY_DEGREES: [u8; 4] = [0, 2, Self::EGM96_DEGREES[0], Self::EGM96_DEGREES[1]];
    pub const MIN_PROJECT_STEP_S: f64 = 0.1;
    pub const MAX_PROJECT_STEP_S: f64 = 3_600.0;

    /// Shared numerical domain. The solver also limits the number of steps.
    pub fn validate(&self) -> Result<(), &'static str> {
        let result = if !Self::GRAVITY_DEGREES.contains(&self.gravity_degree) {
            Err("gravityDegree must be 0, 2, 4 or 8")
        } else if !self.step_s.is_finite() || self.step_s <= 0. {
            Err("stepSeconds must be positive and finite")
        } else if !(0.0..=5.0).contains(&self.drag_cd) {
            Err("dragCd must be finite and within [0, 5]")
        } else if !(0.0..=5.0).contains(&self.srp_cr) {
            Err("srpCr must be finite and within [0, 5]")
        } else if !(self.area_m2 > 0. && self.area_m2 <= 1e6) {
            Err("areaM2 must be finite and within (0, 1000000]")
        } else if !(self.mass_kg > 0. && self.mass_kg <= 1e9) {
            Err("massKg must be finite and within (0, 1000000000]")
        } else if !(1e-14..=1e-3).contains(&self.rel_tol) {
            Err("relTol must be finite and within [1e-14, 1e-3]")
        } else {
            Ok(())
        };
        function_result("modules::HpopConfig::validate", || json!({"input":self,"output":{"valid":result.is_ok()},"error":result.err()}));
        result
    }

    /// Project settings constrain the requested integration step. Direct
    /// numerical trials may use sub-millisecond steps for convergence tests.
    pub fn validate_project(&self) -> Result<(), &'static str> {
        let result = self.validate().and_then(|()| {
            if (Self::MIN_PROJECT_STEP_S..=Self::MAX_PROJECT_STEP_S).contains(&self.step_s) {
                Ok(())
            } else {
                Err("stepSeconds must be finite and within [0.1, 3600]")
            }
        });
        function_result("modules::HpopConfig::validate_project", || json!({"input":self,"output":{"valid":result.is_ok()},"error":result.err()}));
        result
    }
}
