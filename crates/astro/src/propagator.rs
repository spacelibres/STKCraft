//! Propagators and states for M3. SGP4 reuses the near-Earth implementation in sgp4.rs; deep
//! space uses a truncated, publicly described lunisolar-secular model (not the full SDP4
//! resonance/periodic series). HPOP is a fixed-step RK4 numerical model with simplified forces.

use stkcraft_frames::{Eop, Frame, ecef_to_geodetic, transform};
use stkcraft_math::{Mat3, Vec3};
#[cfg(test)]
use stkcraft_time::utc_date;
use stkcraft_time::{Epoch, TaiSeconds};

use crate::sdp4::Sdp4;
use crate::sgp4::Sgp4;
use crate::{AstroError, Tle};

const TAU: f64 = std::f64::consts::TAU;
const MU: f64 = stkcraft_math::WGS84_MU_KM3_S2;
const RE_KM: f64 = stkcraft_math::WGS84_A_KM;
const J2: f64 = 1.082_626_68e-3;
const J4: f64 = -1.620_429_99e-6;
const DEEP_SPACE_PERIOD_MIN: f64 = 225.0;
const MAX_HPOP_STEPS: u64 = 200_000;
const MU_SUN_KM3_S2: f64 = 1.327_124_400_18e11;
const MU_MOON_KM3_S2: f64 = 4.902_800_066e3;
const SOLAR_PRESSURE_N_M2: f64 = 4.56e-6;

/// Cartesian state in km and km/s. TLE-backed propagators return TEME-like inertial axes;
/// HPOP integrates in the same inertial axes and uses ICRF third-body positions approximately.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub position_km: Vec3,
    pub velocity_km_s: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integrator {
    Rk4,
    Rkf45,
}

/// HPOP configuration. Degree 2 is analytic J2; degrees 4 and 8 use the truncated EGM96 C/S field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HpopConfig {
    pub gravity_degree: u8,
    pub drag: bool,
    pub srp: bool,
    pub third_body: bool,
    pub step_s: f64,
    pub drag_cd: f64,
    pub srp_cr: f64,
    pub area_m2: f64,
    pub mass_kg: f64,
    pub integrator: Integrator,
    pub rel_tol: f64,
}

impl Default for HpopConfig {
    fn default() -> Self {
        stkcraft_trace::function(
            "HpopConfig::default",
            || serde_json::json!({}),
            || Self {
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
            },
            |value| serde_json::json!({"gravity_degree":value.gravity_degree,"drag":value.drag,"srp":value.srp,"third_body":value.third_body,"step_s":value.step_s,"drag_cd":value.drag_cd,"srp_cr":value.srp_cr,"area_m2":value.area_m2,"mass_kg":value.mass_kg,"integrator":format!("{:?}",value.integrator),"rel_tol":value.rel_tol}),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Propagator {
    Sgp4,
    TwoBody,
    J2,
    J4,
    Hpop(HpopConfig),
}

impl Propagator {
    pub fn as_str(&self) -> &'static str {
        stkcraft_trace::function(
            "Propagator::as_str",
            || serde_json::json!({"propagator":format!("{:?}",self)}),
            || match self {
                Self::Sgp4 => "sgp4",
                Self::TwoBody => "two_body",
                Self::J2 => "j2",
                Self::J4 => "j4",
                Self::Hpop(_) => "hpop",
            },
            |value| serde_json::json!({"name":value}),
        )
    }

    pub fn parse(text: &str) -> Result<Self, AstroError> {
        stkcraft_trace::function(
            "Propagator::parse",
            || serde_json::json!({"input_redacted":true}),
            || match text.trim().to_ascii_lowercase().as_str() {
                "sgp4" => Ok(Self::Sgp4),
                "two_body" | "twobody" | "two-body" => Ok(Self::TwoBody),
                "j2" => Ok(Self::J2),
                "j4" => Ok(Self::J4),
                "hpop" => Ok(Self::Hpop(HpopConfig::default())),
                _ => Err(AstroError::Propagation("unknown propagator")),
            },
            |value: &Result<_, AstroError>| match value {
                Ok(v) => serde_json::json!({"status":"ok","propagator":format!("{:?}",v)}),
                Err(e) => serde_json::json!({"status":"error","error":e.to_string()}),
            },
        )
    }
}

fn finite_minutes(minutes: f64) -> Result<f64, AstroError> {
    stkcraft_trace::function(
        "astro::finite_minutes",
        || serde_json::json!({"minutes":minutes}),
        || {
            if minutes.is_finite() { Ok(minutes) } else { Err(AstroError::Propagation("propagation time must be finite")) }
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","value":v}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

struct Elements {
    a: f64,
    e: f64,
    incl: f64,
    raan: f64,
    argp: f64,
    m0: f64,
    n: f64,
}

fn base_elements(tle: &Tle) -> Result<Elements, AstroError> {
    stkcraft_trace::function(
        "astro::base_elements",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar}}),
        || {
            let n = tle.mean_motion_rev_day * TAU / 86_400.0;
            if !n.is_finite() || n <= 0.0 {
                return Err(AstroError::InvalidTle("mean motion must be positive"));
            }
            let a = (MU / (n * n)).cbrt();
            let e = tle.eccentricity;
            if !a.is_finite() || a <= 0.0 || !(0.0..1.0).contains(&e) {
                return Err(AstroError::Propagation("invalid TLE mean elements"));
            }
            Ok(Elements {
                a,
                e,
                incl: tle.inclination_deg.to_radians(),
                raan: tle.raan_deg.to_radians(),
                argp: tle.arg_perigee_deg.to_radians(),
                m0: tle.mean_anomaly_deg.to_radians(),
                n,
            })
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","semi_major_axis_km":v.a,"eccentricity":v.e,"inclination_rad":v.incl,"raan_rad":v.raan,"argument_rad":v.argp,"mean_anomaly_rad":v.m0,"mean_motion_rad_s":v.n})
            }
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn state_from_angles(a: f64, e: f64, incl: f64, raan: f64, argp: f64, mean: f64) -> Result<State, AstroError> {
    stkcraft_trace::function(
        "astro::state_from_angles",
        || serde_json::json!({"semi_major_axis_km":a,"eccentricity":e,"inclination_rad":incl,"raan_rad":raan,"argument_rad":argp,"mean_anomaly_rad":mean}),
        || {
            if !a.is_finite() || a <= 0.0 || !(0.0..1.0).contains(&e) {
                return Err(AstroError::Propagation("invalid orbital elements"));
            }
            let m = mean.rem_euclid(TAU);
            let mut ecc = m;
            for _ in 0..40 {
                let f = ecc - e * ecc.sin() - m;
                let fp = 1.0 - e * ecc.cos();
                if fp.abs() < 1e-14 {
                    break;
                }
                let step = f / fp;
                ecc -= step;
                if step.abs() < 1e-14 {
                    break;
                }
            }
            let (se, ce) = ecc.sin_cos();
            let n = (MU / (a * a * a)).sqrt();
            let denom = (1.0 - e * ce).max(1e-12);
            let r_pf = Vec3::new(a * (ce - e), a * (1.0 - e * e).max(0.0).sqrt() * se, 0.0);
            let v_pf = Vec3::new(-a * n * se / denom, a * n * (1.0 - e * e).max(0.0).sqrt() * ce / denom, 0.0);
            let rot = Mat3::rot_z(raan).mul_mat(Mat3::rot_x(incl)).mul_mat(Mat3::rot_z(argp));
            let position = rot.mul_vec(r_pf);
            let velocity = rot.mul_vec(v_pf);
            if !position.x.is_finite()
                || !position.y.is_finite()
                || !position.z.is_finite()
                || !velocity.x.is_finite()
                || !velocity.y.is_finite()
                || !velocity.z.is_finite()
            {
                return Err(AstroError::Propagation("non-finite two-body state"));
            }
            Ok(State { position_km: position, velocity_km_s: velocity })
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z]})
            }
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn two_body_state(tle: &Tle, minutes: f64) -> Result<State, AstroError> {
    stkcraft_trace::function(
        "astro::two_body_state",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar},"minutes":minutes}),
        || {
            let minutes = finite_minutes(minutes)?;
            let el = base_elements(tle)?;
            state_from_angles(el.a, el.e, el.incl, el.raan, el.argp, el.m0 + el.n * minutes * 60.0)
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z]})
            }
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

struct ZonalRates {
    raan: f64,
    argp: f64,
    mean: f64,
}

fn zonal_rates(tle: &Tle, j4: bool) -> Result<ZonalRates, AstroError> {
    stkcraft_trace::function(
        "astro::zonal_rates",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar},"j4":j4}),
        || {
            let el = base_elements(tle)?;
            let (a, e, incl, n) = (el.a, el.e, el.incl, el.n);
            let p = a * (1.0 - e * e);
            if !p.is_finite() || p <= 0.0 {
                return Err(AstroError::Propagation("invalid semi-latus rectum"));
            }
            let (si, ci) = incl.sin_cos();
            let c2 = ci * ci;
            let s2 = si * si;
            let fac = 1.5 * J2 * n * (RE_KM / p).powi(2);
            let mut raan = -fac * ci;
            let mut argp = 0.5 * fac * (5.0 * c2 - 1.0);
            let mut mean = n + 0.5 * fac * (1.0 - e * e).max(0.0).sqrt() * (3.0 * c2 - 1.0);
            if j4 {
                // Truncated J4 correction; M3 keeps the J2 terms exact and treats J4 as a small
                // multiplicative correction, not a full degree-4 geopotential.
                let j4_fac = 0.375 * (J4 / J2) * (RE_KM / p).powi(2);
                raan *= 1.0 + j4_fac * (7.0 * c2 - 4.0);
                argp *= 1.0 + j4_fac * (7.0 * c2 - 4.0);
                mean += 0.5 * fac * j4_fac * (3.0 * c2 - 1.0) * s2;
            }
            Ok(ZonalRates { raan, argp, mean })
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","raan_rad_s":v.raan,"argument_rad_s":v.argp,"mean_rad_s":v.mean}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// Nodal regression rate (rad/s) from J2 (or the truncated J2+J4 model).
pub fn node_precession_rate_rad_s(tle: &Tle, j4: bool) -> Result<f64, AstroError> {
    stkcraft_trace::function(
        "astro::node_precession_rate_rad_s",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar},"j4":j4}),
        || Ok(zonal_rates(tle, j4)?.raan),
        |value: &Result<_, AstroError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","value":v}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn zonal_state(tle: &Tle, minutes: f64, j4: bool) -> Result<State, AstroError> {
    stkcraft_trace::function(
        "astro::zonal_state",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar},"minutes":minutes,"j4":j4}),
        || {
            let minutes = finite_minutes(minutes)?;
            let el = base_elements(tle)?;
            let rates = zonal_rates(tle, j4)?;
            let t = minutes * 60.0;
            state_from_angles(el.a, el.e, el.incl, el.raan + rates.raan * t, el.argp + rates.argp * t, el.m0 + rates.mean * t)
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z]})
            }
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// TLE reference instant on the shared TAI timeline. Propagation durations and
/// HPOP force evaluation must use this same epoch rather than a scenario epoch.
pub fn tle_epoch_tai(tle: &Tle) -> Result<Epoch, AstroError> {
    stkcraft_trace::function(
        "astro::tle_epoch_tai",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar}}),
        || stkcraft_time::epoch_from_utc_ordinal(tle.epoch_year, tle.epoch_day).map_err(|_| AstroError::InvalidTle("TLE epoch year or ordinal day")),
        |value: &Result<_, AstroError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","tai_nanoseconds":v.tai_nanoseconds().to_string()}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

// EGM96 normalized C/S coefficients, degree 8. Source: public EGM96 data (egm96_data.h,
// zlib licence, M300CO2 mirror); C20 is the EGM96 C20 value. The model is fully normalized.
const EGM96_C: [[f64; 9]; 9] = [
    [0.0; 9],
    [0.0; 9],
    [0.0, 0.0, -4.841_651_437_908_15e-4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 9.572_54e-7, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, -2.504_3e-7, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 6.853_23e-8, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.482_71e-7, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 9.097_89e-8, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.966_77e-8],
];

// Tesseral and higher-order terms are filled at runtime from the public table in EGM96_C_EXTRA
// below to keep the array declarations readable.
#[allow(clippy::type_complexity)]
const EGM96_EXTRA: &[(usize, usize, f64, f64)] = &[
    (2, 1, -1.869_88e-10, 1.195_28e-9),
    (2, 2, 2.439_14e-6, -1.400_17e-6),
    (3, 1, 2.029_99e-6, 2.485_13e-7),
    (3, 2, 9.046_28e-7, -6.190_26e-7),
    (3, 3, 7.210_73e-7, 1.414_36e-6),
    (4, 1, -5.363_22e-7, -4.734_4e-7),
    (4, 2, 3.506_94e-7, 6.626_72e-7),
    (4, 3, 9.907_72e-7, -2.009_28e-7),
    (4, 4, -1.885_61e-7, 3.088_53e-7),
    (5, 1, -6.210_12e-8, -9.442_26e-8),
    (5, 2, 6.524_38e-7, -3.233_5e-7),
    (5, 3, -4.519_55e-7, -2.148_47e-7),
    (5, 4, -2.953_02e-7, 4.966_59e-8),
    (5, 5, 1.749_72e-7, -6.693_84e-7),
    (6, 1, -7.608_79e-8, 2.628_91e-8),
    (6, 2, 4.817_32e-8, -3.737_28e-7),
    (6, 3, 5.717_31e-8, 9.026_95e-9),
    (6, 4, -8.621_43e-8, -4.714_08e-7),
    (6, 5, -2.671_33e-7, -5.364_88e-7),
    (6, 6, 9.676_16e-9, -2.371_92e-7),
    (7, 1, 2.798_73e-7, 9.543_37e-8),
    (7, 2, 3.297_44e-7, 9.306_68e-8),
    (7, 3, 2.503_99e-7, -2.171_99e-7),
    (7, 4, -2.751_14e-7, -1.238e-7),
    (7, 5, 1.937_66e-9, 1.773_78e-8),
    (7, 6, -3.588_57e-7, 1.517_9e-7),
    (7, 7, 1.091_85e-9, 2.444_16e-8),
    (8, 1, 2.334_22e-8, 5.900_6e-8),
    (8, 2, 8.029_79e-8, 6.541_75e-8),
    (8, 3, -1.918_78e-8, -8.634_54e-8),
    (8, 4, -2.446e-7, 7.002_33e-8),
    (8, 5, -2.553_52e-8, 8.914_62e-8),
    (8, 6, -6.573_62e-8, 3.092_38e-7),
    (8, 7, 6.728_12e-8, 7.474_4e-8),
    (8, 8, -1.240_92e-7, 1.205_33e-7),
];

fn egm96_coeff(n: usize, m: usize) -> (f64, f64) {
    stkcraft_trace::function(
        "astro::egm96_coeff",
        || serde_json::json!({"degree":n,"order":m}),
        || {
            let mut c = EGM96_C[n][m];
            let mut s = 0.0;
            for &(en, em, ec, es) in EGM96_EXTRA {
                if en == n && em == m {
                    c = ec;
                    s = es;
                }
            }
            (c, s)
        },
        |value| serde_json::json!({"c":value.0,"s":value.1}),
    )
}

fn egm96_accel(r: Vec3, degree: u8) -> Result<Vec3, AstroError> {
    stkcraft_trace::function(
        "astro::egm96_accel",
        || serde_json::json!({"position_km":[r.x,r.y,r.z],"degree":degree}),
        || {
            let max_degree = usize::from(degree.min(8)).max(2);
            let r2 = r.x * r.x + r.y * r.y + r.z * r.z;
            let r_mag = r2.sqrt();
            if !r_mag.is_finite() || r_mag < 1.0 {
                return Err(AstroError::Propagation("HPOP radius became invalid"));
            }
            let x = r.z / r_mag;
            let cos_phi = (1.0 - x * x).max(0.0).sqrt();
            let sin_phi = x;
            let lambda = r.y.atan2(r.x);
            let (sin_l, cos_l) = lambda.sin_cos();
            let mut p = [[0.0f64; 9]; 9];
            let mut dp = [[0.0f64; 9]; 9];
            p[0][0] = 1.0;
            let sqrt3 = 3.0f64.sqrt();
            p[1][0] = sqrt3 * x;
            dp[1][0] = sqrt3;
            p[1][1] = sqrt3 * cos_phi;
            dp[1][1] = -sqrt3 * sin_phi;
            for n in 2..=max_degree {
                let nf = n as f64;
                for m in 0..=n {
                    if m == n {
                        let factor = ((2.0 * nf + 1.0) / (2.0 * nf)).sqrt();
                        p[n][n] = factor * cos_phi * p[n - 1][n - 1];
                        dp[n][n] = factor * (-sin_phi * p[n - 1][n - 1] + cos_phi * dp[n - 1][n - 1]);
                    } else if m + 1 == n {
                        let factor = (2.0 * nf + 1.0).sqrt();
                        p[n][m] = factor * x * p[n - 1][m];
                        dp[n][m] = factor * (p[n - 1][m] + x * dp[n - 1][m]);
                    } else {
                        let mf = m as f64;
                        let a = (((2.0 * nf - 1.0) * (2.0 * nf + 1.0)) / ((nf - mf) * (nf + mf))).sqrt();
                        let b = (((2.0 * nf + 1.0) * (nf + mf - 1.0) * (nf - mf - 1.0)) / ((nf - mf) * (nf + mf) * (2.0 * nf - 3.0))).sqrt();
                        p[n][m] = a * x * p[n - 1][m] - b * p[n - 2][m];
                        dp[n][m] = a * (p[n - 1][m] + x * dp[n - 1][m]) - b * dp[n - 2][m];
                    }
                }
            }
            let mut vr = 0.0;
            let mut vphi = 0.0;
            let mut vlam = 0.0;
            for n in 2..=max_degree {
                let ratio = (RE_KM / r_mag).powi(n as i32);
                for m in 0..=n {
                    let (c, s) = egm96_coeff(n, m);
                    let mf = m as f64;
                    let (sin_ml, cos_ml) = (mf * lambda).sin_cos();
                    let harmonic = c * cos_ml + s * sin_ml;
                    let dharmonic = -c * sin_ml + s * cos_ml;
                    vr += (n as f64 + 1.0) * ratio * p[n][m] * harmonic;
                    vphi += ratio * (dp[n][m] * cos_phi) * harmonic;
                    vlam += ratio * p[n][m] * mf * dharmonic;
                }
            }
            let mu_r2 = MU / (r_mag * r_mag);
            let ar = -mu_r2 * vr;
            let aphi = mu_r2 * vphi;
            let alam = if cos_phi.abs() > 1e-9 { mu_r2 * vlam / cos_phi } else { 0.0 };
            let e_r = Vec3::new(cos_phi * cos_l, cos_phi * sin_l, sin_phi);
            let e_phi = Vec3::new(-sin_phi * cos_l, -sin_phi * sin_l, cos_phi);
            let e_lam = Vec3::new(-sin_l, cos_l, 0.0);
            Ok(e_r.scale(ar) + e_phi.scale(aphi) + e_lam.scale(alam))
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","vector":[v.x,v.y,v.z]}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn hpop_accel(r: Vec3, v: Vec3, tai: TaiSeconds, config: &HpopConfig) -> Result<Vec3, AstroError> {
    stkcraft_trace::function(
        "astro::hpop_accel",
        || serde_json::json!({"position_km":[r.x,r.y,r.z],"velocity_km_s":[v.x,v.y,v.z],"tai_seconds":tai.0,"config":{"gravity_degree":config.gravity_degree,"drag":config.drag,"srp":config.srp,"third_body":config.third_body,"step_s":config.step_s,"drag_cd":config.drag_cd,"srp_cr":config.srp_cr,"area_m2":config.area_m2,"mass_kg":config.mass_kg,"integrator":format!("{:?}",config.integrator),"rel_tol":config.rel_tol}}),
        || {
            let r2 = r.x * r.x + r.y * r.y + r.z * r.z;
            let r_mag = r2.sqrt();
            if !r_mag.is_finite() || r_mag < 1.0 {
                return Err(AstroError::Propagation("HPOP radius became invalid"));
            }
            let mut acc = r.scale(-MU / (r_mag * r_mag * r_mag));
            if config.gravity_degree == 2 {
                let z2 = r.z * r.z / r2;
                let factor = -1.5 * J2 * MU * RE_KM * RE_KM / r_mag.powi(5);
                acc = Vec3::new(
                    acc.x + factor * r.x * (1.0 - 5.0 * z2),
                    acc.y + factor * r.y * (1.0 - 5.0 * z2),
                    acc.z + factor * r.z * (3.0 - 5.0 * z2),
                );
            } else if config.gravity_degree >= 4 {
                acc = acc + egm96_accel(r, config.gravity_degree)?;
            }
            if config.drag {
                let altitude_m = ((r_mag - RE_KM) * 1_000.0).max(0.0);
                let density = if altitude_m <= 200_000.0 {
                    1.225 * (-altitude_m / 8_500.0).exp()
                } else {
                    2.5e-10 * (-(altitude_m - 200_000.0) / 60_000.0).exp()
                };
                let speed = v.norm();
                let area_to_mass = config.area_m2 / config.mass_kg.max(1e-9);
                let accel_m_s2 = -0.5 * density * config.drag_cd * area_to_mass * speed * speed;
                if accel_m_s2.is_finite() {
                    let dv = v.scale(accel_m_s2 / 1_000.0 / speed.max(1e-9));
                    acc = acc + dv;
                }
            }
            if config.srp || config.third_body {
                let sun = stkcraft_ephem::body_position_icrf(stkcraft_ephem::Body::Sun, tai)
                    .map_err(|_| AstroError::Propagation("Sun ephemeris unavailable"))?;
                let sun_dist = sun.norm().max(1.0);
                let sun_unit = sun.scale(1.0 / sun_dist);
                if config.srp {
                    let projection = r.x * sun_unit.x + r.y * sun_unit.y + r.z * sun_unit.z;
                    let perpendicular = r - sun_unit.scale(projection);
                    let in_shadow = projection < 0.0 && perpendicular.norm() < RE_KM;
                    if !in_shadow {
                        let to_sat = (r - sun).normalized().ok_or(AstroError::Propagation("invalid SRP direction"))?;
                        let area_to_mass = config.area_m2 / config.mass_kg.max(1e-9);
                        let accel_km_s2 = SOLAR_PRESSURE_N_M2 * config.srp_cr * area_to_mass / 1_000.0;
                        acc = acc + to_sat.scale(accel_km_s2);
                    }
                }
                if config.third_body {
                    acc = acc + third_body_accel(r, sun, MU_SUN_KM3_S2)?;
                    let moon = stkcraft_ephem::body_position_icrf(stkcraft_ephem::Body::Moon, tai)
                        .map_err(|_| AstroError::Propagation("Moon ephemeris unavailable"))?;
                    acc = acc + third_body_accel(r, moon, MU_MOON_KM3_S2)?;
                }
            }
            if !acc.x.is_finite() || !acc.y.is_finite() || !acc.z.is_finite() {
                return Err(AstroError::Propagation("non-finite HPOP acceleration"));
            }
            Ok(acc)
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","vector":[v.x,v.y,v.z]}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn third_body_accel(r: Vec3, body: Vec3, mu: f64) -> Result<Vec3, AstroError> {
    stkcraft_trace::function(
        "astro::third_body_accel",
        || serde_json::json!({"position_km":[r.x,r.y,r.z],"body_km":[body.x,body.y,body.z],"mu_km3_s2":mu}),
        || {
            let d = body - r;
            let d_mag = d.norm();
            let b_mag = body.norm();
            if !d_mag.is_finite() || d_mag < 1.0 || !b_mag.is_finite() || b_mag < 1.0 {
                return Err(AstroError::Propagation("invalid third-body geometry"));
            }
            Ok(d.scale(mu / (d_mag * d_mag * d_mag)) - body.scale(mu / (b_mag * b_mag * b_mag)))
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","vector":[v.x,v.y,v.z]}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn rk4_step(r: Vec3, v: Vec3, dt: f64, tai: TaiSeconds, config: &HpopConfig) -> Result<(Vec3, Vec3), AstroError> {
    stkcraft_trace::function(
        "astro::rk4_step",
        || serde_json::json!({"position_km":[r.x,r.y,r.z],"velocity_km_s":[v.x,v.y,v.z],"tai_seconds":tai.0,"config":{"gravity_degree":config.gravity_degree,"drag":config.drag,"srp":config.srp,"third_body":config.third_body,"step_s":config.step_s,"drag_cd":config.drag_cd,"srp_cr":config.srp_cr,"area_m2":config.area_m2,"mass_kg":config.mass_kg,"integrator":format!("{:?}",config.integrator),"rel_tol":config.rel_tol},"dt_s":dt}),
        || {
            let t_mid = TaiSeconds(tai.0 + dt * 0.5);
            let a1 = hpop_accel(r, v, tai, config)?;
            let r2 = r + v.scale(dt * 0.5);
            let v2 = v + a1.scale(dt * 0.5);
            let a2 = hpop_accel(r2, v2, t_mid, config)?;
            let r3 = r + v2.scale(dt * 0.5);
            let v3 = v + a2.scale(dt * 0.5);
            let a3 = hpop_accel(r3, v3, t_mid, config)?;
            let r4 = r + v3.scale(dt);
            let v4 = v + a3.scale(dt);
            let a4 = hpop_accel(r4, v4, TaiSeconds(tai.0 + dt), config)?;
            let next_r = r + (v + v2.scale(2.0) + v3.scale(2.0) + v4).scale(dt / 6.0);
            let next_v = v + (a1 + a2.scale(2.0) + a3.scale(2.0) + a4).scale(dt / 6.0);
            Ok((next_r, next_v))
        },
        |value: &Result<_, AstroError>| match value {
            Ok((r, v)) => serde_json::json!({"result":"ok","position_km":[r.x,r.y,r.z],"velocity_km_s":[v.x,v.y,v.z]}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn rkf45_step(r: Vec3, v: Vec3, dt: f64, tai: TaiSeconds, config: &HpopConfig) -> Result<((Vec3, Vec3), f64), AstroError> {
    stkcraft_trace::function(
        "astro::rkf45_step",
        || serde_json::json!({"position_km":[r.x,r.y,r.z],"velocity_km_s":[v.x,v.y,v.z],"tai_seconds":tai.0,"config":{"gravity_degree":config.gravity_degree,"drag":config.drag,"srp":config.srp,"third_body":config.third_body,"step_s":config.step_s,"drag_cd":config.drag_cd,"srp_cr":config.srp_cr,"area_m2":config.area_m2,"mass_kg":config.mass_kg,"integrator":format!("{:?}",config.integrator),"rel_tol":config.rel_tol},"dt_s":dt}),
        || {
            let t = |offset: f64| TaiSeconds(tai.0 + dt * offset);
            let acc = |rr: Vec3, vv: Vec3, offset: f64| hpop_accel(rr, vv, t(offset), config);
            let k1r = v;
            let k1v = acc(r, v, 0.0)?;
            let k2r = v + k1v.scale(dt * 0.25);
            let k2v = acc(r + k1r.scale(dt * 0.25), k2r, 0.25)?;
            let k3r = v + k1v.scale(dt * 3.0 / 32.0) + k2v.scale(dt * 9.0 / 32.0);
            let k3v = acc(r + k1r.scale(dt * 3.0 / 32.0) + k2r.scale(dt * 9.0 / 32.0), k3r, 3.0 / 8.0)?;
            let k4r = v + k1v.scale(dt * 1932.0 / 2197.0) - k2v.scale(dt * 7200.0 / 2197.0) + k3v.scale(dt * 7296.0 / 2197.0);
            let k4v = acc(r + k1r.scale(dt * 1932.0 / 2197.0) - k2r.scale(dt * 7200.0 / 2197.0) + k3r.scale(dt * 7296.0 / 2197.0), k4r, 12.0 / 13.0)?;
            let k5r = v + k1v.scale(dt * 439.0 / 216.0) - k2v.scale(dt * 8.0) + k3v.scale(dt * 3680.0 / 513.0) - k4v.scale(dt * 845.0 / 4104.0);
            let k5v = acc(
                r + k1r.scale(dt * 439.0 / 216.0) - k2r.scale(dt * 8.0) + k3r.scale(dt * 3680.0 / 513.0) - k4r.scale(dt * 845.0 / 4104.0),
                k5r,
                1.0,
            )?;
            let k6r = v - k1v.scale(dt * 8.0 / 27.0) + k2v.scale(dt * 2.0) - k3v.scale(dt * 3544.0 / 2565.0) + k4v.scale(dt * 1859.0 / 4104.0)
                - k5v.scale(dt * 11.0 / 40.0);
            let k6v = acc(
                r - k1r.scale(dt * 8.0 / 27.0) + k2r.scale(dt * 2.0) - k3r.scale(dt * 3544.0 / 2565.0) + k4r.scale(dt * 1859.0 / 4104.0)
                    - k5r.scale(dt * 11.0 / 40.0),
                k6r,
                0.5,
            )?;
            let r4 = r + (k1r.scale(25.0 / 216.0) + k3r.scale(1408.0 / 2565.0) + k4r.scale(2197.0 / 4104.0) - k5r.scale(1.0 / 5.0)).scale(dt);
            let v4 = v + (k1v.scale(25.0 / 216.0) + k3v.scale(1408.0 / 2565.0) + k4v.scale(2197.0 / 4104.0) - k5v.scale(1.0 / 5.0)).scale(dt);
            let r5 = r
                + (k1r.scale(16.0 / 135.0) + k3r.scale(6656.0 / 12825.0) + k4r.scale(28561.0 / 56430.0) - k5r.scale(9.0 / 50.0)
                    + k6r.scale(2.0 / 55.0))
                .scale(dt);
            let v5 = v
                + (k1v.scale(16.0 / 135.0) + k3v.scale(6656.0 / 12825.0) + k4v.scale(28561.0 / 56430.0) - k5v.scale(9.0 / 50.0)
                    + k6v.scale(2.0 / 55.0))
                .scale(dt);
            let scale = |a: Vec3, b: Vec3| {
                let diff = a - b;
                let mag = a.norm().max(b.norm()).max(1.0);
                diff.norm() / mag
            };
            Ok(((r5, v5), scale(r5, r4).max(scale(v5, v4))))
        },
        |value: &Result<_, AstroError>| match value {
            Ok(((r, v), error)) => {
                serde_json::json!({"result":"ok","position_km":[r.x,r.y,r.z],"velocity_km_s":[v.x,v.y,v.z],"estimated_error":error})
            }
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn hpop_state(tle: &Tle, config: &HpopConfig, minutes: f64) -> Result<State, AstroError> {
    stkcraft_trace::function(
        "astro::hpop_state",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar},"config":{"gravity_degree":config.gravity_degree,"drag":config.drag,"srp":config.srp,"third_body":config.third_body,"step_s":config.step_s,"drag_cd":config.drag_cd,"srp_cr":config.srp_cr,"area_m2":config.area_m2,"mass_kg":config.mass_kg,"integrator":format!("{:?}",config.integrator),"rel_tol":config.rel_tol},"minutes":minutes}),
        || {
            let minutes = finite_minutes(minutes)?;
            if !config.step_s.is_finite() || config.step_s <= 0.0 {
                return Err(AstroError::Propagation("HPOP step must be positive and finite"));
            }
            if ![2, 4, 8, 0].contains(&config.gravity_degree) {
                return Err(AstroError::Propagation("HPOP gravity degree must be 0, 2, 4 or 8"));
            }
            if !config.drag_cd.is_finite() || !(0.0..=5.0).contains(&config.drag_cd) {
                return Err(AstroError::Propagation("HPOP drag_cd must be finite in 0..=5"));
            }
            if !config.srp_cr.is_finite() || !(0.0..=5.0).contains(&config.srp_cr) {
                return Err(AstroError::Propagation("HPOP srp_cr must be finite in 0..=5"));
            }
            if !config.area_m2.is_finite() || !(0.0..=1.0e6).contains(&config.area_m2) || config.area_m2 <= 0.0 {
                return Err(AstroError::Propagation("HPOP area_m2 must be finite and positive"));
            }
            if !config.mass_kg.is_finite() || !(0.0..=1.0e9).contains(&config.mass_kg) || config.mass_kg <= 0.0 {
                return Err(AstroError::Propagation("HPOP mass_kg must be finite and positive"));
            }
            if !config.rel_tol.is_finite() || !(1e-14..=1e-3).contains(&config.rel_tol) {
                return Err(AstroError::Propagation("HPOP rel_tol must be finite in [1e-14, 1e-3]"));
            }
            let total_seconds = minutes.abs() * 60.0;
            let steps = (total_seconds / config.step_s).ceil();
            if !steps.is_finite() || steps > MAX_HPOP_STEPS as f64 {
                return Err(AstroError::Propagation("HPOP step limit exceeded"));
            }
            let initial = two_body_state(tle, 0.0)?;
            if minutes == 0.0 {
                return Ok(initial);
            }
            let epoch = tle_epoch_tai(tle)?;
            let direction = if minutes < 0.0 { -1.0 } else { 1.0 };
            let mut r = initial.position_km;
            let mut v = initial.velocity_km_s;
            let mut elapsed = 0.0;
            let mut remaining = total_seconds;
            let mut count = 0u64;
            match config.integrator {
                Integrator::Rk4 => {
                    while remaining > 1e-9 {
                        if count >= MAX_HPOP_STEPS {
                            return Err(AstroError::Propagation("HPOP step limit exceeded"));
                        }
                        let span = remaining.min(config.step_s);
                        let dt = span * direction;
                        let tai = TaiSeconds(epoch.tai_seconds_f64() + elapsed);
                        let (next_r, next_v) = rk4_step(r, v, dt, tai, config)?;
                        r = next_r;
                        v = next_v;
                        elapsed += dt;
                        remaining -= span;
                        count += 1;
                    }
                }
                Integrator::Rkf45 => {
                    let mut h = config.step_s;
                    while remaining > 1e-9 {
                        if count >= MAX_HPOP_STEPS {
                            return Err(AstroError::Propagation("HPOP step limit exceeded"));
                        }
                        let span = h.min(remaining).max(1e-3);
                        let dt = span * direction;
                        let tai = TaiSeconds(epoch.tai_seconds_f64() + elapsed);
                        let ((next_r, next_v), error) = rkf45_step(r, v, dt, tai, config)?;
                        count += 1;
                        if error.is_finite() && error <= 1.0 {
                            r = next_r;
                            v = next_v;
                            elapsed += dt;
                            remaining -= span;
                            let grow = (0.9 * error.max(1e-12).powf(-0.2)).clamp(0.2, 2.0);
                            h = (span * grow).clamp(1e-3, config.step_s);
                        } else {
                            let shrink = (0.9 * error.max(1e-12).powf(-0.25)).clamp(0.1, 1.0);
                            let next_h = (span * shrink).max(1e-3);
                            if next_h >= span {
                                return Err(AstroError::Propagation("RKF45 cannot meet tolerance"));
                            }
                            h = next_h;
                        }
                    }
                }
            }
            Ok(State { position_km: r, velocity_km_s: v })
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z]})
            }
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

pub fn propagate(tle: &Tle, propagator: &Propagator, minutes: f64) -> Result<State, AstroError> {
    stkcraft_trace::function(
        "astro::propagate",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar},"propagator":format!("{propagator:?}"),"minutes":minutes}),
        || {
            let minutes = finite_minutes(minutes)?;
            match propagator {
                Propagator::Sgp4 => {
                    if tle.period_minutes() >= DEEP_SPACE_PERIOD_MIN {
                        let (position_km, velocity_km_s) = Sdp4::from_tle(tle)?.state_km(minutes)?;
                        Ok(State { position_km, velocity_km_s })
                    } else {
                        let (position_km, velocity_km_s) = Sgp4::from_tle(tle)?.state_km(minutes)?;
                        Ok(State { position_km, velocity_km_s })
                    }
                }
                Propagator::TwoBody => two_body_state(tle, minutes),
                Propagator::J2 => zonal_state(tle, minutes, false),
                Propagator::J4 => zonal_state(tle, minutes, true),
                Propagator::Hpop(config) => hpop_state(tle, config, minutes),
            }
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"velocity_km_s":[v.velocity_km_s.x,v.velocity_km_s.y,v.velocity_km_s.z]})
            }
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// Geodetic subpoint (lat/lon radians, altitude km) from TEME SGP4 state transformed to ITRF.
pub fn subpoint(tle: &Tle, propagator: &Propagator, minutes: f64) -> Result<(f64, f64, f64), AstroError> {
    stkcraft_trace::function(
        "astro::subpoint",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar},"propagator":format!("{propagator:?}"),"minutes":minutes}),
        || {
            let state = propagate(tle, propagator, minutes)?;
            let epoch = tle_epoch_tai(tle)?;
            let tai = TaiSeconds(epoch.tai_seconds_f64() + minutes * 60.0);
            let eop = Eop::default();
            let ecef = transform(Frame::Teme, Frame::Ecef, state.position_km, tai, &eop)
                .map_err(|_| AstroError::Propagation("cannot transform state to Earth-fixed"))?;
            let (lat, lon, alt) = ecef_to_geodetic(ecef);
            if !lat.is_finite() || !lon.is_finite() || !alt.is_finite() {
                return Err(AstroError::Propagation("non-finite subpoint"));
            }
            Ok((lat, lon, alt))
        },
        |value: &Result<_, AstroError>| match value {
            Ok((lat, lon, alt)) => serde_json::json!({"result":"ok","latitude_rad":lat,"longitude_rad":lon,"altitude_km":alt}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ISS1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
    const ISS2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";
    const CIRC1: &str = "1 00001U 24001A   24001.50000000  .00000000  00000-0  00000-0 0  9999";
    const CIRC2: &str = "2 00001  51.6400 100.0000 0000000  90.0000 270.0000 15.50000000 12345";
    const GPS1: &str = "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999";
    const GPS2: &str = "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345";
    const V1: &str = "1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753";
    const V2: &str = "2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667";

    fn tle(l1: &str, l2: &str) -> Tle {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::tle", || stkcraft_trace::json!({"l1":"redacted", "l2":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || Tle::parse("test", l1, l2).unwrap())();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn tle_epoch_uses_utc_ordinal_calendar_and_historical_leap_offset() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::tle_epoch_uses_utc_ordinal_calendar_and_historical_leap_offset", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut elements = tle(ISS1, ISS2);
            elements.epoch_year = 2015;
            elements.epoch_day = 182.5;
            let expected = Epoch::from_utc(utc_date(2015, 7, 1).unwrap())
                .unwrap()
                .checked_add(stkcraft_time::TimeSpan::from_seconds_f64(43_200.0).unwrap())
                .unwrap();
            assert_eq!(tle_epoch_tai(&elements).unwrap(), expected);
            elements.epoch_day = 366.0;
            assert!(tle_epoch_tai(&elements).is_err(), "a common year has no ordinal day 366");
            elements.epoch_year = 2016;
            assert_eq!(tle_epoch_tai(&elements).unwrap(), Epoch::from_utc(utc_date(2016, 12, 31).unwrap()).unwrap());
            elements.epoch_day = f64::NAN;
            assert!(tle_epoch_tai(&elements).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn propagator_parse_and_print() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::propagator_parse_and_print", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(Propagator::parse("SGP4").unwrap(), Propagator::Sgp4);
            assert_eq!(Propagator::parse("two-body").unwrap(), Propagator::TwoBody);
            assert_eq!(Propagator::parse("J2").unwrap(), Propagator::J2);
            assert_eq!(Propagator::parse("j4").unwrap(), Propagator::J4);
            assert_eq!(Propagator::parse("hpop").unwrap().as_str(), "hpop");
            assert!(Propagator::parse("nope").is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn two_body_circular_radius_and_period() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::two_body_circular_radius_and_period", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(CIRC1, CIRC2);
            let start = propagate(&t, &Propagator::TwoBody, 0.0).unwrap();
            let a = (MU / ((t.mean_motion_rev_day * TAU / 86_400.0).powi(2))).cbrt();
            assert!((start.position_km.norm() - a).abs() < 1e-6);
            let period = t.period_minutes();
            let after = propagate(&t, &Propagator::TwoBody, period).unwrap();
            assert!((after.position_km - start.position_km).norm() < 1e-3);
            assert!((after.velocity_km_s - start.velocity_km_s).norm() < 1e-9);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn j2_node_regression_sign_and_magnitude() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::j2_node_regression_sign_and_magnitude", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let rate = node_precession_rate_rad_s(&t, false).unwrap();
            assert!(rate < 0.0, "prograde J2 node rate must be negative, got {rate}");
            assert!((1e-7..2e-4).contains(&rate.abs()), "rate magnitude {rate}");
            let j4 = node_precession_rate_rad_s(&t, true).unwrap();
            assert!(j4 < 0.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sgp4_state_matches_vallado_position() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::sgp4_state_matches_vallado_position", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(V1, V2);
            let state = propagate(&t, &Propagator::Sgp4, 0.0).unwrap();
            let expected = Vec3::new(7_022.465_292_66, -1_400.082_967_55, 0.039_951_55);
            assert!((state.position_km - expected).norm() < 1e-3);
            assert!(state.velocity_km_s.norm() > 0.0);
            assert!(state.velocity_km_s.norm() < 20.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sdp4_deep_space_is_finite_and_plausible() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::sdp4_deep_space_is_finite_and_plausible", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(GPS1, GPS2);
            assert!(t.period_minutes() >= DEEP_SPACE_PERIOD_MIN);
            let state = propagate(&t, &Propagator::Sgp4, 1_440.0).unwrap();
            let radius = state.position_km.norm();
            assert!(radius.is_finite());
            assert!((15_000.0..40_000.0).contains(&radius), "GPS radius {radius}");
            let other = propagate(&t, &Propagator::Sgp4, 2_880.0).unwrap();
            assert!(other.position_km.norm().is_finite());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_central_matches_two_body_and_conserves_energy() {
        let __trace =
            stkcraft_trace::begin("crates::astro::src::propagator::hpop_central_matches_two_body_and_conserves_energy", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(CIRC1, CIRC2);
            let config = HpopConfig { gravity_degree: 0, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
            let start = propagate(&t, &Propagator::TwoBody, 0.0).unwrap();
            let two = propagate(&t, &Propagator::TwoBody, 60.0).unwrap();
            let hpop = propagate(&t, &Propagator::Hpop(config), 60.0).unwrap();
            assert!((hpop.position_km - two.position_km).norm() < 1.0, "HPOP vs two-body: {:?}", hpop.position_km - two.position_km);
            let energy = |s: &State| 0.5 * s.velocity_km_s.norm().powi(2) - MU / s.position_km.norm();
            let e0 = energy(&start);
            let e1 = energy(&hpop);
            assert!(((e1 - e0) / e0.abs()).abs() < 1e-9, "energy drift {}", (e1 - e0) / e0.abs());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_degree4_and_degree8_are_finite() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_degree4_and_degree8_are_finite", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            for gravity_degree in [4, 8] {
                let config = HpopConfig { gravity_degree, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
                let state = propagate(&t, &Propagator::Hpop(config), 10.0).unwrap();
                assert!(state.position_km.norm().is_finite());
                assert!(state.velocity_km_s.norm().is_finite());
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn j4_propagator_is_finite() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::j4_propagator_is_finite", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let state = propagate(&t, &Propagator::J4, 120.0).unwrap();
            assert!(state.position_km.norm().is_finite());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_with_perturbations_is_finite() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_with_perturbations_is_finite", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let config = HpopConfig { gravity_degree: 2, drag: true, srp: true, third_body: true, step_s: 10.0, ..HpopConfig::default() };
            let state = propagate(&t, &Propagator::Hpop(config), 30.0).unwrap();
            let radius = state.position_km.norm();
            assert!(radius.is_finite());
            assert!((6_000.0..8_000.0).contains(&radius), "radius {radius}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_j2_only_matches_analytic_j2() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_j2_only_matches_analytic_j2", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let config = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 5.0, ..HpopConfig::default() };
            let hpop = propagate(&t, &Propagator::Hpop(config), 1.0).unwrap();
            let analytic = propagate(&t, &Propagator::J2, 1.0).unwrap();
            assert!((hpop.position_km - analytic.position_km).norm() < 0.5, "diff={:?}", hpop.position_km - analytic.position_km);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_degree8_converges_and_is_finite() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_degree8_converges_and_is_finite", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let base = HpopConfig { gravity_degree: 4, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
            let high = HpopConfig { gravity_degree: 8, ..base };
            let a = propagate(&t, &Propagator::Hpop(base), 30.0).unwrap();
            let b = propagate(&t, &Propagator::Hpop(high), 30.0).unwrap();
            assert!(a.position_km.norm().is_finite());
            assert!(b.position_km.norm().is_finite());
            assert!((a.position_km - b.position_km).norm() < 100.0, "degree difference too large");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_drag_cd_changes_position() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_drag_cd_changes_position", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let base =
                HpopConfig { gravity_degree: 4, drag: true, srp: false, third_body: false, step_s: 10.0, drag_cd: 0.5, ..HpopConfig::default() };
            let strong = HpopConfig { drag_cd: 3.0, ..base };
            let a = propagate(&t, &Propagator::Hpop(base), 120.0).unwrap();
            let b = propagate(&t, &Propagator::Hpop(strong), 120.0).unwrap();
            assert!((a.position_km - b.position_km).norm() > 0.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_srp_area_and_mass_change_position() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_srp_area_and_mass_change_position", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let base = HpopConfig {
                gravity_degree: 4,
                drag: false,
                srp: true,
                third_body: false,
                step_s: 10.0,
                area_m2: 1.0,
                mass_kg: 1_000.0,
                ..HpopConfig::default()
            };
            let larger = HpopConfig { area_m2: 100.0, ..base };
            let a = propagate(&t, &Propagator::Hpop(base), 120.0).unwrap();
            let b = propagate(&t, &Propagator::Hpop(larger), 120.0).unwrap();
            assert!((a.position_km - b.position_km).norm() > 0.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_rejects_bad_force_parameters() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_rejects_bad_force_parameters", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let base = HpopConfig::default();
            for config in [
                HpopConfig { drag_cd: -1.0, ..base },
                HpopConfig { srp_cr: f64::NAN, ..base },
                HpopConfig { area_m2: 0.0, ..base },
                HpopConfig { mass_kg: 0.0, ..base },
            ] {
                assert!(propagate(&t, &Propagator::Hpop(config), 1.0).is_err());
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_rejects_bad_steps() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_rejects_bad_steps", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let bad = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 0.0, ..HpopConfig::default() };
            assert!(propagate(&t, &Propagator::Hpop(bad), 10.0).is_err());
            let tiny = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 1e-6, ..HpopConfig::default() };
            assert!(propagate(&t, &Propagator::Hpop(tiny), 1_000.0).is_err());
            let bad_degree = HpopConfig { gravity_degree: 3, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
            assert!(propagate(&t, &Propagator::Hpop(bad_degree), 10.0).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn subpoint_is_in_range() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::subpoint_is_in_range", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let (lat, lon, alt) = subpoint(&t, &Propagator::Sgp4, 0.0).unwrap();
            assert!((-std::f64::consts::FRAC_PI_2..=std::f64::consts::FRAC_PI_2).contains(&lat));
            assert!((-std::f64::consts::PI..=std::f64::consts::PI).contains(&lon));
            assert!((300.0..600.0).contains(&alt), "altitude {alt}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_rkf45_matches_rk4() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_rkf45_matches_rk4", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            let base = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
            let rk4 = propagate(&t, &Propagator::Hpop(base), 20.0).unwrap();
            let rkf = propagate(&t, &Propagator::Hpop(HpopConfig { integrator: Integrator::Rkf45, rel_tol: 1e-11, ..base }), 20.0).unwrap();
            assert!((rk4.position_km - rkf.position_km).norm() < 0.1, "rk4 vs rkf45: {}", (rk4.position_km - rkf.position_km).norm());
            assert!((rk4.velocity_km_s - rkf.velocity_km_s).norm() < 1e-6);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hpop_rkf45_rejects_bad_tolerance() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::hpop_rkf45_rejects_bad_tolerance", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            for rel_tol in [0.0, f64::NAN, 1e-2] {
                let config = HpopConfig { gravity_degree: 2, integrator: Integrator::Rkf45, rel_tol, ..HpopConfig::default() };
                assert!(propagate(&t, &Propagator::Hpop(config), 1.0).is_err());
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn invalid_time_is_an_error() {
        let __trace = stkcraft_trace::begin("crates::astro::src::propagator::invalid_time_is_an_error", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(ISS1, ISS2);
            assert!(propagate(&t, &Propagator::TwoBody, f64::NAN).is_err());
            assert!(propagate(&t, &Propagator::Sgp4, f64::INFINITY).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
