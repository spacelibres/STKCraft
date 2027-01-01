//! Shared entry points for independently maintained scientific libraries.
//! No host, session, transport, file discovery or credentials belong here.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod access;
pub mod atmosphere;
mod bounded;
pub use bounded::bounded_items;
pub mod environment;
pub mod horizontal;
pub mod propagation;

use serde_json::{Value, json};
use stkcraft_trace::function_result;

/// Keep the upstream epoch distinct from the persisted mission epoch.
pub mod time {
    pub mod bulletin;
    pub mod julian;
    pub mod tle;
    /// Host limit on the final DELTET/DELTA_AT table, including appended rows.
    pub const MAX_LSK_TRANSITIONS: usize = 128;
    pub use upstream_time::calendar::{checked_jdn_to_calendar, gregorian_to_jdn};
    pub use upstream_time::convert::{tai_to_utc, ut1_minus_utc, utc_to_tai};
    pub use upstream_time::{Calendar, Epoch, LeapEntry, LeapSecondPolicy, LeapSecondTable, TimeError, UtcDateTime, parse_kernel_date};
    pub use upstream_time::{EopSample, EopTable, EtEvaluation, ImplicitEtError, ImplicitEtModel, SclkKernel, SclkTimeSystem};
}

/// Shared limit on in-memory binary kernel images, including CK snapshots.
pub const MAX_BINARY_KERNEL_MEMORY_BYTES: u64 = 32 * 1024 * 1024;

/// Numerical and owned-image adapters. File access and frame declarations belong to the host.
#[cfg(feature = "geometry")]
pub mod geometry {
    pub mod osculating;
    pub mod relative;
    pub const MAX_INERTIAL_SAMPLES: usize = 64;
    pub use stkcraft_geocalc::State as CartesianState;
    pub use stkcraft_geocalc::ck::CkKernel;
    pub use stkcraft_geocalc::fov::separation;
    pub use stkcraft_geocalc::orbit::{orbit_asin_profile, orbit_math_profile};
    pub use stkcraft_geocalc::separation::{checked_separation, unit_direction};
    pub use stkcraft_geocalc::spk::records::{
        ChebyshevSelection, MAX_RECORD_WORDS, Triplet, chebyshev_record, sampled_window_in_segment, window_start,
    };
    pub use stkcraft_geocalc::{CoordinateSystem, PckConstantRecord, TextPck, matrix_to_quaternion, planetodetic_to_rectangular, to_coordinates};
}

/// The verifier checks these host pins before using upstream evidence.
pub mod formal {
    pub const VERSION: &str = "0.1.16";
    pub const REPOSITORY: &str = "https://github.com/spacelibres/STKCraft-MathLib4";
    pub const REVISION: &str = "98e4d3a6730adff2608dee5c23701f6da65f6e12";
    pub const BUNDLE_SHA256: &str = "1e1c1c6877f0f44dfb64fa612a91d82eb41ab18fa9bb298a90f29c24dae5212f";
    // Independent of the scoped formula bundle. The host exposes only the
    // reviewed identity and names. Lean input bytes stay in the verifier.
    pub const CK_LAYOUT_SHA256: &str = "1a9ed27569f9e8036342163fa8421763d5b8755eeee933ee2ccde399392ecdc9";
    pub const QUATERNION_SHA256: &str = "b9a06fb6656fea23c857d748386ccd841580ac5118e6d78a57fa2cc2bc6ce97a";
    pub const CK_WINDOW_SHA256: &str = "58757df42a375b6452028ddca8cfae5d6abd27f7916d412b0cecaaa65f1b5b34";
    pub const CK_HISTORY_SHA256: &str = "42a34e143ee74418805cac2977ad2dfe6bd03939c524d089371293901507dcc9";
    pub const PCK_CONSTANTS_SHA256: &str = "fe64b8c5e76ed4dd32ce612017b2432c4b7f128dbca912d23038c289d871386a";
    pub const BINARY64_SHA256: &str = "5f5a44504c8f793f9eebdd87dc8239468179b939b78e9504532288e783949882";
    pub const DECIMAL64_SHA256: &str = "08e1433f1f92c9f0b9923fc3cf3a1375e0797a70a3ab208e57d09d23885b1f43";
    pub const OSCULATING_SHA256: &str = "45dc0d98e9f7e3b195037bfc13db1893a42a68ef5a1867ec85b13dedeb7a57bb";
    pub const RELATIVE_SHA256: &str = "5e5284e6dc28e13d404294991cc4d6b08c78a801e208326621327064f39d2b17";
    pub const RELATIVE_THEOREMS: [&str; 7] = [
        "Stkcraft.GeoCalc.relative_radius",
        "Stkcraft.GeoCalc.relative_axis_positive",
        "Stkcraft.GeoCalc.relative_axis_negative",
        "Stkcraft.GeoCalc.relative_reverse",
        "Stkcraft.GeoCalc.relative_ra",
        "Stkcraft.GeoCalc.relative_dec",
        "Stkcraft.GeoCalc.relative_speed",
    ];
    pub const OSCULATING_THEOREMS: [&str; 7] = [
        "Stkcraft.GeoCalc.osc_momentum",
        "Stkcraft.GeoCalc.osc_eccentricity",
        "Stkcraft.GeoCalc.osc_eccentricity_energy",
        "Stkcraft.GeoCalc.osc_ellipse",
        "Stkcraft.GeoCalc.osc_parabola",
        "Stkcraft.GeoCalc.osc_hyperbola",
        "Stkcraft.GeoCalc.osc_periapsis",
    ];
    pub const DECIMAL64_THEOREMS: [&str; 6] = [
        "Stkcraft.GeoCalc.decimal_fold",
        "Stkcraft.GeoCalc.decimal_append",
        "Stkcraft.GeoCalc.decimal_scale",
        "Stkcraft.GeoCalc.decimal_denominator",
        "Stkcraft.GeoCalc.decimal64_certificate",
        "Stkcraft.GeoCalc.decimal64_unique",
    ];
    pub const PCK_MAX_COMPONENTS: usize = 512;
    pub const PCK_MAX_FILES: usize = 8;
    pub const PCK_MAX_TOKEN_BYTES: usize = 128;
    pub const BINARY64_THEOREMS: [&str; 8] = [
        "Stkcraft.GeoCalc.binary64_step",
        "Stkcraft.GeoCalc.binary64_order",
        "Stkcraft.GeoCalc.binary64_parity",
        "Stkcraft.GeoCalc.binary64_distance",
        "Stkcraft.GeoCalc.binary64_rounding",
        "Stkcraft.GeoCalc.binary64_unique",
        "Stkcraft.GeoCalc.binary64_exists",
        "Stkcraft.GeoCalc.binary64_certificate",
    ];
    pub const PCK_CONSTANTS_THEOREMS: [&str; 7] = [
        "Stkcraft.GeoCalc.pck_gm",
        "Stkcraft.GeoCalc.pck_radii",
        "Stkcraft.GeoCalc.pck_wrong_arity",
        "Stkcraft.GeoCalc.pck_not_positive",
        "Stkcraft.GeoCalc.pck_distance",
        "Stkcraft.GeoCalc.pck_nearest",
        "Stkcraft.GeoCalc.pck_even_neighbor",
    ];
    pub const CK_HISTORY_THEOREMS: [&str; 8] = [
        "Stkcraft.GeoCalc.ck_scan_miss",
        "Stkcraft.GeoCalc.ck_scan_priority",
        "Stkcraft.GeoCalc.ck_batch_reset",
        "Stkcraft.GeoCalc.ck_batch_reverse",
        "Stkcraft.GeoCalc.ck_gap_earlier",
        "Stkcraft.GeoCalc.ck_gap_later",
        "Stkcraft.GeoCalc.ck_rate_change",
        "Stkcraft.GeoCalc.ck_rate_agree",
    ];
    pub const CK_WINDOW_THEOREMS: [&str; 12] = [
        "Stkcraft.GeoCalc.ck_window",
        "Stkcraft.GeoCalc.ck_exact",
        "Stkcraft.GeoCalc.ck_endpoint_error",
        "Stkcraft.GeoCalc.ck_clock_offset",
        "Stkcraft.GeoCalc.ck_nearest_grid",
        "Stkcraft.GeoCalc.ck_lower_260",
        "Stkcraft.GeoCalc.ck_lower_6140",
        "Stkcraft.GeoCalc.ck_et_inverse",
        "Stkcraft.GeoCalc.ck_et_residual",
        "Stkcraft.GeoCalc.ck_et_units",
        "Stkcraft.GeoCalc.ck_et_exact",
        "Stkcraft.GeoCalc.ck_et_gap",
    ];
    pub const QUATERNION_THEOREMS: [&str; 7] = [
        "Stkcraft.GeoCalc.q_scale_bounds",
        "Stkcraft.GeoCalc.q_len_scale",
        "Stkcraft.GeoCalc.q_product_scale",
        "Stkcraft.GeoCalc.q_gram",
        "Stkcraft.GeoCalc.q_det",
        "Stkcraft.GeoCalc.q_rate_scale",
        "Stkcraft.GeoCalc.q_stress",
    ];
    pub const CK_LAYOUT_THEOREMS: [&str; 7] = [
        "Stkcraft.GeoCalc.daf_record",
        "Stkcraft.GeoCalc.ck2_count",
        "Stkcraft.GeoCalc.ck_group",
        "Stkcraft.GeoCalc.ck_sample",
        "Stkcraft.GeoCalc.ck_extent",
        "Stkcraft.GeoCalc.ck6_directory",
        "Stkcraft.GeoCalc.ck6_range",
    ];
}

pub const ATTITUDE_FORMULA: &str = "frames.rotation.quaternion";
pub const LOCAL_AXES_FORMULA: &str = "frames.rotation.enu";
pub const KEPLER_FORMULA: &str = "orbit.twobody.kepler";
pub const ZXZ_FORMULA: &str = "frames.rotation.perifocal";
pub const SGP4_INITL_FORMULA: &str = "orbit.sgp4.initl";
pub const SGP4_DEEP_SPACE_PERIOD_MIN: f64 = 225.;
pub const SGP4_RESONANCE_STEP_MIN: f64 = 720.;
pub const SGP4_MAX_RESONANCE_STEPS: usize = 10_000;
pub const J2_SECULAR_FORMULA: &str = "orbit.j2.secular";
pub const ZONAL_FORCE_FORMULA: &str = "orbit.forces.j2j4";
/// State evidence uses these identifiers in order. TLE already supplies
/// mean anomaly, so it does not depend on true-to-mean anomaly conversion.
pub const ELLIPTIC_STATE_FORMULAS: [&str; 3] = [KEPLER_FORMULA, ZXZ_FORMULA, "orbit.twobody.elements"];

/// Pins reviewed against public release metadata. Registry archives supply
/// the source commit in .cargo_vcs_info.json. The service reference is
/// metadata only and grants neither compatibility nor permission to send.
pub mod releases {
    /// Domain, public repository and SHA-256 of CHANGELOG.md at the reviewed commit.
    /// Raw upstream bytes are pinned before any platform newline conversion.
    pub const PUBLIC: [(&str, &str, &str); 5] = [
        ("time", "STKCraft-time", "140aafa720691085a403c26e410aa0fe972cf1e712aa03153afb47a9556d35cf"),
        ("geometry", "STKCraft-Geocalc", "a87b0ec3dbf6ff1fc5cab15cf1d7e851787998d590bf83f3f3f9b8c03ea0b1d5"),
        ("environment", "STKCraft-SpaceEnv", "0202d880b5185175814c24811a9d8d6239c2996faa5731f5b3e184a79e0f3722"),
        ("formal", "STKCraft-MathLib4", "8d1f7af4e6f60cd95a0b824ecff9e1d596a737bf6d03591dd50f5164c73e888c"),
        ("safety", "spacesafety", "cf8939c900a80263704f8c6b7eb4185841eec81bfbc2e2556e1b4e5854046771"),
    ];
    pub const TIME_REVISION: &str = "6bf24b632d9e8889a73df5fca00e5ee97fa6dd06";
    pub const TIME_SHA256: &str = "ee6696b75ef7161def77ad4021637a9578534b91e76030e19dad0184b5e7f402";
    pub const GEOMETRY_REVISION: &str = "75281c37ccbb4ba7d0768c25f8be2b7d664b4539";
    pub const GEOMETRY_SHA256: &str = "6d183f298736844e2a4a7832dd44ff9092f893b5e842f7863fefa86dc05ce962";
    pub const ENVIRONMENT_REVISION: &str = "3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902";
    pub const SAFETY_REVISION: &str = "b14487f4d30f15d6d4ac223ffbe1abc20d1ca9b5";
    pub const SAFETY_REFERENCE_VERSION: &str = "0.1.237";
}

/// The product version alone cannot distinguish integration iterations in
/// the same PR. Keep this small enough for WASM and offline Rust clients.
pub fn assembly_identity() -> Value {
    let identity = json!({
        "schema":"stkcraft.assembly.v1",
        "workspaceVersion":env!("CARGO_PKG_VERSION"),
        "planRevision":"P2fc",
        "updated":"2026-12-31"
    });
    function_result("modules::assembly_identity", || json!({"input":{},"output":identity,"error":false}));
    identity
}

/// Inclusive aperture predicate at actual cone probes.
pub const CONE_MODEL: &str = "unit-atan2-inclusive-v1";
pub const CONE_FORMULA: &str = "sensor.fov.conic";

pub fn cone_contract() -> Value {
    let model = json!({
        "id":CONE_MODEL,"formula":CONE_FORMULA,"provider":"stkcraft-geocalc",
        "revision":releases::GEOMETRY_REVISION,"packageSha256":releases::GEOMETRY_SHA256,
        "call":"separation.unit_direction","angle":"atan2","unit":"rad","inclusive":true,
        "zero":"reject","certified":false
    });
    function_result("modules::cone_contract", || json!({"input":{"source":releases::GEOMETRY_REVISION},"output":model,"error":false}));
    model
}

/// Recipient identity for private host review. This is never a network address or a grant.
pub const SAFETY_RECIPIENT: &str = "spacesafety";

/// Local validation before a private host is asked for consent.
pub const SAFETY_COVARIANCE_FORMULA: &str = "stats.covariance.psd";

/// Static integration routes. Never use these as grants, live service checks or proof evidence.
pub fn catalog() -> Value {
    let geometry = if cfg!(feature = "geometry") { "rust" } else { "unlinked" };
    use propagation::{HpopConfig, Integrator, PropagatorKind, egm96, lunisolar};
    let epoch_query = json!({"entry":"CkSnapshot::pointing_at_et","scale":"TDB seconds past J2000","continuous":true,
            "defaultMaxEtOffsetSeconds":0,"limit":"exactBinary64Difference","roundTrip":"clockRoundTripSeconds",
            "matchOffset":"etOffsetSeconds","evidence":"modules.formal.ckWindow"});
    let mut ck = json!({"entry":"Type1Clock::ck_descriptor_times","dimensions":[2,6],
        "binding":["spacecraftId","instrument","frame","ckSha256"],
        "scope":"descriptor endpoints only","pointing":cfg!(feature="geometry"),"largeFileDescriptors":"LTL-IEEE",
        "snapshot":{"entry":"Type1Clock::ck_snapshot","query":"CkSnapshot::pointing",
          "ownedEntry":"Type1Clock::into_ck_snapshot","binding":"Engine::bind_pointing",
          "command":"kernel.pointing","hostSelectionRequired":true,"mcpFileSelection":false,
          "pin":"kernel.list.pointingSource.sha256","timeInput":"encodedTicks","etOutput":"TDB seconds past J2000",
          "miss":"found=false","missingAngularVelocity":null,
          "binary":["LTL-IEEE","BIG-IEEE"],"maxBytes":MAX_BINARY_KERNEL_MEMORY_BYTES,
          "toleranceTicks":0,"queryIn":"CkSnapshot::pointing_in","window":"closedBinary64Endpoints",
          "match":"matchedTicks","shift":"tickOffset","boundaryFlag":"deltaExceedsTolerance","rateSearch":"independent",
          "outputFrame":{"default":"native","conversion":"singleInertialSource","inertialIds":[1,21]},
          "rotation":"referenceToInstrument","angularVelocity":"reference rad/s",
          "review":"geocalc://ck-layout","provider":"stkcraft-geocalc","revision":releases::GEOMETRY_REVISION,
          "quaternionPolicy":"checked","rescalingAvailable":false,"unsafeSquaredNorm":"error",
          "packageSha256":releases::GEOMETRY_SHA256,"checkedQuaternions":true,"certified":false}});
    ck["snapshot"]["timeInputs"] = json!(["encodedTicks", "requestEtTdbSeconds"]);
    ck["snapshot"]["epochQuery"] = epoch_query;
    ck["snapshot"]["boundaryComparison"] = json!("exactBinary64Difference");
    ck["snapshot"]["replay"] = json!({"params":"replayParams","timeInput":"original","sourcePinRequired":true,
        "tickQuery":"CkSnapshot::pointing_at_ticks","projection":"tickProjection","preserved":"ticksPreserved",
        "inverse":"roundTripTicks","inverseUnavailable":null,"resultPin":"expectedResultSha256","mismatch":"stale_analysis","ck6History":"native"});
    let mut routes = json!({
        "time":{
            "binding":"rust","package":"stkcraft-time","version":"0.2.10","revision":releases::TIME_REVISION,"packageSha256":releases::TIME_SHA256,
            "calls":["utc_to_tai","tai_to_utc","delta_at_for_jdn","parse_kernel_date","EopTable.from_finals2000a","convert.ut1_minus_utc",
                     "calendar.gregorian_to_jdn","calendar.checked_jdn_to_calendar",
                     "ImplicitEtModel.new","ImplicitEtModel.evaluate","ImplicitEtModel.epoch_from_et",
                     "SclkKernel.parse_native","SclkKernel.parallel_seconds","SclkKernel.ticks_from_parallel",
                     "SclkKernel.ticks_to_et","SclkKernel.et_to_ticks"],
            "julian":time::julian::contract(),
            "bulletinA":time::bulletin::contract(),
            "tleEpoch":time::tle::contract(),
            "spacecraftClock":{"entry":"stkcraft_ephem::spice::Type1Clock","type":1,"ticks":"continuous encoded",
                "parallel":["TDB","TDT"],"tdtModel":"UNITIM","et":"TDB seconds past J2000",
                "identity":["spacecraftId","sclkSha256"],"tdtRequires":"lskSha256","certified":false,
                "evidence":{"server":"stkcraft-time","tool":"scientific_evidence","arguments":{"algorithm":"sclk"}},
                "ck":ck},
            "lsk":{"literal":"@YYYY-MON-D[D]","effective":"UTC midnight","offset":"TAI-UTC s",
                   "maxTransitions":time::MAX_LSK_TRANSITIONS,"policyMatch":"ordered exact","fileIdentity":"SHA-256",
                   "proof":"Stkcraft.module_lsk","scope":"TAI order for one-second offset steps","certified":false},
            "implicitEt":{
                "epoch":"TDB seconds past J2000","rate":"dET/dTAI","parameters":"selected LSK",
                "evidence":{"server":"stkcraft-time","tool":"scientific_evidence","arguments":{"algorithm":"implicit_et"}}
            }
        },
        "geometry":{
            "relative":{"command":"object.relative","provider":"GeoCalc","function":"state_columns","originNaifId":399,
                 "orbitalFrames":{"primary":"EarthSatellite","axes":["ric","ntc"],"projectionFormula":"frames.rotation.orbital",
                     "sampledRateFormula":"num.difference.sampled","minimumRateSamples":2,"analyticRotatingRates":false},
                 "frames":["icrf","j2000","gcrf"],"rangeRateFormula":"access.range.rate","proof":"modules.formal.relative",
                 "projectQuery":false,"correction":"none","direction":"toMinusFrom"},
            "osculating":{"command":"object.elements","provider":"GeoCalc","function":"elements_from_state","originNaifId":399,
                "gm":"geocentricTtScaled","frames":["icrf","j2000","gcrf"],"proof":"modules.formal.osculating",
                "projectQuery":false,"meanTleElements":false},
            "binding":geometry,"package":"stkcraft-geocalc","version":"0.2.23","revision":releases::GEOMETRY_REVISION,"packageSha256":releases::GEOMETRY_SHA256,
            "tlePropagation":{"provider":"stkcraft-astro","models":PropagatorKind::ALL,"defaultModel":PropagatorKind::default(),
                "hpop":{"defaults":HpopConfig::DEFAULT,"gravityDegrees":HpopConfig::GRAVITY_DEGREES,"integrators":Integrator::ALL,
                    "lunisolar":{"id":lunisolar::ID,"ephemeris":"de440s.bsp","spkSha256":lunisolar::SPK_SHA256,"time":"naif0012.tls",
                        "lskSha256":lunisolar::LSK_SHA256,"gmSource":"gm_de440.tpc","gmSha256":lunisolar::GM_SHA256,
                        "sunGmTdbKm3S2":lunisolar::SUN_GM_TDB,"moonGmTdbKm3S2":lunisolar::MOON_GM_TDB,
                        "tdbToTtScale":lunisolar::TDB_TO_TT_SCALE,"axes":"ICRF to TEME","origin":"geocentric",
                        "srp":{"shadow":"Earth spherical dual cone","irradianceWm2":lunisolar::SOLAR_IRRADIANCE_W_M2,
                            "auKm":lunisolar::AU_KM,"sunRadiusKm":lunisolar::SUN_RADIUS_KM,"speedOfLightMS":lunisolar::LIGHT_SPEED_M_S,
                            "pressureAtAuNm2":lunisolar::PRESSURE_AT_AU_N_M2},
                        "thirdBody":["Sun","Moon"],"analyticFallback":false,"certified":false,"theorem":"Stkcraft.module_lunisolar",
                        "proofScope":"inverse square pressure and differential attraction algebra"},
                    "egm96":{"id":egm96::MODEL_ID,"degrees":HpopConfig::EGM96_DEGREES,"order":"through degree",
                        "source":egm96::SOURCE,"sourceSha256":egm96::SOURCE_SHA256,"subsetSha256":egm96::SUBSET_SHA256,
                        "gmKm3S2":egm96::GM_KM3_S2,"radiusKm":egm96::RADIUS_KM,"normalization":"fully_normalized","tideSystem":"tide_free",
                        "axes":"ITRF","unit":"km/s^2","centralIncluded":true,"orientation":"scenario at each TAI stage",
                        "standalone":"propagate assumes zero EOP","orientedEntry":"propagate_hpop_with_orientation",
                        "theorem":"Stkcraft.module_harmonic","proofScope":"single term gradient projection","certified":false},
                    "projectStepSeconds":[HpopConfig::MIN_PROJECT_STEP_S,HpopConfig::MAX_PROJECT_STEP_S]}},
            "sgp4":{"provider":"stkcraft-astro","entry":"Sgp4::from_tle","state":"Sgp4::state_km","configuration":"Sgp4::info",
                "gravity":"WGS72","time":"minutes after TLE epoch","frame":"TEME","units":["km","km/s"],
                "initialization":SGP4_INITL_FORMULA,"certified":false,"sgp4Xp":false,
                "deepSpaceFromRecoveredPeriodMin":SGP4_DEEP_SPACE_PERIOD_MIN,"resonanceStepMin":SGP4_RESONANCE_STEP_MIN,
                "maxResonanceSteps":SGP4_MAX_RESONANCE_STEPS},
            "zonalGravity":{"provider":"stkcraft-mathlib","certified":false,
                "secular":{"formula":J2_SECULAR_FORMULA,"unit":"rad/s","mean":"drift only","j4":"J2 part only"},
                "hpop":{"formula":ZONAL_FORCE_FORMULA,"gravityDegree":2,"terms":["central","J2"],"unit":"km/s^2"}},
            "elliptic":{"provider":"stkcraft-mathlib","certified":false,
                "tle":{"scale":"stkcraft_astro::Tle::mean_orbit","position":"stkcraft_astro::Tle::position_eci",
                       "propagator":PropagatorKind::TwoBody,"frame":"TEME","positionUnit":"km","time":"minutes after TLE epoch",
                       "summary":"object.list","formulas":ELLIPTIC_STATE_FORMULAS},
                "planetFit":{"provider":"stkcraft-ephem","source":"JPL table 1","earthProxy":"Earth-Moon barycenter",
                             "timeArgument":"TT centuries since J2000","frame":"J2000 ecliptic","positionUnit":"km",
                             "formulas":[KEPLER_FORMULA,ZXZ_FORMULA]}},
            "textPck":{"command":"kernel.constants","body":"NAIF body ID","variables":["GM","RADII"],
                "comparison":{"parameter":"compareWith","maxBodies":32,"requiresDigest":true,"requireCompleteDefault":false},
                "units":["km**3/s**2","km"],"reader":"stkcraft_ephem::spice::TextPck",
                "provider":"stkcraft-geocalc","profile":"TextPck::parse_standalone","evidence":"TextPck::constant_records",
                "review":"REVIEW-042","decimalConversion":"binary64NearestTiesEven","geoCalcBitwiseEquivalent":false,
                "pin":"kernel.list.loadedKernelSetSha256","priority":"lastDefinitionPerVariable",
                "invalidOverride":"error","missing":"null","incrementalPool":false,
                "mcpFileSelection":false,"projectQuery":false,"dynamicalConvention":"unspecified",
                "valueProof":"modules.formal.pckConstants",
                "proof":{"sourceSha256":formal::CK_HISTORY_SHA256,
                    "theorems":&formal::CK_HISTORY_THEOREMS[..2],"scope":"orderedSearchOnly",
                    "rustCorrespondence":"unverified"},"certified":false},
            "binaryPck":{"command":"kernel.orientation","type":2,"body":"PCK frame class ID","frame":"base",
                         "order":"313","mapping":"classToBase","angles":"rad","rates":"rad/TDB s",
                         "record":"spk.records.chebyshev_record","rotation":"stkcraft_frames::pck_axes_to_base",
                         "factorization":ZXZ_FORMULA,
                         "quaternion":ATTITUDE_FORMULA,"certified":false},
            "attitude":{"formula":ATTITUDE_FORMULA,"mapping":"output = matrix * input","order":["w","x","y","z"],
                        "scalar":"nonnegative","units":"dimensionless","certified":false},
            "localHorizontal":horizontal::contract(),
            "coneModel":cone_contract(),
            "directionAngle":{"call":"separation.checked_separation","unit":"rad","zero":"reject",
                "uses":["solar.incidence_angle","lunisolar.sunlight"],"scope":"common-frame simultaneous directions",
                "review":"geocalc://direction-angles","certified":false},
            "localAxes":{"formula":LOCAL_AXES_FORMULA,"provider":"stkcraft-frames","angles":"rad","rows":["east","north","up"],
                         "translation":false,"certified":false},
            "calls":["separation.checked_separation","separation.unit_direction","matrix_to_quaternion","to_coordinates.latitudinal",horizontal::CALL,"planetodetic_to_rectangular","to_coordinates.geodetic",
                     "spk.records.ChebyshevSelection.new","spk.records.ChebyshevSelection.index","spk.records.ChebyshevSelection.evaluate",
                     "spk.records.chebyshev_record","spk.records.window_start","spk.records.sampled_window_in_segment"],
            "geodetic":{"ellipsoid":"WGS84","hostOrder":["latitude_rad","longitude_rad","height_km"],"ambiguousNormal":"reject"},
            "surface":{"formula":"frames.geodetic.spheroid","axesKm":["equatorial","equatorial","polar"],
                "frame":"bodyfixed","longitudePositive":"xToY","height":"normal","source":"owner catalog",
                "earthFormula":"frames.geodetic.wgs84","terrain":false},
            "spkRecords":{
                "types":[2,3,9,13],"epoch":"TDB seconds past J2000","units":["km","km/ET s"],
                "chebyshevSelection":"spk.records.ChebyshevSelection","coverage":"closed segment ET",
                "selection":"spk.records.window_start","segmentPriority":"host","frame":"declared source axes",
                "oddTie":"later","evenNode":"precedingBracket","evidence":"SCI-027","certified":false
            }
        },
        "environment":{"binding":"externalMcp","discovery":[environment::WORKFLOW,environment::CAPABILITIES],
            "version":environment::VERSION,"revision":releases::ENVIRONMENT_REVISION,"requiresAuthorization":true,
            "samples":{"hostEntry":"Engine::sample_spaceenv","pins":["providerSha256","dataSha256"],
                "field":{"tool":environment::FIELD_TOOL,"models":["IGRF","WMM2025"],"scope":"internal only",
                    "input":"WGS84 deg, km, UTC decimal year","output":"geodetic NED T","wmmHeightKm":environment::WMM_HEIGHT_KM,
                    "echo":"exact by default","actualInput":"evaluated"},
                "spectrum":{"tool":environment::SPECTRUM_TOOL,"models":["AE8MIN","AE8MAX","AP8MIN","AP8MAX"],
                    "input":"historical L, B/B0, MeV","geographicMapping":false,"maxEnergies":environment::MAX_ENERGIES,
                    "missing":"unavailable_or_below_resolution","integral":"m^-2 s^-1","differential":"m^-2 s^-1 MeV^-1",
                    "differentialHalfWidthMeV":environment::STENCIL_MEV},
                "proof":"Stkcraft.module_environment","certified":false},
            "drag":{"legacy":"legacyExponential","legacyProfile":atmosphere::legacy_profile(),
                "gfz":{"id":atmosphere::gfz::ID,"source":"https://kp.gfz.de/en/data","inputs":["Fobs","Ap","ap"],
                    "centeredDays":atmosphere::gfz::CENTERED_DAYS,"flux":"previous UTC day and centered observed F10.7 in sfu",
                    "magnetic":"definitive daily Ap or daily plus 20 three-hour ap bins",
                    "solar":"epoch-matched west-positive apparent Sun GHA in radians with source SHA-256",
                    "hostEntry":"Stage::gfz_forcing","retrospective":true,"autoDownload":false,"proof":"Stkcraft.module_gfz","certified":false},
                "frameModel":HpopConfig::DRAG_FRAME_MODEL,"hostEntry":"Engine::hpop_with_spaceenv","wind":"zero in ITRF",
                "velocity":"ITRF km/TAI s","acceleration":"TEME km/TAI s^2","selection":"each integrator stage",
                "models":[{"tool":atmosphere::NRL_TOOL,"density":atmosphere::NRL_DENSITY,"altitudeM":[0,atmosphere::NRL_MAX_M],
                    "height":"WGS84 geodetic","inputs":"UTC day and seconds, apparent solar hours, observed F10.7 and Ap"},
                    {"tool":atmosphere::US_TOOL,"density":atmosphere::US_DENSITY,"altitudeM":[0,atmosphere::US_MAX_M],"height":"geometric"}],
                "proof":"Stkcraft.module_drag","certified":false}},
        "formal":{"binding":"proofIndex","evidence":"knowledge.search","version":formal::VERSION,
            "orbitalFrames":{"theorems":["Stkcraft.orbital_ntc","Stkcraft.sampled_secants"],"scope":"realPlanarRotationAndSecants","certified":false},
            "repository":formal::REPOSITORY,"revision":formal::REVISION,"bundleSha256":formal::BUNDLE_SHA256,
            "relative":{"sourceSha256":formal::RELATIVE_SHA256,"theorems":formal::RELATIVE_THEOREMS,
                "scope":"realRelativeIdentities","certified":false},
            "osculating":{"sourceSha256":formal::OSCULATING_SHA256,"theorems":formal::OSCULATING_THEOREMS,
                "source":"formal/GeoCalc/Osculating.lean","scope":"realConicIdentities",
                "rustCorrespondence":"unverified","certified":false},
            "decimal64":{"sourceSha256":formal::DECIMAL64_SHA256,"theorems":formal::DECIMAL64_THEOREMS,
                "source":"formal/GeoCalc/Decimal64.lean","gridProof":"modules.formal.binary64",
                "audit":"cargo xtask lean --pck","localOnly":true,"scope":"standalonePckGmAndRadiiTokenWordPairs",
                "maxComponents":formal::PCK_MAX_COMPONENTS,"maxFiles":formal::PCK_MAX_FILES,
                "maxTokenBytes":formal::PCK_MAX_TOKEN_BYTES,"maxAbsExponent":400,
                "fileParsingProved":false,"physicalValidityProved":false,"rustCorrespondence":"unverified","certified":false},
            "binary64":{"sourceSha256":formal::BINARY64_SHA256,"theorems":formal::BINARY64_THEOREMS,
                "source":"formal/GeoCalc/Binary64.lean","importsBundleSha256":formal::BUNDLE_SHA256,
                "scope":"nearestEvenOnNonnegativeFiniteGrid","overflowToInfinityProved":false,
                "decimalConversionProved":false,"rustCorrespondence":"unverified","certified":false},
            "pckConstants":{"sourceSha256":formal::PCK_CONSTANTS_SHA256,"theorems":formal::PCK_CONSTANTS_THEOREMS,
                "gridProof":"modules.formal.binary64",
                "source":"formal/GeoCalc/PckConstants.lean","scope":"arityPositivityDistanceNearestAndParity",
                "requiresFiniteDecoding":true,"requiresStrictlyIncreasingGrid":true,
                "decimalConversionProved":false,"rustCorrespondence":"unverified","certified":false},
            "ckHistory":{"sourceSha256":formal::CK_HISTORY_SHA256,"theorems":formal::CK_HISTORY_THEOREMS,
                "scope":"orderedSearchResetAndFixedDerivative","nativeHistoryIndependent":false,
                "rustCorrespondence":"unverified","certified":false},
            "ckWindow":{"sourceSha256":formal::CK_WINDOW_SHA256,"theorems":formal::CK_WINDOW_THEOREMS,
                "scope":"realWindowsEpochBoundsAndTwoIntegerWitnesses","rustCorrespondence":"unverified",
                "generalRounding":"unverified","certified":false},
            "quaternionScale":{"sourceSha256":formal::QUATERNION_SHA256,"theorems":formal::QUATERNION_THEOREMS,
                "scope":"realArithmeticOnly","rustCorrespondence":"unverified","binary64":"unverified",
                "interpolation":"unverified","certified":false},
            "ckLayout":{"sourceSha256":formal::CK_LAYOUT_SHA256,"theorems":formal::CK_LAYOUT_THEOREMS,
                "scope":"integerLayoutOnly","rustCorrespondence":"unverified","pointingAccuracy":"unverified"},
            "wholeAlgorithmProof":false},
        "safety":{"binding":"externalService","referenceOnly":true,"referenceVersion":releases::SAFETY_REFERENCE_VERSION,
            "revision":releases::SAFETY_REVISION,"recipient":SAFETY_RECIPIENT,"exchange":["state","covariance"],"requiresAuthorization":true,
            "covarianceCheck":{"formula":SAFETY_COVARIANCE_FORMULA,"encoding":"lower21","dimension":6,"regularization":false,
             "opm":{"standard":"CCSDS 502.0-B-3","encodings":["KVN","XML"],"frame":"Opm::covariance_frame",
                "entriesIfPresent":21,"implicitZeros":false,"frameConversion":false,"automaticHandoff":false,
                "review":{"api":"Engine::handoff_spacesafety_pair","source":"PairInput::Opm","version":"3.0","pin":"SHA-256",
                  "requires":["objectId","objectName","stateIdentity","exactEpoch","exactState","psd","pairAuthorization"],
                  "timeSystems":["UTC","TAI","TT","GPS"],"center":"EARTH","frame":"ICRF","frameEpoch":false,"mcpDelivery":false}}}},
        "identity":{"binding":"privateService"}
    });
    routes["geometry"]["lighting"] = json!({"id":lunisolar::LIGHTING_ID,"theorem":lunisolar::LIGHTING_LEMMA,"scope":"angular contact inequalities only",
                "earth":"sphere at WGS84 equatorial radius","sunRadiusKm":lunisolar::SUN_RADIUS_KM,"lightTime":false,
                "defaultSunSource":"de440s","spkSha256":lunisolar::SPK_SHA256,"lskSha256":lunisolar::LSK_SHA256,
                "optionalSunSource":"analyticPreview","analyticFallback":false,"certified":false});
    for (domain, repo, digest) in releases::PUBLIC {
        if let Some(route) = routes.get_mut(domain)
            && let Some(rev) = route.get("revision").and_then(Value::as_str)
        {
            route["changelog"] = format!("https://github.com/spacelibres/{repo}/blob/{rev}/CHANGELOG.md").into();
            route["changelogSha256"] = digest.into();
        }
    }
    function_result("modules::catalog", || json!({"input":{},"output":routes}));
    routes
}

/// Geocentric or planetocentric direction in the input Cartesian axes.
/// Longitude is measured from +X toward +Y. GeoCalc chooses zero at the poles.
/// This is a spherical direction, never an ellipsoid normal.
#[cfg(feature = "geometry")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Latitudinal {
    pub radius_km: f64,
    pub longitude_rad: f64,
    pub latitude_rad: f64,
}

/// Convert a displacement, rejecting invalid directions before they can move the camera or a sensor.
#[cfg(feature = "geometry")]
pub fn latitudinal_km(xyz: [f64; 3]) -> Option<Latitudinal> {
    let result = (|| {
        if !xyz.into_iter().all(f64::is_finite) || xyz == [0.; 3] {
            return None;
        }
        // Body ID and radii are unused in GeoCalc's latitudinal mode.
        let [r, lon, lat] = stkcraft_geocalc::to_coordinates(xyz, stkcraft_geocalc::CoordinateSystem::Latitudinal, None, 0).ok()?;
        (r > 0. && [r, lon, lat].into_iter().all(f64::is_finite)).then_some(Latitudinal { radius_km: r, longitude_rad: lon, latitude_rad: lat })
    })();
    function_result("modules::latitudinal_km", || {
        json!({
            "input":{"xyz_km":xyz,"axes":"as_supplied","source":"stkcraft-geocalc"},
            "output":result.map(|p|json!({"r_km":p.radius_km,"lon_rad":p.longitude_rad,"lat_rad":p.latitude_rad})),
            "error":result.is_none()
        })
    });
    result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[cfg(feature = "geometry")]
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

    #[test]
    fn propagation_contract_survives_minimal_builds_and_old_project_options() {
        use propagation::{HpopConfig, Integrator, PropagatorKind};
        let tle = &catalog()["geometry"]["tlePropagation"];
        assert_eq!(tle["models"], json!(PropagatorKind::ALL));
        for kind in PropagatorKind::ALL {
            assert_eq!(PropagatorKind::parse(kind.as_str()), Some(kind));
            assert_eq!(json!(kind), kind.as_str());
        }
        for integrator in Integrator::ALL {
            assert_eq!(Integrator::parse(integrator.as_str()), Some(integrator));
            assert_eq!(json!(integrator), integrator.as_str());
        }
        let old = json!({"gravityDegree":4,"stepSeconds":10.0,"drag":false,"srp":false,"thirdBody":false});
        let config: HpopConfig = serde_json::from_value(old).unwrap();
        assert!(config.validate_project().is_ok());
        assert_eq!(config, HpopConfig::default());
        assert_eq!(json!(config), tle["hpop"]["defaults"]);
    }

    #[test]
    fn registered_versions_match_exact_cargo_requirements() {
        let manifest = include_str!("../Cargo.toml");
        for key in ["time", "geometry"] {
            let entry = &catalog()[key];
            let package = entry["package"].as_str().unwrap();
            let line = manifest.lines().find(|line| line.contains("version =") && line.contains(package)).unwrap();
            assert!(line.contains(&format!("\"={}\"", entry["version"].as_str().unwrap())));
        }
    }

    #[test]
    #[cfg(feature = "geometry")]
    fn scaled_directions_keep_signed_longitude_and_reject_degenerate_inputs() {
        for scale in [1e-200, 1., 1e200] {
            let p = latitudinal_km([0., -scale, scale]).unwrap();
            assert!((p.radius_km / scale - 2_f64.sqrt()).abs() < 1e-14);
            assert!((p.longitude_rad + FRAC_PI_2).abs() < 1e-14);
            assert!((p.latitude_rad - FRAC_PI_4).abs() < 1e-14);
        }
        let pole = latitudinal_km([-0., -0., -1.]).unwrap();
        assert_eq!((pole.longitude_rad, pole.latitude_rad), (0., -FRAC_PI_2));
        for xyz in [[0.; 3], [f64::NAN, 1., 2.], [1., f64::INFINITY, 3.], [f64::MAX; 3]] {
            assert!(latitudinal_km(xyz).is_none());
        }
    }
}
