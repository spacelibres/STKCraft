//! One physical hierarchy for navigation. Positions use geocentric ICRF kilometres.
//! Natural-body states require a documented analytic model or a loaded ephemeris.

use stkcraft_math::Vec3;
use stkcraft_time::Epoch;

use crate::{BodyCatalog, BodyError, BodySpec, Origin};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Galaxy,
    System,
    Star,
    Planet,
    DwarfPlanet,
    Moon,
}

#[derive(Clone, Debug)]
pub struct UniverseNode {
    pub id: &'static str,
    pub parent: Option<&'static str>,
    pub kind: NodeKind,
    pub body: Option<&'static BodySpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateQuality {
    Analytic,
    Kernel,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub position_km: Vec3,
    pub quality: StateQuality,
}

pub fn nodes() -> Vec<UniverseNode> {
    ["milky-way", "solar-system"].into_iter().filter_map(node).chain(BodyCatalog::all().iter().filter_map(|body| node(body.id))).collect()
}

pub fn node(id: &str) -> Option<UniverseNode> {
    match id {
        "milky-way" => Some(UniverseNode { id: "milky-way", parent: None, kind: NodeKind::Galaxy, body: None }),
        "solar-system" => Some(UniverseNode { id: "solar-system", parent: Some("milky-way"), kind: NodeKind::System, body: None }),
        _ => {
            let body = BodyCatalog::get(id)?;
            let kind = if body.id == "sun" {
                NodeKind::Star
            } else if body.is_planet() {
                NodeKind::Planet
            } else if body.is_dwarf_planet() {
                NodeKind::DwarfPlanet
            } else {
                NodeKind::Moon
            };
            Some(UniverseNode { id: body.id, parent: body.parent.or(Some("solar-system")), kind, body: Some(body) })
        }
    }
}

/// Positions for physical catalog nodes only. Structural hierarchy nodes carry no
/// fabricated physical location. Missing natural-body data is reported as unavailable.
pub fn position(id: &str, time: Epoch) -> Result<Position, BodyError> {
    let result = position_at_depth(id, time);
    stkcraft_trace::function_result("ephem::universe::position", || {
        stkcraft_trace::json!({
            // Only catalog ids are recorded; an unknown id is reported as null.
            "input": {"body": BodyCatalog::get(id).map(|body| body.id), "epoch_tai": time.parts().ok(), "time_scale": "TAI"},
            "output": {"position_icrf_km": result.as_ref().ok().map(|p| [p.position_km.x, p.position_km.y, p.position_km.z])},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

fn position_at_depth(id: &str, time: Epoch) -> Result<Position, BodyError> {
    let body = BodyCatalog::get(id).ok_or(BodyError::Unavailable("node has no physical ephemeris"))?;
    if let Some(typed) = body.body_id().filter(|typed| typed.ephem_body().is_some()) {
        return typed.state(Origin::Geocentric, time).map(|state| Position { position_km: state.position_icrf_km, quality: StateQuality::Analytic });
    }
    Err(BodyError::Unavailable("no sourced analytic ephemeris for this body; load an SPK kernel"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BodyId;

    #[test]
    fn unbacked_natural_satellite_has_no_fabricated_position() {
        for id in ["titan", "phoebe", "phobos", "pluto"] {
            assert!(position(id, Epoch::default()).is_err(), "{id} has no loaded ephemeris");
        }
    }

    #[test]
    fn complete_tree_has_one_root_and_all_bodies_once() {
        let tree = nodes();
        assert_eq!(tree.len(), 166);
        assert_eq!(tree.iter().filter(|node| node.parent.is_none()).count(), 1);
        assert_eq!(node("sun").unwrap().parent, Some("solar-system"));
        assert_eq!(node("earth").unwrap().parent, Some("sun"));
        assert_eq!(node("moon").unwrap().parent, Some("earth"));
        assert_eq!(node("phoebe").unwrap().parent, Some("saturn"));
        for entry in tree {
            let mut cursor = Some(entry.id);
            let mut depth = 0;
            while let Some(id) = cursor {
                depth += 1;
                assert!(depth < 16, "cyclic hierarchy");
                cursor = node(id).unwrap().parent;
            }
        }
    }

    #[test]
    fn source_quality_and_host_relative_distances_are_honest() {
        let time = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let moon = position("moon", time).unwrap();
        assert_eq!(moon.quality, StateQuality::Analytic);
        assert_eq!(moon.position_km, BodyId::Moon.state(Origin::Geocentric, time).unwrap().position_icrf_km);
        assert!(position("phobos", time).is_err());
        assert!(position("pluto", time).is_err());
        assert!(position("sinope", time).is_err());
        assert!(position("solar-system", time).is_err());
        assert!(position("milky-way", time).is_err());
        assert!(position("earth", Epoch::from_tai_nanoseconds(i128::MAX)).is_err());
        assert!(position("pluto", Epoch::from_tai_nanoseconds(i128::MIN)).is_err());
        // Visualization approximations never become valid mission ephemerides.
        assert!(BodyId::Phobos.state(Origin::Geocentric, time).is_err());
    }
}
