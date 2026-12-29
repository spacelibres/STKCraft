//! Geometric solar illumination in one common coordinate frame and epoch.
//!
//! The incidence angle is measured between the outward surface normal and the
//! direction from the surface point to the Sun, as in NAIF's illumination geometry:
//! https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ilumin_c.html
//! This geometry does not apply light-time, aberration, atmospheric refraction,
//! eclipse or model-accuracy corrections. Its inputs must share a frame and epoch.

use crate::{Body, BodyId, spice::Spk};
use stkcraft_math::Vec3;
use stkcraft_modules::propagation::lunisolar;
use stkcraft_time::{Epoch, SpiceTimeModel};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("lunisolar ephemeris unavailable")]
pub struct LunisolarUnavailable;

/// The engine requires the pinned DE440s kernel and checks its selected LSK.
/// A standalone Rust caller is responsible for its own ET model.
/// AnalyticPreview is an explicit, low-precision compatibility mode.
#[derive(Clone, Copy)]
pub enum LunisolarSource<'a> {
    AnalyticPreview,
    De440s { spk: &'a Spk, time: SpiceTimeModel },
}

impl LunisolarSource<'_> {
    /// The force and position traces identify this constant selection.
    pub const fn name(self) -> &'static str {
        match self {
            Self::AnalyticPreview => "analyticPreview",
            Self::De440s { .. } => "de440s",
        }
    }

    /// Simultaneous geometric Sun and optional Moon in geocentric ICRF km
    /// for a Newtonian TT-rate model. No light time or velocity derivative.
    pub fn positions(self, tai: Epoch, moon: bool) -> Result<(Vec3, Option<Vec3>), LunisolarUnavailable> {
        let mut et = None;
        let result = (|| match self {
            Self::AnalyticPreview => {
                let at = |body| crate::analytic_body_position_icrf(body, tai).map_err(|_| LunisolarUnavailable);
                Ok((at(Body::Sun)?, moon.then(|| at(Body::Moon)).transpose()?))
            }
            Self::De440s { spk, time } => {
                if spk.verified_sha256() != Some(lunisolar::SPK_SHA256) || spk.frame1_axes() != stkcraft_frames::Frame::Icrf {
                    return Err(LunisolarUnavailable);
                }
                let seconds = time.et_from_epoch(tai).map_err(|_| LunisolarUnavailable)?;
                et = Some(seconds);
                let at = |body: BodyId| {
                    spk.state_between(body.naif_id(), BodyId::Earth.naif_id(), seconds)
                        .map(|state| state.position_km.scale(lunisolar::TDB_TO_TT_SCALE))
                        .map_err(|_| LunisolarUnavailable)
                };
                Ok((at(BodyId::Sun)?, moon.then(|| at(BodyId::Moon)).transpose()?))
            }
        })();
        stkcraft_trace::function_result("ephem::solar::LunisolarSource::positions", || {
            stkcraft_trace::json!({
                "input":{"epoch_tai":tai.parts().ok(),"et_s":et,"moon":moon,"source":self.name(),"model":lunisolar::ID},
                "output":result.as_ref().ok().map(|(s,m)|stkcraft_trace::json!({"sun_icrf_km":[s.x,s.y,s.z],"moon_icrf_km":m.map(|v|[v.x,v.y,v.z])})),
                "error":result.is_err()
            })
        });
        result
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SolarGeometryError {
    #[error("solar geometry contains a non-finite or zero-length vector")]
    InvalidVector,
}

/// Unit direction from the observer to the Sun; positions must share units, frame and epoch.
pub fn direction_to_sun(observer: Vec3, sun: Vec3) -> Result<Vec3, SolarGeometryError> {
    let relative = sun - observer;
    let result = stkcraft_modules::geometry::unit_direction([relative.x, relative.y, relative.z])
        .map(|[x, y, z]| Vec3::new(x, y, z))
        .ok_or(SolarGeometryError::InvalidVector);
    stkcraft_trace::function_result("ephem::solar::direction_to_sun", || {
        stkcraft_trace::json!({
            "input":{"frame":"common_cartesian","epoch":"simultaneous","unit":"common_length",
                "source":stkcraft_modules::releases::GEOMETRY_REVISION,"observer":[observer.x,observer.y,observer.z],"sun":[sun.x,sun.y,sun.z]},
            "output":{"unit_direction":result.as_ref().ok().map(|v|[v.x,v.y,v.z])},"error":result.is_err()
        })
    });
    result
}

/// Angle in radians from the outward normal to the observer-to-Sun direction, in [0, pi].
pub fn incidence_angle(toward_sun: Vec3, outward_normal: Vec3) -> Result<f64, SolarGeometryError> {
    let ray = [toward_sun.x, toward_sun.y, toward_sun.z];
    let normal = [outward_normal.x, outward_normal.y, outward_normal.z];
    let result = stkcraft_modules::geometry::checked_separation(ray, normal).ok_or(SolarGeometryError::InvalidVector);
    stkcraft_trace::function_result("ephem::solar::incidence_angle", || {
        stkcraft_trace::json!({
            "input":{"frame":"common_cartesian","epoch":"simultaneous","source":stkcraft_modules::releases::GEOMETRY_REVISION,
                "ray":ray,"outward_normal":normal,"scale":"independent_positive"},
            "output":{"incidence_rad":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_math::Vec3;

    #[test]
    fn extreme_solar_rays_match_axis_geometry_and_trace_failures() {
        let rows = crate::test_trace::capture(|| {
            let x = Vec3::new(1., 0., 0.);
            let small = f64::from_bits(1);
            for (a, b) in [(1., 1e-12), (-1., 1e-12), (small, small), (small, small * 2.), (f64::MAX, f64::MAX), (1., small)] {
                let v = Vec3::new(a, b, 0.);
                let max = a.abs().max(b);
                let expected = (b / max).atan2(a / max);
                let actual = incidence_angle(v, x).unwrap();
                assert!((actual - expected).abs() <= 4. * f64::EPSILON * expected, "{a:e},{b:e}: {actual} vs {expected}");
                assert_eq!(actual, incidence_angle(x, v).unwrap());
                let unit = direction_to_sun(Vec3::ZERO, v).unwrap();
                assert!((unit.norm() - 1.).abs() <= 4. * f64::EPSILON);
            }
            assert_eq!(incidence_angle(Vec3::ZERO, x), Err(SolarGeometryError::InvalidVector));
            assert_eq!(direction_to_sun(x, x), Err(SolarGeometryError::InvalidVector));
        });
        for name in ["ephem::solar::incidence_angle", "ephem::solar::direction_to_sun"] {
            for failed in [true, false] {
                assert!(
                    rows.iter().any(|r| r["function"] == name
                        && r["error"] == failed
                        && r["input"]["source"] == stkcraft_modules::releases::GEOMETRY_REVISION)
                );
            }
        }
    }

    #[test]
    fn sun_direction_and_incidence_match_independent_axis_cases() {
        let sun = Vec3::new(100.0, 0.0, 0.0);
        let observer = Vec3::ZERO;
        let toward_sun = direction_to_sun(observer, sun).unwrap();
        assert_eq!(toward_sun, Vec3::new(1.0, 0.0, 0.0));
        assert!((incidence_angle(toward_sun, Vec3::new(1.0, 0.0, 0.0)).unwrap()).abs() < 1e-12);
        assert!((incidence_angle(toward_sun, Vec3::new(0.0, 1.0, 0.0)).unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((incidence_angle(toward_sun, Vec3::new(-1.0, 0.0, 0.0)).unwrap() - std::f64::consts::PI).abs() < 1e-12);
        let shift = Vec3::new(12.0, -7.0, 3.0);
        assert_eq!(direction_to_sun(observer + shift, sun + shift).unwrap(), toward_sun);
    }

    #[test]
    fn solar_geometry_rejects_invalid_or_degenerate_vectors() {
        assert!(direction_to_sun(Vec3::ZERO, Vec3::ZERO).is_err());
        assert!(direction_to_sun(Vec3::ZERO, Vec3::new(f64::NAN, 0.0, 1.0)).is_err());
        assert!(direction_to_sun(Vec3::new(-f64::MAX, 0.0, 0.0), Vec3::new(f64::MAX, 0.0, 0.0)).is_err());
        assert!(incidence_angle(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0)).is_err());
        assert!(incidence_angle(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, f64::INFINITY, 0.0)).is_err());
    }
}
