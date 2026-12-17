//! Natural-satellite owner chains checked against values summed and rotated by hand.
//!
//! Expected states never go through `kernel.state`, `SpkSet` or `stkcraft_frames::transform`:
//! each synthetic SPK edge has a known J2000 state, the test sums the edges along the known
//! path and rotates the sum with a first-order frame-bias matrix built from the published
//! IERS Conventions (2010) bias angles. The synthetic kernels say nothing about measured
//! mission accuracy.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

type V3 = [f64; 3];
type M3 = [[f64; 3]; 3];
/// Signed edges summed along one path.
type Terms<'a> = Vec<(&'a Edge, f64)>;

const ARCSEC: f64 = std::f64::consts::PI / (180.0 * 3600.0);
/// Each synthetic segment covers ET [-ET_SPAN, ET_SPAN].
const ET_SPAN: f64 = 1.0e9;

/// One SPK type 9 segment: `target` relative to `center` in J2000, moving linearly in ET.
struct Edge {
    target: i32,
    center: i32,
    position: V3,
    velocity: V3,
}

const EARTH_EMB: Edge = Edge { target: 399, center: 3, position: [-4_671.2, 1_203.8, 520.6], velocity: [-0.0121, -0.0105, -0.0040] };
const MOON_EMB: Edge = Edge { target: 301, center: 3, position: [379_560.4, -97_830.1, -42_310.7], velocity: [0.985, 0.851, 0.325] };
const EMB_SSB: Edge = Edge { target: 3, center: 0, position: [-26_543_210.0, 132_876_540.0, 57_612_300.0], velocity: [-29.71, -5.03, -2.18] };
const SATURN_BARY_SSB: Edge =
    Edge { target: 6, center: 0, position: [1_349_876_000.0, -504_321_000.0, -264_789_000.0], velocity: [3.11, 8.45, 3.36] };
const TITAN_SATURN_BARY: Edge = Edge { target: 606, center: 6, position: [1_021_340.0, -403_120.0, 187_650.0], velocity: [1.92, 4.87, -1.31] };
const SATURN_SATURN_BARY: Edge = Edge { target: 699, center: 6, position: [312.5, -204.75, 98.25], velocity: [0.0042, 0.0031, -0.0007] };
const LUNAR_PROBE: Edge = Edge { target: -42, center: 301, position: [1_812.25, -304.5, 207.75], velocity: [0.112, 1.594, -0.207] };
const SUN_SSB: Edge = Edge { target: 10, center: 0, position: [612_345.0, -401_250.0, -170_820.0], velocity: [0.0123, 0.0045, -0.0021] };
const TITAN_PROBE: Edge = Edge { target: -43, center: 606, position: [-3_412.5, 2_105.25, -980.0], velocity: [-0.93, -1.42, 0.37] };

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn mul(a: V3, factor: f64) -> V3 {
    [a[0] * factor, a[1] * factor, a[2] * factor]
}

fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn rotate(m: &M3, v: V3) -> V3 {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn vec3(value: stkcraft_math::Vec3) -> V3 {
    [value.x, value.y, value.z]
}

fn fields(state: &Value, keys: [&str; 3]) -> V3 {
    keys.map(|key| state[key].as_f64().unwrap_or_else(|| panic!("missing {key} in {state}")))
}

/// J2000 -> ICRF frame bias to first order, written out from the IERS Conventions (2010)
/// angles (dpsi_b, deps_b, dalpha_0, eps_0). The ICRF -> J2000 matrix is
/// rb ~ I + [[0, da, -xi], [-da, 0, eta], [xi, -eta, 0]] with xi = dpsi_b sin(eps_0) and
/// eta = -deps_b; this returns its transpose. Second-order terms are below 1e-14.
fn bias_j2000_to_icrf() -> M3 {
    let dpsi = -0.041_775 * ARCSEC;
    let deps = -0.006_819_2 * ARCSEC;
    let dalpha = -0.014_6 * ARCSEC;
    let eps0 = 84_381.448 * ARCSEC;
    let xi = dpsi * eps0.sin();
    let eta = -deps;
    [[1.0, -dalpha, xi], [dalpha, 1.0, -eta], [-xi, eta, 1.0]]
}

/// Position at `et` of a segment whose two type 9 records lie on the line p + v * ET.
fn edge_position(edge: &Edge, et: f64) -> V3 {
    add(edge.position, mul(edge.velocity, et))
}

struct Expected {
    position: V3,
    velocity: V3,
    /// Sum of the term magnitudes, which sets the floating-point tolerance.
    scale: f64,
}

/// Sum signed J2000 edge states at `et` by hand, then rotate the sum to ICRF.
fn chain(et: f64, terms: &[(&Edge, f64)]) -> Expected {
    let mut position = [0.0; 3];
    let mut velocity = [0.0; 3];
    let mut scale = 0.0;
    for (edge, sign) in terms {
        let term = edge_position(edge, et);
        position = add(position, mul(term, *sign));
        velocity = add(velocity, mul(edge.velocity, *sign));
        scale += norm(term);
    }
    let bias = bias_j2000_to_icrf();
    Expected { position: rotate(&bias, position), velocity: rotate(&bias, velocity), scale }
}

/// Positions agree to 1e-12 of the summed magnitudes; omitting the frame bias is ~1e-7.
fn assert_position(actual: V3, expected: &Expected, what: &str) {
    let error = norm(sub(actual, expected.position));
    let tolerance = 1e-12 * expected.scale + 1e-9;
    assert!(error <= tolerance, "{what}: {actual:?} vs {:?} (error {error:e} km, tolerance {tolerance:e} km)", expected.position);
}

/// Velocities are rescaled from TDB to TAI seconds (a factor within 1e-8 of one).
fn assert_velocity(actual: V3, expected: &Expected, what: &str) {
    let error = norm(sub(actual, expected.velocity));
    let tolerance = 1e-7 * norm(expected.velocity) + 1e-12;
    assert!(error <= tolerance, "{what}: {actual:?} vs {:?} (error {error:e} km/s)", expected.velocity);
}

fn spk_bytes(edge: &Edge) -> Vec<u8> {
    spk_bytes_spanning(edge, -ET_SPAN, ET_SPAN)
}

/// One segment whose summary covers only [start_et, stop_et]; the two records stay at +/-ET_SPAN on
/// the line p + v * ET, so `chain` and `edge_position` stay exact inside the narrower span.
fn spk_bytes_spanning(edge: &Edge, start_et: f64, stop_et: f64) -> Vec<u8> {
    fn i32_at(bytes: &mut [u8], offset: usize, value: i32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn f64_at(bytes: &mut [u8], offset: usize, value: f64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    let mut bytes = vec![0u8; 1024 * 9];
    bytes[..8].copy_from_slice(b"DAF/SPK ");
    i32_at(&mut bytes, 8, 2);
    i32_at(&mut bytes, 12, 6);
    i32_at(&mut bytes, 76, 2);
    f64_at(&mut bytes, 1024, 0.0);
    f64_at(&mut bytes, 1032, 0.0);
    f64_at(&mut bytes, 1040, 1.0);
    let summary = 1048;
    f64_at(&mut bytes, summary, start_et);
    f64_at(&mut bytes, summary + 8, stop_et);
    // Frame 1 is J2000; type 9 is Lagrange interpolation over the two records below.
    for (offset, value) in [(16, edge.target), (20, edge.center), (24, 1), (28, 9), (32, 1025), (36, 1040)] {
        i32_at(&mut bytes, summary + offset, value);
    }
    let data = 8192;
    let mut word = data;
    for time in [-ET_SPAN, ET_SPAN] {
        let position = edge_position(edge, time);
        for value in [position[0], position[1], position[2], edge.velocity[0], edge.velocity[1], edge.velocity[2]] {
            f64_at(&mut bytes, word, value);
            word += 8;
        }
    }
    // NAIF type 9 layout after the states: the epochs, the degree (1) and N (2).
    for value in [-ET_SPAN, ET_SPAN, 1.0, 2.0] {
        f64_at(&mut bytes, word, value);
        word += 8;
    }
    bytes
}

struct Setup {
    engine: Engine,
    dir: PathBuf,
    tai: Epoch,
    et: f64,
}

impl Setup {
    fn new() -> Self {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        crate::time_fixture::load(&mut engine);
        let tai = engine.require_scenario().unwrap().epoch;
        assert_eq!(engine.current_epoch().unwrap(), tai, "the checks use the scenario epoch");
        let et = engine.spice_et(tai).unwrap();
        assert!(et.abs() < ET_SPAN, "the synthetic segments must cover the scenario epoch");
        let dir = std::env::temp_dir().join(format!("stkcraft-owner-chain-{}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        Self { engine, dir, tai, et }
    }

    fn load(&mut self, edges: &[&Edge]) {
        for edge in edges {
            let path = self.dir.join(format!("edge_{}_{}.bsp", edge.target, edge.center).replace('-', "m"));
            std::fs::write(&path, spk_bytes(edge)).unwrap();
            self.engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap();
        }
    }

    /// Load one edge whose segment covers only [start_et, stop_et]; the file name carries the span so
    /// the same edge can be loaded more than once.
    fn load_spanning(&mut self, edge: &Edge, start_et: f64, stop_et: f64) {
        let name = format!("edge_{}_{}_{start_et:.0}_{stop_et:.0}.bsp", edge.target, edge.center).replace('-', "m");
        let path = self.dir.join(name);
        std::fs::write(&path, spk_bytes_spanning(edge, start_et, stop_et)).unwrap();
        self.engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap();
    }

    /// The scenario epoch shifted by `seconds` (TAI) and its ET.
    fn shifted(&self, seconds: f64) -> (Epoch, f64) {
        let tai = self.tai.checked_add(TimeSpan::from_seconds_f64(seconds).unwrap()).unwrap();
        (tai, self.engine.spice_et(tai).unwrap())
    }

    fn host(&self, body: BodyId) -> (V3, V3, &'static str) {
        let (state, source) = self.engine.resolved_host_state(body, self.tai, 0).unwrap();
        (vec3(state.position_km), vec3(state.velocity_km_s), source)
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn hand_written_frame_bias_matches_published_values_and_the_engine_matrix() {
    let bias = bias_j2000_to_icrf();
    // Transpose of the ICRF -> J2000 bias matrix rb tabulated for IERS 2003/2010 (ERFA bp00).
    let published: M3 = [
        [0.999_999_999_999_994, 7.078_279_477_857_34e-8, -8.056_217_380_986_97e-8],
        [-7.078_279_744_199_20e-8, 0.999_999_999_999_997, -3.306_040_883_980_55e-8],
        [8.056_217_146_976_13e-8, 3.306_041_454_222_14e-8, 0.999_999_999_999_996],
    ];
    let engine = stkcraft_frames::frame_bias_j2000_to_icrf().m;
    for row in 0..3 {
        for col in 0..3 {
            assert!((bias[row][col] - published[row][col]).abs() < 1e-14, "published [{row}][{col}]");
            assert!((bias[row][col] - engine[row][col]).abs() < 1e-14, "engine [{row}][{col}]");
        }
    }
    // The bias is large enough at planetary distances for the tests below to detect its omission.
    assert!(norm(sub(rotate(&bias, [1.0e9, 0.0, 0.0]), [1.0e9, 0.0, 0.0])) > 50.0);
}

#[test]
fn moon_owner_chain_through_the_earth_moon_barycentre_matches_an_independent_sum() {
    let mut setup = Setup::new();
    setup.load(&[&MOON_EMB, &EARTH_EMB]);
    let expected = chain(setup.et, &[(&MOON_EMB, 1.0), (&EARTH_EMB, -1.0)]);
    let (position, velocity, source) = setup.host(BodyId::Moon);
    assert_eq!(source, "kernel");
    assert_position(position, &expected, "resolved Moon");
    assert_velocity(velocity, &expected, "resolved Moon");
    assert_position(vec3(setup.engine.mission_host_position(BodyId::Moon, 0.0).unwrap()), &expected, "mission host Moon");
    let scene = setup.engine.scene_states().unwrap();
    assert_position(vec3(*scene.body_positions.get("moon").unwrap()), &expected, "scene Moon");
    assert_eq!(setup.host(BodyId::Earth).2, "identity", "the Moon's typed parent is Earth itself");
}

#[test]
fn titan_owner_chain_through_saturn_and_the_ssb_matches_an_independent_sum() {
    let mut setup = Setup::new();
    setup.load(&[&TITAN_SATURN_BARY, &SATURN_BARY_SSB, &EMB_SSB, &EARTH_EMB]);
    let titan = chain(setup.et, &[(&TITAN_SATURN_BARY, 1.0), (&SATURN_BARY_SSB, 1.0), (&EMB_SSB, -1.0), (&EARTH_EMB, -1.0)]);
    let (position, velocity, source) = setup.host(BodyId::Titan);
    assert_eq!(source, "kernel");
    assert_position(position, &titan, "resolved Titan");
    assert_velocity(velocity, &titan, "resolved Titan");
    assert_position(vec3(setup.engine.mission_host_position(BodyId::Titan, 0.0).unwrap()), &titan, "mission host Titan");
    let scene = setup.engine.scene_states().unwrap();
    assert_position(vec3(*scene.body_positions.get("titan").unwrap()), &titan, "scene Titan");

    setup.load(&[&SATURN_SATURN_BARY]);
    let saturn = chain(setup.et, &[(&SATURN_SATURN_BARY, 1.0), (&SATURN_BARY_SSB, 1.0), (&EMB_SSB, -1.0), (&EARTH_EMB, -1.0)]);
    let (saturn_position, saturn_velocity, saturn_source) = setup.host(BodyId::Saturn);
    assert_eq!(saturn_source, "kernel");
    assert_position(saturn_position, &saturn, "resolved Saturn");
    assert_velocity(saturn_velocity, &saturn, "resolved Saturn");
    let (position, _, source) = setup.host(BodyId::Titan);
    assert_eq!(source, "kernel", "a kernel parent leaves the kernel child valid");
    assert_position(position, &titan, "resolved Titan with a kernel Saturn");
    let local = chain(setup.et, &[(&TITAN_SATURN_BARY, 1.0), (&SATURN_SATURN_BARY, -1.0)]);
    let local_scale = Expected { scale: titan.scale + saturn.scale, ..local };
    assert_position(sub(position, saturn_position), &local_scale, "Titan relative to Saturn");
}

/// Refusal every state entry gives an SPK satellite until coordinate-scale-aware states exist.
const SPK_REFUSAL: &str = "SPK mission state unavailable until coordinate-scale-aware source provenance is implemented";

/// Raw kernel state of an SPK target about `center` at `et` (`kernel.state`, TDB-rate velocity).
fn spk_kernel_state(engine: &mut Engine, target: i32, center: i32, et: f64) -> Result<Value, EngineError> {
    engine.execute("kernel.state", &json!({"target": target, "center": center, "et": et}))
}

/// SPK spacecraft owned by natural satellites: their kernel states about Earth, their owner and the
/// SSB equal the hand sums, while `object.state` refuses them like every other entry.
#[test]
fn spk_spacecraft_owned_by_a_natural_satellite_have_kernel_states_and_no_mission_state() {
    let mut setup = Setup::new();
    setup.engine.execute("object.create.satellite", &json!({"name":"LUNAR-PROBE", "body":"moon", "spkTarget":-42})).unwrap();
    setup.engine.execute("object.create.satellite", &json!({"name":"TITAN-PROBE", "body":"titan", "spkTarget":-43})).unwrap();
    setup.load(&[&LUNAR_PROBE, &TITAN_PROBE, &MOON_EMB, &EARTH_EMB, &EMB_SSB, &TITAN_SATURN_BARY, &SATURN_BARY_SSB]);
    let et = setup.et;
    let cases: [(&str, i32, i32, &Edge, Terms, Terms); 2] = [
        (
            "LUNAR-PROBE",
            -42,
            301,
            &LUNAR_PROBE,
            vec![(&LUNAR_PROBE, 1.0), (&MOON_EMB, 1.0), (&EARTH_EMB, -1.0)],
            vec![(&LUNAR_PROBE, 1.0), (&MOON_EMB, 1.0), (&EMB_SSB, 1.0)],
        ),
        (
            "TITAN-PROBE",
            -43,
            606,
            &TITAN_PROBE,
            vec![(&TITAN_PROBE, 1.0), (&TITAN_SATURN_BARY, 1.0), (&SATURN_BARY_SSB, 1.0), (&EMB_SSB, -1.0), (&EARTH_EMB, -1.0)],
            vec![(&TITAN_PROBE, 1.0), (&TITAN_SATURN_BARY, 1.0), (&SATURN_BARY_SSB, 1.0)],
        ),
    ];
    for (name, target, owner, own_edge, geocentric_terms, ssb_terms) in cases {
        let state = spk_kernel_state(&mut setup.engine, target, 399, et).unwrap();
        let global = chain(et, &geocentric_terms);
        assert_position(fields(&state, ["x", "y", "z"]), &global, name);
        assert_velocity(fields(&state, ["vx", "vy", "vz"]), &global, name);
        let local = spk_kernel_state(&mut setup.engine, target, owner, et).unwrap();
        assert_position(fields(&local, ["x", "y", "z"]), &chain(et, &[(own_edge, 1.0)]), &format!("{name} relative to NAIF {owner}"));
        let ssb = spk_kernel_state(&mut setup.engine, target, 0, et).unwrap();
        assert_position(fields(&ssb, ["x", "y", "z"]), &chain(et, &ssb_terms), &format!("{name} from the SSB"));
        let refused = setup.engine.execute("object.state", &json!({"name": name})).unwrap_err().to_string();
        assert!(refused.contains(SPK_REFUSAL), "{name}: {refused}");
    }
}

#[test]
fn broken_natural_satellite_chain_fails_without_analytic_fallback() {
    let mut titan = Setup::new();
    titan.engine.execute("object.create.satellite", &json!({"name":"TITAN-PROBE", "body":"titan", "spkTarget":-43})).unwrap();
    titan.load(&[&TITAN_PROBE, &TITAN_SATURN_BARY, &SATURN_BARY_SSB]);
    let error = titan.engine.resolved_host_state(BodyId::Titan, titan.tai, 0).unwrap_err().to_string();
    assert!(error.contains("no loaded SPK chain to Earth") && error.contains("NAIF 606"), "{error}");
    assert!(titan.engine.mission_host_position(BodyId::Titan, 0.0).is_err());
    assert!(spk_kernel_state(&mut titan.engine, -43, 399, titan.et).is_err(), "no kernel chain to Earth yet");
    assert!(!titan.engine.scene_states().unwrap().body_positions.contains_key("titan"));
    titan.load(&[&EMB_SSB, &EARTH_EMB]);
    let expected = chain(titan.et, &[(&TITAN_SATURN_BARY, 1.0), (&SATURN_BARY_SSB, 1.0), (&EMB_SSB, -1.0), (&EARTH_EMB, -1.0)]);
    assert_position(titan.host(BodyId::Titan).0, &expected, "Titan after the chain is completed");
    assert!(spk_kernel_state(&mut titan.engine, -43, 399, titan.et).is_ok());
    assert!(titan.engine.execute("object.state", &json!({"name":"TITAN-PROBE"})).unwrap_err().to_string().contains(SPK_REFUSAL));

    let mut moon = Setup::new();
    let analytic = vec3(BodyId::Moon.state(Origin::Geocentric, moon.tai).unwrap().position_icrf_km);
    moon.load(&[&MOON_EMB]);
    let error = moon.engine.resolved_host_state(BodyId::Moon, moon.tai, 0).unwrap_err().to_string();
    assert!(error.contains("no loaded SPK chain to Earth") && error.contains("NAIF 301"), "{error}");
    assert!(moon.engine.mission_host_position(BodyId::Moon, 0.0).is_err(), "the analytic Moon is not used");
    assert!(!moon.engine.scene_states().unwrap().body_positions.contains_key("moon"));
    moon.load(&[&EARTH_EMB]);
    let expected = chain(moon.et, &[(&MOON_EMB, 1.0), (&EARTH_EMB, -1.0)]);
    let (position, _, source) = moon.host(BodyId::Moon);
    assert_eq!(source, "kernel");
    assert_position(position, &expected, "Moon after the chain is completed");
    assert!(norm(sub(position, analytic)) > 1.0, "the kernel Moon, not the analytic one");
}

#[test]
fn moon_owned_elements_and_surface_objects_on_a_kernel_moon_stay_refused() {
    let mut setup = Setup::new();
    let pck = setup.dir.join("moon-gm.tpc");
    let pck_bytes = b"KPL/PCK\n\\begindata\nBODY301_GM = 4902.800118\n";
    std::fs::write(&pck, pck_bytes).unwrap();
    let sha256 = format!("{:x}", Sha256::digest(pck_bytes));
    setup.engine.execute("kernel.bind_gm", &json!({"body":301, "path":pck, "sha256":sha256, "dynamicalConvention":"barycentricTdbScaled"})).unwrap();
    setup
        .engine
        .execute(
            "object.create.satellite",
            &json!({"name":"LUNAR-ELEMENTS", "body":"moon", "orbit": {"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf",
            "dynamicalConvention":"barycentricTdbScaled", "semiMajorAxisKm":2500.0, "eccentricity":0.01, "inclinationDeg":30.0,
            "raanDeg":0.0, "argPerigeeDeg":0.0, "trueAnomalyDeg":0.0}}),
        )
        .unwrap();
    setup.engine.execute("object.create.facility", &json!({"name":"MOON-BASE", "body":"moon", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
    let error = setup.engine.mission_state("LUNAR-ELEMENTS", Frame::Icrf, 0.0).unwrap_err().to_string();
    assert!(error.contains("coordinate-scale-aware"), "a verified GM alone does not unlock Moon-owned elements: {error}");
    assert!(setup.engine.execute("object.state", &json!({"name":"LUNAR-ELEMENTS"})).is_err());
    let base = setup.engine.execute("object.state", &json!({"name":"MOON-BASE", "frame":"icrf"})).unwrap();
    assert_eq!(base["parentSource"], "analytic");
    assert_eq!(base["parentAccuracy"], "unverified");

    setup.load(&[&MOON_EMB, &EARTH_EMB]);
    let error = setup.engine.mission_state("MOON-BASE", Frame::Icrf, 0.0).unwrap_err().to_string();
    assert!(error.contains("cannot be combined with an SPK host"), "{error}");
    assert!(setup.engine.execute("object.state", &json!({"name":"MOON-BASE", "frame":"icrf"})).is_err());
    let error = setup.engine.mission_state("LUNAR-ELEMENTS", Frame::Icrf, 0.0).unwrap_err().to_string();
    assert!(error.contains("coordinate-scale-aware"), "{error}");
}

/// The 2D map labels its Sun from the scene inputs (`body_positions`, `kernel_unavailable`); this
/// checks independently that they agree with the host resolver's source for the Sun.
#[test]
fn sun_source_follows_the_scene_kernel_positions() {
    let mut setup = Setup::new();
    setup.load(&[&EMB_SSB, &EARTH_EMB, &MOON_EMB]);
    let scene = setup.engine.scene_states().unwrap();
    assert!(scene.body_positions.contains_key("moon"), "kernel bodies are present");
    assert!(!scene.body_positions.contains_key("sun") && !scene.kernel_unavailable.contains("sun"), "no SPK describes the Sun");
    let (analytic, _, source) = setup.host(BodyId::Sun);
    assert_eq!(source, "analytic");
    assert!((1.4e8..1.6e8).contains(&norm(analytic)), "analytic Sun about 1 au away: {}", norm(analytic));

    setup.load(&[&SUN_SSB]);
    let expected = chain(setup.et, &[(&SUN_SSB, 1.0), (&EMB_SSB, -1.0), (&EARTH_EMB, -1.0)]);
    let scene = setup.engine.scene_states().unwrap();
    assert_position(vec3(*scene.body_positions.get("sun").unwrap()), &expected, "scene Sun");
    let (position, velocity, source) = setup.host(BodyId::Sun);
    assert_eq!(source, "kernel");
    assert_position(position, &expected, "resolved Sun");
    assert_velocity(velocity, &expected, "resolved Sun");
}

/// `Engine::scene_inputs` carries exactly the scene states of the same snapshot, including the
/// bodies a loaded SPK describes but cannot place, and samples trajectories only about the hosts
/// it is given.
#[test]
fn scene_inputs_carry_the_scene_states_and_host_trajectories() {
    let mut setup = Setup::new();
    // Titan about the Saturn barycentre, with no edge from that barycentre to the SSB.
    setup.load(&[&EMB_SSB, &EARTH_EMB, &MOON_EMB, &TITAN_SATURN_BARY]);
    let engine = &setup.engine;
    let states = engine.scene_states().unwrap();
    assert!(states.body_positions.contains_key("moon"));
    assert!(!states.kernel_unavailable.is_empty(), "a described body without a chain: {:?}", states.kernel_unavailable);
    let inputs = engine.scene_inputs(None, &["earth", "sun"]).unwrap();
    assert_eq!(inputs.body_positions, states.body_positions);
    assert_eq!(inputs.kernel_unavailable_bodies, states.kernel_unavailable);
    assert_eq!(inputs.epoch_et, states.epoch_et);
    let hosts: Vec<&str> = inputs.body_trajectories.iter().map(|tracks| tracks.host_id.as_str()).collect();
    assert_eq!(hosts, ["earth", "sun"]);
    assert_eq!(inputs.body_trajectories[0], engine.scene_body_trajectories("earth").unwrap());
    assert!(engine.scene_inputs(None, &[]).unwrap().body_trajectories.is_empty(), "an empty host list leaves sampling to the caller");
    assert!(engine.scene_inputs(None, &["not-a-body"]).is_err(), "an unknown trajectory host is an error");
}

const DAY: f64 = 86_400.0;

#[derive(Default)]
struct TraceCapture(std::sync::Mutex<Vec<Value>>);

impl stkcraft_trace::Sink for TraceCapture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

const TITAN_TERMS: [(&Edge, f64); 4] = [(&TITAN_SATURN_BARY, 1.0), (&SATURN_BARY_SSB, 1.0), (&EMB_SSB, -1.0), (&EARTH_EMB, -1.0)];

/// A multi-edge chain is usable only where every edge covers the time: with the Saturn barycentre
/// to SSB edge covering one day either side of the epoch, Titan and a spacecraft it owns resolve
/// inside that window (equal to the hand sum) and are refused outside it everywhere (host resolver,
/// mission host, scene, the kernel state of a spacecraft it owns), never answered by the analytic
/// Titan; the spacecraft's mission state is refused throughout, like every SPK satellite. The error says that
/// another edge of the chain ends, unlike a body whose own segments end.
#[test]
fn multi_edge_chain_coverage_is_the_intersection_of_its_edges() {
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let mut setup = Setup::new();
    setup.engine.execute("object.create.satellite", &json!({"name":"TITAN-PROBE", "body":"titan", "spkTarget":-43})).unwrap();
    setup.load(&[&TITAN_PROBE, &TITAN_SATURN_BARY, &EMB_SSB, &EARTH_EMB]);
    let et0 = setup.et;
    setup.load_spanning(&SATURN_BARY_SSB, et0 - DAY, et0 + DAY);

    let titan = chain(et0, &TITAN_TERMS);
    let (position, velocity, source) = setup.host(BodyId::Titan);
    assert_eq!(source, "kernel");
    assert_position(position, &titan, "Titan at the epoch");
    assert_velocity(velocity, &titan, "Titan at the epoch");
    assert_position(vec3(setup.engine.mission_host_position(BodyId::Titan, 0.0).unwrap()), &titan, "mission host Titan at the epoch");
    assert_position(vec3(*setup.engine.scene_states().unwrap().body_positions.get("titan").unwrap()), &titan, "scene Titan at the epoch");
    assert!(spk_kernel_state(&mut setup.engine, -43, 399, et0).is_ok());
    assert!(setup.engine.execute("object.state", &json!({"name":"TITAN-PROBE"})).unwrap_err().to_string().contains(SPK_REFUSAL));

    for minutes in [2.0 * 1440.0, -2.0 * 1440.0] {
        let (tai, et) = setup.shifted(minutes * 60.0);
        let error = setup.engine.resolved_host_state(BodyId::Titan, tai, 0).unwrap_err().to_string();
        assert!(error.contains("no loaded SPK chain to Earth") && error.contains("NAIF 606"), "{minutes}: {error}");
        assert!(error.contains("cover this ET") && error.contains("another edge of its chain to Earth does not"), "{minutes}: {error}");
        assert!(setup.engine.mission_host_position(BodyId::Titan, minutes).is_err(), "{minutes}: the analytic Titan is not used");
        setup.engine.minutes = minutes;
        let scene = setup.engine.scene_states().unwrap();
        assert!(!scene.body_positions.contains_key("titan"), "{minutes}");
        assert!(scene.kernel_unavailable.contains("titan"), "{minutes}: {:?}", scene.kernel_unavailable);
        assert!(spk_kernel_state(&mut setup.engine, -43, 399, et).is_err(), "{minutes}");
        assert!(et.abs() < ET_SPAN);
    }
    // One minute inside the window either side: resolved again, equal to the hand sum.
    for minutes in [1439.0, -1439.0] {
        let (tai, et) = setup.shifted(minutes * 60.0);
        let (state, source) = setup.engine.resolved_host_state(BodyId::Titan, tai, 0).unwrap();
        assert_eq!(source, "kernel");
        assert_position(vec3(state.position_km), &chain(et, &TITAN_TERMS), "Titan inside the window");
        setup.engine.minutes = minutes;
        assert!(setup.engine.scene_states().unwrap().body_positions.contains_key("titan"), "{minutes}");
        assert!(spk_kernel_state(&mut setup.engine, -43, 399, et).is_ok(), "{minutes}");
    }

    // Contrast: Titan's own edge ends while the rest of the chain covers the time.
    let mut own = Setup::new();
    own.load(&[&SATURN_BARY_SSB, &EMB_SSB, &EARTH_EMB]);
    let et0 = own.et;
    own.load_spanning(&TITAN_SATURN_BARY, et0 - DAY, et0 + DAY);
    assert_eq!(own.host(BodyId::Titan).2, "kernel");
    let (tai, _) = own.shifted(2.0 * DAY);
    let error = own.engine.resolved_host_state(BodyId::Titan, tai, 0).unwrap_err().to_string();
    assert!(error.contains("no loaded SPK chain to Earth") && error.contains("NAIF 606") && error.contains("span ET"), "{error}");
    assert!(!error.contains("another edge"), "the body's own segments end here: {error}");
    drop(guard);

    let records = sink.0.lock().unwrap();
    let classes: Vec<&str> = records
        .iter()
        .filter(|record| record["function"] == "engine::chain_gap_class")
        .map(|record| record["output"]["class"].as_str().unwrap())
        .collect();
    assert!(classes.contains(&"own_segment_covers") && classes.contains(&"outside_own_coverage"), "{classes:?}");
    let dirs = [setup.dir.display().to_string(), own.dir.display().to_string()];
    for record in records.iter().filter(|record| record["function"] == "engine::chain_gap_class") {
        assert_eq!(record["input"]["time_scale"], "TDB");
        let text = record.to_string();
        assert!(!text.contains("TITAN") && !text.contains("Titan") && dirs.iter().all(|dir| !text.contains(dir.as_str())), "{text}");
    }
}

/// Titan's trajectory about Saturn never bridges a coverage boundary of either edge of its chain:
/// with Titan's edge narrowed, samples outside it are gaps and samples inside equal the hand sum;
/// with Saturn's edge split by a one-second gap, the trajectory carries a gap marker there instead
/// of a line across it.
#[test]
fn trajectory_never_bridges_a_chain_edge_boundary() {
    let mut full = Setup::new();
    full.load(&[&TITAN_SATURN_BARY, &SATURN_SATURN_BARY]);
    let tracks = full.engine.scene_body_trajectories("saturn").unwrap();
    let titan = tracks.trajectories.iter().find(|track| track.body_id == "titan").expect("Titan trajectory with full coverage");
    let window = titan.stop_et - titan.start_et;
    let et0 = full.et;
    let half = (window / 16.0).min((ET_SPAN - et0.abs()) * 0.5);
    assert!(half > 0.0 && half < window * 0.5, "window {window}, half {half}");
    let terms = [(&TITAN_SATURN_BARY, 1.0), (&SATURN_SATURN_BARY, -1.0)];

    // Titan's own edge covers [et0 - half, et0 + half].
    let mut narrow = Setup::new();
    narrow.load(&[&SATURN_SATURN_BARY]);
    narrow.load_spanning(&TITAN_SATURN_BARY, et0 - half, et0 + half);
    let tracks = narrow.engine.scene_body_trajectories("saturn").unwrap();
    let titan = tracks.trajectories.iter().find(|track| track.body_id == "titan").expect("Titan trajectory");
    assert!(!titan.sources.is_empty());
    let (lo, hi) = (et0 - half, et0 + half);
    let mut inside = 0;
    let mut outside = 0;
    for sample in &titan.samples {
        match sample.position_km {
            Some(position) => {
                assert!(sample.et >= lo && sample.et <= hi, "a position outside the edge coverage at ET {}", sample.et);
                assert_position(vec3(position), &chain(sample.et, &terms), "Titan about Saturn");
                inside += 1;
            }
            None => {
                assert!(sample.et < lo || sample.et > hi, "a gap inside the edge coverage at ET {}", sample.et);
                outside += 1;
            }
        }
    }
    assert!(inside >= 3 && outside >= 2, "inside {inside}, outside {outside}");

    // Saturn's edge split by a one-second gap after the epoch; Titan's edge covers everything.
    let mut split = Setup::new();
    split.load(&[&TITAN_SATURN_BARY]);
    let cut = et0 + half;
    split.load_spanning(&SATURN_SATURN_BARY, -ET_SPAN, cut);
    split.load_spanning(&SATURN_SATURN_BARY, cut + 1.0, ET_SPAN);
    let tracks = split.engine.scene_body_trajectories("saturn").unwrap();
    let titan = tracks.trajectories.iter().find(|track| track.body_id == "titan").expect("Titan trajectory");
    for pair in titan.samples.windows(2) {
        let bridged = pair[0].position_km.is_some() && pair[1].position_km.is_some() && pair[0].et <= cut && pair[1].et >= cut + 1.0;
        assert!(!bridged, "a line across the gap from ET {} to {}", pair[0].et, pair[1].et);
    }
    let marker =
        titan.samples.iter().any(|sample| sample.position_km.is_none() && sample.et > cut - window / 128.0 && sample.et < cut + 1.0 + window / 128.0);
    assert!(marker, "a gap sample at the split");
    let before = titan.samples.iter().filter(|sample| sample.position_km.is_some() && sample.et <= cut).count();
    let after = titan.samples.iter().filter(|sample| sample.position_km.is_some() && sample.et >= cut + 1.0).count();
    assert!(before > 0 && after > 0, "positions on both sides of the split: {before} / {after}");
    for sample in titan.samples.iter().filter(|sample| sample.position_km.is_some()) {
        assert_position(vec3(sample.position_km.unwrap()), &chain(sample.et, &terms), "Titan about Saturn across the split");
    }
}

/// A body without a kernel state at the epoch gets no trajectory, because its sampling window is
/// sized from that state; the engine says whether loaded SPK data describes it (`uncovered_at_epoch`)
/// or not (`not_kernel_described`), so the view can label it instead of dropping it silently.
#[test]
fn a_body_without_a_state_at_the_epoch_is_reported_by_class() {
    let mut setup = Setup::new();
    setup.load(&[&SATURN_SATURN_BARY]);
    let et0 = setup.et;
    setup.load_spanning(&TITAN_SATURN_BARY, et0 + DAY, et0 + 3.0 * DAY);
    let tracks = setup.engine.scene_body_trajectories("saturn").unwrap();
    assert!(tracks.trajectories.iter().all(|track| track.body_id != "titan"), "no Titan trajectory without an epoch state");
    let titan = tracks.unavailable.iter().find(|item| item.body_id == "titan").expect("Titan is reported");
    assert_eq!(titan.reason_class, "uncovered_at_epoch");
    assert!(titan.reason.contains("loaded SPK data describes this body"), "{}", titan.reason);
    let other = tracks.unavailable.iter().find(|item| item.body_id == "rhea").expect("Rhea has no SPK data");
    assert_eq!(other.reason_class, "not_kernel_described");
    assert!(other.reason.contains("no loaded SPK describes this body"), "{}", other.reason);
}

/// Access geometry uses Earth ECEF, so every non-Earth object is refused before any host or chain
/// lookup, even where that host's SPK chain has a hole inside the interval; this is why a
/// chain-limited host cannot reach the access sampling today.
#[test]
fn access_refuses_non_earth_hosts_before_any_chain_lookup() {
    let mut setup = Setup::new();
    setup.load(&[&TITAN_SATURN_BARY, &MOON_EMB, &EMB_SSB, &EARTH_EMB]);
    let et0 = setup.et;
    setup.load_spanning(&SATURN_BARY_SSB, et0 - DAY, et0 + DAY);
    let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"barycentricTdbScaled",
        "semiMajorAxisKm":5000.0, "eccentricity":0.01, "inclinationDeg":10.0, "raanDeg":0.0, "argPerigeeDeg":0.0, "trueAnomalyDeg":0.0});
    setup.engine.execute("object.create.facility", &json!({"name":"MOON-BASE", "body":"moon", "lat":0.0, "lon":0.0, "height":0.0})).unwrap();
    setup.engine.execute("object.create.satellite", &json!({"name":"TITAN-ELEMENTS", "body":"titan", "orbit": orbit})).unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    for (from, to) in [("MOON-BASE", "ISS (ZARYA)"), ("ISS (ZARYA)", "TITAN-ELEMENTS")] {
        let error = setup
            .engine
            .execute("access.compute", &json!({"from": from, "to": to, "startMinutes": 0.0, "stopMinutes": 3.0 * 1440.0}))
            .unwrap_err()
            .to_string();
        assert!(error.contains("non-Earth host"), "{from} -> {to}: {error}");
        assert!(!error.contains("inside the interval") && !error.contains("no loaded SPK chain"), "{from} -> {to}: {error}");
    }
    drop(guard);
    let records = sink.0.lock().unwrap();
    let classes: Vec<&str> = records
        .iter()
        .filter(|record| record["function"] == "access::compute_access_with_resolver")
        .map(|record| record["error"].as_str().unwrap())
        .collect();
    assert_eq!(classes, ["non_earth_host", "non_earth_host"]);
    assert!(records.iter().all(|record| record["function"] != "access::interior_dependency"), "no interior sampling");
}

/// Titan straight to the SSB: a second route beside Titan -> Saturn barycentre -> SSB, about 2,600 km
/// from that route's sum so the two routes are told apart.
const TITAN_SSB: Edge = Edge { target: 606, center: 0, position: [1_350_900_000.0, -504_720_000.0, -264_600_000.0], velocity: [5.03, 13.32, 2.05] };
const TITAN_DIRECT_TERMS: [(&Edge, f64); 3] = [(&TITAN_SSB, 1.0), (&EMB_SSB, -1.0), (&EARTH_EMB, -1.0)];

/// `kernel.trajectory` of Titan about Earth on an explicit grid.
fn titan_trajectory(engine: &mut Engine, start: f64, stop: f64, step: f64) -> Value {
    engine.execute("kernel.trajectory", &json!({"target": 606, "center": 399, "startEt": start, "stopEt": stop, "stepSeconds": step})).unwrap()
}

fn covered(reply: &Value) -> Vec<bool> {
    reply["samples"].as_array().unwrap().iter().map(|sample| sample["covered"].as_bool().unwrap()).collect()
}

/// The chain search uses, at each time, the highest-priority segments that cover it (NAIF priority:
/// the later load wins). With Titan -> Saturn barycentre loaded later but covering one day either
/// side of the epoch, Titan follows that route inside the window and the direct Titan -> SSB edge
/// outside it; both equal their own hand sums, `kernel.state` names the file of the route used, and
/// `kernel.trajectory` across both hand-offs has no gap.
#[test]
fn chain_search_takes_the_covering_route_at_each_time() {
    let mut setup = Setup::new();
    setup.load(&[&TITAN_SSB, &SATURN_BARY_SSB, &EMB_SSB, &EARTH_EMB]);
    let et0 = setup.et;
    setup.load_spanning(&TITAN_SATURN_BARY, et0 - DAY, et0 + DAY);
    assert!(norm(sub(chain(et0, &TITAN_TERMS).position, chain(et0, &TITAN_DIRECT_TERMS).position)) > 1_000.0, "the routes differ");
    for minutes in [0.0, 1439.0, -1439.0] {
        let (tai, et) = setup.shifted(minutes * 60.0);
        let (state, source) = setup.engine.resolved_host_state(BodyId::Titan, tai, 0).unwrap();
        assert_eq!(source, "kernel");
        let expected = chain(et, &TITAN_TERMS);
        assert_position(vec3(state.position_km), &expected, &format!("Titan via Saturn at {minutes} min"));
        assert_velocity(vec3(state.velocity_km_s), &expected, &format!("Titan via Saturn at {minutes} min"));
        let text = spk_kernel_state(&mut setup.engine, 606, 399, et).unwrap().to_string();
        assert!(text.contains("edge_606_6_") && !text.contains("edge_606_0.bsp"), "{minutes}: {text}");
    }
    for minutes in [2.0 * 1440.0, -2.0 * 1440.0] {
        let (tai, et) = setup.shifted(minutes * 60.0);
        let (state, source) = setup.engine.resolved_host_state(BodyId::Titan, tai, 0).unwrap();
        assert_eq!(source, "kernel");
        let expected = chain(et, &TITAN_DIRECT_TERMS);
        assert_position(vec3(state.position_km), &expected, &format!("Titan direct at {minutes} min"));
        assert_velocity(vec3(state.velocity_km_s), &expected, &format!("Titan direct at {minutes} min"));
        let text = spk_kernel_state(&mut setup.engine, 606, 399, et).unwrap().to_string();
        assert!(text.contains("edge_606_0.bsp") && !text.contains("edge_606_6_"), "{minutes}: {text}");
    }
    // A hand-off between two routes that both cover the time is not a coverage gap.
    let reply = titan_trajectory(&mut setup.engine, et0 - 2.0 * DAY, et0 + 2.0 * DAY, DAY);
    assert_eq!(reply["count"], 5, "{reply}");
    assert_eq!(reply["gaps"], 0, "{reply}");
    assert_eq!(covered(&reply), [true; 5]);
}

/// Route selection never retries: where the higher-priority Titan -> Saturn barycentre edge covers
/// the time but Saturn barycentre -> SSB does not, the direct Titan -> SSB edge stays shadowed, so
/// Titan has no chain there (the middle-edge text), and `kernel.trajectory` marks that time
/// uncovered instead of failing as a whole.
#[test]
fn a_covering_higher_priority_edge_shadows_the_alternative_route() {
    let mut setup = Setup::new();
    setup.load(&[&TITAN_SSB, &TITAN_SATURN_BARY, &EMB_SSB, &EARTH_EMB]);
    let et0 = setup.et;
    setup.load_spanning(&SATURN_BARY_SSB, et0 - DAY, et0 + DAY);
    let (position, _, source) = setup.host(BodyId::Titan);
    assert_eq!(source, "kernel");
    assert_position(position, &chain(et0, &TITAN_TERMS), "Titan via Saturn at the epoch");
    let (tai, et) = setup.shifted(2.0 * DAY);
    let error = setup.engine.resolved_host_state(BodyId::Titan, tai, 0).unwrap_err().to_string();
    assert!(error.contains("another edge of its chain to Earth does not"), "{error}");
    assert!(spk_kernel_state(&mut setup.engine, 606, 399, et).is_err(), "no retry with the shadowed direct edge");
    let step = DAY - 60.0;
    let reply = titan_trajectory(&mut setup.engine, et0, et0 + 2.0 * step, step);
    assert_eq!(covered(&reply), [true, true, false], "{reply}");
    assert_eq!(reply["gaps"], 1);
    assert_eq!(reply["count"], 3);
    let last = &reply["samples"][2];
    assert!(last.get("x").is_none() && last.get("sources").is_none(), "an uncovered entry carries no state: {last}");
}

/// A time between a body's own split segments is named as a gap in its own data, not blamed on
/// another edge, and `kernel.trajectory` puts one uncovered entry inside that hole between two
/// covered samples instead of joining them; a range with no covered sample still fails.
#[test]
fn a_gap_between_a_bodys_own_segments_is_named_and_split() {
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let mut setup = Setup::new();
    setup.load(&[&SATURN_BARY_SSB, &EMB_SSB, &EARTH_EMB]);
    let et0 = setup.et;
    let (cut, resume) = (et0 + DAY, et0 + DAY + 3600.0);
    setup.load_spanning(&TITAN_SATURN_BARY, -ET_SPAN, cut);
    setup.load_spanning(&TITAN_SATURN_BARY, resume, ET_SPAN);
    assert_position(setup.host(BodyId::Titan).0, &chain(et0, &TITAN_TERMS), "Titan at the epoch");

    let (tai, et) = setup.shifted(DAY + 1800.0);
    assert!(et > cut && et < resume, "the probe lies in the hole: {et}");
    let error = setup.engine.resolved_host_state(BodyId::Titan, tai, 0).unwrap_err().to_string();
    assert!(error.contains("NAIF 606") && error.contains("a gap between its own segments"), "{error}");
    assert!(!error.contains("another edge"), "its own data has the gap: {error}");
    let (tai, et) = setup.shifted(2.0 * DAY);
    let (state, _) = setup.engine.resolved_host_state(BodyId::Titan, tai, 0).unwrap();
    assert_position(vec3(state.position_km), &chain(et, &TITAN_TERMS), "Titan after the hole");

    let start = cut - 600.0;
    let reply = titan_trajectory(&mut setup.engine, start, start + 4801.0, 4800.0);
    assert_eq!(covered(&reply), [true, false, true], "{reply}");
    assert_eq!(reply["gaps"], 1);
    let ets: Vec<f64> = reply["samples"].as_array().unwrap().iter().map(|sample| sample["et"].as_f64().unwrap()).collect();
    assert!(ets[1] > cut && ets[1] < resume, "the uncovered entry lies in the hole: {ets:?}");
    assert!(ets[0] < ets[1] && ets[1] < ets[2], "entries in time order: {ets:?}");
    let hole = setup.engine.execute("kernel.trajectory", &json!({"target": 606, "center": 399, "startEt": cut + 1800.0, "stopEt": cut + 1800.0}));
    let error = hole.unwrap_err().to_string();
    assert!(error.contains("every sample from startEt to stopEt is outside the SPK state coverage"), "{error}");
    drop(guard);

    let records = sink.0.lock().unwrap();
    let gaps: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::chain_gap_class").collect();
    assert!(gaps.iter().any(|record| record["output"]["class"] == "inside_own_gap" && record["input"]["own_segments"] == 2), "{gaps:?}");
    let traced: Vec<&Value> = records.iter().filter(|record| record["function"] == "engine::kernel_trajectory").collect();
    let outcomes: Vec<&str> = traced.iter().map(|record| record["output"]["outcome"].as_str().unwrap()).collect();
    assert_eq!(outcomes, ["ok", "all_uncovered"]);
    assert_eq!(traced[0]["output"]["gaps"], 1);
    assert_eq!(traced[0]["output"]["entries"], 3);
    assert!(traced[0]["output"]["probes"].as_u64().unwrap() >= 1, "{}", traced[0]);
    assert_eq!(traced[0]["input"]["target"], 606);
    let dir = setup.dir.display().to_string();
    for record in gaps.iter().chain(traced.iter()) {
        let text = record.to_string();
        assert!(!text.contains(dir.as_str()) && !text.contains(".bsp") && !text.contains("Titan"), "{text}");
    }
}
