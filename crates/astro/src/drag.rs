//! Earth-corotating, wind-free drag. The atmosphere supplies density only.
//! Frame derivatives and position rotations stay with stkcraft-frames.

use crate::{AstroError, HpopConfig, State};
use stkcraft_frames::{EarthRotation, Eop, Frame, FrameError};
use stkcraft_math::Vec3;
use stkcraft_time::Epoch;

/// An explicitly chosen atmosphere for this integration. The callback must
/// resolve each trial state independently, including rejected steps and
/// repeated epochs at different positions. Input is TAI and ITRF km. Output
/// is kg/m³. No fallback, caching by time or network client in this crate.
pub struct HpopAtmosphere<'a> {
    pub rotation: &'a EarthRotation,
    pub eop_at: &'a dyn Fn(Epoch) -> Result<Eop, FrameError>,
    pub density_at: &'a mut dyn FnMut(Epoch, Vec3) -> Result<f64, AstroError>,
}

pub type DensityAt<'a> = dyn FnMut(Epoch, Vec3) -> Result<f64, AstroError> + 'a;

/// Shared by gravity and drag at every integrator stage. The public
/// HpopAtmosphere contract still requires a density callback.
pub(crate) struct HpopForces<'a> {
    pub rotation: &'a EarthRotation,
    pub eop_at: &'a dyn Fn(Epoch) -> Result<Eop, FrameError>,
    pub density_at: Option<&'a mut DensityAt<'a>>,
    pub ephemeris: crate::LunisolarSource<'a>,
    pub policy: &'static str,
}

impl HpopForces<'_> {
    // The standalone propagate entry has no host. Its approximation is
    // recorded at the traced force boundary, never used on provider error.
    pub const fn zero_eop() -> Self {
        Self {
            rotation: &EarthRotation::Equinox,
            eop_at: &|_| Ok(Eop::default()),
            density_at: None,
            policy: "zeroEop",
            ephemeris: crate::LunisolarSource::AnalyticPreview,
        }
    }
}

/// NASA Glenn, Drag Equation. D = Cd rho A V² / 2 in SI.
/// Two km/s factors contribute 10^6 and m/s² to km/s² contributes 10^-3.
/// The vector form is continuous at rest and opposes relative motion.
fn drag_itrf(v: Vec3, density: f64, config: &HpopConfig) -> Result<Vec3, AstroError> {
    let result = (|| {
        if !density.is_finite() || density < 0. {
            return Err(AstroError::Propagation("invalid atmospheric density"));
        }
        let speed = v.x.hypot(v.y).hypot(v.z);
        let a = v.scale(-500. * density * config.drag_cd * (config.area_m2 / config.mass_kg) * speed);
        if !a.x.is_finite() || !a.y.is_finite() || !a.z.is_finite() {
            return Err(AstroError::Propagation("non-finite drag acceleration"));
        }
        Ok(a)
    })();
    stkcraft_trace::function_result("astro::drag_itrf", || {
        stkcraft_trace::json!({
            "input":{"relative_itrf_km_s":[v.x,v.y,v.z],"density_kg_m3":density,"area_m2":config.area_m2,"mass_kg":config.mass_kg,"cd":config.drag_cd},
            "output":{"itrf_km_s2":result.as_ref().ok().map(|a|[a.x,a.y,a.z])},"error":result.is_err()
        })
    });
    result
}

pub(crate) fn drag_teme(tai: Epoch, state: State, config: &HpopConfig, forces: &mut HpopForces<'_>) -> Result<Vec3, AstroError> {
    let (rotation, at, provider) = (forces.rotation, forces.eop_at, forces.density_at.as_deref_mut());
    let external = provider.is_some();
    let result = (|| {
        // The rotation derivative removes atmospheric corotation exactly once.
        let (p, v) = rotation
            .transform_state_at(Frame::Teme, Frame::Itrf, state.position_km, state.velocity_km_s, tai, at)
            .map_err(|_| AstroError::Propagation("drag state orientation unavailable"))?;
        let density = if let Some(density_at) = provider {
            let rho = density_at(tai, p)?;
            if !rho.is_finite() || rho <= 0.0 {
                return Err(AstroError::Propagation("missing or invalid external density"));
            }
            rho
        } else {
            // Preserve the old spherical exponential profile for drag:true.
            // This is never a recovery path from a failed atmospheric service.
            let height_m = ((state.position_km.norm() - stkcraft_math::WGS84_A_KM) * 1000.).max(0.);
            if height_m <= 200_000. { 1.225 * (-height_m / 8_500.).exp() } else { 2.5e-10 * (-(height_m - 200_000.) / 60_000.).exp() }
        };
        let a = drag_itrf(v, density, config)?;
        // Rotate a physical force vector. Do not apply a state derivative again.
        rotation.transform_at(Frame::Itrf, Frame::Teme, a, tai, at).map_err(|_| AstroError::Propagation("drag force orientation unavailable"))
    })();
    stkcraft_trace::function_result("astro::drag_teme", || {
        stkcraft_trace::json!({
            "input":{"tai":tai.parts().ok(),"teme_km":[state.position_km.x,state.position_km.y,state.position_km.z],
                "teme_km_s":[state.velocity_km_s.x,state.velocity_km_s.y,state.velocity_km_s.z],
                "source":if external{"host"}else{"legacyExponential"},"eop":forces.policy,"rotation":rotation.model()},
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
    fn relative_drag_in_si_at_rest_and_in_motion() {
        let c = HpopConfig { area_m2: 20., mass_kg: 1000., drag_cd: 2., ..Default::default() };
        let v = Vec3::new(3., 4., 0.);
        let zero = Vec3::new(0., 0., 0.);
        // 5,000 m/s gives 0.001 N in this synthetic example, or 1e-6 m/s².
        let a = drag_itrf(v, 2e-12, &c).unwrap();
        assert!((a - Vec3::new(-6e-10, -8e-10, 0.)).norm() < 1e-23);
        assert_eq!(drag_itrf(zero, 2e-12, &c).unwrap(), zero);
        assert_eq!(drag_itrf(v, 0., &c).unwrap(), zero);
        for density in [-1., f64::NAN, f64::INFINITY, f64::MAX] {
            assert!(drag_itrf(v, density, &c).is_err());
        }
    }
}
