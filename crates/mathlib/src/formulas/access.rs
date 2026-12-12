//! Access geometry: line-of-sight and interval event geometry.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::not_formalizable;
use super::public_spec;

/// Line-of-sight visibility of a target from an observer against the WGS84 ellipsoid.
///
/// The segment is scaled to the unit sphere; a root strictly inside (0, 1) means the ellipsoid
/// blocks the path. Endpoints inside the ellipsoid are treated as blocked (no valid line of sight).
pub fn line_of_sight(observer: [f64; 3], target: [f64; 3], a_km: f64, flattening: f64) -> Option<bool> {
    stkcraft_trace::function(
        "mathlib::formulas::access::line_of_sight",
        || stkcraft_trace::json!({"observer": observer, "target": target, "a_km": stkcraft_trace::number(a_km), "flattening": stkcraft_trace::number(flattening)}),
        || {
            if !observer.iter().chain(target.iter()).all(|value| value.is_finite())
                || !a_km.is_finite()
                || !flattening.is_finite()
                || a_km <= 0.0
                || !(0.0..1.0).contains(&flattening)
            {
                return None;
            }
            let b_km = a_km * (1.0 - flattening);
            let start = [observer[0] / a_km, observer[1] / a_km, observer[2] / b_km];
            let end = [target[0] / a_km, target[1] / a_km, target[2] / b_km];
            let direction = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
            let qa = direction.iter().map(|value| value * value).sum::<f64>();
            if qa < 1.0e-30 {
                return None;
            }
            let qb = 2.0 * (start[0] * direction[0] + start[1] * direction[1] + start[2] * direction[2]);
            let qc = start.iter().map(|value| value * value).sum::<f64>() - 1.0;
            if qc < 0.0 || end.iter().map(|value| value * value).sum::<f64>() < 1.0 {
                return Some(false);
            }
            let discriminant = qb * qb - 4.0 * qa * qc;
            if discriminant < 0.0 {
                return Some(true);
            }
            let root = discriminant.sqrt();
            let t1 = (-qb - root) / (2.0 * qa);
            let t2 = (-qb + root) / (2.0 * qa);
            Some(!((1.0e-12..(1.0 - 1.0e-12)).contains(&t1) || (1.0e-12..(1.0 - 1.0e-12)).contains(&t2)))
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// Access entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::access::specs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![public_spec(
        "access.visibility.lineOfSight",
        "Line-of-sight visibility against the central-body ellipsoid",
        Domain::Access,
        "visible iff the segment between observer and target does not intersect the WGS84 ellipsoid",
        Source::new(SourceKind::Derived, "Independent derivation from WGS84 ellipsoid geometry (NIMA TR8350.2) and the line-ellipsoid intersection condition; validated against analytic sphere cases"),
        &["r_obs", "r_tgt", "a", "f"],
        &[("observer", "km"), ("target", "km")],
        &[("visible", "bool")],
        "formulas::access",
        "line_of_sight",
        &["crate:stkcraft-access", "command:access.compute"],
        "access.visibility.lineOfSight.property",
    )
    .with_proof_status(not_formalizable())]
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

    const A: f64 = 6_378.137;
    const F: f64 = 1.0 / 298.257_223_563;

    #[test]
    fn sphere_clear_and_blocked_cases() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::access::sphere_clear_and_blocked_cases", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(line_of_sight([2.0 * A, 0.0, 0.0], [0.0, 2.0 * A, 0.0], A, 0.0), Some(true));
            assert_eq!(line_of_sight([2.0 * A, 0.0, 0.0], [-2.0 * A, 0.0, 0.0], A, 0.0), Some(false));
            assert_eq!(line_of_sight([0.0, 0.0, 0.0], [2.0 * A, 0.0, 0.0], A, 0.0), Some(false));
            assert!(line_of_sight([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], A, F).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
