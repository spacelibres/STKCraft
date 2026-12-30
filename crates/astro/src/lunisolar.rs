//! Geocentric Newtonian perturbations. Montenbruck & Gill, Satellite Orbits,
//! chapter 3 (third-body attraction and solar radiation pressure).
use crate::{AstroError, HpopConfig};
use stkcraft_ephem::{
    BodyId,
    solar::{LunisolarSource, direction_to_sun},
};
use stkcraft_frames::{EarthRotation, Frame, FrameError};
use stkcraft_math::{Vec3, WGS84_A_KM};
use stkcraft_modules::{geometry::checked_separation, propagation::lunisolar as model};
use stkcraft_time::Epoch;

/// The phase follows the angular contacts even if the displayed fraction
/// rounds to zero or one immediately beside a contact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Illumination {
    pub phase: model::Lighting,
    pub visible_fraction: f64,
}

/// Simultaneous geocentric positions in km on common axes. Spherical Earth
/// at the WGS84 equatorial radius, uniform angular solar disk, no atmosphere
/// or other occulting bodies. See Montenbruck & Gill, ch. 3, SRP model.
pub fn earth_lighting(p: Vec3, sun: Vec3) -> Result<Illumination, AstroError> {
    use model::Lighting::{Penumbra, Sunlight, Umbra};
    let full = Illumination { phase: Sunlight, visible_fraction: 1. };
    let result = (|| {
        let r = p.norm();
        let toward = sun - p;
        let d = toward.norm();
        if !r.is_finite() || !d.is_finite() || r < WGS84_A_KM || d <= model::SUN_RADIUS_KM {
            return Err(AstroError::Propagation("invalid solar occultation geometry"));
        }
        if r >= d {
            return Ok(full);
        }
        let a = (model::SUN_RADIUS_KM / d).asin();
        let b = (WGS84_A_KM / r).asin();
        let c =
            checked_separation([-p.x, -p.y, -p.z], [toward.x, toward.y, toward.z]).ok_or(AstroError::Propagation("invalid angular separation"))?;
        if c >= a + b {
            return Ok(full);
        }
        if b >= a + c {
            return Ok(Illumination { phase: Umbra, visible_fraction: 0. });
        }
        if a >= b + c {
            return Ok(Illumination { phase: Penumbra, visible_fraction: 1. - (b / a).powi(2) });
        }
        // Four times the triangle area. atan2 avoids taking acos of
        // a rounded value outside [-1,1] at internal or external contact.
        let h = ((a + b + c) * (a + b - c) * (a + c - b) * (b + c - a)).max(0.).sqrt();
        let alpha = h.atan2((c - b) * (c + b) + a * a);
        let beta = h.atan2((c - a) * (c + a) + b * b);
        let area = a * a * alpha + b * b * beta - h / 2.;
        let visible_fraction = (1. - area / (std::f64::consts::PI * a * a)).clamp(0., 1.);
        if !visible_fraction.is_finite() {
            return Err(AstroError::Propagation("invalid solar disc overlap"));
        }
        Ok(Illumination { phase: Penumbra, visible_fraction })
    })();
    stkcraft_trace::function_result("astro::lunisolar::earth_lighting", || {
        stkcraft_trace::json!({"input":{"frame":"common geocentric","epoch":"simultaneous","observer_km":[p.x,p.y,p.z],
            "sun_km":[sun.x,sun.y,sun.z],"model":model::LIGHTING_ID,"geometry_source":stkcraft_modules::releases::GEOMETRY_REVISION},
            "output":result.as_ref().ok().map(|v|stkcraft_trace::json!({"phase":v.phase,"visible_fraction":v.visible_fraction})),
            "error":result.is_err()})
    });
    result
}

fn sunlight(p: Vec3, sun: Vec3) -> Result<f64, AstroError> {
    let result = earth_lighting(p, sun).map(|v| v.visible_fraction);
    stkcraft_trace::function_result("astro::lunisolar::sunlight", || {
        stkcraft_trace::json!({
            "input":{"teme_km":[p.x,p.y,p.z],"sun_teme_km":[sun.x,sun.y,sun.z],"model":model::ID,"geometry_source":stkcraft_modules::releases::GEOMETRY_REVISION},
            "output":{"visible_fraction":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result
}

/// mu * ((R-r)/|R-r|^3 - R/|R|^3). Factor the difference of
/// cubes using q = |R-r|²/|R|² - 1 to avoid subtracting nearly equal pulls.
fn differential(p: Vec3, body: Vec3, id: BodyId) -> Result<Vec3, AstroError> {
    let mu = id.mu_km3_s2();
    let result = (|| {
        let d = (body - p).norm();
        let b = body.norm();
        if !matches!(id, BodyId::Sun | BodyId::Moon) || !d.is_finite() || !b.is_finite() || d <= 0. || b <= 0. {
            return Err(AstroError::Propagation("invalid third-body geometry"));
        }
        let u = d / b;
        let q = p.dot(p - body.scale(2.)) / (b * b);
        let k = -q * (1. + u + u * u) / (1. + u);
        let force = (body.scale(k) - p).scale(mu / (d * d * d));
        if ![force.x, force.y, force.z].into_iter().all(f64::is_finite) {
            return Err(AstroError::Propagation("non-finite third-body force"));
        }
        Ok(force)
    })();
    stkcraft_trace::function_result("astro::lunisolar::differential", || {
        stkcraft_trace::json!({
            "input":{"teme_km":[p.x,p.y,p.z],"body_teme_km":[body.x,body.y,body.z],"target":id.naif_id(),
                "gm_tt_km3_s2":mu,"gm_sha256":model::GM_SHA256},
            "output":{"teme_km_s2":result.as_ref().ok().map(|a|[a.x,a.y,a.z])},"error":result.is_err()
        })
    });
    result
}

pub(crate) fn acceleration(
    p: Vec3,
    tai: Epoch,
    config: &HpopConfig,
    source: LunisolarSource<'_>,
    rotation: &EarthRotation,
) -> Result<Vec3, AstroError> {
    let result = (|| {
        let (sun, moon) = source.positions(tai, config.third_body).map_err(|_| AstroError::Propagation("lunisolar ephemeris unavailable"))?;
        let teme = |q| {
            rotation
                .transform_at(Frame::Icrf, Frame::Teme, q, tai, |_| Err(FrameError::InvalidEop("celestial transform must not require EOP")))
                .map_err(|_| AstroError::Propagation("lunisolar frame unavailable"))
        };
        let sun = teme(sun)?;
        let mut a = Vec3::ZERO;
        if config.srp {
            let lit = sunlight(p, sun)?;
            let toward = direction_to_sun(p, sun).map_err(|_| AstroError::Propagation("invalid SRP direction"))?;
            let ratio = model::AU_KM / (sun - p).norm();
            // N/m² times m²/kg gives m/s². Convert once, point away from the Sun.
            let magnitude = lit * model::PRESSURE_AT_AU_N_M2 * ratio * ratio * config.srp_cr * config.area_m2 / config.mass_kg / 1000.;
            a = toward.scale(-magnitude);
        }
        if let Some(moon) = moon {
            a = a + differential(p, sun, BodyId::Sun)? + differential(p, teme(moon)?, BodyId::Moon)?;
        }
        if ![a.x, a.y, a.z].into_iter().all(f64::is_finite) {
            return Err(AstroError::Propagation("non-finite lunisolar acceleration"));
        }
        Ok(a)
    })();
    stkcraft_trace::function_result("astro::lunisolar::acceleration", || {
        stkcraft_trace::json!({
            "input":{"teme_km":[p.x,p.y,p.z],"epoch_tai":tai.parts().ok(),"model":model::ID,"ephemeris":source.name(),
                "rotation":rotation.model(),"srp":config.srp,"third_body":config.third_body,"cr":config.srp_cr,
                "area_m2":config.area_m2,"mass_kg":config.mass_kg},
            "output":{"teme_km_s2":result.as_ref().ok().map(|a|[a.x,a.y,a.z])},"error":result.is_err()
        })
    });
    result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn earth_lighting_matches_independent_tangent_rays_and_annular_case() {
        use model::Lighting::*;
        let sun = Vec3::new(model::AU_KM, 0., 0.);
        assert_eq!(earth_lighting(Vec3::new(7000., 0., 0.), sun).unwrap().phase, Sunlight);
        assert_eq!(earth_lighting(Vec3::new(-7000., 0., 0.), sun).unwrap().phase, Umbra);
        let far = earth_lighting(Vec3::new(-2_000_000., 0., 0.), sun).unwrap();
        assert_eq!(far.phase, Penumbra);
        assert!(far.visible_fraction > 0. && far.visible_fraction < 1.);
        // In the Earth-Sun plane, the common tangent's signed normal
        // has x component (R_earth +/- R_sun) / separation.
        let x = -7000.;
        for (sign, below, above) in [(-1., Umbra, Penumbra), (1., Penumbra, Sunlight)] {
            let nx = (WGS84_A_KM + sign * model::SUN_RADIUS_KM) / model::AU_KM;
            let y = (WGS84_A_KM - nx * x) / (1. - nx * nx).sqrt();
            for (dy, expected) in [(-1e-5, below), (1e-5, above)] {
                let p = Vec3::new(x, y + dy, 0.);
                let v = earth_lighting(p, sun).unwrap();
                assert_eq!(v.phase, expected);
                assert_eq!(sunlight(p, sun).unwrap(), v.visible_fraction);
            }
        }
        assert!(earth_lighting(Vec3::new(f64::NAN, 0., 0.), sun).is_err());
    }

    #[test]
    fn angular_contacts_and_equal_disc_lens() {
        // Set the apparent solar radius from the reference distance,
        // then choose an observer range for the requested Earth radius.
        let a = (model::SUN_RADIUS_KM / model::AU_KM).asin();
        let lit = |b: f64, c: f64| {
            let p = Vec3::new(-WGS84_A_KM / b.sin(), 0., 0.);
            let sun = p + Vec3::new(c.cos(), c.sin(), 0.).scale(model::AU_KM);
            sunlight(p, sun).unwrap()
        };
        assert_eq!(lit(2. * a, 0.), 0.);
        assert_eq!(lit(2. * a, 4. * a), 1.);
        assert!((lit(a / 2., 0.) - 0.75).abs() < 1e-14);
        // Two congruent circular sectors of angle 2pi/3 less two
        // equilateral triangles. Independent of the force implementation.
        let equal = 1. / 3. + 3_f64.sqrt() / (2. * std::f64::consts::PI);
        assert!((lit(a, a) - equal).abs() < 1e-14);
        let mut last = 0.;
        for i in 0..=1000 {
            let v = lit(2. * a, a * (1. + 2. * f64::from(i) / 1000.));
            assert!(v >= last && v <= 1.);
            last = v;
        }
        assert!((1. - last).abs() < 1e-13);
    }

    #[test]
    fn small_tide_survives_cancellation_and_failures_are_traced() {
        let rows = crate::test_trace::capture(|| {
            let sun = Vec3::new(model::AU_KM, 0., 0.);
            assert_eq!(differential(Vec3::ZERO, sun, BodyId::Sun).unwrap(), Vec3::ZERO);
            let p = Vec3::new(1e-12, 0., 0.);
            assert_eq!(sun - p, sun);
            let tide = differential(p, sun, BodyId::Sun).unwrap().x;
            let expected = 2. * model::SUN_GM_TT * p.x / model::AU_KM.powi(3);
            assert!((tide / expected - 1.).abs() < 1e-14);
            assert!(differential(sun, sun, BodyId::Sun).is_err());
            assert!(sunlight(Vec3::ZERO, sun).is_err());
            assert!(sunlight(sun, sun).is_err());
            let cfg = HpopConfig { srp: true, third_body: true, ..Default::default() };
            let run = |ns| {
                acceleration(
                    Vec3::new(7000., 0., 0.),
                    Epoch::from_tai_nanoseconds(ns),
                    &cfg,
                    LunisolarSource::AnalyticPreview,
                    &EarthRotation::Equinox,
                )
            };
            assert!(run(0).is_ok());
            assert!(run(i128::MAX).is_err());
        });
        for name in [
            "astro::lunisolar::earth_lighting",
            "astro::lunisolar::sunlight",
            "astro::lunisolar::differential",
            "astro::lunisolar::acceleration",
            "ephem::solar::LunisolarSource::positions",
        ] {
            for failed in [true, false] {
                assert!(rows.iter().any(|r| r["function"] == name && r["error"] == failed), "{name}: {failed}");
            }
        }
    }
}
