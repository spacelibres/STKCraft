//! Angular observations in degrees on the same TAI probes as range and LOS.
use super::*;
use stkcraft_modules::horizontal::{Vector, resolve as direction};
use stkcraft_trace::{function_result, json};

#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Angles {
    pub azimuth: [Option<f64>; 2],
    pub solar: [Option<f64>; 2],
}

impl Angles {
    pub(super) fn value(self, filter: AngleFilter) -> Option<f64> {
        let (endpoint, [from, to]) = match filter {
            AngleFilter::Azimuth { endpoint, .. } => (endpoint, self.azimuth),
            AngleFilter::SunGroundElevation { endpoint, .. } => (endpoint, self.solar),
        };
        let value = match endpoint {
            AccessEndpoint::From => from,
            AccessEndpoint::To => to,
        };
        function_result("access::Angles::value", || json!({"input":{"filter":filter},"output":{"value_deg":value,"defined":value.is_some()}}));
        value
    }
}

/// The inertial derivative is rotated as a free vector, never replaced by
/// the derivative in rotating axes. STK Angle Constraints, Azimuth Angle.
pub(super) fn orbital(
    scene: &Scenario,
    name: &str,
    minutes: f64,
    resolver: &StateResolver<'_>,
    point: &Point,
    ray: Vec3,
) -> Result<Option<f64>, AccessError> {
    let result = (|| {
        let state = resolve_for_body(scene, resolver, name, Frame::Icrf, minutes, BodyId::Earth)?;
        if state.identity.epoch_tai != point.epoch {
            return Err(AccessError::InvalidRequest("azimuth requires simultaneous states"));
        }
        let velocity = scene.earth_rotation().transform_at(Frame::Icrf, Frame::Ecef, state.velocity, point.epoch, |t| scene.eop_at(t))?;
        let Some((cross, along)) = SensorAxes::nadir(point.position, velocity, Frame::Icrf).and_then(|axes| axes.transverse) else {
            // A radial trajectory supplies no reference for orbital azimuth.
            return Ok(None);
        };
        let outward = point.position.normalized().ok_or(AccessError::InvalidRequest("azimuth requires a radius"))?;
        let raw = direction(Vector::NadirDisplacementKm([ray.dot(cross), ray.dot(along), ray.dot(outward)]))
            .ok_or(AccessError::InvalidRequest("invalid azimuth direction"))?;
        Ok(raw.azimuth_rad.map(f64::to_degrees))
    })();
    function_result("access::angles::orbital", || {
        json!({"input":{"object_id":scene.object(name).map(|o|o.id()),"minutes":minutes,"time_scale":"TAI","position_frame":"ecef","velocity_frame":"icrf","range_km":ray.norm()},
    "output":{"azimuth_deg":result.as_ref().ok()},"error":result.as_ref().err().map(error_class)})
    });
    result
}
