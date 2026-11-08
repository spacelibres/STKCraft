//! Sensor field-of-view geometry.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::not_formalizable;
use super::planned_spec;

/// Sensor entries (all planned).
pub fn specs() -> Vec<FormulaSpec> {
    vec![
        planned_spec(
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
}
