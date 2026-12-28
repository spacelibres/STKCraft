//! Body-fixed `object.state` goes through the mission state service: the same GM snapshot,
//! host selection and refusals as the ICRF route, and a single conversion.
use super::*;
use stkcraft_math::Vec3;

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn vector(state: &Value, keys: [&str; 3]) -> Vec3 {
    let [x, y, z] = keys.map(|key| state[key].as_f64().unwrap_or_else(|| panic!("missing {key} in {state}")));
    Vec3::new(x, y, z)
}

fn position(state: &Value) -> Vec3 {
    vector(state, ["x", "y", "z"])
}

fn velocity(state: &Value) -> Vec3 {
    vector(state, ["vx", "vy", "vz"])
}

fn state(engine: &mut Engine, name: &str, frame: &str, minutes: f64) -> Value {
    engine.execute("object.state", &json!({"name": name, "frame": frame, "minutes": minutes})).unwrap()
}

fn itrf_of(engine: &Engine, icrf: Vec3, minutes: f64) -> Vec3 {
    let scenario = engine.require_scenario().unwrap();
    let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0).unwrap()).unwrap();
    let eop = scenario.eop.clone().unwrap_or_default();
    stkcraft_frames::transform(Frame::Icrf, Frame::Itrf, icrf, tai, &eop).unwrap()
}

/// Reference-ellipsoid surface point written out from the body's published radii.
fn ellipsoid_point(body: BodyId, lat_deg: f64, lon_deg: f64, height_km: f64) -> Vec3 {
    let (a, b) = body.reference_ellipsoid_km().unwrap_or((body.radius_km(), body.radius_km()));
    let (lat, lon) = (lat_deg.to_radians(), lon_deg.to_radians());
    let e2 = 1.0 - (b / a).powi(2);
    let n = a / (1.0 - e2 * lat.sin() * lat.sin()).sqrt();
    Vec3::new((n + height_km) * lat.cos() * lon.cos(), (n + height_km) * lat.cos() * lon.sin(), (n * (1.0 - e2) + height_km) * lat.sin())
}

#[test]
fn earth_satellite_body_fixed_matches_the_independently_rotated_icrf_state() {
    let mut engine = sample();
    // A non-default EOP makes a rotation that ignores the scenario EOP observable.
    engine.execute("eop.set", &json!({"ut1MinusUtcS": 0.3, "xp": 0.2, "yp": 0.35})).unwrap();
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    let minutes = 12.5;
    let icrf = state(&mut engine, &name, "icrf", minutes);
    let fixed = state(&mut engine, &name, "bodyfixed", minutes);
    let itrf = state(&mut engine, &name, "itrf", minutes);
    assert_eq!(fixed["frame"], "bodyfixed");
    assert_eq!(fixed["body"], "earth");
    assert_eq!(fixed["parentSource"], "identity");
    let expected = itrf_of(&engine, position(&icrf), minutes);
    assert!((position(&fixed) - expected).norm() < 1e-9, "{:?} vs {expected:?}", position(&fixed));
    assert!((position(&fixed) - position(&itrf)).norm() < 1e-9);
    assert!((velocity(&fixed) - velocity(&itrf)).norm() < 1e-9);
    // The scenario route this replaces gives the same numbers for an Earth TLE satellite.
    let legacy = engine.require_scenario().unwrap().object_state_body_fixed(&name, minutes).unwrap();
    assert!((position(&fixed) - legacy.position).norm() < 1e-9);
}

#[test]
fn surface_objects_come_from_stored_coordinates_with_zero_velocity() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"EARTH-BASE", "lat":35.0, "lon":-116.0, "height":1.0})).unwrap();
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "lat":10.0, "lon":20.0, "height":0.5})).unwrap();
    engine
        .execute("object.create.sensor", &json!({"name":"BASE-SENSOR", "parent":"EARTH-BASE", "halfAngleDeg":10.0, "azDeg":0.0, "elDeg":0.0}))
        .unwrap();
    let earth = state(&mut engine, "EARTH-BASE", "bodyfixed", 7.0);
    let wgs84 = ellipsoid_point(BodyId::Earth, 35.0, -116.0, 1.0);
    assert!((position(&earth) - wgs84).norm() < 1e-9, "{:?} vs {wgs84:?}", position(&earth));
    assert_eq!(velocity(&earth), Vec3::ZERO);
    assert_eq!(earth["positionModel"], "stored surface coordinates");
    let sensor = state(&mut engine, "BASE-SENSOR", "bodyfixed", 7.0);
    assert_eq!(position(&sensor), position(&earth));
    let mars = state(&mut engine, "MARS-BASE", "bodyfixed", 7.0);
    assert_eq!(mars["body"], "mars");
    let expected = ellipsoid_point(BodyId::Mars, 10.0, 20.0, 0.5);
    assert!((position(&mars) - expected).norm() < 1e-9, "{:?} vs {expected:?}", position(&mars));
    assert_eq!(velocity(&mars), Vec3::ZERO);
    let earth_ref = &earth["stateContext"]["sources"][0]["surfaceReference"];
    assert_eq!(earth_ref["model"], "WGS84");
    assert_eq!(earth_ref["forwardFormula"]["id"], "frames.geodetic.wgs84");
    assert_eq!(sensor["stateContext"]["sources"][0]["surfaceReference"], *earth_ref);
    let mars_ref = &mars["stateContext"]["sources"][0]["surfaceReference"];
    assert_eq!(mars_ref["model"], "referenceEllipsoid");
    assert_eq!(mars_ref["equatorialRadiusKm"], 3396.19);
    assert_eq!(mars_ref["polarRadiusKm"], 3376.20);
    assert_eq!(mars_ref["longitudePositive"], "xToY");
    let proof = stkcraft_mathlib::evidence::records().unwrap().into_iter().find(|r| r.formula_id == "frames.geodetic.spheroid").unwrap();
    assert_eq!(mars_ref["forwardFormula"], json!({"id":proof.formula_id,"inputsSha256":proof.inputs_sha256}));
    assert_eq!(mars_ref["algorithmStatus"], "unproved");
    // Both public surfaces return the same position without an inertial round trip.
    for (name, value) in [("EARTH-BASE", &earth), ("MARS-BASE", &mars)] {
        let legacy = engine.require_scenario().unwrap().object_state_body_fixed(name, 7.0).unwrap();
        assert_eq!(position(value), legacy.position, "{name}");
        assert_eq!(legacy.velocity, Vec3::ZERO);
    }
}

#[test]
fn surface_model_keeps_sphere_distinct_from_ellipsoid_and_stored_subpoint() {
    let mut engine = sample();
    engine.execute("object.create.target", &json!({"name":"Lunar","body":"moon","lat":0.,"lon":90.,"height":0.5})).unwrap();
    let moon = state(&mut engine, "Lunar", "bodyfixed", 0.);
    let model = &moon["stateContext"]["sources"][0]["surfaceReference"];
    assert_eq!(model["model"], "catalogSphere");
    assert_eq!(model["equatorialRadiusKm"], 1737.4);
    assert_eq!(model["polarRadiusKm"], 1737.4);
    assert!((position(&moon) - Vec3::new(0., 1737.9, 0.)).norm() < 1e-9);
    let stored = engine.execute("object.subpoint", &json!({"name":"Lunar"})).unwrap();
    assert_eq!(stored["datum"], "catalog sphere");
    assert_eq!(stored["stateContext"]["geodetic"]["formulas"], json!([]));
}

#[test]
fn surface_body_fixed_state_is_independent_of_the_host_source_while_icrf_stays_refused() {
    let mut engine = sample();
    crate::time_fixture::load(&mut engine);
    engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "lat":10.0, "lon":20.0, "height":0.5})).unwrap();
    let before = state(&mut engine, "MARS-BASE", "bodyfixed", 0.0);
    let path = std::env::temp_dir().join(format!("stkcraft-body-fixed-host-{}.bsp", std::process::id()));
    std::fs::write(&path, crate::body_engine_tests::synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0)).unwrap();
    engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap();
    assert!(engine.execute("object.state", &json!({"name":"MARS-BASE", "frame":"icrf"})).is_err());
    let after = state(&mut engine, "MARS-BASE", "bodyfixed", 0.0);
    assert_eq!(position(&after), position(&before));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn surface_objects_on_a_body_without_a_rotation_model_stay_refused() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"name":"TITAN-BASE", "body":"titan", "lat":0.0, "lon":0.0, "height":0.0})).unwrap();
    let error = engine.execute("object.state", &json!({"name":"TITAN-BASE", "frame":"bodyfixed"})).unwrap_err().to_string();
    assert!(error.contains("body-fixed frame"), "{error}");
    assert!(engine.require_scenario().unwrap().object_state_body_fixed("TITAN-BASE", 0.0).is_err(), "the replaced route refused too");
}

#[test]
fn earth_elements_use_the_verified_gm_in_body_fixed_states() {
    let mut engine = sample();
    let dir = std::env::temp_dir().join(format!("stkcraft-body-fixed-gm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pck = dir.join("earth-gm.tpc");
    let pck_bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
    std::fs::write(&pck, pck_bytes).unwrap();
    let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":7000.0, "eccentricity":0.001, "inclinationDeg":51.6, "raanDeg":10.0, "argPerigeeDeg":20.0, "trueAnomalyDeg":30.0});
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399, "path":pck, "sha256":format!("{:x}", Sha256::digest(pck_bytes)), "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    engine.execute("object.create.satellite", &json!({"name":"ELEMENTS", "body":"earth", "orbit": orbit})).unwrap();
    let icrf = state(&mut engine, "ELEMENTS", "icrf", 3.0);
    let fixed = state(&mut engine, "ELEMENTS", "bodyfixed", 3.0);
    let expected = itrf_of(&engine, position(&icrf), 3.0);
    assert!((position(&fixed) - expected).norm() < 1e-9, "{:?} vs {expected:?}", position(&fixed));
    assert_eq!(fixed["gmSource"]["body"], 399);
    // The scenario route had no verified GM and could not answer at all.
    assert!(engine.require_scenario().unwrap().object_state_body_fixed("ELEMENTS", 3.0).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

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

#[test]
fn body_fixed_refusals_match_the_icrf_route_and_are_traced_without_names() {
    let mut engine = sample();
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    engine
        .execute(
            "object.create.satellite",
            &json!({"name": "MARS-ORBITER", "body": "mars", "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0,
            "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf",
            "dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 10.0}}),
        )
        .unwrap();
    engine.execute("object.create.satellite", &json!({"name":"PROBE", "body":"mars", "spkTarget":-42})).unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed"})).unwrap();
    let icrf_error = engine.execute("object.state", &json!({"name":"MARS-ORBITER", "frame":"icrf"})).unwrap_err().to_string();
    let fixed_error = engine.execute("object.state", &json!({"name":"MARS-ORBITER", "frame":"bodyfixed"})).unwrap_err().to_string();
    assert!(engine.execute("object.state", &json!({"name":"PROBE", "frame":"bodyfixed"})).is_err());
    drop(guard);
    assert!(icrf_error.contains("verified host GM is unavailable"), "{icrf_error}");
    assert_eq!(fixed_error, icrf_error, "body-fixed refuses for the same reason as ICRF");
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::mission_state_body_fixed").collect();
    assert!(traced.iter().any(|record| record["output"]["owner_naif_id"] == 399 && record["input"]["time_scale"] == "TAI"));
    assert!(traced.iter().any(|record| record["error_class"] == "invalid_value" && record["input"]["object_kind"] == "satellite"));
    let text = serde_json::to_string(&*records).unwrap();
    assert!(!text.contains("MARS-ORBITER") || !traced.iter().any(|record| record.to_string().contains("MARS-ORBITER")));
    assert!(traced.iter().all(|record| !record.to_string().contains(&name) && !record.to_string().contains("MARS-ORBITER")));
}
