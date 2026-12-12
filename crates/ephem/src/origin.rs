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
        stkcraft_trace::function(
            "ephem::Origin::fmt",
            || serde_json::json!({"origin":self.name()}),
            || formatter.write_str(self.name()),
            |value| serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"}}),
        )
    }
}

fn ephem_position(body: BodyId, time: TaiSeconds) -> Result<Vec3, BodyError> {
    stkcraft_trace::function(
        "ephem::origin::ephem_position",
        || serde_json::json!({"body":body.name(),"tai_seconds":stkcraft_trace::number(time.0),"source":"analytic"}),
        || {
            let ephem = body.ephem_body().ok_or(BodyError::Unavailable("no analytic ephemeris for this body"))?;
            crate::analytic_body_position_icrf(ephem, time).map_err(|error| match error {
                crate::EphemError::OutOfRange => BodyError::OutOfRange,
                _ => BodyError::Unavailable("ephemeris is not available for this body"),
            })
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","vector":[v.x,v.y,v.z],"units":"caller_supplied"}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
        },
    )
}
pub(crate) fn origin_position(body: BodyId, origin: Origin, time: TaiSeconds) -> Result<Vec3, BodyError> {
    stkcraft_trace::function(
        "ephem::origin::origin_position",
        || serde_json::json!({"body":body.name(),"origin":origin.name(),"tai_seconds":stkcraft_trace::number(time.0),"source":"analytic"}),
        || match origin {
            Origin::Geocentric => ephem_position(body, time),
            Origin::Heliocentric => {
                if body == BodyId::Sun {
                    return Ok(Vec3::ZERO);
                }
                Ok(ephem_position(body, time)? - ephem_position(BodyId::Sun, time)?)
            }
            Origin::Ssb => Err(BodyError::Unsupported("solar-system barycentre (SSB) is not implemented")),
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","vector":[v.x,v.y,v.z],"units":"caller_supplied"}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
        },
    )
}

/// Body state in the selected global origin. Velocity is a 1 s central difference; attitude
/// is the public IAU body-fixed orientation. Unsupported origins/bodies return an explicit error.
pub fn body_state(body: BodyId, origin: Origin, time: TaiSeconds) -> Result<BodyState, BodyError> {
    stkcraft_trace::function(
        "ephem::origin::body_state",
        || serde_json::json!({"body":body.name(),"origin":origin.name(),"tai_seconds":stkcraft_trace::number(time.0),"source":"analytic"}),
        || {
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
        },
        |value| match value {
            Ok(v) => {
                serde_json::json!({"status":"ok","body":v.body.name(),"origin":v.origin.name(),"position_icrf_km":[v.position_icrf_km.x,v.position_icrf_km.y,v.position_icrf_km.z],"velocity_icrf_km_s":[v.velocity_icrf_km_s.x,v.velocity_icrf_km_s.y,v.velocity_icrf_km_s.z],"attitude_xyzw":[v.attitude_icrf_to_body.x,v.attitude_icrf_to_body.y,v.attitude_icrf_to_body.z,v.attitude_icrf_to_body.w],"angular_velocity_rad_s":[v.angular_velocity_body_rad_s.x,v.angular_velocity_body_rad_s.y,v.angular_velocity_body_rad_s.z],"parent_chain":v.parent_chain.iter().map(|body|body.name()).collect::<Vec<_>>()})
            }
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t() -> TaiSeconds {
        let __trace = stkcraft_trace::begin("crates::ephem::src::origin::t", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || TaiSeconds(800_000_000.0))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn geocentric_and_heliocentric_are_consistent() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::origin::geocentric_and_heliocentric_are_consistent", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let earth_geo = body_state(BodyId::Earth, Origin::Geocentric, t()).unwrap();
            let sun_geo = body_state(BodyId::Sun, Origin::Geocentric, t()).unwrap();
            let earth_helio = body_state(BodyId::Earth, Origin::Heliocentric, t()).unwrap();
            assert!((earth_helio.position_icrf_km - (earth_geo.position_icrf_km - sun_geo.position_icrf_km)).norm() < 1e-9);
            assert!((0.97..1.03).contains(&(earth_helio.position_icrf_km.norm() / AU_KM)));
            assert!(body_state(BodyId::Earth, Origin::Ssb, t()).is_err());
            assert!(body_state(BodyId::Titan, Origin::Geocentric, t()).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn state_attitude_and_chain() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::origin::state_attitude_and_chain", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let state = body_state(BodyId::Mars, Origin::Geocentric, t()).unwrap();
            assert_eq!(state.parent_chain, vec![BodyId::Sun, BodyId::Mars]);
            assert!(state.velocity_icrf_km_s.norm().is_finite());
            assert!((state.attitude_icrf_to_body.norm() - 1.0).abs() < 1e-12);
            assert!(state.angular_velocity_body_rad_s.z.abs() > 1e-6);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
