//! Lighting belongs to each endpoint, independent of the line between
//! them. Use the same Earth rotation, EOP and epoch as the access ray.
use super::*;
use stkcraft_astro::{LunisolarSource, earth_lighting};
use stkcraft_modules::propagation::lunisolar::{self as model, Lighting};
use stkcraft_trace::{function_result, json};

/// Validate source agreement before opening a kernel or probing any states.
pub fn lighting_source(request: &AccessRequest) -> Result<Option<SunSource>, AccessError> {
    let result = (|| {
        if request.constraints.len() > u64::BITS as usize {
            return Err(AccessError::InvalidConstraint("at most 64 constraints"));
        }
        let mut selected = None;
        for filter in &request.constraints {
            if let AccessConstraint::Lighting(f) = filter {
                if selected.is_some_and(|s| s != f.sun_source) {
                    return Err(AccessError::InvalidConstraint("lighting requires one solar source per solve"));
                }
                selected = Some(f.sun_source);
            }
        }
        Ok(selected)
    })();
    function_result("access::lighting_source", || {
        json!({"input":{"constraints":request.constraints.len()},
        "output":{"source":result.as_ref().ok()},"error":result.as_ref().err().map(error_class)})
    });
    result
}

#[derive(Clone, Copy)]
pub(super) struct Probe<'a> {
    sun: LunisolarSource<'a>,
    from: bool,
    to: bool,
}

impl<'a> Probe<'a> {
    pub(super) fn bind(request: &AccessRequest, sun: Option<LunisolarSource<'a>>) -> Result<Option<Self>, AccessError> {
        let result = (|| {
            let sun = match (lighting_source(request)?, sun) {
                (None, None) => return Ok(None),
                (Some(SunSource::AnalyticPreview), None | Some(LunisolarSource::AnalyticPreview)) => LunisolarSource::AnalyticPreview,
                (Some(SunSource::De440s), Some(s @ LunisolarSource::De440s { spk, .. }))
                    if spk.verified_sha256() == Some(model::SPK_SHA256) && spk.frame1_axes() == Frame::Icrf =>
                {
                    s
                }
                _ => return Err(AccessError::InvalidConstraint("lighting source missing, unverified or mismatched")),
            };
            let needs = |end| request.constraints.iter().any(|c| matches!(c,AccessConstraint::Lighting(f) if f.endpoint==end));
            Ok(Some(Self { sun, from: needs(AccessEndpoint::From), to: needs(AccessEndpoint::To) }))
        })();
        function_result("access::illumination::Probe::bind", || {
            json!({"input":{"provided":sun.map(LunisolarSource::name),"constraints":request.constraints.len()},
            "output":result.as_ref().ok().and_then(|p|p.map(|v|json!({"from":v.from,"to":v.to,"source":v.sun.name()}))),"error":result.as_ref().err().map(error_class)})
        });
        result
    }

    pub(super) fn phases(self, scene: &Scenario, from: &Point, to: &Point, usage: &mut GeometryUsage) -> Result<[Option<Lighting>; 2], AccessError> {
        let epoch = from.epoch;
        let result = (|| {
            if epoch != to.epoch {
                return Err(AccessError::InvalidRequest("lighting requires simultaneous endpoints"));
            }
            let (position, _) = self.sun.positions(epoch, false).map_err(|_| AccessError::InvalidRequest("solar ephemeris unavailable"))?;
            let fixed = scene.earth_rotation().transform_at(Frame::Icrf, Frame::Ecef, position, epoch, |t| scene.eop_at(t))?;
            let phases = [self.from.then(|| phase(from, fixed)).transpose()?, self.to.then(|| phase(to, fixed)).transpose()?];
            usage.lighting_tests += u64::from(self.from) + u64::from(self.to);
            Ok(phases)
        })();
        function_result("access::illumination::Probe::phases", || {
            json!({"input":{"epoch_tai":epoch.parts().ok(),"frame":"ecef","source":self.sun.name(),"from":self.from,"to":self.to},
            "output":{"phases":result.as_ref().ok(),"tests":usage.lighting_tests},"error":result.as_ref().err().map(error_class)})
        });
        result
    }
}

/// Geometric disk contacts against a level horizon (NAIF illumination
/// geometry, IAU 2015 B3). Do not apply the endpoint's access mask to the Sun.
/// At a surface mount h is the disk centre's geodetic elevation, in radians.
fn phase(point: &Point, sun: Vec3) -> Result<Lighting, AccessError> {
    let site = point.elevation_mask_deg.is_some();
    let result = (|| {
        let invalid = AccessError::InvalidRequest("invalid solar geometry");
        if !site {
            return earth_lighting(point.position, sun).map(|v| v.phase).map_err(|_| invalid);
        }
        let (lat, lon) = point.lat_lon.ok_or(AccessError::InvalidRequest("site has no normal"))?;
        let v = ecef_to_enu(sun - point.position, lat, lon);
        let (_, h, d) =
            stkcraft_mathlib::formulas::access::local_aer([v.x, v.y, v.z]).ok_or(AccessError::InvalidRequest("invalid local solar direction"))?;
        if !h.is_finite() || !d.is_finite() || d <= model::SUN_RADIUS_KM {
            return Err(invalid);
        }
        let a = (model::SUN_RADIUS_KM / d).asin();
        Ok(if h >= a {
            Lighting::Sunlight
        } else if h <= -a {
            Lighting::Umbra
        } else {
            Lighting::Penumbra
        })
    })();
    function_result("access::illumination::phase", || {
        json!({"input":{"epoch_tai":point.epoch.parts().ok(),"frame":"ecef","surface":site,
        "sun_km":[sun.x,sun.y,sun.z],"observer_km":[point.position.x,point.position.y,point.position.z]},
        "output":{"phase":result.as_ref().ok()},"error":result.as_ref().err().map(error_class)})
    });
    result
}
