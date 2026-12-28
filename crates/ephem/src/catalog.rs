//! Physical-body identity catalogue for solar-system bodies.
//!
//! This is the astronomy-domain source of truth: ids, names, parent hierarchy, NAIF ids, radii
//! and reference radii. No texture or display styling is stored here (render owns
//! the style mapping and has no bearing on the physical data).

use crate::bodies::BodyId;

#[derive(Clone, Debug)]
pub struct BodySpec {
    pub id: &'static str,
    pub name: &'static str,
    pub parent: Option<&'static str>,
    pub naif_id: i32,
    pub radius_km: f64,
}

impl BodySpec {
    pub fn is_planet(&self) -> bool {
        matches!(self.id, "mercury" | "venus" | "earth" | "mars" | "jupiter" | "saturn" | "uranus" | "neptune")
    }

    pub fn is_dwarf_planet(&self) -> bool {
        self.id == "pluto"
    }

    pub fn is_solar_system_body(&self) -> bool {
        self.is_planet() || self.is_dwarf_planet()
    }

    pub fn is_satellite(&self) -> bool {
        self.parent.is_some() && !self.is_solar_system_body()
    }

    pub fn ephemeris_status(&self) -> &'static str {
        if self.body_id().is_some_and(|body| body.ephem_body().is_some()) { "analytic" } else { "unavailable" }
    }

    /// The strongly typed 32-body hierarchy entry, when this catalogue row is one of its members.
    /// Resolved by NAIF id, so renaming a display name cannot break the link.
    pub fn body_id(&self) -> Option<BodyId> {
        let body = BodyId::from_naif_id_untraced(self.naif_id);
        stkcraft_trace::function_result(
            "ephem::BodySpec::body_id",
            || stkcraft_trace::json!({"input": {"catalog_id": self.id, "naif_id": self.naif_id}, "output": {"body": body.map(BodyId::name)}}),
        );
        body
    }
}

// Preserve both public enum types and their different serialization and label
// APIs. Only the display order and the total conversions are shared. Exhaustive
// matching makes an omitted typed body a compile error. The runtime boundaries
// are scenario::CentralBody::parse and render::CentralBody::from_id.
#[doc(hidden)]
#[macro_export]
macro_rules! declare_central_body {
    ($(#[$attr:meta])*) => {
        $crate::declare_central_body! {
            @variants [$(#[$attr])*]
            Earth, Sun, Moon, Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto,
            Phobos, Deimos, Io, Europa, Ganymede, Callisto, Mimas, Enceladus, Tethys, Dione,
            Rhea, Titan, Hyperion, Iapetus, Miranda, Ariel, Umbriel, Titania, Oberon, Triton, Charon
        }
    };
    (@variants [$(#[$attr:meta])*] $first:ident, $($other:ident),+) => {
        $(#[$attr])*
        pub enum CentralBody {
            #[default]
            $first,
            $($other,)+
        }
        impl CentralBody {
            /// Stable display order, independent of NAIF or hierarchy order.
            pub const ALL: [Self; $crate::BodyId::ALL.len()] = [Self::$first, $(Self::$other,)+];

            pub const fn typed_body(self) -> $crate::BodyId {
                match self {
                    Self::$first => $crate::BodyId::$first,
                    $(Self::$other => $crate::BodyId::$other,)+
                }
            }

            pub const fn from_body_id(body: $crate::BodyId) -> Self {
                match body {
                    $crate::BodyId::$first => Self::$first,
                    $($crate::BodyId::$other => Self::$other,)+
                }
            }
        }
    };
}

fn by_naif_id_untraced(naif_id: i32) -> Option<&'static BodySpec> {
    BODIES.iter().find(|body| body.naif_id == naif_id)
}

/// The typed rows use the same physical data as the state resolver. This const
/// projection is covered by BodyId::catalog_body's runtime trace.
const fn typed(body: BodyId) -> BodySpec {
    let parent = match body.parent() {
        Some(parent) => Some(parent.catalog_id()),
        None => None,
    };
    BodySpec { id: body.catalog_id(), name: body.name(), parent, naif_id: body.naif_id(), radius_km: body.radius_km() }
}

pub const BODIES: &[BodySpec] = &[
    typed(BodyId::Sun),
    typed(BodyId::Mercury),
    typed(BodyId::Venus),
    typed(BodyId::Earth),
    typed(BodyId::Mars),
    typed(BodyId::Jupiter),
    typed(BodyId::Saturn),
    typed(BodyId::Uranus),
    typed(BodyId::Neptune),
    typed(BodyId::Pluto),
    typed(BodyId::Moon),
    typed(BodyId::Phobos),
    typed(BodyId::Deimos),
    typed(BodyId::Io),
    typed(BodyId::Europa),
    typed(BodyId::Ganymede),
    typed(BodyId::Callisto),
    typed(BodyId::Mimas),
    typed(BodyId::Enceladus),
    typed(BodyId::Tethys),
    typed(BodyId::Dione),
    typed(BodyId::Rhea),
    typed(BodyId::Titan),
    typed(BodyId::Hyperion),
    typed(BodyId::Iapetus),
    typed(BodyId::Miranda),
    typed(BodyId::Ariel),
    typed(BodyId::Umbriel),
    typed(BodyId::Titania),
    typed(BodyId::Oberon),
    typed(BodyId::Triton),
    typed(BodyId::Charon),
    BodySpec { id: "amalthea", name: "Amalthea", parent: Some("jupiter"), naif_id: 505, radius_km: 83.5 },
    BodySpec { id: "himalia", name: "Himalia", parent: Some("jupiter"), naif_id: 506, radius_km: 85.0 },
    BodySpec { id: "elara", name: "Elara", parent: Some("jupiter"), naif_id: 507, radius_km: 43.0 },
    BodySpec { id: "pasiphae", name: "Pasiphae", parent: Some("jupiter"), naif_id: 508, radius_km: 30.0 },
    BodySpec { id: "sinope", name: "Sinope", parent: Some("jupiter"), naif_id: 509, radius_km: 19.0 },
    BodySpec { id: "lysithea", name: "Lysithea", parent: Some("jupiter"), naif_id: 510, radius_km: 18.0 },
    BodySpec { id: "carme", name: "Carme", parent: Some("jupiter"), naif_id: 511, radius_km: 23.0 },
    BodySpec { id: "ananke", name: "Ananke", parent: Some("jupiter"), naif_id: 512, radius_km: 14.0 },
    BodySpec { id: "leda", name: "Leda", parent: Some("jupiter"), naif_id: 513, radius_km: 10.0 },
    BodySpec { id: "thebe", name: "Thebe", parent: Some("jupiter"), naif_id: 514, radius_km: 49.3 },
    BodySpec { id: "adrastea", name: "Adrastea", parent: Some("jupiter"), naif_id: 515, radius_km: 8.2 },
    BodySpec { id: "metis", name: "Metis", parent: Some("jupiter"), naif_id: 516, radius_km: 21.5 },
    BodySpec { id: "callirrhoe", name: "Callirrhoe", parent: Some("jupiter"), naif_id: 517, radius_km: 4.3 },
    BodySpec { id: "themisto", name: "Themisto", parent: Some("jupiter"), naif_id: 518, radius_km: 4.0 },
    BodySpec { id: "megaclite", name: "Megaclite", parent: Some("jupiter"), naif_id: 519, radius_km: 2.7 },
    BodySpec { id: "taygete", name: "Taygete", parent: Some("jupiter"), naif_id: 520, radius_km: 2.5 },
    BodySpec { id: "chaldene", name: "Chaldene", parent: Some("jupiter"), naif_id: 521, radius_km: 1.9 },
    BodySpec { id: "harpalyke", name: "Harpalyke", parent: Some("jupiter"), naif_id: 522, radius_km: 2.2 },
    BodySpec { id: "kalyke", name: "Kalyke", parent: Some("jupiter"), naif_id: 523, radius_km: 2.6 },
    BodySpec { id: "iocaste", name: "Iocaste", parent: Some("jupiter"), naif_id: 524, radius_km: 2.6 },
    BodySpec { id: "erinome", name: "Erinome", parent: Some("jupiter"), naif_id: 525, radius_km: 1.6 },
    BodySpec { id: "isonoe", name: "Isonoe", parent: Some("jupiter"), naif_id: 526, radius_km: 1.9 },
    BodySpec { id: "praxidike", name: "Praxidike", parent: Some("jupiter"), naif_id: 527, radius_km: 3.4 },
    BodySpec { id: "autonoe", name: "Autonoe", parent: Some("jupiter"), naif_id: 528, radius_km: 2.0 },
    BodySpec { id: "thyone", name: "Thyone", parent: Some("jupiter"), naif_id: 529, radius_km: 2.0 },
    BodySpec { id: "hermippe", name: "Hermippe", parent: Some("jupiter"), naif_id: 530, radius_km: 2.0 },
    BodySpec { id: "aitne", name: "Aitne", parent: Some("jupiter"), naif_id: 531, radius_km: 1.5 },
    BodySpec { id: "eurydome", name: "Eurydome", parent: Some("jupiter"), naif_id: 532, radius_km: 1.5 },
    BodySpec { id: "euanthe", name: "Euanthe", parent: Some("jupiter"), naif_id: 533, radius_km: 1.5 },
    BodySpec { id: "euporie", name: "Euporie", parent: Some("jupiter"), naif_id: 534, radius_km: 1.0 },
    BodySpec { id: "orthosie", name: "Orthosie", parent: Some("jupiter"), naif_id: 535, radius_km: 1.0 },
    BodySpec { id: "sponde", name: "Sponde", parent: Some("jupiter"), naif_id: 536, radius_km: 1.0 },
    BodySpec { id: "kale", name: "Kale", parent: Some("jupiter"), naif_id: 537, radius_km: 1.0 },
    BodySpec { id: "pasithee", name: "Pasithee", parent: Some("jupiter"), naif_id: 538, radius_km: 1.0 },
    BodySpec { id: "hegemone", name: "Hegemone", parent: Some("jupiter"), naif_id: 539, radius_km: 1.5 },
    BodySpec { id: "mneme", name: "Mneme", parent: Some("jupiter"), naif_id: 540, radius_km: 1.0 },
    BodySpec { id: "aoede", name: "Aoede", parent: Some("jupiter"), naif_id: 541, radius_km: 2.0 },
    BodySpec { id: "thelxinoe", name: "Thelxinoe", parent: Some("jupiter"), naif_id: 542, radius_km: 1.0 },
    BodySpec { id: "arche", name: "Arche", parent: Some("jupiter"), naif_id: 543, radius_km: 1.5 },
    BodySpec { id: "kallichore", name: "Kallichore", parent: Some("jupiter"), naif_id: 544, radius_km: 1.0 },
    BodySpec { id: "helike", name: "Helike", parent: Some("jupiter"), naif_id: 545, radius_km: 2.0 },
    BodySpec { id: "carpo", name: "Carpo", parent: Some("jupiter"), naif_id: 546, radius_km: 1.5 },
    BodySpec { id: "eukelade", name: "Eukelade", parent: Some("jupiter"), naif_id: 547, radius_km: 2.0 },
    BodySpec { id: "cyllene", name: "Cyllene", parent: Some("jupiter"), naif_id: 548, radius_km: 1.0 },
    BodySpec { id: "kore", name: "Kore", parent: Some("jupiter"), naif_id: 549, radius_km: 1.0 },
    BodySpec { id: "herse", name: "Herse", parent: Some("jupiter"), naif_id: 550, radius_km: 1.0 },
    BodySpec { id: "dia", name: "Dia", parent: Some("jupiter"), naif_id: 551, radius_km: 2.0 },
    BodySpec { id: "eirene", name: "Eirene", parent: Some("jupiter"), naif_id: 552, radius_km: 2.0 },
    BodySpec { id: "philophrosyne", name: "Philophrosyne", parent: Some("jupiter"), naif_id: 553, radius_km: 1.0 },
    BodySpec { id: "eupheme", name: "Eupheme", parent: Some("jupiter"), naif_id: 554, radius_km: 1.0 },
    BodySpec { id: "phoebe", name: "Phoebe", parent: Some("saturn"), naif_id: 609, radius_km: 106.5 },
    BodySpec { id: "janus", name: "Janus", parent: Some("saturn"), naif_id: 610, radius_km: 89.5 },
    BodySpec { id: "epimetheus", name: "Epimetheus", parent: Some("saturn"), naif_id: 611, radius_km: 58.0 },
    BodySpec { id: "helene", name: "Helene", parent: Some("saturn"), naif_id: 612, radius_km: 17.6 },
    BodySpec { id: "telesto", name: "Telesto", parent: Some("saturn"), naif_id: 613, radius_km: 12.4 },
    BodySpec { id: "calypso", name: "Calypso", parent: Some("saturn"), naif_id: 614, radius_km: 10.7 },
    BodySpec { id: "atlas", name: "Atlas", parent: Some("saturn"), naif_id: 615, radius_km: 15.1 },
    BodySpec { id: "prometheus", name: "Prometheus", parent: Some("saturn"), naif_id: 616, radius_km: 43.1 },
    BodySpec { id: "pandora", name: "Pandora", parent: Some("saturn"), naif_id: 617, radius_km: 40.7 },
    BodySpec { id: "pan", name: "Pan", parent: Some("saturn"), naif_id: 618, radius_km: 14.1 },
    BodySpec { id: "ymir", name: "Ymir", parent: Some("saturn"), naif_id: 619, radius_km: 9.0 },
    BodySpec { id: "paaliaq", name: "Paaliaq", parent: Some("saturn"), naif_id: 620, radius_km: 11.0 },
    BodySpec { id: "tarvos", name: "Tarvos", parent: Some("saturn"), naif_id: 621, radius_km: 7.5 },
    BodySpec { id: "ijiraq", name: "Ijiraq", parent: Some("saturn"), naif_id: 622, radius_km: 6.0 },
    BodySpec { id: "suttungr", name: "Suttungr", parent: Some("saturn"), naif_id: 623, radius_km: 3.5 },
    BodySpec { id: "kiviuq", name: "Kiviuq", parent: Some("saturn"), naif_id: 624, radius_km: 8.0 },
    BodySpec { id: "mundilfari", name: "Mundilfari", parent: Some("saturn"), naif_id: 625, radius_km: 3.5 },
    BodySpec { id: "albiorix", name: "Albiorix", parent: Some("saturn"), naif_id: 626, radius_km: 16.0 },
    BodySpec { id: "skathi", name: "Skathi", parent: Some("saturn"), naif_id: 627, radius_km: 4.0 },
    BodySpec { id: "erriapus", name: "Erriapus", parent: Some("saturn"), naif_id: 628, radius_km: 5.0 },
    BodySpec { id: "siarnaq", name: "Siarnaq", parent: Some("saturn"), naif_id: 629, radius_km: 20.0 },
    BodySpec { id: "thrymr", name: "Thrymr", parent: Some("saturn"), naif_id: 630, radius_km: 3.5 },
    BodySpec { id: "narvi", name: "Narvi", parent: Some("saturn"), naif_id: 631, radius_km: 3.5 },
    BodySpec { id: "methone", name: "Methone", parent: Some("saturn"), naif_id: 632, radius_km: 1.6 },
    BodySpec { id: "pallene", name: "Pallene", parent: Some("saturn"), naif_id: 633, radius_km: 2.5 },
    BodySpec { id: "polydeuces", name: "Polydeuces", parent: Some("saturn"), naif_id: 634, radius_km: 1.3 },
    BodySpec { id: "daphnis", name: "Daphnis", parent: Some("saturn"), naif_id: 635, radius_km: 3.8 },
    BodySpec { id: "aegir", name: "Aegir", parent: Some("saturn"), naif_id: 636, radius_km: 3.0 },
    BodySpec { id: "bebhionn", name: "Bebhionn", parent: Some("saturn"), naif_id: 637, radius_km: 3.0 },
    BodySpec { id: "bergelmir", name: "Bergelmir", parent: Some("saturn"), naif_id: 638, radius_km: 3.0 },
    BodySpec { id: "bestla", name: "Bestla", parent: Some("saturn"), naif_id: 639, radius_km: 3.5 },
    BodySpec { id: "farbauti", name: "Farbauti", parent: Some("saturn"), naif_id: 640, radius_km: 2.5 },
    BodySpec { id: "fenrir", name: "Fenrir", parent: Some("saturn"), naif_id: 641, radius_km: 2.0 },
    BodySpec { id: "fornjot", name: "Fornjot", parent: Some("saturn"), naif_id: 642, radius_km: 2.0 },
    BodySpec { id: "hati", name: "Hati", parent: Some("saturn"), naif_id: 643, radius_km: 3.0 },
    BodySpec { id: "hyrrokkin", name: "Hyrrokkin", parent: Some("saturn"), naif_id: 644, radius_km: 3.0 },
    BodySpec { id: "kari", name: "Kari", parent: Some("saturn"), naif_id: 645, radius_km: 3.0 },
    BodySpec { id: "loge", name: "Loge", parent: Some("saturn"), naif_id: 646, radius_km: 3.0 },
    BodySpec { id: "skoll", name: "Skoll", parent: Some("saturn"), naif_id: 647, radius_km: 3.0 },
    BodySpec { id: "surtur", name: "Surtur", parent: Some("saturn"), naif_id: 648, radius_km: 3.0 },
    BodySpec { id: "anthe", name: "Anthe", parent: Some("saturn"), naif_id: 649, radius_km: 0.9 },
    BodySpec { id: "jarnsaxa", name: "Jarnsaxa", parent: Some("saturn"), naif_id: 650, radius_km: 3.0 },
    BodySpec { id: "greip", name: "Greip", parent: Some("saturn"), naif_id: 651, radius_km: 3.0 },
    BodySpec { id: "tarqeq", name: "Tarqeq", parent: Some("saturn"), naif_id: 652, radius_km: 3.0 },
    BodySpec { id: "aegaeon", name: "Aegaeon", parent: Some("saturn"), naif_id: 653, radius_km: 0.3 },
    BodySpec { id: "puck", name: "Puck", parent: Some("uranus"), naif_id: 706, radius_km: 81.0 },
    BodySpec { id: "sycorax", name: "Sycorax", parent: Some("uranus"), naif_id: 707, radius_km: 75.0 },
    BodySpec { id: "portia", name: "Portia", parent: Some("uranus"), naif_id: 708, radius_km: 67.6 },
    BodySpec { id: "juliet", name: "Juliet", parent: Some("uranus"), naif_id: 709, radius_km: 46.8 },
    BodySpec { id: "cressida", name: "Cressida", parent: Some("uranus"), naif_id: 710, radius_km: 39.8 },
    BodySpec { id: "rosalind", name: "Rosalind", parent: Some("uranus"), naif_id: 711, radius_km: 36.0 },
    BodySpec { id: "belinda", name: "Belinda", parent: Some("uranus"), naif_id: 712, radius_km: 40.3 },
    BodySpec { id: "desdemona", name: "Desdemona", parent: Some("uranus"), naif_id: 713, radius_km: 32.0 },
    BodySpec { id: "cordelia", name: "Cordelia", parent: Some("uranus"), naif_id: 714, radius_km: 20.1 },
    BodySpec { id: "ophelia", name: "Ophelia", parent: Some("uranus"), naif_id: 715, radius_km: 21.4 },
    BodySpec { id: "bianca", name: "Bianca", parent: Some("uranus"), naif_id: 716, radius_km: 25.7 },
    BodySpec { id: "caliban", name: "Caliban", parent: Some("uranus"), naif_id: 717, radius_km: 36.0 },
    BodySpec { id: "stephano", name: "Stephano", parent: Some("uranus"), naif_id: 718, radius_km: 16.0 },
    BodySpec { id: "trinculo", name: "Trinculo", parent: Some("uranus"), naif_id: 719, radius_km: 9.0 },
    BodySpec { id: "francisco", name: "Francisco", parent: Some("uranus"), naif_id: 720, radius_km: 6.0 },
    BodySpec { id: "margaret", name: "Margaret", parent: Some("uranus"), naif_id: 721, radius_km: 10.0 },
    BodySpec { id: "ferdinand", name: "Ferdinand", parent: Some("uranus"), naif_id: 722, radius_km: 6.0 },
    BodySpec { id: "perdita", name: "Perdita", parent: Some("uranus"), naif_id: 723, radius_km: 13.0 },
    BodySpec { id: "mab", name: "Mab", parent: Some("uranus"), naif_id: 724, radius_km: 12.0 },
    BodySpec { id: "cupid", name: "Cupid", parent: Some("uranus"), naif_id: 725, radius_km: 9.0 },
    BodySpec { id: "nereid", name: "Nereid", parent: Some("neptune"), naif_id: 802, radius_km: 170.0 },
    BodySpec { id: "naiad", name: "Naiad", parent: Some("neptune"), naif_id: 803, radius_km: 33.0 },
    BodySpec { id: "thalassa", name: "Thalassa", parent: Some("neptune"), naif_id: 804, radius_km: 41.0 },
    BodySpec { id: "despina", name: "Despina", parent: Some("neptune"), naif_id: 805, radius_km: 75.0 },
    BodySpec { id: "galatea", name: "Galatea", parent: Some("neptune"), naif_id: 806, radius_km: 88.0 },
    BodySpec { id: "larissa", name: "Larissa", parent: Some("neptune"), naif_id: 807, radius_km: 97.0 },
    BodySpec { id: "proteus", name: "Proteus", parent: Some("neptune"), naif_id: 808, radius_km: 210.0 },
    BodySpec { id: "halimede", name: "Halimede", parent: Some("neptune"), naif_id: 809, radius_km: 31.0 },
    BodySpec { id: "psamathe", name: "Psamathe", parent: Some("neptune"), naif_id: 810, radius_km: 20.0 },
    BodySpec { id: "sao", name: "Sao", parent: Some("neptune"), naif_id: 811, radius_km: 22.0 },
    BodySpec { id: "laomedeia", name: "Laomedeia", parent: Some("neptune"), naif_id: 812, radius_km: 21.0 },
    BodySpec { id: "neso", name: "Neso", parent: Some("neptune"), naif_id: 813, radius_km: 30.0 },
    BodySpec { id: "hippocamp", name: "Hippocamp", parent: Some("neptune"), naif_id: 814, radius_km: 17.4 },
    BodySpec { id: "nix", name: "Nix", parent: Some("pluto"), naif_id: 902, radius_km: 23.0 },
    BodySpec { id: "hydra", name: "Hydra", parent: Some("pluto"), naif_id: 903, radius_km: 26.0 },
    BodySpec { id: "kerberos", name: "Kerberos", parent: Some("pluto"), naif_id: 904, radius_km: 6.0 },
    BodySpec { id: "styx", name: "Styx", parent: Some("pluto"), naif_id: 905, radius_km: 5.0 },
];

pub struct BodyCatalog;

impl BodyCatalog {
    pub const fn all() -> &'static [BodySpec] {
        BODIES
    }

    pub fn get(id: &str) -> Option<&'static BodySpec> {
        BODIES.iter().find(|body| body.id == id)
    }

    pub fn by_name(name: &str) -> Option<&'static BodySpec> {
        BODIES.iter().find(|body| body.name == name)
    }

    /// Catalogue row for a NAIF integer id, the identity shared with SPICE kernels and [`BodyId`].
    pub fn by_naif_id(naif_id: i32) -> Option<&'static BodySpec> {
        let body = by_naif_id_untraced(naif_id);
        stkcraft_trace::function_result(
            "ephem::BodyCatalog::by_naif_id",
            || stkcraft_trace::json!({"input": {"naif_id": naif_id}, "output": {"catalog_id": body.map(|body| body.id)}}),
        );
        body
    }

    pub fn planets() -> impl Iterator<Item = &'static BodySpec> {
        BODIES.iter().filter(|body| body.is_planet())
    }

    pub fn dwarf_planets() -> impl Iterator<Item = &'static BodySpec> {
        BODIES.iter().filter(|body| body.is_dwarf_planet())
    }

    pub fn satellites() -> impl Iterator<Item = &'static BodySpec> {
        BODIES.iter().filter(|body| body.is_satellite())
    }

    pub fn children(parent: &str) -> impl Iterator<Item = &'static BodySpec> {
        BODIES.iter().filter(move |body| body.parent == Some(parent))
    }
}

impl BodyId {
    /// Look up the 164-row catalogue row for one of the 32 strongly typed hierarchy bodies by NAIF id.
    pub fn catalog_body(self) -> Option<&'static BodySpec> {
        let body = by_naif_id_untraced(self.naif_id());
        stkcraft_trace::function_result("ephem::BodyId::catalog_body", || {
            stkcraft_trace::json!({"input": {"naif_id": self.naif_id()}, "output": {
                "catalog_id": body.map(|entry|entry.id), "name":body.map(|entry|entry.name),
                "parent":body.and_then(|entry|entry.parent), "radius_km":body.map(|entry|entry.radius_km)
            }, "error":body.is_none()})
        });
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use stkcraft_trace::{Sink, Value};

    #[test]
    fn naif_ids_and_names_are_unique_and_typed_parents_agree() {
        let mut naif_ids: Vec<i32> = BODIES.iter().map(|body| body.naif_id).collect();
        naif_ids.sort_unstable();
        naif_ids.dedup();
        assert_eq!(naif_ids.len(), BODIES.len(), "catalogue NAIF ids must be unique");
        let mut names: Vec<&str> = BODIES.iter().map(|body| body.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), BODIES.len(), "catalogue names must be unique");
        for id in BodyId::ALL {
            assert_eq!(BodyId::from_naif_id(id.naif_id()), Some(id));
            let entry = id.catalog_body().unwrap_or_else(|| panic!("missing catalog row for {id:?}"));
            assert_eq!(entry.naif_id, id.naif_id());
            assert_eq!(BodyCatalog::by_naif_id(id.naif_id()).map(|body| body.id), Some(entry.id));
            let typed_parent = id.parent().and_then(BodyId::catalog_body).map(|parent| parent.id);
            assert_eq!(typed_parent, entry.parent, "{id:?}: typed and catalogue parents disagree");
            let chain = id.chain();
            assert_eq!(chain.first(), Some(&BodyId::Sun), "{id:?}");
            assert_eq!(chain.last(), Some(&id));
            assert!(chain.len() <= 3, "{id:?}: {chain:?}");
        }
        for unknown in [0, -1, 3, 4, 609, i32::MAX] {
            assert_eq!(BodyId::from_naif_id(unknown), None, "{unknown}");
        }
        assert_eq!(BodyCatalog::by_naif_id(609).map(|body| body.id), Some("phoebe"));
        assert!(BodyCatalog::by_naif_id(0).is_none());
    }

    #[test]
    fn typed_catalog_is_a_lossless_projection_of_the_hierarchy() {
        let mut typed = 0;
        for entry in BodyCatalog::all() {
            if let Some(body) = entry.body_id() {
                typed += 1;
                assert_eq!(entry.id, body.catalog_id());
                assert_eq!(entry.name, body.name());
                assert_eq!(entry.parent, body.parent().map(BodyId::catalog_id));
                assert_eq!(entry.radius_km.to_bits(), body.radius_km().to_bits());
                assert_eq!(entry.id, entry.name.to_ascii_lowercase());
                assert_eq!(BodyId::parse(entry.id), Some(body));
            }
        }
        assert_eq!(typed, BodyId::ALL.len());
        assert_eq!(BodyCatalog::all().len(), 164);
        assert!(BodyId::parse("phoebe").is_none());
    }

    #[test]
    fn typed_identity_follows_the_naif_id_not_the_display_name() {
        let renamed = BodySpec { id: "titan", name: "Saturn VI", parent: Some("saturn"), naif_id: 606, radius_km: 2_574.7 };
        assert_eq!(renamed.body_id(), Some(BodyId::Titan));
        let impostor = BodySpec { id: "impostor", name: "Titan", parent: None, naif_id: 99_999, radius_km: 1.0 };
        assert_eq!(impostor.body_id(), None);
    }

    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);

    impl Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn identity_lookups_trace_found_and_missing_results() {
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert_eq!(BodyId::from_naif_id(606), Some(BodyId::Titan));
        assert_eq!(BodyId::from_naif_id(609), None);
        assert_eq!(BodyCatalog::by_naif_id(609).map(|body| body.id), Some("phoebe"));
        assert!(BodyCatalog::by_naif_id(0).is_none());
        assert_eq!(BodyId::Titan.catalog_body().map(|body| body.id), Some("titan"));
        assert_eq!(BodyCatalog::get("phoebe").and_then(BodySpec::body_id), None);
        assert_eq!(BodyId::Moon.chain(), vec![BodyId::Sun, BodyId::Earth, BodyId::Moon]);
        drop(guard);
        let records = sink.0.lock().unwrap();
        let named = |name: &str| records.iter().filter(|record| record["function"] == name).cloned().collect::<Vec<_>>();
        let from_naif = named("ephem::BodyId::from_naif_id");
        assert_eq!(from_naif.len(), 2);
        assert_eq!(from_naif[0]["output"]["body"], "Titan");
        assert!(from_naif[1]["output"]["body"].is_null());
        let by_naif = named("ephem::BodyCatalog::by_naif_id");
        assert_eq!(by_naif[0]["output"]["catalog_id"], "phoebe");
        assert!(by_naif[1]["output"]["catalog_id"].is_null());
        let projection = &named("ephem::BodyId::catalog_body")[0]["output"];
        assert_eq!(projection["catalog_id"], "titan");
        assert_eq!(projection["parent"], "saturn");
        assert_eq!(projection["name"], "Titan");
        assert_eq!(projection["radius_km"], 2574.7);
        let body_id = named("ephem::BodySpec::body_id");
        assert_eq!(body_id[0]["input"]["naif_id"], 609);
        assert!(body_id[0]["output"]["body"].is_null());
        assert_eq!(named("ephem::BodyId::chain")[0]["output"]["chain_naif_ids"], stkcraft_trace::json!([10, 399, 301]));
    }

    #[test]
    fn catalog_hosts_and_quality_match_physical_hierarchy() {
        assert_eq!(BodyCatalog::get("earth").unwrap().parent, Some("sun"));
        assert_eq!(BodyCatalog::get("pluto").unwrap().parent, Some("sun"));
        assert_eq!(BodyCatalog::get("pluto").unwrap().ephemeris_status(), "unavailable");
    }

    #[test]
    fn catalogue_count_hierarchy_and_ids_are_consistent() {
        assert_eq!(BODIES.len(), 164);
        let mut ids: Vec<&str> = BODIES.iter().map(|body| body.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), BODIES.len(), "catalogue ids must be unique");
        assert_eq!(BodyCatalog::planets().count(), 8);
        assert_eq!(BodyCatalog::dwarf_planets().count(), 1);
        assert_eq!(BodyCatalog::satellites().count(), 154);
        assert!(BodyCatalog::get("earth").is_some());
        assert!(BodyCatalog::get("jupiter").is_some());
        assert!(BodyCatalog::get("titan").is_some());
        assert_eq!(BodyCatalog::get("titan").and_then(BodySpec::body_id), Some(BodyId::Titan));
        assert!(BodyCatalog::get("phoebe").and_then(BodySpec::body_id).is_none(), "Phoebe is not one of the 32 typed bodies");
        assert_eq!(BodyCatalog::get("mars").and_then(BodySpec::body_id), Some(BodyId::Mars));
        assert_eq!(BodyId::Moon.catalog_body().map(|body| body.id), Some("moon"));
        assert_eq!(BodyCatalog::children("saturn").count(), 53);
        assert_eq!(BodyId::ALL.len(), 32);
        for id in BodyId::ALL {
            let entry = id.catalog_body().unwrap_or_else(|| panic!("missing catalog row for {id:?}"));
            assert_eq!(entry.body_id(), Some(id));
        }
        assert!(BodyCatalog::get("phoebe").is_some());
    }

    #[test]
    fn physical_fields_are_present_for_every_row() {
        for body in BODIES {
            assert!(!body.id.is_empty());
            assert!(!body.name.is_empty());
            assert!(body.naif_id > 0, "{} has no NAIF id", body.id);
            assert!(body.radius_km.is_finite() && body.radius_km > 0.0, "{} has no radius", body.id);
            if let Some(parent) = body.parent {
                assert!(BodyCatalog::get(parent).is_some(), "{} parent {parent} missing", body.id);
            }
        }
    }
}
