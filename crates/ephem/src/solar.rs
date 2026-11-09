//! Geometric solar illumination in one common coordinate frame and epoch.
//!
//! The incidence angle is measured between the outward surface normal and the
//! direction from the surface point to the Sun, as in NAIF's illumination geometry:
//! https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ilumin_c.html
//! This geometry does not apply light-time, aberration, atmospheric refraction,
//! eclipse or model-accuracy corrections. Its inputs must share a frame and epoch.

use stkcraft_math::Vec3;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SolarGeometryError {
    #[error("solar geometry contains a non-finite or zero-length vector")]
    InvalidVector,
}

fn unit(vector: Vec3) -> Result<Vec3, SolarGeometryError> {
    if !vector.x.is_finite() || !vector.y.is_finite() || !vector.z.is_finite() {
        return Err(SolarGeometryError::InvalidVector);
    }
    let length = vector.x.hypot(vector.y).hypot(vector.z);
    if !length.is_finite() || length <= 0.0 {
        return Err(SolarGeometryError::InvalidVector);
    }
    Ok(Vec3::new(vector.x / length, vector.y / length, vector.z / length))
}

/// Unit direction from the observer to the Sun; positions must share units, frame and epoch.
pub fn direction_to_sun(observer: Vec3, sun: Vec3) -> Result<Vec3, SolarGeometryError> {
    unit(sun - observer)
}

/// Angle in radians from the outward normal to the observer-to-Sun direction, in [0, pi].
pub fn incidence_angle(toward_sun: Vec3, outward_normal: Vec3) -> Result<f64, SolarGeometryError> {
    let direction = unit(toward_sun)?;
    let normal = unit(outward_normal)?;
    Ok(direction.dot(normal).clamp(-1.0, 1.0).acos())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_math::Vec3;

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
