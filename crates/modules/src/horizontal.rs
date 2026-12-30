//! One mapping between STKCraft geodetic ENU and GeoCalc AZ/EL.
//! The input basis is supplied by the frame adapter. No body rotation,
//! light time or refraction is applied here.

use serde_json::{Value, json};
use stkcraft_trace::function_result;

// Existing singularity policies from access.aer.localHorizontal and
// frames.geodetic.motion. These guard binary64 axes, not physical accuracy.
pub const MODEL: &str = "enu-az-el-v2";
const SIGHT_EPS: u32 = 16;
const VELOCITY_EPS: u32 = 64;
pub(super) const CALL: &str = "to_coordinates.azimuthElevation";

/// Shared reproducibility metadata, also used by clients without GeoCalc.
pub fn contract() -> Value {
    let model = json!({
        "id":MODEL,"provider":"stkcraft-geocalc","revision":super::releases::GEOMETRY_REVISION,
        "packageSha256":super::releases::GEOMETRY_SHA256,"call":CALL,"axes":["north","east","up"],
        "azCcw":true,"elPlusZ":true,"angles":"rad","azimuth":"clockwise-from-north",
        "undefined":"null","sightlineEps":SIGHT_EPS,"velocityEps":VELOCITY_EPS,
        "formulas":["access.aer.localHorizontal","frames.geodetic.motion"],"certified":false
    });
    function_result("modules::horizontal::contract", || json!({"input":{"source":super::releases::GEOMETRY_REVISION},"output":model,"error":false}));
    model
}

#[cfg(feature = "geometry")]
#[derive(Clone, Copy, Debug)]
pub enum Vector {
    DisplacementKm([f64; 3]),
    /// Cross-track (nadir × along), along-track, outward radial, in km.
    NadirDisplacementKm([f64; 3]),
    FixedVelocityKmPerSecond([f64; 3]),
}

#[cfg(feature = "geometry")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Direction {
    pub azimuth_rad: Option<f64>,
    pub elevation_rad: Option<f64>,
    /// Same units as the source vector.
    pub magnitude: f64,
    pub horizontal: f64,
}

/// Resolve angles in a supplied ENU basis. A zero velocity has no heading.
/// A zero sightline is invalid. The caller masks meridian-dependent
/// directions at poles where no reference meridian is prescribed.
#[cfg(feature = "geometry")]
pub fn resolve(vector: Vector) -> Option<Direction> {
    use super::geometry::{CoordinateSystem, to_coordinates};
    let (enu, eps, unit, frame) = match vector {
        Vector::DisplacementKm(v) => (v, SIGHT_EPS, "km", "geodetic_enu"),
        Vector::NadirDisplacementKm(v) => (v, SIGHT_EPS, "km", "cross_along_radial"),
        Vector::FixedVelocityKmPerSecond(v) => (v, VELOCITY_EPS, "km/s", "geodetic_enu"),
    };
    let [east, north, up] = enu;
    let result = (|| {
        if !enu.into_iter().all(f64::is_finite) {
            return None;
        }
        if enu == [0.; 3] {
            return matches!(vector, Vector::FixedVelocityKmPerSecond(_)).then_some(Direction {
                azimuth_rad: None,
                elevation_rad: None,
                magnitude: 0.,
                horizontal: 0.,
            });
        }
        // This is a component permutation for an angle query, not a
        // rotation. From +X to +Y means north toward east. No body needed.
        let angles = CoordinateSystem::AzimuthElevation { az_ccw: true, el_plus_z: true };
        let [az, el, magnitude] = to_coordinates([north, east, up], angles, None, 0).ok()?;
        if magnitude <= 0. || ![az, el, magnitude].into_iter().all(f64::is_finite) {
            return None;
        }
        // Compare a dimensionless ratio before rounding the horizontal
        // norm to a subnormal. Keep the original components for atan2.
        let horizontal = east.hypot(north);
        let threshold = f64::from(eps) * f64::EPSILON;
        let defined = if horizontal.is_subnormal() {
            let scale = east.abs().max(north.abs()).max(up.abs());
            let h = (east / scale).hypot(north / scale);
            h > threshold * h.hypot(up / scale)
        } else {
            horizontal > threshold * magnitude
        };
        // A negative angle within one ULP of zero may wrap to exactly tau.
        let az = if az == 0. || az >= std::f64::consts::TAU { 0. } else { az };
        Some(Direction { azimuth_rad: defined.then_some(az), elevation_rad: Some(el), magnitude, horizontal })
    })();
    function_result("modules::horizontal::resolve", || {
        json!({"input":{"source":super::releases::GEOMETRY_REVISION,"call":CALL,"frame":frame,
            "components":enu,"unit":unit,"time_scale":"TAI","singularity_eps":eps},
            "output":result.map(|v|json!({"azimuth_rad":v.azimuth_rad,"elevation_rad":v.elevation_rad,
                "horizontal":v.horizontal,"magnitude":v.magnitude,"unit":unit})),
            "error":result.is_none()})
    });
    result
}

#[cfg(all(test, feature = "geometry"))]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, event: &'static str, fields: Value) {
            if event == "function.result"
                && let Ok(mut rows) = self.0.lock()
            {
                rows.push(fields);
            }
        }
    }

    #[test]
    fn horizontal_trace_distinguishes_inputs_and_invalid_directions() {
        use Vector::*;
        let sink = Arc::new(Capture::default());
        let _trace = stkcraft_trace::install(sink.clone());
        let model = contract();
        assert_eq!(model["axes"], json!(["north", "east", "up"]));
        assert_eq!(resolve(DisplacementKm([1., 0., 0.])).unwrap().azimuth_rad, Some(std::f64::consts::FRAC_PI_2));
        assert_eq!(resolve(FixedVelocityKmPerSecond([0.; 3])).unwrap().elevation_rad, None);
        assert!(resolve(DisplacementKm([0.; 3])).is_none());
        assert!(resolve(FixedVelocityKmPerSecond([f64::NAN; 3])).is_none());
        let rows = sink.0.lock().unwrap();
        assert!(rows.iter().any(|r| r["function"] == "modules::horizontal::contract" && r["output"] == model));
        for unit in ["km", "km/s"] {
            for failed in [true, false] {
                assert!(rows.iter().any(|r| r["function"] == "modules::horizontal::resolve"
                    && r["input"]["unit"] == unit
                    && r["input"]["frame"] == "geodetic_enu"
                    && r["input"]["source"] == model["revision"]
                    && r["error"] == failed
                    && r["output"].is_null() == failed));
            }
        }
    }
}
