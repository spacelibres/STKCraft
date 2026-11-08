//! Global origins for the body coordinate system.

use std::fmt;

use stkcraft_math::Vec3;
use stkcraft_time::TaiSeconds;

use crate::bodies::{BodyError, BodyFrame, BodyId, BodyState, body_rotation_rate_rad_s, quat_from_rotation};

pub const AU_KM: f64 = 149_597_870.7;

/// Global coordinate origin. SSB is deliberately not implemented; it is never replaced by
/// a fabricated Earth/Sun offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Geocentric,
    Heliocentric,
    Ssb,
}
pub type GlobalOrigin = Origin;

impl Origin {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Geocentric => "geocentric",
            Self::Heliocentric => "heliocentric",
            Self::Ssb => "ssb",
        }
    }
    pub const fn is_supported(self) -> bool {
        !matches!(self, Self::Ssb)
    }
}
impl fmt::Display for Origin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

fn ephem_position(body: BodyId, time: TaiSeconds) -> Result<Vec3, BodyError> {
    let ephem = body.ephem_body().ok_or(BodyError::Unavailable("no analytic ephemeris for this body"))?;
    crate::analytic_body_position_icrf(ephem, time).map_err(|error| match error {
        crate::EphemError::OutOfRange => BodyError::OutOfRange,
        _ => BodyError::Unavailable("ephemeris is not available for this body"),
    })
}
pub(crate) fn origin_position(body: BodyId, origin: Origin, time: TaiSeconds) -> Result<Vec3, BodyError> {
    match origin {
        Origin::Geocentric => ephem_position(body, time),
        Origin::Heliocentric => {
            if body == BodyId::Sun {
                return Ok(Vec3::ZERO);
            }
            Ok(ephem_position(body, time)? - ephem_position(BodyId::Sun, time)?)
        }
        Origin::Ssb => Err(BodyError::Unsupported("solar-system barycentre (SSB) is not implemented")),
    }
}

/// Body state in the selected global origin. Velocity is a 1 s central difference; attitude
/// is the public IAU body-fixed orientation. Unsupported origins/bodies return an explicit error.
pub fn body_state(body: BodyId, origin: Origin, time: TaiSeconds) -> Result<BodyState, BodyError> {
    if !time.0.is_finite() {
        return Err(BodyError::NonFinite);
    }
    let dt = 0.5;
    let before = origin_position(body, origin, TaiSeconds(time.0 - dt))?;
    let after = origin_position(body, origin, TaiSeconds(time.0 + dt))?;
    let position = origin_position(body, origin, time)?;
    let velocity = (after - before).scale(1.0 / (2.0 * dt));
    let attitude = BodyFrame::body_fixed(body).rotation_from_icrf(time)?;
    let rate = body_rotation_rate_rad_s(body)?;
    Ok(BodyState {
        body,
        origin,
        position_icrf_km: position,
        velocity_icrf_km_s: velocity,
        attitude_icrf_to_body: quat_from_rotation(attitude),
        angular_velocity_body_rad_s: Vec3::new(0.0, 0.0, rate),
        parent_chain: body.chain(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t() -> TaiSeconds {
        TaiSeconds(800_000_000.0)
    }
    #[test]
    fn geocentric_and_heliocentric_are_consistent() {
        let earth_geo = body_state(BodyId::Earth, Origin::Geocentric, t()).unwrap();
        let sun_geo = body_state(BodyId::Sun, Origin::Geocentric, t()).unwrap();
        let earth_helio = body_state(BodyId::Earth, Origin::Heliocentric, t()).unwrap();
        assert!((earth_helio.position_icrf_km - (earth_geo.position_icrf_km - sun_geo.position_icrf_km)).norm() < 1e-9);
        assert!((0.97..1.03).contains(&(earth_helio.position_icrf_km.norm() / AU_KM)));
        assert!(body_state(BodyId::Earth, Origin::Ssb, t()).is_err());
        assert!(body_state(BodyId::Titan, Origin::Geocentric, t()).is_err());
    }
    #[test]
    fn state_attitude_and_chain() {
        let state = body_state(BodyId::Mars, Origin::Geocentric, t()).unwrap();
        assert_eq!(state.parent_chain, vec![BodyId::Sun, BodyId::Mars]);
        assert!(state.velocity_icrf_km_s.norm().is_finite());
        assert!((state.attitude_icrf_to_body.norm() - 1.0).abs() < 1e-12);
        assert!(state.angular_velocity_body_rad_s.z.abs() > 1e-6);
    }
}
