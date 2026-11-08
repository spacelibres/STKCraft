//! Access geometry: line-of-sight and interval event geometry.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::not_formalizable;
use super::planned_spec;

/// Access entries (all planned).
pub fn specs() -> Vec<FormulaSpec> {
    vec![planned_spec(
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
}
