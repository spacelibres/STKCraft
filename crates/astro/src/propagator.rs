//! TLE propagation in TEME. SGP4 selects its deep-space perturbations
//! after recovering mean motion. HPOP uses RK4 or adaptive RKF45 with simplified forces.

use crate::drag::HpopForces;
use stkcraft_frames::{EarthRotation, Eop, Frame, FrameError, ecef_to_geodetic, transform};
use stkcraft_math::Vec3;
#[cfg(test)]
use stkcraft_time::utc_date;
use stkcraft_time::{Epoch, TimeSpan};

use crate::sgp4::Sgp4;
use crate::{AstroError, HpopAtmosphere, HpopConfig, Integrator, PropagatorKind, Tle};

const TAU: f64 = std::f64::consts::TAU;
const MU: f64 = stkcraft_math::WGS84_MU_KM3_S2;
const RE_KM: f64 = stkcraft_math::WGS84_A_KM;
const J2: f64 = 1.082_626_68e-3;
const J4: f64 = -1.620_429_99e-6;
const MAX_HPOP_STEPS: u64 = 200_000;

/// Cartesian state in km and km/s. TLE-backed propagators return TEME.
/// The simplified HPOP integrator treats these axes as inertial and
/// rotates each celestial force input into TEME at the trial epoch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub position_km: Vec3,
    pub velocity_km_s: Vec3,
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
    /// Build the runtime model from the public TLE model identifier.
    pub fn from_kind(kind: PropagatorKind, options: Option<HpopConfig>) -> Result<Self, AstroError> {
        let result = match (kind, options) {
            (PropagatorKind::Hpop, config) => Ok(Self::Hpop(config.unwrap_or_default())),
            (_, Some(_)) => Err(AstroError::Propagation("HPOP options require the hpop propagator")),
            (PropagatorKind::Sgp4, None) => Ok(Self::Sgp4),
            (PropagatorKind::TwoBody, None) => Ok(Self::TwoBody),
            (PropagatorKind::J2, None) => Ok(Self::J2),
            (PropagatorKind::J4, None) => Ok(Self::J4),
        };
        stkcraft_trace::function_result("astro::Propagator::from_kind", || {
            stkcraft_trace::json!({"input":{"model":kind,"options":options},"output":{"model":result.as_ref().ok().map(Self::as_str)},
                "error":result.is_err()})
        });
        result
    }

    /// Canonical project identifier. Traced by from_kind, parse and propagate.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Sgp4 => PropagatorKind::Sgp4,
            Self::TwoBody => PropagatorKind::TwoBody,
            Self::J2 => PropagatorKind::J2,
            Self::J4 => PropagatorKind::J4,
            Self::Hpop(_) => PropagatorKind::Hpop,
        }
        .as_str()
    }

    pub fn parse(text: &str) -> Result<Self, AstroError> {
        let result = PropagatorKind::parse(text).ok_or(AstroError::Propagation("unknown propagator")).and_then(|kind| Self::from_kind(kind, None));
        stkcraft_trace::function_result(
            "astro::Propagator::parse",
            || stkcraft_trace::json!({"input":{"bytes":text.len()},"output":{"model":result.as_ref().ok().map(Self::as_str)},"error":result.is_err()}),
        );
        result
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
    let result = tle.mean_orbit().and_then(|orbit| {
        let e = tle.eccentricity;
        if !(0.0..1.0).contains(&e) || ![tle.inclination_deg, tle.raan_deg, tle.arg_perigee_deg, tle.mean_anomaly_deg].into_iter().all(f64::is_finite)
        {
            return Err(AstroError::Propagation("invalid TLE mean elements"));
        }
        Ok(Elements {
            a: orbit.semi_major_axis_km,
            e,
            incl: tle.inclination_deg.to_radians(),
            raan: tle.raan_deg.to_radians(),
            argp: tle.arg_perigee_deg.to_radians(),
            m0: tle.mean_anomaly_deg.to_radians(),
            n: orbit.mean_motion_rad_s,
        })
    });
    stkcraft_trace::function_result("astro::propagator::base_elements", || {
        stkcraft_trace::json!({
            "input":{"source":"TLE","frame":"TEME","e":tle.eccentricity,"rev_day":tle.mean_motion_rev_day,
                     "inclination_deg":tle.inclination_deg,"node_deg":tle.raan_deg,"periapsis_deg":tle.arg_perigee_deg,"mean_deg":tle.mean_anomaly_deg},
            "output":result.as_ref().ok().map(|el|stkcraft_trace::json!({"a_km":el.a,"n_rad_s":el.n,"inclination_rad":el.incl,"node_rad":el.raan,"periapsis_rad":el.argp,"mean_rad":el.m0})),
            "error":result.as_ref().err().map(ToString::to_string)
        })
    });
    result
}

fn state_from_angles(a: f64, e: f64, incl: f64, raan: f64, argp: f64, mean: f64) -> Result<State, AstroError> {
    // A huge finite time can leave a finite angle but no fractional
    // revolution. Do not interpret its remainder as a physical phase.
    let result = if [incl, raan, argp, mean].into_iter().all(|angle| (angle / TAU).abs() < stkcraft_frames::TURN_LIMIT_EXCLUSIVE) {
        stkcraft_mathlib::formulas::orbit::elements_to_state(a, e, incl, raan, argp, mean, MU)
            .map(|[x, y, z, vx, vy, vz]| State { position_km: Vec3::new(x, y, z), velocity_km_s: Vec3::new(vx, vy, vz) })
            .ok_or(AstroError::Propagation("invalid or unresolved elliptic state"))
    } else {
        Err(AstroError::Propagation("elliptic phase cannot be resolved"))
    };
    stkcraft_trace::function_result("astro::propagator::state_from_angles", || {
        stkcraft_trace::json!({
            "input":{"formula":"orbit.twobody.elements","a_km":a,"e":e,"inclination_rad":incl,"node_rad":raan,"periapsis_rad":argp,"mean_rad":mean,"mu_km3_s2":MU,"frame":"tle_reference_axes"},
            "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"position_km":[s.position_km.x,s.position_km.y,s.position_km.z],"velocity_km_s":[s.velocity_km_s.x,s.velocity_km_s.y,s.velocity_km_s.z]})),
            "error":result.is_err()
        })
    });
    result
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

fn zonal_rates(el: &Elements, j4: bool) -> Result<ZonalRates, AstroError> {
    let p = el.a * (1. - el.e * el.e);
    let result = (|| {
        // The third component is only the perturbation. Add the Keplerian
        // rate once, as in MIT 12.540 (2012), lecture 5, slide 14.
        let [mut raan, mut argp, drift] = stkcraft_mathlib::formulas::orbit::j2_secular_rates(J2, RE_KM, p, el.n, el.incl, el.e)
            .ok_or(AstroError::Propagation("invalid J2 secular elements"))?;
        let mut mean = el.n + drift;
        if j4 {
            // Preserve the legacy truncated J4 correction independently of
            // the first-order J2 kernel. This is not degree-four gravity.
            let (si, ci) = el.incl.sin_cos();
            let c2 = ci * ci;
            let ratio2 = (RE_KM / p).powi(2);
            let correction = 1. + 0.375 * (J4 / J2) * ratio2 * (7. * c2 - 4.);
            raan *= correction;
            argp *= correction;
            mean += (9. / 32.) * J4 * el.n * ratio2 * ratio2 * (3. * c2 - 1.) * si * si;
        }
        if ![raan, argp, mean].into_iter().all(f64::is_finite) {
            return Err(AstroError::Propagation("non-finite zonal rates"));
        }
        Ok(ZonalRates { raan, argp, mean })
    })();
    stkcraft_trace::function_result("astro::propagator::zonal_rates", || {
        stkcraft_trace::json!({
            "input":{"source":"TLE","frame":"TEME","kernel":"mathlib::orbit::j2_secular_rates","j2":J2,
                "truncated_j4":j4.then_some(J4),"radius_km":RE_KM,"p_km":p,"n_rad_s":el.n,"inclination_rad":el.incl,"e":el.e},
            "output":result.as_ref().ok().map(|v|stkcraft_trace::json!({"node_rad_s":v.raan,"periapsis_rad_s":v.argp,"total_mean_rad_s":v.mean})),
            "error":result.is_err()
        })
    });
    result
}

/// Nodal regression rate (rad/s) from J2 (or the truncated J2+J4 model).
pub fn node_precession_rate_rad_s(tle: &Tle, j4: bool) -> Result<f64, AstroError> {
    let result = base_elements(tle).and_then(|el| zonal_rates(&el, j4)).map(|v| v.raan);
    stkcraft_trace::function_result("astro::node_precession_rate_rad_s", || {
        stkcraft_trace::json!({
            "input":{"source":"TLE","frame":"TEME","rev_day":tle.mean_motion_rev_day,"inclination_deg":tle.inclination_deg,
                     "e":tle.eccentricity,"truncated_j4":j4},
            "output":{"node_rad_s":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result
}

fn zonal_state(tle: &Tle, minutes: f64, j4: bool) -> Result<State, AstroError> {
    let result = (|| {
        let t = finite_minutes(minutes)? * 60.;
        let el = base_elements(tle)?;
        let rates = zonal_rates(&el, j4)?;
        state_from_angles(el.a, el.e, el.incl, el.raan + rates.raan * t, el.argp + rates.argp * t, el.m0 + rates.mean * t)
    })();
    stkcraft_trace::function_result("astro::propagator::zonal_state", || {
        stkcraft_trace::json!({
            "input":{"source":"TLE","minutes_after_tle_epoch":minutes,"truncated_j4":j4,"rev_day":tle.mean_motion_rev_day,
                "inclination_deg":tle.inclination_deg,"node_deg":tle.raan_deg,"periapsis_deg":tle.arg_perigee_deg,"mean_deg":tle.mean_anomaly_deg,"e":tle.eccentricity},
            "output":{"frame":"TEME","position_km":result.as_ref().ok().map(|s|[s.position_km.x,s.position_km.y,s.position_km.z]),
                "keplerian_velocity_km_s":result.as_ref().ok().map(|s|[s.velocity_km_s.x,s.velocity_km_s.y,s.velocity_km_s.z])},"error":result.is_err()
        })
    });
    result
}

/// TLE reference instant on the shared TAI timeline. Propagation durations and
/// HPOP force evaluation must use this same epoch rather than a scenario epoch.
pub fn tle_epoch_tai(tle: &Tle) -> Result<Epoch, AstroError> {
    // Each tick of a standard DDD.dddddddd TLE field is exactly 864,000 ns.
    // Recover it from the original decimal digits before a binary64 day can
    // move the epoch by a nanosecond. A caller may edit the public epoch_day
    // independently, so stale text must never override the supplied value.
    let fraction = tle.line1.get(20..32).and_then(|field| {
        let (ordinal, digits) = field.split_once('.')?;
        if ordinal.len() != 3
            || digits.len() != 8
            || !digits.bytes().all(|b| b.is_ascii_digit())
            || field.trim().parse::<f64>().ok()? != tle.epoch_day
        {
            return None;
        }
        digits.parse::<u32>().ok()
    });
    let result = (|| {
        if let Some(ticks) = fraction {
            let midnight = stkcraft_time::epoch_from_utc_ordinal(tle.epoch_year, tle.epoch_day.floor())?;
            midnight.checked_add(TimeSpan::from_nanoseconds(i128::from(ticks) * 864_000))
        } else {
            stkcraft_time::epoch_from_utc_ordinal(tle.epoch_year, tle.epoch_day)
        }
    })()
    .map_err(|_| AstroError::InvalidTle("TLE epoch year or ordinal day"));
    stkcraft_trace::function_result("astro::propagator::tle_epoch_tai", || {
        stkcraft_trace::json!({
            "input":{"source":"TLE","year_utc":tle.epoch_year,"ordinal_day_utc":tle.epoch_day,"fraction_ticks_864000ns":fraction},
            "output":{"epoch_tai":result.as_ref().ok().and_then(|t|t.parts().ok())},"error":result.is_err()
        })
    });
    result
}

/// Advance an exact epoch by a floating-point integration offset in seconds.
fn offset_epoch(epoch: Epoch, seconds: f64) -> Result<Epoch, AstroError> {
    TimeSpan::from_seconds_f64(seconds).and_then(|span| epoch.checked_add(span)).map_err(|_| AstroError::Propagation("HPOP time is out of range"))
}

fn hpop_accel(r: Vec3, v: Vec3, tai: Epoch, config: &HpopConfig, atmosphere: &mut HpopForces<'_>) -> Result<Vec3, AstroError> {
    let result = (|| {
        let r2 = r.x * r.x + r.y * r.y + r.z * r.z;
        let r_mag = r2.sqrt();
        if !r_mag.is_finite() || r_mag < 1.0 {
            return Err(AstroError::Propagation("HPOP radius became invalid"));
        }
        let mut acc = if config.gravity_degree == 2 {
            // The zonal kernel includes central gravity. TEME supplies the
            // equatorial axes for the existing axisymmetric approximation.
            let [x, y, z] = stkcraft_mathlib::formulas::orbit::j2j4_acceleration([r.x, r.y, r.z], [v.x, v.y, v.z], MU, J2, 0., 0., RE_KM)
                .ok_or(AstroError::Propagation("invalid HPOP J2 state"))?;
            Vec3::new(x, y, z)
        } else if config.gravity_degree == 0 {
            r.scale(-MU / (r_mag * r_mag * r_mag))
        } else {
            crate::gravity::egm96_teme(r, tai, config.gravity_degree, atmosphere)?
        };
        if config.drag {
            acc = acc + crate::drag::drag_teme(tai, State { position_km: r, velocity_km_s: v }, config, atmosphere)?;
        }
        if config.srp || config.third_body {
            acc = acc + crate::lunisolar::acceleration(r, tai, config, atmosphere.ephemeris, atmosphere.rotation)?;
        }
        if !acc.x.is_finite() || !acc.y.is_finite() || !acc.z.is_finite() {
            return Err(AstroError::Propagation("non-finite HPOP acceleration"));
        }
        Ok(acc)
    })();
    stkcraft_trace::function_result("astro::hpop_accel", || {
        stkcraft_trace::json!({
            "input":{"tai":tai.parts().ok(),"frame":"TEME","km":[r.x,r.y,r.z],"km_s":[v.x,v.y,v.z],
                 "drag":config.drag,"external_density":atmosphere.density_at.is_some(),"gravity_degree":config.gravity_degree,"srp":config.srp,"third_body":config.third_body},
            "output":result.as_ref().ok().map(|a|stkcraft_trace::json!({"acceleration_km_s2":[a.x,a.y,a.z]})),"error":result.is_err()
        })
    });
    result
}

fn rk4_step(r: Vec3, v: Vec3, dt: f64, tai: Epoch, config: &HpopConfig, atmosphere: &mut HpopForces<'_>) -> Result<(Vec3, Vec3), AstroError> {
    let result = (|| {
        let t_mid = offset_epoch(tai, dt * 0.5)?;
        let a1 = hpop_accel(r, v, tai, config, atmosphere)?;
        let r2 = r + v.scale(dt * 0.5);
        let v2 = v + a1.scale(dt * 0.5);
        let a2 = hpop_accel(r2, v2, t_mid, config, atmosphere)?;
        let r3 = r + v2.scale(dt * 0.5);
        let v3 = v + a2.scale(dt * 0.5);
        let a3 = hpop_accel(r3, v3, t_mid, config, atmosphere)?;
        let r4 = r + v3.scale(dt);
        let v4 = v + a3.scale(dt);
        let a4 = hpop_accel(r4, v4, offset_epoch(tai, dt)?, config, atmosphere)?;
        let next_r = r + (v + v2.scale(2.0) + v3.scale(2.0) + v4).scale(dt / 6.0);
        let next_v = v + (a1 + a2.scale(2.0) + a3.scale(2.0) + a4).scale(dt / 6.0);
        if ![next_r.x, next_r.y, next_r.z, next_v.x, next_v.y, next_v.z].into_iter().all(f64::is_finite) {
            return Err(AstroError::Propagation("non-finite RK4 state"));
        }
        Ok((next_r, next_v))
    })();
    stkcraft_trace::function_result("astro::rk4_step", || {
        stkcraft_trace::json!({
            "input":{"tai":tai.parts().ok(),"frame":"TEME","km":[r.x,r.y,r.z],"km_s":[v.x,v.y,v.z],
                 "drag":config.drag,"external_density":atmosphere.density_at.is_some(),"gravity_degree":config.gravity_degree,"srp":config.srp,"third_body":config.third_body,"dt_s":dt,"rel_tol":config.rel_tol},
            "output":result.as_ref().ok().map(|(p,v)|stkcraft_trace::json!({"km":[p.x,p.y,p.z],"km_s":[v.x,v.y,v.z]})),"error":result.is_err()
        })
    });
    result
}

fn rkf45_step(
    r: Vec3,
    v: Vec3,
    dt: f64,
    tai: Epoch,
    config: &HpopConfig,
    atmosphere: &mut HpopForces<'_>,
) -> Result<((Vec3, Vec3), f64), AstroError> {
    let result = (|| {
        let t = |offset: f64| offset_epoch(tai, dt * offset);
        let mut acc = |rr: Vec3, vv: Vec3, offset: f64| hpop_accel(rr, vv, t(offset)?, config, atmosphere);
        let k1r = v;
        let k1v = acc(r, v, 0.0)?;
        let k2r = v + k1v.scale(dt * 0.25);
        let k2v = acc(r + k1r.scale(dt * 0.25), k2r, 0.25)?;
        let k3r = v + k1v.scale(dt * 3.0 / 32.0) + k2v.scale(dt * 9.0 / 32.0);
        let k3v = acc(r + k1r.scale(dt * 3.0 / 32.0) + k2r.scale(dt * 9.0 / 32.0), k3r, 3.0 / 8.0)?;
        let k4r = v + k1v.scale(dt * 1932.0 / 2197.0) - k2v.scale(dt * 7200.0 / 2197.0) + k3v.scale(dt * 7296.0 / 2197.0);
        let k4v = acc(r + k1r.scale(dt * 1932.0 / 2197.0) - k2r.scale(dt * 7200.0 / 2197.0) + k3r.scale(dt * 7296.0 / 2197.0), k4r, 12.0 / 13.0)?;
        let k5r = v + k1v.scale(dt * 439.0 / 216.0) - k2v.scale(dt * 8.0) + k3v.scale(dt * 3680.0 / 513.0) - k4v.scale(dt * 845.0 / 4104.0);
        let k5v =
            acc(r + k1r.scale(dt * 439.0 / 216.0) - k2r.scale(dt * 8.0) + k3r.scale(dt * 3680.0 / 513.0) - k4r.scale(dt * 845.0 / 4104.0), k5r, 1.0)?;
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
            + (k1r.scale(16.0 / 135.0) + k3r.scale(6656.0 / 12825.0) + k4r.scale(28561.0 / 56430.0) - k5r.scale(9.0 / 50.0) + k6r.scale(2.0 / 55.0))
                .scale(dt);
        let v5 = v
            + (k1v.scale(16.0 / 135.0) + k3v.scale(6656.0 / 12825.0) + k4v.scale(28561.0 / 56430.0) - k5v.scale(9.0 / 50.0) + k6v.scale(2.0 / 55.0))
                .scale(dt);
        let scale = |a: Vec3, b: Vec3| {
            let diff = a - b;
            let mag = a.norm().max(b.norm()).max(1.0);
            diff.norm() / mag
        };
        // f64::max ignores one NaN. Neither error component may be missing.
        let position_error = scale(r5, r4);
        let velocity_error = scale(v5, v4);
        let error = position_error.max(velocity_error) / config.rel_tol;
        if !position_error.is_finite() || !velocity_error.is_finite() || !error.is_finite() {
            return Err(AstroError::Propagation("non-finite RKF45 error ratio"));
        }
        Ok(((r5, v5), error))
    })();
    stkcraft_trace::function_result("astro::rkf45_step", || {
        stkcraft_trace::json!({
            "input":{"tai":tai.parts().ok(),"frame":"TEME","km":[r.x,r.y,r.z],"km_s":[v.x,v.y,v.z],
                 "drag":config.drag,"external_density":atmosphere.density_at.is_some(),"gravity_degree":config.gravity_degree,"srp":config.srp,"third_body":config.third_body,"dt_s":dt,"rel_tol":config.rel_tol},
            "output":result.as_ref().ok().map(|((p,v),e)|stkcraft_trace::json!({"km":[p.x,p.y,p.z],"km_s":[v.x,v.y,v.z],"error_ratio":e})),"error":result.is_err()
        })
    });
    result
}

/// Propagate a TLE in TEME using an explicit orientation, density and
/// ephemeris policy. A missing density callback selects the legacy profile.
/// Select De440s for mission work. Errors never switch providers.
pub fn propagate_hpop_from_sources<'a>(
    tle: &Tle,
    config: &HpopConfig,
    minutes: f64,
    rotation: &'a EarthRotation,
    eop_at: &'a dyn Fn(Epoch) -> Result<Eop, FrameError>,
    density_at: Option<&'a mut crate::DensityAt<'a>>,
    ephemeris: crate::LunisolarSource<'a>,
) -> Result<State, AstroError> {
    let external = density_at.is_some();
    let result = if external && !config.drag {
        Err(AstroError::Propagation("external atmosphere requires drag"))
    } else {
        hpop_state(tle, config, minutes, HpopForces { rotation, eop_at, density_at, ephemeris, policy: "host" })
    };
    stkcraft_trace::function_result("astro::propagate_hpop_from_sources", || {
        stkcraft_trace::json!({
            "input":{"tle_epoch_tai":tle_epoch_tai(tle).ok().and_then(|t|t.parts().ok()),"minutes_after_tle_epoch":minutes,
                "rotation":rotation.model(),"gravity_degree":config.gravity_degree,"step_s":config.step_s,"drag":config.drag,
                "external_density":external,"srp":config.srp,"third_body":config.third_body,"ephemeris":ephemeris.name()},
            "output":{"teme_km":result.as_ref().ok().map(|s|[s.position_km.x,s.position_km.y,s.position_km.z]),
                "teme_km_s":result.as_ref().ok().map(|s|[s.velocity_km_s.x,s.velocity_km_s.y,s.velocity_km_s.z])},
            "error":result.is_err()
        })
    });
    result
}

/// With analytic Sun and Moon for preview only.
/// Evaluate a TLE-initialized HPOP trial in TEME, with Earth-corotating air.
/// Minutes are measured from the TLE epoch. A host failure aborts the trial.
/// The trace includes the source class, epoch and final state, never host data.
pub fn propagate_hpop_with_atmosphere(tle: &Tle, config: &HpopConfig, minutes: f64, atmosphere: HpopAtmosphere<'_>) -> Result<State, AstroError> {
    let result = propagate_hpop_from_sources(
        tle,
        config,
        minutes,
        atmosphere.rotation,
        atmosphere.eop_at,
        Some(atmosphere.density_at),
        crate::LunisolarSource::AnalyticPreview,
    );
    stkcraft_trace::function_result("astro::propagate_hpop_with_atmosphere", || {
        stkcraft_trace::json!({
            "input": {"tle_epoch_tai": tle_epoch_tai(tle).ok().and_then(|epoch| epoch.parts().ok()), "minutes_after_tle_epoch": minutes,
                "step_s": config.step_s, "gravity_degree": config.gravity_degree, "drag": config.drag, "srp": config.srp, "third_body": config.third_body},
            "output": {"position_km": result.as_ref().ok().map(|s| [s.position_km.x, s.position_km.y, s.position_km.z]),
                "velocity_km_s": result.as_ref().ok().map(|s| [s.velocity_km_s.x, s.velocity_km_s.y, s.velocity_km_s.z]), "frame": "TEME"},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

/// With analytic Sun and Moon for preview only.
/// Propagate using the host's orientation for fixed gravity and corotating
/// air. Without external density, drag still uses the legacy profile.
pub fn propagate_hpop_with_orientation(
    tle: &Tle,
    config: &HpopConfig,
    minutes: f64,
    rotation: &EarthRotation,
    eop_at: &dyn Fn(Epoch) -> Result<Eop, FrameError>,
) -> Result<State, AstroError> {
    let result = propagate_hpop_from_sources(tle, config, minutes, rotation, eop_at, None, crate::LunisolarSource::AnalyticPreview);
    stkcraft_trace::function_result("astro::propagate_hpop_with_orientation", || {
        stkcraft_trace::json!({
            "input":{"tle_epoch_tai":tle_epoch_tai(tle).ok().and_then(|epoch|epoch.parts().ok()),"minutes_after_tle_epoch":minutes,
                "rotation":rotation.model(),"gravity_degree":config.gravity_degree,"step_s":config.step_s,"drag":config.drag,
                "srp":config.srp,"third_body":config.third_body},
            "output":{"teme_km":result.as_ref().ok().map(|s|[s.position_km.x,s.position_km.y,s.position_km.z]),
                "teme_km_s":result.as_ref().ok().map(|s|[s.velocity_km_s.x,s.velocity_km_s.y,s.velocity_km_s.z])},
            "error":result.is_err()
        })
    });
    result
}

fn hpop_state(tle: &Tle, config: &HpopConfig, minutes: f64, mut atmosphere: HpopForces<'_>) -> Result<State, AstroError> {
    let result = (|| {
        let minutes = finite_minutes(minutes)?;
        config.validate().map_err(AstroError::Propagation)?;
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
                    let tai = offset_epoch(epoch, elapsed)?;
                    let (next_r, next_v) = rk4_step(r, v, dt, tai, config, &mut atmosphere)?;
                    r = next_r;
                    v = next_v;
                    elapsed += dt;
                    remaining -= span;
                    count += 1;
                }
            }
            Integrator::Rkf45 => {
                // The last interval can be shorter than the adaptation floor.
                // Clamp the controller, never the time requested by the caller.
                let floor = config.step_s.min(1e-3);
                let mut h = config.step_s;
                while remaining > 1e-9 {
                    if count >= MAX_HPOP_STEPS {
                        return Err(AstroError::Propagation("HPOP step limit exceeded"));
                    }
                    let span = h.min(remaining);
                    let dt = span * direction;
                    let tai = offset_epoch(epoch, elapsed)?;
                    let ((next_r, next_v), error) = rkf45_step(r, v, dt, tai, config, &mut atmosphere)?;
                    count += 1;
                    if error.is_finite() && error <= 1.0 {
                        r = next_r;
                        v = next_v;
                        elapsed += dt;
                        remaining -= span;
                        let grow = (0.9 * error.max(1e-12).powf(-0.2)).clamp(0.2, 2.0);
                        h = (span * grow).clamp(floor, config.step_s);
                    } else {
                        let shrink = (0.9 * error.max(1e-12).powf(-0.25)).clamp(0.1, 1.0);
                        let next_h = (span * shrink).max(floor);
                        if next_h >= span {
                            return Err(AstroError::Propagation("RKF45 cannot meet tolerance"));
                        }
                        h = next_h;
                    }
                }
            }
        }
        Ok(State { position_km: r, velocity_km_s: v })
    })();
    stkcraft_trace::function_result("astro::hpop_state", || {
        stkcraft_trace::json!({
            "input": {"tle_epoch_tai": tle_epoch_tai(tle).ok().and_then(|epoch| epoch.parts().ok()), "minutes_after_tle_epoch": minutes,
                "step_s": config.step_s, "gravity_degree": config.gravity_degree, "drag": config.drag, "external_density":atmosphere.density_at.is_some(), "rel_tol":config.rel_tol, "srp": config.srp, "third_body": config.third_body},
            "output": {"position_km": result.as_ref().ok().map(|s| [s.position_km.x, s.position_km.y, s.position_km.z]),
                "velocity_km_s": result.as_ref().ok().map(|s| [s.velocity_km_s.x, s.velocity_km_s.y, s.velocity_km_s.z]), "frame": "TEME"},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

/// Standalone HPOP assumes zero polar motion and UT1 = UTC.
/// Sun and Moon use analytic preview positions. Use propagate_hpop_from_sources for mission inputs.
pub fn propagate(tle: &Tle, propagator: &Propagator, minutes: f64) -> Result<State, AstroError> {
    let result = (|| {
        let minutes = finite_minutes(minutes)?;
        match propagator {
            Propagator::Sgp4 => Sgp4::from_tle(tle)?.state_km(minutes),
            Propagator::TwoBody => two_body_state(tle, minutes),
            Propagator::J2 => zonal_state(tle, minutes, false),
            Propagator::J4 => zonal_state(tle, minutes, true),
            Propagator::Hpop(config) => hpop_state(tle, config, minutes, HpopForces::zero_eop()),
        }
    })();
    stkcraft_trace::function_result("astro::propagate", || {
        stkcraft_trace::json!({
            "input":{"tle_epoch_tai":tle_epoch_tai(tle).ok().and_then(|e|e.parts().ok()),
                "minutes_after_tle_epoch":minutes,"propagator":propagator.as_str()},
            "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"frame":"TEME",
                "km":[s.position_km.x,s.position_km.y,s.position_km.z],
                "km_s":[s.velocity_km_s.x,s.velocity_km_s.y,s.velocity_km_s.z]})),
            "error":result.as_ref().err().map(ToString::to_string)
        })
    });
    result
}

/// Geodetic subpoint (lat/lon radians, altitude km) from TEME SGP4 state transformed to ITRF.
pub fn subpoint(tle: &Tle, propagator: &Propagator, minutes: f64) -> Result<(f64, f64, f64), AstroError> {
    let result = subpoint_untraced(tle, propagator, minutes);
    stkcraft_trace::function_result("astro::subpoint", || {
        stkcraft_trace::json!({
            "input": {"tle_epoch_tai": tle_epoch_tai(tle).ok().and_then(|epoch| epoch.parts().ok()), "minutes_after_tle_epoch": minutes,
                "frames": "TEME->ITRF", "eop": "zero"},
            "output": {"lat_rad": result.as_ref().ok().map(|s| s.0), "lon_rad": result.as_ref().ok().map(|s| s.1), "altitude_km": result.as_ref().ok().map(|s| s.2)},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

fn subpoint_untraced(tle: &Tle, propagator: &Propagator, minutes: f64) -> Result<(f64, f64, f64), AstroError> {
    let state = propagate(tle, propagator, minutes)?;
    let epoch = tle_epoch_tai(tle)?;
    let tai = stkcraft_time::TimeSpan::from_seconds_f64(minutes * 60.0)
        .and_then(|elapsed| epoch.checked_add(elapsed))
        .map_err(|_| AstroError::Propagation("subpoint time is out of range"))?;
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
mod gravity_tests;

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
    fn published_tle_fraction_is_exact_on_the_tai_timeline() {
        // Vallado et al., AIAA 2006-6753 Rev 3, p. 32, 00005.
        // 0.78495062 UTC days = 18:50:19.733568 on 27 June 2000.
        let mut elements = tle(V1, V2);
        let midnight = Epoch::from_utc(utc_date(2000, 6, 27).unwrap()).unwrap();
        let expected = midnight.checked_add(TimeSpan::from_nanoseconds(67_819_733_568_000)).unwrap();
        assert_eq!(tle_epoch_tai(&elements).unwrap(), expected);
        elements.epoch_day = 179.7849506201;
        assert_eq!(tle_epoch_tai(&elements).unwrap(), stkcraft_time::epoch_from_utc_ordinal(2000, elements.epoch_day).unwrap());
    }

    #[test]
    fn tle_epoch_uses_utc_ordinal_calendar_and_historical_leap_offset() {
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
    fn elliptic_periapsis_speed_has_no_artificial_floor() {
        // Analytic vis-viva boundary, with a chosen so r_p is one reference radius.
        let e = 1.0 - f64::EPSILON / 2.;
        let a = RE_KM / (1. - e);
        let state = state_from_angles(a, e, 0., 0., 0., 0.).unwrap();
        let speed = (MU * (1. + e) / RE_KM).sqrt();
        assert!((state.velocity_km_s.y - speed).abs() <= 1e-13 * speed, "{state:?}");
        assert!(state_from_angles(a, 1., 0., 0., 0., 0.).is_err());
        assert!(state_from_angles(a, e, 0., 0., 0., f64::INFINITY).is_err());
        for sign in [-1., 1.] {
            let limit = sign * TAU * stkcraft_frames::TURN_LIMIT_EXCLUSIVE;
            assert!(state_from_angles(a, e, 0., 0., 0., limit).is_err());
            assert!(state_from_angles(a, e, 0., limit, 0., 0.).is_err());
        }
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
    fn zonal_rates_reject_overflow_even_for_finite_mean_motion() {
        let mut extreme = tle(ISS1, ISS2);
        extreme.mean_motion_rev_day = 1e150;
        assert!(extreme.mean_orbit().is_ok());
        for j4 in [false, true] {
            assert!(node_precession_rate_rad_s(&extreme, j4).is_err());
        }
    }

    #[test]
    fn lunisolar_atmosphere_preview_keeps_density_errors_and_trace() {
        let t = tle(ISS1, ISS2);
        let config = HpopConfig { drag: true, third_body: true, ..Default::default() };
        let rows = crate::test_trace::capture(|| {
            for fail in [false, true] {
                let mut density = |_, _| if fail { Err(AstroError::Propagation("missing sample")) } else { Ok(1e-12) };
                let air = HpopAtmosphere { rotation: &EarthRotation::Equinox, eop_at: &|_| Ok(Eop::default()), density_at: &mut density };
                assert_eq!(propagate_hpop_with_atmosphere(&t, &config, 1. / 60., air).is_err(), fail);
            }
        });
        for failed in [false, true] {
            assert!(rows.iter().any(|row| row["function"] == "astro::propagate_hpop_with_atmosphere" && row["error"].is_string() == failed));
        }
    }

    #[test]
    fn egm96_resolves_eop_at_each_trial_and_never_falls_back() {
        let t = tle(ISS1, ISS2);
        let epoch = tle_epoch_tai(&t).unwrap();
        let rows = crate::test_trace::capture(|| {
            for integrator in [Integrator::Rk4, Integrator::Rkf45] {
                let config = HpopConfig { gravity_degree: 8, integrator, ..Default::default() };
                let trial = |at: &dyn Fn(Epoch) -> Result<Eop, FrameError>| {
                    propagate_hpop_with_orientation(&t, &config, 1. / 60., &EarthRotation::Equinox, at)
                };
                let times = std::cell::RefCell::new(Vec::new());
                let oriented = trial(&|time| {
                    times.borrow_mut().push(time);
                    // Synthetic orientation perturbation solely for sensitivity.
                    Ok(Eop { ut1_minus_utc_s: 0.5, ..Eop::default() })
                })
                .unwrap();
                let offsets: &[f64] = if integrator == Integrator::Rk4 { &[0., 0.5, 0.5, 1.] } else { &[0., 0.25, 0.375, 12. / 13., 1., 0.5] };
                assert_eq!(times.into_inner(), offsets.iter().map(|s| offset_epoch(epoch, *s).unwrap()).collect::<Vec<_>>());
                let standalone = propagate(&t, &Propagator::Hpop(config), 1. / 60.).unwrap();
                assert_ne!(oriented.velocity_km_s, standalone.velocity_km_s);
                assert!(trial(&|time| if time == epoch { Ok(Eop::default()) } else { Err(FrameError::InvalidEop("missing sample")) }).is_err());
            }
        });
        for failed in [false, true] {
            assert!(rows.iter().any(|r| r["function"] == "astro::propagate_hpop_with_orientation" && r["error"] == failed));
        }
    }

    #[test]
    fn analytic_j2_acceleration_is_the_gradient_of_the_potential() {
        let tai = tle_epoch_tai(&tle(ISS1, ISS2)).unwrap();
        let cfg = HpopConfig { gravity_degree: 2, ..Default::default() };
        let v = Vec3::new(1., -2., 3.);
        // Differentiate the exterior potential numerically, including central
        // gravity. A double-counted central term would fail on all three axes.
        let potential = |p: Vec3| {
            let r = p.norm();
            MU / r * (1. - J2 * (RE_KM / r).powi(2) * (3. * (p.z / r).powi(2) - 1.) / 2.)
        };
        let mut max = 0.0_f64;
        for r in [Vec3::new(7000., 0., 0.), Vec3::new(0., 0., -6900.), Vec3::new(-5500., 3000., 4000.), Vec3::new(1000., -23000., -11000.)] {
            let gradient = |axis: Vec3| {
                let h = 1e-4 * r.norm();
                let pair = |d: f64| potential(r + axis.scale(d)) - potential(r - axis.scale(d));
                (8. * pair(h) - pair(2. * h)) / (12. * h)
            };
            let reference = Vec3::new(gradient(Vec3::new(1., 0., 0.)), gradient(Vec3::new(0., 1., 0.)), gradient(Vec3::new(0., 0., 1.)));
            let delta = (hpop_accel(r, v, tai, &cfg, &mut HpopForces::zero_eop()).unwrap() - reference).norm();
            assert!(delta < 5e-13, "{delta} km/s²");
            max = max.max(delta);
        }
        eprintln!("J2 potential gradient max {max} km/s²");
        assert!(hpop_accel(Vec3::new(7000., 0., 0.), Vec3::new(f64::NAN, 0., 0.), tai, &cfg, &mut HpopForces::zero_eop()).is_err());
    }

    #[test]
    fn secular_and_force_paths_select_only_their_declared_models() {
        let t = tle(ISS1, ISS2);
        let tai = tle_epoch_tai(&t).unwrap();
        let rows = crate::test_trace::capture(|| {
            for propagator in [Propagator::J2, Propagator::J4] {
                propagate(&t, &propagator, 10.).unwrap();
            }
        });
        for name in ["astro::propagator::base_elements", "astro::propagator::zonal_rates", "astro::propagator::zonal_state"] {
            assert_eq!(rows.iter().filter(|r| r["function"] == name && (r["error"] == false || r["error"].is_null())).count(), 2, "{name}");
        }
        let rows = crate::test_trace::capture(|| {
            let mut bad = t.clone();
            bad.mean_motion_rev_day = 1e150;
            for sample in [&t, &bad] {
                let _ = node_precession_rate_rad_s(sample, false);
            }
            assert!(propagate(&bad, &Propagator::J2, 1.).is_err());
        });
        for name in ["astro::propagator::zonal_rates", "astro::node_precession_rate_rad_s", "astro::propagator::zonal_state"] {
            assert!(rows.iter().any(|r| r["function"] == name && r["error"] == true), "{name}");
        }
        for gravity_degree in [0, 2, 4, 8] {
            let rows = crate::test_trace::capture(|| {
                let cfg = HpopConfig { gravity_degree, ..Default::default() };
                hpop_accel(Vec3::new(6000., 3200., 800.), Vec3::new(-3., 6., 1.), tai, &cfg, &mut HpopForces::zero_eop()).unwrap();
            });
            assert_eq!(rows.iter().filter(|r| r["function"] == "mathlib::orbit::j2j4_acceleration").count(), usize::from(gravity_degree == 2));
        }
    }

    #[test]
    fn secular_rates_include_the_unperturbed_mean_motion_once() {
        // MIT 12.540, lecture 5, slide 14. Use a, sin²(i) and powers of
        // 1-e² independently of the implementation in p and cos(i).
        let mut t = tle(GPS1, GPS2);
        let mut max = 0.0_f64;
        for e in [0.0, 0.3, 0.7] {
            t.eccentricity = e;
            for i in [0., 30., (1.0_f64 / 5.).sqrt().acos().to_degrees(), 90., 125., 180.] {
                t.inclination_deg = i;
                let el = base_elements(&t).unwrap();
                let rates = zonal_rates(&el, false).unwrap();
                let b = 1. - e * e;
                assert!(el.a * (1. - e) > RE_KM);
                let k = 0.75 * J2 * (MU / el.a.powi(3)).sqrt() * (RE_KM / el.a).powi(2);
                let s2 = i.to_radians().sin().powi(2);
                let expected = [-2. * k * i.to_radians().cos() / b.powi(2), k * (4. - 5. * s2) / b.powi(2), el.n + k * (2. - 3. * s2) / b.powf(1.5)];
                for (actual, want) in [rates.raan, rates.argp, rates.mean].into_iter().zip(expected) {
                    let delta = (actual - want).abs();
                    assert!(delta < 1e-18, "{i} {e} {actual} {want}");
                    max = max.max(delta);
                }
            }
        }
        eprintln!("J2 secular max {max} rad/s");
    }

    #[test]
    fn hpop_degree_two_converges_to_equatorial_circular_motion() {
        let mut t = tle(CIRC1, CIRC2);
        let mu = MU;
        let j2 = J2;
        let re = RE_KM;
        t.inclination_deg = 0.;
        t.raan_deg = 0.;
        t.mean_anomaly_deg = 0.;
        t.arg_perigee_deg = 0.;
        for r in [7000., 26560., 42164.] {
            // Choose a Keplerian periapsis speed matching exact circular balance
            // on the equator of the isolated static J2 field. No real TLE is implied.
            // v²r/μ = 1 + e at periapsis and 1 + (3/2)J2 (R/r)² for circular balance.
            let e = 1.5 * j2 * (re / r).powi(2);
            let a = r / (1. - e);
            let w = (mu * (1. + e) / r.powi(3)).sqrt();
            t.eccentricity = e;
            t.mean_motion_rev_day = (mu / a.powi(3)).sqrt() * 86400. / TAU;
            let period = TAU / w;
            let mut previous = f64::INFINITY;
            for steps in [256, 512, 1024] {
                let model = Propagator::Hpop(HpopConfig { gravity_degree: 2, step_s: period / f64::from(steps), ..Default::default() });
                let (mut max_r, mut max_v) = (0f64, 0f64);
                for q in [-4., -3., -2., -1., 1., 2., 3., 4.] {
                    let u = 0.25 * q;
                    let s = propagate(&t, &model, u * period / 60.).unwrap();
                    let (sin, cos) = (u * TAU).sin_cos();
                    let (x, v) = (s.position_km, s.velocity_km_s);
                    let dr = (x.x - r * cos).hypot(x.y - r * sin).hypot(x.z);
                    let dv = (v.x + r * w * sin).hypot(v.y - r * w * cos).hypot(v.z);
                    assert!(dr.is_finite() && dv.is_finite());
                    max_r = max_r.max(dr / r);
                    max_v = max_v.max(dv / (r * w));
                }
                eprintln!("r_km={r} intervals={steps} max normalized position {max_r:e} velocity {max_v:e}");
                // RK4 global truncation error scales as h^4. Require a factor
                // of ten on these samples to leave margin for roundoff.
                assert!(max_r.max(max_v) < previous / 10.);
                previous = max_r.max(max_v);
            }
            assert!(previous < 1e-9);
        }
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
        assert!(t.period_minutes() >= 225.0);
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
        let config = HpopConfig { gravity_degree: 0, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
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
            let config = HpopConfig { gravity_degree, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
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
        let config = HpopConfig { gravity_degree: 2, drag: true, srp: true, third_body: true, step_s: 10.0, ..HpopConfig::default() };
        let state = propagate(&t, &Propagator::Hpop(config), 30.0).unwrap();
        let radius = state.position_km.norm();
        assert!(radius.is_finite());
        assert!((6_000.0..8_000.0).contains(&radius), "radius {radius}");
    }

    #[test]
    fn hpop_j2_only_matches_analytic_j2() {
        let t = tle(ISS1, ISS2);
        let config = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 5.0, ..HpopConfig::default() };
        let hpop = propagate(&t, &Propagator::Hpop(config), 1.0).unwrap();
        let analytic = propagate(&t, &Propagator::J2, 1.0).unwrap();
        assert!((hpop.position_km - analytic.position_km).norm() < 0.5, "diff={:?}", hpop.position_km - analytic.position_km);
    }

    #[test]
    fn hpop_degree8_converges_and_is_finite() {
        let t = tle(ISS1, ISS2);
        let base = HpopConfig { gravity_degree: 4, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
        let high = HpopConfig { gravity_degree: 8, ..base };
        let a = propagate(&t, &Propagator::Hpop(base), 30.0).unwrap();
        let b = propagate(&t, &Propagator::Hpop(high), 30.0).unwrap();
        assert!(a.position_km.norm().is_finite());
        assert!(b.position_km.norm().is_finite());
        assert!((a.position_km - b.position_km).norm() < 100.0, "degree difference too large");
    }

    #[test]
    fn e2_drag_uses_si_speed_and_corotating_air() {
        // The legacy exponential density is fixed here solely to isolate force units.
        let tai = tle_epoch_tai(&tle(ISS1, ISS2)).unwrap();
        let r = Vec3::new(RE_KM + 201., 0., 0.);
        let v = Vec3::new(0., 7.5, 0.);
        let config = HpopConfig { gravity_degree: 0, drag: true, area_m2: 20., mass_kg: 1000., drag_cd: 2., ..Default::default() };
        let gravity = hpop_accel(r, v, tai, &HpopConfig { drag: false, ..config }, &mut HpopForces::zero_eop()).unwrap();
        let drag = hpop_accel(r, v, tai, &config, &mut HpopForces::zero_eop()).unwrap() - gravity;
        let (_, fixed) = stkcraft_frames::transform_state(Frame::Teme, Frame::Itrf, r, v, tai, &Eop::default()).unwrap();
        let rho = 2.5e-10 * (-1.0_f64 / 60.).exp();
        let force_n = 0.5 * rho * 2. * 20. * (fixed.norm() * 1000.).powi(2);
        let expected = force_n / 1000. / 1000.;
        assert!((drag.norm() - expected).abs() < 1e-16, "drag {} vs SI {expected} km/s²", drag.norm());
    }

    #[test]
    fn e2_rkf45_preserves_a_fractional_final_millisecond() {
        let t = tle(ISS1, ISS2);
        let initial = two_body_state(&t, 0.).unwrap();
        let c = HpopConfig { gravity_degree: 0, integrator: Integrator::Rkf45, ..Default::default() };
        for dt in [-0.00025, 0.00025] {
            for step_s in [c.step_s, 0.0001] {
                let state = hpop_state(&t, &HpopConfig { step_s, ..c }, dt / 60., HpopForces::zero_eop()).unwrap();
                let drift = state.position_km - initial.position_km - initial.velocity_km_s.scale(dt);
                assert!(drift.norm() < 1e-9, "drift {} km", drift.norm());
            }
        }
    }

    #[test]
    fn e2_rkf45_respects_the_configured_error_ratio() {
        let t = tle(ISS1, ISS2);
        let c = HpopConfig { gravity_degree: 0, integrator: Integrator::Rkf45, step_s: 300., rel_tol: 1e-12, ..Default::default() };
        let reference = hpop_state(&t, &HpopConfig { integrator: Integrator::Rk4, step_s: 1., ..c }, 5., HpopForces::zero_eop()).unwrap();
        let tight = hpop_state(&t, &c, 5., HpopForces::zero_eop()).unwrap();
        let loose = hpop_state(&t, &HpopConfig { rel_tol: 1e-3, ..c }, 5., HpopForces::zero_eop()).unwrap();
        let distance = (tight.position_km - reference.position_km).norm();
        let baseline = (loose.position_km - reference.position_km).norm();
        assert!(distance < 1e-6 && distance < baseline, "tight {distance} loose {baseline} km");
    }

    #[test]
    fn hpop_drag_cd_changes_position() {
        let t = tle(ISS1, ISS2);
        let base = HpopConfig { gravity_degree: 4, drag: true, srp: false, third_body: false, step_s: 10.0, drag_cd: 0.5, ..HpopConfig::default() };
        let strong = HpopConfig { drag_cd: 3.0, ..base };
        let a = propagate(&t, &Propagator::Hpop(base), 120.0).unwrap();
        let b = propagate(&t, &Propagator::Hpop(strong), 120.0).unwrap();
        assert!((a.position_km - b.position_km).norm() > 0.0);
    }

    #[test]
    fn lunisolar_force_uses_a_common_frame_and_spacecraft_range() {
        let tai = Epoch::from_utc(utc_date(2024, 1, 1).unwrap()).unwrap();
        let sun = stkcraft_ephem::body_position_icrf(stkcraft_ephem::Body::Sun, tai).unwrap();
        let moon = stkcraft_ephem::body_position_icrf(stkcraft_ephem::Body::Moon, tai).unwrap();
        let force_icrf = |p: Vec3, srp: bool| {
            let r = transform(Frame::Icrf, Frame::Teme, p, tai, &Eop::default()).unwrap();
            let only = HpopConfig { gravity_degree: 0, area_m2: 1., mass_kg: 1., srp_cr: 1., ..Default::default() };
            let accel = |config| hpop_accel(r, Vec3::ZERO, tai, &config, &mut HpopForces::zero_eop()).unwrap();
            let delta = accel(HpopConfig { srp, third_body: !srp, ..only }) - accel(only);
            transform(Frame::Teme, Frame::Icrf, delta, tai, &Eop::default()).unwrap()
        };
        let p = Vec3::new(-16500., 8400., 12000.);
        let direct = |q: Vec3, mu: f64| {
            let pull = |v: Vec3| v.scale(mu / v.norm().powi(3));
            pull(q - p) - pull(q)
        };
        // Independent direct-minus-indirect reference, with TT-scaled GM.
        let k = (1. - 6.969290134e-10) / (1. - 1.550519768e-8);
        let reference = direct(sun, k * 1.3271244004127942e11) + direct(moon, k * 4902.80011845755);
        let tide = (force_icrf(p, false) - reference).norm();
        let mut light = 0_f64;
        for fraction in [0.01, 0.25] {
            let x = sun.scale(fraction);
            let d = x - sun;
            let expected = d.scale(1361. / 299792458. * (149597870.7 / d.norm()).powi(2) / (1000. * d.norm()));
            light = light.max((force_icrf(x, true) - expected).norm());
        }
        eprintln!("lunisolar force differences in km/s^2: third body {tide:e}, SRP {light:e}");
        assert!(tide < 1e-17 && light < 1e-21);
    }

    #[test]
    fn hpop_srp_area_and_mass_change_position() {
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
    }

    #[test]
    fn hpop_rejects_bad_force_parameters() {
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
    }

    #[test]
    fn hpop_rejects_bad_steps() {
        let t = tle(ISS1, ISS2);
        let bad = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 0.0, ..HpopConfig::default() };
        assert!(propagate(&t, &Propagator::Hpop(bad), 10.0).is_err());
        let tiny = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 1e-6, ..HpopConfig::default() };
        assert!(propagate(&t, &Propagator::Hpop(tiny), 1_000.0).is_err());
        let bad_degree = HpopConfig { gravity_degree: 3, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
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
    fn hpop_rkf45_matches_rk4() {
        let t = tle(ISS1, ISS2);
        let base = HpopConfig { gravity_degree: 2, drag: false, srp: false, third_body: false, step_s: 10.0, ..HpopConfig::default() };
        let rk4 = propagate(&t, &Propagator::Hpop(base), 20.0).unwrap();
        let rkf = propagate(&t, &Propagator::Hpop(HpopConfig { integrator: Integrator::Rkf45, rel_tol: 1e-11, ..base }), 20.0).unwrap();
        assert!((rk4.position_km - rkf.position_km).norm() < 0.1, "rk4 vs rkf45: {}", (rk4.position_km - rkf.position_km).norm());
        assert!((rk4.velocity_km_s - rkf.velocity_km_s).norm() < 1e-6);
    }

    #[test]
    fn hpop_rkf45_rejects_bad_tolerance() {
        let t = tle(ISS1, ISS2);
        for rel_tol in [0.0, f64::NAN, 1e-2] {
            let config = HpopConfig { gravity_degree: 2, integrator: Integrator::Rkf45, rel_tol, ..HpopConfig::default() };
            assert!(propagate(&t, &Propagator::Hpop(config), 1.0).is_err());
        }
    }

    #[test]
    fn invalid_time_is_an_error() {
        let t = tle(ISS1, ISS2);
        assert!(propagate(&t, &Propagator::TwoBody, f64::NAN).is_err());
        assert!(propagate(&t, &Propagator::Sgp4, f64::INFINITY).is_err());
    }
}
