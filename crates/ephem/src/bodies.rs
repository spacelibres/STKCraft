//! Solar-system body hierarchy, states, IAU body-fixed frames and frame paths.
//! Positions are ICRF km and km/s; origins live in crate::origin. No ephemeris or attitude
//! is invented for bodies outside the analytic catalogue.

use std::fmt;

use stkcraft_math::{Mat3, Quat, Vec3};
use stkcraft_time::TaiSeconds;

use crate::Body as EphemBody;
use crate::origin::Origin;

pub const AU_KM: f64 = 149_597_870.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodyId {
    Sun,
    Mercury,
    Venus,
    Earth,
    Moon,
    Mars,
    Phobos,
    Deimos,
    Jupiter,
    Io,
    Europa,
    Ganymede,
    Callisto,
    Saturn,
    Mimas,
    Enceladus,
    Tethys,
    Dione,
    Rhea,
    Titan,
    Hyperion,
    Iapetus,
    Uranus,
    Miranda,
    Ariel,
    Umbriel,
    Titania,
    Oberon,
    Neptune,
    Triton,
    Pluto,
    Charon,
}

impl BodyId {
    pub const ALL: [Self; 32] = [
        Self::Sun,
        Self::Mercury,
        Self::Venus,
        Self::Earth,
        Self::Moon,
        Self::Mars,
        Self::Phobos,
        Self::Deimos,
        Self::Jupiter,
        Self::Io,
        Self::Europa,
        Self::Ganymede,
        Self::Callisto,
        Self::Saturn,
        Self::Mimas,
        Self::Enceladus,
        Self::Tethys,
        Self::Dione,
        Self::Rhea,
        Self::Titan,
        Self::Hyperion,
        Self::Iapetus,
        Self::Uranus,
        Self::Miranda,
        Self::Ariel,
        Self::Umbriel,
        Self::Titania,
        Self::Oberon,
        Self::Neptune,
        Self::Triton,
        Self::Pluto,
        Self::Charon,
    ];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sun => "Sun",
            Self::Mercury => "Mercury",
            Self::Venus => "Venus",
            Self::Earth => "Earth",
            Self::Moon => "Moon",
            Self::Mars => "Mars",
            Self::Phobos => "Phobos",
            Self::Deimos => "Deimos",
            Self::Jupiter => "Jupiter",
            Self::Io => "Io",
            Self::Europa => "Europa",
            Self::Ganymede => "Ganymede",
            Self::Callisto => "Callisto",
            Self::Saturn => "Saturn",
            Self::Mimas => "Mimas",
            Self::Enceladus => "Enceladus",
            Self::Tethys => "Tethys",
            Self::Dione => "Dione",
            Self::Rhea => "Rhea",
            Self::Titan => "Titan",
            Self::Hyperion => "Hyperion",
            Self::Iapetus => "Iapetus",
            Self::Uranus => "Uranus",
            Self::Miranda => "Miranda",
            Self::Ariel => "Ariel",
            Self::Umbriel => "Umbriel",
            Self::Titania => "Titania",
            Self::Oberon => "Oberon",
            Self::Neptune => "Neptune",
            Self::Triton => "Triton",
            Self::Pluto => "Pluto",
            Self::Charon => "Charon",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        stkcraft_trace::function(
            "ephem::bodies::parse",
            || serde_json::json!({"text_length":value.len(),"contents_redacted":true}),
            || Self::ALL.into_iter().find(|body| body.name().eq_ignore_ascii_case(value.trim())),
            |value| serde_json::json!({"body":value.map(BodyId::name)}),
        )
    }
    pub const fn naif_id(self) -> i32 {
        match self {
            Self::Sun => 10,
            Self::Mercury => 199,
            Self::Venus => 299,
            Self::Earth => 399,
            Self::Moon => 301,
            Self::Mars => 499,
            Self::Phobos => 401,
            Self::Deimos => 402,
            Self::Jupiter => 599,
            Self::Io => 501,
            Self::Europa => 502,
            Self::Ganymede => 503,
            Self::Callisto => 504,
            Self::Saturn => 699,
            Self::Mimas => 601,
            Self::Enceladus => 602,
            Self::Tethys => 603,
            Self::Dione => 604,
            Self::Rhea => 605,
            Self::Titan => 606,
            Self::Hyperion => 607,
            Self::Iapetus => 608,
            Self::Uranus => 799,
            Self::Miranda => 705,
            Self::Ariel => 701,
            Self::Umbriel => 702,
            Self::Titania => 703,
            Self::Oberon => 704,
            Self::Neptune => 899,
            Self::Triton => 801,
            Self::Pluto => 999,
            Self::Charon => 901,
        }
    }
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Sun => None,
            Self::Mercury | Self::Venus | Self::Earth | Self::Mars | Self::Jupiter | Self::Saturn | Self::Uranus | Self::Neptune | Self::Pluto => {
                Some(Self::Sun)
            }
            Self::Moon => Some(Self::Earth),
            Self::Phobos | Self::Deimos => Some(Self::Mars),
            Self::Io | Self::Europa | Self::Ganymede | Self::Callisto => Some(Self::Jupiter),
            Self::Mimas | Self::Enceladus | Self::Tethys | Self::Dione | Self::Rhea | Self::Titan | Self::Hyperion | Self::Iapetus => {
                Some(Self::Saturn)
            }
            Self::Miranda | Self::Ariel | Self::Umbriel | Self::Titania | Self::Oberon => Some(Self::Uranus),
            Self::Triton => Some(Self::Neptune),
            Self::Charon => Some(Self::Pluto),
        }
    }
    pub fn chain(self) -> Vec<Self> {
        stkcraft_trace::function(
            "ephem::bodies::chain",
            || serde_json::json!({"receiver":format!("{:?}",self)}),
            || {
                let mut chain = Vec::new();
                let mut current = Some(self);
                while let Some(body) = current {
                    chain.push(body);
                    current = body.parent();
                }
                chain.reverse();
                chain
            },
            |value: &Vec<BodyId>| serde_json::json!({"bodies":value.iter().map(|body|body.name()).collect::<Vec<_>>()}),
        )
    }
    pub const fn radius_km(self) -> f64 {
        match self {
            Self::Sun => 695_700.0,
            Self::Mercury => 2_439.7,
            Self::Venus => 6_051.8,
            Self::Earth => 6_378.137,
            Self::Moon => 1_737.4,
            Self::Mars => 3_389.5,
            Self::Phobos => 11.3,
            Self::Deimos => 6.2,
            Self::Jupiter => 69_911.0,
            Self::Io => 1_821.6,
            Self::Europa => 1_560.8,
            Self::Ganymede => 2_634.1,
            Self::Callisto => 2_410.3,
            Self::Saturn => 58_232.0,
            Self::Mimas => 198.2,
            Self::Enceladus => 252.1,
            Self::Tethys => 531.1,
            Self::Dione => 561.4,
            Self::Rhea => 763.8,
            Self::Titan => 2_574.7,
            Self::Hyperion => 135.0,
            Self::Iapetus => 734.5,
            Self::Uranus => 25_362.0,
            Self::Miranda => 235.8,
            Self::Ariel => 578.9,
            Self::Umbriel => 584.7,
            Self::Titania => 788.9,
            Self::Oberon => 761.4,
            Self::Neptune => 24_622.0,
            Self::Triton => 1_353.4,
            Self::Pluto => 1_188.3,
            Self::Charon => 606.0,
        }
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
    pub const fn mu_km3_s2(self) -> f64 {
        match self {
            Self::Sun => 1.327_124_4e11,
            Self::Mercury => 2.203_2e4,
            Self::Venus => 3.248_59e5,
            Self::Earth => 3.986_004_418e5,
            Self::Moon => 4.902_800_12e3,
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
        stkcraft_trace::function(
            "ephem::bodies::ephem_body",
            || serde_json::json!({"body":self.name()}),
            || match self {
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
            },
            |value| serde_json::json!({"analytic_body":value.map(|v|format!("{:?}",v))}),
        )
    }
    pub fn from_ephem_body(body: EphemBody) -> Option<Self> {
        stkcraft_trace::function(
            "ephem::bodies::from_ephem_body",
            || serde_json::json!({"analytic_body":format!("{:?}",body)}),
            || match body {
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
            },
            |value| serde_json::json!({"body":value.map(BodyId::name)}),
        )
    }
    pub fn state(self, origin: Origin, time: TaiSeconds) -> Result<BodyState, BodyError> {
        stkcraft_trace::function(
            "ephem::bodies::state",
            || serde_json::json!({"body":self.name(),"origin":origin.name(),"tai_seconds":stkcraft_trace::number(time.0)}),
            || crate::origin::body_state(self, origin, time),
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","body":v.body.name(),"origin":v.origin.name(),"position_icrf_km":[v.position_icrf_km.x,v.position_icrf_km.y,v.position_icrf_km.z],"velocity_icrf_km_s":[v.velocity_icrf_km_s.x,v.velocity_icrf_km_s.y,v.velocity_icrf_km_s.z],"attitude_xyzw":[v.attitude_icrf_to_body.x,v.attitude_icrf_to_body.y,v.attitude_icrf_to_body.z,v.attitude_icrf_to_body.w],"angular_velocity_rad_s":[v.angular_velocity_body_rad_s.x,v.angular_velocity_body_rad_s.y,v.angular_velocity_body_rad_s.z],"parent_chain":v.parent_chain.iter().map(|body|body.name()).collect::<Vec<_>>()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
            },
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BodyState {
    pub body: BodyId,
    pub origin: Origin,
    pub position_icrf_km: Vec3,
    pub velocity_icrf_km_s: Vec3,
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
        let trace = stkcraft_trace::begin("ephem::BodyError::fmt", || serde_json::json!({"kind":format!("{:?}",std::mem::discriminant(self))}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let result = (|| match self {
            Self::Unsupported(what) => write!(formatter, "unsupported: {what}"),
            Self::Unavailable(what) => write!(formatter, "unavailable: {what}"),
            Self::OutOfRange => formatter.write_str("time is outside the ephemeris range"),
            Self::NonFinite => formatter.write_str("non-finite time"),
        })();
        stkcraft_trace::finish(trace, || serde_json::json!({"status":if result.is_ok(){"ok"}else{"error"}}));
        result
    }
}
impl std::error::Error for BodyError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyFrame {
    Icrf,
    BodyFixed { body: BodyId },
    Enu { body: BodyId, lat_deg: f64, lon_deg: f64 },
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
    pub fn rotation_from_icrf(self, time: TaiSeconds) -> Result<Mat3, BodyError> {
        stkcraft_trace::function(
            "ephem::bodies::rotation_from_icrf",
            || serde_json::json!({"frame":format!("{:?}",self),"tai_seconds":stkcraft_trace::number(time.0)}),
            || {
                if !time.0.is_finite() {
                    return Err(BodyError::NonFinite);
                }
                match self {
                    Self::Icrf => Ok(Mat3::IDENTITY),
                    Self::BodyFixed { body } => body_fixed_rotation(body, time),
                    Self::Enu { body, lat_deg, lon_deg } => {
                        if !lat_deg.is_finite() || !lon_deg.is_finite() || !(-90.0..=90.0).contains(&lat_deg) {
                            return Err(BodyError::Unavailable("invalid ENU site latitude/longitude"));
                        }
                        let lat = lat_deg.to_radians();
                        let lon = lon_deg.to_radians();
                        let east = Vec3::new(-lon.sin(), lon.cos(), 0.0);
                        let north = Vec3::new(-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos());
                        let up = Vec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
                        let enu = Mat3 { m: [[east.x, east.y, east.z], [north.x, north.y, north.z], [up.x, up.y, up.z]] };
                        Ok(enu.mul_mat(body_fixed_rotation(body, time)?))
                    }
                }
            },
            |value| match value {
                Ok(v) => serde_json::json!({"status":"ok","rotation_matrix":v.m}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
            },
        )
    }
    pub fn transform_from_icrf(self, vector: Vec3, time: TaiSeconds) -> Result<Vec3, BodyError> {
        stkcraft_trace::function(
            "ephem::bodies::transform_from_icrf",
            || serde_json::json!({"frame":format!("{:?}",self),"vector":[vector.x,vector.y,vector.z],"units":"caller_supplied","tai_seconds":stkcraft_trace::number(time.0)}),
            || Ok(self.rotation_from_icrf(time)?.mul_vec(vector)),
            |value| match value {
                Ok(v) => serde_json::json!({"status":"ok","vector":[v.x,v.y,v.z],"units":"caller_supplied"}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
            },
        )
    }
    pub fn transform_to_icrf(self, vector: Vec3, time: TaiSeconds) -> Result<Vec3, BodyError> {
        stkcraft_trace::function(
            "ephem::bodies::transform_to_icrf",
            || serde_json::json!({"frame":format!("{:?}",self),"vector":[vector.x,vector.y,vector.z],"units":"caller_supplied","tai_seconds":stkcraft_trace::number(time.0)}),
            || Ok(self.rotation_from_icrf(time)?.transpose().mul_vec(vector)),
            |value| match value {
                Ok(v) => serde_json::json!({"status":"ok","vector":[v.x,v.y,v.z],"units":"caller_supplied"}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
            },
        )
    }
    pub fn quaternion_from_icrf(self, time: TaiSeconds) -> Result<Quat, BodyError> {
        stkcraft_trace::function(
            "ephem::bodies::quaternion_from_icrf",
            || serde_json::json!({"frame":format!("{:?}",self),"tai_seconds":stkcraft_trace::number(time.0)}),
            || Ok(quat_from_rotation(self.rotation_from_icrf(time)?)),
            |value| match value {
                Ok(v) => serde_json::json!({"status":"ok","quaternion_xyzw":[v.x,v.y,v.z,v.w]}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
            },
        )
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
        let trace = stkcraft_trace::begin(
            "ephem::FramePath::with_frame",
            || serde_json::json!({"origin":self.origin.name(),"frames":self.frames.len(),"frame":format!("{:?}",frame)}),
        );
        self.frames.push(frame);
        stkcraft_trace::finish(trace, || serde_json::json!({"origin":self.origin.name(),"frames":self.frames.len()}));
        self
    }
    pub fn body_fixed(origin: Origin, body: BodyId) -> Self {
        stkcraft_trace::function(
            "ephem::FramePath::body_fixed",
            || serde_json::json!({"origin":origin.name(),"body":body.name()}),
            || Self::new(origin).with_frame(BodyFrame::body_fixed(body)),
            |value| serde_json::json!({"origin":value.origin.name(),"frames":value.frames.len()}),
        )
    }
    pub fn enu(origin: Origin, body: BodyId, lat_deg: f64, lon_deg: f64) -> Self {
        stkcraft_trace::function(
            "ephem::FramePath::enu",
            || serde_json::json!({"origin":origin.name(),"body":body.name(),"lat_deg":stkcraft_trace::number(lat_deg),"lon_deg":stkcraft_trace::number(lon_deg)}),
            || Self::new(origin).with_frame(BodyFrame::enu(body, lat_deg, lon_deg)),
            |value| serde_json::json!({"origin":value.origin.name(),"frames":value.frames.len()}),
        )
    }
    pub fn for_body(origin: Origin, body: BodyId) -> Self {
        stkcraft_trace::function(
            "ephem::FramePath::for_body",
            || serde_json::json!({"origin":origin.name(),"body":body.name()}),
            || Self { origin, frames: body.chain().into_iter().map(BodyFrame::body_fixed).collect() },
            |value| serde_json::json!({"origin":value.origin.name(),"frames":value.frames.len()}),
        )
    }
    pub fn chain(&self) -> Vec<BodyId> {
        stkcraft_trace::function(
            "ephem::bodies::chain",
            || serde_json::json!({"receiver":format!("{:?}",self)}),
            || self.frames.iter().filter_map(|frame| frame.body()).collect(),
            |value: &Vec<BodyId>| serde_json::json!({"bodies":value.iter().map(|body|body.name()).collect::<Vec<_>>()}),
        )
    }
    fn terminal_frame(&self) -> BodyFrame {
        stkcraft_trace::function(
            "ephem::bodies::terminal_frame",
            || serde_json::json!({"path":format!("{:?}",self)}),
            || self.frames.last().copied().unwrap_or(BodyFrame::Icrf),
            |value| serde_json::json!({"frame":format!("{:?}",value)}),
        )
    }
    pub fn transform_from_icrf(&self, vector: Vec3, time: TaiSeconds) -> Result<Vec3, BodyError> {
        stkcraft_trace::function(
            "ephem::bodies::transform_from_icrf",
            || serde_json::json!({"frame":format!("{:?}",self),"vector":[vector.x,vector.y,vector.z],"units":"caller_supplied","tai_seconds":stkcraft_trace::number(time.0)}),
            || self.terminal_frame().transform_from_icrf(vector, time),
            |value| match value {
                Ok(v) => serde_json::json!({"status":"ok","vector":[v.x,v.y,v.z],"units":"caller_supplied"}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
            },
        )
    }
    pub fn transform_to_icrf(&self, vector: Vec3, time: TaiSeconds) -> Result<Vec3, BodyError> {
        stkcraft_trace::function(
            "ephem::bodies::transform_to_icrf",
            || serde_json::json!({"frame":format!("{:?}",self),"vector":[vector.x,vector.y,vector.z],"units":"caller_supplied","tai_seconds":stkcraft_trace::number(time.0)}),
            || self.terminal_frame().transform_to_icrf(vector, time),
            |value| match value {
                Ok(v) => serde_json::json!({"status":"ok","vector":[v.x,v.y,v.z],"units":"caller_supplied"}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
            },
        )
    }
}

pub(crate) fn body_rotation_rate_rad_s(body: BodyId) -> Result<f64, BodyError> {
    stkcraft_trace::function(
        "ephem::bodies::body_rotation_rate_rad_s",
        || serde_json::json!({"body":body.name()}),
        || {
            if body == BodyId::Earth {
                return Ok(stkcraft_frames::EARTH_ROTATION_RAD_S);
            }
            let pole = iau_pole(body).ok_or(BodyError::Unsupported("IAU rotation is not implemented for this body"))?;
            Ok(pole.w_rate_deg_per_day.to_radians() / 86_400.0)
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","rate_rad_s":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
        },
    )
}
#[derive(Clone, Copy, Debug)]
struct IauPole {
    ra_deg: f64,
    dec_deg: f64,
    w0_deg: f64,
    w_rate_deg_per_day: f64,
}
fn iau_pole(body: BodyId) -> Option<IauPole> {
    stkcraft_trace::function(
        "ephem::bodies::iau_pole",
        || serde_json::json!({"body":body.name()}),
        || {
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
        },
        |value| match value {
            Some(v) => {
                serde_json::json!({"status":"ok","ra_deg":v.ra_deg,"dec_deg":v.dec_deg,"w0_deg":v.w0_deg,"w_rate_deg_per_day":v.w_rate_deg_per_day})
            }
            None => serde_json::json!({"status":"unavailable"}),
        },
    )
}
fn body_fixed_rotation(body: BodyId, time: TaiSeconds) -> Result<Mat3, BodyError> {
    stkcraft_trace::function(
        "ephem::bodies::body_fixed_rotation",
        || serde_json::json!({"body":body.name(),"tai_seconds":stkcraft_trace::number(time.0)}),
        || {
            if body == BodyId::Earth {
                // This low-level frame has no EOP input; callers with measured EOP must
                // use the frames crate directly instead of treating zero as an observation.
                let mut axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)];
                for axis in &mut axes {
                    *axis = stkcraft_frames::transform(
                        stkcraft_frames::Frame::Icrf,
                        stkcraft_frames::Frame::Itrf,
                        *axis,
                        time,
                        &stkcraft_frames::Eop::default(),
                    )
                    .map_err(|_| BodyError::OutOfRange)?;
                }
                return Ok(Mat3 { m: [[axes[0].x, axes[1].x, axes[2].x], [axes[0].y, axes[1].y, axes[2].y], [axes[0].z, axes[1].z, axes[2].z]] });
            }
            let pole = iau_pole(body).ok_or(BodyError::Unsupported("IAU rotation is not implemented for this body"))?;
            // NAIF PCK orientation arguments are TDB days since 2000-01-01 12:00 TDB.
            let et = crate::spice::et_from_tai(time).map_err(|_| BodyError::OutOfRange)?;
            let w = pole.w0_deg.to_radians() + pole.w_rate_deg_per_day.to_radians() * (et / 86_400.0);
            let body_to_icrf =
                Mat3::rot_z((90.0 + pole.ra_deg).to_radians()).mul_mat(Mat3::rot_x((90.0 - pole.dec_deg).to_radians())).mul_mat(Mat3::rot_z(w));
            Ok(body_to_icrf.transpose())
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","rotation_matrix":v.m}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",e)}),
        },
    )
}
pub(crate) fn quat_from_rotation(matrix: Mat3) -> Quat {
    stkcraft_trace::function(
        "ephem::bodies::quat_from_rotation",
        || serde_json::json!({"rotation_matrix":matrix.m}),
        || {
            let m = matrix.m;
            let trace = m[0][0] + m[1][1] + m[2][2];
            let quat = if trace > 0.0 {
                let s = (trace + 1.0).sqrt() * 2.0;
                Quat { w: 0.25 * s, x: (m[2][1] - m[1][2]) / s, y: (m[0][2] - m[2][0]) / s, z: (m[1][0] - m[0][1]) / s }
            } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
                let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
                Quat { w: (m[2][1] - m[1][2]) / s, x: 0.25 * s, y: (m[0][1] + m[1][0]) / s, z: (m[0][2] + m[2][0]) / s }
            } else if m[1][1] > m[2][2] {
                let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
                Quat { w: (m[0][2] - m[2][0]) / s, x: (m[0][1] + m[1][0]) / s, y: 0.25 * s, z: (m[1][2] + m[2][1]) / s }
            } else {
                let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
                Quat { w: (m[1][0] - m[0][1]) / s, x: (m[0][2] + m[2][0]) / s, y: (m[1][2] + m[2][1]) / s, z: 0.25 * s }
            };
            quat.normalized().unwrap_or(Quat::IDENTITY)
        },
        |value| serde_json::json!({"quaternion_xyzw":[value.x,value.y,value.z,value.w]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t() -> TaiSeconds {
        let __trace = stkcraft_trace::begin("crates::ephem::src::bodies::t", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || TaiSeconds(800_000_000.0))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn hierarchy_chains_are_root_to_body() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::bodies::hierarchy_chains_are_root_to_body", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(BodyId::Mars.chain(), vec![BodyId::Sun, BodyId::Mars]);
            assert_eq!(BodyId::Moon.chain(), vec![BodyId::Sun, BodyId::Earth, BodyId::Moon]);
            assert_eq!(BodyId::Charon.chain(), vec![BodyId::Sun, BodyId::Pluto, BodyId::Charon]);
            assert_eq!(BodyId::Titan.parent(), Some(BodyId::Saturn));
            assert!(BodyId::Earth.is_planet());
            assert!(BodyId::Moon.is_satellite());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn major_body_fixed_round_trip_and_enu_orthogonal() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::bodies::major_body_fixed_round_trip_and_enu_orthogonal", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
            assert!(BodyFrame::body_fixed(BodyId::Earth).rotation_from_icrf(TaiSeconds(f64::NAN)).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn mars_prime_meridian_uses_j2000_tdb_as_its_reference_epoch() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::bodies::mars_prime_meridian_uses_j2000_tdb_as_its_reference_epoch", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            // NAIF PCK convention: W=W0+rate*d with d in TDB days since J2000.
            let tai = stkcraft_time::tai_from_tdb(TaiSeconds(43_200.0 - 32.0)).unwrap();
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn mars_pole_matches_iau_right_ascension_and_declination() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::bodies::mars_pole_matches_iau_right_ascension_and_declination", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let ra = 317.269_f64.to_radians();
            let dec = 54.432_f64.to_radians();
            let expected = Vec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin());
            for time in [TaiSeconds(0.0), TaiSeconds(86_400.0)] {
                let pole = body_fixed_rotation(BodyId::Mars, time).unwrap().transpose().mul_vec(Vec3::new(0.0, 0.0, 1.0));
                assert!((pole - expected).norm() < 1e-10, "pole {pole:?} expected {expected:?}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn earth_body_fixed_uses_the_shared_frame_chain_with_default_eop() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::bodies::earth_body_fixed_uses_the_shared_frame_chain_with_default_eop", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let time = TaiSeconds(0.0);
            let vector = Vec3::new(1.0, 2.0, 3.0);
            let actual = body_fixed_rotation(BodyId::Earth, time).unwrap().mul_vec(vector);
            let expected = stkcraft_frames::transform(
                stkcraft_frames::Frame::Icrf,
                stkcraft_frames::Frame::Itrf,
                vector,
                time,
                &stkcraft_frames::Eop::default(),
            )
            .unwrap();
            assert!((actual - expected).norm() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn planet_reference_ellipsoids_match_naif_pck_and_wgs84() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::bodies::planet_reference_ellipsoids_match_naif_pck_and_wgs84", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn parent_chain_path_records_root_to_body() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::bodies::parent_chain_path_records_root_to_body", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let path = FramePath::for_body(Origin::Heliocentric, BodyId::Moon);
            assert_eq!(path.frames.len(), 3);
            assert_eq!(path.chain(), vec![BodyId::Sun, BodyId::Earth, BodyId::Moon]);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
