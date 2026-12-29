use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-engine-m5-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn facility_under_iss(engine: &mut Engine) {
    let subpoint = engine.execute("object.subpoint", &json!({"name": "ISS (ZARYA)", "minutes": 0.0})).unwrap();
    let lat = subpoint.get("latDeg").and_then(Value::as_f64).expect("lat");
    let lon = subpoint.get("lonDeg").and_then(Value::as_f64).expect("lon");
    engine.execute("object.create.facility", &json!({"body": "earth", "name": "GS", "lat": lat, "lon": lon, "height": 0.0})).unwrap();
}

#[test]
fn mission_pair_uses_actual_scenario_interval_and_saved_sampling_after_reload() {
    let mut engine = sample();
    facility_under_iss(&mut engine);
    let scenario = engine.scenario.as_mut().unwrap();
    scenario.start = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(30.0).unwrap()).unwrap();
    scenario.stop = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(90.0).unwrap()).unwrap();
    engine.execute("access.settings", &json!({"stepSeconds": 5.0, "toleranceSeconds": 0.01})).unwrap();
    let dir = temp_dir();
    let path = dir.join("offset.stkcraft");
    engine.execute("scenario.save", &json!({"path": path})).unwrap();
    let mut engine = Engine::new();
    engine.execute("scenario.load", &json!({"path": path})).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(engine.minutes, 0.5, "open at scenario start, not at epoch");
    let pair = json!({"from":"GS","to":"ISS (ZARYA)"});
    let access = engine.execute("access.compute", &pair).unwrap();
    assert_eq!(access["startMinutes"], 0.5);
    assert_eq!(access["stopMinutes"], 1.5);
    assert_eq!(access["stepSeconds"], 5.0);
    assert_eq!(access["toleranceSeconds"], 0.01);
    assert_eq!(access["windows"], json!([{"startMinutes":0.5,"endMinutes":1.5}]));
    let events = &access["stateContext"]["access"]["events"];
    for (edge, cause, at) in [("start", "analysisStart", 0.5), ("stop", "analysisStop", 1.5)] {
        let instant = engine.require_scenario().unwrap().time_at(at).unwrap();
        assert_eq!(
            events[0][edge],
            json!({
                "cause":cause,"lowerMinutes":at,"upperMinutes":at,"widthSeconds":0.0,"failedConditions":[],"constraintIndices":[],
                "tai":{"lower":instant,"estimate":instant,"upper":instant,"widthNs":"0","radiusNs":null}
            })
        );
    }
    let timing = &access["stateContext"]["access"]["timing"];
    assert_eq!(timing["clips"], 2);
    assert_eq!(timing["crossings"], 0);
    assert_eq!(timing["maxRadiusNs"], Value::Null);
    assert_eq!(timing["algorithmStatus"], "unproved");
    assert_eq!(timing["formulas"].as_array().unwrap().len(), 1);
    assert_eq!(timing["formulas"][0]["id"], "access.window.duration");
    assert_eq!(events[0]["duration"], json!({"estimateNs":"60000000000","minNs":"60000000000","maxNs":"60000000000"}));
    let report = engine.execute("report.generate", &json!({"kind":"access","from":"GS","to":"ISS (ZARYA)"})).unwrap();
    assert_eq!(report["rows"], json!([["0.500", "1.500", "1.000"]]));
    assert_eq!(report["stateContext"], access["stateContext"]);
    let orbit = engine.execute("report.generate", &json!({"kind":"orbit","target":"ISS (ZARYA)"})).unwrap();
    assert_eq!(orbit["rows"][0][0].as_str().unwrap().parse::<f64>().unwrap(), 0.5);
    let explicit = engine.execute("access.compute", &json!({"from":"GS","to":"ISS (ZARYA)","start":-1.0,"stop":0.0})).unwrap();
    assert_eq!(explicit["startMinutes"], -1.0);
    assert_eq!(explicit["stopMinutes"], 0.0);
}

#[test]
fn access_evidence_rejects_unserializable_tai_before_json_conversion() {
    let mut engine = sample();
    facility_under_iss(&mut engine);
    let row = engine.execute("access.compute", &json!({"from":"GS","to":"ISS (ZARYA)","startMinutes":0.5,"stopMinutes":1.5})).unwrap();
    let mut revision = engine.scene_revision().unwrap();
    let proof = intervals::evidence(&row, &revision).unwrap();
    assert_eq!(proof.events().len(), row["windows"].as_array().unwrap().len());
    // The solve covers only a subrange. Do not label it a full-scene track.
    assert!(!proof.matches_source(engine.require_scenario().unwrap(), "GS", "ISS (ZARYA)"));
    // Malformed responses exercise rejection only. Recomputing the digest
    // cannot turn a contradictory conditional duration into valid evidence.
    let mut bad = row.clone();
    let ctx = &mut bad["stateContext"];
    ctx["access"]["events"][0]["duration"]["minNs"] = json!("0");
    ctx["access"]["contextSha256"] = json!(access_digest(ctx).unwrap());
    assert!(intervals::evidence(&bad, &revision).is_none());
    // A self-consistent hash from an earlier projection or swapped axes
    // must not rebind an access track to today's model.
    for replacement in [None, Some(json!({"axes":["east","north","up"]}))] {
        let mut wrong = row.clone();
        let ctx = &mut wrong["stateContext"];
        let g = ctx["access"]["geometry"].as_object_mut().unwrap();
        g.remove("localHorizontal");
        if let Some(m) = replacement {
            g.insert("localHorizontal".into(), m);
        }
        ctx["access"]["contextSha256"] = json!(access_digest(ctx).unwrap());
        assert!(intervals::evidence(&wrong, &revision).is_none());
    }
    // A valid portable epoch need not admit every positive minute offset.
    revision.timeline[0] = Epoch::from_tai_nanoseconds(9_007_199_254_740_991_i128 * 1_000_000_000);
    assert!(intervals::evidence(&row, &revision).is_none());
}

#[test]
fn access_probe_accounting_rejects_rehashed_positive_counts_and_models() {
    use stkcraft_compute_api::timeline::evidence::checked_access_events;
    let mut e = sample();
    facility_under_iss(&mut e);
    let epoch = e.scene_revision().unwrap().timeline[0];
    let mut accepted = Vec::new();
    for mode in ["fixed", "adaptive"] {
        let q = json!({"from":"GS","to":"ISS (ZARYA)","startMinutes":0.,"stopMinutes":0.02,"searchMode":mode,
            "stepSeconds":1.2,"toleranceSeconds":0.01,
            "constraints":["los","los",{"type":"rangeRate","minKmS":0.},{"type":"rangeRate","maxKmS":0.}]});
        let row = e.execute("access.compute", &q).unwrap();
        let original = &row["stateContext"];
        let verify = |c: &Value| {
            let digest = c["access"]["contextSha256"].as_str().unwrap();
            checked_access_events(c, epoch, (0., 0.02), digest).is_some()
        };
        assert!(verify(original));
        let n = original["access"]["search"]["evaluations"].as_u64().unwrap();
        assert_eq!(original["access"]["geometry"]["lineOfSightTests"], 2 * n);
        assert_eq!(original["access"]["geometry"]["rangeRateFilterTests"], n);
        for (field, value) in [
            ("/search/evaluations", json!(1)),
            ("/search/algorithm", json!("other")),
            ("/search/evaluationLimit", json!(u64::MAX)),
            ("/search/subdivisions", json!(u64::MAX)),
            ("/search/refinements", json!(u64::MAX)),
            ("/search/maxProbeGapSeconds", json!(-1.)),
            ("/geometry/satelliteInverses", json!(n + 1)),
            ("/geometry/localElevationTests", json!(u64::MAX)),
            ("/geometry/coincidentProbes", json!(n + 1)),
            ("/geometry/rangeRateFilterTests", json!(2 * n)),
            ("/rangeRatePositive", json!("approaching")),
            ("/geometry/lineOfSightTests", json!(n)),
            ("/geometry/lineOfSight/tangent", json!("blocked")),
            ("/geometry/lineOfSight/allowanceKm", json!(1.)),
            ("/stepSeconds", json!(1e-12)),
            ("/from/elevationMaskDeg", Value::Null),
        ] {
            let mut changed = original.clone();
            *changed["access"].pointer_mut(field).unwrap() = value;
            changed["access"]["contextSha256"] = json!(access_digest(&changed).unwrap());
            if verify(&changed) {
                accepted.push((mode, field));
            }
        }
    }
    assert!(accepted.is_empty(), "{accepted:?}");
}

#[test]
fn access_probe_accounting_handles_tracking_nadir_and_coincident_stations() {
    use stkcraft_compute_api::timeline::evidence::checked_probe_usage;
    let mut e = sample();
    facility_under_iss(&mut e);
    e.execute(
        "object.create.sensor",
        &json!({"name":"Track","parent":"GS","boresight":"tracking",
        "target":"ISS (ZARYA)","fovType":"cone","halfAngleDeg":30.}),
    )
    .unwrap();
    e.execute(
        "object.create.sensor",
        &json!({"name":"Down","parent":"ISS (ZARYA)","boresight":"nadirEci",
        "fovType":"rect","halfWidthDeg":20.,"halfHeightDeg":10.}),
    )
    .unwrap();
    for (to, same) in [("GS", true), ("Down", false)] {
        let solve = e
            .execute(
                "access.compute",
                &json!({"from":"Track","to":to,"startMinutes":0.,"stopMinutes":0.02,
            "stepSeconds":1.2,"toleranceSeconds":0.001,"constraints":["los","los"]}),
            )
            .unwrap();
        let ctx = &solve["stateContext"];
        let n = ctx["access"]["search"]["evaluations"].as_u64().unwrap();
        let g = checked_probe_usage(ctx, (0., 0.02)).unwrap();
        assert_eq!(g.degenerate, if same { n } else { 0 });
        assert_eq!(g.satellite_inverses, if same { n } else { 2 * n });
        assert_eq!(g.line_of_sight, 2 * (n - g.degenerate));
        assert_eq!((g.conic, g.rectangular, g.nadir), if same { (0, 0, 0) } else { (n, n, n) });
        for name in ["nadirEvaluations", "conicTests", "rectangularTests"] {
            let mut wrong = ctx.clone();
            wrong["access"]["geometry"][name] = json!(n + 1);
            assert!(checked_probe_usage(&wrong, (0., 0.02)).is_none());
        }
    }
}

#[test]
fn access_probe_accounting_shares_velocity_axis_between_repeated_explicit_apertures() {
    use stkcraft_compute_api::timeline::evidence::checked_probe_usage;
    let mut e = sample();
    facility_under_iss(&mut e);
    let cone = json!({"type":"cone","halfAngleDeg":30.});
    let rect = json!({"type":"rect","halfWidthDeg":20.,"halfHeightDeg":15.});
    let solve = e
        .execute(
            "access.compute",
            &json!({"from":"ISS (ZARYA)","to":"GS","startMinutes":0.,"stopMinutes":0.02,
        "constraints":[cone,rect,cone]}),
        )
        .unwrap();
    let ctx = &solve["stateContext"];
    let n = ctx["access"]["search"]["evaluations"].as_u64().unwrap();
    let g = checked_probe_usage(ctx, (0., 0.02)).unwrap();
    assert_eq!((g.conic, g.rectangular), (2 * n, n));
    for count in [2 * n - 1, 2 * n - 2, u64::MAX] {
        let mut wrong = ctx.clone();
        wrong["access"]["geometry"]["conicTests"] = json!(count);
        assert!(checked_probe_usage(&wrong, (0., 0.02)).is_none());
    }
}

#[test]
fn access_probe_accounting_records_model_and_failure_without_names() {
    use std::sync::{Arc, Mutex};
    use stkcraft_compute_api::timeline::evidence::checked_probe_usage;
    let mut e = sample();
    facility_under_iss(&mut e);
    // A tiny excess over one grid step rounds to the same portable stop.
    let stop = (1.0 + 1e-10) / 60.;
    let row = e
        .execute(
            "access.compute",
            &json!({"from":"GS","to":"ISS (ZARYA)","startMinutes":0.,
        "stopMinutes":stop,"stepSeconds":1.,"toleranceSeconds":0.01,"constraints":["los"],"searchMode":"fixed"}),
        )
        .unwrap();
    let mut ctx = row["stateContext"].clone();
    assert_eq!(ctx["access"]["search"]["evaluations"], 2);
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            if fields["function"].as_str().is_some_and(|s| s.starts_with("compute_api::probes::") || s.starts_with("modules::access::")) {
                self.0.lock().unwrap().push(fields);
            }
        }
    }
    let sink = Arc::new(Capture::default());
    let _trace = stkcraft_trace::install(sink.clone());
    assert!(checked_probe_usage(&ctx, (0., stop)).is_some());
    assert!(checked_probe_usage(&ctx, (0., f64::NAN)).is_none());
    ctx["access"]["search"]["maxProbeGapSeconds"] = json!(100.);
    assert!(checked_probe_usage(&ctx, (0., stop)).is_none());
    ctx["access"]["search"]["maxProbeGapSeconds"] = json!(1.);
    ctx["sources"][0]["kind"] = json!("PRIVATE-SOURCE-TEXT");
    assert!(checked_probe_usage(&ctx, (0., stop)).is_none());
    let rows = sink.0.lock().unwrap();
    for function in [
        "compute_api::probes::budget",
        "compute_api::probes::endpoint",
        "compute_api::probes::checked_probe_usage",
        "modules::access::grid_intervals",
    ] {
        for failure in [false, true] {
            assert!(rows.iter().any(|v| v["function"] == function && v["error"] == failure), "{function} {failure}");
        }
    }
    assert!(rows.iter().any(|v| v["function"] == "modules::access::line_of_sight_contract" && v["output"]["datum"] == "WGS84"));
    assert!(rows.iter().any(|v| v["function"] == "modules::access::SearchMode::identity" && v["output"]["mode"] == "fixed"));
    let trace = serde_json::to_string(&*rows).unwrap();
    assert!(!trace.contains("PRIVATE-SOURCE-TEXT") && !trace.contains("ZARYA"));
}

#[test]
fn access_replay_requires_the_exact_probed_formulas_after_rehash() {
    let mut e = sample();
    facility_under_iss(&mut e);
    e.execute(
        "object.create.sensor",
        &json!({"name":"View","parent":"GS","fovType":"cone","boresight":"fixed","azDeg":0.,"elDeg":90.,"halfAngleDeg":45.}),
    )
    .unwrap();
    let q = json!({"from":"View","to":"ISS (ZARYA)","startMinutes":0.,"stopMinutes":0.02,"constraints":["los"]});
    let solved = e.execute("access.compute", &q).unwrap();
    let revision = e.scene_revision().unwrap();
    let g = &solved["stateContext"]["access"]["geometry"];
    assert!(g["conicTests"].as_u64().unwrap() > 0);
    assert!(g["formulas"].as_array().unwrap().iter().any(|r| r["id"] == "sensor.fov.conic"));
    assert!(intervals::evidence(&solved, &revision).is_some());
    assert_eq!(g["coneModel"], stkcraft_modules::cone_contract());
    assert_eq!(g["coneModel"]["certified"], false);
    assert_eq!(g["coneModel"]["call"], "separation.unit_direction");
    assert_eq!(g["coneModel"]["angle"], "atan2");
    assert_eq!(g["coneModel"], e.execute("knowledge.status", &Value::Null).unwrap()["modules"]["geometry"]["coneModel"]);
    assert!(crate::commands::geometry_comments(&solved["stateContext"]).contains("# coneModel=unit-atan2-inclusive-v1 "));
    let mut plain_q = q.clone();
    plain_q["from"] = json!("GS");
    let mut plain = e.execute("access.compute", &plain_q).unwrap();
    assert!(plain.pointer("/stateContext/access/geometry/coneModel").is_none());
    assert!(intervals::evidence(&plain, &revision).is_some());
    let ctx = &mut plain["stateContext"];
    ctx["access"]["geometry"]["coneModel"] = g["coneModel"].clone();
    ctx["access"]["contextSha256"] = json!(access_digest(ctx).unwrap());
    assert!(intervals::evidence(&plain, &revision).is_none());
    for case in 0..12 {
        let mut wrong = solved.clone();
        let ctx = &mut wrong["stateContext"];
        let geo = &mut ctx["access"]["geometry"];
        let refs = geo["formulas"].as_array_mut().unwrap();
        match case {
            0 => geo["conicTests"] = json!(0),
            1 => refs.retain(|r| r["id"] != "sensor.fov.conic"),
            2 => refs.push(refs[0].clone()),
            3 => refs[0]["inputsSha256"] = json!("0".repeat(64)),
            4 => refs.reverse(),
            5 => refs[0] = formula_reference("sensor.fov.rectangular"),
            6 => geo["lineOfSightTests"] = json!(-1),
            7 => geo["coincidentProbes"] = Value::Null,
            8 => geo["algorithmStatus"] = json!("proved"),
            9 => geo["scope"] = json!("allGeometry"),
            10 => {
                geo.as_object_mut().unwrap().remove("coneModel");
            }
            _ => geo["coneModel"]["angle"] = json!("acos"),
        }
        ctx["access"]["contextSha256"] = json!(access_digest(ctx).unwrap());
        assert!(intervals::evidence(&wrong, &revision).is_none(), "case {case}");
    }
}

#[test]
fn access_geometry_evidence_distinguishes_probe_filters_rates_and_empty_reports() {
    let mut e = sample();
    facility_under_iss(&mut e);
    let mut q = json!({"from":"GS","to":"ISS (ZARYA)","searchMode":"fixed","constraints":["los","los"],
        "startMinutes":0.,"stopMinutes":0.02,"stepSeconds":1.2,"toleranceSeconds":0.01});
    let fixed = e.execute("access.compute", &q).unwrap();
    let a = &fixed["stateContext"]["access"];
    let ids = |v: &Value| {
        let proofs = stkcraft_mathlib::evidence::records().unwrap();
        v["formulas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let id = row["id"].as_str().unwrap();
                assert_eq!(row["inputsSha256"], proofs.iter().find(|p| p.formula_id == id).unwrap().inputs_sha256);
                id.to_owned()
            })
            .collect::<Vec<_>>()
    };
    let g = &a["geometry"];
    let model = stkcraft_modules::horizontal::contract();
    assert_eq!(g["localHorizontal"], model);
    assert_eq!(g["algorithmStatus"], "unproved");
    assert_eq!(a["search"]["completeness"], "unverified");
    let n = a["search"]["evaluations"].as_u64().unwrap();
    assert_eq!(g["lineOfSightTests"], 2 * n);
    assert_eq!(g["stationRateTests"], 0);
    assert_eq!(g["rangeRateFilterTests"], 0);
    assert_eq!(ids(g), ["frames.geodetic.inverse", "access.aer.localHorizontal", "access.visibility.lineOfSight"]);
    assert_eq!(a["events"][0]["start"]["widthSeconds"], 0.);
    q["searchMode"] = json!("adaptive");
    q["constraints"] = json!([]);
    let solve = e.execute("access.compute", &q).unwrap();
    let b = &solve["stateContext"]["access"];
    assert_eq!(b["geometry"]["stationRateTests"], b["search"]["evaluations"]);
    assert_eq!(b["geometry"]["rangeRateFilterTests"], 0);
    assert_eq!(ids(&b["geometry"]), ["frames.geodetic.inverse", "access.aer.localHorizontal", "access.aer.localRates", "access.range.rate"]);
    q["constraints"] = json!([{"type":"rangeRate","minKmS":0.},{"type":"rangeRate","maxKmS":0.}]);
    let filtered = e.execute("access.compute", &q).unwrap();
    let c = &filtered["stateContext"]["access"];
    assert_eq!(c["geometry"]["rangeRateFilterTests"], c["search"]["evaluations"]);
    // The digest binds the formula evidence, even when no geometry output is displayed.
    let mut stale = solve["stateContext"].clone();
    let info = stale["access"].as_object_mut().unwrap();
    for key in ["geometry", "events", "contextSha256"] {
        info.remove(key);
    }
    let old = format!("{:x}", Sha256::digest(serde_json::to_vec(&stale).unwrap()));
    let bad = json!({"kind":"access","from":"GS","to":"ISS (ZARYA)","fromMinutes":0.,"toMinutes":0.02,
        "stepSeconds":1.2,"toleranceSeconds":0.01,"expectedContextSha256":old});
    assert!(matches!(e.execute("report.preview", &bad), Err(EngineError::StaleAnalysis)));
    let mut report = json!({"kind":"aer","from":"GS","to":"ISS (ZARYA)","fromMinutes":0.,"toMinutes":0.02,
        "stepSeconds":1.2,"toleranceSeconds":0.01,"sampleSeconds":1.,"format":"csv","expectedContextSha256":b["contextSha256"]});
    for series in [None, Some("rates"), Some("summary")] {
        if let Some(s) = series {
            report["series"] = json!(s);
        }
        let r = e.execute("report.preview", &report).unwrap();
        assert_eq!(r["stateContext"]["access"], *b);
        let a = &r["stateContext"]["aer"]["geometry"];
        assert_eq!(a["localHorizontal"], model);
        assert_eq!(ids(a), ["access.aer.localHorizontal", "access.aer.localRates", "access.range.rate"]);
        let content = r["content"].as_str().unwrap();
        assert!(content.contains("# formula=access.range.rate "));
        assert!(content.contains(&format!(
            "# localHorizontal={} packageSha256={} phase=aer",
            stkcraft_modules::horizontal::MODEL,
            stkcraft_modules::releases::GEOMETRY_SHA256
        )));
        assert!(content.contains("startRadiusNs=clip"));
        assert!(content.contains("access.window.duration"));
        assert!(!content.contains("access.event.bracket"));
    }
    report.as_object_mut().unwrap().remove("expectedContextSha256");
    report["constraints"] = json!([{"type":"range","minKm":0.,"maxKm":0.}]);
    let empty = e.execute("report.preview", &report).unwrap();
    assert_eq!(empty["count"], 0);
    let timing = &empty["stateContext"]["access"]["timing"];
    assert_eq!(timing["clips"], 0);
    assert_eq!(timing["algorithmStatus"], "notEvaluated");
    assert_eq!(timing["formulas"], json!([]));
    assert!(ids(&empty["stateContext"]["aer"]["geometry"]).is_empty());
    assert!(empty["stateContext"]["aer"]["geometry"].get("localHorizontal").is_none());
    assert!(empty["stateContext"]["access"]["geometry"]["stationRateTests"].as_u64().unwrap() > 0);
}

#[test]
fn access_events_share_brackets_and_search_evidence_across_commands() {
    let mut engine = sample();
    facility_under_iss(&mut engine);
    let dir = temp_dir();
    let chart = dir.join("pass.svg");
    // The station sees the satellite overhead at t=0. Both elevation limits
    // are active together, including the highest supported constraint bit.
    let mut constraints = vec![json!("los"); 62];
    constraints.extend(vec![json!({"type":"minElevation","value":45}); 2]);
    let pair = json!({"from":"GS","to":"ISS (ZARYA)","stepSeconds":120,"toleranceSeconds":0.05,"constraints":constraints});
    let mut query = pair.clone();
    query["startMinutes"] = json!(-10);
    query["stopMinutes"] = json!(10);
    let default = engine.execute("access.compute", &query).unwrap();
    for mode in ["adaptive", "fixed"] {
        query["searchMode"] = json!(mode);
        let computed = engine.execute("access.compute", &query).unwrap();
        if mode == "adaptive" {
            assert_eq!(default, computed);
        }
        assert_eq!(computed["count"], 1);
        let context = &computed["stateContext"];
        let search = &context["access"]["search"];
        assert_eq!(search["mode"], mode);
        if mode == "adaptive" {
            assert_eq!(search["algorithm"], "access-v2");
            assert!(search["elevationSubdivisions"].as_u64().unwrap() <= search["subdivisions"].as_u64().unwrap());
        } else {
            assert_eq!(search["algorithm"], "access-v1");
            assert!(search.get("elevationSubdivisions").is_none());
        }
        assert_eq!(search["evaluationLimit"], stkcraft_access::MAX_SAMPLES);
        let subdivisions = search["subdivisions"].as_u64().unwrap();
        let refinements = search["refinements"].as_u64().unwrap();
        assert!(refinements > 0);
        assert_eq!(search["evaluations"], 11 + subdivisions + refinements);
        assert_eq!(subdivisions > 0, mode == "adaptive");
        assert!(search["maxProbeGapSeconds"].as_f64().unwrap() <= if mode == "adaptive" { 60.0 } else { 120.0 });
        let events = context["access"]["events"].as_array().unwrap();
        assert_eq!(events.len(), 1);
        let timing = &context["access"]["timing"];
        assert_eq!(timing["algorithm"], BRACKET_MODEL);
        assert_eq!(timing["crossings"], 2);
        assert_eq!(timing["clips"], 0);
        assert_eq!(timing["algorithmStatus"], "unproved");
        for (i, id) in ["access.event.bracket", "access.window.duration"].into_iter().enumerate() {
            assert_eq!(timing["formulas"][i]["id"], id);
            let proof = stkcraft_mathlib::evidence::records().unwrap().into_iter().find(|p| p.formula_id == id).unwrap();
            assert_eq!(timing["formulas"][i]["inputsSha256"], proof.inputs_sha256);
        }
        assert_eq!(context["access"]["contextSha256"], access_digest(context).unwrap());
        let mut peak = 0;
        for (edge, field) in [("start", "startMinutes"), ("stop", "endMinutes")] {
            let boundary = &events[0][edge];
            assert_eq!(boundary["cause"], "constraints");
            assert_eq!(boundary["constraintIndices"], json!([62, 63]));
            assert_eq!(boundary["failedConditions"], json!([]));
            let a = boundary["lowerMinutes"].as_f64().unwrap();
            let b = boundary["upperMinutes"].as_f64().unwrap();
            assert!(a < b && (b - a) * 60.0 <= 0.05);
            assert_eq!(boundary["widthSeconds"], (b - a) * 60.0);
            assert_eq!(computed["windows"][0][field], a.midpoint(b));
            let [lo, mid, hi] = [a, a.midpoint(b), b].map(|m| engine.require_scenario().unwrap().time_at(m).unwrap());
            let [l, m, h] = [lo, mid, hi].map(|t| t.tai_nanoseconds());
            let radius = (h - m).max(m - l);
            peak = peak.max(radius);
            assert_eq!(boundary["tai"], json!({"lower":lo,"estimate":mid,"upper":hi,"widthNs":(h-l).to_string(),"radiusNs":radius.to_string()}));
        }
        assert_eq!(timing["maxRadiusNs"], peak.to_string());
        let mut params = pair.clone();
        params["searchMode"] = json!(mode);
        params["kind"] = json!("access");
        params["fromMinutes"] = json!(-10);
        params["toMinutes"] = json!(10);
        let report = engine.execute("report.generate", &params).unwrap();
        assert_eq!(report["stateContext"], *context);
        for (column, field) in ["startMinutes", "endMinutes"].into_iter().enumerate() {
            assert_eq!(report["rows"][0][column].as_str().unwrap().parse::<f64>().unwrap(), computed["windows"][0][field]);
        }
        for kind in ["access", "aer"] {
            let mut preview = params.clone();
            preview["kind"] = json!(kind);
            preview["format"] = json!("csv");
            if kind == "aer" {
                preview["sampleSeconds"] = json!(5.);
            }
            let r = engine.execute("report.preview", &preview).unwrap();
            assert_eq!(r["stateContext"]["access"], context["access"]);
            let content = r["content"].as_str().unwrap();
            assert!(content.contains("# formula=access.event.bracket "));
            assert!(content.contains(&format!("startRadiusNs={}", events[0]["start"]["tai"]["radiusNs"].as_str().unwrap())));
            assert!(content.contains(&format!("maxNs={}", events[0]["duration"]["maxNs"].as_str().unwrap())));
        }
        params["path"] = json!(chart);
        params["format"] = json!("svg");
        assert_eq!(engine.execute("report.chart", &params).unwrap()["stateContext"], *context);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn access_events_distinguish_station_mask_at_either_end() {
    let mut engine = sample();
    facility_under_iss(&mut engine);
    engine.execute("facility.set", &json!({"name":"GS","elevationMaskDeg":45})).unwrap();
    for (from, to, condition) in [("GS", "ISS (ZARYA)", "fromMask"), ("ISS (ZARYA)", "GS", "toMask")] {
        let out = engine.execute("access.compute", &json!({"from":from,"to":to,"startMinutes":-10,"stopMinutes":10})).unwrap();
        let event = &out["stateContext"]["access"]["events"][0];
        for edge in ["start", "stop"] {
            assert_eq!(event[edge]["failedConditions"], json!([condition]));
            assert_eq!(event[edge]["constraintIndices"], json!([]));
        }
    }
}

/// Historical 25544 TLE and zero EOP, not measured pass times. Independent
/// sgp4 2.25 / ERFA GMST82 / Brent roots in seconds from 2026-11-08 UTC.
/// See docs/superpowers/plans/2026-12-21-mission-foundations.md for the protocol.
#[test]
fn access_events_recover_two_goldstone_passes_between_fixed_samples() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    for (start, rise_s, set_s) in [(1950, 117_156.448_219, 117_298.172_216), (6225, 373_523.898_305, 373_781.890_847)] {
        let mut params = json!({"from":"Goldstone","to":"ISS (ZARYA)","stepSeconds":300,"toleranceSeconds":0.05,
            "startMinutes":start,"stopMinutes":start+5,"constraints":[{"type":"minElevation","minElevationDeg":10}]});
        let out = engine.execute("access.compute", &params).unwrap();
        assert_eq!(out["count"], 1);
        assert_eq!(out["eopSource"], "zero_default");
        assert_eq!(out["stateContext"]["sources"][1]["contentSha256"], "ef579772fb7658cdbdb5a421eb549ebbc715c3872043433ada2b5879c9901220");
        for (edge, key, expected_s) in [("start", "startMinutes", rise_s), ("stop", "endMinutes", set_s)] {
            let seconds = out["windows"][0][key].as_f64().unwrap() * 60.0;
            let event = &out["stateContext"]["access"]["events"][0][edge];
            assert_eq!(event["constraintIndices"], json!([0]));
            assert!((seconds - expected_s).abs() <= 0.05, "{edge}: {seconds} vs {expected_s}");
        }
        params["searchMode"] = json!("fixed");
        assert_eq!(engine.execute("access.compute", &params).unwrap()["count"], 0);
    }
}

#[test]
fn access_events_refuse_invalid_or_unused_modes_before_writing() {
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    let dir = temp_dir();
    let path = dir.join("preserve.txt");
    std::fs::write(&path, "keep").unwrap();
    for mode in [json!("Fixed"), json!(""), json!(null), json!(true), json!({"adaptive":null})] {
        let pair = json!({"from":"Goldstone","to":"ISS (ZARYA)","searchMode":mode,"stopMinutes":1});
        assert!(engine.execute("access.compute", &pair).unwrap_err().to_string().contains("searchMode"));
    }
    for (command, format) in [("report.generate", "txt"), ("report.chart", "svg")] {
        for mut params in [
            json!({"kind":"access","windows":[{"start":0,"end":1}],"searchMode":"fixed"}),
            json!({"kind":"orbit","target":"ISS (ZARYA)","searchMode":"adaptive"}),
            json!({"kind":"object","searchMode":"fixed"}),
            json!({"kind":"access","from":"Goldstone","to":"ISS (ZARYA)","searchMode":"unknown"}),
        ] {
            params["format"] = json!(format);
            params["path"] = json!(path);
            assert!(engine.execute(command, &params).unwrap_err().to_string().contains("searchMode"));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep");
        }
        let oversized = json!({"kind":"access","from":"Goldstone","to":"ISS (ZARYA)","fromMinutes":0,"toMinutes":1_000_001,
            "searchMode":"adaptive","stepSeconds":60,"path":path,"format":format});
        assert!(matches!(engine.execute(command, &oversized), Err(EngineError::Access(stkcraft_access::AccessError::TooManySamples))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep");
        let supplied = json!({"kind":"access","windows":[{"start":0,"end":1}],"format":format,"path":path});
        let out = engine.execute(command, &supplied).unwrap();
        assert_eq!(out["stateContext"], json!({"kind":"suppliedWindows","provenance":"unverified"}));
        assert_eq!(out["eopSource"], "unverified");
        std::fs::write(&path, "keep").unwrap();
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mission_pair_report_preserves_fine_boundaries_and_rejects_bad_windows() {
    let mut engine = sample();
    let report = engine.execute("report.generate", &json!({"kind":"access","windows":[{"startMinutes":1.00001,"endMinutes":1.00002}]})).unwrap();
    for (cell, expected) in report["rows"][0].as_array().unwrap().iter().zip([1.00001, 1.00002, 0.00001]) {
        assert!((cell.as_str().unwrap().parse::<f64>().unwrap() - expected).abs() < 1e-12);
    }
    for windows in [json!([{"start":-1e308,"end":1e308}]), json!([{"start":1,"end":3},{"start":2,"end":4}])] {
        assert!(engine.execute("report.generate", &json!({"kind":"access","windows":windows})).is_err());
    }
}

#[test]
fn inventory_chart_never_replaces_output_with_placeholder_axes() {
    let mut engine = sample();
    let dir = temp_dir();
    for format in ["svg", "png"] {
        let chart = dir.join(format!("inventory.{format}"));
        std::fs::write(&chart, "keep").unwrap();
        let error = engine.execute("report.chart", &json!({"kind":"object","format":format,"path":chart})).unwrap_err();
        assert!(error.to_string().contains("inventory"));
        assert_eq!(std::fs::read_to_string(&chart).unwrap(), "keep");
    }
    for format in ["txt", "csv"] {
        let response = engine.execute("report.generate", &json!({"kind":"object","format":format})).unwrap();
        assert!(response["count"].as_u64().unwrap() > 0);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mission_pair_budget_and_debug_contracts_are_enforced() {
    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let mut engine = sample();
    facility_under_iss(&mut engine);
    let good = json!({"from":"GS","to":"ISS (ZARYA)","stopMinutes":0.02,"constraints":["los"]});
    let request = access_request(engine.require_scenario().unwrap(), &good, 0.0, 0.02).unwrap();
    let sink = std::sync::Arc::new(Capture::default());
    let _trace = stkcraft_trace::install(sink.clone());
    let bad = json!({"from":"SECRET-GS","to":"ISS (ZARYA)","constraints":vec!["los";65]});
    assert!(engine.execute("access.compute", &good).is_ok());
    assert!(engine.execute("access.compute", &bad).unwrap_err().to_string().contains("64"));
    assert!(engine.execute("access.compute", &json!({"from":"GS","to":"ISS (ZARYA)","searchMode":"SECRET-MODE"})).is_err());
    let mismatched = AccessSolution {
        geometry: Default::default(),
        mode: SearchMode::Fixed,
        windows: vec![AccessWindow { start_minutes: 0.0, stop_minutes: 0.02 }],
        events: vec![],
        evaluations: 2,
        subdivisions: 0,
        elevation_subdivisions: 0,
        refinements: 0,
        max_probe_gap_s: 1.2,
    };
    let scene = engine.require_scenario().unwrap();
    let initial = state_context(
        &engine,
        Frame::Ecef,
        &scene.state_identity("GS", 0.).unwrap(),
        Some(&scene.state_identity("ISS (ZARYA)", 0.).unwrap()),
        scene.time_at(0.02).unwrap(),
    )
    .unwrap();
    assert!(geometry_references(&[("missing", true)]).is_err());
    assert!(geometry_references(&[("access.aer.localHorizontal", true)]).is_ok());
    use stkcraft_compute_api::timeline::evidence;
    assert!(evidence::probe_formulas(&Value::Null).is_none());
    assert!(evidence::timing_metadata(0, 1, Some(1)).is_none());
    assert!(evidence::timing_metadata(1, 1, None).is_none());
    assert!(evidence::timing_metadata(1, 0, Some(0)).is_none());
    assert!(evidence::timing_metadata(usize::MAX, 0, None).is_none());
    assert!(evidence::formula_reference("SECRET-FORMULA").is_none());
    let cone = stkcraft_modules::cone_contract();
    assert_eq!(evidence::timing_metadata(0, 0, None).unwrap()["algorithmStatus"], "notEvaluated");
    let partial = evidence::timing_metadata(1, 1, Some(10)).unwrap();
    assert_eq!(partial["clips"], 1);
    assert_eq!(partial["maxRadiusNs"], "10");
    assert_eq!(partial["formulas"][0]["id"], "access.event.bracket");
    assert_eq!(access_digest(&Value::Null), None);
    let mut nested = Value::Null;
    for _ in 0..25 {
        nested = Value::Array(vec![nested]);
    }
    assert_eq!(access_digest(&json!({"access":{},"nested":nested})), None);
    assert!(access_context(&engine, &request, &mismatched, initial.clone()).is_err());
    let mut wrong_clip = mismatched.clone();
    let clip = |t| stkcraft_access::EventBoundary { lower_minutes: t, upper_minutes: t, rejected: None };
    wrong_clip.events.push(stkcraft_access::WindowEvents { start: clip(0.01), stop: clip(0.02) });
    assert!(access_context(&engine, &request, &wrong_clip, initial).is_err());
    let empty = AccessSolution { windows: Vec::new(), ..mismatched };
    assert!(access_context(&engine, &request, &empty, Value::Null).is_err());
    let orbit = report_request(&engine, &json!({"kind":"orbit","target":"ISS (ZARYA)"})).unwrap();
    assert!(report_context(&engine, None, &orbit, 0, None).is_err());
    let supplied = engine.execute("report.generate", &json!({"kind":"access","windows":[]})).unwrap();
    assert!(!supplied["content"].as_str().unwrap().contains("# formula="));
    let recompute = json!({"kind":"access","from":"GS","to":"ISS (ZARYA)","toMinutes":0.02,"searchMode":"fixed"});
    assert!(engine.execute("report.generate", &recompute).is_ok());
    let dir = temp_dir();
    let chart = dir.join("no-overwrite.svg");
    std::fs::write(&chart, "keep").unwrap();
    assert!(engine.execute("report.chart", &json!({"kind":"access","format":"svg","path":chart,"windows":[]})).is_err());
    assert_eq!(std::fs::read_to_string(&chart).unwrap(), "keep");
    assert!(engine.execute("report.chart", &json!({"kind":"access","format":"svg","path":chart,"windows":[{"start":0,"end":1}]})).is_ok());
    let mut chart_request = recompute;
    chart_request["path"] = json!(chart);
    chart_request["format"] = json!("svg");
    assert!(engine.execute("report.chart", &chart_request).is_ok());
    std::fs::remove_dir_all(dir).unwrap();
    assert!(
        engine
            .execute("report.generate", &json!({"kind":"access","windows":vec![Value::Null;MAX_REPORT_ROWS+1]}))
            .unwrap_err()
            .to_string()
            .contains("row")
    );
    assert!(engine.execute("report.generate", &json!({"kind":"bad"})).is_err());
    assert!(engine.execute("report.generate", &json!({"kind":"access","windows":[{"start":2,"end":2}]})).is_err());
    let invalid = engine.scenario.as_mut().unwrap();
    invalid.start = Epoch::from_tai_nanoseconds(i128::MIN);
    invalid.epoch = Epoch::from_tai_nanoseconds(1);
    assert!(invalid.analysis_minutes().is_err());
    let records = sink.0.lock().unwrap();
    for function in ["compute_api::evidence::formula_reference", "compute_api::evidence::probe_formulas", "compute_api::evidence::timing_metadata"] {
        for failed in [false, true] {
            assert!(records.iter().any(|r| r["function"] == function && r["error"] == failed), "{function} error={failed}");
        }
    }
    assert!(!serde_json::to_string(&*records).unwrap().contains("SECRET-FORMULA"));
    assert!(records.iter().any(|v| v["function"] == "modules::cone_contract" && v["error"] == false && v["output"] == cone));
    for name in [
        "engine::cmd_access_compute",
        "engine::access_constraints",
        "engine::access_request",
        "engine::access_run",
        "engine::access_context",
        "engine::geometry_references",
        "compute_api::timeline::access_digest",
        "engine::cmd_report_generate",
        "engine::cmd_report_chart",
        "engine::report_request",
        "engine::report_windows",
        "engine::report_context",
        "scenario::Scenario::analysis_minutes",
        "report::access_report",
        "engine::access_product::generate",
        "report::access::Table::chart",
    ] {
        assert!(records.iter().any(|r| r["function"] == name && r["error"].is_string()), "{name} error");
        assert!(records.iter().any(|r| r["function"] == name && r["error"].is_null()), "{name} success");
    }
    for name in ["engine::geometry_comments", "report::access::Table::rows", "report::access::Table::intervals", "report::access::Table::report"] {
        assert!(records.iter().any(|r| r["function"] == name && r["output"].is_object()), "{name}");
    }
    for function in ["engine::access_request", "access::solve_access_with_resolver"] {
        let completed = records.iter().filter(|r| r["function"] == function && r["error"].is_null()).count();
        assert_eq!(completed, 3, "one {function} per computed command, none for supplied windows");
    }
    for function in ["engine::cmd_report_generate", "engine::cmd_report_chart", "engine::report_context", "engine::access_context"] {
        assert!(records.iter().any(|r| r["function"] == function && r["output"]["mode"] == "fixed"), "{function}");
    }
    assert!(
        records.iter().any(|r| r["function"] == "engine::event_boundary" && r["output"]["cause"] == "analysisStart" && r["output"]["width_s"] == 0.0)
    );
    assert!(records.iter().any(|r| r["function"] == "access::los_clear" && r["output"]["clear"] == true));
    assert!(
        records.iter().all(|r| !r.to_string().contains("SECRET-") && !r.to_string().contains("ZARYA") && !r.to_string().contains("no-overwrite"))
    );
}

#[test]
fn access_settings_read_modify_and_validate() {
    let mut engine = sample();
    let defaults = engine.execute("access.settings", &Value::Null).unwrap();
    assert_eq!(defaults.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
    assert_eq!(defaults.get("toleranceSeconds").and_then(Value::as_f64), Some(1.0));
    let changed = engine.execute("access.settings", &json!({"stepSeconds": 10.0, "toleranceSeconds": 0.5})).unwrap();
    assert_eq!(changed.get("stepSeconds").and_then(Value::as_f64), Some(10.0));
    assert_eq!(changed.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
    assert!(engine.execute("access.settings", &json!({"stepSeconds": 0.0})).is_err());
    assert!(engine.execute("access.settings", &json!({"stepSeconds": 60.0, "toleranceSeconds": 61.0})).is_err());
    engine.execute("edit.undo", &Value::Null).unwrap();
    let after = engine.execute("access.settings", &Value::Null).unwrap();
    assert_eq!(after.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
}

#[test]
fn access_compute_finds_window_and_is_deterministic() {
    let mut engine = sample();
    facility_under_iss(&mut engine);
    let request = json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -2.0, "stopMinutes": 2.0, "constraints": [{"type": "minElevation", "minElevationDeg": 5.0}]});
    let first = engine.execute("access.compute", &request).unwrap();
    let second = engine.execute("access.compute", &request).unwrap();
    assert_eq!(first, second);
    assert!(first.get("count").and_then(Value::as_u64).unwrap_or(0) > 0);
    let windows = first.get("windows").and_then(Value::as_array).expect("windows");
    assert!(!windows.is_empty());
    assert!(windows[0].get("startMinutes").and_then(Value::as_f64).is_some());
    assert!(windows[0].get("endMinutes").and_then(Value::as_f64).is_some());
}

#[test]
fn access_compute_empty_window_and_constraint_variants() {
    let mut engine = sample();
    facility_under_iss(&mut engine);
    let empty = engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -2.0, "stopMinutes": 2.0, "constraints": [{"type": "range", "minKm": 0.0, "maxKm": 0.001}]})).unwrap();
    assert_eq!(empty.get("count").and_then(Value::as_u64), Some(0));
    assert_eq!(empty["stateContext"]["access"]["events"], json!([]));
    let variants = json!([
        {"type": "los"},
        {"type": "cone", "halfAngleDeg": 180.0},
        {"type": "rect", "halfWidthDeg": 180.0, "halfHeightDeg": 180.0},
        {"type": "tracking"},
        {"type": "range", "minKm": 0.0, "maxKm": 100000.0},
        {"type": "minElevation", "minElevationDeg": -90.0}
    ]);
    assert!(
        engine
            .execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -1.0, "stopMinutes": 1.0, "constraints": variants}))
            .is_ok()
    );
    assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "GS", "startMinutes": -1.0, "stopMinutes": 1.0})).is_err());
    assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "NOPE", "startMinutes": -1.0, "stopMinutes": 1.0})).is_err());
    assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "constraints": [{"type": "unknown"}]})).is_err());
    assert!(
        engine
            .execute(
                "access.compute",
                &json!({"from": "GS", "to": "ISS (ZARYA)", "constraints": [{"type": "minElevation", "minElevationDeg": 91.0}]})
            )
            .is_err()
    );
    assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": 2.0, "stopMinutes": 1.0})).is_err());
}

#[test]
fn unloaded_scenario_access_is_an_error() {
    let mut engine = Engine::new();
    assert!(engine.execute("access.settings", &Value::Null).is_err());
    assert!(engine.execute("access.compute", &json!({"from": "A", "to": "B"})).is_err());
}

#[test]
fn v5_file_is_rejected() {
    let dir = temp_dir();
    let path = dir.join("v6.stkcraft");
    let v5_path = dir.join("v5.stkcraft");
    let mut engine = sample();
    engine.execute("access.settings", &json!({"stepSeconds": 15.0, "toleranceSeconds": 0.5})).unwrap();
    engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
    let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["schemaVersion"] = json!(5);
    if let Some(map) = value.as_object_mut() {
        map.remove("access");
    }
    std::fs::write(&v5_path, serde_json::to_vec(&value).unwrap()).unwrap();
    let before = std::fs::read(&v5_path).unwrap();
    let mut loaded = Engine::new();
    assert!(loaded.execute("scenario.load", &json!({"path": v5_path.display().to_string()})).is_err());
    assert_eq!(std::fs::read(&v5_path).unwrap(), before);
    std::fs::remove_dir_all(dir).unwrap();
}
