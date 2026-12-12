//! Sensor field-of-view geometry.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::not_formalizable;
use super::public_spec;

/// Simple conic field-of-view test. Both vectors are normalized before the angle comparison.
pub fn conic_fov(boresight: [f64; 3], target: [f64; 3], half_angle_rad: f64) -> Option<bool> {
    stkcraft_trace::function(
        "mathlib::formulas::sensor::conic_fov",
        || stkcraft_trace::json!({"boresight": boresight, "target": target, "half_angle_rad": stkcraft_trace::number(half_angle_rad)}),
        || {
            if !boresight.iter().chain(target.iter()).all(|value| value.is_finite())
                || !half_angle_rad.is_finite()
                || !(0.0..=std::f64::consts::PI).contains(&half_angle_rad)
            {
                return None;
            }
            let boresight_norm = boresight.iter().map(|value| value * value).sum::<f64>().sqrt();
            let target_norm = target.iter().map(|value| value * value).sum::<f64>().sqrt();
            if boresight_norm < 1.0e-15 || target_norm < 1.0e-15 {
                return None;
            }
            let dot = (boresight[0] * target[0] + boresight[1] * target[1] + boresight[2] * target[2]) / (boresight_norm * target_norm);
            let angle = dot.clamp(-1.0, 1.0).acos();
            Some(angle <= half_angle_rad + 1.0e-12)
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// Sensor entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::sensor::specs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![
            public_spec(
                "sensor.fov.conic",
                "Simple conic field-of-view test",
                Domain::Sensor,
                "inside iff \\arccos\\!\\left(\\hat{b} \\cdot \\hat{u}\\right) \\le \\theta_{1/2}",
                Source::new(
                    SourceKind::Derived,
                    "Independent derivation from the cone half-angle definition; boresight and target directions from the owning object's frame",
                ),
                &["b", "u", "theta"],
                &[("boresight", "unit vector"), ("target", "unit vector"), ("half_angle", "rad")],
                &[("inside", "bool")],
                "formulas::sensor",
                "conic_fov",
                &["crate:stkcraft-scenario", "command:access.compute"],
                "sensor.fov.conic.unit",
            )
            .with_proof_status(not_formalizable()),
        ]
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"count":value.len()})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cone_boundary_and_invalid_vectors() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::sensor::cone_boundary_and_invalid_vectors", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(conic_fov([0.0, 0.0, 1.0], [0.0, 0.0, 2.0], 0.1), Some(true));
            assert_eq!(conic_fov([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 1.0), Some(false));
            let angle = std::f64::consts::FRAC_PI_4;
            assert_eq!(conic_fov([0.0, 0.0, 1.0], [angle.sin(), 0.0, angle.cos()], angle), Some(true));
            assert!(conic_fov([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.1).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
