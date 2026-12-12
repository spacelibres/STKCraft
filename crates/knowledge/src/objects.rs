//! The 12 V0.1.0 object definitions that seed the skill projection.
//!
//! This file is the hand-maintained source of truth for the skeleton: object type, display name,
//! capability status, parents, properties, constraints, related formulas and doc links. The real
//! generator (`cargo xtask skills`) will project these from the object schema; until then this is the
//! reviewed baseline that the tests and the pack generator use. `planned` and `placeholder` objects
//! deliberately have no mutating commands: AI must not suggest creating them.

use crate::model::{Constraint, DocRef, FormulaRef, ObjectDefinition, ObjectStatus, Property};

fn docs(title: &str, path: &str) -> DocRef {
    let __trace = stkcraft_trace::begin("knowledge::objects::docs", || serde_json::json!({"title_redacted":true,"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| DocRef::new(title, path))();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"content_redacted":true})
    });
    __result
}

/// The fixed 12 V0.1.0 object definitions, in catalog order.
pub fn default_objects() -> Vec<ObjectDefinition> {
    let __trace = stkcraft_trace::begin("knowledge::objects::default_objects", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![
            ObjectDefinition::new("Scenario", "Scenario", ObjectStatus::Available)
                .with_properties([
                    Property::new("name", "string", "Scenario name").required(),
                    Property::new("centralBody", "string", "Central body name"),
                    Property::new("epoch", "time", "Scenario epoch"),
                    Property::new("timeStart", "time", "Analysis start time").with_unit("s"),
                    Property::new("timeStop", "time", "Analysis stop time").with_unit("s"),
                    Property::new("step", "duration", "Animation and sampling step").with_unit("s"),
                    Property::new("units", "enum", "Display unit system"),
                ])
                .with_constraints([Constraint::new("ordered", ["timeStart", "timeStop"], "Start must not be after stop")])
                .with_formulas([FormulaRef::new("time.scale.tai", "time"), FormulaRef::new("frames.precession.iau2006", "frames")])
                .with_docs([docs("架构", "docs/architecture.md"), docs("对标评估", "docs/target-app-parity.md")]),
            ObjectDefinition::new("Satellite", "Satellite", ObjectStatus::Available)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("orbit", "object", "Orbit representation").required(),
                    Property::new("propagator", "enum", "Propagator: TwoBody/J2/J4/SGP4/HPOP"),
                    Property::new("attitude", "object", "Attitude representation"),
                    Property::new("mass", "mass", "Spacecraft mass").with_unit("kg"),
                ])
                .with_constraints([Constraint::new("oneOf", ["orbit.classical", "orbit.cartesian", "orbit.tle"], "Exactly one orbit representation")])
                .with_formulas([
                    FormulaRef::new("orbit.sgp4.initl", "propagator"),
                    FormulaRef::new("orbit.twobody.kepler", "propagator"),
                    FormulaRef::new("orbit.j2.secular", "propagator"),
                    FormulaRef::new("orbit.forces.j2j4", "propagator"),
                ])
                .with_docs([docs("架构", "docs/architecture.md"), docs("公式库", "docs/mathlib.md")]),
            ObjectDefinition::new("Facility", "Facility", ObjectStatus::Available)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("name", "string", "Facility name").required(),
                    Property::new("latitude", "angle", "WGS84 geodetic latitude").with_unit("deg").required(),
                    Property::new("longitude", "angle", "WGS84 geodetic longitude").with_unit("deg").required(),
                    Property::new("height", "length", "Height above the ellipsoid").with_unit("km"),
                ])
                .with_constraints([
                    Constraint::new("range", ["latitude"], "Latitude in [-90, 90] deg"),
                    Constraint::new("range", ["longitude"], "Longitude in [-180, 180] deg"),
                ])
                .with_formulas([FormulaRef::new("frames.geodetic.wgs84", "frames"), FormulaRef::new("access.visibility.lineOfSight", "access")])
                .with_docs([docs("架构", "docs/architecture.md")]),
            ObjectDefinition::new("Target", "Target", ObjectStatus::Available)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("name", "string", "Target name").required(),
                    Property::new("latitude", "angle", "Geodetic latitude").with_unit("deg").required(),
                    Property::new("longitude", "angle", "Geodetic longitude").with_unit("deg").required(),
                ])
                .with_formulas([FormulaRef::new("frames.geodetic.wgs84", "frames")])
                .with_docs([docs("架构", "docs/architecture.md")]),
            ObjectDefinition::new("AreaTarget", "Area Target", ObjectStatus::Available)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("boundary", "array", "Polygon boundary vertices").required(),
                    Property::new("heightMode", "enum", "Height mode: ellipsoid/terrain"),
                ])
                .with_constraints([Constraint::new("maxItems", ["boundary"], "Boundary vertex count is capped")])
                .with_formulas([FormulaRef::new("frames.geodetic.wgs84", "frames")])
                .with_docs([docs("架构", "docs/architecture.md")]),
            ObjectDefinition::new("Sensor", "Sensor", ObjectStatus::Available)
                .with_parents(["Satellite", "Facility"])
                .with_properties([
                    Property::new("fovType", "enum", "Field of view: conic/rectangular").required(),
                    Property::new("halfAngleDeg", "angle", "Cone half angle").with_unit("deg"),
                    Property::new("boresightMode", "enum", "Boresight: fixed/tracking"),
                ])
                .with_constraints([Constraint::new("oneOf", ["halfAngleDeg", "rectangularFov"], "FOV parameters depend on fovType")])
                .with_formulas([FormulaRef::new("sensor.fov.conic", "sensor")])
                .with_docs([docs("架构", "docs/architecture.md"), docs("公式库", "docs/mathlib.md")]),
            ObjectDefinition::new("Constellation", "Constellation", ObjectStatus::Planned)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("members", "array", "Satellite member paths").required(),
                    Property::new("includeInCoverage", "bool", "Include the constellation in coverage"),
                ])
                .with_docs([docs("路线图", "docs/roadmap.md")]),
            ObjectDefinition::new("Chain", "Chain", ObjectStatus::Planned)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("nodes", "array", "Ordered chain nodes").required(),
                    Property::new("chainType", "enum", "Chain type"),
                ])
                .with_formulas([FormulaRef::new("access.visibility.lineOfSight", "access")])
                .with_docs([docs("路线图", "docs/roadmap.md")]),
            ObjectDefinition::new("Access", "Access", ObjectStatus::Available)
                .with_properties([
                    Property::new("fromObject", "string", "Access source object path").required(),
                    Property::new("toObject", "string", "Access target object path").required(),
                    Property::new("startS", "time", "Access start time").with_unit("s"),
                    Property::new("stopS", "time", "Access stop time").with_unit("s"),
                    Property::new("stepS", "duration", "Sampling step").with_unit("s"),
                ])
                .with_constraints([Constraint::new("ordered", ["startS", "stopS"], "Start must not be after stop")])
                .with_formulas([FormulaRef::new("access.visibility.lineOfSight", "access"), FormulaRef::new("time.leap.taiMinusUtc", "time")])
                .with_docs([docs("架构", "docs/architecture.md"), docs("公式库", "docs/mathlib.md")]),
            ObjectDefinition::new("Coverage", "Coverage", ObjectStatus::Placeholder)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("areaOfInterest", "object", "Coverage area"),
                    Property::new("gridStepDeg", "angle", "Grid step").with_unit("deg"),
                ])
                .with_docs([docs("路线图", "docs/roadmap.md")]),
            ObjectDefinition::new("Planet", "Planet", ObjectStatus::Available)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("body", "enum", "Central body or planet name").required(),
                    Property::new("displayScale", "number", "Display scale factor"),
                ])
                .with_formulas([FormulaRef::new("time.scale.tai", "time")])
                .with_docs([docs("架构", "docs/architecture.md")]),
            ObjectDefinition::new("Star", "Star", ObjectStatus::Available)
                .with_parents(["Scenario"])
                .with_properties([
                    Property::new("rightAscensionDeg", "angle", "Right ascension").with_unit("deg"),
                    Property::new("declinationDeg", "angle", "Declination").with_unit("deg"),
                    Property::new("magnitude", "number", "Visual magnitude"),
                ])
                .with_docs([docs("架构", "docs/architecture.md")]),
        ]
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"count":value.len()})
    });
    __result
}
