//! Sensor bases in body-fixed coordinates. Height × width = boresight.
//! Local axes follow increasing elevation and azimuth respectively.
//! Velocity-constrained axes model a pointing law, not measured attitude.
use super::{enu_to_ecef, vector_json};
use stkcraft_math::Vec3;
use stkcraft_trace::json;

/// Version of the local angle convention carried by access and pointing results.
pub const SENSOR_AXES_MODEL: &str = "local-az-el-v1";

pub const NADIR_AXES_MODEL: &str = "geocentric-nadir-velocity-v1";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SensorAxes {
    /// Unit vector along the line of sight.
    pub boresight: Vec3,
    /// Unit vectors along positive width and height. Tracking directly
    /// up or down supplies no azimuth with which to define them.
    pub transverse: Option<(Vec3, Vec3)>,
}

impl SensorAxes {
    /// Both vectors expressed in ECEF axes. For inertial pointing, rotate
    /// the inertial velocity as a free vector without changing its derivative.
    pub fn nadir(position: Vec3, velocity: Vec3, velocity_frame: super::Frame) -> Option<Self> {
        let result = matches!(velocity_frame, super::Frame::Ecef | super::Frame::Icrf)
            .then(|| {
                let [x, y, z] =
                    stkcraft_mathlib::formulas::sensor::nadir_axes([position.x, position.y, position.z], [velocity.x, velocity.y, velocity.z])?;
                let vec = |[a, b, c]: [f64; 3]| Vec3::new(a, b, c);
                Some(Self { boresight: vec(z), transverse: Some((vec(y), vec(x))) })
            })
            .flatten();
        stkcraft_trace::function_result("frames::SensorAxes::nadir", || {
            json!({
                "input":{"frame":"ecef","velocity_derivative_frame":velocity_frame.as_str(),"position_km":vector_json(position),"velocity_km_s":vector_json(velocity),"model":NADIR_AXES_MODEL},
                "output":result.map(|a|vector_json(a.boresight)),"error":result.is_none().then_some("undefined_nadir_axes")
            })
        });
        result
    }

    /// Angles in radians. The supplied azimuth determines orientation
    /// even if the boresight is vertical. Latitude is geodetic on Earth.
    pub fn fixed(lat: f64, lon: f64, az: f64, el: f64) -> Option<Self> {
        let result = (|| {
            let vertical = std::f64::consts::FRAC_PI_2;
            if ![lat, lon, az, el].iter().all(|v| v.is_finite()) || lat.abs() > vertical || el.abs() > vertical {
                return None;
            }
            let (sa, ca) = az.sin_cos();
            let (se, ce) = if el.abs() == vertical { (el.signum(), 0.) } else { el.sin_cos() };
            let boresight = enu_to_ecef(Vec3::new(sa * ce, ca * ce, se), lat, lon).normalized()?;
            let width = enu_to_ecef(Vec3::new(ca, -sa, 0.), lat, lon).normalized()?;
            Some(Self { boresight, transverse: Some((width, width.cross(boresight).normalized()?)) })
        })();
        stkcraft_trace::function_result("frames::SensorAxes::fixed", || {
            json!({
                "input":{"lat_rad":lat,"lon_rad":lon,"az_rad":az,"el_rad":el,"frame":"body_fixed","model":SENSOR_AXES_MODEL},
                "output":result.map(|a|json!({"boresight_unit":vector_json(a.boresight),"transverse":a.transverse.is_some()})),
                "error":result.is_none().then_some("invalid_local_angles")
            })
        });
        result
    }

    /// Direction in body-fixed coordinates. At a pole of the local sky
    /// the cross product with up is roundoff, not a roll measurement.
    pub fn directed(lat: f64, lon: f64, direction: Vec3) -> Option<Self> {
        let result = (|| {
            if !lat.is_finite() || !lon.is_finite() || lat.abs() > std::f64::consts::FRAC_PI_2 || !direction.norm().is_finite() {
                return None;
            }
            let boresight = direction.normalized()?;
            let up = enu_to_ecef(Vec3::new(0., 0., 1.), lat, lon);
            let cross = boresight.cross(up);
            let transverse = if cross.norm() <= 64. * f64::EPSILON {
                None
            } else {
                let width = cross.normalized()?;
                Some((width, width.cross(boresight).normalized()?))
            };
            Some(Self { boresight, transverse })
        })();
        stkcraft_trace::function_result("frames::SensorAxes::directed", || {
            json!({
                "input":{"lat_rad":lat,"lon_rad":lon,"direction":vector_json(direction),"frame":"body_fixed","model":SENSOR_AXES_MODEL},
                "output":result.map(|a|json!({"boresight_unit":vector_json(a.boresight),"transverse":a.transverse.is_some()})),
                "error":result.is_none().then_some("invalid_direction")
            })
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2 as Q;

    #[test]
    fn nadir_maps_the_right_handed_triad_and_rejects_undefined_roll() {
        use crate::Frame;
        let p = Vec3::new(1., 0., 0.);
        let v = Vec3::new(0., 1., 0.);
        for frame in [Frame::Icrf, Frame::Ecef] {
            let a = SensorAxes::nadir(p, v, frame).unwrap();
            assert_eq!(a.boresight, p * (-1.));
            assert_eq!(a.transverse, Some((Vec3::new(0., 0., -1.), v)));
            assert!(SensorAxes::nadir(p, p, frame).is_none());
        }
        assert!(SensorAxes::nadir(p, v, Frame::Enu).is_none());
    }

    #[test]
    fn supplied_azimuth_resolves_vertical_roll_but_tracking_does_not() {
        let x = Vec3::new(1., 0., 0.);
        let y = Vec3::new(0., 1., 0.);
        let z = Vec3::new(0., 0., 1.);
        let a = SensorAxes::fixed(0., 0., 0., -Q).unwrap();
        let b = SensorAxes::fixed(0., 0., Q, -Q).unwrap();
        assert_eq!(a.boresight, x * (-1.));
        assert_eq!(b.boresight, a.boresight);
        assert_eq!(a.transverse, Some((y, z)));
        let (w, h) = b.transverse.unwrap();
        assert!((w + z).norm() < 1e-15 && (h - y).norm() < 1e-15);
        let sky = SensorAxes::fixed(0., 0., 0., Q).unwrap();
        assert_eq!(sky.transverse, Some((y, z * (-1.))));
        for d in [x, x * (-1.)] {
            assert!(SensorAxes::directed(0., 0., d).unwrap().transverse.is_none());
        }
        assert_eq!(SensorAxes::directed(0., 0., z).unwrap().transverse, Some((y, x)));
        assert!(SensorAxes::directed(0., 0., Vec3::ZERO).is_none());
        assert!(SensorAxes::directed(0., 0., x * f64::MAX).is_none());
        assert!(SensorAxes::fixed(0., 0., 0., 2.).is_none());
        assert!(SensorAxes::fixed(f64::NAN, 0., 0., 0.).is_none());
    }
}
