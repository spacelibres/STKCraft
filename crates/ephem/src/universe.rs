//! One physical hierarchy for navigation. Positions use geocentric ICRF kilometres.
//! Catalog circular orbits are explicitly approximate, never mission ephemerides.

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
    Approximate,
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
/// fabricated physical location. Analytic states take precedence over circular orbits.
pub fn position(id: &str, time: TaiSeconds) -> Result<Position, BodyError> {
    if !time.0.is_finite() {
        return Err(BodyError::NonFinite);
    }
    position_at_depth(id, time, 0)
}

fn position_at_depth(id: &str, time: TaiSeconds, depth: usize) -> Result<Position, BodyError> {
    // Prevent a corrupt or future cyclic catalog from exhausting the call stack.
    if depth >= 16 {
        return Err(BodyError::Unavailable("catalog hierarchy exceeds depth limit"));
    }
    let body = BodyCatalog::get(id).ok_or(BodyError::Unavailable("node has no physical ephemeris"))?;
    if let Some(typed) = body.body_id().filter(|typed| typed.ephem_body().is_some()) {
        return typed.state(Origin::Geocentric, time).map(|state| Position { position_km: state.position_icrf_km, quality: StateQuality::Analytic });
    }
    let orbit = body.orbit.ok_or(BodyError::Unavailable("body has no ephemeris"))?;
    if !orbit.semi_major_km.is_finite() || orbit.semi_major_km <= 0.0 || !orbit.period_days.is_finite() || orbit.period_days <= 0.0 {
        return Err(BodyError::Unavailable("invalid catalog orbit"));
    }
    let parent = body.parent.ok_or(BodyError::Unavailable("orbit has no host"))?;
    let host = position_at_depth(parent, time, depth + 1)?;
    let phase = orbit.phase_rad + std::f64::consts::TAU * (time.0 / 86_400.0) / orbit.period_days;
    let (sin_i, cos_i) = orbit.inclination_rad.sin_cos();
    let relative = Vec3::new(orbit.semi_major_km * phase.cos(), orbit.semi_major_km * phase.sin() * cos_i, orbit.semi_major_km * phase.sin() * sin_i);
    let position_km = host.position_km + relative;
    if !position_km.x.is_finite() || !position_km.y.is_finite() || !position_km.z.is_finite() {
        return Err(BodyError::OutOfRange);
    }
    Ok(Position { position_km, quality: StateQuality::Approximate })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BodyId;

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
        let time = TaiSeconds(800_000_000.0);
        let moon = position("moon", time).unwrap();
        assert_eq!(moon.quality, StateQuality::Analytic);
        assert_eq!(moon.position_km, BodyId::Moon.state(Origin::Geocentric, time).unwrap().position_icrf_km);
        let phobos = position("phobos", time).unwrap();
        let mars = position("mars", time).unwrap();
        assert_eq!(phobos.quality, StateQuality::Approximate);
        assert!(((phobos.position_km - mars.position_km).norm() - 9_376.0).abs() < 1e-6);
        assert_eq!(position("pluto", time).unwrap().quality, StateQuality::Approximate);
        assert!(position("sinope", time).is_err());
        assert!(position("solar-system", time).is_err());
        assert!(position("milky-way", time).is_err());
        assert!(position("earth", TaiSeconds(f64::NAN)).is_err());
        assert!(position("pluto", TaiSeconds(f64::MAX)).is_err());
        // Visualization approximations never become valid mission ephemerides.
        assert!(BodyId::Phobos.state(Origin::Geocentric, time).is_err());
    }
}
