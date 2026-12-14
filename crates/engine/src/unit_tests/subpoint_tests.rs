//! `object.subpoint` uses the body-fixed mission state for satellites and labels every result
//! with its owner body and datum.
use super::*;
use stkcraft_math::Vec3;

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn subpoint(engine: &mut Engine, name: &str, minutes: f64) -> Value {
    engine.execute("object.subpoint", &json!({"name": name, "minutes": minutes})).unwrap()
}

fn number(value: &Value, key: &str) -> f64 {
    value[key].as_f64().unwrap_or_else(|| panic!("missing {key} in {value}"))
}

/// Geodetic latitude, longitude (degrees) and height (km) of the body-fixed `object.state`.
fn geodetic_of_body_fixed(engine: &mut Engine, name: &str, minutes: f64) -> (f64, f64, f64) {
    let state = engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed", "minutes": minutes})).unwrap();
    let position = Vec3::new(number(&state, "x"), number(&state, "y"), number(&state, "z"));
    let (lat, lon, alt) = stkcraft_frames::ecef_to_geodetic(position);
    (lat.to_degrees(), lon.to_degrees(), alt)
}

fn assert_geodetic(value: &Value, expected: (f64, f64, f64), what: &str) {
    let (lat, lon, alt) = expected;
    assert!((number(value, "latDeg") - lat).abs() < 1e-9, "{what} latitude: {value} vs {expected:?}");
    assert!((number(value, "lonDeg") - lon).abs() < 1e-9, "{what} longitude: {value} vs {expected:?}");
    assert!((number(value, "altKm") - alt).abs() < 1e-9, "{what} altitude: {value} vs {expected:?}");
}

#[test]
fn earth_satellite_subpoint_matches_the_body_fixed_state_and_the_replaced_route() {
    let mut engine = sample();
    engine.execute("eop.set", &json!({"ut1MinusUtcS": 0.3, "xp": 0.2, "yp": 0.35})).unwrap();
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    for minutes in [0.0, 37.5] {
        let value = subpoint(&mut engine, &name, minutes);
        assert_eq!(value["body"], "earth");
        assert_eq!(value["datum"], "WGS84");
        let expected = geodetic_of_body_fixed(&mut engine, &name, minutes);
        assert_geodetic(&value, expected, "body-fixed state");
        let legacy = engine.require_scenario().unwrap().object_subpoint(&name, minutes).unwrap();
        assert_geodetic(&value, legacy, "replaced scenario route");
    }
}

#[test]
fn earth_elements_get_a_subpoint_from_the_verified_gm() {
    let mut engine = sample();
    let dir = std::env::temp_dir().join(format!("stkcraft-subpoint-gm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pck = dir.join("earth-gm.tpc");
    let pck_bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
    std::fs::write(&pck, pck_bytes).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399, "path":pck, "sha256":format!("{:x}", Sha256::digest(pck_bytes)), "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":7000.0, "eccentricity":0.001, "inclinationDeg":51.6, "raanDeg":10.0, "argPerigeeDeg":20.0, "trueAnomalyDeg":30.0});
    engine.execute("object.create.satellite", &json!({"name":"ELEMENTS", "body":"earth", "orbit": orbit})).unwrap();
    let value = subpoint(&mut engine, "ELEMENTS", 3.0);
    let expected = geodetic_of_body_fixed(&mut engine, "ELEMENTS", 3.0);
    assert_geodetic(&value, expected, "element satellite");
    // Height above WGS84 for a 7000 km orbit with e = 0.001.
    assert!((590.0..650.0).contains(&number(&value, "altKm")), "{value}");
    assert!(engine.require_scenario().unwrap().object_subpoint("ELEMENTS", 3.0).is_err(), "the replaced route had no verified GM");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn surface_sites_return_their_stored_coordinates_with_owner_and_datum() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"EARTH-BASE", "lat":35.0, "lon":-116.0, "height":1.0})).unwrap();
    engine.execute("object.create.target", &json!({"name":"MARS-SITE", "body":"mars", "lat":10.0, "lon":20.0, "height":0.5})).unwrap();
    let earth = subpoint(&mut engine, "EARTH-BASE", 0.0);
    assert_eq!((number(&earth, "latDeg"), number(&earth, "lonDeg"), number(&earth, "altKm")), (35.0, -116.0, 1.0));
    assert_eq!(earth["body"], "earth");
    assert_eq!(earth["datum"], "WGS84");
    let mars = subpoint(&mut engine, "MARS-SITE", 0.0);
    assert_eq!((number(&mars, "latDeg"), number(&mars, "lonDeg"), number(&mars, "altKm")), (10.0, 20.0, 0.5));
    assert_eq!(mars["body"], "mars");
    assert_eq!(mars["datum"], "reference ellipsoid");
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
fn unsupported_subpoints_are_refused_and_traced_without_names() {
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
    engine.execute("object.create.satellite", &json!({"name":"EARTH-PROBE", "body":"earth", "spkTarget":-42})).unwrap();
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"STATION", "lat":10.0, "lon":20.0, "height":0.5})).unwrap();
    engine.execute("object.create.sensor", &json!({"name":"SENSOR", "parent":"STATION", "halfAngleDeg":10.0, "azDeg":0.0, "elDeg":0.0})).unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    subpoint(&mut engine, &name, 0.0);
    let mars = engine.execute("object.subpoint", &json!({"name":"MARS-ORBITER"})).unwrap_err().to_string();
    let spk = engine.execute("object.subpoint", &json!({"name":"EARTH-PROBE"})).unwrap_err().to_string();
    assert!(engine.execute("object.subpoint", &json!({"name":"SENSOR"})).is_err());
    assert!(engine.execute("object.subpoint", &json!({"name":"NOPE"})).is_err());
    drop(guard);
    assert!(mars.contains("only for Earth-owned satellites"), "{mars}");
    assert!(spk.contains("SPK"), "{spk}");
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::cmd_object_subpoint").collect();
    assert!(traced.iter().any(|record| record["output"]["body"] == "earth" && record["input"]["object_kind"] == "satellite"));
    assert!(traced.iter().any(|record| record["error_class"].is_string() && record["input"]["object_kind"] == "sensor"));
    assert!(traced.iter().any(|record| record["error_class"].is_string() && record["input"]["object_kind"].is_null()));
    for record in &traced {
        let text = record.to_string();
        for secret in [name.as_str(), "MARS-ORBITER", "EARTH-PROBE", "SENSOR", "NOPE"] {
            assert!(!text.contains(secret), "object name in trace: {text}");
        }
    }
}
