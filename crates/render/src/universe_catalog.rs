//! Hierarchical visualization catalog. Catalog positions are not mission-analysis products.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UniverseKind {
    Galaxy,
    StarSystem,
    Star,
    Planet,
    Moon,
    DwarfPlanet,
    Spacecraft,
    ArtificialSatellite,
    Comet,
    Belt,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataStatus {
    Analytic,
    Spk,
    Sampled,
    Approximate,
    Illustrative,
    Unavailable,
}
#[derive(Clone, Debug)]
pub struct UniverseNode {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub host: Option<String>,
    pub kind: UniverseKind,
    pub radius_km: f64,
    pub relative_position_km: Option<Vec3>,
    pub orbit_radius_km: Option<f64>,
    pub color: [u8; 3],
    pub status: DataStatus,
    pub source: String,
    pub description: String,
}
#[derive(Clone, Debug)]
pub struct UniverseCatalog {
    nodes: Vec<UniverseNode>,
    index: HashMap<String, usize>,
}
impl UniverseKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Galaxy => "galaxy",
            Self::StarSystem => "stellar system",
            Self::Star => "star",
            Self::Planet => "planet",
            Self::Moon => "natural satellite",
            Self::DwarfPlanet => "dwarf planet",
            Self::Spacecraft => "spacecraft",
            Self::ArtificialSatellite => "artificial satellite",
            Self::Comet => "comet",
            Self::Belt => "belt",
        }
    }
}
impl DataStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Analytic => "analytic",
            Self::Spk => "SPK",
            Self::Sampled => "sampled",
            Self::Approximate => "approximate",
            Self::Illustrative => "illustrative",
            Self::Unavailable => "unavailable",
        }
    }
}
#[path = "universe_catalog_samples.rs"]
mod samples;
const GALAXY_SOURCE: &str = "https://science.nasa.gov/universe/galaxies/";
const BODY_SOURCE: &str = "https://ssd.jpl.nasa.gov/planets/approx_pos.html";
const MOON_SOURCE: &str = "https://ssd.jpl.nasa.gov/sats/phys_par/";
// Fixed budgets prevent imported scenarios or malformed parent chains growing work without bound.
const MAX_MISSION_SATELLITES: usize = 4096;
const MAX_PARENT_DEPTH: usize = 32;

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}
fn node(id: &str, name: &str, parent: Option<&str>, kind: UniverseKind, source: &str) -> UniverseNode {
    UniverseNode {
        id: id.into(),
        name: name.into(),
        parent: parent.map(str::to_owned),
        host: None,
        kind,
        radius_km: 0.0,
        relative_position_km: Some(Vec3::ZERO),
        orbit_radius_km: None,
        color: [170, 195, 225],
        status: DataStatus::Illustrative,
        source: source.into(),
        description: "Illustrative visualization; physical radius unspecified (zero is not a measured radius).".into(),
    }
}

impl UniverseCatalog {
    /// Overrides are geocentric ICRF km keyed by stable body or spacecraft IDs.
    /// Static data and scenario propagation stay local; building never downloads anything.
    pub fn build(scenario: Option<&Scenario>, tai: TaiSeconds, positions: &HashMap<String, Vec3>) -> Self {
        let mut galaxy = node("milky-way", "Milky Way", None, UniverseKind::Galaxy, GALAXY_SOURCE);
        galaxy.description = "Procedural schematic galaxy; representative systems only, not a measured or complete stellar catalog.".into();
        let mut solar = node("solar-system", "Solar System", Some("milky-way"), UniverseKind::StarSystem, GALAXY_SOURCE);
        solar.relative_position_km = Some(Vec3::new(2.46e17, 0.0, 0.0));
        solar.description = "Illustrative galactic placement for navigation, not an astrometric position.".into();
        let mut nodes = vec![galaxy, solar];
        let geocentric =
            |id: &str| positions.get(id).copied().filter(|v| finite(*v)).or_else(|| body_geocentric_position_icrf(id, tai).filter(|v| finite(*v)));
        // A precise child cannot be localized by subtracting an approximate parent:
        // their unrelated errors could displace an entire moon system. Earth is the
        // defined geocentric origin and needs no kernel segment of its own.
        let exact_origin = |id: &str| {
            if id == "earth" { Some(Vec3::ZERO) } else { positions.get(id).copied().filter(|v| finite(*v)) }
        };
        for body in BodyCatalog::all() {
            let parent = if body.id == "sun" { "solar-system" } else { body.parent.unwrap_or("sun") };
            let kind = if body.id == "sun" {
                UniverseKind::Star
            } else if body.is_satellite() {
                UniverseKind::Moon
            } else if body.is_dwarf_planet() {
                UniverseKind::DwarfPlanet
            } else {
                UniverseKind::Planet
            };
            let mut n = node(body.id, body.name, Some(parent), kind, if body.is_satellite() { MOON_SOURCE } else { BODY_SOURCE });
            n.host = (body.id != "sun").then(|| parent.into());
            n.radius_km = body.radius_km;
            n.color = body.color;
            n.orbit_radius_km = body.orbit.map(|o| o.semi_major_km);
            let exact = positions.get(body.id).copied().filter(|v| finite(*v));
            n.relative_position_km = if body.id == "sun" {
                Some(Vec3::ZERO)
            } else if let Some(v) = exact {
                exact_origin(parent).map(|p| v - p)
            } else if let Some(orbit) = body.orbit {
                Some(approximate_orbit_position(orbit, tai))
            } else if body.parent.is_none() {
                geocentric(body.id).zip(geocentric("sun")).map(|(b, s)| b - s)
            } else {
                None
            };
            n.relative_position_km = n.relative_position_km.filter(|v| finite(*v));
            n.status = if n.relative_position_km.is_none() {
                DataStatus::Unavailable
            } else if exact.is_some() {
                DataStatus::Spk
            } else if body.orbit.is_some() {
                DataStatus::Approximate
            } else {
                DataStatus::Analytic
            };
            n.description = if body.orbit.is_some() {
                "Inherited BodyCatalog radius/orbit parameters; circular visualization with illustrative phase and orientation, accuracy unverified. SPK override takes precedence.".into()
            } else {
                "Inherited BodyCatalog physical parameters and analytic ephemeris; accuracy unverified. Missing satellite orbit remains unavailable. SPK override takes precedence.".into()
            };
            if body.id == "sun" {
                n.source = "https://science.nasa.gov/sun/facts/".into();
                n.description.push_str(" Solar-coordinate model reference: Meeus, Astronomical Algorithms, chapter 25. Solar physical parameters: https://science.nasa.gov/sun/facts/");
            } else if body.is_satellite() {
                n.description.push_str(
                    " Orbital-element reference: https://ssd.jpl.nasa.gov/sats/elem/ ; inherited circular display phases are illustrative.",
                );
            } else {
                n.description.push_str(" Physical-parameter reference: https://ssd.jpl.nasa.gov/planets/phys_par.html");
            }
            if exact.is_some() {
                n.source = "https://naif.jpl.nasa.gov/naif/documentation.html".into();
                if n.relative_position_km.is_none() {
                    n.description = "SPK child state is present, but a matching exact parent origin is absent; relative position unavailable.".into();
                }
            }
            nodes.push(n);
        }
        let mut belt = node("kuiper-belt", "Kuiper Belt", Some("sun"), UniverseKind::Belt, "https://science.nasa.gov/solar-system/kuiper-belt/");
        belt.host = Some("sun".into());
        belt.orbit_radius_km = Some(40.0 * AU_KM);
        belt.description = "Schematic annulus spanning roughly 30–50 AU; particles are illustrative, not named measured objects.".into();
        nodes.push(belt);
        for (id, name, kind) in [
            ("voyager-1", "Voyager 1", UniverseKind::Spacecraft),
            ("voyager-2", "Voyager 2", UniverseKind::Spacecraft),
            ("new-horizons", "New Horizons", UniverseKind::Spacecraft),
            ("halley", "1P/Halley", UniverseKind::Comet),
            ("67p", "67P/Churyumov–Gerasimenko", UniverseKind::Comet),
            ("encke", "2P/Encke", UniverseKind::Comet),
        ] {
            let mut n = node(id, name, Some("sun"), kind, "https://ssd.jpl.nasa.gov/horizons/");
            n.host = Some("sun".into());
            n.relative_position_km = sampled_position(id, tai);
            n.status = if n.relative_position_km.is_some() { DataStatus::Sampled } else { DataStatus::Unavailable };
            n.color = if kind == UniverseKind::Comet { [120, 220, 205] } else { [255, 200, 100] };
            if let Some((_, url, _)) = samples::SAMPLES.iter().find(|(key, _, _)| *key == id) {
                n.source = (*url).into();
            }
            n.description = "JPL Horizons geometric Sun-centered ICRF km; eight daily samples, 2026-01-01 through 2026-01-08 00:00 TDB inclusive. Linear interpolation accuracy unverified; unavailable outside coverage. Retrieved 2026-11-08. Physical radius unspecified; markers enlarged.".into();
            if let Some(v) = positions.get(id).copied().filter(|v| finite(*v)) {
                n.relative_position_km = exact_origin("sun").map(|sun| v - sun).filter(|v| finite(*v));
                n.status = if n.relative_position_km.is_some() { DataStatus::Spk } else { DataStatus::Unavailable };
                n.source = "https://naif.jpl.nasa.gov/naif/documentation.html".into();
                n.description = "Current position uses geocentric SPK child and Sun states; unavailable if the matching Sun origin is absent. The dated Horizons samples are a separate fallback, not the active source.".into();
            }
            nodes.push(n);
        }
        add_stellar_systems(&mut nodes);
        if let Some(s) = scenario {
            let minutes = (tai.0 - s.epoch.0) / 60.0;
            for satellite in s.satellites.iter().take(MAX_MISSION_SATELLITES) {
                let mut n = node(
                    &format!("mission:{}", satellite.name),
                    &satellite.name,
                    Some(s.central_body.as_str()),
                    UniverseKind::ArtificialSatellite,
                    "https://celestrak.org/publications/AIAA/2006-6753/",
                );
                n.host = n.parent.clone();
                n.color = satellite.color;
                // Scenario's TLE propagators currently return Earth-centered states
                // even when its central-body metadata names Sun/Moon. Do not move
                // that state to a different physical origin for this display.
                n.relative_position_km = if s.central_body == stkcraft_scenario::CentralBody::Earth {
                    s.state_eci(&satellite.name, minutes).ok().filter(|v| finite(*v))
                } else {
                    None
                };
                n.status = if n.relative_position_km.is_none() {
                    DataStatus::Unavailable
                } else if satellite.propagator == stkcraft_scenario::Propagator::Hpop {
                    DataStatus::Approximate
                } else {
                    DataStatus::Analytic
                };
                n.source = if satellite.propagator == stkcraft_scenario::Propagator::Sgp4 {
                    "https://celestrak.org/publications/AIAA/2006-6753/".into()
                } else {
                    "User scenario propagation settings; no independent ephemeris source".into()
                };
                n.description = format!(
                    "User scenario data, {:?} Earth-centered propagator at requested scenario time; non-Earth mission origins unavailable. Accuracy unverified; not a built-in spacecraft ephemeris. Radius unspecified. Catalog capped at {MAX_MISSION_SATELLITES} mission satellites.",
                    satellite.propagator
                );
                nodes.push(n);
            }
        }
        let index = nodes.iter().enumerate().map(|(index, node)| (node.id.clone(), index)).collect();
        Self { nodes, index }
    }
    pub fn nodes(&self) -> &[UniverseNode] {
        &self.nodes
    }
    pub fn get(&self, id: &str) -> Option<&UniverseNode> {
        self.index.get(id).and_then(|index| self.nodes.get(*index))
    }
    pub fn children<'a>(&'a self, parent: &'a str) -> impl Iterator<Item = &'a UniverseNode> {
        self.nodes.iter().filter(move |n| n.parent.as_deref() == Some(parent))
    }
    /// Sum only edges below the nearest shared ancestor, preserving local precision.
    /// An unavailable common ancestor's own position is irrelevant to local coordinates.
    pub fn position_relative_to(&self, id: &str, focus: &str) -> Option<Vec3> {
        let a = self.ancestors(id)?;
        let b = self.ancestors(focus)?;
        for (i, n) in a.iter().enumerate() {
            if let Some(j) = b.iter().position(|other| other.id == n.id) {
                let sum = |path: &[&UniverseNode]| path.iter().try_fold(Vec3::ZERO, |v, n| n.relative_position_km.map(|p| v + p));
                let result = sum(a.get(..i)?)? - sum(b.get(..j)?)?;
                return finite(result).then_some(result);
            }
        }
        None
    }
    fn ancestors<'a>(&'a self, id: &str) -> Option<Vec<&'a UniverseNode>> {
        let mut n = self.get(id)?;
        let mut chain = Vec::new();
        for _ in 0..MAX_PARENT_DEPTH {
            if chain.iter().any(|v: &&UniverseNode| v.id == n.id) {
                return None;
            }
            chain.push(n);
            let Some(parent) = n.parent.as_deref() else { return Some(chain) };
            n = self.get(parent)?;
        }
        None
    }
}

fn sampled_position(id: &str, tai: TaiSeconds) -> Option<Vec3> {
    let (_, _, states) = samples::SAMPLES.iter().find(|(key, _, _)| *key == id)?;
    // The time crate's origin subtracts TAI_EPOCH_OFFSET (32 s). Add it back to
    // express TDB as a calendar reading since 2000-01-01 00:00 on that scale.
    let seconds = stkcraft_time::tdb_from_tai(tai).ok()?.0 + f64::from(stkcraft_time::TAI_EPOCH_OFFSET);
    // JD 2461041.5 - JD 2451544.5 = 9497 days. This is the Horizons sample epoch,
    // not a hand-rolled calendar conversion; all caller scale conversion uses time.
    let day = (seconds - 9497.0 * 86_400.0) / 86_400.0;
    if !day.is_finite() || !(0.0..=7.0).contains(&day) {
        return None;
    }
    if day == 7.0 {
        return states.last().copied();
    }
    let index = day.floor() as usize;
    Some(states.get(index)?.lerp(*states.get(index.checked_add(1)?)?, day.fract()))
}

fn add_stellar_systems(nodes: &mut Vec<UniverseNode>) {
    // Published orbital radii from NASA's catalog detail tables. Host-star radii
    // are unspecified rather than invented. Galaxy locations and orbital phases
    // are deliberately illustrative, not astrometry or exoplanet ephemerides.
    for (index, (star, name, planet, planet_name, radius_au, source)) in [
        ("trappist-1", "TRAPPIST-1", "trappist-1-e", "TRAPPIST-1 e", 0.02925, "https://science.nasa.gov/exoplanet-catalog/trappist-1-e/"),
        (
            "proxima-centauri",
            "Proxima Centauri",
            "proxima-centauri-b",
            "Proxima Centauri b",
            0.04848,
            "https://science.nasa.gov/exoplanet-catalog/proxima-centauri-b/",
        ),
        ("51-pegasi", "51 Pegasi", "51-pegasi-b", "51 Pegasi b", 0.052, "https://science.nasa.gov/exoplanet-catalog/51-pegasi-b/"),
        ("hr-8799", "HR 8799", "hr-8799-b", "HR 8799 b", 68.0, "https://science.nasa.gov/exoplanet-catalog/hr-8799-b/"),
    ]
    .into_iter()
    .enumerate()
    {
        let system_id = format!("{star}-system");
        let mut system = node(&system_id, &format!("{name} system"), Some("milky-way"), UniverseKind::StarSystem, source);
        let phase = (index as f64 + 1.0) * 1.7;
        system.relative_position_km = Some(Vec3::new(phase.cos() * 2e17, phase.sin() * 2e17, 0.0));
        system.description =
            "Representative factual host/planet membership; galaxy position schematic and illustrative, not a measured stellar catalog.".into();
        nodes.push(system);
        let mut host = node(star, name, Some(&system_id), UniverseKind::Star, source);
        host.description = format!(
            "Factual {} exoplanet host; at illustrative system origin. Physical radius unspecified.",
            match star {
                "trappist-1" | "proxima-centauri" => "M-type",
                "51-pegasi" => "G-type",
                _ => "F-type",
            }
        );
        host.color = [255, 185, 115];
        nodes.push(host);
        let mut planet = node(planet, planet_name, Some(star), UniverseKind::Planet, source);
        planet.host = Some(star.into());
        planet.orbit_radius_km = Some(radius_au * AU_KM);
        planet.relative_position_km = Some(Vec3::new(radius_au * AU_KM * phase.cos(), radius_au * AU_KM * phase.sin(), 0.0));
        planet.description = format!(
            "Published orbital radius {radius_au} AU; circular display with illustrative phase/orientation, not a predicted state. Physical radius unspecified. Representative planet, not a complete system census."
        );
        nodes.push(planet);
    }
    // Confirmed siblings, with semimajor axes from each NASA catalog detail page.
    // Their phases and display colors are schematic; these are not ephemeris vectors.
    for (index, (id, name, host, radius_au)) in [
        ("trappist-1-b", "TRAPPIST-1 b", "trappist-1", 0.01154),
        ("trappist-1-c", "TRAPPIST-1 c", "trappist-1", 0.0158),
        ("trappist-1-d", "TRAPPIST-1 d", "trappist-1", 0.02227),
        ("trappist-1-f", "TRAPPIST-1 f", "trappist-1", 0.03849),
        ("trappist-1-g", "TRAPPIST-1 g", "trappist-1", 0.04683),
        ("trappist-1-h", "TRAPPIST-1 h", "trappist-1", 0.06189),
        ("hr-8799-c", "HR 8799 c", "hr-8799", 38.0),
        ("hr-8799-d", "HR 8799 d", "hr-8799", 24.0),
        ("hr-8799-e", "HR 8799 e", "hr-8799", 16.4),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!("https://science.nasa.gov/exoplanet-catalog/{id}/");
        let mut planet = node(id, name, Some(host), UniverseKind::Planet, &source);
        let phase = index as f64 * 1.4;
        planet.host = Some(host.into());
        planet.orbit_radius_km = Some(radius_au * AU_KM);
        planet.relative_position_km = Some(Vec3::new(radius_au * AU_KM * phase.cos(), radius_au * AU_KM * phase.sin(), 0.0));
        planet.color = [110, 185, 225];
        planet.description = format!(
            "Published orbital radius {radius_au} AU; illustrative phase, orientation and color. Physical radius unspecified; not a predicted state."
        );
        nodes.push(planet);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    fn epoch() -> TaiSeconds {
        Scenario::sample().epoch
    }
    #[test]
    fn preserves_every_body_and_eight_planetary_systems() {
        let c = UniverseCatalog::build(None, epoch(), &HashMap::new());
        for b in BodyCatalog::all() {
            let n = c.get(b.id).expect("body missing");
            assert_eq!(n.radius_km, b.radius_km);
        }
        assert_eq!(c.nodes().iter().filter(|n| n.kind == UniverseKind::Planet && n.host.as_deref() == Some("sun")).count(), 8);
        for n in c.nodes() {
            assert!(n.source.starts_with("https://"));
            let mut cursor = Some(n.id.as_str());
            let mut seen = std::collections::HashSet::new();
            while let Some(id) = cursor {
                assert!(seen.insert(id), "cycle at {id}");
                cursor = c.get(id).expect("dangling parent").parent.as_deref();
            }
        }
    }
    #[test]
    fn exoplanets_have_real_hosts_and_explicit_schematic_states() {
        let c = UniverseCatalog::build(None, epoch(), &HashMap::new());
        for (planet, star) in [("trappist-1-e", "trappist-1"), ("proxima-centauri-b", "proxima-centauri"), ("51-pegasi-b", "51-pegasi")] {
            let n = c.get(planet).unwrap();
            assert_eq!(n.host.as_deref(), Some(star));
            assert_eq!(n.parent, n.host);
            assert_eq!(n.status, DataStatus::Illustrative);
            assert!(n.description.contains("phase"));
            assert!(c.position_relative_to(planet, star).unwrap().norm() > 0.0);
        }
    }
    #[test]
    fn kernel_overrides_remain_parent_relative_without_galaxy_cancellation() {
        let mut p = HashMap::new();
        p.insert("sun".into(), Vec3::new(1e8, 2e8, 3e8));
        p.insert("mars".into(), Vec3::new(2e8, 3e8, 4e8));
        p.insert("phobos".into(), Vec3::new(2e8 + 0.125, 3e8 + 0.25, 4e8 + 0.5));
        let c = UniverseCatalog::build(None, epoch(), &p);
        assert_eq!(c.get("mars").unwrap().status, DataStatus::Spk);
        assert_eq!(c.position_relative_to("mars", "sun"), Some(Vec3::new(1e8, 1e8, 1e8)));
        assert_eq!(c.position_relative_to("phobos", "mars"), Some(Vec3::new(0.125, 0.25, 0.5)));
        assert_eq!(c.position_relative_to("mars", "phobos"), Some(Vec3::new(-0.125, -0.25, -0.5)));
    }
    #[test]
    fn partial_kernel_states_require_a_matching_parent_origin() {
        let mut positions = HashMap::new();
        positions.insert("phobos".into(), Vec3::new(1e8, 2e8, 3e8));
        positions.insert("voyager-1".into(), Vec3::new(1e10, 2e10, 3e10));
        let catalog = UniverseCatalog::build(None, epoch(), &positions);
        for id in ["phobos", "voyager-1"] {
            assert_eq!(catalog.get(id).unwrap().status, DataStatus::Unavailable);
            assert!(catalog.get(id).unwrap().relative_position_km.is_none());
        }
        positions.clear();
        positions.insert("moon".into(), Vec3::new(384_400.0, 0.0, 0.0));
        let catalog = UniverseCatalog::build(None, epoch(), &positions);
        assert_eq!(catalog.get("moon").unwrap().status, DataStatus::Spk);
        assert_eq!(catalog.position_relative_to("moon", "earth"), positions.get("moon").copied());
    }
    #[test]
    fn earth_tle_states_are_not_relocated_to_sun_or_moon() {
        for host in [stkcraft_scenario::CentralBody::Sun, stkcraft_scenario::CentralBody::Moon] {
            let mut scenario = Scenario::sample();
            scenario.central_body = host;
            let catalog = UniverseCatalog::build(Some(&scenario), scenario.epoch, &HashMap::new());
            for node in catalog.nodes().iter().filter(|node| node.kind == UniverseKind::ArtificialSatellite) {
                assert_eq!(node.status, DataStatus::Unavailable);
                assert!(node.relative_position_km.is_none());
                assert!(node.description.contains("Earth-centered"));
            }
        }
    }
    #[test]
    fn unavailable_states_and_nonfinite_inputs_do_not_become_origin_markers() {
        let c = UniverseCatalog::build(None, TaiSeconds(f64::NAN), &HashMap::new());
        assert!(c.get("voyager-1").is_some());
        assert_eq!(c.get("voyager-1").unwrap().status, DataStatus::Unavailable);
        assert!(c.position_relative_to("voyager-1", "sun").is_none());
        assert!(c.position_relative_to("missing", "missing").is_none());
        let c = UniverseCatalog::build(None, epoch(), &HashMap::new());
        for b in BodyCatalog::satellites().filter(|b| b.orbit.is_none()) {
            assert_eq!(c.get(b.id).unwrap().status, DataStatus::Unavailable);
            assert!(c.position_relative_to(b.id, b.parent.unwrap()).is_none());
        }
    }
    #[test]
    fn mission_satellites_use_scenario_propagation() {
        let s = Scenario::sample();
        let c = UniverseCatalog::build(Some(&s), s.epoch, &HashMap::new());
        assert_eq!(c.nodes().iter().filter(|n| n.kind == UniverseKind::ArtificialSatellite).count(), s.satellites.len());
        for sat in &s.satellites {
            let n = c.get(&format!("mission:{}", sat.name)).unwrap();
            assert_eq!(n.parent.as_deref(), Some(s.central_body.as_str()));
            assert_eq!(n.relative_position_km, s.state_eci(&sat.name, 0.0).ok());
        }
    }
    #[test]
    fn varied_stellar_host_types_include_f_type_system() {
        let c = UniverseCatalog::build(None, epoch(), &HashMap::new());
        assert!(c.get("hr-8799").unwrap().description.contains("F-type"));
        assert!(c.get("trappist-1").unwrap().description.contains("M-type"));
        assert!(c.get("51-pegasi").unwrap().description.contains("G-type"));
        assert_eq!(c.get("hr-8799-b").unwrap().orbit_radius_km, Some(68.0 * AU_KM));
    }
    #[test]
    fn confirmed_multi_planet_memberships_share_the_correct_host() {
        let catalog = UniverseCatalog::build(None, epoch(), &HashMap::new());
        for (host, suffixes) in [("trappist-1", "bcdefgh"), ("hr-8799", "bcde")] {
            for suffix in suffixes.chars() {
                let node = catalog.get(&format!("{host}-{suffix}")).expect("confirmed planet belongs in its system");
                assert_eq!(node.host.as_deref(), Some(host));
                assert_eq!(node.parent.as_deref(), Some(host));
                assert_eq!(node.status, DataStatus::Illustrative);
                assert!(node.orbit_radius_km.is_some_and(|radius| radius.is_finite() && radius > 0.0));
                assert!(node.source.starts_with("https://science.nasa.gov/exoplanet-catalog/"));
            }
        }
    }
    #[test]
    fn horizons_samples_match_published_vectors_and_stop_at_boundaries() {
        let start_tdb = TaiSeconds(9497.0 * 86400.0 - 32.0);
        for (id, _, states) in samples::SAMPLES {
            let start = stkcraft_time::tai_from_tdb(start_tdb).unwrap();
            assert!((sampled_position(id, start).unwrap() - states[0]).norm() < 1e-5);
            let middle = stkcraft_time::tai_from_tdb(TaiSeconds(start_tdb.0 + 43200.0)).unwrap();
            assert!((sampled_position(id, middle).unwrap() - states[0].lerp(states[1], 0.5)).norm() < 1e-5);
            let end = stkcraft_time::tai_from_tdb(TaiSeconds(start_tdb.0 + 7.0 * 86400.0)).unwrap();
            assert!((sampled_position(id, end).unwrap() - states[7]).norm() < 1e-5);
            assert!(sampled_position(id, TaiSeconds(start.0 - 1.0)).is_none());
            assert!(sampled_position(id, TaiSeconds(end.0 + 1.0)).is_none());
            let c = UniverseCatalog::build(None, epoch(), &HashMap::new());
            assert_eq!(c.get(id).unwrap().status, DataStatus::Sampled);
        }
        // Independent first vector from the published Voyager 1 query, not interpolation.
        let start = stkcraft_time::tai_from_tdb(start_tdb).unwrap();
        let v = sampled_position("voyager-1", start).unwrap();
        assert!((v.x - -4.762659739242758e9).abs() < 1e-5);
        assert!((v.y - -2.42836855810249e10).abs() < 1e-5);
    }
    #[test]
    fn traversal_rejects_cycles_and_unavailable_edges_and_mission_is_bounded() {
        let mut c = UniverseCatalog::build(None, epoch(), &HashMap::new());
        c.nodes.iter_mut().find(|n| n.id == "solar-system").unwrap().parent = Some("sun".into());
        assert!(c.position_relative_to("earth", "sun").is_none());
        let mut s = Scenario::sample();
        let sat = s.satellites.first().unwrap().clone();
        s.satellites = vec![sat; MAX_MISSION_SATELLITES + 1];
        let c = UniverseCatalog::build(Some(&s), TaiSeconds(f64::NAN), &HashMap::new());
        assert_eq!(c.nodes().iter().filter(|n| n.kind == UniverseKind::ArtificialSatellite).count(), MAX_MISSION_SATELLITES);
    }
}
