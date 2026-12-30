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

#[test]
fn lighting_constraint_finds_penumbra_inside_coarse_access_steps() {
    let mut e = Engine::new();
    e.execute("scenario.sample", &json!({})).unwrap();
    let p = json!({"from":"ISS (ZARYA)","to":"GPS BIIR-5","startMinutes":0.,"stopMinutes":360.,
        "stepSeconds":60.,"toleranceSeconds":0.001,
        "constraints":[{"type":"lighting","endpoint":"from","condition":"penumbra","sunSource":"analyticPreview"}]});
    let access = e.execute("access.compute", &p).unwrap();
    assert!(access["count"].as_u64().unwrap() >= 2);
}

#[test]
fn lighting_constraint_six_phase_sets_agree_with_the_satellite_report() {
    let mut e = Engine::new();
    e.execute("scenario.sample", &json!({})).unwrap();
    let epoch = e.require_scenario().unwrap().epoch;
    let times = e
        .mission_snapshot()
        .lighting_times("ISS (ZARYA)", Some((0., 360.)), AccessSettings { step_seconds: 60., tolerance_seconds: 0.001 }, SunSource::AnalyticPreview)
        .unwrap();
    let seconds = |t: Epoch| t.duration_since(epoch).unwrap().seconds_f64();
    for (condition, phases) in [
        ("directSun", vec![Sunlight]),
        ("penumbra", vec![Penumbra]),
        ("umbra", vec![Umbra]),
        ("penumbraOrDirectSun", vec![Penumbra, Sunlight]),
        ("penumbraOrUmbra", vec![Penumbra, Umbra]),
        ("umbraOrDirectSun", vec![Umbra, Sunlight]),
    ] {
        let mut expected: Vec<(f64, f64)> = Vec::new();
        for row in &times.solution.intervals {
            if phases.contains(&row.state) {
                let (a, b) = (seconds(row.timing.start.estimate), seconds(row.timing.stop.estimate));
                if let Some(last) = expected.last_mut()
                    && last.1 == a
                {
                    last.1 = b;
                } else {
                    expected.push((a, b));
                }
            }
        }
        assert!(expected.len() > 1);
        for (from, to, endpoint, mode) in [("ISS (ZARYA)", "GPS BIIR-5", "from", "fixed"), ("GPS BIIR-5", "ISS (ZARYA)", "to", "adaptive")] {
            let p = json!({"from":from,"to":to,"startMinutes":0.,"stopMinutes":360.,"stepSeconds":60.,"toleranceSeconds":0.001,"searchMode":mode,
                "constraints":[{"type":"lighting","endpoint":endpoint,"condition":condition,"sunSource":"analyticPreview"}]});
            let answer = e.execute("access.compute", &p).unwrap();
            let windows = answer["windows"].as_array().unwrap();
            assert_eq!(windows.len(), expected.len(), "{condition} {mode}");
            for (row, &(a, b)) in windows.iter().zip(&expected) {
                for (key, t) in [("startMinutes", a), ("endMinutes", b)] {
                    let dt = row[key].as_f64().unwrap() * 60. - t;
                    assert!(dt.abs() <= 0.002, "{condition} {mode} {key} {dt} s");
                }
            }
        }
    }
}

#[test]
fn lighting_constraint_binds_unique_endpoints_and_rejects_changed_evidence() {
    use stkcraft_compute_api::timeline::evidence::checked_probe_usage;
    let mut e = Engine::new();
    e.execute("scenario.sample", &json!({})).unwrap();
    e.execute("object.create.facility", &json!({"name":"Origin","body":"earth","lat":0.,"lon":0.,"height":0.})).unwrap();
    e.execute(
        "object.create.sensor",
        &json!({"name":"Camera","parent":"Origin","boresight":"tracking","target":"ISS (ZARYA)","fovType":"cone","halfAngleDeg":30.}),
    )
    .unwrap();
    let from = json!({"type":"lighting","endpoint":"from","condition":"umbra","sunSource":"analyticPreview"});
    let to = json!({"type":"lighting","endpoint":"to","condition":"directSun","sunSource":"analyticPreview"});
    let mut p = json!({"from":"Camera","to":"ISS (ZARYA)","startMinutes":0.,"stopMinutes":1.,"constraints":[from,from,to]});
    let result = e.execute("access.compute", &p).unwrap();
    let context = &result["stateContext"];
    let usage = checked_probe_usage(context, (0., 1.)).unwrap();
    let n = context["access"]["search"]["evaluations"].as_u64().unwrap();
    assert_eq!(usage.lighting_tests, 2 * n);
    for path in [
        "/access/geometry/lightingTests",
        "/access/geometry/lighting/sunRadiusKm",
        "/access/constraints/0/sunSource",
        "/access/geometry/lighting/sunSource",
        "/access/geometry/lighting/conditionLemma",
    ] {
        let mut corrupt = context.clone();
        *corrupt.pointer_mut(path).unwrap() = Value::Null;
        assert!(checked_probe_usage(&corrupt, (0., 1.)).is_none(), "{path}");
    }
    for invalid in [
        json!({"type":"lighting","endpoint":"from","condition":"umbra"}),
        json!({"type":"los","kind":"lighting"}),
        json!({"type":"lighting","endpoint":"to","condition":"umbra","sunSource":"auto"}),
        json!({"type":"lighting","endpoint":"both","condition":"penumbra","sunSource":"analyticPreview"}),
        json!({"type":"lighting","endpoint":"from","condition":"all","sunSource":"analyticPreview"}),
        json!({"type":"lighting","endpoint":"from","condition":"umbra","sunSource":"analyticPreview","extra":true}),
    ] {
        p["constraints"] = json!([invalid]);
        assert!(e.execute("access.compute", &p).is_err(), "{invalid}");
    }
    p["constraints"] = json!([from, to]);
    p["constraints"][1]["sunSource"] = json!("de440s");
    assert!(e.execute("access.compute", &p).is_err());
}

#[test]
#[ignore = "requires separately checked DE440s and leap-second kernels"]
fn lighting_constraint_pinned_source_and_equatorial_horizon() {
    let mut e = Engine::new();
    e.execute("scenario.sample", &json!({})).unwrap();
    e.execute("object.create.facility", &json!({"name":"Origin","body":"earth","lat":0.,"lon":0.,"height":0.})).unwrap();
    // Synthetic near-synchronous orbit, overhead throughout this one-day fixture.
    use sha2::{Digest, Sha256};
    let dir = temp_dir();
    let path = dir.join("earth-gm.tpc");
    let bytes = format!("KPL/PCK\n\\begindata\nBODY399_GM = {}\n", stkcraft_math::WGS84_MU_KM3_S2);
    std::fs::write(&path, &bytes).unwrap();
    let expected = format!("{:x}", Sha256::digest(bytes.as_bytes()));
    e.execute("kernel.bind_gm", &json!({"path":path,"body":399,"sha256":expected,"dynamicalConvention":"geocentricTtScaled"})).unwrap();
    let scene = e.require_scenario().unwrap();
    let x = scene
        .earth_rotation()
        .transform_at(Frame::Ecef, Frame::Icrf, stkcraft_math::Vec3::new(1., 0., 0.), scene.epoch, |t| scene.eop_at(t))
        .unwrap();
    let orbit = json!({"epochTai":scene.epoch.parts().unwrap(),"frame":"icrf","dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":42164.,"eccentricity":0.,"inclinationDeg":0.,"raanDeg":0.,"argPerigeeDeg":0.,
        "trueAnomalyDeg":x.y.atan2(x.x).to_degrees().rem_euclid(360.)});
    e.execute("object.create.satellite", &json!({"name":"Geo","body":"earth","orbit":orbit})).unwrap();
    let mut p = json!({"from":"Origin","to":"Geo","startMinutes":0.,"stopMinutes":1440.,"stepSeconds":60.,"toleranceSeconds":0.001,
        "searchMode":"fixed","constraints":[{"type":"lighting","endpoint":"from","condition":"penumbra"}]});
    load_naif_kernel(&mut e, "de440s.bsp");
    assert!(e.execute("access.compute", &p).is_err());
    load_naif_kernel(&mut e, "naif0012.tls");
    let answer = e.execute("access.compute", &p).unwrap();
    let g = &answer["stateContext"]["access"]["geometry"]["lighting"];
    assert_eq!(g["spkSha256"], model::SPK_SHA256);
    assert_eq!(g["lskSha256"], model::LSK_SHA256);
    let windows = answer["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 2);
    // At lat=lon=0 the local upward normal is the fixed X axis. A solar
    // limb touches the plane exactly when its centre is one radius away.
    let scene = e.require_scenario().unwrap();
    let solar = e.verified_solar_source().unwrap();
    for row in windows {
        for key in ["startMinutes", "endMinutes"] {
            let t = scene.time_at(row[key].as_f64().unwrap()).unwrap();
            let sun = solar.positions(t, false).unwrap().0;
            let fixed = scene.earth_rotation().transform_at(Frame::Icrf, Frame::Ecef, sun, t, |t| scene.eop_at(t)).unwrap();
            let distance = (fixed.x - stkcraft_math::WGS84_A_KM).abs();
            // 1 ms times an upper bound of 12,000 km/s on apparent motion.
            assert!((distance - model::SUN_RADIUS_KM).abs() < 12.);
        }
    }
    p["constraints"][0]["sunSource"] = json!("analyticPreview");
    assert_ne!(e.execute("access.compute", &p).unwrap()["stateContext"], answer["stateContext"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lighting_constraint_project_round_trip_keeps_distinct_tracks_and_rejects_positional_arrays() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine.execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":120.})).unwrap();
    let id = |name| engine.require_scenario().unwrap().object(name).unwrap().id();
    let tracks: Vec<_> = ["penumbra", "umbraOrDirectSun"]
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            json!({
        "fromId":id("ISS (ZARYA)"),"toId":id("GPS BIIR-5"),"swatch":i,"visible":true,
        "filters":{"lighting":{"from":c,"to":"directSun","sunSource":"analyticPreview"}}})
        })
        .collect();
    let mut params = json!({"view":{"name":"Day","tracks":tracks,"compact":false,"selected":0,"left":0.,"zoomPower":0}});
    engine.execute("timeline.set", &params).unwrap();
    let run = json!({"name":"Day","includeTransitions":true});
    let data = engine.execute("timeline.compute", &run).unwrap();
    let context = &data["tracks"][0]["stateContext"]["access"];
    assert_eq!(context["constraints"][0]["endpoint"], "from");
    assert_eq!(context["constraints"][1]["endpoint"], "to");
    for invalid in [json!(["penumbra", "directSun", "analyticPreview"]), json!({}), json!({"from":"xx"}), json!({"from":"umbra","source":"preview"})]
    {
        params["view"]["tracks"][0]["filters"]["lighting"] = invalid;
        assert!(engine.execute("timeline.set", &params).is_err());
    }
    let dir = temp_dir();
    let file = json!({"path":dir.join("day.stkcraft")});
    engine.execute("scenario.save", &file).unwrap();
    let mut reopened = Engine::new();
    reopened.execute("scenario.load", &file).unwrap();
    assert_eq!(reopened.execute("timeline.compute", &run).unwrap(), data);
    std::fs::remove_dir_all(dir).unwrap();
}
