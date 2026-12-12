//! Analytic ephemerides for the Sun, Moon and planets (low precision, M2). Positions are
//! geocentric ICRF km. Algorithms follow public low-precision formulae (Meeus); no external
//! ephemeris library or SPICE is used and no GPL/AGPL implementation was copied.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod bodies;
pub mod catalog;
pub mod origin;
pub mod solar;
pub mod spice;
pub mod trajectory;
pub mod universe;

pub use bodies::{BodyError, BodyFrame, BodyId, BodyState, FramePath};
pub use catalog::{BODIES, BodyCatalog, BodySpec};
pub use origin::{GlobalOrigin, Origin, body_state};
pub use spice::{KernelGraph, MAX_GRAPH_DEPTH, SpkSet, spk_body_state};

use stkcraft_frames::{Eop, Frame, transform};
use stkcraft_math::{Mat3, Vec3};
use stkcraft_time::{TaiSeconds, tt_from_tai};
use thiserror::Error;

pub const AU_KM: f64 = 149_597_870.7;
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

fn centuries_tt(t: TaiSeconds) -> Result<f64, EphemError> {
    stkcraft_trace::function(
        "ephem::centuries_tt",
        || serde_json::json!({"tai_seconds":t.0}),
        || {
            let tt = tt_from_tai(t).map_err(|_| EphemError::OutOfRange)?;
            let tc = (tt.0 + f64::from(stkcraft_time::TAI_EPOCH_OFFSET) - 43_200.0) / (86_400.0 * 36_525.0);
            if !tc.is_finite() || tc.abs() > 100.0 {
                return Err(EphemError::OutOfRange);
            }
            Ok(tc)
        },
        |value: &Result<_, EphemError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","value":v}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// A full-period preview window containing the requested epoch, within the fit's
/// published interval. The safety margin also permits the state's central-difference
/// velocity evaluations at either endpoint. This is an approximate historical/future
/// trajectory, not a closed osculating orbit or a high-precision ephemeris.
pub fn analytic_planet_preview_interval(time: TaiSeconds, period_seconds: f64) -> Result<(TaiSeconds, TaiSeconds), EphemError> {
    stkcraft_trace::function(
        "ephem::analytic_planet_preview_interval",
        || serde_json::json!({"tai_seconds":time.0,"period_seconds":period_seconds}),
        || {
            let to_tai = |centuries: f64| {
                centuries * 36_525.0 * 86_400.0 + 43_200.0 - f64::from(stkcraft_time::TAI_EPOCH_OFFSET) - stkcraft_time::TT_MINUS_TAI_SECONDS
            };
            let start = to_tai(PLANET_FIT_START_CENTURIES) + 1.0;
            let end = to_tai(PLANET_FIT_END_CENTURIES) - 1.0;
            if !time.0.is_finite()
                || !period_seconds.is_finite()
                || period_seconds <= 0.0
                || period_seconds > end - start
                || time.0 < start
                || time.0 > end
            {
                return Err(EphemError::OutOfRange);
            }
            let window_start = (time.0 - period_seconds * 0.5).clamp(start, end - period_seconds);
            Ok((TaiSeconds(window_start), TaiSeconds(window_start + period_seconds)))
        },
        |value: &Result<_, EphemError>| match value {
            Ok((a, b)) => serde_json::json!({"result":"ok","start_tai_s":a.0,"stop_tai_s":b.0,"accuracy":"unverified"}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn ecliptic_to_equatorial(v: Vec3, obliquity_rad: f64) -> Vec3 {
    stkcraft_trace::function(
        "ephem::ecliptic_to_equatorial",
        || serde_json::json!({"vector":[v.x,v.y,v.z],"obliquity_rad":obliquity_rad}),
        || Mat3::rot_x(obliquity_rad).mul_vec(v),
        |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
    )
}

/// Low-precision Sun (Meeus): geocentric ecliptic-of-date coordinates, then TOD -> ICRF.
fn sun_icrf(t: TaiSeconds, tc: f64) -> Result<Vec3, EphemError> {
    stkcraft_trace::function(
        "ephem::sun_icrf",
        || serde_json::json!({"tai_seconds":t.0,"tt_centuries":tc,"accuracy":"unverified"}),
        || {
            let l0 = (280.466_46 + 36_000.769_83 * tc + 0.000_303_2 * tc * tc).rem_euclid(360.0);
            let m = (357.529_11 + 35_999.050_29 * tc - 0.000_153_7 * tc * tc).to_radians();
            let e = 0.016_708_634 - 0.000_042_037 * tc - 0.000_000_126_7 * tc * tc;
            let center = (1.914_602 - 0.004_817 * tc - 0.000_014 * tc * tc) * m.sin()
                + (0.019_993 - 0.000_101 * tc) * (2.0 * m).sin()
                + 0.000_289 * (3.0 * m).sin();
            let true_long = (l0 + center) * DEG;
            let nu = m + center * DEG;
            let radius_au = 1.000_001_018 * (1.0 - e * e) / (1.0 + e * nu.cos());
            let ecliptic = Vec3::new(radius_au * AU_KM * true_long.cos(), radius_au * AU_KM * true_long.sin(), 0.0);
            let obliquity = (J2000_OBLIQUITY_DEG - 0.013_004_2 * tc) * DEG;
            let equatorial_of_date = ecliptic_to_equatorial(ecliptic, obliquity);
            transform(Frame::Tod, Frame::Icrf, equatorial_of_date, t, &Eop::default()).map_err(|_| EphemError::OutOfRange)
        },
        |value: &Result<_, EphemError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","position_km":[v.x,v.y,v.z],"accuracy":"unverified"}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// Low-precision Moon (Meeus, truncated series): geocentric ecliptic-of-date, then TOD -> ICRF.
fn moon_icrf(t: TaiSeconds, tc: f64) -> Result<Vec3, EphemError> {
    stkcraft_trace::function(
        "ephem::moon_icrf",
        || serde_json::json!({"tai_seconds":t.0,"tt_centuries":tc,"accuracy":"unverified"}),
        || {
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
            let obliquity = (J2000_OBLIQUITY_DEG - 0.013_004_2 * tc) * DEG;
            let equatorial_of_date = ecliptic_to_equatorial(ecliptic, obliquity);
            transform(Frame::Tod, Frame::Icrf, equatorial_of_date, t, &Eop::default()).map_err(|_| EphemError::OutOfRange)
        },
        |value: &Result<_, EphemError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","position_km":[v.x,v.y,v.z],"accuracy":"unverified"}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// J2000 ecliptic mean elements: a (AU), e, i, L, longitude of perihelion, longitude of node.
fn planet_elements(body: Body) -> Option<([f64; 6], [f64; 6])> {
    stkcraft_trace::function(
        "ephem::planet_elements",
        || serde_json::json!({"body":format!("{body:?}")}),
        || match body {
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
        },
        |value| serde_json::json!({"elements":value.map(|v|v.0),"rates":value.map(|v|v.1),"accuracy":"unverified"}),
    )
}

fn heliocentric_ecliptic(body: Body, tc: f64) -> Result<Vec3, EphemError> {
    stkcraft_trace::function(
        "ephem::heliocentric_ecliptic",
        || serde_json::json!({"body":format!("{body:?}"),"tt_centuries":tc,"accuracy":"unverified"}),
        || {
            // JPL's table 1 is fitted for 1800 through 2050; extrapolating it silently
            // would present unsupported planetary positions as scientific data.
            if !(PLANET_FIT_START_CENTURIES..PLANET_FIT_END_CENTURIES).contains(&tc) {
                return Err(EphemError::OutOfRange);
            }
            let (base, rate) = planet_elements(body).ok_or(EphemError::NotAvailable(body))?;
            let a = base[0] + rate[0] * tc;
            let e = (base[1] + rate[1] * tc).clamp(0.0, 0.999);
            let incl = (base[2] + rate[2] * tc) * DEG;
            let mean_longitude = (base[3] + rate[3] * tc).rem_euclid(360.0) * DEG;
            let varpi = (base[4] + rate[4] * tc).rem_euclid(360.0) * DEG;
            let node = (base[5] + rate[5] * tc).rem_euclid(360.0) * DEG;
            let m = (mean_longitude - varpi).rem_euclid(std::f64::consts::TAU);
            let mut ecc_anom = m;
            for _ in 0..12 {
                let f = ecc_anom - e * ecc_anom.sin() - m;
                let fp = 1.0 - e * ecc_anom.cos();
                if fp.abs() < 1e-15 {
                    break;
                }
                let step = f / fp;
                ecc_anom -= step;
                if step.abs() < 1e-14 {
                    break;
                }
            }
            let xv = a * (ecc_anom.cos() - e);
            let yv = a * (1.0 - e * e).max(0.0).sqrt() * ecc_anom.sin();
            let omega = varpi - node;
            let (so, co) = omega.sin_cos();
            let (si, ci) = incl.sin_cos();
            let (sn, cn) = node.sin_cos();
            let x = (cn * co - sn * so * ci) * xv + (-cn * so - sn * co * ci) * yv;
            let y = (sn * co + cn * so * ci) * xv + (-sn * so + cn * co * ci) * yv;
            let z = so * si * xv + co * si * yv;
            Ok(Vec3::new(x * AU_KM, y * AU_KM, z * AU_KM))
        },
        |value: &Result<_, EphemError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","position_km":[v.x,v.y,v.z],"accuracy":"unverified"}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn geocentric_planet_icrf(body: Body, tc: f64) -> Result<Vec3, EphemError> {
    stkcraft_trace::function(
        "ephem::geocentric_planet_icrf",
        || serde_json::json!({"body":format!("{body:?}"),"tt_centuries":tc,"accuracy":"unverified"}),
        || {
            let planet = heliocentric_ecliptic(body, tc)?;
            let earth = heliocentric_ecliptic(Body::Earth, tc)?;
            let geo_ecliptic = Vec3::new(planet.x - earth.x, planet.y - earth.y, planet.z - earth.z);
            Ok(ecliptic_to_equatorial(geo_ecliptic, J2000_OBLIQUITY_DEG * DEG))
        },
        |value: &Result<_, EphemError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","position_km":[v.x,v.y,v.z],"accuracy":"unverified"}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// ICRF position (km) of a body at a TAI instant, geocentric (Earth origin).
pub(crate) fn analytic_body_position_icrf(body: Body, t: TaiSeconds) -> Result<Vec3, EphemError> {
    stkcraft_trace::function(
        "ephem::analytic_body_position_icrf",
        || serde_json::json!({"body":format!("{body:?}"),"tai_seconds":t.0,"accuracy":"unverified"}),
        || {
            if !t.0.is_finite() {
                return Err(EphemError::OutOfRange);
            }
            let tc = centuries_tt(t)?;
            match body {
                Body::Earth => Ok(Vec3::new(0.0, 0.0, 0.0)),
                Body::Sun => sun_icrf(t, tc),
                Body::Moon => moon_icrf(t, tc),
                Body::Mercury | Body::Venus | Body::Mars | Body::Jupiter | Body::Saturn | Body::Uranus | Body::Neptune => {
                    geocentric_planet_icrf(body, tc)
                }
            }
        },
        |value: &Result<_, EphemError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","position_km":[v.x,v.y,v.z],"accuracy":"unverified"}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// Compatibility wrapper. New code should use body_state(BodyId, Origin, t); this maps the
/// legacy analytic Body enum to the geocentric origin without changing existing callers.
pub fn body_position_icrf(body: Body, t: TaiSeconds) -> Result<Vec3, EphemError> {
    stkcraft_trace::function(
        "ephem::body_position_icrf",
        || serde_json::json!({"body":format!("{body:?}"),"tai_seconds":t.0,"accuracy":"unverified"}),
        || {
            let body_id = BodyId::from_ephem_body(body).ok_or(EphemError::NotAvailable(body))?;
            crate::origin::body_state(body_id, Origin::Geocentric, t).map(|state| state.position_icrf_km).map_err(|error| match error {
                BodyError::OutOfRange | BodyError::NonFinite => EphemError::OutOfRange,
                BodyError::Unsupported(_) | BodyError::Unavailable(_) => EphemError::NotAvailable(body),
            })
        },
        |value: &Result<_, EphemError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","position_km":[v.x,v.y,v.z],"accuracy":"unverified"}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> TaiSeconds {
        let __trace = stkcraft_trace::begin("crates::ephem::src::lib::t", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            TaiSeconds(800_000_000.0) // 2026-05-13 ish
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sun_is_about_one_au() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::lib::sun_is_about_one_au", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let r = body_position_icrf(Body::Sun, t()).unwrap();
            let au = r.norm() / AU_KM;
            assert!((0.97..1.03).contains(&au), "Sun distance = {au} AU");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn moon_is_about_384400_km() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::lib::moon_is_about_384400_km", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let r = body_position_icrf(Body::Moon, t()).unwrap();
            let km = r.norm();
            assert!((350_000.0..410_000.0).contains(&km), "Moon distance = {km} km");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn planet_distances_have_expected_magnitude() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::lib::planet_distances_have_expected_magnitude", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn earth_is_at_origin() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::lib::earth_is_at_origin", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(body_position_icrf(Body::Earth, t()).unwrap().norm(), 0.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn invalid_time_is_an_error() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::lib::invalid_time_is_an_error", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(matches!(body_position_icrf(Body::Sun, TaiSeconds(f64::NAN)), Err(EphemError::OutOfRange)));
            assert!(matches!(body_position_icrf(Body::Moon, TaiSeconds(f64::INFINITY)), Err(EphemError::OutOfRange)));
            assert!(matches!(body_position_icrf(Body::Mars, TaiSeconds(1.0e18)), Err(EphemError::OutOfRange)));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn jpl_planetary_fit_is_not_extrapolated_outside_its_published_interval() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::lib::jpl_planetary_fit_is_not_extrapolated_outside_its_published_interval", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for tc in [-2.0, 0.51, f64::NAN] {
                assert!(matches!(heliocentric_ecliptic(Body::Saturn, tc), Err(EphemError::OutOfRange)));
            }
            for tc in [-1.999_958_932_238_193, 0.0, 0.509_993_155_373_032] {
                assert!(heliocentric_ecliptic(Body::Saturn, tc).is_ok());
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn preview_window_respects_fit_bounds_and_contains_current_epoch() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::lib::preview_window_respects_fit_bounds_and_contains_current_epoch", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for body_period_days in [87.969, 10_759.22, 60_189.0] {
                for time in [TaiSeconds(-5_000_000_000.0), TaiSeconds(800_000_000.0), TaiSeconds(1_500_000_000.0)] {
                    let duration = body_period_days * 86_400.0;
                    let (start, end) = analytic_planet_preview_interval(time, duration).unwrap();
                    assert!(start.0 <= time.0 && end.0 >= time.0);
                    assert!((end.0 - start.0 - duration).abs() < 1e-6);
                    assert!(centuries_tt(TaiSeconds(start.0 - 0.5)).unwrap() >= PLANET_FIT_START_CENTURIES);
                    assert!(centuries_tt(TaiSeconds(end.0 + 0.5)).unwrap() < PLANET_FIT_END_CENTURIES);
                }
            }
            assert!(analytic_planet_preview_interval(TaiSeconds(f64::NAN), 100.0).is_err());
            assert!(analytic_planet_preview_interval(TaiSeconds(800_000_000.0), f64::INFINITY).is_err());
            assert!(analytic_planet_preview_interval(TaiSeconds(800_000_000.0), -1.0).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
