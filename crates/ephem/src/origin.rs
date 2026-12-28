//! Global origins for the body coordinate system.

use std::fmt;

use stkcraft_math::Vec3;
use stkcraft_time::{Epoch, TimeSpan};

use crate::bodies::{BodyError, BodyId, BodyState};

pub use crate::AU_KM;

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

fn ephem_position(body: BodyId, time: Epoch) -> Result<Vec3, BodyError> {
    let ephem = body.ephem_body().ok_or(BodyError::Unavailable("no analytic ephemeris for this body"))?;
    crate::analytic_body_position_icrf(ephem, time).map_err(|error| match error {
        crate::EphemError::OutOfRange => BodyError::OutOfRange,
        _ => BodyError::Unavailable("ephemeris is not available for this body"),
    })
}
pub(crate) fn origin_position(body: BodyId, origin: Origin, time: Epoch) -> Result<Vec3, BodyError> {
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

/// Body state in the selected global origin. Velocity is a 1 s central difference on the exact
/// TAI timeline; attitude is the public IAU body-fixed orientation. Unsupported origins/bodies
/// return an explicit error.
pub fn body_state(body: BodyId, origin: Origin, time: Epoch) -> Result<BodyState, BodyError> {
    let result = (|| {
        let half = TimeSpan::from_nanoseconds(500_000_000);
        let before = origin_position(body, origin, time.checked_sub(half).map_err(|_| BodyError::OutOfRange)?)?;
        let after = origin_position(body, origin, time.checked_add(half).map_err(|_| BodyError::OutOfRange)?)?;
        let position = origin_position(body, origin, time)?;
        // The two samples are exactly 1 s apart on TAI.
        let velocity = after - before;
        BodyState::from_translation(body, origin, time, position, velocity)
    })();
    stkcraft_trace::function_result("ephem::body_state", || {
        stkcraft_trace::json!({
            "input": {"body": body.naif_id(), "origin": origin.name(), "epoch_tai": time.parts().ok(), "time_scale": "TAI"},
            "output": {
                "position_icrf_km": result.as_ref().ok().map(|s| [s.position_icrf_km.x, s.position_icrf_km.y, s.position_icrf_km.z]),
                "velocity_icrf_km_s": result.as_ref().ok().map(|s| [s.velocity_icrf_km_s.x, s.velocity_icrf_km_s.y, s.velocity_icrf_km_s.z]),
            "icrf_to_body_wxyz": result.as_ref().ok().map(|s| {let q=s.attitude_icrf_to_body;[q.w,q.x,q.y,q.z]}),
                "source": "analytic",
            },
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use stkcraft_trace::{Sink, Value};

    fn t() -> Epoch {
        Epoch::from_tai_nanoseconds(800_000_000_000_000_000)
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
    #[test]
    fn velocity_is_the_exact_one_second_central_difference() {
        let state = body_state(BodyId::Moon, Origin::Geocentric, t()).unwrap();
        let half = TimeSpan::from_nanoseconds(500_000_000);
        let before = origin_position(BodyId::Moon, Origin::Geocentric, t().checked_sub(half).unwrap()).unwrap();
        let after = origin_position(BodyId::Moon, Origin::Geocentric, t().checked_add(half).unwrap()).unwrap();
        assert_eq!(state.velocity_icrf_km_s, after - before);
        assert!(body_state(BodyId::Moon, Origin::Geocentric, Epoch::from_tai_nanoseconds(i128::MAX)).is_err());
    }

    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);

    impl Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn translation_traces_attitude_and_rejects_missing_pole() {
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let make = |body| BodyState::from_translation(body, Origin::Geocentric, t(), Vec3::ZERO, Vec3::ZERO);
        let state = make(BodyId::Earth).unwrap();
        assert!(matches!(make(BodyId::Phobos), Err(BodyError::Unsupported(_))));
        drop(guard);
        let rows = sink.0.lock().unwrap();
        for (function, key) in [
            ("ephem::BodyState::from_translation", "icrf_to_body_wxyz"),
            ("ephem::BodyFrame::quaternion_from_icrf", "wxyz"),
            ("ephem::BodyFrame::rotation_from_icrf", "matrix"),
            ("ephem::body_fixed_rotation", "rotation_icrf_to_body_fixed"),
        ] {
            let traces: Vec<_> = rows.iter().filter(|row| row["function"] == function).collect();
            assert_eq!(traces.len(), 2, "{function}");
            assert_eq!(traces[0]["input"]["time_scale"], "TAI");
            if key.ends_with("wxyz") {
                assert_eq!(traces[0]["output"][key][0].as_f64(), Some(state.attitude_icrf_to_body.w));
            }
            assert!(traces[1]["output"][key].is_null());
            assert!(traces[1]["error"].is_string());
        }
    }

    #[test]
    fn body_state_traces_success_and_failure() {
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let state = body_state(BodyId::Moon, Origin::Geocentric, t()).unwrap();
        assert!(body_state(BodyId::Earth, Origin::Ssb, t()).is_err());
        drop(guard);
        let records = sink.0.lock().unwrap();
        let traces: Vec<_> = records.iter().filter(|record| record["function"] == "ephem::body_state").collect();
        assert_eq!(traces.len(), 2);
        assert_eq!(traces[0]["input"]["body"], 301);
        assert_eq!(traces[0]["input"]["epoch_tai"]["seconds"], 800_000_000);
        assert_eq!(traces[0]["output"]["position_icrf_km"][0].as_f64(), Some(state.position_icrf_km.x));
        assert!(traces[1]["output"]["position_icrf_km"].is_null());
        assert!(traces[1]["error"].as_str().unwrap().contains("SSB"));
    }
}
