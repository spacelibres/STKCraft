//! Propagators and states for M3. SGP4 reuses the near-Earth implementation in sgp4.rs; deep
//! space uses a truncated, publicly described lunisolar-secular model (not the full SDP4
//! resonance/periodic series). HPOP is a fixed-step RK4 numerical model with simplified forces.

use stkcraft_frames::{Eop, Frame, ecef_to_geodetic, transform};
use stkcraft_math::{Mat3, Vec3};
use stkcraft_time::{TaiSeconds, tai_from_utc, utc_date};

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
const AREA_TO_MASS_M2_KG: f64 = 0.02;
const DRAG_CD: f64 = 2.2;
const SRP_CR: f64 = 1.5;

/// Cartesian state in km and km/s. TLE-backed propagators return TEME-like inertial axes;
/// HPOP integrates in the same inertial axes and uses ICRF third-body positions approximately.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub position_km: Vec3,
    pub velocity_km_s: Vec3,
}

/// HPOP configuration. Gravity degree 2 uses J2; degree 4 adds a truncated J4 term; degree 8
/// currently falls back to that J2+J4 placeholder instead of an 8x8 C/S field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HpopConfig {
    pub gravity_degree: u8,
    pub drag: bool,
    pub srp: bool,
    pub third_body: bool,
    pub step_s: f64,
}

impl Default for HpopConfig {
    fn default() -> Self {
        Self { gravity_degree: 4, drag: false, srp: false, third_body: false, step_s: 10.0 }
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
        match self {
            Self::Sgp4 => "sgp4",
            Self::TwoBody => "two_body",
            Self::J2 => "j2",
            Self::J4 => "j4",
            Self::Hpop(_) => "hpop",
        }
    }

    pub fn parse(text: &str) -> Result<Self, AstroError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "sgp4" => Ok(Self::Sgp4),
            "two_body" | "twobody" | "two-body" => Ok(Self::TwoBody),
            "j2" => Ok(Self::J2),
            "j4" => Ok(Self::J4),
            "hpop" => Ok(Self::Hpop(HpopConfig::default())),
            _ => Err(AstroError::Propagation("unknown propagator")),
        }
    }
}

fn finite_minutes(minutes: f64) -> Result<f64, AstroError> {
    if minutes.is_finite() { Ok(minutes) } else { Err(AstroError::Propagation("propagation time must be finite")) }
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
}

fn state_from_angles(a: f64, e: f64, incl: f64, raan: f64, argp: f64, mean: f64) -> Result<State, AstroError> {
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
}

fn two_body_state(tle: &Tle, minutes: f64) -> Result<State, AstroError> {
    let minutes = finite_minutes(minutes)?;
    let el = base_elements(tle)?;
    state_from_angles(el.a, el.e, el.incl, el.raan, el.argp, el.m0 + el.n * minutes * 60.0)
}

struct ZonalRates {
    raan: f64,
    argp: f64,
    mean: f64,
}

fn zonal_rates(tle: &Tle, j4: bool) -> Result<ZonalRates, AstroError> {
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
}

/// Nodal regression rate (rad/s) from J2 (or the truncated J2+J4 model).
pub fn node_precession_rate_rad_s(tle: &Tle, j4: bool) -> Result<f64, AstroError> {
    Ok(zonal_rates(tle, j4)?.raan)
}

fn zonal_state(tle: &Tle, minutes: f64, j4: bool) -> Result<State, AstroError> {
    let minutes = finite_minutes(minutes)?;
    let el = base_elements(tle)?;
    let rates = zonal_rates(tle, j4)?;
    let t = minutes * 60.0;
    state_from_angles(el.a, el.e, el.incl, el.raan + rates.raan * t, el.argp + rates.argp * t, el.m0 + rates.mean * t)
}

fn tle_epoch_tai(tle: &Tle) -> Result<TaiSeconds, AstroError> {
    let jan1 = utc_date(tle.epoch_year, 1, 1).map_err(|_| AstroError::InvalidTle("TLE epoch year"))?;
    let base = tai_from_utc(jan1);
    Ok(TaiSeconds(base.0 + (tle.epoch_day - 1.0) * 86_400.0))
}

fn lunisolar_rates(tle: &Tle, a: f64, e: f64, incl: f64, n: f64) -> Result<(f64, f64, f64), AstroError> {
    let epoch = tle_epoch_tai(tle)?;
    let sun =
        stkcraft_ephem::body_position_icrf(stkcraft_ephem::Body::Sun, epoch).map_err(|_| AstroError::Propagation("Sun ephemeris unavailable"))?;
    let moon =
        stkcraft_ephem::body_position_icrf(stkcraft_ephem::Body::Moon, epoch).map_err(|_| AstroError::Propagation("Moon ephemeris unavailable"))?;
    let k_sun = (MU_SUN_KM3_S2 / MU) * (a / sun.norm().max(1.0)).powi(3);
    let k_moon = (MU_MOON_KM3_S2 / MU) * (a / moon.norm().max(1.0)).powi(3);
    let k = k_sun + k_moon;
    let ci = incl.cos();
    let c2 = ci * ci;
    let raan = -1.5 * n * k * ci;
    let argp = 0.75 * n * k * (5.0 * c2 - 1.0);
    let mean = 0.75 * n * k * (1.0 - e * e).max(0.0).sqrt() * (3.0 * c2 - 1.0);
    Ok((raan, argp, mean))
}

/// Truncated deep-space propagation: J2 secular plus averaged solar/lunar secular rates.
/// This is deliberately not the full SDP4 resonance and periodic series; see the crate docs.
fn sdp4_state(tle: &Tle, minutes: f64) -> Result<State, AstroError> {
    let minutes = finite_minutes(minutes)?;
    let el = base_elements(tle)?;
    let j2 = zonal_rates(tle, false)?;
    let (raan_lp, argp_lp, mean_lp) = lunisolar_rates(tle, el.a, el.e, el.incl, el.n)?;
    let t = minutes * 60.0;
    state_from_angles(el.a, el.e, el.incl, el.raan + (j2.raan + raan_lp) * t, el.argp + (j2.argp + argp_lp) * t, el.m0 + (j2.mean + mean_lp) * t)
}

fn hpop_accel(r: Vec3, v: Vec3, tai: TaiSeconds, config: &HpopConfig) -> Result<Vec3, AstroError> {
    let r2 = r.x * r.x + r.y * r.y + r.z * r.z;
    let r_mag = r2.sqrt();
    if !r_mag.is_finite() || r_mag < 1.0 {
        return Err(AstroError::Propagation("HPOP radius became invalid"));
    }
    let mut acc = r.scale(-MU / (r_mag * r_mag * r_mag));
    if config.gravity_degree >= 2 {
        let z2 = r.z * r.z / r2;
        let factor = -1.5 * J2 * MU * RE_KM * RE_KM / r_mag.powi(5);
        acc = Vec3::new(acc.x + factor * r.x * (1.0 - 5.0 * z2), acc.y + factor * r.y * (1.0 - 5.0 * z2), acc.z + factor * r.z * (3.0 - 5.0 * z2));
        if config.gravity_degree >= 4 {
            // Truncated J4 zonal term (no tesseral C/S field). Degree 8 still falls back to
            // this J2+J4 placeholder until the 8x8 gravity model lands.
            let z = r.z;
            let z2 = z * z;
            let f = 35.0 * z2 * z2 - 30.0 * z2 * r2 + 3.0 * r2 * r2;
            let c4 = MU * J4 * RE_KM.powi(4) / 8.0;
            let r9 = r_mag.powi(9);
            let r11 = r9 * r2;
            let common = -9.0 * f / r11;
            acc = Vec3::new(
                acc.x + c4 * (r.x * ((12.0 * r2 - 60.0 * z2) / r9 + common)),
                acc.y + c4 * (r.y * ((12.0 * r2 - 60.0 * z2) / r9 + common)),
                acc.z + c4 * ((140.0 * z2 * z - 48.0 * z * r2) / r9 + common * z),
            );
        }
    }
    if config.drag {
        let altitude_m = ((r_mag - RE_KM) * 1_000.0).max(0.0);
        let density = 1.225 * (-altitude_m / 8_500.0).exp();
        let speed = v.norm();
        let accel_m_s2 = -0.5 * density * DRAG_CD * AREA_TO_MASS_M2_KG * speed * speed;
        if accel_m_s2.is_finite() {
            let dv = v.scale(accel_m_s2 / 1_000.0 / speed.max(1e-9));
            acc = acc + dv;
        }
    }
    if config.srp || config.third_body {
        let sun =
            stkcraft_ephem::body_position_icrf(stkcraft_ephem::Body::Sun, tai).map_err(|_| AstroError::Propagation("Sun ephemeris unavailable"))?;
        let sun_dist = sun.norm().max(1.0);
        let sun_unit = sun.scale(1.0 / sun_dist);
        if config.srp {
            let projection = r.x * sun_unit.x + r.y * sun_unit.y + r.z * sun_unit.z;
            let perpendicular = r - sun_unit.scale(projection);
            let in_shadow = projection < 0.0 && perpendicular.norm() < RE_KM;
            if !in_shadow {
                let to_sat = (r - sun).normalized().ok_or(AstroError::Propagation("invalid SRP direction"))?;
                let accel_km_s2 = SOLAR_PRESSURE_N_M2 * SRP_CR * AREA_TO_MASS_M2_KG / 1_000.0;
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
}

fn third_body_accel(r: Vec3, body: Vec3, mu: f64) -> Result<Vec3, AstroError> {
    let d = body - r;
    let d_mag = d.norm();
    let b_mag = body.norm();
    if !d_mag.is_finite() || d_mag < 1.0 || !b_mag.is_finite() || b_mag < 1.0 {
        return Err(AstroError::Propagation("invalid third-body geometry"));
    }
    Ok(d.scale(mu / (d_mag * d_mag * d_mag)) - body.scale(mu / (b_mag * b_mag * b_mag)))
}

fn rk4_step(r: Vec3, v: Vec3, dt: f64, tai: TaiSeconds, config: &HpopConfig) -> Result<(Vec3, Vec3), AstroError> {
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
}

fn hpop_state(tle: &Tle, config: &HpopConfig, minutes: f64) -> Result<State, AstroError> {
    let minutes = finite_minutes(minutes)?;
    if !config.step_s.is_finite() || config.step_s <= 0.0 {
        return Err(AstroError::Propagation("HPOP step must be positive and finite"));
    }
    if ![2, 4, 8, 0].contains(&config.gravity_degree) {
        return Err(AstroError::Propagation("HPOP gravity degree must be 0, 2, 4 or 8"));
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
    while remaining > 1e-9 {
        if count >= MAX_HPOP_STEPS {
            return Err(AstroError::Propagation("HPOP step limit exceeded"));
        }
        let dt = remaining.min(config.step_s) * direction;
        let tai = TaiSeconds(epoch.0 + elapsed);
        let (next_r, next_v) = rk4_step(r, v, dt, tai, config)?;
        r = next_r;
        v = next_v;
        elapsed += dt;
        remaining -= dt.abs();
        count += 1;
    }
    Ok(State { position_km: r, velocity_km_s: v })
}

pub fn propagate(tle: &Tle, propagator: &Propagator, minutes: f64) -> Result<State, AstroError> {
    let minutes = finite_minutes(minutes)?;
    match propagator {
        Propagator::Sgp4 => {
            if tle.period_minutes() >= DEEP_SPACE_PERIOD_MIN {
                sdp4_state(tle, minutes)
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
}

/// Geodetic subpoint (lat/lon radians, altitude km) from TEME SGP4 state transformed to ITRF.
pub fn subpoint(tle: &Tle, propagator: &Propagator, minutes: f64) -> Result<(f64, f64, f64), AstroError> {
    let state = propagate(tle, propagator, minutes)?;
    let epoch = tle_epoch_tai(tle)?;
    let tai = TaiSeconds(epoch.0 + minutes * 60.0);
    let eop = Eop::default();
    let ecef = transform(Frame::Teme, Frame::Ecef, state.position_km, tai, &eop)
        .map_err(|_| AstroError::Propagation("cannot transform state to Earth-fixed"))?;
    let (lat, lon, alt) = ecef_to_geodetic(ecef);
    if !lat.is_finite() || !lon.is_finite() || !alt.is_finite() {
        return Err(AstroError::Propagation("non-finite subpoint"));
    }
    Ok((lat, lon, alt))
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
        Tle::parse("test", l1, l2).unwrap()
    }

    #[test]
    fn propagator_parse_and_print() {
        assert_eq!(Propagator::parse("SGP4").unwrap(), Propagator::Sgp4);
        assert_eq!(Propagator::parse("two-body").unwrap(), Propagator::TwoBody);
        assert_eq!(Propagator::parse("J2").unwrap(), Propagator::J2);
        assert_eq!(Propagator::parse("j4").unwrap(), Propagator::J4);
        assert_eq!(Propagator::parse("hpop").unwrap().as_str(), "hpop");
        assert!(Propagator::parse("nope").is_err());
    }

    #[test]
    fn two_body_circular_radius_and_period() {
        let t = tle(CIRC1, CIRC2);
        let start = propagate(&t, &Propagator::TwoBody, 0.0).unwrap();
        let a = (MU / ((t.mean_motion_rev_day * TAU / 86_400.0).powi(2))).cbrt();
        assert!((start.position_km.norm() - a).abs() < 1e-6);
        let period = t.period_minutes();
        let after = propagate(&t, &Propagator::TwoBody, period).unwrap();
        assert!((after.position_km - start.position_km).norm() < 1e-3);
        assert!((after.velocity_km_s - start.velocity_km_s).norm() < 1e-9);
    }

    #[test]
    fn j2_node_regression_sign_and_magnitude() {
        let t = tle(ISS1, ISS2);
        let rate = node_precession_rate_rad_s(&t, false).unwrap();
        assert!(rate < 0.0, "prograde J2 node rate must be negative, got {rate}");
        assert!((1e-7..2e-4).contains(&rate.abs()), "rate magnitude {rate}");
        let j4 = node_precession_rate_rad_s(&t, true).unwrap();
        assert!(j4 < 0.0);
    }

    #[test]
    fn sgp4_state_matches_vallado_position() {
        let t = tle(V1, V2);
        let state = propagate(&t, &Propagator::Sgp4, 0.0).unwrap();
        let expected = Vec3::new(7_022.465_292_66, -1_400.082_967_55, 0.039_951_55);
        assert!((state.position_km - expected).norm() < 1e-3);
        assert!(state.velocity_km_s.norm() > 0.0);
        assert!(state.velocity_km_s.norm() < 20.0);
    }

    #[test]
    fn sdp4_deep_space_is_finite_and_plausible() {
        let t = tle(GPS1, GPS2);
        assert!(t.period_minutes() >= DEEP_SPACE_PERIOD_MIN);
        let state = propagate(&t, &Propagator::Sgp4, 1_440.0).unwrap();
        let radius = state.position_km.norm();
        assert!(radius.is_finite());
        assert!((15_000.0..40_000.0).contains(&radius), "GPS radius {radius}");
        let other = propagate(&t, &Propagator::Sgp4, 2_880.0).unwrap();
        assert!(other.position_km.norm().is_finite());
    }

    #[test]
    fn hpop_central_matches_two_body_and_conserves_energy() {
        let t = tle(CIRC1, CIRC2);
        let config = HpopConfig { gravity_degree: 0, drag: false, srp: false, third_body: false, step_s: 10.0 };
        let start = propagate(&t, &Propagator::TwoBody, 0.0).unwrap();
        let two = propagate(&t, &Propagator::TwoBody, 60.0).unwrap();
        let hpop = propagate(&t, &Propagator::Hpop(config), 60.0).unwrap();
        assert!((hpop.position_km - two.position_km).norm() < 1.0, "HPOP vs two-body: {:?}", hpop.position_km - two.position_km);
        let energy = |s: &State| 0.5 * s.velocity_km_s.norm().powi(2) - MU / s.position_km.norm();
        let e0 = energy(&start);
        let e1 = energy(&hpop);
        assert!(((e1 - e0) / e0.abs()).abs() < 1e-9, "energy drift {}", (e1 - e0) / e0.abs());
    }

    #[test]
    fn hpop_degree4_and_degree8_are_finite() {
        let t = tle(ISS1, ISS2);
        for gravity_degree in [4, 8] {
            let config = HpopConfig { gravity_degree, drag: false, srp: false, third_body: false, step_s: 10.0 };
            let state = propagate(&t, &Propagator::Hpop(config), 10.0).unwrap();
            assert!(state.position_km.norm().is_finite());
            assert!(state.velocity_km_s.norm().is_finite());
        }
    }

    #[test]
    fn j4_propagator_is_finite() {
        let t = tle(ISS1, ISS2);
        let state = propagate(&t, &Propagator::J4, 120.0).unwrap();
        assert!(state.position_km.norm().is_finite());
    }

    #[test]
    fn hpop_with_perturbations_is_finite() {
        let t = tle(ISS1, ISS2);
        let config = HpopConfig { gravity_degree: 2, drag: true, srp: true, third_body: true, step_s: 10.0 };
        let state = propagate(&t, &Propagator::Hpop(config), 30.0).unwrap();
        let radius = state.position_km.norm();
        assert!(radius.is_finite());
        assert!((6_000.0..8_000.0).contains(&radius), "radius {radius}");
    }

    #[test]
    fn hpop_rejects_bad_steps() {
        let t = tle(ISS1, ISS2);
        let bad = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 0.0 };
        assert!(propagate(&t, &Propagator::Hpop(bad), 10.0).is_err());
        let tiny = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 1e-6 };
        assert!(propagate(&t, &Propagator::Hpop(tiny), 1_000.0).is_err());
        let bad_degree = HpopConfig { gravity_degree: 3, drag: false, srp: false, third_body: false, step_s: 10.0 };
        assert!(propagate(&t, &Propagator::Hpop(bad_degree), 10.0).is_err());
    }

    #[test]
    fn subpoint_is_in_range() {
        let t = tle(ISS1, ISS2);
        let (lat, lon, alt) = subpoint(&t, &Propagator::Sgp4, 0.0).unwrap();
        assert!((-std::f64::consts::FRAC_PI_2..=std::f64::consts::FRAC_PI_2).contains(&lat));
        assert!((-std::f64::consts::PI..=std::f64::consts::PI).contains(&lon));
        assert!((300.0..600.0).contains(&alt), "altitude {alt}");
    }

    #[test]
    fn invalid_time_is_an_error() {
        let t = tle(ISS1, ISS2);
        assert!(propagate(&t, &Propagator::TwoBody, f64::NAN).is_err());
        assert!(propagate(&t, &Propagator::Sgp4, f64::INFINITY).is_err());
    }
}
