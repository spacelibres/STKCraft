//! Analytic ephemerides for the Sun, Moon and planets (low precision, M2). Positions are
//! geocentric ICRF km. Algorithms follow public low-precision formulae (Meeus); no external
//! ephemeris library or SPICE is used and no GPL/AGPL implementation was copied.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod bodies;
pub mod catalog;
pub mod kernel_catalog;
pub mod origin;
pub mod solar;
pub mod spice;
pub mod trajectory;
pub mod universe;

pub use bodies::{BodyError, BodyFrame, BodyId, BodyState, FramePath};
pub use catalog::{BODIES, BodyCatalog, BodySpec};
pub use origin::{GlobalOrigin, Origin, body_state};
pub use spice::{KernelGraph, MAX_GRAPH_DEPTH, SpkSet, spk_body_state};

use stkcraft_frames::{Eop, Frame, ecliptic_to_equatorial, transform};
use stkcraft_math::Vec3;
use stkcraft_time::{Epoch, TimeSpan};
use stkcraft_trace::json;
use thiserror::Error;

pub use stkcraft_modules::propagation::lunisolar::AU_KM;
pub const EARTH_RADIUS_KM: f64 = 6_371.0;
const DEG: f64 = std::f64::consts::PI / 180.0;
const J2000_OBLIQUITY_DEG: f64 = 23.439_291_1;
// JPL's short-range planetary fit is published for 1800 through 2050.
const PLANET_FIT_START_CENTURIES: f64 = -1.999_958_932_238_193;
const PLANET_FIT_END_CENTURIES: f64 = 0.509_993_155_373_032_1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Sun,
    Moon,
    Mercury,
    Venus,
    Earth,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
}

#[derive(Debug, Error)]
pub enum EphemError {
    #[error("ephemeris is not available for {0:?} in M2")]
    NotAvailable(Body),
    #[error("time is out of range")]
    OutOfRange,
}

fn centuries_tt(t: Epoch) -> Result<f64, EphemError> {
    let tc = stkcraft_time::tt_seconds_since_j2000(t) / (86_400.0 * 36_525.0);
    if !tc.is_finite() || tc.abs() > 100.0 {
        return Err(EphemError::OutOfRange);
    }
    Ok(tc)
}

/// A full-period preview window containing the requested epoch, within the fit's
/// published interval. The safety margin also permits the state's central-difference
/// velocity evaluations at either endpoint. This is an approximate historical/future
/// trajectory, not a closed osculating orbit or a high-precision ephemeris.
pub fn analytic_planet_preview_interval(time: Epoch, period_seconds: f64) -> Result<(Epoch, Epoch), EphemError> {
    let result = analytic_planet_preview_interval_untraced(time, period_seconds);
    stkcraft_trace::function_result("ephem::analytic_planet_preview_interval", || {
        json!({
            "input": {"epoch_tai": time.parts().ok(), "period_seconds": period_seconds, "time_scale": "TAI"},
            "output": {"start_tai": result.as_ref().ok().and_then(|(start, _)| start.parts().ok()),
                "end_tai": result.as_ref().ok().and_then(|(_, end)| end.parts().ok())},
            "error_class": result.as_ref().err().map(|_| "out_of_range"),
        })
    });
    result
}

fn analytic_planet_preview_interval_untraced(time: Epoch, period_seconds: f64) -> Result<(Epoch, Epoch), EphemError> {
    let out = |_| EphemError::OutOfRange;
    let at_centuries = |centuries: f64| {
        TimeSpan::from_seconds_f64(centuries * 36_525.0 * 86_400.0)
            .and_then(|span| Epoch::from_tai_nanoseconds(stkcraft_time::J2000_TT_TAI_NANOSECONDS).checked_add(span))
            .map_err(out)
    };
    let one_second = TimeSpan::from_nanoseconds(1_000_000_000);
    let start = at_centuries(PLANET_FIT_START_CENTURIES)?.checked_add(one_second).map_err(out)?;
    let end = at_centuries(PLANET_FIT_END_CENTURIES)?.checked_sub(one_second).map_err(out)?;
    if !period_seconds.is_finite() || period_seconds <= 0.0 {
        return Err(EphemError::OutOfRange);
    }
    let period = TimeSpan::from_seconds_f64(period_seconds).map_err(out)?;
    if period > end.duration_since(start).map_err(out)? || time < start || time > end {
        return Err(EphemError::OutOfRange);
    }
    let latest = end.checked_sub(period).map_err(out)?;
    let window_start = time.checked_sub(TimeSpan::from_nanoseconds(period.as_nanoseconds() / 2)).map_err(out)?.clamp(start, latest);
    Ok((window_start, window_start.checked_add(period).map_err(out)?))
}

/// Low-precision Sun (Meeus): geocentric ecliptic-of-date coordinates, then TOD -> ICRF.
fn sun_icrf(t: Epoch, tc: f64) -> Result<Vec3, EphemError> {
    let l0 = (280.466_46 + 36_000.769_83 * tc + 0.000_303_2 * tc * tc).rem_euclid(360.0);
    let m = (357.529_11 + 35_999.050_29 * tc - 0.000_153_7 * tc * tc).to_radians();
    let e = 0.016_708_634 - 0.000_042_037 * tc - 0.000_000_126_7 * tc * tc;
    let center =
        (1.914_602 - 0.004_817 * tc - 0.000_014 * tc * tc) * m.sin() + (0.019_993 - 0.000_101 * tc) * (2.0 * m).sin() + 0.000_289 * (3.0 * m).sin();
    let true_long = (l0 + center) * DEG;
    let nu = m + center * DEG;
    let radius_au = 1.000_001_018 * (1.0 - e * e) / (1.0 + e * nu.cos());
    let ecliptic = Vec3::new(radius_au * AU_KM * true_long.cos(), radius_au * AU_KM * true_long.sin(), 0.0);
    ecliptic_of_date_to_icrf("ephem::sun_icrf", t, tc, ecliptic)
}

/// Low-precision Moon (Meeus, truncated series): geocentric ecliptic-of-date, then TOD -> ICRF.
fn moon_icrf(t: Epoch, tc: f64) -> Result<Vec3, EphemError> {
    let lp = (218.316_447_7 + 481_267.881_234_21 * tc).rem_euclid(360.0);
    let d = (297.850_192_1 + 445_267.111_403_4 * tc).to_radians();
    let m = (357.529_109_2 + 35_999.050_290_9 * tc).to_radians();
    let mp = (134.963_396_4 + 477_198.867_505_5 * tc).to_radians();
    let f = (93.272_095_0 + 483_202.017_523_3 * tc).to_radians();

    let lon_deg = lp + 6.288_774 * mp.sin() + 1.274_027 * (2.0 * d - mp).sin() + 0.658_314 * (2.0 * d).sin() + 0.213_618 * (2.0 * mp).sin()
        - 0.185_116 * m.sin()
        - 0.114_332 * (2.0 * f).sin()
        + 0.058_793 * (2.0 * d - 2.0 * mp).sin()
        + 0.057_066 * (2.0 * d - m - mp).sin()
        + 0.053_322 * (2.0 * d + mp).sin()
        + 0.045_758 * (2.0 * d - m).sin()
        - 0.040_923 * (m - mp).sin()
        - 0.034_720 * d.sin()
        - 0.030_383 * (m + mp).sin();
    let lat_deg = 5.128_122 * f.sin()
        + 0.280_602 * (mp + f).sin()
        + 0.277_693 * (mp - f).sin()
        + 0.173_237 * (2.0 * d - f).sin()
        + 0.055_413 * (2.0 * d - mp + f).sin()
        + 0.046_271 * (2.0 * d - mp - f).sin()
        + 0.032_573 * (2.0 * d + f).sin()
        + 0.017_198 * (2.0 * mp + f).sin()
        + 0.009_266 * (2.0 * d + mp - f).sin()
        + 0.008_822 * (2.0 * mp - f).sin();
    let distance_km =
        385_000.56 - 20_905.355 * mp.cos() - 3_699.111 * (2.0 * d - mp).cos() - 2_955.968 * (2.0 * d).cos() - 569.925 * (2.0 * mp).cos()
            + 48.888 * m.cos()
            - 3.149 * (2.0 * f).cos()
            + 246.158 * (2.0 * d - 2.0 * mp).cos()
            - 152.138 * (2.0 * d - m - mp).cos()
            - 170.733 * (2.0 * d + mp).cos()
            - 204.586 * (2.0 * d - m).cos()
            - 129.620 * (m - mp).cos()
            + 108.743 * d.cos()
            + 104.755 * (m + mp).cos();

    let lon = lon_deg * DEG;
    let lat = lat_deg * DEG;
    let ecliptic = Vec3::new(distance_km * lat.cos() * lon.cos(), distance_km * lat.cos() * lon.sin(), distance_km * lat.sin());
    ecliptic_of_date_to_icrf("ephem::moon_icrf", t, tc, ecliptic)
}

/// The low-precision Sun and Moon series share their obliquity of date.
/// Trace the caller even when the tilt fails before the TOD transformation.
fn ecliptic_of_date_to_icrf(function: &'static str, t: Epoch, tc: f64, ecliptic_km: Vec3) -> Result<Vec3, EphemError> {
    let obliquity = (J2000_OBLIQUITY_DEG - 0.013_004_2 * tc) * DEG;
    let result = ecliptic_to_equatorial(ecliptic_km, obliquity)
        .ok_or(EphemError::OutOfRange)
        .and_then(|v| transform(Frame::Tod, Frame::Icrf, v, t, &Eop::default()).map_err(|_| EphemError::OutOfRange));
    stkcraft_trace::function_result("ephem::ecliptic_of_date_to_icrf", || {
        json!({
            "input":{"caller":function,"frame":"ecliptic of date","epoch_tai":t.parts().ok(),"tt_julian_centuries":tc,
                     "position_km":[ecliptic_km.x,ecliptic_km.y,ecliptic_km.z],"obliquity_rad":obliquity,"eop":"default"},
            "output":{"frame":"ICRF","position_km":result.as_ref().ok().map(|v|[v.x,v.y,v.z])},"error":result.is_err()
        })
    });
    stkcraft_trace::function_result(function, || {
        json!({
            "input": {"epoch_tai": t.parts().ok(), "tt_julian_centuries": tc, "time_scale": "TAI", "source": "analytic Meeus series"},
            "output": {"frame":"ICRF", "position_icrf_km": result.as_ref().ok().map(|v| [v.x, v.y, v.z]), "origin": "geocentric"},
            "error_class": result.as_ref().err().map(|_| "out_of_range"),
        })
    });
    result
}

/// JPL J2000 ecliptic fit: a (AU), e, i, L, longitude of perihelion, longitude of node.
/// The Earth row represents the Earth-Moon barycenter.
fn planet_elements(body: Body) -> Option<([f64; 6], [f64; 6])> {
    match body {
        Body::Mercury => Some((
            [0.387_099_27, 0.205_635_93, 7.004_979_02, 252.250_323_50, 77.457_796_28, 48.330_765_93],
            [0.000_000_37, 0.000_019_06, -0.005_947_49, 149_472.674_111_75, 0.160_476_89, -0.125_340_81],
        )),
        Body::Venus => Some((
            [0.723_335_66, 0.006_776_72, 3.394_676_05, 181.979_099_50, 131.602_467_18, 76.679_842_55],
            [0.000_003_90, -0.000_041_07, -0.000_788_90, 58_517.815_387_29, 0.002_683_29, -0.277_694_18],
        )),
        Body::Earth => Some((
            [1.000_002_61, 0.016_711_23, -0.000_015_31, 100.464_571_66, 102.937_681_93, 0.0],
            [0.000_005_62, -0.000_043_92, -0.012_946_68, 35_999.372_449_81, 0.323_273_64, 0.0],
        )),
        Body::Mars => Some((
            [1.523_710_34, 0.093_394_10, 1.849_691_42, -4.553_432_05, -23.943_629_59, 49.559_538_91],
            [0.000_018_47, 0.000_078_82, -0.008_131_31, 19_140.302_684_99, 0.444_410_88, -0.292_573_43],
        )),
        Body::Jupiter => Some((
            [5.202_887_00, 0.048_386_24, 1.304_396_95, 34.396_440_51, 14.728_479_83, 100.473_909_09],
            [-0.000_116_07, -0.000_132_53, -0.001_837_14, 3_034.746_127_75, 0.212_526_68, 0.204_691_06],
        )),
        Body::Saturn => Some((
            [9.536_675_94, 0.053_861_79, 2.485_991_87, 49.954_244_23, 92.598_878_31, 113.662_424_48],
            [-0.001_250_60, -0.000_509_91, 0.001_936_09, 1_222.493_622_01, -0.418_972_16, -0.288_677_94],
        )),
        Body::Uranus => Some((
            [19.189_164_64, 0.047_257_44, 0.772_637_83, 313.238_104_51, 170.954_276_30, 74.016_925_03],
            [-0.001_961_76, -0.000_043_97, -0.002_429_39, 428.482_027_85, 0.408_052_81, 0.042_405_89],
        )),
        Body::Neptune => Some((
            [30.069_922_76, 0.008_590_48, 1.770_043_47, -55.120_029_69, 44.964_762_27, 131.784_225_74],
            [0.000_262_91, 0.000_051_05, 0.000_353_72, 218.459_453_25, -0.322_414_64, -0.005_086_64],
        )),
        Body::Sun | Body::Moon => None,
    }
}

fn heliocentric_ecliptic(body: Body, tc: f64) -> Result<Vec3, EphemError> {
    let result = (|| {
        // Preserve the existing TT approximation and JPL table 1 date limits.
        if !(PLANET_FIT_START_CENTURIES..PLANET_FIT_END_CENTURIES).contains(&tc) {
            return Err(EphemError::OutOfRange);
        }
        let (base, rate) = planet_elements(body).ok_or(EphemError::NotAvailable(body))?;
        let a = base[0] + rate[0] * tc;
        let e = base[1] + rate[1] * tc;
        let incl = (base[2] + rate[2] * tc) * DEG;
        let mean_longitude = (base[3] + rate[3] * tc).rem_euclid(360.) * DEG;
        let varpi = (base[4] + rate[4] * tc).rem_euclid(360.) * DEG;
        let node = (base[5] + rate[5] * tc).rem_euclid(360.) * DEG;
        // JPL's fit gives positions. Do not invent a gravitational parameter
        // to request an instantaneous velocity from an element state routine.
        let eccentric = stkcraft_mathlib::formulas::orbit::kepler_equation(e, mean_longitude - varpi).ok_or(EphemError::OutOfRange)?;
        let (s, c) = eccentric.sin_cos();
        let orbital_au = Vec3::new(a * (c - e), a * (1. - e * e).sqrt() * s, 0.);
        let rotation = stkcraft_frames::active_zxz([node, incl, varpi - node]).ok_or(EphemError::OutOfRange)?;
        let km = rotation.mul_vec(orbital_au).scale(AU_KM);
        if ![km.x, km.y, km.z].into_iter().all(f64::is_finite) {
            return Err(EphemError::OutOfRange);
        }
        Ok(km)
    })();
    stkcraft_trace::function_result("ephem::heliocentric_ecliptic", || {
        json!({
            "input":{"body":format!("{body:?}"),"source":"JPL short-range table 1","earth_moon_barycenter":body==Body::Earth,
                "time_scale":"TT","centuries_since_j2000":tc,"solver":"orbit.twobody.kepler","rotation":"frames.rotation.perifocal"},
            "output":{"frame":"J2000 ecliptic","origin":"Sun","position_km":result.as_ref().ok().map(|v|[v.x,v.y,v.z])},
            "error":result.is_err()
        })
    });
    result
}

fn geocentric_planet_icrf(body: Body, tc: f64) -> Result<Vec3, EphemError> {
    let result = (|| {
        let planet = heliocentric_ecliptic(body, tc)?;
        // JPL supplies the Earth-Moon barycenter, a proxy in this preview only.
        let emb = heliocentric_ecliptic(Body::Earth, tc)?;
        ecliptic_to_equatorial(planet - emb, J2000_OBLIQUITY_DEG * DEG).ok_or(EphemError::OutOfRange)
    })();
    stkcraft_trace::function_result("ephem::geocentric_planet_icrf", || {
        json!({
            "input":{"body":format!("{body:?}"),"source":"JPL short-range table 1","tt_centuries_since_j2000":tc,"obliquity_deg":J2000_OBLIQUITY_DEG},
            "output":{"frame":"ICRF approximation","origin_proxy":"Earth-Moon barycenter","position_km":result.as_ref().ok().map(|v|[v.x,v.y,v.z])},
            "error":result.is_err()
        })
    });
    result
}

/// ICRF position (km) of a body at a TAI instant, geocentric (Earth origin).
pub(crate) fn analytic_body_position_icrf(body: Body, t: Epoch) -> Result<Vec3, EphemError> {
    let result = analytic_body_position_icrf_untraced(body, t);
    stkcraft_trace::function_result("ephem::analytic_body_position_icrf", || {
        json!({
            "input": {"body": format!("{body:?}"), "epoch_tai": t.parts().ok(), "time_scale": "TAI"},
            "output": {"position_icrf_km": result.as_ref().ok().map(|v| [v.x, v.y, v.z]), "frame": "ICRF", "origin": "geocentric"},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

fn analytic_body_position_icrf_untraced(body: Body, t: Epoch) -> Result<Vec3, EphemError> {
    let tc = centuries_tt(t)?;
    match body {
        Body::Earth => Ok(Vec3::new(0.0, 0.0, 0.0)),
        Body::Sun => sun_icrf(t, tc),
        Body::Moon => moon_icrf(t, tc),
        Body::Mercury | Body::Venus | Body::Mars | Body::Jupiter | Body::Saturn | Body::Uranus | Body::Neptune => geocentric_planet_icrf(body, tc),
    }
}

/// Compatibility wrapper. New code should use body_state(BodyId, Origin, t); this maps the
/// legacy analytic Body enum to the geocentric origin without changing existing callers.
pub fn body_position_icrf(body: Body, t: Epoch) -> Result<Vec3, EphemError> {
    let body_id = BodyId::from_ephem_body(body).ok_or(EphemError::NotAvailable(body))?;
    crate::origin::body_state(body_id, Origin::Geocentric, t).map(|state| state.position_icrf_km).map_err(|error| match error {
        BodyError::OutOfRange | BodyError::NonFinite => EphemError::OutOfRange,
        BodyError::Unsupported(_) | BodyError::Unavailable(_) => EphemError::NotAvailable(body),
    })
}

#[cfg(test)]
#[path = "../../../tests/support/trace.rs"]
mod test_trace;

#[cfg(test)]
mod tests {
    use super::*;

    fn tai(seconds: i64) -> Epoch {
        Epoch::from_tai_nanoseconds(i128::from(seconds) * 1_000_000_000)
    }

    fn t() -> Epoch {
        tai(800_000_000) // 2026-05-13 ish
    }

    #[test]
    fn sun_is_about_one_au() {
        let r = body_position_icrf(Body::Sun, t()).unwrap();
        let au = r.norm() / AU_KM;
        assert!((0.97..1.03).contains(&au), "Sun distance = {au} AU");
    }

    #[test]
    fn moon_is_about_384400_km() {
        let r = body_position_icrf(Body::Moon, t()).unwrap();
        let km = r.norm();
        assert!((350_000.0..410_000.0).contains(&km), "Moon distance = {km} km");
    }

    #[test]
    fn orbit_and_attitude_use_registered_formulas() {
        let rows = crate::test_trace::capture(|| {
            assert!(heliocentric_ecliptic(Body::Mars, 0.).is_ok());
            assert!(heliocentric_ecliptic(Body::Mars, f64::NAN).is_err());
            assert!(BodyFrame::body_fixed(BodyId::Mars).rotation_from_icrf(t()).is_ok());
        });
        let named = |name: &str| rows.iter().filter(|r| r["function"] == name).collect::<Vec<_>>();
        assert_eq!(named("mathlib::orbit::kepler_equation").len(), 1);
        assert_eq!(named("mathlib::frames::perifocal_to_inertial").len(), 2);
        let evaluations = named("ephem::heliocentric_ecliptic");
        assert_eq!(evaluations[0]["input"]["time_scale"], "TT");
        assert_eq!(evaluations[0]["output"]["frame"], "J2000 ecliptic");
        assert_eq!(evaluations[0]["error"], false);
        assert_eq!(evaluations[1]["error"], true);
    }

    #[test]
    fn preview_errors_keep_the_calling_body_and_source_in_the_trace() {
        let epoch = t();
        let tc = centuries_tt(epoch).unwrap();
        let rows = crate::test_trace::capture(|| {
            for (value, valid) in [(tc, true), (f64::NAN, false)] {
                assert_eq!(sun_icrf(epoch, value).is_ok(), valid);
                assert_eq!(moon_icrf(epoch, value).is_ok(), valid);
                assert_eq!(geocentric_planet_icrf(Body::Mars, value).is_ok(), valid);
            }
        });
        let transforms: Vec<_> = rows.iter().filter(|r| r["function"] == "ephem::ecliptic_of_date_to_icrf").collect();
        assert_eq!(transforms.len(), 4);
        assert_eq!(transforms[0]["error"], false);
        assert_eq!(transforms[2]["error"], true);
        for name in ["ephem::sun_icrf", "ephem::moon_icrf"] {
            let entries: Vec<_> = rows.iter().filter(|r| r["function"] == name).collect();
            assert_eq!(entries.len(), 2, "{name}");
            assert_eq!(entries[0]["output"]["frame"], "ICRF");
            assert_eq!(entries[1]["error_class"], "out_of_range");
        }
        let planet: Vec<_> = rows.iter().filter(|r| r["function"] == "ephem::geocentric_planet_icrf").collect();
        assert_eq!(planet[0]["output"]["origin_proxy"], "Earth-Moon barycenter");
        assert_eq!(planet[0]["error"], false);
        assert_eq!(planet[1]["error"], true);
    }

    #[test]
    fn planet_fit_matches_bisection_and_an_independent_orbital_basis() {
        // JPL short-range fit. Check the evaluation independently of the input
        // coefficients, without inferring a solar GM or a velocity for the fit.
        let mut worst = 0.0_f64;
        for body in [Body::Mercury, Body::Venus, Body::Earth, Body::Mars, Body::Jupiter, Body::Saturn, Body::Uranus, Body::Neptune] {
            let (base, rate) = planet_elements(body).unwrap();
            for tc in [PLANET_FIT_START_CENTURIES, -1., 0., 0.25, 0.5, PLANET_FIT_END_CENTURIES.next_down()] {
                let [a, e, i, l, varpi, node] = std::array::from_fn(|k| base[k] + rate[k] * tc);
                let mean = (l.rem_euclid(360.) - varpi.rem_euclid(360.)).rem_euclid(360.).to_radians();
                let (mut lo, mut hi) = (0.0_f64, std::f64::consts::TAU);
                for _ in 0..64 {
                    let mid = (lo + hi) * 0.5;
                    if mid - e * mid.sin() < mean {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let (sn, cn) = node.to_radians().sin_cos();
                let (si, ci) = i.to_radians().sin_cos();
                let (sa, ca) = (varpi - node).to_radians().sin_cos();
                let ascending = Vec3::new(cn, sn, 0.);
                let normal = Vec3::new(si * sn, -si * cn, ci);
                let p = ascending.scale(ca) + normal.cross(ascending).scale(sa);
                let q = normal.cross(p);
                let expected = p.scale(hi.cos() - e) + q.scale((1. - e * e).sqrt() * hi.sin());
                let delta = heliocentric_ecliptic(body, tc).unwrap().scale(1. / (a * AU_KM)) - expected;
                let error = delta.x.hypot(delta.y).hypot(delta.z);
                assert!(error.is_finite());
                worst = worst.max(error);
            }
        }
        eprintln!("planetary fit, worst error / semimajor axis = {worst:e}");
        assert!(worst < 5e-14, "{worst:e}");
    }

    #[test]
    fn planet_distances_have_expected_magnitude() {
        let cases = [
            (Body::Mercury, 0.5, 1.5),
            (Body::Venus, 0.25, 1.8),
            (Body::Mars, 0.35, 2.8),
            (Body::Jupiter, 3.8, 6.5),
            (Body::Saturn, 7.5, 11.5),
            (Body::Uranus, 17.0, 21.5),
            (Body::Neptune, 28.0, 31.5),
        ];
        for (body, min, max) in cases {
            let au = body_position_icrf(body, t()).unwrap().norm() / AU_KM;
            assert!((min..max).contains(&au), "{body:?} geocentric distance = {au} AU");
        }
    }

    #[test]
    fn earth_is_at_origin() {
        assert_eq!(body_position_icrf(Body::Earth, t()).unwrap().norm(), 0.0);
    }

    #[test]
    fn invalid_time_is_an_error() {
        assert!(matches!(body_position_icrf(Body::Sun, tai(1_000_000_000_000_000_000)), Err(EphemError::OutOfRange)));
        assert!(matches!(body_position_icrf(Body::Moon, tai(-1_000_000_000_000_000_000)), Err(EphemError::OutOfRange)));
        assert!(matches!(body_position_icrf(Body::Mars, Epoch::from_tai_nanoseconds(i128::MAX)), Err(EphemError::OutOfRange)));
    }

    #[test]
    fn jpl_planetary_fit_is_not_extrapolated_outside_its_published_interval() {
        for tc in [-2.0, 0.51, f64::NAN] {
            assert!(matches!(heliocentric_ecliptic(Body::Saturn, tc), Err(EphemError::OutOfRange)));
        }
        for tc in [-1.999_958_932_238_193, 0.0, 0.509_993_155_373_032] {
            assert!(heliocentric_ecliptic(Body::Saturn, tc).is_ok());
        }
    }

    #[test]
    fn preview_window_respects_fit_bounds_and_contains_current_epoch() {
        for body_period_days in [87.969, 10_759.22, 60_189.0] {
            for time in [tai(-5_000_000_000), tai(800_000_000), tai(1_500_000_000)] {
                let duration = body_period_days * 86_400.0;
                let (start, end) = analytic_planet_preview_interval(time, duration).unwrap();
                assert!(start <= time && end >= time);
                assert!((end.duration_since(start).unwrap().seconds_f64() - duration).abs() < 1e-6);
                let half = TimeSpan::from_nanoseconds(500_000_000);
                assert!(centuries_tt(start.checked_sub(half).unwrap()).unwrap() >= PLANET_FIT_START_CENTURIES);
                assert!(centuries_tt(end.checked_add(half).unwrap()).unwrap() < PLANET_FIT_END_CENTURIES);
            }
        }
        assert!(analytic_planet_preview_interval(tai(1_000_000_000_000), 100.0).is_err());
        assert!(analytic_planet_preview_interval(tai(800_000_000), f64::INFINITY).is_err());
        assert!(analytic_planet_preview_interval(tai(800_000_000), -1.0).is_err());
    }
}
