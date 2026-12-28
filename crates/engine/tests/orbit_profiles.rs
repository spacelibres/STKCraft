//! End-to-end data contracts. The demo tests check software behavior only.
use serde_json::{Value, json};
use stkcraft_engine::Engine;

fn scenario() -> (Engine, Value) {
    let mut engine = Engine::new();
    assert!(engine.execute("scenario.demo", &Value::Null).is_ok());
    (engine, json!({"kind":"orbit","target":"ISS (ZARYA)","fromMinutes":-0.00001,"toMinutes":0.000042,"format":"csv"}))
}

#[test]
fn default_orbit_keeps_eleven_distinct_times_and_unrounded_vectors() {
    let (mut engine, p) = scenario();
    let r = engine.execute("report.generate", &p).unwrap();
    let rows = r["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 11);
    assert_ne!(rows[0][0], rows[1][0]);
    assert_eq!(r["samples"][0]["minutes"], p["fromMinutes"]);
    assert_eq!(r["samples"][10]["minutes"], p["toMinutes"]);
    assert_eq!(r["stateContext"]["orbit"]["grid"], "equal-intervals");
    for (i, s) in r["samples"].as_array().unwrap().iter().enumerate() {
        let state = engine.execute("object.state", &json!({"name":p["target"],"frame":"icrf","minutes":s["minutes"]})).unwrap();
        for (j, k) in ["x", "y", "z", "vx", "vy", "vz"].iter().enumerate() {
            let value = if j < 3 { &s["positionKm"][j] } else { &s["velocityKmS"][j - 3] };
            assert!(value.is_number());
            assert_eq!(value, &state[*k]);
            assert_eq!(rows[i][j + 1].as_str().unwrap().parse::<f64>().unwrap(), *value);
        }
    }
}

#[test]
fn orbit_cadence_keeps_final_partial_step_and_plots_actual_seconds() {
    let (mut engine, mut p) = scenario();
    p["fromMinutes"] = json!(0.);
    p["toMinutes"] = json!(1.25);
    p["sampleSeconds"] = json!(30.);
    let r = engine.execute("report.generate", &p).unwrap();
    assert_eq!(r["count"], 4);
    let times = [0., 0.5, 1., 1.25];
    let ctx = &r["stateContext"];
    assert_eq!(ctx["sampleTai"].as_array().unwrap().len(), 4);
    assert_eq!(ctx["orbit"]["sampleSeconds"], 30.);
    let hash = ctx["orbit"]["contextSha256"].as_str().unwrap();
    assert_eq!(hash.len(), 64);
    assert!(r["content"].as_str().unwrap().contains(hash));
    for (i, t) in times.into_iter().enumerate() {
        assert_eq!(r["samples"][i]["minutes"], t);
        let s = engine.execute("object.state", &json!({"name":p["target"],"frame":"icrf","minutes":t})).unwrap();
        assert_eq!(ctx["sampleTai"][i], s["stateContext"]["startTai"]);
    }
    let dir = std::env::temp_dir().join(format!("orbit-profile-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("velocity.svg");
    p["format"] = json!("svg");
    p["path"] = json!(path);
    p["series"] = json!("velocity");
    p["width"] = json!(960);
    p["height"] = json!(580);
    let plot = engine.execute("report.chart", &p).unwrap();
    assert_eq!(plot["stateContext"], *ctx);
    let svg = std::fs::read_to_string(&path).unwrap();
    assert!(svg.contains(&hash.to_ascii_uppercase()) && svg.contains("VX KM/S"));
    for m in times {
        let x = 104. + 808. * (m / 1.25);
        assert_eq!(svg.matches(&format!("cx=\"{x}\"")).count(), 3);
    }
    for (key, value) in [("series", json!("other")), ("sampleSeconds", json!(1e-9)), ("sampleSeconds", json!(-1)), ("sampleSeconds", json!(null))] {
        let mut invalid = p.clone();
        invalid[key] = value;
        assert!(engine.execute("report.chart", &invalid).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), svg);
    }
    let pending = engine.prepare_analysis("report.chart", p.clone()).unwrap().run();
    engine.execute("access.settings", &json!({"stepSeconds":13})).unwrap();
    assert!(pending.publish(&engine).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), svg);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn subsecond_chart_uses_seconds_from_the_exact_start_when_absolute_ticks_repeat() {
    let (mut engine, mut p) = scenario();
    let dir = std::env::temp_dir().join(format!("orbit-ticks-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("fast.svg");
    p["format"] = json!("svg");
    p["path"] = json!(path);
    p["fromMinutes"] = json!(23.000001);
    p["toMinutes"] = json!(23.000011);
    p["sampleSeconds"] = json!(0.0002);
    let reply = engine.execute("report.chart", &p).unwrap();
    let start = &reply["stateContext"]["startTai"];
    let svg = std::fs::read_to_string(&path).unwrap();
    assert!(svg.contains(&format!("TAI START {} S + {} NS", start["seconds"], start["nanoseconds"])));
    assert!(svg.contains("TAI S") && svg.contains("6.00E-4"));
    assert_eq!(svg.matches("<circle ").count(), 12);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn compact_velocity_scale_preserves_small_nonzero_limits() {
    // Exercise axis formatting near the rotation axis, not orbit accuracy.
    let (mut engine, mut p) = scenario();
    engine.execute("object.create.facility", &json!({"name":"AxisTest","lat":87.0,"lon":0.0,"height":0.0,"body":"earth"})).unwrap();
    p["target"] = json!("AxisTest");
    let report = engine.execute("report.generate", &p).unwrap();
    let peak = report["samples"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r["velocityKmS"].as_array().unwrap())
        .map(|v| v.as_f64().unwrap().abs())
        .fold(0.0_f64, f64::max);
    assert!(peak > 0. && peak < 0.05);
    let dir = std::env::temp_dir().join(format!("orbit-small-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("velocity.svg");
    p["format"] = json!("svg");
    p["path"] = json!(path);
    p["series"] = json!("velocity");
    p["width"] = json!(320);
    p["height"] = json!(200);
    engine.execute("report.chart", &p).unwrap();
    let svg = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    assert_eq!(svg.matches(&format!("+/-{peak:.1E}")).count(), 3);
}

#[test]
fn orbit_refuses_collapsed_tai_grids_invalid_options_and_excess_rows() {
    let (mut engine, mut p) = scenario();
    p["fromMinutes"] = json!(0.);
    p["toMinutes"] = json!(1e-12);
    assert!(engine.execute("report.generate", &p).is_err());
    p["toMinutes"] = json!(1.);
    for (key, val) in [
        ("sampleSeconds", json!(0)),
        ("sampleSeconds", json!(1e-10)),
        ("sampleSeconds", json!("60")),
        ("sampleSeconds", json!(0.001)),
        ("windows", json!([])),
        ("stepSeconds", json!(1.)),
        ("expectedContextSha256", json!("x")),
    ] {
        let mut bad = p.clone();
        bad[key] = val;
        assert!(engine.execute("report.generate", &bad).is_err(), "{key}");
    }
    p["sampleSeconds"] = json!(120.);
    assert_eq!(engine.execute("report.generate", &p).unwrap()["count"], 2);
}
