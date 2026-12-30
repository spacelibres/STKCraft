use super::*;
use crate::modules::propagation::lunisolar as model;
use stkcraft_access::lighting::Lighting::{self, *};

fn project() -> Engine {
    let mut e = vallado_00005();
    e.execute("scenario.set", &json!({"startMinutes":0,"durationMinutes":720})).unwrap();
    e
}

#[test]
fn satellite_lighting_refuses_ambiguous_options_and_guards_exports() {
    let mut e = project();
    let mut p = json!({"kind":"lighting","target":"Vanguard","sunSource":"analyticPreview","fromMinutes":0.,"toMinutes":1.});
    for (key, value) in [
        ("sunSource", json!(false)),
        ("sunSource", json!("auto")),
        ("target", json!("unknown")),
        ("fromMinutes", json!(1)),
        ("toMinutes", json!(10081)),
        ("windows", json!([])),
        ("sampleSeconds", json!(3.)),
        ("toleranceSeconds", json!(0.0001)),
        ("stepSeconds", json!(0)),
        ("series", json!("rates")),
        ("expectedContextSha256", json!("bad")),
        ("format", json!(3)),
        ("format", json!("pdf")),
        ("kind", json!("orbit")),
    ] {
        let mut invalid = p.clone();
        invalid[key] = value;
        assert!(e.execute("report.preview", &invalid).is_err(), "{key}");
    }
    let dir = temp_dir();
    let path = dir.join("lighting.csv");
    p["format"] = json!("csv");
    let before = e.execute("report.preview", &p).unwrap();
    assert_eq!(before["stateContext"]["lighting"]["sunSource"], "analyticPreview");
    assert!(before["stateContext"]["lighting"].get("spkSha256").is_none());
    assert!(before["content"].as_str().unwrap().contains("duration_s"));
    p["path"] = json!(path);
    p["expectedContextSha256"] = before["stateContext"]["lighting"]["contextSha256"].clone();
    assert!(e.execute("report.preview", &p).is_err());
    assert!(!path.exists());
    let written = e.execute("report.generate", &p).unwrap();
    assert_eq!(before["content"], written["content"]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), written["content"].as_str().unwrap());
    e.execute("propagator.set", &json!({"name":"Vanguard","propagator":"j2"})).unwrap();
    assert!(matches!(e.execute("report.generate", &p), Err(EngineError::StaleAnalysis)));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), written["content"].as_str().unwrap());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn satellite_lighting_debug_records_success_and_failure_without_object_names() {
    let mut e = project();
    let records = propagation_trace::capture(|| {
        let mut p = json!({"kind":"lighting","target":"Vanguard","toMinutes":1});
        assert!(e.execute("report.preview", &p).is_err());
        p["sunSource"] = json!("analyticPreview");
        e.execute("report.preview", &p).unwrap();
    });
    for function in ["engine::MissionSnapshot::lighting_times", "engine::lighting::generate"] {
        for failed in [true, false] {
            let event = records.iter().find(|v| v["function"] == function && v["error"].is_string() == failed).unwrap();
            assert_eq!(event["output"].is_null(), failed);
            assert!(!event.to_string().contains("Vanguard"));
        }
    }
}

// Independent meridional tangent construction for the near-Earth case.
// The direction to the Sun and the orbit are shared. This checks the
// shadow geometry and brackets, not the ephemerides or STK equivalence.
#[test]
#[ignore = "requires the separately checked de440s.bsp and naif0012.tls"]
fn satellite_lighting_pinned_tangent_crossings_and_source_binding() {
    let mut e = project();
    let mut p = json!({"kind":"lighting","target":"Vanguard","stepSeconds":60,"toleranceSeconds":0.001,"format":"csv"});
    let reports = propagation_trace::capture(|| {
        load_naif_kernel(&mut e, "de440s.bsp");
        assert!(e.verified_solar_source().is_err());
        load_naif_kernel(&mut e, "naif0012.tls");
        assert!(e.verified_solar_source().is_ok());
    });
    for failed in [true, false] {
        assert!(reports.iter().any(|r| r["function"] == "engine::Engine::verified_solar_source" && r["error"] == failed));
    }
    let report = e.execute("report.preview", &p).unwrap();
    let info = &report["stateContext"]["lighting"];
    assert_eq!(info["sunSource"], "de440s");
    assert_eq!(info["spkSha256"], model::SPK_SHA256);
    assert_eq!(info["lskSha256"], model::LSK_SHA256);
    assert!(report["content"].as_str().unwrap().contains(model::SPK_SHA256));
    let snapshot = e.mission_snapshot();
    let epoch = e.require_scenario().unwrap().epoch;
    let source = e.verified_solar_source().unwrap();
    let answer =
        snapshot.lighting_times("Vanguard", None, AccessSettings { step_seconds: 60., tolerance_seconds: 0.001 }, SunSource::De440s).unwrap();
    assert_eq!(report["stateContext"], answer.state_context);
    assert_eq!(report["intervals"], Value::Array(answer.table.intervals));
    let classify = |t: Epoch| -> Lighting {
        let m = t.duration_since(epoch).unwrap().seconds_f64() / 60.;
        let v = snapshot.mission_state("Vanguard", Frame::Icrf, m).unwrap();
        let s = source.positions(t, false).unwrap().0;
        let d = s.norm();
        let x = v.position.dot(s) / d;
        let r = v.position.cross(s).norm() / d;
        let earth = stkcraft_math::WGS84_A_KM;
        let margin = |sign: f64| {
            let nx = (earth + sign * model::SUN_RADIUS_KM) / d;
            nx * x + (1. - nx * nx).sqrt() * r - earth
        };
        if x >= 0. || margin(1.) >= 0. {
            Sunlight
        } else if margin(-1.) <= 0. {
            Umbra
        } else {
            Penumbra
        }
    };
    let rows = answer.solution.intervals;
    assert!(rows.windows(3).any(|w| [w[0].state, w[1].state, w[2].state] == [Penumbra, Umbra, Penumbra]));
    for pair in rows.windows(2) {
        let edge = pair[0].timing.stop;
        assert_eq!(edge, pair[1].timing.start);
        assert!(edge.width_ns <= 1_000_000);
        assert_eq!(classify(edge.lower), pair[0].state);
        assert_eq!(classify(edge.upper), pair[1].state);
    }
    // Probe every second of this fixture independently of the search grid.
    let mut i = 0;
    for second in 0..=720 * 60 {
        let t = epoch.checked_add(TimeSpan::from_nanoseconds(i128::from(second) * 1_000_000_000)).unwrap();
        while t > rows[i].timing.stop.upper {
            i += 1
        }
        if t <= rows[i].timing.stop.lower {
            assert_eq!(classify(t), rows[i].state, "second {second}");
        }
    }
    eprintln!("DE440s Vanguard: {} intervals, {} bracket checks, {} mission evaluations", rows.len(), rows.len() - 1, answer.solution.evaluations);
    p["expectedContextSha256"] = info["contextSha256"].clone();
    p["sunSource"] = json!("analyticPreview");
    assert!(matches!(e.execute("report.preview", &p), Err(EngineError::StaleAnalysis)));
}

#[test]
fn satellite_lighting_playback_verifies_evidence_and_half_open_cursor() {
    use stkcraft_report::lighting::Playback;
    let mut engine = project();
    let scene = engine.require_scenario().unwrap();
    let id = scene.object("Vanguard").unwrap().id();
    let bounds = [scene.epoch, scene.start, scene.stop];
    let request = Playback::request("Vanguard", true, "csv");
    let data = engine.execute("report.preview", &request).unwrap();
    let read = |data: &Value| Playback::checked(data, &request, id, bounds);
    let play = read(&data).unwrap();
    assert_eq!(play.clips.len(), data["count"].as_u64().unwrap() as usize);
    for (index, clip) in play.clips.iter().enumerate() {
        assert_eq!(play.active(clip.center()), Some(index));
        assert_eq!(play.active(clip.start_ns as f64 / 60e9), Some(index));
        assert_eq!(play.active(clip.stop_ns as f64 / 60e9), (index + 1 < play.clips.len()).then_some(index + 1));
    }
    assert!(play.active(f64::NAN).is_none());
    assert!(Playback::checked(&data, &request, id + 1, bounds).is_none());
    let mut stale = bounds;
    stale[2] = bounds[0];
    assert!(Playback::checked(&data, &request, id, stale).is_none());
    assert!(Playback::checked(&data, &Playback::request("Vanguard", false, "csv"), id, bounds).is_none());
    for path in [
        "/stateContext/lighting/sunSource",
        "/stateContext/lighting/contextSha256",
        "/stateContext/lighting/scenarioEpochTai",
        "/stateContext/sources/0/objectId",
        "/stateContext/startTai",
        "/intervals/0/startOffsetNs",
        "/intervals/1/stopBoundary/lowerOffsetNs",
        "/intervals/1/state",
        "/sections/penumbra/indices",
        "/count",
        "/rows/0/0",
        "/target",
        "/kind",
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(path).unwrap() = Value::Null;
        assert!(read(&bad).is_none(), "{path}");
    }
}
