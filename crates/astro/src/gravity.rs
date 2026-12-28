//! Static EGM96 potential gradient. See Barthelmes, §3, eqs. (14)–(15)
//! https://icgem.gfz.de/docs/GlobalModelsEncyclopedia.pdf and the pinned GFC.
//! The input and result are physical vectors, not rotating-frame derivatives.

use crate::{AstroError, drag::HpopForces};
use stkcraft_frames::{Frame, FrameError};
use stkcraft_math::Vec3;
use stkcraft_modules::propagation::egm96::{COEFFICIENTS, GM_KM3_S2, MODEL_ID, RADIUS_KM, SUBSET_SHA256};
use stkcraft_time::Epoch;

pub(crate) fn egm96_teme(p: Vec3, tai: Epoch, degree: u8, forces: &HpopForces<'_>) -> Result<Vec3, AstroError> {
    let result = (|| {
        let unavailable = |_| AstroError::Propagation("EGM96 Earth orientation unavailable");
        // Resolve once per trial, including rejected steps. A physical force
        // needs the inverse rotation only, without a velocity stencil.
        let eop = (forces.eop_at)(tai).map_err(unavailable)?;
        let fixed = forces.rotation.transform_at(Frame::Teme, Frame::Itrf, p, tai, |_| Ok::<_, FrameError>(eop.clone())).map_err(unavailable)?;
        let a = fixed_acceleration(fixed, degree)?;
        forces.rotation.transform_at(Frame::Itrf, Frame::Teme, a, tai, |_| Ok::<_, FrameError>(eop)).map_err(unavailable)
    })();
    stkcraft_trace::function_result("astro::gravity::egm96_teme", || {
        stkcraft_trace::json!({"input":{"teme_km":[p.x,p.y,p.z],"epoch_tai":tai.parts().ok(),"degree":degree,
            "model":MODEL_ID,"rotation":forces.rotation.model(),"eop":forces.policy},
            "output":{"teme_km_s2":result.as_ref().ok().map(|a|[a.x,a.y,a.z])},"error":result.is_err()})
    });
    result
}

/// Includes the degree-zero term exactly once. Only exterior evaluations
/// outside the reference sphere are supported. Index bounds are intrinsic
/// to the fixed coefficient set and the two supported truncations.
fn fixed_acceleration(p: Vec3, degree: u8) -> Result<Vec3, AstroError> {
    let result = (|| {
        let r = p.norm();
        if !crate::HpopConfig::EGM96_DEGREES.contains(&degree) || !r.is_finite() || r < RADIUS_KM {
            return Err(AstroError::Propagation("invalid EGM96 truncation or exterior radius"));
        }
        let u = p.scale(1. / r);
        // Factor Pbar_nm(sin phi) exp(i m lambda) into
        // A_nm(u.z) * (u.x + i u.y)^m. A is polynomial even on the
        // polar axis. Its derivative here is with respect to u.z.
        let mut a = [[0.; 9]; 9];
        let mut da = [[0.; 9]; 9];
        a[0][0] = 1.;
        a[1][1] = 3_f64.sqrt();
        a[1][0] = a[1][1] * u.z;
        da[1][0] = a[1][1];
        let mut power = [(1., 0.); 9];
        for m in 1..=usize::from(degree) {
            let (re, im) = power[m - 1];
            power[m] = (re * u.x - im * u.y, im * u.x + re * u.y);
        }

        let mut force = u.scale(-1.);
        let mut ratio = RADIUS_KM / r;
        let mut value = 0.;
        let mut gradient = Vec3::ZERO;
        for (n, m, c, s) in COEFFICIENTS {
            if n > degree {
                break;
            }
            let (nf, mf) = (f64::from(n), f64::from(m));
            let (n, m) = (usize::from(n), usize::from(m));
            if m == n {
                a[n][m] = ((2. * nf + 1.) / (2. * nf)).sqrt() * a[n - 1][m - 1];
            } else {
                let denom = (nf - mf) * (nf + mf);
                let alpha = ((2. * nf - 1.) * (2. * nf + 1.) / denom).sqrt();
                let beta = ((2. * nf + 1.) * (nf + mf - 1.) * (nf - mf - 1.) / (denom * (2. * nf - 3.))).sqrt();
                a[n][m] = alpha * u.z * a[n - 1][m] - beta * a[n - 2][m];
                da[n][m] = alpha * (a[n - 1][m] + u.z * da[n - 1][m]) - beta * da[n - 2][m];
            }
            let (re, im) = power[m];
            let term = c * re + s * im;
            value += a[n][m] * term;
            gradient.z += da[n][m] * term;
            if m != 0 {
                let (prev_re, prev_im) = power[m - 1];
                gradient.x += mf * a[n][m] * (c * prev_re + s * prev_im);
                gradient.y += mf * a[n][m] * (s * prev_re - c * prev_im);
            }
            if m == n {
                // Last order of this degree. Project the angular derivative
                // onto the tangent plane and differentiate r^(-n-1).
                ratio *= RADIUS_KM / r;
                let radial = u.dot(gradient) + (nf + 1.) * value;
                force = force + (gradient - u.scale(radial)).scale(ratio);
                value = 0.;
                gradient = Vec3::ZERO;
            }
        }
        Ok(force.scale(GM_KM3_S2 / (r * r)))
    })();
    stkcraft_trace::function_result("astro::gravity::fixed_acceleration", || {
        stkcraft_trace::json!({"input":{"itrf_km":[p.x,p.y,p.z],"degree":degree,"subset_sha256":SUBSET_SHA256},
            "output":{"itrf_km_s2":result.as_ref().ok().map(|a|[a.x,a.y,a.z])},"error":result.is_err()})
    });
    result
}
