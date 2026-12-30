//! Object-level scientific inputs shared by the generated catalog and agent skills.
//! The executable schema for each operation remains in the command registry.
//! Inactive entries describe planned concepts without authorizing calls.

use crate::model::{Constraint, DocRef, FormulaRef, ObjectDefinition, ObjectStatus, Property};

fn docs(title: &str, path: &str) -> DocRef {
    DocRef::new(title, path)
}

/// Both roles are discoverable here. Only a satellite can define orbital axes.
pub const RELATIVE_ENDPOINTS: [&str; 4] = ["Satellite", "Facility", "Target", "Sensor"];

/// The fixed 12 V0.1.0 object definitions, in catalog order.
pub fn default_objects() -> Vec<ObjectDefinition> {
    let mut objects = vec![
        ObjectDefinition::new("Scenario", "Scenario", ObjectStatus::Available)
            .with_properties([
                Property::new("name", "string", "Scenario name"),
                Property::new("centralBody", "string", "Central body for the scenario"),
                Property::new("epoch", "time", "Scenario epoch. Use explicit UTC or TAI and preserve nanoseconds"),
                Property::new("startMinutes", "duration", "Signed TAI offset from the resulting epoch").with_unit("min"),
                Property::new("stopMinutes", "duration", "Signed TAI offset from the resulting epoch").with_unit("min"),
                Property::new("lengthUnit", "enum", "Display length in km, mi or nmi"),
                Property::new("timeFormat", "enum", "Display clock format"),
                Property::new("rotationModel", "enum", "Earth-fixed rotation selected by eop.load with pinned daily inputs"),
            ])
            .with_constraints([
                Constraint::new("ordered", ["startMinutes", "stopMinutes"], "Use the same time representation for both ends. A start can also be paired with duration."),
                Constraint::new("source", ["rotationModel"], "CIO requires the pinned IERS series and daily EOP. A display frame does not change the orbital source."),
            ])
            .with_formulas([
                FormulaRef::new("access.interval.accumulate", "timeline totals"),
                FormulaRef::new("time.scale.tai", "time"),
                FormulaRef::new("frames.precession.iau2006", "frames"),
                FormulaRef::new("frames.precession.angles", "P03 with TT seconds"),
                FormulaRef::new("frames.obliquity.iau2006", "mean obliquity with TT centuries"),
                FormulaRef::new("frames.equinoxes.principal", "classical projection without complementary terms"),
                FormulaRef::new("frames.bias.j2000", "ICRF to mean J2000 axes"),
                FormulaRef::new("frames.cio.iers2010", "frames"),
            ])
            .with_docs([docs("架构", "docs/architecture.md"), docs("对标评估", "docs/target-app-parity.md")]),
        ObjectDefinition::new("Satellite", "Satellite", ObjectStatus::Available)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("name", "string", "Satellite name for object.create.satellite").required(),
                Property::new("body", "string", "Dynamical owner for creation. An imported OEM declares its own center").required(),
                Property::new("orbit", "object", "Osculating ICRF elements with epochTai, dynamicalConvention, distances in km and angles in degrees"),
                Property::new("tle", "array", "Earth TLE line pair. Alternatively use line1 and line2"),
                Property::new("spkTarget", "integer", "NAIF target identifier with verified kernel coverage"),
                Property::new("propagator", "enum", "TLE only. SGP4, TwoBody, J2, J4 or HPOP"),
                Property::new("massKg", "mass", "HPOP spacecraft mass").with_unit("kg"),
                Property::new("areaM2", "area", "HPOP cross section").with_unit("m²"),
                Property::new("stepSeconds", "duration", "HPOP integration step").with_unit("s"),
                Property::new("sha256", "string", "OEM input identity for object.import.oem"),
                Property::new("missingInterpolation", "object", "Explicit OEM fallback for segments with neither method nor degree"),
            ])
            .with_constraints([
                Constraint::new("oneOf", ["orbit", "tle", "spkTarget"], "Create with one orbit source. OEM import is a separate method and requires coverage."),
                Constraint::new("owner", ["tle", "body"], "TLE and the satellite subpoint query require Earth."),
                Constraint::new("dependency", ["propagator", "massKg", "areaM2", "stepSeconds"], "HPOP parameters apply only to that model."),
            ])
            .with_formulas([
                FormulaRef::new("frames.geodetic.inverse", "WGS84 subpoint or access terminal on the regular normal branch"),
                FormulaRef::new("access.visibility.lineOfSight", "access"),
                FormulaRef::new("access.range.rate", "access"),
                FormulaRef::new("access.aer.localHorizontal", "instantaneous local elevation"),
                FormulaRef::new("frames.geodetic.motion", "frames"),
                FormulaRef::new("orbit.sgp4.initl", "WGS-72 INITL for both SGP4 branches, proof covers only denominator positivity"),
                FormulaRef::new("orbit.twobody.mean", "true anomaly at classical element epoch"),
                FormulaRef::new("orbit.twobody.kepler", "elliptic solve, excludes SGP4 and SDP4"),
                FormulaRef::new("orbit.twobody.elements", "classical elements, TwoBody and secular positions, HPOP initial state"),
                FormulaRef::new("frames.rotation.perifocal", "orbital plane to element reference axes"),
                FormulaRef::new("orbit.j2.secular", "J2 drift in J2 and truncated J4 propagation"),
                FormulaRef::new("orbit.forces.j2j4", "HPOP degree 2 only, central gravity and J2"),
            ])
            .with_docs([docs("架构", "docs/architecture.md"), docs("公式库", "docs/mathlib.md")]),
        ObjectDefinition::new("Facility", "Facility", ObjectStatus::Available)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("name", "string", "Object name").required(),
                Property::new("body", "string", "Owner of the reference ellipsoid").required(),
                Property::new("lat", "angle", "Geodetic latitude on the owner ellipsoid").with_unit("deg").required(),
                Property::new("lon", "angle", "Longitude on the owner ellipsoid").with_unit("deg").required(),
                Property::new("height", "length", "Ellipsoidal height, including on WGS84 for Earth").with_unit("km").required(),
                Property::new("elevationMaskDeg", "angle", "Site elevation limit applied at either access endpoint").with_unit("deg"),
            ])
            .with_constraints([
                Constraint::new("range", ["lat"], "Finite, −90 to 90 deg inclusive"),
                Constraint::new("range", ["lon"], "Finite, −180 to 180 deg inclusive"),
                Constraint::new("range", ["height"], "Finite, −1 to 100000 km inclusive"),
            ])
            .with_formulas([
                FormulaRef::new("frames.geodetic.wgs84", "Earth site to ITRF for state queries"),
                FormulaRef::new("frames.geodetic.spheroid", "Site or mount in owner-fixed axes using the supplied radii"),
                FormulaRef::new("frames.geodetic.inverse", "Earth site kinematics and LLA only"),
                FormulaRef::new("frames.geodetic.motion", "Earth site kinematics and LLA only"),
                FormulaRef::new("access.visibility.lineOfSight", "access"),
                FormulaRef::new("access.range.rate", "access"),
                FormulaRef::new("access.aer.localHorizontal", "access"),
                FormulaRef::new("access.aer.localRates", "access"),
            ])
            .with_docs([docs("架构", "docs/architecture.md")]),
        ObjectDefinition::new("Target", "Target", ObjectStatus::Available)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("name", "string", "Object name").required(),
                Property::new("body", "string", "Owner of the reference ellipsoid").required(),
                Property::new("lat", "angle", "Geodetic latitude on the owner ellipsoid").with_unit("deg").required(),
                Property::new("lon", "angle", "Longitude on the owner ellipsoid").with_unit("deg").required(),
                Property::new("height", "length", "Ellipsoidal height, including on WGS84 for Earth").with_unit("km").required(),
                Property::new("elevationMaskDeg", "angle", "Site elevation limit applied at either access endpoint").with_unit("deg"),
            ])
            .with_constraints([
                Constraint::new("range", ["lat"], "Finite, −90 to 90 deg inclusive"),
                Constraint::new("range", ["lon"], "Finite, −180 to 180 deg inclusive"),
                Constraint::new("range", ["height"], "Finite, −1 to 100000 km inclusive"),
            ])
            .with_formulas([
                FormulaRef::new("frames.geodetic.wgs84", "Earth site to ITRF for state queries"),
                FormulaRef::new("frames.geodetic.spheroid", "Site or mount in owner-fixed axes using the supplied radii"),
                FormulaRef::new("frames.geodetic.inverse", "Earth site kinematics and LLA only"),
                FormulaRef::new("frames.geodetic.motion", "Earth site kinematics and LLA only"),
                FormulaRef::new("access.visibility.lineOfSight", "access"),
                FormulaRef::new("access.range.rate", "access"),
                FormulaRef::new("access.aer.localHorizontal", "access"),
                FormulaRef::new("access.aer.localRates", "access"),
            ])
            .with_docs([docs("架构", "docs/architecture.md")]),
        ObjectDefinition::new("AreaTarget", "Area Target", ObjectStatus::Planned)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("boundary", "array", "Polygon boundary vertices").required(),
                Property::new("heightMode", "enum", "Height mode: ellipsoid/terrain"),
            ])
            .with_constraints([Constraint::new("planned", ["boundary"], "Polygon creation and computation are not available")])
            .with_formulas([FormulaRef::new("frames.geodetic.wgs84", "frames")])
            .with_docs([docs("架构", "docs/architecture.md")]),
        ObjectDefinition::new("Sensor", "Sensor", ObjectStatus::Available)
            .with_parents(["Satellite", "Facility"])
            .with_properties([
                Property::new("name", "string", "Sensor name").required(),
                Property::new("parent", "string", "Mount on a satellite or facility and inherit its state").required(),
                Property::new("fovType", "enum", "Cone or rectangular field"),
                Property::new("halfAngleDeg", "angle", "Cone half angle").with_unit("deg"),
                Property::new("halfWidthDeg", "angle", "Rectangular half width").with_unit("deg"),
                Property::new("halfHeightDeg", "angle", "Rectangular half height").with_unit("deg"),
                Property::new("boresight", "enum", "fixed, tracking, nadirEci or nadirEcf"),
                Property::new("azDeg", "angle", "Fixed pointing azimuth").with_unit("deg"),
                Property::new("elDeg", "angle", "Fixed pointing elevation").with_unit("deg"),
                Property::new("target", "string", "Tracked object distinct from the mount"),
            ])
            .with_constraints([
                Constraint::new("dependency", ["fovType", "halfAngleDeg", "halfWidthDeg", "halfHeightDeg"], "Supply the cone angle or both rectangular half angles for the chosen field."),
                Constraint::new("dependency", ["boresight", "parent", "target"], "Fixed uses azimuth and elevation. Tracking needs a target. Geocentric nadir needs an Earth satellite and transverse ICRF or ECEF velocity."),
            ])
            .with_formulas([
                FormulaRef::new("frames.geodetic.wgs84", "Earth facility mount to ITRF"),
                FormulaRef::new("frames.geodetic.spheroid", "Site or mount in owner-fixed axes using the supplied radii"),
                FormulaRef::new("frames.geodetic.inverse", "Earth mount kinematics and LLA"),
                FormulaRef::new("frames.geodetic.motion", "Earth mount kinematics and LLA"),
                FormulaRef::new("sensor.fov.conic", "sensor"),
                FormulaRef::new("sensor.fov.rectangular", "sensor"),
                FormulaRef::new("sensor.pointing.nadir", "sensor"),
                FormulaRef::new("access.visibility.lineOfSight", "access"),
                FormulaRef::new("access.range.rate", "access"),
                FormulaRef::new("access.aer.localHorizontal", "access"),
                FormulaRef::new("access.aer.localRates", "access"),
            ])
            .with_docs([docs("架构", "docs/architecture.md"), docs("公式库", "docs/mathlib.md")]),
        ObjectDefinition::new("Constellation", "Constellation", ObjectStatus::Available)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("name", "string", "Unique constellation name").required(),
                Property::new("memberIds", "array", "Ordered distinct project object IDs. Include child sensors explicitly.").required(),
            ])
            .with_formulas([
                FormulaRef::new("access.event.bracket", "detected member crossings"),
                FormulaRef::new("access.interval.accumulate", "simultaneous distinct members"),
            ])
            .with_docs([docs("架构", "docs/architecture.md"), docs("公式库", "docs/mathlib.md")]),
        ObjectDefinition::new("Chain", "Chain", ObjectStatus::Available)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("name","string","Unique chain name").required(),
                Property::new("definition","object","Physical startId, endId and 1–8 directed connections. Each link requires filters.los=true. No cycles or unused links.").required()
            ])
            .with_formulas([
                FormulaRef::new("access.visibility.lineOfSight","connection visibility"),
                FormulaRef::new("access.event.bracket","detected connection events"),
                FormulaRef::new("access.interval.accumulate","simultaneous legs within a strand and union across strands"),
            ])
            .with_docs([docs("架构", "docs/architecture.md"),docs("公式库","docs/mathlib.md")]),
        ObjectDefinition::new("Access", "Access", ObjectStatus::Available)
            .with_properties([
                Property::new("from", "string", "Source object name").required(),
                Property::new("to", "string", "Destination object name").required(),
                Property::new("startMinutes", "duration", "Start relative to the scenario epoch on TAI").with_unit("min"),
                Property::new("stopMinutes", "duration", "Stop relative to the scenario epoch on TAI").with_unit("min"),
                Property::new("stepSeconds", "duration", "Event sampling step").with_unit("s"),
                Property::new("toleranceSeconds", "duration", "Refinement tolerance for detected transitions").with_unit("s"),
                Property::new("searchMode", "enum", "Adaptive or fixed search"),
                Property::new("constraints", "array", "Additional geometric limits. Range is in km and positive range rate in km/s means receding"),
            ])
            .with_constraints([
                Constraint::new("ordered", ["startMinutes", "stopMinutes"], "Use an ordered TAI interval within valid input coverage."),
                Constraint::new("dependency", ["from", "to", "constraints"], "Both site masks and sensor fields apply. Additional elevation and pointing limits apply at the source."),
                Constraint::new("search", ["stepSeconds", "toleranceSeconds"], "Refinement does not guarantee detection of short events between samples."),
            ])
            .with_formulas([
                FormulaRef::new("access.visibility.lineOfSight", "access"),
                FormulaRef::new("access.range.rate", "access"),
                FormulaRef::new("access.event.bracket", "detected crossings"),
                FormulaRef::new("access.window.duration", "computed windows"),
                FormulaRef::new("access.interval.accumulate", "access and timeline totals"),
                FormulaRef::new("frames.geodetic.inverse", "satellite terminal"),
                FormulaRef::new("sensor.fov.conic", "sensor or explicit aperture"),
                FormulaRef::new("sensor.fov.rectangular", "sensor or explicit aperture"),
                FormulaRef::new("sensor.pointing.nadir", "nadir sensor only"),
                FormulaRef::new("time.leap.taiMinusUtc", "time"),
                FormulaRef::new("access.aer.localHorizontal", "access"),
                FormulaRef::new("access.aer.localRates", "access"),
            ])
            .with_docs([docs("架构", "docs/architecture.md"), docs("公式库", "docs/mathlib.md")]),
        ObjectDefinition::new("Coverage", "Coverage", ObjectStatus::Placeholder)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("areaOfInterest", "object", "Coverage area"),
                Property::new("gridStepDeg", "angle", "Grid step").with_unit("deg"),
            ])
            .with_docs([docs("路线图", "docs/roadmap.md")]),
        ObjectDefinition::new("Planet", "Planet", ObjectStatus::Placeholder)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("body", "enum", "Central body or planet name").required(),
                Property::new("displayScale", "number", "Display scale factor"),
            ])
            .with_formulas([FormulaRef::new("time.scale.tai", "time")])
            .with_docs([docs("架构", "docs/architecture.md")]),
        ObjectDefinition::new("Star", "Star", ObjectStatus::Placeholder)
            .with_parents(["Scenario"])
            .with_properties([
                Property::new("rightAscensionDeg", "angle", "Right ascension").with_unit("deg"),
                Property::new("declinationDeg", "angle", "Declination").with_unit("deg"),
                Property::new("magnitude", "number", "Visual magnitude"),
            ])
            .with_docs([docs("架构", "docs/architecture.md")]),
    ];
    for object in &mut objects {
        if RELATIVE_ENDPOINTS.contains(&object.object_type.as_str()) {
            object.formulas.extend([
                FormulaRef::new("frames.rotation.orbital", "object.relative with a satellite primary"),
                FormulaRef::new("num.difference.sampled", "sampled rotating rates"),
            ]);
        }
    }
    stkcraft_trace::function_result("knowledge::objects::default_objects", || {
        serde_json::json!({
            "input":{"catalog":"builtin"},"output":{"objects":objects.len(),"formula_refs":objects.iter().map(|o|o.formulas.len()).sum::<usize>()}
        })
    });
    objects
}

#[cfg(test)]
mod tests {
    #[test]
    fn orbital_formula_references_follow_the_relative_endpoint_list() {
        for obj in super::default_objects() {
            let expected = usize::from(super::RELATIVE_ENDPOINTS.contains(&obj.object_type.as_str()));
            for id in ["frames.rotation.orbital", "num.difference.sampled"] {
                assert_eq!(obj.formulas.iter().filter(|f| f.id == id).count(), expected);
            }
        }
    }
}
