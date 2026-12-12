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
        let __trace = stkcraft_trace::begin("ephem::catalog::is_planet", || serde_json::json!({"body":self.id}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| matches!(self.id, "mercury" | "venus" | "earth" | "mars" | "jupiter" | "saturn" | "uranus" | "neptune"))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"result":value})
        });
        __result
    }

    pub fn is_dwarf_planet(&self) -> bool {
        let __trace = stkcraft_trace::begin("ephem::catalog::is_dwarf_planet", || serde_json::json!({"body":self.id}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.id == "pluto")();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"result":value})
        });
        __result
    }

    pub fn is_solar_system_body(&self) -> bool {
        let __trace = stkcraft_trace::begin("ephem::catalog::is_solar_system_body", || serde_json::json!({"body":self.id}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.is_planet() || self.is_dwarf_planet())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"result":value})
        });
        __result
    }

    pub fn is_satellite(&self) -> bool {
        let __trace = stkcraft_trace::begin("ephem::catalog::is_satellite", || serde_json::json!({"body":self.id,"parent":self.parent}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.parent.is_some() && !self.is_solar_system_body())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"result":value})
        });
        __result
    }

    pub fn ephemeris_status(&self) -> &'static str {
        let __trace = stkcraft_trace::begin("ephem::catalog::ephemeris_status", || serde_json::json!({"body":self.id}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if self.body_id().is_some_and(|body| body.ephem_body().is_some()) { "analytic" } else { "unavailable" }
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"status":value})
        });
        __result
    }

    /// The strongly typed 32-body hierarchy entry, when this catalogue row is one of its members.
    pub fn body_id(&self) -> Option<BodyId> {
        let __trace = stkcraft_trace::begin("ephem::catalog::body_id", || serde_json::json!({"body":self.id}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| BodyId::parse(self.name))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"body":value.map(|v|v.name())})
        });
        __result
    }
}

pub const BODIES: &[BodySpec] = &[
    BodySpec { id: "sun", name: "Sun", parent: None, naif_id: 10, radius_km: 695_700.0 },
    BodySpec { id: "mercury", name: "Mercury", parent: Some("sun"), naif_id: 199, radius_km: 2439.7 },
    BodySpec { id: "venus", name: "Venus", parent: Some("sun"), naif_id: 299, radius_km: 6051.8 },
    BodySpec { id: "earth", name: "Earth", parent: Some("sun"), naif_id: 399, radius_km: 6_378.137 },
    BodySpec { id: "mars", name: "Mars", parent: Some("sun"), naif_id: 499, radius_km: 3389.5 },
    BodySpec { id: "jupiter", name: "Jupiter", parent: Some("sun"), naif_id: 599, radius_km: 69_911.0 },
    BodySpec { id: "saturn", name: "Saturn", parent: Some("sun"), naif_id: 699, radius_km: 58_232.0 },
    BodySpec { id: "uranus", name: "Uranus", parent: Some("sun"), naif_id: 799, radius_km: 25_362.0 },
    BodySpec { id: "neptune", name: "Neptune", parent: Some("sun"), naif_id: 899, radius_km: 24_622.0 },
    BodySpec { id: "pluto", name: "Pluto", parent: Some("sun"), naif_id: 999, radius_km: 1188.3 },
    BodySpec { id: "moon", name: "Moon", parent: Some("earth"), naif_id: 301, radius_km: 1_737.4 },
    BodySpec { id: "phobos", name: "Phobos", parent: Some("mars"), naif_id: 401, radius_km: 11.3 },
    BodySpec { id: "deimos", name: "Deimos", parent: Some("mars"), naif_id: 402, radius_km: 6.2 },
    BodySpec { id: "io", name: "Io", parent: Some("jupiter"), naif_id: 501, radius_km: 1_821.6 },
    BodySpec { id: "europa", name: "Europa", parent: Some("jupiter"), naif_id: 502, radius_km: 1_560.8 },
    BodySpec { id: "ganymede", name: "Ganymede", parent: Some("jupiter"), naif_id: 503, radius_km: 2_634.1 },
    BodySpec { id: "callisto", name: "Callisto", parent: Some("jupiter"), naif_id: 504, radius_km: 2_410.3 },
    BodySpec { id: "mimas", name: "Mimas", parent: Some("saturn"), naif_id: 601, radius_km: 198.2 },
    BodySpec { id: "enceladus", name: "Enceladus", parent: Some("saturn"), naif_id: 602, radius_km: 252.1 },
    BodySpec { id: "tethys", name: "Tethys", parent: Some("saturn"), naif_id: 603, radius_km: 531.1 },
    BodySpec { id: "dione", name: "Dione", parent: Some("saturn"), naif_id: 604, radius_km: 561.4 },
    BodySpec { id: "rhea", name: "Rhea", parent: Some("saturn"), naif_id: 605, radius_km: 763.8 },
    BodySpec { id: "titan", name: "Titan", parent: Some("saturn"), naif_id: 606, radius_km: 2_574.7 },
    BodySpec { id: "hyperion", name: "Hyperion", parent: Some("saturn"), naif_id: 607, radius_km: 135.0 },
    BodySpec { id: "iapetus", name: "Iapetus", parent: Some("saturn"), naif_id: 608, radius_km: 734.5 },
    BodySpec { id: "miranda", name: "Miranda", parent: Some("uranus"), naif_id: 705, radius_km: 235.8 },
    BodySpec { id: "ariel", name: "Ariel", parent: Some("uranus"), naif_id: 701, radius_km: 578.9 },
    BodySpec { id: "umbriel", name: "Umbriel", parent: Some("uranus"), naif_id: 702, radius_km: 584.7 },
    BodySpec { id: "titania", name: "Titania", parent: Some("uranus"), naif_id: 703, radius_km: 788.9 },
    BodySpec { id: "oberon", name: "Oberon", parent: Some("uranus"), naif_id: 704, radius_km: 761.4 },
    BodySpec { id: "triton", name: "Triton", parent: Some("neptune"), naif_id: 801, radius_km: 1_353.4 },
    BodySpec { id: "charon", name: "Charon", parent: Some("pluto"), naif_id: 901, radius_km: 606.0 },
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
        let __trace = stkcraft_trace::begin("ephem::catalog::get", || serde_json::json!({"id_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| BODIES.iter().find(|body| body.id == id))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Some(v) => serde_json::json!({"present":true,"body":v.id,"parent":v.parent,"naif_id":v.naif_id,"radius_km":v.radius_km}),
                None => serde_json::json!({"present":false}),
            }
        });
        __result
    }

    pub fn by_name(name: &str) -> Option<&'static BodySpec> {
        let __trace = stkcraft_trace::begin("ephem::catalog::by_name", || serde_json::json!({"name_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| BODIES.iter().find(|body| body.name == name))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Some(v) => serde_json::json!({"present":true,"body":v.id,"parent":v.parent,"naif_id":v.naif_id,"radius_km":v.radius_km}),
                None => serde_json::json!({"present":false}),
            }
        });
        __result
    }

    pub fn planets() -> impl Iterator<Item = &'static BodySpec> {
        let __trace = stkcraft_trace::begin("ephem::catalog::planets", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| BODIES.iter().filter(|body| body.is_planet()))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"iterator":"deferred","size_hint":value.size_hint()})
        });
        __result
    }

    pub fn dwarf_planets() -> impl Iterator<Item = &'static BodySpec> {
        let __trace = stkcraft_trace::begin("ephem::catalog::dwarf_planets", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| BODIES.iter().filter(|body| body.is_dwarf_planet()))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"iterator":"deferred","size_hint":value.size_hint()})
        });
        __result
    }

    pub fn satellites() -> impl Iterator<Item = &'static BodySpec> {
        let __trace = stkcraft_trace::begin("ephem::catalog::satellites", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| BODIES.iter().filter(|body| body.is_satellite()))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"iterator":"deferred","size_hint":value.size_hint()})
        });
        __result
    }

    pub fn children(parent: &str) -> impl Iterator<Item = &'static BodySpec> {
        let __trace = stkcraft_trace::begin("ephem::catalog::children", || serde_json::json!({"parent_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| BODIES.iter().filter(move |body| body.parent == Some(parent)))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"iterator":"deferred","size_hint":value.size_hint()})
        });
        __result
    }
}

impl BodyId {
    /// Look up the 164-row catalogue row for one of the 32 strongly typed hierarchy bodies.
    pub fn catalog_body(self) -> Option<&'static BodySpec> {
        let __trace = stkcraft_trace::begin("ephem::catalog::catalog_body", || serde_json::json!({"body":self.name()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| BodyCatalog::get(self.name().to_ascii_lowercase().as_str()))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Some(v) => serde_json::json!({"present":true,"body":v.id,"parent":v.parent,"naif_id":v.naif_id,"radius_km":v.radius_km}),
                None => serde_json::json!({"present":false}),
            }
        });
        __result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_hosts_and_quality_match_physical_hierarchy() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::catalog::catalog_hosts_and_quality_match_physical_hierarchy", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(BodyCatalog::get("earth").unwrap().parent, Some("sun"));
            assert_eq!(BodyCatalog::get("pluto").unwrap().parent, Some("sun"));
            assert_eq!(BodyCatalog::get("pluto").unwrap().ephemeris_status(), "unavailable");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn catalogue_count_hierarchy_and_ids_are_consistent() {
        let __trace =
            stkcraft_trace::begin("crates::ephem::src::catalog::catalogue_count_hierarchy_and_ids_are_consistent", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn physical_fields_are_present_for_every_row() {
        let __trace = stkcraft_trace::begin("crates::ephem::src::catalog::physical_fields_are_present_for_every_row", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for body in BODIES {
                assert!(!body.id.is_empty());
                assert!(!body.name.is_empty());
                assert!(body.naif_id > 0, "{} has no NAIF id", body.id);
                assert!(body.radius_km.is_finite() && body.radius_km > 0.0, "{} has no radius", body.id);
                if let Some(parent) = body.parent {
                    assert!(BodyCatalog::get(parent).is_some(), "{} parent {parent} missing", body.id);
                }
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
