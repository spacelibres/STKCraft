//! One physical hierarchy for navigation. Positions use geocentric ICRF kilometres.
//! Natural-body states require a documented analytic model or a loaded ephemeris.

use stkcraft_math::Vec3;
use stkcraft_time::TaiSeconds;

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
    let __trace = stkcraft_trace::begin("ephem::universe::nodes", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<UniverseNode> =
        (|| ["milky-way", "solar-system"].into_iter().filter_map(node).chain(BodyCatalog::all().iter().filter_map(|body| node(body.id))).collect())();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"nodes":value.len()})
    });
    __result
}

pub fn node(id: &str) -> Option<UniverseNode> {
    let __trace = stkcraft_trace::begin("ephem::universe::node", || serde_json::json!({"id_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match id {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some(v) => serde_json::json!({"present":true,"id":v.id,"parent":v.parent,"kind":format!("{:?}",v.kind)}),
            None => serde_json::json!({"present":false}),
        }
    });
    __result
}

/// Positions for physical catalog nodes only. Structural hierarchy nodes carry no
/// fabricated physical location. Missing natural-body data is reported as unavailable.
pub fn position(id: &str, time: TaiSeconds) -> Result<Position, BodyError> {
    let __trace =
        stkcraft_trace::begin("ephem::universe::position", || serde_json::json!({"id_redacted":true,"tai_seconds":stkcraft_trace::number(time.0)}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if !time.0.is_finite() {
            return Err(BodyError::NonFinite);
        }
        position_at_depth(id, time)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                serde_json::json!({"status":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"quality":format!("{:?}",v.quality)})
            }
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn position_at_depth(id: &str, time: TaiSeconds) -> Result<Position, BodyError> {
    let __trace = stkcraft_trace::begin(
        "ephem::universe::position_at_depth",
        || serde_json::json!({"id_redacted":true,"tai_seconds":stkcraft_trace::number(time.0)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let body = BodyCatalog::get(id).ok_or(BodyError::Unavailable("node has no physical ephemeris"))?;
        if let Some(typed) = body.body_id().filter(|typed| typed.ephem_body().is_some()) {
            return typed
                .state(Origin::Geocentric, time)
                .map(|state| Position { position_km: state.position_icrf_km, quality: StateQuality::Analytic });
        }
        Err(BodyError::Unavailable("no sourced analytic ephemeris for this body; load an SPK kernel"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                serde_json::json!({"status":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"quality":format!("{:?}",v.quality)})
            }
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BodyId;

    #[test]
    fn unbacked_natural_satellite_has_no_fabricated_position() {
        let __trace =
            stkcraft_trace::begin(
                "crates::ephem::src::universe::unbacked_natural_satellite_has_no_fabricated_position",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for id in ["titan", "phoebe", "phobos", "pluto"] {
                assert!(position(id, TaiSeconds(0.0)).is_err(), "{id} has no loaded ephemeris");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn complete_tree_has_one_root_and_all_bodies_once() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::universe::complete_tree_has_one_root_and_all_bodies_once", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn source_quality_and_host_relative_distances_are_honest() {
        let __trace =
            stkcraft_trace::begin(
                "crates::ephem::src::universe::source_quality_and_host_relative_distances_are_honest",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let time = TaiSeconds(800_000_000.0);
            let moon = position("moon", time).unwrap();
            assert_eq!(moon.quality, StateQuality::Analytic);
            assert_eq!(moon.position_km, BodyId::Moon.state(Origin::Geocentric, time).unwrap().position_icrf_km);
            assert!(position("phobos", time).is_err());
            assert!(position("pluto", time).is_err());
            assert!(position("sinope", time).is_err());
            assert!(position("solar-system", time).is_err());
            assert!(position("milky-way", time).is_err());
            assert!(position("earth", TaiSeconds(f64::NAN)).is_err());
            assert!(position("pluto", TaiSeconds(f64::MAX)).is_err());
            // Visualization approximations never become valid mission ephemerides.
            assert!(BodyId::Phobos.state(Origin::Geocentric, time).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
