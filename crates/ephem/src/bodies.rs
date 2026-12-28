//! Solar-system body hierarchy, states, IAU body-fixed frames and frame paths.
//! Positions are ICRF km and km/s; origins live in crate::origin. No ephemeris or attitude
//! is invented for bodies outside the analytic catalogue.

use std::fmt;

use stkcraft_math::{Mat3, Quat, Vec3};
use stkcraft_time::Epoch;

use crate::Body as EphemBody;
use crate::origin::Origin;

pub use crate::AU_KM;

// The order of this declaration is the public BodyId::ALL order. Catalogue and
// display ordering are independent. BodyId::catalog_body traces these const fields.
macro_rules! typed_bodies {
    ($($variant:ident, $code:literal, $naif:literal, $parent:expr, $radius:expr;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum BodyId { $($variant,)+ }

        impl BodyId {
            pub const ALL: [Self; 32] = [$(Self::$variant,)+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => stringify!($variant),)+ }
            }

            /// Stable external code. It is independent of localized display names.
            pub const fn catalog_id(self) -> &'static str {
                match self { $(Self::$variant => $code,)+ }
            }

            pub const fn naif_id(self) -> i32 {
                match self { $(Self::$variant => $naif,)+ }
            }

            pub const fn parent(self) -> Option<Self> {
                match self { $(Self::$variant => $parent,)+ }
            }

            pub const fn radius_km(self) -> f64 {
                match self { $(Self::$variant => $radius,)+ }
            }
        }
    };
}

typed_bodies! {
    // Variant, permanent catalog code, NAIF ID, parent, reference radius in km.
    Sun,       "sun",       10, None,                  stkcraft_modules::propagation::lunisolar::SUN_RADIUS_KM;
    Mercury,   "mercury",  199, Some(BodyId::Sun),       2_439.7;
    Venus,     "venus",    299, Some(BodyId::Sun),       6_051.8;
    Earth,     "earth",    399, Some(BodyId::Sun),       stkcraft_math::WGS84_A_KM;
    Moon,      "moon",     301, Some(BodyId::Earth),     1_737.4;
    Mars,      "mars",     499, Some(BodyId::Sun),       3_389.5;
    Phobos,    "phobos",   401, Some(BodyId::Mars),         11.3;
    Deimos,    "deimos",   402, Some(BodyId::Mars),          6.2;
    Jupiter,   "jupiter",  599, Some(BodyId::Sun),      69_911.0;
    Io,        "io",       501, Some(BodyId::Jupiter),   1_821.6;
    Europa,    "europa",   502, Some(BodyId::Jupiter),   1_560.8;
    Ganymede,  "ganymede", 503, Some(BodyId::Jupiter),   2_634.1;
    Callisto,  "callisto", 504, Some(BodyId::Jupiter),   2_410.3;
    Saturn,    "saturn",   699, Some(BodyId::Sun),      58_232.0;
    Mimas,     "mimas",    601, Some(BodyId::Saturn),      198.2;
    Enceladus, "enceladus",602, Some(BodyId::Saturn),      252.1;
    Tethys,    "tethys",   603, Some(BodyId::Saturn),      531.1;
    Dione,     "dione",    604, Some(BodyId::Saturn),      561.4;
    Rhea,      "rhea",     605, Some(BodyId::Saturn),      763.8;
    Titan,     "titan",    606, Some(BodyId::Saturn),    2_574.7;
    Hyperion,  "hyperion", 607, Some(BodyId::Saturn),      135.0;
    Iapetus,   "iapetus",  608, Some(BodyId::Saturn),      734.5;
    Uranus,    "uranus",   799, Some(BodyId::Sun),      25_362.0;
    Miranda,   "miranda",  705, Some(BodyId::Uranus),      235.8;
    Ariel,     "ariel",    701, Some(BodyId::Uranus),      578.9;
    Umbriel,   "umbriel",  702, Some(BodyId::Uranus),      584.7;
    Titania,   "titania",  703, Some(BodyId::Uranus),      788.9;
    Oberon,    "oberon",   704, Some(BodyId::Uranus),      761.4;
    Neptune,   "neptune",  899, Some(BodyId::Sun),      24_622.0;
    Triton,    "triton",   801, Some(BodyId::Neptune),   1_353.4;
    Pluto,     "pluto",    999, Some(BodyId::Sun),       1_188.3;
    Charon,    "charon",   901, Some(BodyId::Pluto),       606.0;
}

impl BodyId {
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|body| body.name().eq_ignore_ascii_case(value.trim()))
    }
    /// Typed body for a NAIF integer id; `None` for ids outside the 32-body hierarchy.
    /// The NAIF id, not the display name, is the stable identity shared with the catalogue.
    pub fn from_naif_id(naif_id: i32) -> Option<Self> {
        let body = Self::from_naif_id_untraced(naif_id);
        stkcraft_trace::function_result(
            "ephem::BodyId::from_naif_id",
            || stkcraft_trace::json!({"input": {"naif_id": naif_id}, "output": {"body": body.map(Self::name)}}),
        );
        body
    }
    pub(crate) fn from_naif_id_untraced(naif_id: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|body| body.naif_id() == naif_id)
    }

    /// Root-to-body chain through [`Self::parent`]. The parent table is a fixed match and tests
    /// prove it acyclic; the walk is still bounded by the hierarchy size so a bad edit cannot loop.
    pub fn chain(self) -> Vec<Self> {
        let mut chain = Vec::new();
        let mut current = Some(self);
        while let Some(body) = current {
            if chain.len() >= Self::ALL.len() {
                break;
            }
            chain.push(body);
            current = body.parent();
        }
        chain.reverse();
        stkcraft_trace::function_result("ephem::BodyId::chain", || {
            stkcraft_trace::json!({
                "input": {"naif_id": self.naif_id()},
                "output": {"chain_naif_ids": chain.iter().map(|body| body.naif_id()).collect::<Vec<_>>()},
            })
        });
        chain
    }

    /// Equatorial and polar radii (km) of the reference ellipsoid for each major planet.
    /// NAIF pck00011, based on the IAU 2015 report, except Earth uses WGS84 to
    /// match the existing geodetic frame chain. This is not a terrain model.
    /// https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/pck00011.tpc
    pub const fn reference_ellipsoid_km(self) -> Option<(f64, f64)> {
        match self {
            Self::Mercury => Some((2440.53, 2438.26)),
            Self::Venus => Some((6051.8, 6051.8)),
            Self::Earth => Some((stkcraft_math::WGS84_A_KM, stkcraft_math::WGS84_A_KM * (1.0 - stkcraft_math::WGS84_F))),
            Self::Mars => Some((3396.19, 3376.20)),
            Self::Jupiter => Some((71_492.0, 66_854.0)),
            Self::Saturn => Some((60_268.0, 54_364.0)),
            Self::Uranus => Some((25_559.0, 24_973.0)),
            Self::Neptune => Some((24_764.0, 24_341.0)),
            _ => None,
        }
    }
    /// Axes of the existing site model, in km. A body without a spheroid uses
    /// its catalog sphere, never another planet's datum or a terrain estimate.
    /// The checked Scenario::surface_offset boundary traces the selected model.
    pub const fn surface_axes_km(self) -> (f64, f64) {
        match self.reference_ellipsoid_km() {
            Some(axes) => axes,
            None => (self.radius_km(), self.radius_km()),
        }
    }

    /// Catalog values only. Sun and Moon use DE440 TT-scaled constants,
    /// traced at the HPOP force boundary. Other entries remain approximate.
    pub const fn mu_km3_s2(self) -> f64 {
        match self {
            Self::Sun => stkcraft_modules::propagation::lunisolar::SUN_GM_TT,
            Self::Mercury => 2.203_2e4,
            Self::Venus => 3.248_59e5,
            Self::Earth => 3.986_004_418e5,
            Self::Moon => stkcraft_modules::propagation::lunisolar::MOON_GM_TT,
            Self::Mars => 4.282_837e4,
            Self::Phobos => 7.08e-4,
            Self::Deimos => 9.6e-5,
            Self::Jupiter => 1.266_865_3e8,
            Self::Io => 5.959_9e3,
            Self::Europa => 3.202_7e3,
            Self::Ganymede => 9.887_8e3,
            Self::Callisto => 7.179_3e3,
            Self::Saturn => 3.793_118_7e7,
            Self::Mimas => 2.502_6e0,
            Self::Enceladus => 7.202_7e0,
            Self::Tethys => 4.121_4e1,
            Self::Dione => 7.311_1e1,
            Self::Rhea => 1.539_4e2,
            Self::Titan => 8.978_1e3,
            Self::Hyperion => 3.7e-1,
            Self::Iapetus => 1.205_1e2,
            Self::Uranus => 5.793_939e6,
            Self::Miranda => 1.44e1,
            Self::Ariel => 8.63e1,
            Self::Umbriel => 8.51e1,
            Self::Titania => 2.263e2,
            Self::Oberon => 1.968e2,
            Self::Neptune => 6.836_529e6,
            Self::Triton => 1.427e3,
            Self::Pluto => 8.71e2,
            Self::Charon => 1.058e2,
        }
    }
    pub const fn is_planet(self) -> bool {
        matches!(self, Self::Mercury | Self::Venus | Self::Earth | Self::Mars | Self::Jupiter | Self::Saturn | Self::Uranus | Self::Neptune)
    }
    pub const fn is_satellite(self) -> bool {
        !matches!(self, Self::Sun) && !self.is_planet() && !matches!(self, Self::Pluto)
    }
    pub(crate) fn ephem_body(self) -> Option<EphemBody> {
        match self {
            Self::Sun => Some(EphemBody::Sun),
            Self::Mercury => Some(EphemBody::Mercury),
            Self::Venus => Some(EphemBody::Venus),
            Self::Earth => Some(EphemBody::Earth),
            Self::Moon => Some(EphemBody::Moon),
            Self::Mars => Some(EphemBody::Mars),
            Self::Jupiter => Some(EphemBody::Jupiter),
            Self::Saturn => Some(EphemBody::Saturn),
            Self::Uranus => Some(EphemBody::Uranus),
            Self::Neptune => Some(EphemBody::Neptune),
            _ => None,
        }
    }
    pub fn from_ephem_body(body: EphemBody) -> Option<Self> {
        match body {
            EphemBody::Sun => Some(Self::Sun),
            EphemBody::Mercury => Some(Self::Mercury),
            EphemBody::Venus => Some(Self::Venus),
            EphemBody::Earth => Some(Self::Earth),
            EphemBody::Moon => Some(Self::Moon),
            EphemBody::Mars => Some(Self::Mars),
            EphemBody::Jupiter => Some(Self::Jupiter),
            EphemBody::Saturn => Some(Self::Saturn),
            EphemBody::Uranus => Some(Self::Uranus),
            EphemBody::Neptune => Some(Self::Neptune),
        }
    }
    pub fn state(self, origin: Origin, time: Epoch) -> Result<BodyState, BodyError> {
        crate::origin::body_state(self, origin, time)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BodyState {
    pub body: BodyId,
    pub origin: Origin,
    pub position_icrf_km: Vec3,
    pub velocity_icrf_km_s: Vec3,
    /// Unit quaternion with nonnegative scalar. Sign may jump at half turns.
    pub attitude_icrf_to_body: Quat,
    pub angular_velocity_body_rad_s: Vec3,
    pub parent_chain: Vec<BodyId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyError {
    Unsupported(&'static str),
    Unavailable(&'static str),
    OutOfRange,
    NonFinite,
}
impl fmt::Display for BodyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(formatter, "unsupported: {what}"),
            Self::Unavailable(what) => write!(formatter, "unavailable: {what}"),
            Self::OutOfRange => formatter.write_str("time is outside the ephemeris range"),
            Self::NonFinite => formatter.write_str("non-finite time"),
        }
    }
}
impl std::error::Error for BodyError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyFrame {
    Icrf,
    BodyFixed { body: BodyId },
    Enu { body: BodyId, lat_deg: f64, lon_deg: f64 },
}
impl BodyState {
    /// Translation comes from the requested ephemeris. Both sources share
    /// the body-fixed model for attitude and nominal spin.
    pub(crate) fn from_translation(
        body: BodyId,
        origin: Origin,
        time: Epoch,
        position_icrf_km: Vec3,
        velocity_icrf_km_s: Vec3,
    ) -> Result<Self, BodyError> {
        let result: Result<_, BodyError> = (|| {
            Ok(Self {
                body,
                origin,
                position_icrf_km,
                velocity_icrf_km_s,
                attitude_icrf_to_body: BodyFrame::body_fixed(body).quaternion_from_icrf(time)?,
                angular_velocity_body_rad_s: Vec3::new(0., 0., body_rotation_rate_rad_s(body)?),
                parent_chain: body.chain(),
            })
        })();
        stkcraft_trace::function_result("ephem::BodyState::from_translation", || {
            stkcraft_trace::json!({
                "input":{"body":body.naif_id(),"origin":origin.name(),"epoch_tai":time.parts().ok(),"time_scale":"TAI",
                    "position_icrf_km":[position_icrf_km.x,position_icrf_km.y,position_icrf_km.z],
                    "velocity_icrf_km_s":[velocity_icrf_km_s.x,velocity_icrf_km_s.y,velocity_icrf_km_s.z],"source":"BodyFrame::body_fixed"},
                "output":{"spin_body_z_rad_s":result.as_ref().ok().map(|s|s.angular_velocity_body_rad_s.z),
                    "icrf_to_body_wxyz":result.as_ref().ok().map(|s| {let q=s.attitude_icrf_to_body;[q.w,q.x,q.y,q.z]})},
                "error":result.as_ref().err().map(ToString::to_string)
            })
        });
        result
    }
}

impl BodyFrame {
    pub const fn body_fixed(body: BodyId) -> Self {
        Self::BodyFixed { body }
    }
    pub const fn enu(body: BodyId, lat_deg: f64, lon_deg: f64) -> Self {
        Self::Enu { body, lat_deg, lon_deg }
    }
    pub const fn body(self) -> Option<BodyId> {
        match self {
            Self::Icrf => None,
            Self::BodyFixed { body } | Self::Enu { body, .. } => Some(body),
        }
    }
    pub fn rotation_from_icrf(self, time: Epoch) -> Result<Mat3, BodyError> {
        let result = (|| match self {
            Self::Icrf => Ok(Mat3::IDENTITY),
            Self::BodyFixed { body } => body_fixed_rotation(body, time),
            Self::Enu { body, lat_deg, lon_deg } => {
                if !lat_deg.is_finite() || !lon_deg.is_finite() || !(-90.0..=90.0).contains(&lat_deg) {
                    return Err(BodyError::Unavailable("invalid ENU site latitude/longitude"));
                }
                let enu = stkcraft_frames::enu_matrix(lat_deg.to_radians(), lon_deg.to_radians());
                Ok(enu.mul_mat(body_fixed_rotation(body, time)?))
            }
        })();
        stkcraft_trace::function_result("ephem::BodyFrame::rotation_from_icrf", || {
            stkcraft_trace::json!({
                "input":{"source":"ICRF","to":format!("{self:?}"),"epoch_tai":time.parts().ok(),"time_scale":"TAI"},
                "output":{"matrix":result.as_ref().ok().map(|m|m.m)},"error":result.as_ref().err().map(ToString::to_string)
            })
        });
        result
    }
    pub fn transform_from_icrf(self, vector: Vec3, time: Epoch) -> Result<Vec3, BodyError> {
        Ok(self.rotation_from_icrf(time)?.mul_vec(vector))
    }
    pub fn transform_to_icrf(self, vector: Vec3, time: Epoch) -> Result<Vec3, BodyError> {
        Ok(self.rotation_from_icrf(time)?.transpose().mul_vec(vector))
    }
    pub fn quaternion_from_icrf(self, time: Epoch) -> Result<Quat, BodyError> {
        let result = self
            .rotation_from_icrf(time)
            .and_then(|rotation| stkcraft_frames::rotation_quaternion(rotation).ok_or(BodyError::Unavailable("invalid attitude rotation")));
        stkcraft_trace::function_result("ephem::BodyFrame::quaternion_from_icrf", || {
            stkcraft_trace::json!({
                "input":{"from":"ICRF","to":format!("{self:?}"),"epoch_tai":time.parts().ok(),"time_scale":"TAI","source":"stkcraft_frames::rotation_quaternion"},
                "output":{"wxyz":result.as_ref().ok().map(|q|[q.w,q.x,q.y,q.z])},"error":result.as_ref().err().map(ToString::to_string)
            })
        });
        result
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FramePath {
    pub origin: Origin,
    pub frames: Vec<BodyFrame>,
}
impl FramePath {
    pub const fn new(origin: Origin) -> Self {
        Self { origin, frames: Vec::new() }
    }
    pub fn with_frame(mut self, frame: BodyFrame) -> Self {
        self.frames.push(frame);
        self
    }
    pub fn body_fixed(origin: Origin, body: BodyId) -> Self {
        Self::new(origin).with_frame(BodyFrame::body_fixed(body))
    }
    pub fn enu(origin: Origin, body: BodyId, lat_deg: f64, lon_deg: f64) -> Self {
        Self::new(origin).with_frame(BodyFrame::enu(body, lat_deg, lon_deg))
    }
    pub fn for_body(origin: Origin, body: BodyId) -> Self {
        Self { origin, frames: body.chain().into_iter().map(BodyFrame::body_fixed).collect() }
    }
    pub fn chain(&self) -> Vec<BodyId> {
        self.frames.iter().filter_map(|frame| frame.body()).collect()
    }
    fn terminal_frame(&self) -> BodyFrame {
        self.frames.last().copied().unwrap_or(BodyFrame::Icrf)
    }
    pub fn transform_from_icrf(&self, vector: Vec3, time: Epoch) -> Result<Vec3, BodyError> {
        self.terminal_frame().transform_from_icrf(vector, time)
    }
    pub fn transform_to_icrf(&self, vector: Vec3, time: Epoch) -> Result<Vec3, BodyError> {
        self.terminal_frame().transform_to_icrf(vector, time)
    }
}

pub(crate) fn body_rotation_rate_rad_s(body: BodyId) -> Result<f64, BodyError> {
    if body == BodyId::Earth {
        return Ok(stkcraft_frames::EARTH_ROTATION_RAD_S);
    }
    let pole = iau_pole(body).ok_or(BodyError::Unsupported("IAU rotation is not implemented for this body"))?;
    Ok(pole.w_rate_deg_per_day.to_radians() / 86_400.0)
}
#[derive(Clone, Copy, Debug)]
struct IauPole {
    ra_deg: f64,
    dec_deg: f64,
    w0_deg: f64,
    w_rate_deg_per_day: f64,
}
fn iau_pole(body: BodyId) -> Option<IauPole> {
    Some(match body {
        BodyId::Sun => IauPole { ra_deg: 286.13, dec_deg: 63.87, w0_deg: 84.176, w_rate_deg_per_day: 14.1844 },
        BodyId::Mercury => IauPole { ra_deg: 281.0103, dec_deg: 61.4155, w0_deg: 329.5988, w_rate_deg_per_day: 6.138_510_8 },
        BodyId::Venus => IauPole { ra_deg: 272.76, dec_deg: 67.16, w0_deg: 160.20, w_rate_deg_per_day: -1.481_368_8 },
        BodyId::Moon => IauPole { ra_deg: 269.9949, dec_deg: 66.5392, w0_deg: 38.3213, w_rate_deg_per_day: 13.176_358_15 },
        BodyId::Mars => IauPole { ra_deg: 317.269, dec_deg: 54.432, w0_deg: 176.630, w_rate_deg_per_day: 350.891_982_26 },
        BodyId::Jupiter => IauPole { ra_deg: 268.056_595, dec_deg: 64.495_303, w0_deg: 284.95, w_rate_deg_per_day: 870.536 },
        BodyId::Saturn => IauPole { ra_deg: 40.589, dec_deg: 83.537, w0_deg: 38.90, w_rate_deg_per_day: 810.793_902_4 },
        BodyId::Uranus => IauPole { ra_deg: 257.311, dec_deg: -15.175, w0_deg: 203.81, w_rate_deg_per_day: -501.160_092_8 },
        BodyId::Neptune => IauPole { ra_deg: 299.36, dec_deg: 43.46, w0_deg: 253.18, w_rate_deg_per_day: 536.312_849_2 },
        BodyId::Pluto => IauPole { ra_deg: 132.993, dec_deg: -6.163, w0_deg: 302.695, w_rate_deg_per_day: 56.362_522_5 },
        _ => return None,
    })
}
fn body_fixed_rotation(body: BodyId, time: Epoch) -> Result<Mat3, BodyError> {
    let result = (|| {
        if body == BodyId::Earth {
            // This low-level API has no measured EOP input. Keep the zero-EOP convention.
            return stkcraft_frames::EarthRotation::Equinox.matrix(time, &stkcraft_frames::Eop::default()).map_err(|_| BodyError::OutOfRange);
        }
        let pole = iau_pole(body).ok_or(BodyError::Unsupported("IAU rotation is not implemented for this body"))?;
        // NAIF PCK orientation arguments are TDB days since 2000-01-01 12:00 TDB.
        let et = crate::spice::et_from_tai(time).map_err(|_| BodyError::OutOfRange)?;
        let w = pole.w0_deg.to_radians() + pole.w_rate_deg_per_day.to_radians() * (et / 86_400.0);
        let body_to_icrf =
            stkcraft_frames::active_zxz([(90.0 + pole.ra_deg).to_radians(), (90.0 - pole.dec_deg).to_radians(), w]).ok_or(BodyError::NonFinite)?;
        Ok(body_to_icrf.transpose())
    })();
    stkcraft_trace::function_result("ephem::body_fixed_rotation", || {
        stkcraft_trace::json!({
            "input": {"body": format!("{body:?}"), "epoch_tai": time.parts().ok(), "time_scale": "TAI"},
            "output": {"rotation_icrf_to_body_fixed": result.as_ref().ok().map(|rotation| rotation.m),
                "source":if body == BodyId::Earth {"equinox_default_eop"} else {"iau_pole"}},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_attitude_is_not_reported_as_identity() {
        let mut invalid = Mat3::IDENTITY;
        invalid.m[0][0] = f64::NAN;
        assert!(stkcraft_frames::rotation_quaternion(invalid).is_none());
        assert!(BodyFrame::enu(BodyId::Earth, 91., 0.).quaternion_from_icrf(t()).is_err());
    }
    #[test]
    fn body_quaternions_use_the_nonnegative_scalar_convention() {
        for body in [BodyId::Earth, BodyId::Moon, BodyId::Mars] {
            for hour in 0..24 {
                let epoch = Epoch::from_tai_nanoseconds(800_000_000_000_000_000 + hour * 3_600_000_000_000);
                let frame = BodyFrame::body_fixed(body);
                let q = frame.quaternion_from_icrf(epoch).unwrap();
                assert!(q.w >= 0., "body {body:?}, hour {hour}");
                let v = Vec3::new(0.25, -0.5, 0.75);
                assert!((q.rotate(v) - frame.transform_from_icrf(v, epoch).unwrap()).norm() < 1e-14);
            }
        }
    }
    fn t() -> Epoch {
        Epoch::from_tai_nanoseconds(800_000_000_000_000_000)
    }
    #[test]
    fn hierarchy_chains_are_root_to_body() {
        assert_eq!(BodyId::Mars.chain(), vec![BodyId::Sun, BodyId::Mars]);
        assert_eq!(BodyId::Moon.chain(), vec![BodyId::Sun, BodyId::Earth, BodyId::Moon]);
        assert_eq!(BodyId::Charon.chain(), vec![BodyId::Sun, BodyId::Pluto, BodyId::Charon]);
        assert_eq!(BodyId::Titan.parent(), Some(BodyId::Saturn));
        assert!(BodyId::Earth.is_planet());
        assert!(BodyId::Moon.is_satellite());
    }
    #[test]
    fn major_body_fixed_round_trip_and_enu_orthogonal() {
        let time = t();
        for body in [BodyId::Earth, BodyId::Moon, BodyId::Mars] {
            let frame = BodyFrame::body_fixed(body);
            let v = Vec3::new(0.3, -1.2, 2.4);
            let fixed = frame.transform_from_icrf(v, time).unwrap();
            let back = frame.transform_to_icrf(fixed, time).unwrap();
            assert!((back - v).norm() < 1e-12);
            let rotation = BodyFrame::enu(body, 12.0, -44.0).rotation_from_icrf(time).unwrap();
            assert!(rotation.m[0].iter().zip(rotation.m[1]).map(|(a, b)| a * b).sum::<f64>().abs() < 1e-12);
            assert!(rotation.m[1].iter().zip(rotation.m[2]).map(|(a, b)| a * b).sum::<f64>().abs() < 1e-12);
        }
        assert!(BodyFrame::enu(BodyId::Earth, 91.0, 0.0).rotation_from_icrf(time).is_err());
        assert!(BodyFrame::body_fixed(BodyId::Earth).rotation_from_icrf(Epoch::from_tai_nanoseconds(-1_000_000_000_000_000_000)).is_err());
    }
    #[test]
    fn mars_prime_meridian_uses_j2000_tdb_as_its_reference_epoch() {
        // NAIF PCK convention: W=W0+rate*d with d in TDB days since J2000.
        let tai = stkcraft_time::epoch_from_tdb_seconds_since_j2000(0.0).unwrap();
        let actual = body_fixed_rotation(BodyId::Mars, tai).unwrap();
        let expected = Mat3::rot_z((90.0_f64 + 317.269).to_radians())
            .mul_mat(Mat3::rot_x((90.0_f64 - 54.432).to_radians()))
            .mul_mat(Mat3::rot_z(176.630_f64.to_radians()))
            .transpose();
        for row in 0..3 {
            for col in 0..3 {
                assert!((actual.m[row][col] - expected.m[row][col]).abs() < 1e-10);
            }
        }
    }
    #[test]
    fn mars_pole_matches_iau_right_ascension_and_declination() {
        let ra = 317.269_f64.to_radians();
        let dec = 54.432_f64.to_radians();
        let expected = Vec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin());
        for time in [Epoch::default(), Epoch::from_tai_nanoseconds(86_400_000_000_000)] {
            let pole = body_fixed_rotation(BodyId::Mars, time).unwrap().transpose().mul_vec(Vec3::new(0.0, 0.0, 1.0));
            assert!((pole - expected).norm() < 1e-10, "pole {pole:?} expected {expected:?}");
        }
    }
    #[test]
    fn earth_body_fixed_uses_the_shared_frame_chain_with_default_eop() {
        let time = Epoch::default();
        let vector = Vec3::new(1.0, 2.0, 3.0);
        let actual = body_fixed_rotation(BodyId::Earth, time).unwrap().mul_vec(vector);
        let expected =
            stkcraft_frames::transform(stkcraft_frames::Frame::Icrf, stkcraft_frames::Frame::Itrf, vector, time, &stkcraft_frames::Eop::default())
                .unwrap();
        assert!((actual - expected).norm() < 1e-12);
    }
    #[test]
    fn planet_reference_ellipsoids_match_naif_pck_and_wgs84() {
        let expected = [
            (BodyId::Mercury, 2440.53, 2438.26),
            (BodyId::Venus, 6051.8, 6051.8),
            (BodyId::Earth, 6378.137, 6_356.752_314_245),
            (BodyId::Mars, 3396.19, 3376.20),
            (BodyId::Jupiter, 71492.0, 66854.0),
            (BodyId::Saturn, 60268.0, 54364.0),
            (BodyId::Uranus, 25559.0, 24973.0),
            (BodyId::Neptune, 24764.0, 24341.0),
        ];
        for (body, equatorial, polar) in expected {
            let (a, b) = body.reference_ellipsoid_km().unwrap();
            assert!((a - equatorial).abs() < 1e-8 && (b - polar).abs() < 1e-8, "{body:?}: {a} {b}");
        }
        assert!(BodyId::Phobos.reference_ellipsoid_km().is_none());
        assert_eq!(BodyId::Phobos.surface_axes_km(), (11.3, 11.3));
        assert_eq!(BodyId::Saturn.surface_axes_km(), (60_268., 54_364.));
    }
    #[test]
    fn parent_chain_path_records_root_to_body() {
        let path = FramePath::for_body(Origin::Heliocentric, BodyId::Moon);
        assert_eq!(path.frames.len(), 3);
        assert_eq!(path.chain(), vec![BodyId::Sun, BodyId::Earth, BodyId::Moon]);
    }
}
