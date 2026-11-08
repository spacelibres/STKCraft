//! Software renderer: builds 2D/3D primitives independent of the UI toolkit and writes PNGs.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod solar_system;
mod textures;
pub use solar_system::{build_solar_system, solar_system_body_screen_position};

use std::collections::HashMap;
use std::path::Path;

use image::{Rgba, RgbaImage};
use stkcraft_ephem::{BodyFrame as EphemBodyFrame, Origin};
use stkcraft_frames::gmst;
use stkcraft_math::Vec3;
use stkcraft_scenario::{BodyId, Boresight, Propagator, Scenario, SensorFov};
use stkcraft_time::TaiSeconds;
use thiserror::Error;

pub const EARTH_RADIUS_KM: f64 = 6378.137;
pub const MOON_RADIUS_KM: f64 = 1737.4;
pub const SUN_RADIUS_KM: f64 = 695_700.0;
pub const AU_KM: f64 = 149_597_870.7;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid render size")]
    Size,
}

/// Approximate circular satellite orbit used by the renderer. This is explicitly not SPK data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitApprox {
    pub semi_major_km: f64,
    pub period_days: f64,
    pub phase_rad: f64,
    pub inclination_rad: f64,
}

/// One physically named body in the render catalog.
#[derive(Clone, Debug)]
pub struct BodySpec {
    pub id: &'static str,
    pub name: &'static str,
    pub parent: Option<&'static str>,
    pub naif_id: i32,
    pub radius_km: f64,
    pub texture: Option<&'static str>,
    pub color: [u8; 3],
    pub orbit: Option<OrbitApprox>,
}

impl BodySpec {
    pub fn is_planet(&self) -> bool {
        self.parent.is_none() && self.id != "sun" && self.id != "pluto"
    }

    pub fn is_dwarf_planet(&self) -> bool {
        self.id == "pluto"
    }

    pub fn is_solar_system_body(&self) -> bool {
        self.is_planet() || self.is_dwarf_planet()
    }

    pub fn is_satellite(&self) -> bool {
        self.parent.is_some()
    }

    /// Analytic ephemeris, approximate circular orbit, or unavailable.
    pub fn ephemeris_status(&self) -> &'static str {
        if self.id == "sun" || self.id == "earth" || self.id == "moon" || self.is_planet() || self.is_dwarf_planet() {
            "analytic"
        } else if self.orbit.is_some() {
            "approximate"
        } else {
            "unavailable"
        }
    }
}

pub struct BodyCatalog;

pub const BODIES: &[BodySpec] = &[
    BodySpec {
        id: "sun",
        name: "Sun",
        parent: None,
        naif_id: 10,
        radius_km: SUN_RADIUS_KM,
        texture: Some("assets/textures/sun.jpg"),
        color: [255, 220, 120],
        orbit: None,
    },
    BodySpec {
        id: "mercury",
        name: "Mercury",
        parent: None,
        naif_id: 199,
        radius_km: 2439.7,
        texture: Some("assets/textures/mercury.jpg"),
        color: [180, 170, 150],
        orbit: None,
    },
    BodySpec {
        id: "venus",
        name: "Venus",
        parent: None,
        naif_id: 299,
        radius_km: 6051.8,
        texture: Some("assets/textures/venus.jpg"),
        color: [230, 190, 120],
        orbit: None,
    },
    BodySpec {
        id: "earth",
        name: "Earth",
        parent: None,
        naif_id: 399,
        radius_km: EARTH_RADIUS_KM,
        texture: Some("assets/textures/earth.jpg"),
        color: [70, 120, 190],
        orbit: None,
    },
    BodySpec {
        id: "mars",
        name: "Mars",
        parent: None,
        naif_id: 499,
        radius_km: 3389.5,
        texture: Some("assets/textures/mars.jpg"),
        color: [210, 110, 80],
        orbit: None,
    },
    BodySpec {
        id: "jupiter",
        name: "Jupiter",
        parent: None,
        naif_id: 599,
        radius_km: 69_911.0,
        texture: Some("assets/textures/jupiter.jpg"),
        color: [220, 180, 140],
        orbit: None,
    },
    BodySpec {
        id: "saturn",
        name: "Saturn",
        parent: None,
        naif_id: 699,
        radius_km: 58_232.0,
        texture: Some("assets/textures/saturn.jpg"),
        color: [220, 200, 150],
        orbit: None,
    },
    BodySpec {
        id: "uranus",
        name: "Uranus",
        parent: None,
        naif_id: 799,
        radius_km: 25_362.0,
        texture: Some("assets/textures/uranus.jpg"),
        color: [170, 220, 225],
        orbit: None,
    },
    BodySpec {
        id: "neptune",
        name: "Neptune",
        parent: None,
        naif_id: 899,
        radius_km: 24_622.0,
        texture: Some("assets/textures/neptune.jpg"),
        color: [90, 130, 220],
        orbit: None,
    },
    BodySpec {
        id: "pluto",
        name: "Pluto",
        parent: None,
        naif_id: 999,
        radius_km: 1188.3,
        texture: Some("assets/textures/pluto.jpg"),
        color: [190, 170, 150],
        orbit: Some(OrbitApprox { semi_major_km: 5_906_380_000.0, period_days: 90_560.0, phase_rad: 0.7, inclination_rad: 0.30 }),
    },
    BodySpec {
        id: "moon",
        name: "Moon",
        parent: Some("earth"),
        naif_id: 301,
        radius_km: MOON_RADIUS_KM,
        texture: Some("assets/textures/moon.jpg"),
        color: [190, 190, 198],
        orbit: Some(OrbitApprox { semi_major_km: 384_400.0, period_days: 27.321661, phase_rad: 0.2, inclination_rad: 0.089 }),
    },
    BodySpec {
        id: "phobos",
        name: "Phobos",
        parent: Some("mars"),
        naif_id: 401,
        radius_km: 11.3,
        texture: Some("assets/textures/phobos.jpg"),
        color: [145, 130, 120],
        orbit: Some(OrbitApprox { semi_major_km: 9_376.0, period_days: 0.31891, phase_rad: 0.4, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "deimos",
        name: "Deimos",
        parent: Some("mars"),
        naif_id: 402,
        radius_km: 6.2,
        texture: Some("assets/textures/deimos.jpg"),
        color: [155, 140, 125],
        orbit: Some(OrbitApprox { semi_major_km: 23_463.0, period_days: 1.26244, phase_rad: 1.9, inclination_rad: 0.03 }),
    },
    BodySpec {
        id: "io",
        name: "Io",
        parent: Some("jupiter"),
        naif_id: 501,
        radius_km: 1_821.6,
        texture: Some("assets/textures/io.jpg"),
        color: [230, 210, 120],
        orbit: Some(OrbitApprox { semi_major_km: 421_700.0, period_days: 1.769138, phase_rad: 0.3, inclination_rad: 0.01 }),
    },
    BodySpec {
        id: "europa",
        name: "Europa",
        parent: Some("jupiter"),
        naif_id: 502,
        radius_km: 1_560.8,
        texture: Some("assets/textures/europa.jpg"),
        color: [210, 200, 180],
        orbit: Some(OrbitApprox { semi_major_km: 671_034.0, period_days: 3.551181, phase_rad: 1.1, inclination_rad: 0.01 }),
    },
    BodySpec {
        id: "ganymede",
        name: "Ganymede",
        parent: Some("jupiter"),
        naif_id: 503,
        radius_km: 2_634.1,
        texture: Some("assets/textures/ganymede.jpg"),
        color: [170, 160, 150],
        orbit: Some(OrbitApprox { semi_major_km: 1_070_412.0, period_days: 7.154553, phase_rad: 2.1, inclination_rad: 0.01 }),
    },
    BodySpec {
        id: "callisto",
        name: "Callisto",
        parent: Some("jupiter"),
        naif_id: 504,
        radius_km: 2_410.3,
        texture: Some("assets/textures/callisto.jpg"),
        color: [120, 110, 105],
        orbit: Some(OrbitApprox { semi_major_km: 1_882_709.0, period_days: 16.689018, phase_rad: 3.0, inclination_rad: 0.01 }),
    },
    BodySpec {
        id: "mimas",
        name: "Mimas",
        parent: Some("saturn"),
        naif_id: 601,
        radius_km: 198.2,
        texture: Some("assets/textures/mimas.jpg"),
        color: [200, 200, 195],
        orbit: Some(OrbitApprox { semi_major_km: 185_539.0, period_days: 0.942422, phase_rad: 0.2, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "enceladus",
        name: "Enceladus",
        parent: Some("saturn"),
        naif_id: 602,
        radius_km: 252.1,
        texture: Some("assets/textures/enceladus.jpg"),
        color: [230, 230, 225],
        orbit: Some(OrbitApprox { semi_major_km: 237_948.0, period_days: 1.370218, phase_rad: 1.0, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "tethys",
        name: "Tethys",
        parent: Some("saturn"),
        naif_id: 603,
        radius_km: 531.1,
        texture: Some("assets/textures/tethys.jpg"),
        color: [200, 200, 195],
        orbit: Some(OrbitApprox { semi_major_km: 294_619.0, period_days: 1.887802, phase_rad: 1.8, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "dione",
        name: "Dione",
        parent: Some("saturn"),
        naif_id: 604,
        radius_km: 561.4,
        texture: Some("assets/textures/dione.jpg"),
        color: [190, 190, 185],
        orbit: Some(OrbitApprox { semi_major_km: 377_396.0, period_days: 2.736915, phase_rad: 2.6, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "rhea",
        name: "Rhea",
        parent: Some("saturn"),
        naif_id: 605,
        radius_km: 763.8,
        texture: Some("assets/textures/rhea.jpg"),
        color: [180, 180, 175],
        orbit: Some(OrbitApprox { semi_major_km: 527_108.0, period_days: 4.518212, phase_rad: 3.4, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "titan",
        name: "Titan",
        parent: Some("saturn"),
        naif_id: 606,
        radius_km: 2_574.7,
        texture: Some("assets/textures/titan.jpg"),
        color: [220, 160, 70],
        orbit: Some(OrbitApprox { semi_major_km: 1_221_870.0, period_days: 15.945421, phase_rad: 4.2, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "hyperion",
        name: "Hyperion",
        parent: Some("saturn"),
        naif_id: 607,
        radius_km: 135.0,
        texture: Some("assets/textures/hyperion.jpg"),
        color: [170, 160, 145],
        orbit: Some(OrbitApprox { semi_major_km: 1_481_010.0, period_days: 21.276609, phase_rad: 5.0, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "iapetus",
        name: "Iapetus",
        parent: Some("saturn"),
        naif_id: 608,
        radius_km: 734.5,
        texture: Some("assets/textures/iapetus.jpg"),
        color: [150, 140, 125],
        orbit: Some(OrbitApprox { semi_major_km: 3_560_820.0, period_days: 79.3215, phase_rad: 5.8, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "miranda",
        name: "Miranda",
        parent: Some("uranus"),
        naif_id: 705,
        radius_km: 235.8,
        texture: Some("assets/textures/miranda.jpg"),
        color: [170, 175, 180],
        orbit: Some(OrbitApprox { semi_major_km: 129_390.0, period_days: 1.413479, phase_rad: 0.5, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "ariel",
        name: "Ariel",
        parent: Some("uranus"),
        naif_id: 701,
        radius_km: 578.9,
        texture: Some("assets/textures/ariel.jpg"),
        color: [180, 185, 190],
        orbit: Some(OrbitApprox { semi_major_km: 190_900.0, period_days: 2.520379, phase_rad: 1.4, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "umbriel",
        name: "Umbriel",
        parent: Some("uranus"),
        naif_id: 702,
        radius_km: 584.7,
        texture: Some("assets/textures/umbriel.jpg"),
        color: [130, 135, 140],
        orbit: Some(OrbitApprox { semi_major_km: 266_000.0, period_days: 4.144177, phase_rad: 2.3, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "titania",
        name: "Titania",
        parent: Some("uranus"),
        naif_id: 703,
        radius_km: 788.9,
        texture: Some("assets/textures/titania.jpg"),
        color: [160, 160, 165],
        orbit: Some(OrbitApprox { semi_major_km: 436_300.0, period_days: 8.705872, phase_rad: 3.2, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "oberon",
        name: "Oberon",
        parent: Some("uranus"),
        naif_id: 704,
        radius_km: 761.4,
        texture: Some("assets/textures/oberon.jpg"),
        color: [145, 140, 140],
        orbit: Some(OrbitApprox { semi_major_km: 583_520.0, period_days: 13.463239, phase_rad: 4.1, inclination_rad: 0.02 }),
    },
    BodySpec {
        id: "triton",
        name: "Triton",
        parent: Some("neptune"),
        naif_id: 801,
        radius_km: 1_353.4,
        texture: Some("assets/textures/triton.jpg"),
        color: [190, 200, 210],
        orbit: Some(OrbitApprox { semi_major_km: 354_759.0, period_days: 5.876854, phase_rad: 2.0, inclination_rad: 0.28 }),
    },
    BodySpec {
        id: "charon",
        name: "Charon",
        parent: Some("pluto"),
        naif_id: 901,
        radius_km: 606.0,
        texture: Some("assets/textures/charon.jpg"),
        color: [170, 165, 160],
        orbit: Some(OrbitApprox { semi_major_km: 19_591.0, period_days: 6.387230, phase_rad: 0.9, inclination_rad: 0.0 }),
    },
    BodySpec {
        id: "amalthea",
        name: "Amalthea",
        parent: Some("jupiter"),
        naif_id: 505,
        radius_km: 83.5,
        texture: Some("assets/textures/amalthea.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 181365.0, period_days: 0.498, phase_rad: 5.341, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "himalia",
        name: "Himalia",
        parent: Some("jupiter"),
        naif_id: 506,
        radius_km: 85.0,
        texture: Some("assets/textures/himalia.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 11461000.0, period_days: 250.56, phase_rad: 1.382, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "elara",
        name: "Elara",
        parent: Some("jupiter"),
        naif_id: 507,
        radius_km: 43.0,
        texture: Some("assets/textures/elara.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "pasiphae",
        name: "Pasiphae",
        parent: Some("jupiter"),
        naif_id: 508,
        radius_km: 30.0,
        texture: Some("assets/textures/pasiphae.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "sinope",
        name: "Sinope",
        parent: Some("jupiter"),
        naif_id: 509,
        radius_km: 19.0,
        texture: Some("assets/textures/sinope.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "lysithea",
        name: "Lysithea",
        parent: Some("jupiter"),
        naif_id: 510,
        radius_km: 18.0,
        texture: Some("assets/textures/lysithea.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "carme",
        name: "Carme",
        parent: Some("jupiter"),
        naif_id: 511,
        radius_km: 23.0,
        texture: Some("assets/textures/carme.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "ananke",
        name: "Ananke",
        parent: Some("jupiter"),
        naif_id: 512,
        radius_km: 14.0,
        texture: Some("assets/textures/ananke.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "leda",
        name: "Leda",
        parent: Some("jupiter"),
        naif_id: 513,
        radius_km: 10.0,
        texture: Some("assets/textures/leda.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "thebe",
        name: "Thebe",
        parent: Some("jupiter"),
        naif_id: 514,
        radius_km: 49.3,
        texture: Some("assets/textures/thebe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "adrastea",
        name: "Adrastea",
        parent: Some("jupiter"),
        naif_id: 515,
        radius_km: 8.2,
        texture: Some("assets/textures/adrastea.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "metis",
        name: "Metis",
        parent: Some("jupiter"),
        naif_id: 516,
        radius_km: 21.5,
        texture: Some("assets/textures/metis.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "callirrhoe",
        name: "Callirrhoe",
        parent: Some("jupiter"),
        naif_id: 517,
        radius_km: 4.3,
        texture: Some("assets/textures/callirrhoe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "themisto",
        name: "Themisto",
        parent: Some("jupiter"),
        naif_id: 518,
        radius_km: 4.0,
        texture: Some("assets/textures/themisto.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "megaclite",
        name: "Megaclite",
        parent: Some("jupiter"),
        naif_id: 519,
        radius_km: 2.7,
        texture: Some("assets/textures/megaclite.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "taygete",
        name: "Taygete",
        parent: Some("jupiter"),
        naif_id: 520,
        radius_km: 2.5,
        texture: Some("assets/textures/taygete.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "chaldene",
        name: "Chaldene",
        parent: Some("jupiter"),
        naif_id: 521,
        radius_km: 1.9,
        texture: Some("assets/textures/chaldene.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "harpalyke",
        name: "Harpalyke",
        parent: Some("jupiter"),
        naif_id: 522,
        radius_km: 2.2,
        texture: Some("assets/textures/harpalyke.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "kalyke",
        name: "Kalyke",
        parent: Some("jupiter"),
        naif_id: 523,
        radius_km: 2.6,
        texture: Some("assets/textures/kalyke.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "iocaste",
        name: "Iocaste",
        parent: Some("jupiter"),
        naif_id: 524,
        radius_km: 2.6,
        texture: Some("assets/textures/iocaste.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "erinome",
        name: "Erinome",
        parent: Some("jupiter"),
        naif_id: 525,
        radius_km: 1.6,
        texture: Some("assets/textures/erinome.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "isonoe",
        name: "Isonoe",
        parent: Some("jupiter"),
        naif_id: 526,
        radius_km: 1.9,
        texture: Some("assets/textures/isonoe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "praxidike",
        name: "Praxidike",
        parent: Some("jupiter"),
        naif_id: 527,
        radius_km: 3.4,
        texture: Some("assets/textures/praxidike.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "autonoe",
        name: "Autonoe",
        parent: Some("jupiter"),
        naif_id: 528,
        radius_km: 2.0,
        texture: Some("assets/textures/autonoe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "thyone",
        name: "Thyone",
        parent: Some("jupiter"),
        naif_id: 529,
        radius_km: 2.0,
        texture: Some("assets/textures/thyone.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "hermippe",
        name: "Hermippe",
        parent: Some("jupiter"),
        naif_id: 530,
        radius_km: 2.0,
        texture: Some("assets/textures/hermippe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "aitne",
        name: "Aitne",
        parent: Some("jupiter"),
        naif_id: 531,
        radius_km: 1.5,
        texture: Some("assets/textures/aitne.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "eurydome",
        name: "Eurydome",
        parent: Some("jupiter"),
        naif_id: 532,
        radius_km: 1.5,
        texture: Some("assets/textures/eurydome.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "euanthe",
        name: "Euanthe",
        parent: Some("jupiter"),
        naif_id: 533,
        radius_km: 1.5,
        texture: Some("assets/textures/euanthe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "euporie",
        name: "Euporie",
        parent: Some("jupiter"),
        naif_id: 534,
        radius_km: 1.0,
        texture: Some("assets/textures/euporie.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "orthosie",
        name: "Orthosie",
        parent: Some("jupiter"),
        naif_id: 535,
        radius_km: 1.0,
        texture: Some("assets/textures/orthosie.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "sponde",
        name: "Sponde",
        parent: Some("jupiter"),
        naif_id: 536,
        radius_km: 1.0,
        texture: Some("assets/textures/sponde.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "kale",
        name: "Kale",
        parent: Some("jupiter"),
        naif_id: 537,
        radius_km: 1.0,
        texture: Some("assets/textures/kale.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "pasithee",
        name: "Pasithee",
        parent: Some("jupiter"),
        naif_id: 538,
        radius_km: 1.0,
        texture: Some("assets/textures/pasithee.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "hegemone",
        name: "Hegemone",
        parent: Some("jupiter"),
        naif_id: 539,
        radius_km: 1.5,
        texture: Some("assets/textures/hegemone.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "mneme",
        name: "Mneme",
        parent: Some("jupiter"),
        naif_id: 540,
        radius_km: 1.0,
        texture: Some("assets/textures/mneme.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "aoede",
        name: "Aoede",
        parent: Some("jupiter"),
        naif_id: 541,
        radius_km: 2.0,
        texture: Some("assets/textures/aoede.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "thelxinoe",
        name: "Thelxinoe",
        parent: Some("jupiter"),
        naif_id: 542,
        radius_km: 1.0,
        texture: Some("assets/textures/thelxinoe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "arche",
        name: "Arche",
        parent: Some("jupiter"),
        naif_id: 543,
        radius_km: 1.5,
        texture: Some("assets/textures/arche.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "kallichore",
        name: "Kallichore",
        parent: Some("jupiter"),
        naif_id: 544,
        radius_km: 1.0,
        texture: Some("assets/textures/kallichore.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "helike",
        name: "Helike",
        parent: Some("jupiter"),
        naif_id: 545,
        radius_km: 2.0,
        texture: Some("assets/textures/helike.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "carpo",
        name: "Carpo",
        parent: Some("jupiter"),
        naif_id: 546,
        radius_km: 1.5,
        texture: Some("assets/textures/carpo.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "eukelade",
        name: "Eukelade",
        parent: Some("jupiter"),
        naif_id: 547,
        radius_km: 2.0,
        texture: Some("assets/textures/eukelade.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "cyllene",
        name: "Cyllene",
        parent: Some("jupiter"),
        naif_id: 548,
        radius_km: 1.0,
        texture: Some("assets/textures/cyllene.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "kore",
        name: "Kore",
        parent: Some("jupiter"),
        naif_id: 549,
        radius_km: 1.0,
        texture: Some("assets/textures/kore.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "herse",
        name: "Herse",
        parent: Some("jupiter"),
        naif_id: 550,
        radius_km: 1.0,
        texture: Some("assets/textures/herse.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "dia",
        name: "Dia",
        parent: Some("jupiter"),
        naif_id: 551,
        radius_km: 2.0,
        texture: Some("assets/textures/dia.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "eirene",
        name: "Eirene",
        parent: Some("jupiter"),
        naif_id: 552,
        radius_km: 2.0,
        texture: Some("assets/textures/eirene.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "philophrosyne",
        name: "Philophrosyne",
        parent: Some("jupiter"),
        naif_id: 553,
        radius_km: 1.0,
        texture: Some("assets/textures/philophrosyne.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "eupheme",
        name: "Eupheme",
        parent: Some("jupiter"),
        naif_id: 554,
        radius_km: 1.0,
        texture: Some("assets/textures/eupheme.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "phoebe",
        name: "Phoebe",
        parent: Some("saturn"),
        naif_id: 609,
        radius_km: 106.5,
        texture: Some("assets/textures/phoebe.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 12948000.0, period_days: 550.3, phase_rad: 2.073, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "janus",
        name: "Janus",
        parent: Some("saturn"),
        naif_id: 610,
        radius_km: 89.5,
        texture: Some("assets/textures/janus.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 151460.0, period_days: 0.694, phase_rad: 4.398, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "epimetheus",
        name: "Epimetheus",
        parent: Some("saturn"),
        naif_id: 611,
        radius_km: 58.0,
        texture: Some("assets/textures/epimetheus.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 151410.0, period_days: 0.694, phase_rad: 0.440, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "helene",
        name: "Helene",
        parent: Some("saturn"),
        naif_id: 612,
        radius_km: 17.6,
        texture: Some("assets/textures/helene.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "telesto",
        name: "Telesto",
        parent: Some("saturn"),
        naif_id: 613,
        radius_km: 12.4,
        texture: Some("assets/textures/telesto.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "calypso",
        name: "Calypso",
        parent: Some("saturn"),
        naif_id: 614,
        radius_km: 10.7,
        texture: Some("assets/textures/calypso.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "atlas",
        name: "Atlas",
        parent: Some("saturn"),
        naif_id: 615,
        radius_km: 15.1,
        texture: Some("assets/textures/atlas.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "prometheus",
        name: "Prometheus",
        parent: Some("saturn"),
        naif_id: 616,
        radius_km: 43.1,
        texture: Some("assets/textures/prometheus.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "pandora",
        name: "Pandora",
        parent: Some("saturn"),
        naif_id: 617,
        radius_km: 40.7,
        texture: Some("assets/textures/pandora.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "pan",
        name: "Pan",
        parent: Some("saturn"),
        naif_id: 618,
        radius_km: 14.1,
        texture: Some("assets/textures/pan.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "ymir",
        name: "Ymir",
        parent: Some("saturn"),
        naif_id: 619,
        radius_km: 9.0,
        texture: Some("assets/textures/ymir.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "paaliaq",
        name: "Paaliaq",
        parent: Some("saturn"),
        naif_id: 620,
        radius_km: 11.0,
        texture: Some("assets/textures/paaliaq.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "tarvos",
        name: "Tarvos",
        parent: Some("saturn"),
        naif_id: 621,
        radius_km: 7.5,
        texture: Some("assets/textures/tarvos.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "ijiraq",
        name: "Ijiraq",
        parent: Some("saturn"),
        naif_id: 622,
        radius_km: 6.0,
        texture: Some("assets/textures/ijiraq.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "suttungr",
        name: "Suttungr",
        parent: Some("saturn"),
        naif_id: 623,
        radius_km: 3.5,
        texture: Some("assets/textures/suttungr.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "kiviuq",
        name: "Kiviuq",
        parent: Some("saturn"),
        naif_id: 624,
        radius_km: 8.0,
        texture: Some("assets/textures/kiviuq.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "mundilfari",
        name: "Mundilfari",
        parent: Some("saturn"),
        naif_id: 625,
        radius_km: 3.5,
        texture: Some("assets/textures/mundilfari.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "albiorix",
        name: "Albiorix",
        parent: Some("saturn"),
        naif_id: 626,
        radius_km: 16.0,
        texture: Some("assets/textures/albiorix.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "skathi",
        name: "Skathi",
        parent: Some("saturn"),
        naif_id: 627,
        radius_km: 4.0,
        texture: Some("assets/textures/skathi.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "erriapus",
        name: "Erriapus",
        parent: Some("saturn"),
        naif_id: 628,
        radius_km: 5.0,
        texture: Some("assets/textures/erriapus.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "siarnaq",
        name: "Siarnaq",
        parent: Some("saturn"),
        naif_id: 629,
        radius_km: 20.0,
        texture: Some("assets/textures/siarnaq.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "thrymr",
        name: "Thrymr",
        parent: Some("saturn"),
        naif_id: 630,
        radius_km: 3.5,
        texture: Some("assets/textures/thrymr.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "narvi",
        name: "Narvi",
        parent: Some("saturn"),
        naif_id: 631,
        radius_km: 3.5,
        texture: Some("assets/textures/narvi.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "methone",
        name: "Methone",
        parent: Some("saturn"),
        naif_id: 632,
        radius_km: 1.6,
        texture: Some("assets/textures/methone.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "pallene",
        name: "Pallene",
        parent: Some("saturn"),
        naif_id: 633,
        radius_km: 2.5,
        texture: Some("assets/textures/pallene.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "polydeuces",
        name: "Polydeuces",
        parent: Some("saturn"),
        naif_id: 634,
        radius_km: 1.3,
        texture: Some("assets/textures/polydeuces.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "daphnis",
        name: "Daphnis",
        parent: Some("saturn"),
        naif_id: 635,
        radius_km: 3.8,
        texture: Some("assets/textures/daphnis.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "aegir",
        name: "Aegir",
        parent: Some("saturn"),
        naif_id: 636,
        radius_km: 3.0,
        texture: Some("assets/textures/aegir.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "bebhionn",
        name: "Bebhionn",
        parent: Some("saturn"),
        naif_id: 637,
        radius_km: 3.0,
        texture: Some("assets/textures/bebhionn.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "bergelmir",
        name: "Bergelmir",
        parent: Some("saturn"),
        naif_id: 638,
        radius_km: 3.0,
        texture: Some("assets/textures/bergelmir.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "bestla",
        name: "Bestla",
        parent: Some("saturn"),
        naif_id: 639,
        radius_km: 3.5,
        texture: Some("assets/textures/bestla.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "farbauti",
        name: "Farbauti",
        parent: Some("saturn"),
        naif_id: 640,
        radius_km: 2.5,
        texture: Some("assets/textures/farbauti.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "fenrir",
        name: "Fenrir",
        parent: Some("saturn"),
        naif_id: 641,
        radius_km: 2.0,
        texture: Some("assets/textures/fenrir.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "fornjot",
        name: "Fornjot",
        parent: Some("saturn"),
        naif_id: 642,
        radius_km: 2.0,
        texture: Some("assets/textures/fornjot.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "hati",
        name: "Hati",
        parent: Some("saturn"),
        naif_id: 643,
        radius_km: 3.0,
        texture: Some("assets/textures/hati.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "hyrrokkin",
        name: "Hyrrokkin",
        parent: Some("saturn"),
        naif_id: 644,
        radius_km: 3.0,
        texture: Some("assets/textures/hyrrokkin.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "kari",
        name: "Kari",
        parent: Some("saturn"),
        naif_id: 645,
        radius_km: 3.0,
        texture: Some("assets/textures/kari.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "loge",
        name: "Loge",
        parent: Some("saturn"),
        naif_id: 646,
        radius_km: 3.0,
        texture: Some("assets/textures/loge.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "skoll",
        name: "Skoll",
        parent: Some("saturn"),
        naif_id: 647,
        radius_km: 3.0,
        texture: Some("assets/textures/skoll.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "surtur",
        name: "Surtur",
        parent: Some("saturn"),
        naif_id: 648,
        radius_km: 3.0,
        texture: Some("assets/textures/surtur.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "anthe",
        name: "Anthe",
        parent: Some("saturn"),
        naif_id: 649,
        radius_km: 0.9,
        texture: Some("assets/textures/anthe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "jarnsaxa",
        name: "Jarnsaxa",
        parent: Some("saturn"),
        naif_id: 650,
        radius_km: 3.0,
        texture: Some("assets/textures/jarnsaxa.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "greip",
        name: "Greip",
        parent: Some("saturn"),
        naif_id: 651,
        radius_km: 3.0,
        texture: Some("assets/textures/greip.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "tarqeq",
        name: "Tarqeq",
        parent: Some("saturn"),
        naif_id: 652,
        radius_km: 3.0,
        texture: Some("assets/textures/tarqeq.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "aegaeon",
        name: "Aegaeon",
        parent: Some("saturn"),
        naif_id: 653,
        radius_km: 0.3,
        texture: Some("assets/textures/aegaeon.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "puck",
        name: "Puck",
        parent: Some("uranus"),
        naif_id: 706,
        radius_km: 81.0,
        texture: Some("assets/textures/puck.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 86004.0, period_days: 0.762, phase_rad: 1.382, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "sycorax",
        name: "Sycorax",
        parent: Some("uranus"),
        naif_id: 707,
        radius_km: 75.0,
        texture: Some("assets/textures/sycorax.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 12179000.0, period_days: 1288.6, phase_rad: 3.707, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "portia",
        name: "Portia",
        parent: Some("uranus"),
        naif_id: 708,
        radius_km: 67.6,
        texture: Some("assets/textures/portia.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "juliet",
        name: "Juliet",
        parent: Some("uranus"),
        naif_id: 709,
        radius_km: 46.8,
        texture: Some("assets/textures/juliet.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "cressida",
        name: "Cressida",
        parent: Some("uranus"),
        naif_id: 710,
        radius_km: 39.8,
        texture: Some("assets/textures/cressida.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "rosalind",
        name: "Rosalind",
        parent: Some("uranus"),
        naif_id: 711,
        radius_km: 36.0,
        texture: Some("assets/textures/rosalind.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "belinda",
        name: "Belinda",
        parent: Some("uranus"),
        naif_id: 712,
        radius_km: 40.3,
        texture: Some("assets/textures/belinda.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "desdemona",
        name: "Desdemona",
        parent: Some("uranus"),
        naif_id: 713,
        radius_km: 32.0,
        texture: Some("assets/textures/desdemona.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "cordelia",
        name: "Cordelia",
        parent: Some("uranus"),
        naif_id: 714,
        radius_km: 20.1,
        texture: Some("assets/textures/cordelia.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "ophelia",
        name: "Ophelia",
        parent: Some("uranus"),
        naif_id: 715,
        radius_km: 21.4,
        texture: Some("assets/textures/ophelia.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "bianca",
        name: "Bianca",
        parent: Some("uranus"),
        naif_id: 716,
        radius_km: 25.7,
        texture: Some("assets/textures/bianca.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "caliban",
        name: "Caliban",
        parent: Some("uranus"),
        naif_id: 717,
        radius_km: 36.0,
        texture: Some("assets/textures/caliban.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "stephano",
        name: "Stephano",
        parent: Some("uranus"),
        naif_id: 718,
        radius_km: 16.0,
        texture: Some("assets/textures/stephano.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "trinculo",
        name: "Trinculo",
        parent: Some("uranus"),
        naif_id: 719,
        radius_km: 9.0,
        texture: Some("assets/textures/trinculo.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "francisco",
        name: "Francisco",
        parent: Some("uranus"),
        naif_id: 720,
        radius_km: 6.0,
        texture: Some("assets/textures/francisco.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "margaret",
        name: "Margaret",
        parent: Some("uranus"),
        naif_id: 721,
        radius_km: 10.0,
        texture: Some("assets/textures/margaret.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "ferdinand",
        name: "Ferdinand",
        parent: Some("uranus"),
        naif_id: 722,
        radius_km: 6.0,
        texture: Some("assets/textures/ferdinand.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "perdita",
        name: "Perdita",
        parent: Some("uranus"),
        naif_id: 723,
        radius_km: 13.0,
        texture: Some("assets/textures/perdita.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "mab",
        name: "Mab",
        parent: Some("uranus"),
        naif_id: 724,
        radius_km: 12.0,
        texture: Some("assets/textures/mab.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "cupid",
        name: "Cupid",
        parent: Some("uranus"),
        naif_id: 725,
        radius_km: 9.0,
        texture: Some("assets/textures/cupid.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "nereid",
        name: "Nereid",
        parent: Some("neptune"),
        naif_id: 802,
        radius_km: 170.0,
        texture: Some("assets/textures/nereid.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 5513400.0, period_days: 360.1, phase_rad: 4.649, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "naiad",
        name: "Naiad",
        parent: Some("neptune"),
        naif_id: 803,
        radius_km: 33.0,
        texture: Some("assets/textures/naiad.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "thalassa",
        name: "Thalassa",
        parent: Some("neptune"),
        naif_id: 804,
        radius_km: 41.0,
        texture: Some("assets/textures/thalassa.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "despina",
        name: "Despina",
        parent: Some("neptune"),
        naif_id: 805,
        radius_km: 75.0,
        texture: Some("assets/textures/despina.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "galatea",
        name: "Galatea",
        parent: Some("neptune"),
        naif_id: 806,
        radius_km: 88.0,
        texture: Some("assets/textures/galatea.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "larissa",
        name: "Larissa",
        parent: Some("neptune"),
        naif_id: 807,
        radius_km: 97.0,
        texture: Some("assets/textures/larissa.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "proteus",
        name: "Proteus",
        parent: Some("neptune"),
        naif_id: 808,
        radius_km: 210.0,
        texture: Some("assets/textures/proteus.jpg"),
        color: [170, 166, 158],
        orbit: Some(OrbitApprox { semi_major_km: 117647.0, period_days: 1.122, phase_rad: 6.032, inclination_rad: 0.05 }),
    },
    BodySpec {
        id: "halimede",
        name: "Halimede",
        parent: Some("neptune"),
        naif_id: 809,
        radius_km: 31.0,
        texture: Some("assets/textures/halimede.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "psamathe",
        name: "Psamathe",
        parent: Some("neptune"),
        naif_id: 810,
        radius_km: 20.0,
        texture: Some("assets/textures/psamathe.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "sao",
        name: "Sao",
        parent: Some("neptune"),
        naif_id: 811,
        radius_km: 22.0,
        texture: Some("assets/textures/sao.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "laomedeia",
        name: "Laomedeia",
        parent: Some("neptune"),
        naif_id: 812,
        radius_km: 21.0,
        texture: Some("assets/textures/laomedeia.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "neso",
        name: "Neso",
        parent: Some("neptune"),
        naif_id: 813,
        radius_km: 30.0,
        texture: Some("assets/textures/neso.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "hippocamp",
        name: "Hippocamp",
        parent: Some("neptune"),
        naif_id: 814,
        radius_km: 17.4,
        texture: Some("assets/textures/hippocamp.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "nix",
        name: "Nix",
        parent: Some("pluto"),
        naif_id: 902,
        radius_km: 23.0,
        texture: Some("assets/textures/nix.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "hydra",
        name: "Hydra",
        parent: Some("pluto"),
        naif_id: 903,
        radius_km: 26.0,
        texture: Some("assets/textures/hydra.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "kerberos",
        name: "Kerberos",
        parent: Some("pluto"),
        naif_id: 904,
        radius_km: 6.0,
        texture: Some("assets/textures/kerberos.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
    BodySpec {
        id: "styx",
        name: "Styx",
        parent: Some("pluto"),
        naif_id: 905,
        radius_km: 5.0,
        texture: Some("assets/textures/styx.jpg"),
        color: [170, 166, 158],
        orbit: None,
    },
];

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

/// Orbital camera: yaw around the polar axis, pitch above/below the equator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { yaw: 0.6, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 }
    }
}

/// Camera/view presets exposed by the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewPreset {
    Inertial,
    EarthFixed,
    TopDown,
}

impl ViewPreset {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inertial => "Inertial",
            Self::EarthFixed => "Earth-fixed",
            Self::TopDown => "Top-down",
        }
    }

    pub fn camera(self) -> Camera {
        match self {
            Self::Inertial => Camera { yaw: 0.6, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 },
            Self::EarthFixed => Camera { yaw: 0.0, pitch: 0.35, zoom: 1.0, pan_x: 0.0, pan_y: 0.0 },
            Self::TopDown => Camera { yaw: 0.0, pitch: 1.45, zoom: 1.1, pan_x: 0.0, pan_y: 0.0 },
        }
    }
}

impl Camera {
    /// Drag by a screen-space delta: horizontal changes yaw, vertical changes pitch.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.yaw = (self.yaw + dx * 0.008).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + dy * 0.008).clamp(-1.45, 1.45);
    }

    /// Exponential zoom: one wheel step is x1.4 / /1.4, clamped to [1e-4, 1e2].
    pub fn zoom_by(&mut self, amount: f32) {
        if !amount.is_finite() {
            return;
        }
        let steps = amount.clamp(-8.0, 8.0);
        let factor = 1.4_f32.powf(steps);
        self.zoom = (self.zoom * factor).clamp(1e-4, 1e2);
    }

    pub fn zoom_in(&mut self) {
        self.zoom_by(1.0);
    }

    pub fn zoom_out(&mut self) {
        self.zoom_by(-1.0);
    }

    /// Pan the projected scene in screen pixels.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.pan_x = (self.pan_x + dx).clamp(-4000.0, 4000.0);
        self.pan_y = (self.pan_y + dy).clamp(-4000.0, 4000.0);
    }

    pub fn preset(&mut self, preset: ViewPreset) {
        *self = preset.camera();
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub points: Vec<(f32, f32)>,
    pub color: [u8; 3],
    pub width: f32,
}

#[derive(Clone, Debug)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: [u8; 3],
}

/// A filled screen-space disk (used for the Earth and the 2D map background).
#[derive(Clone, Debug)]
pub struct Disk {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: [u8; 3],
}

/// A screen-space text label (satellite name, graticule tick). The UI draws it; the
/// PNG renderer ignores labels because it has no font stack.
#[derive(Clone, Debug)]
pub struct Label {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub color: [u8; 3],
}

/// RGBA raster attached to a scene rectangle for textured globes and backgrounds.
#[derive(Clone, Debug)]
pub struct SceneImage {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub image_width: u32,
    pub image_height: u32,
    pub rgba: Vec<u8>,
    pub background: bool,
}

/// Sidereal rotation period in days for a named body (display rotation only).
pub fn body_rotation_period_days(id: &str) -> Option<f64> {
    match id {
        "sun" => Some(25.38),
        "mercury" => Some(58.646),
        "venus" => Some(-243.025),
        "earth" => Some(0.99726968),
        "mars" => Some(1.025956),
        "jupiter" => Some(0.41354),
        "saturn" => Some(0.44401),
        "uranus" => Some(-0.71833),
        "neptune" => Some(0.67125),
        "pluto" => Some(-6.3872),
        "moon" => Some(27.321661),
        "phobos" => Some(0.31891),
        "deimos" => Some(1.26244),
        "io" => Some(1.769138),
        "europa" => Some(3.551181),
        "ganymede" => Some(7.154553),
        "callisto" => Some(16.689018),
        "titan" => Some(15.945421),
        "triton" => Some(-5.876854),
        "charon" => Some(6.387230),
        _ => None,
    }
}

/// Rotation angle for a body at a TAI time. Earth uses GMST when the view is ICRF-like.
pub fn body_rotation_rad(id: &str, tai: TaiSeconds, earth_fixed: bool) -> f64 {
    if id == "earth" {
        return if earth_fixed { 0.0 } else { gmst(tai) };
    }
    body_rotation_period_days(id).map(|days| std::f64::consts::TAU * tai.0 / (days * 86_400.0)).unwrap_or(0.0)
}

/// Backwards-compatible texture raster at zero rotation.
pub fn build_textured_globe(body_id: &str, camera: Camera, width: u32, height: u32, scale: f64) -> Option<SceneImage> {
    build_textured_globe_at(body_id, camera, width, height, scale, 0.0)
}

/// Build an RGBA textured sphere raster using spherical UVs, simple latitude texture bands,
/// Lambert lighting, night-side darkening and an atmospheric rim.
#[allow(clippy::too_many_arguments)]
pub fn build_textured_globe_at(body_id: &str, camera: Camera, width: u32, height: u32, scale: f64, rotation_rad: f64) -> Option<SceneImage> {
    let body = BodyCatalog::get(body_id)?;
    let (cx, cy, _) = project(Vec3::new(0.0, 0.0, 0.0), camera, width, height, scale);
    let radius = (scale * body.radius_km * f64::from(camera.zoom)) as f32;
    if !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let size = 256_u32;
    let mut rgba = vec![0_u8; (size * size * 4) as usize];
    let sun = Vec3::new(1.0, 0.2, 0.3).normalized().unwrap_or(Vec3::new(1.0, 0.0, 0.0));
    let seed = body.naif_id as u64;
    let texture = body.texture.and_then(textures::texture_bytes).and_then(|bytes| image::load_from_memory(bytes).ok()).map(|image| image.to_rgba8());
    for y in 0..size {
        for x in 0..size {
            let nx = (x as f32 / size as f32) * 2.0 - 1.0;
            let ny = 1.0 - (y as f32 / size as f32) * 2.0;
            let d2 = nx * nx + ny * ny;
            if d2 > 1.0 {
                continue;
            }
            let nz = (1.0 - d2).sqrt();
            // Rotate the screen-space normal back into world space so the texture is glued to
            // the sphere and follows camera yaw/pitch instead of staying screen-aligned.
            let (sy, cy) = (f64::from(camera.yaw)).sin_cos();
            let (sp, cp) = (f64::from(camera.pitch)).sin_cos();
            let vx = f64::from(nx);
            let vy = f64::from(ny);
            let vz = f64::from(nz);
            let y1 = vy * cp + vz * sp;
            let world_z = -vy * sp + vz * cp;
            let world_x = vx * cy + y1 * sy;
            let world_y = -vx * sy + y1 * cy;
            let lat = world_z.asin() as f32;
            let lon = world_y.atan2(world_x) as f32;
            let band = ((lat * 9.0 + lon * 3.0).sin() * 0.10) as f64 + (hash01(seed, (x / 5 + y / 3) as u64) - 0.5) * 0.10;
            let band = band as f32;
            let light = (nx * sun.x as f32 + ny * sun.y as f32 + nz * sun.z as f32).max(0.0);
            let brightness = 0.30 + 0.70 * light;
            let texture_lon = lon - rotation_rad as f32;
            let uv_x = ((texture_lon / std::f32::consts::TAU + 0.5).rem_euclid(1.0) * (size - 1) as f32) as u32;
            let uv_y = ((0.5 - lat / std::f32::consts::PI) * (size - 1) as f32).clamp(0.0, (size - 1) as f32) as u32;
            let sampled = texture.as_ref().map(|texture| {
                let tx = ((u64::from(uv_x) * u64::from(texture.width())) / u64::from(size)) as u32;
                let ty = ((u64::from(uv_y) * u64::from(texture.height())) / u64::from(size)) as u32;
                texture.get_pixel(tx.min(texture.width() - 1), ty.min(texture.height() - 1)).0
            });
            let base = sampled.map(|pixel| [pixel[0], pixel[1], pixel[2]]).unwrap_or(body.color);
            let index = ((y * size + x) * 4) as usize;
            rgba[index] = (f32::from(base[0]) * (1.0 + band) * brightness).clamp(0.0, 255.0) as u8;
            rgba[index + 1] = (f32::from(base[1]) * (1.0 + band) * brightness).clamp(0.0, 255.0) as u8;
            rgba[index + 2] = (f32::from(base[2]) * (1.0 + band) * brightness).clamp(0.0, 255.0) as u8;
            let rim = if d2 > 0.93 { ((d2 - 0.93) / 0.07).clamp(0.0, 1.0) * 0.55 } else { 0.0 };
            rgba[index + 3] = ((1.0 - rim) * 255.0) as u8;
        }
    }
    Some(SceneImage {
        x: cx - radius,
        y: cy - radius,
        width: radius * 2.0,
        height: radius * 2.0,
        image_width: size,
        image_height: size,
        rgba,
        background: false,
    })
}

/// Screen-space lighting hint for the procedural globe. The UI may ignore this field; the PNG
/// renderer uses it to shade the sphere and draw an atmospheric rim.
#[derive(Clone, Copy, Debug)]
pub struct GlobeShade {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    /// Sun direction in camera/view space.
    pub sun_view: Vec3,
    pub base: [u8; 3],
    pub lit: [u8; 3],
    pub atmosphere: Option<[u8; 3]>,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub disks: Vec<Disk>,
    pub lines: Vec<Line>,
    pub points: Vec<Point>,
    pub labels: Vec<Label>,
    /// Deterministic procedural stars drawn behind the Earth.
    pub stars: Vec<Point>,
    /// Screen-space globe lighting for the PNG renderer.
    pub globe_shade: Option<GlobeShade>,
    /// Textured globe and background rasters for the UI texture layer.
    pub images: Vec<SceneImage>,
    /// Human-readable status notes produced while building (e.g. unavailable ephemeris).
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SceneOptions {
    pub selected: Option<String>,
    pub label_avoidance: bool,
    pub scale_and_axes: bool,
    /// Optional axis triad. Off by default: the scene is a celestial view, not a CAD model.
    pub axes: bool,
    pub frame_selected: bool,
    /// Exact ICRF body positions (geocentric km) supplied by an SPK-backed engine or UI.
    pub body_positions: HashMap<String, Vec3>,
}

impl SceneOptions {
    pub fn new() -> Self {
        Self { selected: None, label_avoidance: true, scale_and_axes: true, axes: false, frame_selected: false, body_positions: HashMap::new() }
    }

    pub fn selected(mut self, name: impl Into<String>) -> Self {
        self.selected = Some(name.into());
        self
    }

    /// Replace a catalog body position with an exact SPK-derived geocentric ICRF position.
    pub fn with_body_position(mut self, id: impl Into<String>, position: Vec3) -> Self {
        self.body_positions.insert(id.into(), position);
        self
    }

    pub fn body_position(&self, id: &str) -> Option<Vec3> {
        self.body_positions.get(id).copied()
    }
}

/// Display frame requested by the UI. Earth-fixed ITRF rotates the object positions;
/// the remaining frames are reported as approximations until the M2 frame chain lands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayFrame {
    #[default]
    Icrf,
    J2000,
    Gcrf,
    Itrf,
    BodyFixed,
    Tod,
    Mod,
    Teme,
}

impl DisplayFrame {
    pub const ALL: [Self; 8] = [Self::Icrf, Self::J2000, Self::Gcrf, Self::Itrf, Self::BodyFixed, Self::Tod, Self::Mod, Self::Teme];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Icrf => "ICRF",
            Self::J2000 => "J2000",
            Self::Gcrf => "GCRF",
            Self::Itrf => "ITRF",
            Self::BodyFixed => "Body-fixed",
            Self::Tod => "TOD",
            Self::Mod => "MOD",
            Self::Teme => "TEME",
        }
    }

    pub const fn engine_code(self) -> &'static str {
        match self {
            Self::Icrf => "icrf",
            Self::J2000 => "j2000",
            Self::Gcrf => "gcrf",
            Self::Itrf => "itrf",
            Self::BodyFixed => "bodyfixed",
            Self::Tod => "tod",
            Self::Mod => "mod",
            Self::Teme => "teme",
        }
    }

    pub const fn is_earth_fixed(self) -> bool {
        matches!(self, Self::Itrf | Self::BodyFixed)
    }

    pub const fn is_central_body_fixed(self) -> bool {
        matches!(self, Self::Itrf | Self::BodyFixed)
    }
}

/// Central body requested by the UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CentralBody {
    #[default]
    Earth,
    Sun,
    Moon,
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
    Pluto,
    Phobos,
    Deimos,
    Io,
    Europa,
    Ganymede,
    Callisto,
    Mimas,
    Enceladus,
    Tethys,
    Dione,
    Rhea,
    Titan,
    Hyperion,
    Iapetus,
    Miranda,
    Ariel,
    Umbriel,
    Titania,
    Oberon,
    Triton,
    Charon,
}

impl CentralBody {
    pub const ALL: [Self; 32] = [
        Self::Earth,
        Self::Sun,
        Self::Moon,
        Self::Mercury,
        Self::Venus,
        Self::Mars,
        Self::Jupiter,
        Self::Saturn,
        Self::Uranus,
        Self::Neptune,
        Self::Pluto,
        Self::Phobos,
        Self::Deimos,
        Self::Io,
        Self::Europa,
        Self::Ganymede,
        Self::Callisto,
        Self::Mimas,
        Self::Enceladus,
        Self::Tethys,
        Self::Dione,
        Self::Rhea,
        Self::Titan,
        Self::Hyperion,
        Self::Iapetus,
        Self::Miranda,
        Self::Ariel,
        Self::Umbriel,
        Self::Titania,
        Self::Oberon,
        Self::Triton,
        Self::Charon,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Earth => "Earth",
            Self::Sun => "Sun",
            Self::Moon => "Moon",
            Self::Mercury => "Mercury",
            Self::Venus => "Venus",
            Self::Mars => "Mars",
            Self::Jupiter => "Jupiter",
            Self::Saturn => "Saturn",
            Self::Uranus => "Uranus",
            Self::Neptune => "Neptune",
            Self::Pluto => "Pluto",
            Self::Phobos => "Phobos",
            Self::Deimos => "Deimos",
            Self::Io => "Io",
            Self::Europa => "Europa",
            Self::Ganymede => "Ganymede",
            Self::Callisto => "Callisto",
            Self::Mimas => "Mimas",
            Self::Enceladus => "Enceladus",
            Self::Tethys => "Tethys",
            Self::Dione => "Dione",
            Self::Rhea => "Rhea",
            Self::Titan => "Titan",
            Self::Hyperion => "Hyperion",
            Self::Iapetus => "Iapetus",
            Self::Miranda => "Miranda",
            Self::Ariel => "Ariel",
            Self::Umbriel => "Umbriel",
            Self::Titania => "Titania",
            Self::Oberon => "Oberon",
            Self::Triton => "Triton",
            Self::Charon => "Charon",
        }
    }

    pub const fn engine_code(self) -> &'static str {
        match self {
            Self::Earth => "earth",
            Self::Sun => "sun",
            Self::Moon => "moon",
            Self::Mercury => "mercury",
            Self::Venus => "venus",
            Self::Mars => "mars",
            Self::Jupiter => "jupiter",
            Self::Saturn => "saturn",
            Self::Uranus => "uranus",
            Self::Neptune => "neptune",
            Self::Pluto => "pluto",
            Self::Phobos => "phobos",
            Self::Deimos => "deimos",
            Self::Io => "io",
            Self::Europa => "europa",
            Self::Ganymede => "ganymede",
            Self::Callisto => "callisto",
            Self::Mimas => "mimas",
            Self::Enceladus => "enceladus",
            Self::Tethys => "tethys",
            Self::Dione => "dione",
            Self::Rhea => "rhea",
            Self::Titan => "titan",
            Self::Hyperion => "hyperion",
            Self::Iapetus => "iapetus",
            Self::Miranda => "miranda",
            Self::Ariel => "ariel",
            Self::Umbriel => "umbriel",
            Self::Titania => "titania",
            Self::Oberon => "oberon",
            Self::Triton => "triton",
            Self::Charon => "charon",
        }
    }

    pub const fn body_id(self) -> &'static str {
        self.engine_code()
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "earth" => Some(Self::Earth),
            "sun" => Some(Self::Sun),
            "moon" => Some(Self::Moon),
            "mercury" => Some(Self::Mercury),
            "venus" => Some(Self::Venus),
            "mars" => Some(Self::Mars),
            "jupiter" => Some(Self::Jupiter),
            "saturn" => Some(Self::Saturn),
            "uranus" => Some(Self::Uranus),
            "neptune" => Some(Self::Neptune),
            "pluto" => Some(Self::Pluto),
            "phobos" => Some(Self::Phobos),
            "deimos" => Some(Self::Deimos),
            "io" => Some(Self::Io),
            "europa" => Some(Self::Europa),
            "ganymede" => Some(Self::Ganymede),
            "callisto" => Some(Self::Callisto),
            "mimas" => Some(Self::Mimas),
            "enceladus" => Some(Self::Enceladus),
            "tethys" => Some(Self::Tethys),
            "dione" => Some(Self::Dione),
            "rhea" => Some(Self::Rhea),
            "titan" => Some(Self::Titan),
            "hyperion" => Some(Self::Hyperion),
            "iapetus" => Some(Self::Iapetus),
            "miranda" => Some(Self::Miranda),
            "ariel" => Some(Self::Ariel),
            "umbriel" => Some(Self::Umbriel),
            "titania" => Some(Self::Titania),
            "oberon" => Some(Self::Oberon),
            "triton" => Some(Self::Triton),
            "charon" => Some(Self::Charon),
            _ => None,
        }
    }
}

fn engine_frame(frame: DisplayFrame) -> stkcraft_frames::Frame {
    match frame {
        DisplayFrame::Icrf => stkcraft_frames::Frame::Icrf,
        DisplayFrame::J2000 => stkcraft_frames::Frame::J2000,
        DisplayFrame::Gcrf => stkcraft_frames::Frame::Gcrf,
        DisplayFrame::Itrf => stkcraft_frames::Frame::Itrf,
        DisplayFrame::BodyFixed => stkcraft_frames::Frame::Icrf,
        DisplayFrame::Tod => stkcraft_frames::Frame::Tod,
        DisplayFrame::Mod => stkcraft_frames::Frame::Mod,
        DisplayFrame::Teme => stkcraft_frames::Frame::Teme,
    }
}

fn convert_frame(from: stkcraft_frames::Frame, frame: DisplayFrame, p: Vec3, t: TaiSeconds) -> Vec3 {
    stkcraft_frames::transform(from, engine_frame(frame), p, t, &stkcraft_frames::Eop::default()).unwrap_or(p)
}

fn display_from_teme(p: Vec3, frame: DisplayFrame, t: TaiSeconds) -> Vec3 {
    convert_frame(stkcraft_frames::Frame::Teme, frame, p, t)
}

fn display_from_ecef(p: Vec3, frame: DisplayFrame, t: TaiSeconds) -> Vec3 {
    convert_frame(stkcraft_frames::Frame::Ecef, frame, p, t)
}

fn display_from_icrf(p: Vec3, frame: DisplayFrame, t: TaiSeconds) -> Vec3 {
    convert_frame(stkcraft_frames::Frame::Icrf, frame, p, t)
}

/// Convert a central-body-relative ICRF vector into the selected display frame. Earth keeps the
/// ITRF/EOP path for ITRF and body-fixed; other central bodies use ephem::BodyFrame for body-fixed
/// (and treat ITRF as their body-fixed frame because ITRF is Earth-specific).
fn display_from_icrf_for_body(p: Vec3, frame: DisplayFrame, t: TaiSeconds, body: CentralBody) -> Option<Vec3> {
    if frame.is_central_body_fixed() {
        if body == CentralBody::Earth {
            return Some(display_from_icrf(p, DisplayFrame::Itrf, t));
        }
        let id = central_body_id(body)?;
        return EphemBodyFrame::body_fixed(id).transform_from_icrf(p, t).ok();
    }
    Some(display_from_icrf(p, frame, t))
}

fn central_body_id(body: CentralBody) -> Option<BodyId> {
    BodyId::parse(body.as_str())
}

/// Geocentric ICRF position of an analytical body through the ephem origin machinery.
fn ephem_geocentric(body: BodyId, time: TaiSeconds) -> Option<Vec3> {
    body.state(Origin::Geocentric, time).ok().map(|state| state.position_icrf_km)
}

fn central_origin_icrf(scenario: &Scenario, body: CentralBody, minutes: f64) -> Option<Vec3> {
    if let Some(id) = central_body_id(body) {
        if let Some(origin) = ephem_geocentric(id, time_at(scenario, minutes)) {
            return Some(origin);
        }
    }
    body_geocentric_position_icrf(body.body_id(), time_at(scenario, minutes))
}

/// Position of an object relative to the current central body. Scenario objects are stored as
/// global ICRF state; subtracting the central body's ICRF origin yields the display vector.
fn object_position(scenario: &Scenario, name: &str, frame: DisplayFrame, minutes: f64, body: CentralBody) -> Option<Vec3> {
    let global = scenario.object_state(name, stkcraft_frames::Frame::Icrf, minutes).ok()?.position;
    let origin = central_origin_icrf(scenario, body, minutes)?;
    let relative = global - origin;
    display_from_icrf_for_body(relative, frame, time_at(scenario, minutes), body)
}

/// Access windows to draw as a link between two objects (UI overlay).
#[derive(Clone, Debug, Default)]
pub struct AccessOverlay {
    pub from: String,
    pub to: String,
    pub windows: Vec<(f64, f64)>,
    pub color: [u8; 3],
}

impl AccessOverlay {
    pub fn active_at(&self, minutes: f64) -> bool {
        self.windows.iter().any(|(start, stop)| minutes >= *start && minutes <= *stop)
    }
}

fn auto_scale(scenario: &Scenario, width: u32, height: u32) -> f64 {
    let mut max_radius = EARTH_RADIUS_KM * 2.2;
    for sat in &scenario.satellites {
        let period = sat.tle.period_minutes().clamp(10.0, 2000.0);
        for i in 0..=60 {
            let minutes = period * f64::from(i) / 60.0;
            if let Ok(p) = sat.tle.sgp4_position_eci(minutes).or_else(|_| sat.tle.position_eci(minutes)) {
                max_radius = max_radius.max(p.norm());
            }
        }
    }
    f64::from(width.min(height)) * 0.45 / max_radius
}

fn default_scale(scenario: &Scenario, width: u32, height: u32) -> f64 {
    auto_scale(scenario, width, height)
}

fn satellite_belongs_to_body(satellite: &stkcraft_scenario::Satellite, body: CentralBody) -> bool {
    central_body_id(body).is_some_and(|id| satellite.body == id)
}

fn facility_belongs_to_body(facility: &stkcraft_scenario::Facility, body: CentralBody) -> bool {
    central_body_id(body).is_some_and(|id| facility.body == id)
}

fn target_belongs_to_body(target: &stkcraft_scenario::Target, body: CentralBody) -> bool {
    central_body_id(body).is_some_and(|id| target.body == id)
}

fn central_scale(scenario: &Scenario, body: CentralBody, width: u32, height: u32) -> f64 {
    if body == CentralBody::Earth {
        return auto_scale(scenario, width, height);
    }
    let mut max_radius = BodyCatalog::get(body.body_id()).map(|spec| spec.radius_km * 3.0).unwrap_or(EARTH_RADIUS_KM * 2.2);
    for satellite in &scenario.satellites {
        if !satellite_belongs_to_body(satellite, body) {
            continue;
        }
        for index in 0..=24 {
            let offset = minutes_offset(satellite, index);
            if let Some(position) = object_position(scenario, &satellite.name, DisplayFrame::Icrf, offset, body) {
                max_radius = max_radius.max(position.norm());
            }
        }
    }
    for facility in &scenario.facilities {
        if !facility_belongs_to_body(facility, body) {
            continue;
        }
        if let Some(position) = object_position(scenario, &facility.name, DisplayFrame::Icrf, 0.0, body) {
            max_radius = max_radius.max(position.norm());
        }
    }
    for target in &scenario.targets {
        if !target_belongs_to_body(target, body) {
            continue;
        }
        if let Some(position) = object_position(scenario, &target.name, DisplayFrame::Icrf, 0.0, body) {
            max_radius = max_radius.max(position.norm());
        }
    }
    f64::from(width.min(height)) * 0.45 / max_radius.max(1.0)
}

fn minutes_offset(satellite: &stkcraft_scenario::Satellite, index: u32) -> f64 {
    let period = satellite_period_minutes(satellite);
    period * f64::from(index) / 24.0
}

fn auto_scale_selected(scenario: &Scenario, width: u32, height: u32, selected: Option<&str>) -> f64 {
    let Some(selected) = selected else {
        return auto_scale(scenario, width, height);
    };
    let Some(sat) = scenario.satellites.iter().find(|satellite| satellite.name == selected) else {
        return auto_scale(scenario, width, height);
    };
    let mut max_radius = EARTH_RADIUS_KM * 2.2;
    let period = sat.tle.period_minutes().clamp(10.0, 2000.0);
    for index in 0..=120 {
        let minutes = period * f64::from(index) / 120.0;
        if let Ok(position) = sat.tle.sgp4_position_eci(minutes).or_else(|_| sat.tle.position_eci(minutes)) {
            max_radius = max_radius.max(position.norm());
        }
    }
    f64::from(width.min(height)) * 0.45 / max_radius
}

/// Orthographic projection of an ICRF position (km) into screen pixels.
pub fn project(p: Vec3, camera: Camera, width: u32, height: u32, scale: f64) -> (f32, f32, f32) {
    let (sy, cy) = (camera.yaw as f64).sin_cos();
    let (sp, cp) = (camera.pitch as f64).sin_cos();
    let x1 = p.x * cy - p.y * sy;
    let y1 = p.x * sy + p.y * cy;
    let y2 = y1 * cp - p.z * sp;
    let z2 = y1 * sp + p.z * cp;
    let zoom = f64::from(if camera.zoom.is_finite() { camera.zoom } else { 1.0 });
    let cx = width as f64 * 0.5 + f64::from(if camera.pan_x.is_finite() { camera.pan_x } else { 0.0 });
    let cyy = height as f64 * 0.5 + f64::from(if camera.pan_y.is_finite() { camera.pan_y } else { 0.0 });
    ((cx + x1 * scale * zoom) as f32, (cyy - y2 * scale * zoom) as f32, z2 as f32)
}

fn view_direction(direction: Vec3, camera: Camera) -> Vec3 {
    let (sy, cy) = f64::from(camera.yaw).sin_cos();
    let (sp, cp) = f64::from(camera.pitch).sin_cos();
    let x1 = direction.x * cy - direction.y * sy;
    let y1 = direction.x * sy + direction.y * cy;
    let y2 = y1 * cp - direction.z * sp;
    let z2 = y1 * sp + direction.z * cp;
    Vec3::new(x1, y2, z2)
}

fn globe(scene: &mut Scene, camera: Camera, width: u32, height: u32, scale: f64, sun: Option<Vec3>, rotation: f64) {
    let (cx, cy, _) = project(Vec3::new(0.0, 0.0, 0.0), camera, width, height, scale);
    let radius = (scale * EARTH_RADIUS_KM * f64::from(camera.zoom)) as f32;
    scene.disks.push(Disk { x: cx, y: cy, radius: radius * 1.03, color: [18, 44, 68] });
    scene.disks.push(Disk { x: cx, y: cy, radius, color: [10, 26, 42] });
    if let Some(image) = build_textured_globe_at("earth", camera, width, height, scale, rotation) {
        scene.images.push(image);
    }

    if let Some(sun) = sun {
        for lat_deg in (-80..=80).step_by(10) {
            let lat = f64::from(lat_deg).to_radians();
            let mut previous: Option<(Vec3, bool)> = None;
            for lon_deg in (0..=360).step_by(10) {
                let lon = f64::from(lon_deg).to_radians() + rotation;
                let surface =
                    Vec3::new(EARTH_RADIUS_KM * lat.cos() * lon.cos(), EARTH_RADIUS_KM * lat.cos() * lon.sin(), EARTH_RADIUS_KM * lat.sin());
                let night = surface.normalized().is_some_and(|normal| normal.dot(sun) < 0.0);
                if let Some((previous_point, previous_night)) = previous {
                    if night && previous_night {
                        let (ax, ay, _) = project(previous_point, camera, width, height, scale);
                        let (bx, by, _) = project(surface, camera, width, height, scale);
                        scene.lines.push(Line { points: vec![(ax, ay), (bx, by)], color: [24, 38, 52], width: 1.0 });
                    }
                }
                previous = Some((surface, night));
            }
        }
        let reference = if sun.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
        if let Some(u) = sun.cross(reference).normalized() {
            let v = match sun.cross(u).normalized() {
                Some(value) => value,
                None => Vec3::new(0.0, 0.0, 1.0),
            };
            let mut points = Vec::new();
            for i in 0..=180 {
                let angle = std::f64::consts::TAU * f64::from(i) / 180.0;
                let point = (u * angle.cos() + v * angle.sin()) * EARTH_RADIUS_KM;
                let (x, y, _) = project(point, camera, width, height, scale);
                points.push((x, y));
            }
            scene.lines.push(Line { points, color: [96, 148, 96], width: 1.6 });
        }
    }

    // Parallels, every 30 degrees; the equator is highlighted.
    for lat_deg in -60..=60 {
        if lat_deg % 30 != 0 {
            continue;
        }
        let lat = f64::from(lat_deg).to_radians();
        let mut pts = Vec::new();
        for i in 0..=120 {
            let lon = std::f64::consts::TAU * f64::from(i) / 120.0 + rotation;
            let p = Vec3::new(EARTH_RADIUS_KM * lat.cos() * lon.cos(), EARTH_RADIUS_KM * lat.cos() * lon.sin(), EARTH_RADIUS_KM * lat.sin());
            let (x, y, _) = project(p, camera, width, height, scale);
            pts.push((x, y));
        }
        let (color, width_px) = if lat_deg == 0 { ([54, 132, 186], 1.6) } else { ([26, 62, 90], 1.0) };
        scene.lines.push(Line { points: pts, color, width: width_px });
    }

    // Meridians, every 30 degrees; the prime meridian is highlighted.
    for lon_deg in 0..360 {
        if lon_deg % 30 != 0 {
            continue;
        }
        let lon = f64::from(lon_deg).to_radians() + rotation;
        let mut pts = Vec::new();
        for i in 0..=90 {
            let lat = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * f64::from(i) / 90.0;
            let p = Vec3::new(EARTH_RADIUS_KM * lat.cos() * lon.cos(), EARTH_RADIUS_KM * lat.cos() * lon.sin(), EARTH_RADIUS_KM * lat.sin());
            let (x, y, _) = project(p, camera, width, height, scale);
            pts.push((x, y));
        }
        let (color, width_px) = if lon_deg == 0 { ([54, 132, 186], 1.4) } else { ([24, 55, 82], 1.0) };
        scene.lines.push(Line { points: pts, color, width: width_px });
    }

    if let Some(sun) = sun {
        scene.globe_shade = Some(GlobeShade {
            x: cx,
            y: cy,
            radius,
            sun_view: view_direction(sun, camera),
            base: [14, 40, 62],
            lit: [78, 126, 176],
            atmosphere: Some([82, 162, 218]),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn satellite_period_minutes(sat: &stkcraft_scenario::Satellite) -> f64 {
    if let Some(elements) = sat.elements {
        let mu = sat.body.mu_km3_s2();
        let period = std::f64::consts::TAU * (elements.semi_major_axis_km.powi(3) / mu).sqrt();
        if period.is_finite() && period > 0.0 {
            return (period / 60.0).clamp(1.0, 1_000_000.0);
        }
    }
    sat.tle.period_minutes().clamp(10.0, 2000.0)
}

#[allow(clippy::too_many_arguments)]
fn orbit_track(
    scenario: &Scenario,
    sat_index: usize,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    width: u32,
    height: u32,
    scale: f64,
    selected: bool,
) -> Option<Line> {
    let sat = scenario.satellites.get(sat_index)?;
    let mut points = Vec::new();
    let period = satellite_period_minutes(sat);
    let samples = if sat.propagator == Propagator::Hpop { 48 } else { 240 };
    for i in 0..=samples {
        let offset = minutes + period * f64::from(i) / f64::from(samples);
        if let Some(displayed) = object_position(scenario, &sat.name, frame, offset, body) {
            let (x, y, _) = project(displayed, camera, width, height, scale);
            points.push((x, y));
        }
    }
    if selected { Some(Line { points, color: [250, 248, 236], width: 2.8 }) } else { Some(Line { points, color: sat.color, width: 1.4 }) }
}

fn time_at(scenario: &Scenario, minutes: f64) -> TaiSeconds {
    TaiSeconds(scenario.epoch.0 + minutes * 60.0)
}

fn enu_basis(lat_deg: f64, lon_deg: f64) -> (Vec3, Vec3, Vec3) {
    let lat = lat_deg.to_radians();
    let lon = lon_deg.to_radians();
    let east = Vec3::new(-lon.sin(), lon.cos(), 0.0);
    let north = Vec3::new(-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos());
    let up = Vec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    (east, north, up)
}

fn sensor_direction(lat_deg: f64, lon_deg: f64, az_deg: f64, el_deg: f64) -> Vec3 {
    let az = az_deg.to_radians();
    let el = el_deg.to_radians();
    let (east, north, up) = enu_basis(lat_deg, lon_deg);
    let direction = east * (az.sin() * el.cos()) + north * (az.cos() * el.cos()) + up * el.sin();
    direction.normalized().unwrap_or(up)
}

fn perpendicular_basis(direction: Vec3) -> (Vec3, Vec3) {
    let reference = if direction.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let Some(u) = direction.cross(reference).normalized() else {
        return (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
    };
    let v = direction.cross(u).normalized().unwrap_or(Vec3::new(0.0, 1.0, 0.0));
    (u, v)
}

fn target_subpoint(scenario: &Scenario, name: &str, minutes: f64) -> Option<(f64, f64)> {
    if let Some(facility) = scenario.facilities.iter().find(|facility| facility.name == name) {
        return Some((facility.lat_deg, facility.lon_deg));
    }
    if let Some(target) = scenario.targets.iter().find(|target| target.name == name) {
        return Some((target.lat_deg, target.lon_deg));
    }
    satellite_subpoint(scenario, name, minutes).map(|(lat, lon, _)| (lat, lon))
}

fn initial_bearing_deg(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (s1, c1) = lat1.to_radians().sin_cos();
    let (s2, c2) = lat2.to_radians().sin_cos();
    let dl = (lon2 - lon1).to_radians();
    let y = dl.sin() * c2;
    let x = c1 * s2 - s1 * c2 * dl.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

fn satellite_subpoint(scenario: &Scenario, name: &str, minutes: f64) -> Option<(f64, f64, Vec3)> {
    let state = scenario.object_state(name, stkcraft_frames::Frame::Ecef, minutes).ok()?;
    let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(state.position);
    let teme = scenario.object_state(name, stkcraft_frames::Frame::Teme, minutes).ok()?.position;
    Some((lat.to_degrees(), lon.to_degrees(), teme))
}

#[allow(clippy::too_many_arguments)]
fn sensor_fov_3d(
    scene: &mut Scene,
    scenario: &Scenario,
    sensor: &stkcraft_scenario::Sensor,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    width: u32,
    height: u32,
    scale: f64,
) {
    let t = time_at(scenario, minutes);
    let facility = scenario.facilities.iter().find(|facility| facility.name == sensor.parent);
    let (lat, lon, origin_display) = if let Some(facility) = facility {
        let Some(origin) = object_position(scenario, &sensor.parent, frame, minutes, body) else { return };
        (facility.lat_deg, facility.lon_deg, origin)
    } else if let Some((lat, lon, _)) = satellite_subpoint(scenario, &sensor.parent, minutes) {
        let Some(origin) = object_position(scenario, &sensor.parent, frame, minutes, body) else { return };
        (lat, lon, origin)
    } else {
        return;
    };
    let length = if facility.is_some() { 900.0 } else { 1500.0 };
    let direction = match &sensor.boresight {
        Boresight::Fixed { az_deg, el_deg } => {
            let local = sensor_direction(lat, lon, *az_deg, *el_deg);
            if frame.is_central_body_fixed() && body != CentralBody::Earth { local } else { display_from_ecef(local, frame, t) }
        }
        Boresight::Tracking { target } => {
            let Some(target_position) = object_position(scenario, target, frame, minutes, body) else { return };
            let Some(direction) = (target_position - origin_display).normalized() else { return };
            direction
        }
    };
    let (u, v) = perpendicular_basis(direction);
    let (ox, oy, _) = project(origin_display, camera, width, height, scale);
    scene.points.push(Point { x: ox, y: oy, radius: 2.5, color: sensor.color });
    scene.labels.push(Label { x: ox, y: oy, text: sensor.name.clone(), color: sensor.color });
    let (tx, ty, _) = project(origin_display + direction * length, camera, width, height, scale);
    scene.lines.push(Line { points: vec![(ox, oy), (tx, ty)], color: sensor.color, width: 1.0 });
    match &sensor.fov {
        SensorFov::Cone { half_angle_deg } => {
            let half = half_angle_deg.to_radians().clamp(0.0, std::f64::consts::FRAC_PI_2);
            let (sh, ch) = half.sin_cos();
            let steps = 16;
            let mut arc = Vec::new();
            for i in 0..=steps {
                let angle = std::f64::consts::TAU * f64::from(i) / f64::from(steps);
                let (sa, ca) = angle.sin_cos();
                let edge = direction * ch + (u * ca + v * sa) * sh;
                let (x, y, _) = project(origin_display + edge * length, camera, width, height, scale);
                arc.push((x, y));
            }
            for i in [0, steps / 4, steps / 2, 3 * steps / 4] {
                if let Some(target) = arc.get(i as usize) {
                    scene.lines.push(Line {
                        points: vec![(ox, oy), *target],
                        color: [sensor.color[0] / 2, sensor.color[1] / 2, sensor.color[2] / 2],
                        width: 1.0,
                    });
                }
            }
            scene.lines.push(Line { points: arc, color: sensor.color, width: 1.0 });
        }
        SensorFov::Rectangular { half_width_deg, half_height_deg } => {
            let hw = half_width_deg.to_radians().clamp(0.0, 1.4).tan();
            let hh = half_height_deg.to_radians().clamp(0.0, 1.4).tan();
            let mut corners = Vec::new();
            for (su, sv) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let Some(corner) = (direction + u * (su * hw) + v * (sv * hh)).normalized() else { continue };
                let (x, y, _) = project(origin_display + corner * length, camera, width, height, scale);
                corners.push((x, y));
            }
            for corner in &corners {
                scene.lines.push(Line { points: vec![(ox, oy), *corner], color: sensor.color, width: 1.0 });
            }
            if corners.len() == 4 {
                let mut rectangle = corners.clone();
                if let Some(first) = rectangle.clone().first().copied() {
                    rectangle.push(first);
                }
                scene.lines.push(Line { points: rectangle, color: sensor.color, width: 1.0 });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn ground_objects_3d(
    scene: &mut Scene,
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    width: u32,
    height: u32,
    scale: f64,
) {
    let t = time_at(scenario, minutes);
    for facility in &scenario.facilities {
        let p = object_position(scenario, &facility.name, frame, minutes, body).or_else(|| {
            if body != CentralBody::Earth {
                return None;
            }
            let ecef = stkcraft_frames::geodetic_to_ecef(facility.lat_deg.to_radians(), facility.lon_deg.to_radians(), facility.height_km);
            Some(display_from_ecef(ecef, frame, t))
        });
        let Some(p) = p else { continue };
        let (x, y, _) = project(p, camera, width, height, scale);
        scene.points.push(Point { x, y, radius: 4.0, color: facility.color });
        scene.labels.push(Label { x, y, text: facility.name.clone(), color: facility.color });
    }
    for target in &scenario.targets {
        let p = object_position(scenario, &target.name, frame, minutes, body).or_else(|| {
            if body != CentralBody::Earth {
                return None;
            }
            let ecef = stkcraft_frames::geodetic_to_ecef(target.lat_deg.to_radians(), target.lon_deg.to_radians(), target.height_km);
            Some(display_from_ecef(ecef, frame, t))
        });
        let Some(p) = p else { continue };
        let (x, y, _) = project(p, camera, width, height, scale);
        scene.points.push(Point { x, y, radius: 3.5, color: target.color });
        scene.labels.push(Label { x, y, text: target.name.clone(), color: target.color });
    }
    for sensor in &scenario.sensors {
        sensor_fov_3d(scene, scenario, sensor, minutes, camera, frame, body, width, height, scale);
    }
}

fn destination(lat: f64, lon: f64, bearing_deg: f64, radius_deg: f64) -> (f64, f64) {
    let bearing = bearing_deg.to_radians();
    let radius = radius_deg.to_radians();
    let (slat, clat) = lat.sin_cos();
    let (sr, cr) = radius.sin_cos();
    let lat2 = (slat * cr + clat * sr * bearing.cos()).clamp(-1.0, 1.0).asin();
    let lon2 = lon + (bearing.sin() * sr * clat).atan2(cr - slat * lat2.sin());
    (lat2, lon2)
}

fn sensor_fov_2d(scene: &mut Scene, scenario: &Scenario, sensor: &stkcraft_scenario::Sensor, minutes: f64, width: u32, height: u32) {
    let facility = scenario.facilities.iter().find(|facility| facility.name == sensor.parent);
    let (lat_deg, lon_deg) = if let Some(facility) = facility {
        (facility.lat_deg, facility.lon_deg)
    } else if let Some((lat, lon, _)) = satellite_subpoint(scenario, &sensor.parent, minutes) {
        (lat, lon)
    } else {
        return;
    };
    let bearing = match &sensor.boresight {
        Boresight::Fixed { az_deg, .. } => *az_deg,
        Boresight::Tracking { target } => {
            let Some((target_lat, target_lon)) = target_subpoint(scenario, target, minutes) else { return };
            initial_bearing_deg(lat_deg, lon_deg, target_lat, target_lon)
        }
    };
    let half = match &sensor.fov {
        SensorFov::Cone { half_angle_deg } => *half_angle_deg,
        SensorFov::Rectangular { half_width_deg, .. } => *half_width_deg,
    }
    .clamp(0.0, 89.0);
    let span = (half * 0.6).clamp(2.0, 25.0);
    let origin = map_position(lat_deg.to_radians(), lon_deg.to_radians(), width, height);
    let steps = 12;
    let mut arc = Vec::new();
    for i in 0..=steps {
        let az = bearing - half + 2.0 * half * f64::from(i) / f64::from(steps);
        let (lat, lon) = destination(lat_deg.to_radians(), lon_deg.to_radians(), az, span);
        arc.push(map_position(lat, lon, width, height));
    }
    scene.lines.push(Line { points: vec![origin, arc.first().copied().unwrap_or(origin)], color: sensor.color, width: 1.0 });
    scene.lines.push(Line { points: vec![origin, arc.last().copied().unwrap_or(origin)], color: sensor.color, width: 1.0 });
    scene.lines.push(Line { points: arc, color: sensor.color, width: 1.0 });
    scene.points.push(Point { x: origin.0, y: origin.1, radius: 2.5, color: sensor.color });
    scene.labels.push(Label { x: origin.0, y: origin.1, text: sensor.name.clone(), color: sensor.color });
}

fn ground_objects_2d(scene: &mut Scene, scenario: &Scenario, minutes: f64, width: u32, height: u32) {
    for facility in &scenario.facilities {
        let (x, y) = map_position(facility.lat_deg.to_radians(), facility.lon_deg.to_radians(), width, height);
        scene.points.push(Point { x, y, radius: 4.0, color: facility.color });
        scene.labels.push(Label { x, y, text: facility.name.clone(), color: facility.color });
    }
    for target in &scenario.targets {
        let (x, y) = map_position(target.lat_deg.to_radians(), target.lon_deg.to_radians(), width, height);
        scene.points.push(Point { x, y, radius: 3.5, color: target.color });
        scene.labels.push(Label { x, y, text: target.name.clone(), color: target.color });
    }
    for sensor in &scenario.sensors {
        sensor_fov_2d(scene, scenario, sensor, minutes, width, height);
    }
}

/// Screen position of any object (satellite, facility, target, or sensor parent) in the 3D view.
pub fn object_screen_position(scenario: &Scenario, name: &str, minutes: f64, camera: Camera, width: u32, height: u32) -> Option<(f32, f32)> {
    object_screen_position_in_frame(scenario, name, minutes, camera, DisplayFrame::Icrf, width, height)
}

/// Screen position of an object in a display frame.
pub fn object_screen_position_in_frame(
    scenario: &Scenario,
    name: &str,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    width: u32,
    height: u32,
) -> Option<(f32, f32)> {
    let scale = f64::from(width.min(height)) * 0.45 / (EARTH_RADIUS_KM * 6.0);
    let t = time_at(scenario, minutes);
    if let Some(satellite) = scenario.satellites.iter().find(|satellite| satellite.name == name) {
        let position = object_position(scenario, &satellite.name, frame, minutes, CentralBody::Earth)?;
        let (x, y, _) = project(position, camera, width, height, scale);
        return Some((x, y));
    }
    if let Some(facility) = scenario.facilities.iter().find(|facility| facility.name == name) {
        let ecef = stkcraft_frames::geodetic_to_ecef(facility.lat_deg.to_radians(), facility.lon_deg.to_radians(), facility.height_km);
        let p = display_from_ecef(ecef, frame, t);
        let (x, y, _) = project(p, camera, width, height, scale);
        return Some((x, y));
    }
    if let Some(target) = scenario.targets.iter().find(|target| target.name == name) {
        let ecef = stkcraft_frames::geodetic_to_ecef(target.lat_deg.to_radians(), target.lon_deg.to_radians(), target.height_km);
        let p = display_from_ecef(ecef, frame, t);
        let (x, y, _) = project(p, camera, width, height, scale);
        return Some((x, y));
    }
    if let Some(sensor) = scenario.sensors.iter().find(|sensor| sensor.name == name) {
        if let Some(facility) = scenario.facilities.iter().find(|facility| facility.name == sensor.parent) {
            let ecef = stkcraft_frames::geodetic_to_ecef(facility.lat_deg.to_radians(), facility.lon_deg.to_radians(), facility.height_km);
            let p = display_from_ecef(ecef, frame, t);
            let (x, y, _) = project(p, camera, width, height, scale);
            return Some((x, y));
        }
        if let Some((_, _, position)) = satellite_subpoint(scenario, &sensor.parent, minutes) {
            let (x, y, _) = project(display_from_teme(position, frame, t), camera, width, height, scale);
            return Some((x, y));
        }
    }
    None
}

/// Screen position of any object in the 2D map view.
pub fn map_object_position(scenario: &Scenario, name: &str, minutes: f64, width: u32, height: u32) -> Option<(f32, f32)> {
    if let Some(satellite) = scenario.satellites.iter().find(|satellite| satellite.name == name) {
        let state = scenario.object_state(&satellite.name, stkcraft_frames::Frame::Ecef, minutes).ok()?;
        let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(state.position);
        return Some(map_position(lat, lon, width, height));
    }
    if let Some(facility) = scenario.facilities.iter().find(|facility| facility.name == name) {
        return Some(map_position(facility.lat_deg.to_radians(), facility.lon_deg.to_radians(), width, height));
    }
    if let Some(target) = scenario.targets.iter().find(|target| target.name == name) {
        return Some(map_position(target.lat_deg.to_radians(), target.lon_deg.to_radians(), width, height));
    }
    if let Some(sensor) = scenario.sensors.iter().find(|sensor| sensor.name == name) {
        if let Some(facility) = scenario.facilities.iter().find(|facility| facility.name == sensor.parent) {
            return Some(map_position(facility.lat_deg.to_radians(), facility.lon_deg.to_radians(), width, height));
        }
        if let Some((lat, lon, _)) = satellite_subpoint(scenario, &sensor.parent, minutes) {
            return Some(map_position(lat.to_radians(), lon.to_radians(), width, height));
        }
    }
    None
}

fn subpoint_display(scenario: &Scenario, name: &str, frame: DisplayFrame, minutes: f64) -> Option<Vec3> {
    let state = scenario.object_state(name, stkcraft_frames::Frame::Ecef, minutes).ok()?;
    let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(state.position);
    let surface = stkcraft_frames::geodetic_to_ecef(lat, lon, 0.0);
    Some(display_from_ecef(surface, frame, time_at(scenario, minutes)))
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = value;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn hash01(seed: u64, index: u64) -> f64 {
    (splitmix64(seed ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15)) >> 11) as f64 / (1u64 << 53) as f64
}

fn project_direction(direction: Vec3, camera: Camera, width: u32, height: u32) -> (f32, f32) {
    let (sy, cy) = (f64::from(camera.yaw)).sin_cos();
    let (sp, cp) = (f64::from(camera.pitch)).sin_cos();
    let x1 = direction.x * cy - direction.y * sy;
    let y1 = direction.x * sy + direction.y * cy;
    let y2 = y1 * cp - direction.z * sp;
    let size = f64::from(width.min(height)) * 0.5;
    ((f64::from(width) * 0.5 + x1 * size) as f32, (f64::from(height) * 0.5 - y2 * size) as f32)
}

fn add_stars(scene: &mut Scene, camera: Camera, width: u32, height: u32) {
    for index in 0..220 {
        let theta = std::f64::consts::TAU * hash01(0x51A7, index);
        let z = 2.0 * hash01(0x7C3B, index) - 1.0;
        let r = (1.0 - z * z).max(0.0).sqrt();
        let direction = Vec3::new(r * theta.cos(), r * theta.sin(), z);
        let (x, y) = project_direction(direction, camera, width, height);
        let depth_layer = hash01(0x2D4C, index);
        let brightness = 70 + (hash01(0x1F2E, index) * 170.0) as u8;
        let radius = if depth_layer > 0.94 {
            2.0
        } else if depth_layer > 0.75 {
            1.2
        } else {
            0.8
        };
        scene.stars.push(Point { x, y, radius, color: [brightness, brightness, brightness.saturating_add(12)] });
    }
}

/// Build a 3D scene with the default camera, ICRF frame and Earth as the central body.
pub fn build_scene(scenario: &Scenario, minutes: f64, width: u32, height: u32) -> Scene {
    build_scene_with_camera(scenario, minutes, Camera::default(), width, height)
}

/// Build a 3D scene with the default camera in the ICRF frame.
pub fn build_scene_with_camera(scenario: &Scenario, minutes: f64, camera: Camera, width: u32, height: u32) -> Scene {
    build_scene_in_frame(scenario, minutes, camera, DisplayFrame::Icrf, CentralBody::Earth, width, height)
}

/// Build a 3D scene projected into the requested display frame and central body.
pub fn build_scene_in_frame(
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    width: u32,
    height: u32,
) -> Scene {
    build_scene_with_options(scenario, minutes, camera, frame, body, &SceneOptions::new(), width, height)
}

/// Build a 3D scene with selection highlighting, label avoidance and scale/axis overlays.
#[allow(clippy::too_many_arguments)]
pub fn build_scene_with_options(
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    options: &SceneOptions,
    width: u32,
    height: u32,
) -> Scene {
    let mut scene = match body {
        CentralBody::Earth => build_earth_scene(scenario, minutes, camera, frame, options, width, height),
        CentralBody::Moon => build_moon_scene(scenario, minutes, camera, frame, options, width, height),
        CentralBody::Sun => build_sun_scene(scenario, minutes, camera, frame, options, width, height),
        _ => build_generic_scene(scenario, minutes, camera, frame, body, options, width, height),
    };
    if frame.is_central_body_fixed() && body != CentralBody::Earth {
        let supported = central_body_id(body)
            .and_then(|id| stkcraft_ephem::BodyFrame::body_fixed(id).rotation_from_icrf(time_at(scenario, minutes)).ok())
            .is_some();
        if !supported {
            scene.notes.push(format!("body-fixed frame is not available for {}; objects may be omitted", body.as_str()));
        }
    }
    scene
}

#[allow(clippy::too_many_arguments)]
fn build_earth_scene(
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    options: &SceneOptions,
    width: u32,
    height: u32,
) -> Scene {
    let scale = if options.frame_selected {
        auto_scale_selected(scenario, width, height, options.selected.as_deref())
    } else {
        default_scale(scenario, width, height)
    };
    let mut scene = Scene::default();
    let tai = time_at(scenario, minutes);
    let sun = ephem_geocentric(BodyId::Sun, tai)
        .and_then(|position| display_from_icrf_for_body(position, frame, tai, CentralBody::Earth))
        .and_then(|position| position.normalized());
    let rotation = body_rotation_rad("earth", tai, frame.is_earth_fixed());
    globe(&mut scene, camera, width, height, scale, sun, rotation);
    add_stars(&mut scene, camera, width, height);
    if frame != DisplayFrame::Icrf {
        let note = if frame.is_central_body_fixed() {
            format!("frame {} is a central-body-fixed approximation; Earth uses zero EOP in this preview", frame.as_str())
        } else {
            format!("frame {} uses the default zero EOP for preview; engine object.state applies the scenario EOP", frame.as_str())
        };
        scene.notes.push(note);
    }
    for index in 0..scenario.satellites.len() {
        let selected = options.selected.as_deref() == scenario.satellites.get(index).map(|sat| sat.name.as_str());
        if let Some(line) = orbit_track(scenario, index, minutes, camera, frame, CentralBody::Earth, width, height, scale, selected) {
            scene.lines.push(line);
        }
        let Some(sat) = scenario.satellites.get(index) else {
            continue;
        };
        if let Some(displayed) = object_position(scenario, &sat.name, frame, minutes, CentralBody::Earth) {
            let (x, y, _) = project(displayed, camera, width, height, scale);
            scene.points.push(Point { x, y, radius: if selected { 5.8 } else { 4.5 }, color: if selected { [250, 248, 236] } else { sat.color } });
            if selected {
                scene.points.push(Point { x, y, radius: 8.5, color: [120, 190, 240] });
            }
            scene.labels.push(Label { x, y, text: sat.name.clone(), color: if selected { [250, 248, 236] } else { sat.color } });
            if sat.body == BodyId::Earth {
                if let Some(subpoint) = subpoint_display(scenario, &sat.name, frame, minutes) {
                    let (sx, sy, _) = project(subpoint, camera, width, height, scale);
                    scene.points.push(Point { x: sx, y: sy, radius: 2.5, color: [180, 210, 230] });
                    scene.lines.push(Line { points: vec![(x, y), (sx, sy)], color: [70, 100, 125], width: 1.0 });
                }
            }
        }
    }
    ground_objects_3d(&mut scene, scenario, minutes, camera, frame, CentralBody::Earth, width, height, scale);
    add_real_body_markers_earth(&mut scene, tai, frame, options, camera, width, height, scale);
    if options.scale_and_axes {
        add_scale_and_axes(&mut scene, camera, width, height, scale, options.axes);
    }
    if options.label_avoidance {
        let avoid = scene.globe_shade.map(|shade| (shade.x, shade.y, shade.radius * 0.60));
        layout_labels_with_context(&mut scene, width, height, options.selected.as_deref(), avoid);
    }
    scene
}

#[allow(clippy::too_many_arguments)]
fn add_access_3d(
    scene: &mut Scene,
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    access: &AccessOverlay,
    width: u32,
    height: u32,
) {
    if !access.active_at(minutes) {
        return;
    }
    let scale = if body == CentralBody::Earth { auto_scale(scenario, width, height) } else { central_scale(scenario, body, width, height) };
    let Some(from) = object_position(scenario, &access.from, frame, minutes, body) else { return };
    let Some(to) = object_position(scenario, &access.to, frame, minutes, body) else { return };
    let (fx, fy, _) = project(from, camera, width, height, scale);
    let (tx, ty, _) = project(to, camera, width, height, scale);
    scene.lines.push(Line { points: vec![(fx, fy), (tx, ty)], color: access.color, width: 2.0 });
    scene.points.push(Point { x: fx, y: fy, radius: 3.5, color: access.color });
    scene.points.push(Point { x: tx, y: ty, radius: 3.5, color: access.color });
    let (mx, my) = (0.5 * (fx + tx), 0.5 * (fy + ty));
    scene.labels.push(Label { x: mx + 6.0, y: my - 6.0, text: "ACCESS".to_string(), color: access.color });
}

/// Build a 3D scene plus an access link when the current time is inside an access window.
#[allow(clippy::too_many_arguments)]
pub fn build_scene_with_access(
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    access: Option<&AccessOverlay>,
    width: u32,
    height: u32,
) -> Scene {
    let mut scene = build_scene_in_frame(scenario, minutes, camera, frame, body, width, height);
    if let Some(access) = access {
        add_access_3d(&mut scene, scenario, minutes, camera, frame, body, access, width, height);
    }
    scene
}

fn add_access_2d(scene: &mut Scene, scenario: &Scenario, minutes: f64, access: &AccessOverlay, width: u32, height: u32) {
    if !access.active_at(minutes) {
        return;
    }
    let Some(from) = scenario.object_state(&access.from, stkcraft_frames::Frame::Ecef, minutes).ok() else { return };
    let Some(to) = scenario.object_state(&access.to, stkcraft_frames::Frame::Ecef, minutes).ok() else { return };
    let (from_lat, from_lon, _) = stkcraft_frames::ecef_to_geodetic(from.position);
    let (to_lat, to_lon, _) = stkcraft_frames::ecef_to_geodetic(to.position);
    let (fx, fy) = map_position(from_lat, from_lon, width, height);
    let (tx, ty) = map_position(to_lat, to_lon, width, height);
    scene.lines.push(Line { points: vec![(fx, fy), (tx, ty)], color: access.color, width: 2.0 });
    scene.points.push(Point { x: fx, y: fy, radius: 3.5, color: access.color });
    scene.points.push(Point { x: tx, y: ty, radius: 3.5, color: access.color });
    scene.labels.push(Label { x: 0.5 * (fx + tx) + 6.0, y: 0.5 * (fy + ty) - 6.0, text: "ACCESS".to_string(), color: access.color });
}

/// Build the 2D map plus an access link when the current time is inside an access window.
pub fn build_map_with_access(scenario: &Scenario, minutes: f64, width: u32, height: u32, access: Option<&AccessOverlay>) -> Scene {
    let mut scene = build_map(scenario, minutes, width, height);
    if let Some(access) = access {
        add_access_2d(&mut scene, scenario, minutes, access, width, height);
        add_access_timeline(&mut scene, access, minutes, width, height);
        layout_labels(&mut scene, width, height, None);
    }
    scene
}

fn format_distance(km: f64) -> String {
    if !km.is_finite() || km <= 0.0 {
        return "distance unknown".to_string();
    }
    if km >= 1.0e7 { format!("{:.3} AU", km / AU_KM) } else { format!("{km:.0} km") }
}

fn draw_offscreen_arrow(scene: &mut Scene, name: &str, distance: f64, direction: (f32, f32), color: [u8; 3], width: u32, height: u32) {
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    let length = direction.0.hypot(direction.1).max(1e-6);
    let ux = direction.0 / length;
    let uy = direction.1 / length;
    let margin = 26.0;
    let limit_x = (width as f32 * 0.5 - margin).max(1.0);
    let limit_y = (height as f32 * 0.5 - margin).max(1.0);
    let edge = limit_x.min(limit_y) / ux.abs().max(1e-6).max(uy.abs());
    let x = (cx + ux * edge).clamp(margin, width as f32 - margin);
    let y = (cy + uy * edge).clamp(margin, height as f32 - margin);
    let tail_x = x - ux * 18.0;
    let tail_y = y - uy * 18.0;
    scene.lines.push(Line { points: vec![(tail_x, tail_y), (x, y)], color, width: 1.8 });
    scene.lines.push(Line { points: vec![(x, y), (x - ux * 8.0 + uy * 5.0, y - uy * 8.0 - ux * 5.0)], color, width: 1.4 });
    scene.lines.push(Line { points: vec![(x, y), (x - ux * 8.0 - uy * 5.0, y - uy * 8.0 + ux * 5.0)], color, width: 1.4 });
    scene.points.push(Point { x, y, radius: 2.5, color });
    let label_x = (x + if ux >= 0.0 { 8.0 } else { -150.0 }).clamp(4.0, width as f32 - 190.0);
    let label_y = (y + if uy >= 0.0 { 14.0 } else { -18.0 }).clamp(20.0, height as f32 - 4.0);
    scene.labels.push(Label { x: label_x, y: label_y, text: format!("{name} {}", format_distance(distance)), color });
}

/// Draw a true-scale body at its actual relative position; off-screen bodies become edge arrows.
#[allow(clippy::too_many_arguments)]
fn add_body_marker(
    scene: &mut Scene,
    name: &str,
    relative_km: Vec3,
    radius_km: f64,
    color: [u8; 3],
    camera: Camera,
    width: u32,
    height: u32,
    scale: f64,
    draw_sphere: bool,
) {
    let distance = relative_km.norm();
    let (x, y, _) = project(relative_km, camera, width, height, scale);
    let zoom = f64::from(camera.zoom.clamp(1e-4, 1e2));
    let radius_px = (scale * radius_km * zoom) as f32;
    let on_screen = x.is_finite() && y.is_finite() && x >= 18.0 && x <= width as f32 - 18.0 && y >= 18.0 && y <= height as f32 - 18.0;
    let too_large = radius_px > width.min(height) as f32 * 1.2;
    if on_screen && !too_large {
        if draw_sphere && radius_px >= 2.0 {
            scene.disks.push(Disk { x, y, radius: radius_px * 1.04, color: [color[0] / 3, color[1] / 3, color[2] / 3] });
            scene.disks.push(Disk { x, y, radius: radius_px, color });
        } else {
            scene.points.push(Point { x, y, radius: if name == "Earth" { 4.0 } else { 3.0 }, color });
        }
        scene.labels.push(Label { x, y, text: format!("{name} {}", format_distance(distance)), color });
    } else {
        let direction = (x - width as f32 * 0.5, y - height as f32 * 0.5);
        draw_offscreen_arrow(scene, name, distance, direction, color, width, height);
    }
}

fn draw_moon_globe(scene: &mut Scene, camera: Camera, width: u32, height: u32, scale: f64, sun: Option<Vec3>, rotation: f64) {
    let (cx, cy, _) = project(Vec3::new(0.0, 0.0, 0.0), camera, width, height, scale);
    let radius = ((scale * MOON_RADIUS_KM) as f32).max(1.0);
    scene.disks.push(Disk { x: cx, y: cy, radius: radius * 1.04, color: [30, 30, 34] });
    scene.disks.push(Disk { x: cx, y: cy, radius, color: [94, 94, 100] });
    if let Some(image) = build_textured_globe_at("moon", camera, width, height, scale, rotation) {
        scene.images.push(image);
    }
    if let Some(sun) = sun {
        scene.globe_shade = Some(GlobeShade {
            x: cx,
            y: cy,
            radius,
            sun_view: view_direction(sun, camera),
            base: [52, 52, 56],
            lit: [196, 190, 174],
            atmosphere: None,
        });
    }
    let limb = radius.max(5.0);
    let mut points = Vec::new();
    for step in 0..=96 {
        let angle = std::f64::consts::TAU * f64::from(step) / 96.0;
        points.push((cx + (angle.cos() as f32) * limb, cy + (angle.sin() as f32) * limb));
    }
    scene.lines.push(Line { points, color: [190, 190, 198], width: 1.1 });
    scene.labels.push(Label { x: cx, y: cy, text: "Moon".to_string(), color: [210, 210, 218] });
}

fn draw_sun_globe(scene: &mut Scene, camera: Camera, width: u32, height: u32, scale: f64) {
    let (cx, cy, _) = project(Vec3::new(0.0, 0.0, 0.0), camera, width, height, scale);
    let radius = ((scale * SUN_RADIUS_KM) as f32).max(1.0);
    scene.disks.push(Disk { x: cx, y: cy, radius: radius * 1.16, color: [96, 52, 14] });
    scene.disks.push(Disk { x: cx, y: cy, radius: radius * 1.06, color: [186, 104, 30] });
    scene.disks.push(Disk { x: cx, y: cy, radius, color: [255, 226, 150] });
    if let Some(image) = build_textured_globe("sun", camera, width, height, scale) {
        scene.images.push(image);
    }
    let glow = radius.max(8.0);
    scene.disks.push(Disk { x: cx, y: cy, radius: glow * 0.58, color: [210, 140, 45] });
    for ring in [1.22_f32, 1.42, 1.7] {
        let mut points = Vec::new();
        for step in 0..=120 {
            let angle = std::f64::consts::TAU * f64::from(step) / 120.0;
            points.push((cx + (angle.cos() as f32) * glow * ring, cy + (angle.sin() as f32) * glow * ring));
        }
        scene.lines.push(Line { points, color: [190, 120, 45], width: 0.8 });
    }
    scene.labels.push(Label { x: cx + 4.0, y: cy - 8.0, text: "Sun".to_string(), color: [255, 230, 160] });
}

fn draw_earth_orbit(scene: &mut Scene, tai: TaiSeconds, camera: Camera, width: u32, height: u32, scale: f64) {
    let mut points = Vec::new();
    for index in 0..=180 {
        let day = f64::from(index) * 365.25 / 180.0;
        if let Some(earth) = ephem_geocentric(BodyId::Earth, TaiSeconds(tai.0 + day * 86_400.0)) {
            if let Some(sun) = ephem_geocentric(BodyId::Sun, TaiSeconds(tai.0 + day * 86_400.0)) {
                let (x, y, _) = project(earth - sun, camera, width, height, scale);
                points.push((x, y));
            }
        }
    }
    if points.len() > 2 {
        scene.lines.push(Line { points, color: [94, 128, 170], width: 1.1 });
    }
}

fn finish_astronomy_scene(mut scene: Scene, options: &SceneOptions, camera: Camera, width: u32, height: u32, scale: f64) -> Scene {
    let avoid = scene.globe_shade.map(|shade| (shade.x, shade.y, shade.radius * 0.60));
    if options.scale_and_axes {
        add_scale_and_axes(&mut scene, camera, width, height, scale, options.axes);
    }
    if options.label_avoidance {
        layout_labels_with_context(&mut scene, width, height, options.selected.as_deref(), avoid);
    }
    scene
}

fn approximate_orbit_position(orbit: OrbitApprox, t: TaiSeconds) -> Vec3 {
    let phase = orbit.phase_rad + std::f64::consts::TAU * (t.0 / 86_400.0) / orbit.period_days.max(1e-6);
    let (sin_i, cos_i) = orbit.inclination_rad.sin_cos();
    Vec3::new(orbit.semi_major_km * phase.cos(), orbit.semi_major_km * phase.sin() * cos_i, orbit.semi_major_km * phase.sin() * sin_i)
}

/// Geocentric ICRF position from the catalog. Planets use the analytic ephemeris; satellite
/// positions are parent + approximate circular orbit (never presented as SPK data).
pub fn body_geocentric_position_icrf(id: &str, t: TaiSeconds) -> Option<Vec3> {
    let body = BodyCatalog::get(id)?;
    if body.id == "earth" {
        return Some(Vec3::new(0.0, 0.0, 0.0));
    }
    if let Some(parent) = body.parent {
        let parent_position = body_geocentric_position_icrf(parent, t)?;
        return body.orbit.map(|orbit| parent_position + approximate_orbit_position(orbit, t));
    }
    if body.id == "pluto" {
        let sun = ephem_geocentric(BodyId::Sun, t)?;
        return body.orbit.map(|orbit| approximate_orbit_position(orbit, t) + sun);
    }
    BodyId::parse(id).and_then(|body| ephem_geocentric(body, t))
}

/// Heliocentric ICRF position (Sun at the origin).
pub fn body_position_with_options(id: &str, t: TaiSeconds, options: &SceneOptions) -> Option<Vec3> {
    options.body_position(id).or_else(|| body_geocentric_position_icrf(id, t))
}

pub fn body_heliocentric_position_with_options(id: &str, t: TaiSeconds, options: &SceneOptions) -> Option<Vec3> {
    if id == "sun" {
        return Some(Vec3::new(0.0, 0.0, 0.0));
    }
    let geo = body_position_with_options(id, t, options)?;
    let sun = body_position_with_options("sun", t, options)?;
    Some(geo - sun)
}

pub fn body_heliocentric_position_icrf(id: &str, t: TaiSeconds) -> Option<Vec3> {
    if id == "sun" {
        return Some(Vec3::new(0.0, 0.0, 0.0));
    }
    let geo = body_geocentric_position_icrf(id, t)?;
    let sun = ephem_geocentric(BodyId::Sun, t)?;
    Some(geo - sun)
}

#[allow(clippy::too_many_arguments)]
fn draw_catalog_globe(scene: &mut Scene, spec: &BodySpec, camera: Camera, width: u32, height: u32, scale: f64, rotation: f64) {
    let (cx, cy, _) = project(Vec3::new(0.0, 0.0, 0.0), camera, width, height, scale);
    let radius = ((scale * spec.radius_km) as f32).max(1.0);
    scene.disks.push(Disk { x: cx, y: cy, radius: radius * 1.03, color: [spec.color[0] / 4, spec.color[1] / 4, spec.color[2] / 4] });
    scene.disks.push(Disk { x: cx, y: cy, radius, color: spec.color });
    if let Some(image) = build_textured_globe_at(spec.id, camera, width, height, scale, rotation) {
        scene.images.push(image);
    }
    scene.labels.push(Label { x: cx, y: cy, text: spec.name.to_string(), color: spec.color });
}

#[allow(clippy::too_many_arguments)]
fn build_generic_scene(
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    options: &SceneOptions,
    width: u32,
    height: u32,
) -> Scene {
    let mut scene = Scene::default();
    let tai = time_at(scenario, minutes);
    add_stars(&mut scene, camera, width, height);
    let Some(spec) = BodyCatalog::get(body.body_id()) else {
        scene.notes.push(format!("body {} is not in the render catalog", body.as_str()));
        return scene;
    };
    let Some(central_helio) = body_heliocentric_position_with_options(spec.id, tai, options) else {
        scene.notes.push(format!("{}: ephemeris not available", spec.name));
        return scene;
    };
    let mut extent = spec.orbit.map(|orbit| (orbit.semi_major_km * 2.5).max(spec.radius_km * 4.0)).unwrap_or(spec.radius_km * 8.0);
    for satellite in &scenario.satellites {
        if !satellite_belongs_to_body(satellite, body) {
            continue;
        }
        for sample in 0..=16 {
            let offset = minutes + satellite_period_minutes(satellite) * f64::from(sample) / 16.0;
            if let Some(position) = object_position(scenario, &satellite.name, DisplayFrame::Icrf, offset, body) {
                extent = extent.max(position.norm());
            }
        }
    }
    for facility in &scenario.facilities {
        if !facility_belongs_to_body(facility, body) {
            continue;
        }
        if let Some(position) = object_position(scenario, &facility.name, DisplayFrame::Icrf, minutes, body) {
            extent = extent.max(position.norm());
        }
    }
    for target in &scenario.targets {
        if !target_belongs_to_body(target, body) {
            continue;
        }
        if let Some(position) = object_position(scenario, &target.name, DisplayFrame::Icrf, minutes, body) {
            extent = extent.max(position.norm());
        }
    }
    let scale = f64::from(width.min(height)) * 0.42 / extent.max(spec.radius_km * 2.0);
    let rotation = body_rotation_rad(spec.id, tai, false);
    draw_catalog_globe(&mut scene, spec, camera, width, height, scale, rotation);
    add_scenario_objects_3d(&mut scene, scenario, minutes, camera, frame, body, options, width, height, scale);
    let spec_is_spice = options.body_position(spec.id).is_some();
    if spec.is_satellite() {
        if spec_is_spice {
            scene.notes.push(format!("{}: SPK ephemeris", spec.name));
        } else {
            scene.notes.push(format!("{}: approximate circular orbit around {}", spec.name, spec.parent.unwrap_or("parent")));
        }
        if let Some(parent) = spec.parent.and_then(BodyCatalog::get) {
            let parent_relative = body_heliocentric_position_icrf(parent.id, tai)
                .and_then(|position| display_from_icrf_for_body(parent_relative_vec(position, central_helio), frame, tai, body));
            if let Some(parent_relative) = parent_relative {
                add_body_marker(&mut scene, parent.name, parent_relative, parent.radius_km, parent.color, camera, width, height, scale, true);
            }
        }
    } else {
        scene.notes.push(format!("{}: {}", spec.name, if spec_is_spice { "SPK ephemeris" } else { "analytic planet ephemeris" }));
        if ephem_geocentric(BodyId::Sun, tai).is_some() {
            let sun_relative = display_from_icrf_for_body(central_helio.scale(-1.0), frame, tai, body).unwrap_or(central_helio.scale(-1.0));
            add_body_marker(&mut scene, "Sun", sun_relative, SUN_RADIUS_KM, [255, 220, 120], camera, width, height, scale, false);
        }
        for child in BodyCatalog::children(spec.id) {
            if let Some(geo) = body_position_with_options(child.id, tai, options) {
                let sun_geo = body_position_with_options("sun", tai, options).unwrap_or(Vec3::new(0.0, 0.0, 0.0));
                let helio = geo - sun_geo;
                let relative = display_from_icrf(helio - central_helio, frame, tai);
                let child_label = if options.body_position(child.id).is_some() { child.name.to_string() } else { format!("{} (approx)", child.name) };
                add_body_marker(&mut scene, &child_label, relative, child.radius_km, child.color, camera, width, height, scale, false);
            }
        }
    }
    if frame != DisplayFrame::Icrf {
        scene.notes.push(format!("frame {} uses the default zero EOP for preview; engine object.state applies the scenario EOP", frame.as_str()));
    }
    finish_astronomy_scene(scene, options, camera, width, height, scale)
}

#[allow(clippy::too_many_arguments)]
fn add_scenario_objects_3d(
    scene: &mut Scene,
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    body: CentralBody,
    options: &SceneOptions,
    width: u32,
    height: u32,
    scale: f64,
) {
    for index in 0..scenario.satellites.len() {
        let selected = options.selected.as_deref() == scenario.satellites.get(index).map(|satellite| satellite.name.as_str());
        if let Some(line) = orbit_track(scenario, index, minutes, camera, frame, body, width, height, scale, selected) {
            scene.lines.push(line);
        }
        let Some(satellite) = scenario.satellites.get(index) else { continue };
        if let Some(position) = object_position(scenario, &satellite.name, frame, minutes, body) {
            let (x, y, _) = project(position, camera, width, height, scale);
            scene.points.push(Point {
                x,
                y,
                radius: if selected { 5.8 } else { 4.5 },
                color: if selected { [250, 248, 236] } else { satellite.color },
            });
            if selected {
                scene.points.push(Point { x, y, radius: 8.5, color: [120, 190, 240] });
            }
            scene.labels.push(Label { x, y, text: satellite.name.clone(), color: if selected { [250, 248, 236] } else { satellite.color } });
        }
    }
    ground_objects_3d(scene, scenario, minutes, camera, frame, body, width, height, scale);
}

fn parent_relative_vec(position: Vec3, central_helio: Vec3) -> Vec3 {
    position - central_helio
}

#[allow(clippy::too_many_arguments)]
fn build_moon_scene(
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    frame: DisplayFrame,
    options: &SceneOptions,
    width: u32,
    height: u32,
) -> Scene {
    let mut scene = Scene::default();
    let tai = time_at(scenario, minutes);
    add_stars(&mut scene, camera, width, height);
    let moon = body_position_with_options("moon", tai, options);
    let sun = body_position_with_options("sun", tai, options);
    let Some(moon) = moon else {
        scene.notes.push("Moon: ephemeris not available".to_string());
        return scene;
    };
    let distance = moon.norm().max(1.0);
    let scale = f64::from(width.min(height)) * 0.42 / distance.clamp(300_000.0, 450_000.0);
    let earth_geo = body_position_with_options("earth", tai, options).unwrap_or(Vec3::new(0.0, 0.0, 0.0));
    let earth_relative = display_from_icrf_for_body(earth_geo - moon, frame, tai, CentralBody::Moon).unwrap_or(earth_geo - moon);
    let sun_relative = sun.and_then(|sun| display_from_icrf_for_body(sun - moon, frame, tai, CentralBody::Moon));
    let moon_rotation = body_rotation_rad("moon", tai, false);
    draw_moon_globe(&mut scene, camera, width, height, scale, sun_relative.and_then(Vec3::normalized), moon_rotation);
    add_body_marker(&mut scene, "Earth", earth_relative, EARTH_RADIUS_KM, [90, 146, 215], camera, width, height, scale, true);
    if let Some(sun_relative) = sun_relative {
        add_body_marker(&mut scene, "Sun", sun_relative, SUN_RADIUS_KM, [255, 220, 120], camera, width, height, scale, true);
    } else {
        scene.notes.push("Sun: ephemeris not available".to_string());
    }
    if frame != DisplayFrame::Icrf {
        scene.notes.push(format!("frame {} uses the default zero EOP for preview; engine object.state applies the scenario EOP", frame.as_str()));
    }
    finish_astronomy_scene(scene, options, camera, width, height, scale)
}

#[allow(clippy::too_many_arguments)]
fn build_sun_scene(scenario: &Scenario, minutes: f64, camera: Camera, frame: DisplayFrame, options: &SceneOptions, width: u32, height: u32) -> Scene {
    let mut scene = Scene::default();
    let tai = time_at(scenario, minutes);
    add_stars(&mut scene, camera, width, height);
    let Some(sun) = body_position_with_options("sun", tai, options) else {
        scene.notes.push("Sun: ephemeris not available".to_string());
        return scene;
    };
    let scale = f64::from(width.min(height)) * 0.42 / (1.35 * AU_KM);
    draw_sun_globe(&mut scene, camera, width, height, scale);
    draw_earth_orbit(&mut scene, tai, camera, width, height, scale);
    if let Some(earth) = body_position_with_options("earth", tai, options) {
        let earth_relative = display_from_icrf_for_body(earth - sun, frame, tai, CentralBody::Sun).unwrap_or(earth - sun);
        add_body_marker(&mut scene, "Earth", earth_relative, EARTH_RADIUS_KM, [90, 146, 215], camera, width, height, scale, false);
        if let Some(moon) = body_position_with_options("moon", tai, options) {
            let moon_relative = display_from_icrf_for_body(moon - sun, frame, tai, CentralBody::Sun).unwrap_or(moon - sun);
            add_body_marker(&mut scene, "Moon", moon_relative, MOON_RADIUS_KM, [200, 200, 215], camera, width, height, scale, false);
            let earth_moon = (moon - earth).norm();
            if let Some(label) = scene.labels.iter_mut().find(|label| label.text.starts_with("Moon ")) {
                label.text = format!("Moon {} from Earth", format_distance(earth_moon));
            }
        }
    }
    for planet in BodyCatalog::planets().filter(|planet| planet.id != "earth").chain(BodyCatalog::dwarf_planets()) {
        if let Some(geo) = body_position_with_options(planet.id, tai, options) {
            let relative = display_from_icrf_for_body(geo - sun, frame, tai, CentralBody::Sun).unwrap_or(geo - sun);
            add_body_marker(&mut scene, planet.name, relative, planet.radius_km, planet.color, camera, width, height, scale, false);
        }
    }
    let major_moons = ["io", "europa", "ganymede", "callisto", "titan", "triton", "charon"];
    for satellite in BodyCatalog::satellites().filter(|satellite| major_moons.contains(&satellite.id)) {
        if let Some(geo) = body_position_with_options(satellite.id, tai, options) {
            let relative = display_from_icrf(geo - sun, frame, tai);
            add_body_marker(
                &mut scene,
                &if options.body_position(satellite.id).is_some() { satellite.name.to_string() } else { format!("{} (approx)", satellite.name) },
                relative,
                satellite.radius_km,
                satellite.color,
                camera,
                width,
                height,
                scale,
                false,
            );
        }
    }
    if frame != DisplayFrame::Icrf {
        scene.notes.push(format!("frame {} uses the default zero EOP for preview; engine object.state applies the scenario EOP", frame.as_str()));
    }
    finish_astronomy_scene(scene, options, camera, width, height, scale)
}

/// Milky Way / deep-sky view. Uses assets/textures/milkyway.jpg when present; otherwise a
/// deterministic procedural star field so the view still works offline.
pub fn build_milky_way(scenario: &Scenario, minutes: f64, width: u32, height: u32) -> Scene {
    let mut scene = Scene::default();
    let tai = time_at(scenario, minutes);
    let mut image_loaded = false;
    if let Some(bytes) = textures::texture_bytes("milkyway.jpg") {
        if let Ok(image) = image::load_from_memory(bytes) {
            let rgba = image.to_rgba8();
            scene.images.push(SceneImage {
                x: 0.0,
                y: 0.0,
                width: width as f32,
                height: height as f32,
                image_width: rgba.width(),
                image_height: rgba.height(),
                rgba: rgba.into_raw(),
                background: true,
            });
            image_loaded = true;
        }
    }
    if !image_loaded {
        let mut rgba = vec![0_u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let nx = x as f32 / width.max(1) as f32;
                let ny = y as f32 / height.max(1) as f32;
                let band = (-((ny - 0.52 + 0.10 * (nx * 8.0).sin()).abs() * 13.0)).exp();
                let texture = (hash01(0x51A7, (x / 3 + y * width / 3) as u64) * 26.0) as u8;
                let index = ((y * width + x) * 4) as usize;
                rgba[index] = (5 + texture + (band * 48.0) as u8).min(128);
                rgba[index + 1] = (7 + texture + (band * 44.0) as u8).min(122);
                rgba[index + 2] = (12 + texture + (band * 58.0) as u8).min(150);
                rgba[index + 3] = 255;
            }
        }
        scene.images.push(SceneImage {
            x: 0.0,
            y: 0.0,
            width: width as f32,
            height: height as f32,
            image_width: width,
            image_height: height,
            rgba,
            background: true,
        });
        scene.notes.push("procedural Milky Way preview used".to_string());
    }
    add_stars(&mut scene, Camera::default(), width, height);
    if let Some(sun) = ephem_geocentric(BodyId::Sun, tai) {
        if let Some(direction) = sun.normalized() {
            let (x, y) = project_direction(direction, Camera::default(), width, height);
            scene.points.push(Point { x, y, radius: 3.5, color: [255, 230, 150] });
            scene.labels.push(Label { x, y, text: "Sun".to_string(), color: [255, 230, 150] });
        }
    }
    scene
}

/// Alias used by view pickers that name the deep-sky view explicitly.
pub fn build_milky_way_view(scenario: &Scenario, minutes: f64, width: u32, height: u32) -> Scene {
    build_milky_way(scenario, minutes, width, height)
}

#[allow(clippy::too_many_arguments)]
fn add_real_body_markers_earth(
    scene: &mut Scene,
    tai: TaiSeconds,
    frame: DisplayFrame,
    options: &SceneOptions,
    camera: Camera,
    width: u32,
    height: u32,
    scale: f64,
) {
    if let Some(sun) = body_position_with_options("sun", tai, options) {
        let relative = display_from_icrf_for_body(sun, frame, tai, CentralBody::Earth).unwrap_or(sun);
        add_body_marker(scene, "Sun", relative, SUN_RADIUS_KM, [255, 220, 120], camera, width, height, scale, false);
    } else {
        scene.notes.push("Sun: ephemeris not available".to_string());
    }
    if let Some(moon) = body_position_with_options("moon", tai, options) {
        let relative = display_from_icrf_for_body(moon, frame, tai, CentralBody::Earth).unwrap_or(moon);
        add_body_marker(scene, "Moon", relative, MOON_RADIUS_KM, [200, 200, 215], camera, width, height, scale, false);
    } else {
        scene.notes.push("Moon: ephemeris not available".to_string());
    }
}

#[cfg(test)]
fn label_box(label: &Label) -> (f32, f32, f32, f32) {
    let width = label.text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>() + 6.0;
    (label.x, label.y - 15.0, width, 18.0)
}

fn rects_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

/// Greedy label layout: selected object first, then adjacent slots. Labels are never dropped.
pub fn layout_labels(scene: &mut Scene, width: u32, height: u32, selected: Option<&str>) {
    layout_labels_with_context(scene, width, height, selected, None);
}

type LaidOutLabel = (f32, f32, (f32, f32, f32, f32));

fn label_priority(label: &Label, selected: Option<&str>) -> u8 {
    if selected.is_some_and(|name| label.text == name) {
        0
    } else if label.color == [148, 170, 190] || label.text.contains("(approx)") {
        2
    } else {
        1
    }
}

/// Group labels that share the same anchor, lay each group out vertically with leader lines,
/// then place groups greedily with collision checks. Avoids the Earth centre when supplied.
pub fn layout_labels_with_context(scene: &mut Scene, width: u32, height: u32, selected: Option<&str>, avoid: Option<(f32, f32, f32)>) {
    let mut groups: Vec<(f32, f32, Vec<usize>)> = Vec::new();
    for (index, label) in scene.labels.iter().enumerate() {
        if label.x <= -9_000.0 || label.y <= -9_000.0 {
            continue;
        }
        if let Some(group) = groups.iter_mut().find(|(x, y, _)| (label.x - *x).hypot(label.y - *y) <= 5.0) {
            group.2.push(index);
        } else {
            groups.push((label.x, label.y, vec![index]));
        }
    }
    groups.sort_by_key(|(_, _, indices)| indices.iter().map(|index| label_priority(&scene.labels[*index], selected)).min().unwrap_or(1));
    let mut placed: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (anchor_x, anchor_y, indices) in groups {
        let width_px = indices
            .iter()
            .map(|index| {
                scene.labels[*index].text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>() + 10.0
            })
            .fold(0.0_f32, f32::max);
        let count = indices.len() as f32;
        let start_y = anchor_y - (count - 1.0) * 10.0;
        let mut candidates: Vec<(f32, f32, f32, f32)> = Vec::new();
        let right_x = anchor_x + 9.0;
        let left_x = anchor_x - width_px - 9.0;
        for dy in [-60.0, -42.0, -24.0, -8.0, 0.0, 16.0, 32.0, 48.0, 64.0] {
            candidates.push((right_x, start_y + dy, width_px, 0.0));
            candidates.push((left_x, start_y + dy, width_px, 0.0));
            for dx in [-64.0, -32.0, 0.0, 32.0, 64.0] {
                candidates.push((anchor_x + dx - width_px * 0.5, anchor_y + dy, width_px, 0.0));
            }
        }
        let mut chosen: Option<Vec<LaidOutLabel>> = None;
        for (base_x, base_y, group_width, _) in candidates {
            let mut boxes = Vec::with_capacity(indices.len());
            let mut fits = true;
            for (offset, index) in indices.iter().enumerate() {
                let label = &scene.labels[*index];
                let label_width = label.text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>() + 10.0;
                let x = base_x.clamp(4.0, (width as f32 - group_width - 4.0).max(4.0));
                let y = (base_y + offset as f32 * 20.0).clamp(22.0, (height as f32 - 4.0).max(22.0));
                let rect = (x, y - 15.0, label_width, 18.0);
                if let Some((cx, cy, radius)) = avoid {
                    let center_x = rect.0 + rect.2 * 0.5;
                    let center_y = rect.1 + rect.3 * 0.5;
                    if (center_x - cx).hypot(center_y - cy) < radius {
                        fits = false;
                        break;
                    }
                }
                if placed.iter().any(|existing| rects_overlap(rect, *existing)) {
                    fits = false;
                    break;
                }
                boxes.push((x, y, rect));
            }
            if fits {
                chosen = Some(boxes);
                break;
            }
        }
        if let Some(boxes) = chosen {
            for (index, (x, y, rect)) in indices.iter().zip(boxes) {
                let label = &mut scene.labels[*index];
                let anchor = (label.x, label.y);
                label.x = x;
                label.y = y;
                placed.push(rect);
                let leader_distance = (x - anchor.0).hypot(y - anchor.1);
                if (10.0..=40.0).contains(&leader_distance) {
                    scene.lines.push(Line { points: vec![(anchor.0, anchor.1), (x, y - 7.0)], color: label.color, width: 0.7 });
                }
            }
        } else {
            // Low-priority labels that cannot fit are moved off-canvas rather than overlapping.
            for index in indices {
                scene.labels[index].x = -10_000.0;
                scene.labels[index].y = -10_000.0;
            }
        }
    }
    scene.labels.sort_by_key(|label| label_priority(label, selected));
}

fn add_scale_and_axes(scene: &mut Scene, camera: Camera, width: u32, height: u32, scale: f64, axes: bool) {
    let zoom = if camera.zoom.is_finite() { f64::from(camera.zoom) } else { 1.0 };
    let pixel_per_km = (scale * zoom).abs().max(1e-9);
    let mut chosen_km = 100.0;
    let units;
    if pixel_per_km < 1e-5 {
        let mut chosen_au = 0.1;
        for candidate in [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0] {
            chosen_au = candidate;
            if candidate * AU_KM * pixel_per_km >= 70.0 {
                break;
            }
        }
        chosen_km = chosen_au * AU_KM;
        if chosen_au < 1.0 {
            units = format!("{chosen_au:.1} AU");
        } else {
            units = format!("{chosen_au:.0} AU");
        }
    } else {
        for candidate in [50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 20_000.0, 50_000.0, 100_000.0] {
            chosen_km = candidate;
            if candidate * pixel_per_km >= 70.0 {
                break;
            }
        }
        units = format!("{chosen_km:.0} km");
    }
    let length = (chosen_km * pixel_per_km).clamp(30.0, (width as f64 - 40.0).max(30.0)) as f32;
    let x0 = 18.0;
    let y0 = height as f32 - 18.0;
    scene.lines.push(Line { points: vec![(x0, y0), (x0 + length, y0)], color: [170, 196, 218], width: 1.4 });
    scene.lines.push(Line { points: vec![(x0, y0 - 4.0), (x0, y0 + 4.0)], color: [170, 196, 218], width: 1.2 });
    scene.lines.push(Line { points: vec![(x0 + length, y0 - 4.0), (x0 + length, y0 + 4.0)], color: [170, 196, 218], width: 1.2 });
    scene.labels.push(Label { x: x0 + length * 0.5 - 18.0, y: y0 - 8.0, text: units, color: [180, 205, 225] });

    let origin = Vec3::new(0.0, 0.0, 0.0);
    let (ox, oy, _) = project(origin, camera, width, height, scale);
    if axes {
        for (axis, name, color) in [
            (Vec3::new(1.0, 0.0, 0.0), "X", [235, 120, 120]),
            (Vec3::new(0.0, 1.0, 0.0), "Y", [120, 220, 140]),
            (Vec3::new(0.0, 0.0, 1.0), "Z", [120, 170, 240]),
        ] {
            let (px, py, _) = project(axis.scale(1_000.0), camera, width, height, scale);
            let dx = px - ox;
            let dy = py - oy;
            let magnitude = (dx * dx + dy * dy).sqrt().max(1e-6);
            let tip_x = width as f32 - 58.0 + dx / magnitude * 24.0;
            let tip_y = height as f32 - 52.0 + dy / magnitude * 24.0;
            scene.lines.push(Line { points: vec![(width as f32 - 58.0, height as f32 - 52.0), (tip_x, tip_y)], color, width: 1.3 });
            scene.labels.push(Label { x: tip_x + 4.0, y: tip_y - 4.0, text: name.to_string(), color });
        }
    }
}

const CITIES: &[(&str, f64, f64)] = &[
    ("Beijing", 39.90, 116.40),
    ("Shanghai", 31.23, 121.47),
    ("Tokyo", 35.68, 139.69),
    ("Singapore", 1.35, 103.82),
    ("London", 51.51, -0.13),
    ("New York", 40.71, -74.01),
    ("Sao Paulo", -23.55, -46.63),
    ("Sydney", -33.87, 151.21),
    ("Nairobi", -1.29, 36.82),
    ("Moscow", 55.76, 37.62),
];

fn add_cities_2d(scene: &mut Scene, width: u32, height: u32) {
    for (name, lat_deg, lon_deg) in CITIES {
        let (x, y) = map_position(lat_deg.to_radians(), lon_deg.to_radians(), width, height);
        scene.points.push(Point { x, y, radius: 1.8, color: [150, 172, 190] });
        scene.labels.push(Label { x: x + 4.0, y: y - 4.0, text: (*name).to_string(), color: [148, 170, 190] });
    }
}

fn add_access_timeline(scene: &mut Scene, access: &AccessOverlay, minutes: f64, width: u32, height: u32) {
    if access.windows.is_empty() {
        return;
    }
    let start = access.windows.iter().map(|(start, _)| *start).fold(f64::INFINITY, f64::min);
    let stop = access.windows.iter().map(|(_, stop)| *stop).fold(f64::NEG_INFINITY, f64::max);
    if !start.is_finite() || !stop.is_finite() || stop <= start {
        return;
    }
    let margin = 14.0_f32;
    let bar_y = height as f32 - 8.0;
    let span = (width as f32 - 2.0 * margin).max(1.0);
    scene.lines.push(Line { points: vec![(margin, bar_y), (margin + span, bar_y)], color: [40, 58, 76], width: 2.0 });
    for (window_start, window_stop) in &access.windows {
        let x0 = margin + ((*window_start - start) / (stop - start)).clamp(0.0, 1.0) as f32 * span;
        let x1 = margin + ((*window_stop - start) / (stop - start)).clamp(0.0, 1.0) as f32 * span;
        scene.lines.push(Line { points: vec![(x0, bar_y), (x1.max(x0 + 1.0), bar_y)], color: access.color, width: 5.0 });
    }
    let marker_x = margin + ((minutes - start) / (stop - start)).clamp(0.0, 1.0) as f32 * span;
    scene.lines.push(Line { points: vec![(marker_x, bar_y - 5.0), (marker_x, bar_y + 5.0)], color: [240, 245, 250], width: 1.0 });
    scene.labels.push(Label { x: margin, y: bar_y - 10.0, text: "ACCESS WINDOWS".to_string(), color: access.color });
}

/// Convert a latitude/longitude pair (radians) into equirectangular map pixels.
pub fn map_position(lat: f64, lon: f64, width: u32, height: u32) -> (f32, f32) {
    let x = (lon / (2.0 * std::f64::consts::PI) + 0.5) * f64::from(width);
    let y = (0.5 - lat / std::f64::consts::PI) * f64::from(height);
    (x as f32, y as f32)
}

/// Build a 2D ground-track scene (equirectangular) with a 15-degree graticule.
/// 2D map for the current central body. Earth keeps the equirectangular map; other bodies
/// have no Earth surface to map, so objects are shown as direction markers around the body.
pub fn build_map_for_body(scenario: &Scenario, minutes: f64, width: u32, height: u32, body: CentralBody, options: &SceneOptions) -> Scene {
    build_map_for_body_frame(scenario, minutes, width, height, body, DisplayFrame::Icrf, options)
}

/// 2D map/direction view with an explicit display frame. Earth keeps the geographic map for all
/// frames; other bodies use central-body-fixed direction markers when BodyFixed/ITRF is selected.
#[allow(clippy::too_many_arguments)]
pub fn build_map_for_body_frame(
    scenario: &Scenario,
    minutes: f64,
    width: u32,
    height: u32,
    body: CentralBody,
    frame: DisplayFrame,
    options: &SceneOptions,
) -> Scene {
    if body == CentralBody::Earth {
        return build_map_with_options(scenario, minutes, width, height, options);
    }
    let mut scene = Scene::default();
    let camera = Camera::default();
    let spec = BodyCatalog::get(body.body_id());
    scene.points.push(Point {
        x: width as f32 * 0.5,
        y: height as f32 * 0.5,
        radius: 5.0,
        color: spec.map(|spec| spec.color).unwrap_or([120, 150, 180]),
    });
    scene.labels.push(Label {
        x: width as f32 * 0.5,
        y: height as f32 * 0.5,
        text: format!("{} ({} direction view)", body.as_str(), frame.as_str()),
        color: [220, 230, 240],
    });
    scene.notes.push(format!(
        "2D geographic map needs Earth surface coordinates; showing {} directions in {} instead",
        body.as_str(),
        frame.as_str()
    ));
    let mut add = |name: &str, color: [u8; 3]| {
        if let Some(relative) = object_position(scenario, name, frame, minutes, body) {
            if let Some(direction) = relative.normalized() {
                let (x, y) = project_direction(direction, camera, width, height);
                scene.points.push(Point { x, y, radius: 3.5, color });
                scene.labels.push(Label { x, y, text: format!("{name} {}", format_distance(relative.norm())), color });
            }
        }
    };
    for satellite in &scenario.satellites {
        add(&satellite.name, satellite.color);
    }
    for facility in &scenario.facilities {
        add(&facility.name, facility.color);
    }
    for target in &scenario.targets {
        add(&target.name, target.color);
    }
    layout_labels_with_context(&mut scene, width, height, options.selected.as_deref(), None);
    scene
}

pub fn build_map(scenario: &Scenario, minutes: f64, width: u32, height: u32) -> Scene {
    build_map_with_options(scenario, minutes, width, height, &SceneOptions::new())
}

/// Build the 2D map with selection highlighting and label layout options.
pub fn build_map_with_options(scenario: &Scenario, minutes: f64, width: u32, height: u32, options: &SceneOptions) -> Scene {
    let mut scene = Scene::default();
    let tai = time_at(scenario, minutes);
    let sun_ecef = ephem_geocentric(BodyId::Sun, tai)
        .and_then(|position| {
            stkcraft_frames::transform(stkcraft_frames::Frame::Icrf, stkcraft_frames::Frame::Ecef, position, tai, &stkcraft_frames::Eop::default())
                .ok()
        })
        .and_then(|direction| direction.normalized());
    if let Some(sun) = sun_ecef {
        for lat_deg in (-80..=80).step_by(10) {
            let lat = f64::from(lat_deg).to_radians();
            let mut previous: Option<((f32, f32), bool)> = None;
            for lon_deg in (0..=360).step_by(10) {
                let lon = f64::from(lon_deg).to_radians();
                let normal = Vec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
                let night = normal.dot(sun) < 0.0;
                let point = map_position(lat, lon, width, height);
                if let Some((previous_point, previous_night)) = previous {
                    if night && previous_night {
                        scene.lines.push(Line { points: vec![previous_point, point], color: [7, 12, 20], width: 2.0 });
                    }
                }
                previous = Some((point, night));
            }
        }
        let mut points: Vec<(f32, f32)> = Vec::new();
        for lon_deg in (0..=360).step_by(2) {
            let lon = f64::from(lon_deg).to_radians();
            if sun.z.abs() < 1e-6 {
                continue;
            }
            let lat = (-(sun.x * lon.cos() + sun.y * lon.sin()) / sun.z).atan();
            let point = map_position(lat, lon, width, height);
            if let Some(previous) = points.last().copied() {
                if (point.0 - previous.0).abs() > width as f32 * 0.5 {
                    scene.lines.push(Line { points, color: [96, 148, 96], width: 1.6 });
                    points = Vec::new();
                }
            }
            points.push(point);
        }
        if points.len() > 1 {
            scene.lines.push(Line { points, color: [96, 148, 96], width: 1.6 });
        }
    }
    for lon_deg in (0..360).step_by(15) {
        let (x, _) = map_position(0.0, f64::from(lon_deg).to_radians(), width, height);
        let color = if lon_deg == 0 { [54, 132, 186] } else { [26, 42, 58] };
        scene.lines.push(Line { points: vec![(x, 0.0), (x, height as f32)], color, width: if lon_deg == 0 { 1.4 } else { 1.0 } });
        if lon_deg % 60 == 0 {
            scene.labels.push(Label { x: x + 3.0, y: height as f32 - 4.0, text: format!("{lon_deg}E"), color: [90, 120, 145] });
        }
    }
    for lat_deg in (-75..=75).step_by(15) {
        let (_, y) = map_position(f64::from(lat_deg).to_radians(), 0.0, width, height);
        let color = if lat_deg == 0 { [54, 132, 186] } else { [26, 42, 58] };
        scene.lines.push(Line { points: vec![(0.0, y), (width as f32, y)], color, width: if lat_deg == 0 { 1.4 } else { 1.0 } });
        if lat_deg % 30 == 0 {
            scene.labels.push(Label { x: 3.0, y, text: format!("{lat_deg}N"), color: [90, 120, 145] });
        }
    }
    for sat in &scenario.satellites {
        let selected = options.selected.as_deref() == Some(sat.name.as_str());
        let mut points = Vec::new();
        let period = sat.tle.period_minutes().clamp(10.0, 2000.0);
        let samples = if sat.propagator == Propagator::Hpop { 48 } else { 240 };
        for i in 0..=samples {
            let t = minutes + period * f64::from(i) / f64::from(samples);
            if let Ok(state) = scenario.object_state(&sat.name, stkcraft_frames::Frame::Ecef, t) {
                let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(state.position);
                points.push(map_position(lat, lon, width, height));
            }
        }
        scene.lines.push(Line {
            points: points.clone(),
            color: if selected { [250, 248, 236] } else { sat.color },
            width: if selected { 2.6 } else { 1.4 },
        });
        for (index, point) in points.iter().enumerate() {
            if index % 12 == 0 {
                scene.points.push(Point { x: point.0, y: point.1, radius: 1.3, color: [sat.color[0] / 2, sat.color[1] / 2, sat.color[2] / 2] });
            }
        }
        if let Some(first) = points.first().copied() {
            scene.points.push(Point { x: first.0, y: first.1, radius: 2.5, color: [120, 220, 140] });
        }
        if let Some(last) = points.last().copied() {
            scene.points.push(Point { x: last.0, y: last.1, radius: 2.5, color: [220, 130, 130] });
        }
        if let Ok(state) = scenario.object_state(&sat.name, stkcraft_frames::Frame::Ecef, minutes) {
            let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(state.position);
            let (x, y) = map_position(lat, lon, width, height);
            scene.points.push(Point { x, y, radius: if selected { 5.6 } else { 4.0 }, color: if selected { [250, 248, 236] } else { sat.color } });
            if selected {
                scene.points.push(Point { x, y, radius: 8.0, color: [120, 190, 240] });
            }
            scene.labels.push(Label { x, y, text: sat.name.clone(), color: if selected { [250, 248, 236] } else { sat.color } });
        }
    }
    ground_objects_2d(&mut scene, scenario, minutes, width, height);
    add_cities_2d(&mut scene, width, height);
    if options.label_avoidance {
        layout_labels(&mut scene, width, height, options.selected.as_deref());
    }
    scene
}

fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 || x as u32 >= img.width() || y as u32 >= img.height() {
        return;
    }
    let alpha = alpha.clamp(0.0, 1.0);
    let base = img.get_pixel(x as u32, y as u32).0;
    let blend = |old: u8, new: u8| ((f32::from(old) * (1.0 - alpha) + f32::from(new) * alpha).round()).clamp(0.0, 255.0) as u8;
    img.put_pixel(x as u32, y as u32, Rgba([blend(base[0], color[0]), blend(base[1], color[1]), blend(base[2], color[2]), 255]));
}

fn shade_globe(img: &mut RgbaImage, shade: &GlobeShade) {
    let radius = shade.radius.max(1.0);
    let sun = shade.sun_view.normalized().unwrap_or(Vec3::new(1.0, 0.0, 0.0));
    let outer = radius * 1.055;
    let x0 = (shade.x - outer).floor() as i32;
    let x1 = (shade.x + outer).ceil() as i32;
    let y0 = (shade.y - outer).floor() as i32;
    let y1 = (shade.y + outer).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let nx = (x as f32 - shade.x) / radius;
            let ny = (shade.y - y as f32) / radius;
            let distance = (nx * nx + ny * ny).sqrt();
            if distance <= 1.0 {
                let nz = (1.0 - distance * distance).max(0.0).sqrt();
                let light = (nx * sun.x as f32 + ny * sun.y as f32 + nz * sun.z as f32).max(0.0);
                let brightness = 0.18 + 0.82 * light;
                let color = [(14.0 + 64.0 * brightness) as u8, (30.0 + 92.0 * brightness) as u8, (52.0 + 118.0 * brightness) as u8];
                put(img, x, y, color);
            } else if distance <= 1.055 {
                let alpha = (1.0 - (distance - 1.0) / 0.055) * 0.28;
                blend_pixel(img, x, y, shade.atmosphere.unwrap_or([82, 162, 218]), alpha);
            }
        }
    }
    // Bright limb: a soft highlight where the Sun grazes the atmosphere.
    for step in 0..360 {
        let angle = std::f32::consts::TAU * step as f32 / 360.0;
        let limb = Vec3::new(f64::from(angle.cos()), f64::from(angle.sin()), 0.0);
        let dot = limb.x * sun.x + limb.y * sun.y;
        if dot > 0.2 {
            let x = shade.x + angle.cos() * radius;
            let y = shade.y - angle.sin() * radius;
            if let Some(atmosphere) = shade.atmosphere {
                blend_pixel(
                    img,
                    x.round() as i32,
                    y.round() as i32,
                    [atmosphere[0].saturating_add(40), atmosphere[1].saturating_add(40), atmosphere[2].saturating_add(30)],
                    (0.5 * dot.min(1.0)) as f32,
                );
            }
        }
    }
}

/// Rasterise the scene into a PNG. Lines are drawn with a simple DDA and clipped to the canvas.
/// Labels are not rasterised (the renderer has no font stack); the UI draws them live.
pub fn render_png(scene: &Scene, width: u32, height: u32, path: &Path) -> Result<(), RenderError> {
    if width == 0 || height == 0 {
        return Err(RenderError::Size);
    }
    let mut img = RgbaImage::from_pixel(width, height, Rgba([6, 10, 16, 255]));
    for image in scene.images.iter().filter(|image| image.background) {
        draw_scene_image(&mut img, image);
    }
    for star in &scene.stars {
        put(&mut img, star.x.round() as i32, star.y.round() as i32, star.color);
    }
    for disk in &scene.disks {
        draw_disk(&mut img, disk);
    }
    if let Some(shade) = &scene.globe_shade {
        shade_globe(&mut img, shade);
    }
    for image in scene.images.iter().filter(|image| !image.background) {
        draw_scene_image(&mut img, image);
    }
    for line in &scene.lines {
        for pair in line.points.windows(2) {
            if let [a, b] = pair {
                draw_line(&mut img, *a, *b, line.color, line.width);
            }
        }
    }
    for p in &scene.points {
        draw_dot(&mut img, p);
    }
    for label in &scene.labels {
        draw_label(&mut img, label);
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    img.save(path)?;
    Ok(())
}

fn draw_scene_image(img: &mut RgbaImage, image: &SceneImage) {
    if image.image_width == 0 || image.image_height == 0 || image.width <= 0.0 || image.height <= 0.0 {
        return;
    }
    let expected = image.rgba.len() as u32;
    if expected != image.image_width * image.image_height * 4 {
        return;
    }
    let x0 = image.x.floor().max(0.0) as u32;
    let y0 = image.y.floor().max(0.0) as u32;
    let x1 = (image.x + image.width).ceil().min(img.width() as f32).max(0.0) as u32;
    let y1 = (image.y + image.height).ceil().min(img.height() as f32).max(0.0) as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let u = ((x as f32 - image.x) / image.width).clamp(0.0, 0.999);
            let v = ((y as f32 - image.y) / image.height).clamp(0.0, 0.999);
            let tx = (u * image.image_width as f32) as u32;
            let ty = (v * image.image_height as f32) as u32;
            let index = ((ty * image.image_width + tx) * 4) as usize;
            let source = [image.rgba[index], image.rgba[index + 1], image.rgba[index + 2]];
            let alpha = image.rgba[index + 3];
            if alpha == 0 {
                continue;
            }
            let base = img.get_pixel(x, y).0;
            let a = f32::from(alpha) / 255.0;
            img.put_pixel(
                x,
                y,
                Rgba([
                    (f32::from(base[0]) * (1.0 - a) + f32::from(source[0]) * a) as u8,
                    (f32::from(base[1]) * (1.0 - a) + f32::from(source[1]) * a) as u8,
                    (f32::from(base[2]) * (1.0 - a) + f32::from(source[2]) * a) as u8,
                    255,
                ]),
            );
        }
    }
}

const LABEL_SCALE: u32 = 2;

fn glyph(character: char) -> [u8; 7] {
    match character {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        'a' => [0b00000, 0b00000, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111],
        'b' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b11110],
        'c' => [0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110],
        'd' => [0b00001, 0b00001, 0b01101, 0b10011, 0b10001, 0b10001, 0b01111],
        'e' => [0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110],
        'f' => [0b00110, 0b01001, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000],
        'g' => [0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'h' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
        'i' => [0b00100, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110],
        'j' => [0b00010, 0b00000, 0b00110, 0b00010, 0b00010, 0b10010, 0b01100],
        'k' => [0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010],
        'l' => [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'm' => [0b00000, 0b00000, 0b11010, 0b10101, 0b10101, 0b10101, 0b10101],
        'n' => [0b00000, 0b00000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
        'o' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
        'p' => [0b00000, 0b00000, 0b11110, 0b10001, 0b11110, 0b10000, 0b10000],
        'q' => [0b00000, 0b01101, 0b10011, 0b10001, 0b01111, 0b00001, 0b00001],
        'r' => [0b00000, 0b00000, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000],
        's' => [0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110],
        't' => [0b01000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01001, 0b00110],
        'u' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        'v' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'w' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10101, 0b10101, 0b01010],
        'x' => [0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001],
        'y' => [0b00000, 0b00000, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'z' => [0b00000, 0b00000, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0b00110, 0b00110],
        ':' => [0, 0b00110, 0b00110, 0, 0b00110, 0b00110, 0],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        ' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

fn draw_label(img: &mut RgbaImage, label: &Label) {
    let text_width = label.text.chars().take(64).map(|character| if character.is_ascii() { 12.0 } else { 18.0 }).sum::<f32>();
    let left = label.x.round() as i32 - 3;
    let top = label.y.round() as i32 - 17;
    let emphasized = label.color == [250, 248, 236] || label.color == [255, 255, 255];
    let city = label.color == [148, 170, 190];
    let alpha = if city { 0.38 } else { 0.62 };
    for y in top..top + 20 {
        for x in left..left + text_width as i32 + 6 {
            blend_pixel(img, x, y, [4, 8, 14], alpha);
        }
    }
    if emphasized {
        for x in left..left + text_width as i32 + 6 {
            blend_pixel(img, x, top, [120, 190, 240], 0.9);
            blend_pixel(img, x, top + 19, [120, 190, 240], 0.9);
        }
    }
    let mut x = label.x.round() as i32;
    let y = label.y.round() as i32 - 15;
    for character in label.text.chars().take(64) {
        let pattern = glyph(character);
        for (row, bits) in pattern.iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) != 0 {
                    for dy in 0..LABEL_SCALE as i32 {
                        for dx in 0..LABEL_SCALE as i32 {
                            put(img, x + column * LABEL_SCALE as i32 + dx, y + row as i32 * LABEL_SCALE as i32 + dy, label.color);
                        }
                    }
                }
            }
        }
        x += 6 * LABEL_SCALE as i32;
    }
}

fn draw_disk(img: &mut RgbaImage, disk: &Disk) {
    let r = disk.radius.max(1.0);
    let cx = disk.x;
    let cy = disk.y;
    let y0 = (cy - r).floor().max(0.0) as i32;
    let y1 = (cy + r).ceil();
    let mut y = y0 as f32;
    while y <= y1 {
        let dy = f64::from(y) - f64::from(cy);
        let inside = f64::from(r) * f64::from(r) - dy * dy;
        if inside > 0.0 {
            let half = inside.sqrt() as f32;
            let x0 = (cx - half).round() as i32;
            let x1 = (cx + half).round() as i32;
            for x in x0..=x1 {
                put(img, x, y.round() as i32, disk.color);
            }
        }
        y += 1.0;
    }
}

fn draw_dot(img: &mut RgbaImage, p: &Point) {
    let r = p.radius.max(1.0) as i32;
    let cx = p.x.round() as i32;
    let cy = p.y.round() as i32;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                put(img, cx + dx, cy + dy, [235, 245, 255]);
            }
        }
    }
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r && (dx.abs() == r || dy.abs() == r) {
                put(img, cx + dx, cy + dy, p.color);
            }
        }
    }
    for dy in -(r - 1)..=(r - 1) {
        for dx in -(r - 1)..=(r - 1) {
            if dx * dx + dy * dy <= (r - 1) * (r - 1) {
                put(img, cx + dx, cy + dy, p.color);
            }
        }
    }
}

fn draw_line(img: &mut RgbaImage, a: (f32, f32), b: (f32, f32), color: [u8; 3], width: f32) {
    let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) / 1.0).max(1.0) as i32;
    let w = (width.max(1.0) as i32) - 1;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = a.0 + (b.0 - a.0) * t;
        let y = a.1 + (b.1 - a.1) * t;
        for ox in -w..=w {
            for oy in -w..=w {
                put(img, x.round() as i32 + ox, y.round() as i32 + oy, color);
            }
        }
    }
}

fn put(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 3]) {
    if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
        img.put_pixel(x as u32, y as u32, Rgba([color[0], color[1], color[2], 255]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_scene_with_lines_points_labels_and_disk() {
        let s = Scenario::sample();
        let scene = build_scene(&s, 0.0, 640, 480);
        assert_eq!(scene.disks.len(), 2);
        assert!(scene.lines.len() > 10);
        assert!(scene.points.len() >= s.satellites.len());
        assert!(scene.labels.len() >= s.satellites.len());
        assert!(scene.labels.iter().any(|label| label.text.contains("Sun") || label.text.contains("Moon")));
    }

    #[test]
    fn camera_drag_changes_projection_and_clamps_pitch() {
        let mut camera = Camera::default();
        let p = Vec3::new(7000.0, 0.0, 0.0);
        let before = project(p, camera, 640, 480, 0.1);
        camera.drag(60.0, 30.0);
        let after = project(p, camera, 640, 480, 0.1);
        assert!((before.0 - after.0).abs() > 0.5 || (before.1 - after.1).abs() > 0.5);
        camera.drag(0.0, 100_000.0);
        assert!(camera.pitch <= 1.45 + f32::EPSILON && camera.pitch >= -1.45 - f32::EPSILON);
        camera.reset();
        assert_eq!(camera, Camera::default());
    }

    #[test]
    fn map_has_graticule_and_ground_track() {
        let s = Scenario::sample();
        let scene = build_map(&s, 10.0, 800, 400);
        assert!(scene.lines.len() > 24);
        assert!(!scene.points.is_empty());
        assert!(scene.labels.len() > 10);
        let (x, y) = map_position(0.0, 0.0, 800, 400);
        assert!((x - 400.0).abs() < 0.5 && (y - 200.0).abs() < 0.5);
    }

    #[test]
    fn ground_objects_and_sensor_fov_render() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
        scenario.add_target("TARGET-1", 35.0, -120.0, 0.0, None).unwrap();
        scenario.add_sensor("STATION-SENSOR", "STATION", 30.0, 45.0, 10.0, None).unwrap();
        let scene = build_scene(&scenario, 0.0, 800, 600);
        assert!(scene.points.len() >= scenario.total_objects());
        assert!(scene.labels.len() >= scenario.total_objects());
        let base = build_scene(&Scenario::sample(), 0.0, 800, 600);
        assert!(scene.lines.len() > base.lines.len());
        for name in ["STATION", "TARGET-1", "STATION-SENSOR", "ISS (ZARYA)"] {
            assert!(object_screen_position(&scenario, name, 0.0, Camera::default(), 800, 600).is_some());
        }
        let map = build_map(&scenario, 0.0, 800, 400);
        assert!(map.points.len() >= scenario.total_objects());
        assert!(map.labels.len() >= scenario.total_objects());
        for name in ["STATION", "TARGET-1", "STATION-SENSOR", "ISS (ZARYA)"] {
            assert!(map_object_position(&scenario, name, 0.0, 800, 400).is_some());
        }
    }

    #[test]
    fn display_frame_and_central_body_change_the_scene() {
        let scenario = Scenario::sample();
        let camera = Camera::default();
        let icrf = build_scene_in_frame(&scenario, 0.0, camera, DisplayFrame::Icrf, CentralBody::Earth, 800, 600);
        let itrf = build_scene_in_frame(&scenario, 0.0, camera, DisplayFrame::Itrf, CentralBody::Earth, 800, 600);
        assert_eq!(icrf.points.len(), itrf.points.len());
        assert!(icrf.points.iter().zip(&itrf.points).any(|(a, b)| (a.x - b.x).abs() > 0.01 || (a.y - b.y).abs() > 0.01));
        let sun = build_scene_in_frame(&scenario, 0.0, camera, DisplayFrame::Icrf, CentralBody::Sun, 800, 600);
        assert!(sun.labels.iter().any(|label| label.text.contains("Earth")));
        let has_body_markers = icrf.labels.iter().any(|label| label.text.contains("Sun") || label.text.contains("Moon"));
        let has_body_notes = icrf.notes.iter().any(|note| note.contains("ephemeris not available"));
        assert!(has_body_markers || has_body_notes);
        let moon = build_scene_in_frame(&scenario, 0.0, camera, DisplayFrame::Icrf, CentralBody::Moon, 800, 600);
        assert!(moon.labels.iter().any(|label| label.text.contains("Earth")));
        assert!(!moon.disks.is_empty());
        let icrf_ground = object_screen_position_in_frame(&scenario, "ISS (ZARYA)", 0.0, camera, DisplayFrame::Icrf, 800, 600);
        let itrf_ground = object_screen_position_in_frame(&scenario, "ISS (ZARYA)", 0.0, camera, DisplayFrame::Itrf, 800, 600);
        assert!(icrf_ground.is_some() && itrf_ground.is_some());
    }

    #[test]
    fn hpop_propagator_renders_orbit_and_subpoint() {
        let mut scenario = Scenario::sample();
        if let Some(satellite) = scenario.satellites.first_mut() {
            satellite.propagator = Propagator::Hpop;
            satellite.hpop = Some(stkcraft_scenario::HpopOptions::default());
        }
        let scene = build_scene(&scenario, 0.0, 640, 480);
        assert!(scene.lines.len() > 10);
    }

    #[test]
    fn cone_rect_and_tracking_sensor_fovs_render() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
        scenario.add_target("TGT", 30.0, -81.0, 0.0, None).unwrap();
        scenario
            .add_sensor_with_fov("CONE", "STATION", SensorFov::Cone { half_angle_deg: 30.0 }, Boresight::Fixed { az_deg: 45.0, el_deg: 10.0 }, None)
            .unwrap();
        scenario
            .add_sensor_with_fov(
                "RECT",
                "STATION",
                SensorFov::Rectangular { half_width_deg: 20.0, half_height_deg: 10.0 },
                Boresight::Tracking { target: "TGT".to_string() },
                None,
            )
            .unwrap();
        let scene = build_scene(&scenario, 0.0, 800, 600);
        assert!(scene.labels.iter().any(|label| label.text == "CONE"));
        assert!(scene.labels.iter().any(|label| label.text == "RECT"));
        assert!(scene.lines.len() > 30);
        let map = build_map(&scenario, 0.0, 800, 400);
        assert!(map.labels.iter().any(|label| label.text == "CONE"));
        assert!(map.labels.iter().any(|label| label.text == "RECT"));
        assert!(map.lines.len() > 30);
    }

    #[test]
    fn access_link_is_drawn_inside_windows_only() {
        let scenario = Scenario::sample();
        let overlay =
            AccessOverlay { from: "ISS (ZARYA)".to_string(), to: "GPS BIIR-2".to_string(), windows: vec![(0.0, 10.0)], color: [110, 220, 255] };
        let active = build_scene_with_access(&scenario, 5.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, Some(&overlay), 800, 600);
        assert!(active.labels.iter().any(|label| label.text == "ACCESS"));
        let inactive = build_scene_with_access(&scenario, 20.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, Some(&overlay), 800, 600);
        assert!(!inactive.labels.iter().any(|label| label.text == "ACCESS"));
        let map = build_map_with_access(&scenario, 5.0, 800, 400, Some(&overlay));
        assert!(map.labels.iter().any(|label| label.text == "ACCESS"));
    }

    #[test]
    fn stars_are_deterministic_and_camera_controls_work() {
        let scenario = Scenario::sample();
        let first = build_scene(&scenario, 0.0, 800, 600);
        let second = build_scene(&scenario, 0.0, 800, 600);
        assert_eq!(first.stars.len(), 220);
        assert_eq!(first.stars.len(), second.stars.len());
        assert!((first.stars[0].x - second.stars[0].x).abs() < 1e-6);
        let camera = Camera::default();
        let projected = project(Vec3::new(6_500.0, 0.0, 0.0), camera, 800, 600, 0.01);
        let mut zoomed = camera;
        zoomed.zoom_by(0.5);
        let zoomed_point = project(Vec3::new(6_500.0, 0.0, 0.0), zoomed, 800, 600, 0.01);
        assert!(zoomed_point.0 > projected.0);
        let mut panned = zoomed;
        panned.pan_by(10.0, 20.0);
        let panned_point = project(Vec3::new(6_500.0, 0.0, 0.0), panned, 800, 600, 0.01);
        assert!((panned_point.0 - (zoomed_point.0 + 10.0)).abs() < 1e-3);
        assert!((panned_point.1 - (zoomed_point.1 + 20.0)).abs() < 1e-3);
        let mut top = Camera::default();
        top.preset(ViewPreset::TopDown);
        assert!(top.pitch > 1.0);
        top.preset(ViewPreset::Inertial);
        assert!((top.pitch - 0.35).abs() < 1e-6);
    }

    #[test]
    fn terminator_night_shading_and_map_ticks_exist() {
        let scenario = Scenario::sample();
        let scene = build_scene(&scenario, 0.0, 800, 600);
        assert!(scene.lines.iter().any(|line| line.color == [96, 148, 96]));
        assert!(scene.lines.iter().any(|line| line.color == [24, 38, 52]));
        let map = build_map(&scenario, 0.0, 800, 400);
        assert!(map.lines.iter().any(|line| line.color == [96, 148, 96]));
        assert!(map.points.len() > scenario.satellites.len() * 2);
    }

    #[test]
    fn selection_highlight_and_label_priority() {
        let scenario = Scenario::sample();
        let mut options = SceneOptions::new().selected("ISS (ZARYA)");
        let scene = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, &options, 800, 600);
        assert!(scene.lines.iter().any(|line| line.width >= 2.5));
        assert!(scene.points.iter().any(|point| point.radius >= 5.5));
        assert_eq!(scene.labels.first().map(|label| label.text.as_str()), Some("ISS (ZARYA)"));
        options.selected = None;
        let plain = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, &options, 800, 600);
        assert!(plain.lines.iter().all(|line| line.color != [250, 248, 236]));
    }

    #[test]
    fn labels_do_not_overlap() {
        let scenario = Scenario::sample();
        let scene = build_scene(&scenario, 0.0, 800, 600);
        let boxes: Vec<(f32, f32, f32, f32)> = scene.labels.iter().map(label_box).collect();
        for (index, left) in boxes.iter().enumerate() {
            for right in boxes.iter().skip(index + 1) {
                assert!(!rects_overlap(*left, *right), "labels overlap: {:?} / {:?}", left, right);
            }
        }
    }

    #[test]
    fn same_anchor_labels_stack_without_overlap() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("Goldstone", 35.43, -116.89, 1.0, None).unwrap();
        scenario.add_target("Target-A", 39.9, 116.4, 0.0, None).unwrap();
        scenario.add_sensor("Goldstone-Sensor", "Goldstone", 8.0, 315.0, 20.0, None).unwrap();
        let scene = build_scene_with_options(
            &scenario,
            0.0,
            Camera::default(),
            DisplayFrame::Icrf,
            CentralBody::Earth,
            &SceneOptions::new().selected("ISS (ZARYA)"),
            1000,
            700,
        );
        let facility = scene.labels.iter().find(|label| label.text == "Goldstone").unwrap();
        let sensor = scene.labels.iter().find(|label| label.text == "Goldstone-Sensor").unwrap();
        assert!(!rects_overlap(label_box(facility), label_box(sensor)), "facility={:?} sensor={:?}", label_box(facility), label_box(sensor));
        assert_eq!(facility.text, "Goldstone");
        assert!(sensor.text.chars().any(|character| character.is_ascii_lowercase()));
        let shade = scene.globe_shade.unwrap();
        let selected = scene.labels.iter().find(|label| label.text == "ISS (ZARYA)").unwrap();
        let selected_box = label_box(selected);
        let center_x = selected_box.0 + selected_box.2 * 0.5;
        let center_y = selected_box.1 + selected_box.3 * 0.5;
        assert!((center_x - shade.x).hypot(center_y - shade.y) >= shade.radius * 0.7);
    }

    #[test]
    fn map_labels_do_not_overlap() {
        let scenario = Scenario::sample();
        let scene = build_map(&scenario, 0.0, 900, 450);
        let boxes: Vec<(f32, f32, f32, f32)> = scene.labels.iter().map(label_box).collect();
        for (index, left) in boxes.iter().enumerate() {
            for right in boxes.iter().skip(index + 1) {
                assert!(!rects_overlap(*left, *right), "map labels overlap: {:?} / {:?}", left, right);
            }
        }
    }

    #[test]
    fn astronomy_views_use_real_relative_positions() {
        let scenario = Scenario::sample();
        let camera = Camera::default();
        let earth = build_scene_in_frame(&scenario, 0.0, camera, DisplayFrame::Icrf, CentralBody::Earth, 1000, 700);
        let sun_label = earth.labels.iter().find(|label| label.text.starts_with("Sun ")).unwrap();
        assert!(sun_label.text.contains("AU"), "Sun label must carry true AU distance: {}", sun_label.text);
        let moon_label = earth.labels.iter().find(|label| label.text.starts_with("Moon ")).unwrap();
        assert!(moon_label.text.contains("km"), "Moon label must carry true distance: {}", moon_label.text);
        let sun_value = sun_label.text.split_whitespace().nth(1).and_then(|value| value.parse::<f64>().ok()).unwrap();
        assert!((0.97..1.03).contains(&sun_value), "Sun distance {sun_value} AU");
        assert!(earth.globe_shade.is_some());
        assert!(earth.disks[1].radius > 5.0);

        let moon = build_scene_in_frame(&scenario, 0.0, camera, DisplayFrame::Icrf, CentralBody::Moon, 1000, 700);
        assert!(moon.labels.iter().any(|label| label.text.contains("Earth")));
        assert!(moon.labels.iter().any(|label| label.text == "Moon"));
        assert!(!moon.disks.is_empty());

        let sun = build_scene_in_frame(&scenario, 0.0, camera, DisplayFrame::Icrf, CentralBody::Sun, 1000, 700);
        assert!(sun.labels.iter().any(|label| label.text.contains("Earth")));
        assert!(sun.labels.iter().any(|label| label.text.contains("Moon")));
        for planet in ["Mercury", "Venus", "Mars", "Jupiter", "Saturn"] {
            assert!(sun.labels.iter().any(|label| label.text.contains(planet)), "missing {planet}");
        }
        assert!(sun.lines.iter().any(|line| line.color == [94, 128, 170]));
    }

    #[test]
    fn camera_zoom_is_exponential_and_clamped() {
        let mut camera = Camera::default();
        camera.zoom_in();
        assert!((camera.zoom - 1.4).abs() < 1e-6);
        camera.zoom_out();
        assert!((camera.zoom - 1.0).abs() < 1e-6);
        camera.zoom_by(100.0);
        assert!(camera.zoom <= 1e2);
        camera.zoom_by(-100.0);
        assert!(camera.zoom >= 1e-4);
        camera.reset();
        assert_eq!(camera.zoom, 1.0);
    }

    #[test]
    fn scale_bar_exists_and_axis_triad_is_opt_in() {
        let scenario = Scenario::sample();
        let scene = build_scene(&scenario, 0.0, 800, 600);
        assert!(scene.labels.iter().any(|label| label.text.ends_with("km")));
        for axis in ["X", "Y", "Z"] {
            assert!(!scene.labels.iter().any(|label| label.text == axis));
        }
        let mut options = SceneOptions::new();
        options.axes = true;
        let with_axes = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, &options, 800, 600);
        for axis in ["X", "Y", "Z"] {
            assert!(with_axes.labels.iter().any(|label| label.text == axis));
        }
    }

    #[test]
    fn map_cities_and_access_timeline_exist() {
        let scenario = Scenario::sample();
        let map = build_map(&scenario, 0.0, 900, 450);
        assert!(map.labels.iter().any(|label| label.text == "Beijing"));
        let overlay = AccessOverlay {
            from: "ISS (ZARYA)".to_string(),
            to: "GPS BIIR-2".to_string(),
            windows: vec![(0.0, 10.0), (20.0, 30.0)],
            color: [110, 220, 255],
        };
        let active = build_map_with_access(&scenario, 5.0, 900, 450, Some(&overlay));
        assert!(active.labels.iter().any(|label| label.text == "ACCESS WINDOWS"));
        assert!(active.lines.iter().any(|line| line.width >= 4.0));
    }

    #[test]
    fn globe_shading_is_present() {
        let scenario = Scenario::sample();
        let scene = build_scene(&scenario, 0.0, 640, 480);
        assert!(scene.globe_shade.is_some());
        let shade = scene.globe_shade.unwrap();
        assert!(shade.radius > 1.0);
    }

    #[test]
    fn textures_and_graticule_rotate_with_time() {
        let scenario = Scenario::sample();
        let t0 = build_scene(&scenario, 0.0, 800, 600);
        let t6 = build_scene(&scenario, 360.0, 800, 600);
        let image0 = t0.images.first().unwrap();
        let image6 = t6.images.first().unwrap();
        assert_eq!(image0.rgba.len(), image6.rgba.len());
        assert_ne!(image0.rgba, image6.rgba, "texture must rotate with GMST");
        let grid = |scene: &Scene| -> Vec<Vec<(f32, f32)>> {
            scene.lines.iter().filter(|line| line.color == [26, 62, 90] || line.color == [54, 132, 186]).map(|line| line.points.clone()).collect()
        };
        assert_ne!(grid(&t0), grid(&t6), "graticule must rotate with GMST");
        let itrf0 = build_scene_in_frame(&scenario, 0.0, Camera::default(), DisplayFrame::Itrf, CentralBody::Earth, 800, 600);
        let itrf6 = build_scene_in_frame(&scenario, 360.0, Camera::default(), DisplayFrame::Itrf, CentralBody::Earth, 800, 600);
        assert_eq!(itrf0.images.first().unwrap().rgba, itrf6.images.first().unwrap().rgba, "ITRF Earth texture is fixed");
        assert_eq!(grid(&itrf0), grid(&itrf6), "ITRF graticule is fixed");
        let moon0 = build_scene_in_frame(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Moon, 800, 600);
        let moon6 = build_scene_in_frame(&scenario, 360.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Moon, 800, 600);
        assert_ne!(moon0.images.first().unwrap().rgba, moon6.images.first().unwrap().rgba, "Moon texture must rotate");
        assert!((body_rotation_rad("earth", TaiSeconds(0.0), false) - body_rotation_rad("earth", TaiSeconds(360.0), false)).abs() > 0.01);
        assert!(body_rotation_rad("earth", TaiSeconds(1234.0), true).abs() < 1e-12);
    }

    #[test]
    fn textured_globe_night_side_is_readable() {
        let image = build_textured_globe_at("earth", Camera::default(), 800, 600, 0.01, 1.3).unwrap();
        let mut visible = 0_u32;
        let mut total = 0_u64;
        for pixel in image.rgba.chunks_exact(4) {
            if pixel[3] > 128 {
                visible += 1;
                total += u64::from(pixel[0]) + u64::from(pixel[1]) + u64::from(pixel[2]);
            }
        }
        assert!(visible > 0);
        let average = total as f64 / (f64::from(visible) * 3.0);
        assert!(average > 18.0, "texture too dark, average {average}");
    }

    #[test]
    fn body_catalog_and_approximate_orbits() {
        let planets = BodyCatalog::planets().count();
        assert_eq!(planets, 8, "eight major planets; Pluto is a dwarf planet");
        assert!(BodyCatalog::dwarf_planets().any(|body| body.id == "pluto"));
        assert!(BodyCatalog::satellites().count() >= 22);
        for required in ["sun", "earth", "jupiter", "saturn", "moon", "phobos", "io", "titan", "ariel", "triton", "charon"] {
            assert!(BodyCatalog::get(required).is_some(), "missing {required}");
        }
        let earth = BodyCatalog::get("earth").unwrap();
        assert!((earth.radius_km - EARTH_RADIUS_KM).abs() < 1e-9);
        let t = TaiSeconds(800_000_000.0);
        let moon = body_geocentric_position_icrf("moon", t).unwrap().norm();
        assert!((350_000.0..410_000.0).contains(&moon));
        let jupiter = body_geocentric_position_icrf("jupiter", t).unwrap().norm() / AU_KM;
        assert!((3.8..6.5).contains(&jupiter));
        let phobos = body_geocentric_position_icrf("phobos", t).unwrap().norm() - body_geocentric_position_icrf("mars", t).unwrap().norm();
        assert!(phobos.abs() < 30_000.0);
        assert_eq!(CentralBody::from_id("jupiter"), Some(CentralBody::Jupiter));
    }

    #[test]
    fn catalog_contains_full_named_satellite_set() {
        assert!(BodyCatalog::all().len() >= 150, "catalog only has {}", BodyCatalog::all().len());
        assert!(BodyCatalog::satellites().count() >= 140);
        for required in ["amalthea", "himalia", "phoebe", "janus", "puck", "proteus", "nereid", "nix", "hydra", "styx"] {
            let body = BodyCatalog::get(required).unwrap_or_else(|| panic!("missing {required}"));
            assert!(body.parent.is_some());
            assert!(body.naif_id > 0);
        }
        let mut ids: Vec<&str> = BodyCatalog::all().iter().map(|body| body.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), BodyCatalog::all().len(), "catalog ids must be unique");
        let major = BodyCatalog::get("amalthea").unwrap();
        assert_eq!(major.ephemeris_status(), "approximate");
        let unknown = BodyCatalog::get("leda").unwrap();
        assert_eq!(unknown.ephemeris_status(), "unavailable");
        assert_eq!(BodyCatalog::get("earth").unwrap().ephemeris_status(), "analytic");
        assert!(BodyCatalog::get("jupiter").unwrap().is_planet());
        assert!(BodyCatalog::get("pluto").unwrap().is_dwarf_planet());
    }

    #[test]
    fn body_position_override_uses_exact_state() {
        let scenario = Scenario::sample();
        let override_position = Vec3::new(500_000.0, 0.0, 0.0);
        let options = SceneOptions::new().with_body_position("moon", override_position);
        assert_eq!(options.body_position("moon"), Some(override_position));
        let scene = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, &options, 1000, 700);
        assert!(scene.labels.iter().any(|label| label.text.starts_with("Moon 500000 km")), "override distance not used");
    }

    #[test]
    fn textured_globe_image_is_rgba() {
        let scenario = Scenario::sample();
        let scene = build_scene(&scenario, 0.0, 800, 600);
        assert!(!scene.images.is_empty());
        let image = &scene.images[0];
        assert_eq!(image.rgba.len() as u32, image.image_width * image.image_height * 4);
        assert!(image.width > 0.0 && image.height > 0.0);
        assert!(build_textured_globe("earth", Camera::default(), 800, 600, 0.01).is_some());
    }

    #[test]
    fn solar_system_contains_planets_and_moons() {
        let scenario = Scenario::sample();
        let scene = build_scene_in_frame(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Sun, 1000, 700);
        for name in ["Earth", "Jupiter", "Uranus", "Neptune", "Pluto", "Titan", "Ganymede", "Triton"] {
            assert!(scene.labels.iter().any(|label| label.text.contains(name)), "solar system missing {name}");
        }
        assert!(scene.lines.iter().any(|line| line.color == [94, 128, 170]));
    }

    #[test]
    fn solar_overview_fits_outer_planets_and_draws_complete_tracks() {
        let scenario = Scenario::sample();
        let options = SceneOptions::new();
        let scene = build_solar_system(&scenario, 0.0, Camera::default(), &options, 1000, 700);
        for body in BodyCatalog::planets() {
            let marker = solar_system_body_screen_position(body.id, &scenario, 0.0, Camera::default(), &options, 1000, 700).unwrap();
            assert!((20.0..980.0).contains(&marker.0), "{} outside viewport", body.id);
            assert!((20.0..680.0).contains(&marker.1), "{} outside viewport", body.id);
            assert!(scene.labels.iter().any(|label| label.text == body.name));
        }
        assert_eq!(scene.lines.iter().filter(|line| line.points.len() == 181).count(), 8);
        for track in scene.lines.iter().filter(|line| line.points.len() == 181) {
            assert_eq!(track.points.first(), track.points.last());
        }
        assert!(scene.notes.iter().any(|note| note.contains("analytic")));
        for (width, height) in [(0, 0), (1, 1), (32, 32), (199, 63)] {
            assert!(build_solar_system(&scenario, 0.0, Camera::default(), &options, width, height).points.is_empty());
        }
    }

    #[test]
    fn solar_overview_picking_uses_spk_override_and_camera() {
        let scenario = Scenario::sample();
        let tai = time_at(&scenario, 0.0);
        let sun = body_geocentric_position_icrf("sun", tai).unwrap();
        let options = SceneOptions::new().with_body_position("neptune", sun + Vec3::new(10.0 * AU_KM, 0.0, 0.0));
        let mut camera = Camera::default();
        let before = solar_system_body_screen_position("neptune", &scenario, 0.0, camera, &options, 1000, 700).unwrap();
        camera.pan_by(20.0, -10.0);
        let after = solar_system_body_screen_position("neptune", &scenario, 0.0, camera, &options, 1000, 700).unwrap();
        assert!((after.0 - before.0 - 20.0).abs() < 0.001);
        assert!((after.1 - before.1 + 10.0).abs() < 0.001);
        assert!(solar_system_body_screen_position("unknown", &scenario, 0.0, camera, &options, 1000, 700).is_none());
    }

    #[test]
    fn milky_way_background_and_sun() {
        let scenario = Scenario::sample();
        let scene = build_milky_way(&scenario, 0.0, 640, 360);
        assert!(scene.images.iter().any(|image| image.background));
        assert!(scene.labels.iter().any(|label| label.text == "Sun"));
    }

    fn multi_body_scenario() -> Scenario {
        let mut scenario = Scenario::sample();
        let elements = stkcraft_scenario::OrbitElements {
            semi_major_axis_km: 10_000.0,
            eccentricity: 0.01,
            inclination_deg: 25.0,
            raan_deg: 40.0,
            arg_perigee_deg: 10.0,
            true_anomaly_deg: 0.0,
        };
        scenario.add_satellite_orbit("MARS-ORBITER", BodyId::Mars, Some(elements), None, None).unwrap();
        scenario.add_facility_on_body("MARS-BASE", BodyId::Mars, 18.0, 77.0, 0.0, None).unwrap();
        scenario.add_target_on_body("MARS-TARGET", BodyId::Mars, -20.0, 120.0, 0.0, None).unwrap();
        scenario
    }

    #[test]
    fn objects_are_relative_to_current_central_body() {
        let scenario = multi_body_scenario();
        let mars_global = scenario.object_state("MARS-ORBITER", stkcraft_frames::Frame::Icrf, 0.0).unwrap().position;
        let mars_origin = scenario.body_origin_icrf(BodyId::Mars, 0.0).unwrap();
        let expected_relative = mars_global - mars_origin;
        let actual_mars = object_position(&scenario, "MARS-ORBITER", DisplayFrame::Icrf, 0.0, CentralBody::Mars).unwrap();
        assert!((actual_mars - expected_relative).norm() < 1e-6);
        let actual_earth = object_position(&scenario, "MARS-ORBITER", DisplayFrame::Icrf, 0.0, CentralBody::Earth).unwrap();
        assert!((actual_earth - mars_global).norm() < 1e-6);
        assert!((actual_mars - actual_earth).norm() > 1.0e7);

        let earth_sat = scenario.satellites.first().map(|satellite| satellite.name.clone()).unwrap();
        let earth_under_earth = object_position(&scenario, &earth_sat, DisplayFrame::Icrf, 0.0, CentralBody::Earth).unwrap();
        let earth_under_mars = object_position(&scenario, &earth_sat, DisplayFrame::Icrf, 0.0, CentralBody::Mars).unwrap();
        assert!((earth_under_earth - earth_under_mars).norm() > 1.0e7);

        let mars_scene = build_scene_in_frame(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Mars, 1000, 700);
        assert!(mars_scene.labels.iter().any(|label| label.text.contains("MARS-ORBITER")));
        assert!(mars_scene.labels.iter().any(|label| label.text.contains("MARS-BASE")));
        assert!(mars_scene.lines.iter().any(|line| line.points.len() > 10));
        let earth_scene = build_scene_in_frame(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, 1000, 700);
        assert_ne!(
            mars_scene.labels.iter().map(|label| label.text.clone()).collect::<Vec<_>>(),
            earth_scene.labels.iter().map(|label| label.text.clone()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn body_fixed_display_frame_rotates_relative_vectors() {
        let scenario = multi_body_scenario();
        let time = time_at(&scenario, 0.0);
        let relative_icrf = object_position(&scenario, "MARS-ORBITER", DisplayFrame::Icrf, 0.0, CentralBody::Mars).unwrap();
        let expected = stkcraft_ephem::BodyFrame::body_fixed(BodyId::Mars).transform_from_icrf(relative_icrf, time).unwrap();
        let actual = object_position(&scenario, "MARS-ORBITER", DisplayFrame::BodyFixed, 0.0, CentralBody::Mars).unwrap();
        assert!((actual - expected).norm() < 1e-9);
        assert!((actual.norm() - relative_icrf.norm()).abs() < 1e-9);
        assert!((actual - relative_icrf).norm() > 1.0);

        let earth = Scenario::sample();
        let sat = earth.satellites.first().map(|satellite| satellite.name.clone()).unwrap();
        let itrf = object_position(&earth, &sat, DisplayFrame::Itrf, 0.0, CentralBody::Earth).unwrap();
        let body_fixed = object_position(&earth, &sat, DisplayFrame::BodyFixed, 0.0, CentralBody::Earth).unwrap();
        assert!((itrf - body_fixed).norm() < 1e-9, "Earth BodyFixed must preserve ITRF/EOP path");

        let mut options = SceneOptions::new();
        options.axes = true;
        let mars_fixed = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::BodyFixed, CentralBody::Mars, &options, 900, 600);
        let mars_icrf = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Mars, &options, 900, 600);
        assert!(!mars_fixed.points.is_empty());
        assert!(mars_fixed.labels.iter().any(|label| label.text.contains("MARS-ORBITER")));
        assert!(mars_fixed.labels.iter().any(|label| label.text == "X"));
        assert_ne!(
            mars_fixed.points.iter().map(|point| (point.x, point.y)).collect::<Vec<_>>(),
            mars_icrf.points.iter().map(|point| (point.x, point.y)).collect::<Vec<_>>()
        );
        let map = build_map_for_body_frame(&scenario, 0.0, 700, 350, CentralBody::Mars, DisplayFrame::BodyFixed, &options);
        assert!(map.notes.iter().any(|note| note.contains("Body-fixed")));
        assert!(map.labels.iter().any(|label| label.text.contains("MARS-BASE")));
    }

    #[test]
    fn non_earth_map_is_direction_view_and_access_uses_global_positions() {
        let scenario = multi_body_scenario();
        let options = SceneOptions::new();
        let mars_map = build_map_for_body(&scenario, 0.0, 900, 450, CentralBody::Mars, &options);
        assert!(mars_map.notes.iter().any(|note| note.contains("direction")));
        assert!(mars_map.labels.iter().any(|label| label.text.contains("MARS-BASE")));
        let earth_map = build_map_for_body(&scenario, 0.0, 900, 450, CentralBody::Earth, &options);
        assert!(earth_map.lines.iter().any(|line| line.color == [54, 132, 186]));
        let overlay =
            AccessOverlay { from: "MARS-ORBITER".to_string(), to: "MARS-BASE".to_string(), windows: vec![(-10.0, 10.0)], color: [110, 220, 255] };
        let access = build_scene_with_access(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Mars, Some(&overlay), 900, 600);
        assert!(access.labels.iter().any(|label| label.text == "ACCESS"));
    }

    #[test]
    fn generic_planet_centered_scene_builds() {
        let scenario = Scenario::sample();
        let scene = build_scene_in_frame(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Jupiter, 800, 600);
        assert!(scene.labels.iter().any(|label| label.text == "Jupiter"));
        assert!(!scene.images.is_empty());
        let callisto = build_scene_in_frame(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Callisto, 800, 600);
        assert!(callisto.notes.iter().any(|note| note.contains("approximate")));
    }

    #[test]
    fn render_png_writes_a_png() {
        let s = Scenario::sample();
        let scene = build_scene(&s, 0.0, 320, 200);
        let dir = std::env::temp_dir().join("stkcraft-render-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scene.png");
        render_png(&scene, 320, 200, &path).unwrap();
        let image = image::open(&path).unwrap();
        assert_eq!(image.width(), 320);
        assert_eq!(image.height(), 200);
        let _ = std::fs::remove_file(&path);
    }
}
