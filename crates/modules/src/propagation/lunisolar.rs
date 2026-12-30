//! Fixed source contract for Earth-orbit HPOP perturbations.
//! SHA-256 values name external inputs. No kernel bytes are distributed here.
pub const ID: &str = "hpop.de440s.tt.dualCone.v2";
pub const SPK_SHA256: &str = "c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2";
pub const LSK_SHA256: &str = "678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b";
pub const GM_SHA256: &str = "924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140";

pub const PINS: [&str; 4] = [ID, SPK_SHA256, LSK_SHA256, GM_SHA256];

// NAIF gm_de440.tpc, BODY10_GM and BODY301_GM, km³/s² (TDB scaling).
pub const SUN_GM_TDB: f64 = 1.327_124_400_412_794_2e11;
pub const MOON_GM_TDB: f64 = 4.902_800_118_457_55e3; // nearest f64, checked against the kernel

// IAU 2000 B1.9 and 2006 B3. A constant scale change of lengths and
// mass parameters only. This is not a relativistic BCRS to GCRS transform.
pub const TDB_TO_TT_SCALE: f64 = (1. - upstream_time::coord::L_G) / (1. - upstream_time::coord::L_B);
pub const SUN_GM_TT: f64 = SUN_GM_TDB * TDB_TO_TT_SCALE;
pub const MOON_GM_TT: f64 = MOON_GM_TDB * TDB_TO_TT_SCALE;

// IAU 2012 B2, IAU 2015 B3 and the SI definition of the metre.
// Nominal irradiance is a reference value, not a measurement for the epoch.
pub const AU_KM: f64 = 149_597_870.7;
pub const SUN_RADIUS_KM: f64 = 695_700.;
pub const SOLAR_IRRADIANCE_W_M2: f64 = 1361.;
pub const LIGHT_SPEED_M_S: f64 = 299_792_458.;
pub const PRESSURE_AT_AU_N_M2: f64 = SOLAR_IRRADIANCE_W_M2 / LIGHT_SPEED_M_S;

/// Geometric states of the solar disk, including annular overlap as partial.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lighting {
    Sunlight,
    Penumbra,
    Umbra,
}

pub const LIGHTING_ID: &str = "earth-lighting-dual-cone-v1";
pub const LIGHTING_LEMMA: &str = "Stkcraft.earth_lighting";
