//! Test project identity and replay with the historical public element
//! sample, without using its predictions as observational truth.
use serde_json::{Value, json};
use stkcraft_engine::{Engine, EngineError};
use stkcraft_scenario::Scenario;

fn setup() -> Result<(Engine, Value), EngineError> {
    let mut e = Engine::new();
    e.execute("scenario.demo", &Value::Null)?;
    e.execute("scenario.set", &json!({"durationMinutes":360}))?;
    let scene = e.require_scenario()?;
    let id = |name: &str| scene.object(name).map(|o| o.id()).ok_or_else(|| stkcraft_scenario::ScenarioError::UnknownObject(name.into()));
    let v = json!({"name":"Stations","tracks":[
        {"fromId":id("Madrid")?,"toId":id("ISS (ZARYA)")?,"filters":{"los":true},"visible":false,"swatch":1},
        {"fromId":id("Goldstone")?,"toId":id("ISS (ZARYA)")?,"filters":{"minElevationDeg":10.0,"rangeKm":[0.0,3000.0]},"visible":true,"swatch":0}
    ],"compact":true,"left":0.125,"zoomPower":2,"selected":1});
    Ok((e, v))
}

/// Use a saved P2as result only as a data fixture. Rebuild each duration
/// from the epoch fields, independently of the report library.
#[test]
#[ignore = "requires the archived P2as NASA ISS three-site timeline"]
fn iss_p2as_totals_follow_exact_tai_endpoints() {
    let bytes = std::fs::read(std::env::var_os("STKCRAFT_P2AS_TIMELINE").unwrap()).unwrap();
    let archive: Value = serde_json::from_slice(&bytes).unwrap();
    let tracks = archive["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 3);
    let tick = |v: &Value| i128::from(v["seconds"].as_i64().unwrap()) * 1_000_000_000 + i128::from(v["nanoseconds"].as_i64().unwrap());
    let mut ordered = Vec::new();
    let mut inputs = Vec::new();
    for track in tracks {
        let ctx = &track["stateContext"];
        assert_eq!(ctx["sources"][1]["contentSha256"], "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad");
        assert_eq!(track["count"], 6);
        inputs.push(stkcraft_engine::intervals::windows_from_result(track).unwrap());
        for pair in ctx["access"]["events"].as_array().unwrap() {
            let a = tick(&pair["start"]["tai"]["estimate"]);
            let b = tick(&pair["stop"]["tai"]["estimate"]);
            assert_eq!((b - a).to_string(), pair["duration"]["estimateNs"]);
            ordered.push((a, b));
        }
    }
    ordered.sort();
    assert_eq!(ordered.len(), 18);
    assert!(ordered.windows(2).all(|p| p[0].1 < p[1].0));
    let total = ordered.iter().map(|(a, b)| b - a).sum::<i128>();
    let range = (archive["intervalReport"]["startMinutes"].as_f64().unwrap(), archive["intervalReport"]["stopMinutes"].as_f64().unwrap());
    let table = stkcraft_report::intervals::combine(range, &inputs.iter().map(Vec::as_slice).collect::<Vec<_>>()).unwrap();
    let old = archive["intervalReport"]["any"]["totalSeconds"].as_f64().unwrap();
    println!("P2AS_REPLAY exact_ns={total} old_s={old} new_s={} diff_ns={}", table.any.total_seconds, total as f64 - old * 1e9);
    assert_eq!(table.any.total_ns, total as u128);
    assert_eq!(table.span_ns, 86_400_000_000_000);
    assert_eq!(table.track_totals_ns.iter().sum::<u128>(), table.any.total_ns);
    assert_eq!(table.any.total_seconds, total as f64 / 1e9);
    assert_eq!(table.gaps.total_seconds, (86_400_000_000_000_i128 - total) as f64 / 1e9);
}

#[test]
fn interval_report_accounts_for_the_whole_span_and_ignores_visual_edits() {
    let (mut e, mut v) = setup().unwrap();
    let compute = |e: &mut Engine, v: &Value| {
        e.execute("timeline.set", &json!({"view":v})).unwrap();
        e.execute("timeline.compute", &json!({"name":"Stations"})).unwrap()
    };
    let out = compute(&mut e, &v);
    let r = &out["intervalReport"];
    assert_eq!(r["trackCount"], 2);
    assert_eq!(r["timeScale"], "TAI");
    assert_eq!(r["accuracy"], "unverified");
    assert_eq!(r["algorithm"], "interval-set-tai-v2");
    assert_eq!(r["timing"]["algorithmStatus"], "unproved");
    let proof = &r["timing"]["formula"];
    assert_eq!(proof["id"], "access.interval.accumulate");
    let records = stkcraft_mathlib::evidence::records().unwrap();
    assert_eq!(proof["inputsSha256"], records.iter().find(|p| p.formula_id == "access.interval.accumulate").unwrap().inputs_sha256);
    let scene = e.require_scenario().unwrap();
    let ns = |v: &Value| v.as_str().unwrap().parse::<i128>().unwrap();
    let ticks = |m: &Value| scene.time_at(m.as_f64().unwrap()).unwrap().tai_nanoseconds() - scene.epoch.tai_nanoseconds();
    let total = |key: &str| ns(&r[key]["totalNs"]);
    assert_eq!(ns(&r["spanNs"]), scene.stop.tai_nanoseconds() - scene.start.tai_nanoseconds());
    assert_eq!(total("any") + total("gaps"), ns(&r["spanNs"]));
    assert!(total("all") <= total("any"));
    for key in ["any", "all", "gaps"] {
        let mut sum = 0;
        for w in r[key]["windows"].as_array().unwrap() {
            let a = ticks(&w["startMinutes"]);
            let b = ticks(&w["endMinutes"]);
            assert_eq!((ns(&w["startOffsetNs"]), ns(&w["endOffsetNs"]), ns(&w["durationNs"])), (a, b, b - a));
            assert_eq!(w["durationSeconds"], (b - a) as f64 / 1e9);
            sum += b - a;
        }
        assert_eq!(sum, total(key));
        assert_eq!(r[key]["totalSeconds"], sum as f64 / 1e9);
    }
    let mut sum = 0;
    for track in out["tracks"].as_array().unwrap() {
        let ctx = &track["stateContext"]["access"];
        let duration: i128 = ctx["events"].as_array().unwrap().iter().map(|v| ns(&v["duration"]["estimateNs"])).sum();
        let source = r["sources"].as_array().unwrap().iter().find(|s| s["contextSha256"] == ctx["contextSha256"]).unwrap();
        assert_eq!(ns(&source["totalNs"]), duration);
        sum += duration;
    }
    assert_eq!(total("any") + total("all"), sum);
    v["tracks"][0]["visible"] = json!(true);
    v["tracks"].as_array_mut().unwrap().reverse();
    v["zoomPower"] = json!(0);
    v["left"] = json!(0.0);
    assert_eq!(&compute(&mut e, &v)["intervalReport"], r);
    v["tracks"][0]["filters"] = json!({"los":true});
    assert_ne!(compute(&mut e, &v)["intervalReport"]["sourceSetSha256"], r["sourceSetSha256"]);
}

#[test]
fn interval_inputs_reject_stale_or_unrelated_results_even_with_the_same_count() {
    use stkcraft_engine::intervals::{Track, common_anchor, compare, compare_members, evidence, windows_from_result};
    let (mut e, _) = setup().unwrap();
    let ask = json!({"from":"Madrid","to":"ISS (ZARYA)","constraints":["los"]});
    let rev = e.scene_revision().unwrap();
    let result = e.execute("access.compute", &ask).unwrap();
    let proof = evidence(&result, &rev).unwrap();
    for (path, value) in [
        ("/stateContext/access/events/0/start/widthSeconds", json!(12345.)),
        ("/stateContext/access/events/0/start/cause", json!("analysisStop")),
        ("/stateContext/access/events/0/start/tai/radiusNs", json!("0")),
        ("/stateContext/access/events/0/duration/estimateNs", json!("1")),
        ("/stateContext/access/timing/algorithm", json!("stale")),
        ("/stateContext/access/contextSha256", json!("0".repeat(64))),
    ] {
        let mut changed = result.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(evidence(&changed, &rev).is_none(), "accepted altered {path}");
    }
    let windows = windows_from_result(&result).unwrap();
    let track = |values: &[(f64, f64)]| compare(&e, &[Track { proof: &proof, from: "Madrid", to: "ISS (ZARYA)", windows: values }]);
    let good = track(&windows).unwrap();
    assert_eq!(good.table.any.windows, good.table.all.windows);
    assert!(good.to_csv().contains(&good.source_set_sha256));
    assert!(good.coincidence_csv().is_none());
    let endpoints = [Track { proof: &proof, from: "Madrid", to: "ISS (ZARYA)", windows: &windows }];
    assert!(common_anchor(&endpoints).is_none());
    let anchor = e.require_scenario().unwrap().object("Madrid").unwrap().id();
    assert!(compare_members(&e, &endpoints, anchor, 2).is_err());
    let single = compare_members(&e, &endpoints, anchor, 1).unwrap();
    assert_eq!(single.to_csv(), good.to_csv());
    let csv = single.coincidence_csv().unwrap();
    assert!(csv.contains(&single.source_set_sha256));
    assert_eq!(csv.lines().count(), windows.len() + 1);
    let lane = single.as_json()["coincidence"].clone();
    assert_eq!(lane["algorithm"], "distinct-counterparts-tai-v2");
    for (line, window) in csv.lines().skip(1).zip(lane["windows"].as_array().unwrap()) {
        let columns = line.split(',').collect::<Vec<_>>();
        assert_eq!(columns.len(), 28);
        assert_eq!(columns[24], window["durationNs"]);
        assert_eq!(columns[25], lane["totalNs"]);
        assert_eq!(columns[26], single.table.span_ns.to_string());
    }
    assert!(compare(&e, &[]).is_err());
    assert!(compare(&e, &[Track { proof: &proof, from: "Goldstone", to: "ISS (ZARYA)", windows: &windows }]).is_err());
    let mut missing = result.clone();
    missing["stateContext"]["access"]["contextSha256"] = Value::Null;
    assert!(evidence(&missing, &rev).is_none());
    missing["count"] = json!(usize::MAX);
    assert!(windows_from_result(&missing).is_none());
    let mut changed = result.clone();
    changed["stateContext"]["startTai"]["seconds"] = json!(0);
    assert!(evidence(&changed, &rev).is_none());
    let mut shifted = windows.clone();
    let first = shifted.first_mut().unwrap();
    first.1 = first.0 + (first.1 - first.0) / 2.0;
    assert!(track(&shifted).is_err());
    assert!(compare_members(&e, &[Track { proof: &proof, from: "Madrid", to: "ISS (ZARYA)", windows: &shifted }], anchor, 1).is_err());
    let empty =
        e.execute("access.compute", &json!({"from":"Madrid","to":"ISS (ZARYA)","constraints":[{"type":"range","minKm":0.,"maxKm":0.}]})).unwrap();
    let empty_proof = evidence(&empty, &rev).unwrap();
    let blank = [Track { proof: &empty_proof, from: "Madrid", to: "ISS (ZARYA)", windows: &[] }];
    let zero = compare_members(&e, &blank, anchor, 1).unwrap();
    let summary = zero.coincidence_csv().unwrap();
    let cells = summary.lines().nth(1).unwrap().split(',').collect::<Vec<_>>();
    assert_eq!(cells.len(), 28);
    assert_eq!(&cells[22..26], &["", "", "", "0"]);
    assert_eq!(cells[27], zero.as_json()["timing"]["formula"]["inputsSha256"]);
    assert_eq!(zero.table.gaps.total_ns, zero.table.span_ns);
    e.execute("access.settings", &json!({"stepSeconds":17})).unwrap();
    assert!(compare(&e, &[Track { proof: &proof, from: "Madrid", to: "ISS (ZARYA)", windows: &windows }]).is_err());
}

#[test]
fn named_views_reopen_as_definitions_without_results_and_recompute_the_same_windows() {
    let (mut e, v) = setup().unwrap();
    let rev = e.scene_revision();
    let ask = json!({"name":"Stations"});
    let ordinary = e.execute("access.compute", &json!({"from":"Madrid","to":"ISS (ZARYA)","constraints":["los"]})).unwrap();
    e.execute("timeline.set", &json!({"view":v})).unwrap();
    assert_eq!(e.scene_revision(), rev);
    let bytes = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(file["timelineViews"], json!([v]));
    assert!(!file["timelineViews"].to_string().contains("windows"));
    let mut reopened = Engine::new();
    reopened.scenario = Some(Scenario::from_json_bytes(&bytes).unwrap());
    assert_eq!(reopened.execute("timeline.list", &json!({})).unwrap()["views"], json!([v]));
    let out = reopened.execute("timeline.compute", &ask).unwrap();
    assert_eq!(out["tracks"][0]["windows"], ordinary["windows"]);
    assert_eq!(out["tracks"][0]["stateContext"]["access"], ordinary["stateContext"]["access"]);
    let direct = reopened
        .execute(
            "access.compute",
            &json!({"from":"Goldstone","to":"ISS (ZARYA)",
        "constraints":[{"type":"minElevation","minElevationDeg":10.0},{"type":"range","minKm":0.0,"maxKm":3000.0}]}),
        )
        .unwrap();
    assert_eq!(out["tracks"][1], direct);
    assert_eq!(reopened.prepare_analysis("timeline.compute", ask.clone()).unwrap().run().publish(&reopened).unwrap(), out);
    reopened.execute("object.rename", &json!({"name":"Madrid","newName":"Renamed"})).unwrap();
    assert_eq!(reopened.execute("timeline.compute", &ask).unwrap()["tracks"][0]["from"], "Renamed");
    reopened.execute("object.remove", &json!({"name":"Renamed"})).unwrap();
    let reduced = reopened.execute("timeline.list", &Value::Null).unwrap();
    assert_eq!(reduced["views"][0]["tracks"], json!([v["tracks"][1]]));
    assert_eq!(reduced["views"][0]["selected"], 0);
    reopened.execute("edit.undo", &Value::Null).unwrap();
    assert_eq!(reopened.execute("timeline.list", &Value::Null).unwrap()["views"], json!([v]));
    reopened.execute("edit.redo", &Value::Null).unwrap();
    reopened.execute("object.create.facility", &json!({"name":"Renamed","body":"earth","lat":40.537,"lon":-4.249,"height":0.85})).unwrap();
    assert_eq!(reopened.execute("timeline.list", &Value::Null).unwrap(), reduced);
    reopened.execute("object.remove", &json!({"name":"ISS (ZARYA)"})).unwrap();
    assert_eq!(reopened.execute("timeline.list", &Value::Null).unwrap()["views"], json!([]));
}

#[test]
fn edits_are_atomic_and_cancellation_or_definition_change_prevents_publication() {
    let (mut e, mut v) = setup().unwrap();
    let query = json!({"name":"Stations"});
    e.execute("timeline.set", &json!({"view":v})).unwrap();
    let job = e.prepare_analysis("timeline.compute", query.clone()).unwrap();
    v["tracks"][0]["visible"] = json!(true);
    e.execute("timeline.set", &json!({"view":v})).unwrap();
    assert!(matches!(job.run().publish(&e), Err(EngineError::StaleAnalysis)));
    let mut job = e.prepare_analysis("timeline.compute", query.clone()).unwrap();
    job.set_cancel_probe(|n| n >= 3);
    assert!(matches!(job.run().publish(&e), Err(EngineError::AnalysisCancelled)));
    e.execute("timeline.remove", &query).unwrap();
    assert!(e.execute("timeline.compute", &query).is_err());
    assert!(e.execute("timeline.remove", &query).is_err());
    e.execute("edit.undo", &Value::Null).unwrap();
    assert_eq!(e.execute("timeline.list", &Value::Null).unwrap()["views"], json!([v]));
    e.execute("edit.redo", &Value::Null).unwrap();
    assert_eq!(e.execute("timeline.list", &Value::Null).unwrap()["views"], json!([]));
}

#[test]
fn malformed_definitions_cannot_enter_a_project_or_replace_a_usable_view() {
    let (mut e, v) = setup().unwrap();
    let clean = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let mut file: Value = serde_json::from_slice(&clean).unwrap();
    assert!(file.get("timelineViews").is_none());
    e.execute("timeline.set", &json!({"view":v})).unwrap();
    let rev = e.scene_revision();
    let depth = e.undo_len();
    let mut invalid = Vec::new();
    // JSON arrays must not be accepted as positional structs. In particular
    // an empty array in place of a filter object could drop all constraints.
    invalid.push(json!(["Stations", v["tracks"], true, 0.125, 2, 1]));
    let mut positional = v.clone();
    let t = &v["tracks"][0];
    positional["tracks"][0] = json!([t["fromId"], t["toId"], t["filters"], false, 1]);
    invalid.push(positional);
    let mut duplicate = v.clone();
    duplicate["tracks"][0] = v["tracks"][1].clone();
    duplicate["tracks"][0]["swatch"] = json!(1);
    invalid.push(duplicate);
    for (key, val) in [
        ("name", json!(" ")),
        ("selected", json!(2)),
        ("zoomPower", json!(13)),
        ("left", json!(0.8)),
        ("left", json!(-0.01)),
        ("tracks", json!([])),
        ("tracks", json!({})),
        ("tracks", json!(vec![v["tracks"][0].clone(); 9])),
    ] {
        let mut x = v.clone();
        x[key] = val;
        invalid.push(x);
    }
    for (key, val) in [
        ("fromId", json!(u32::MAX)),
        ("fromId", v["tracks"][0]["toId"].clone()),
        ("swatch", json!(0)),
        ("swatch", json!(8)),
        ("windows", json!([])),
        ("filters", json!({"minElevationDeg":-91})),
        ("filters", json!({"rectHalfAnglesDeg":[10,181]})),
        ("filters", json!({"rangeKm":[2,1]})),
        ("filters", json!({"coneHalfAngleDeg":181})),
        ("filters", json!({"code":"ignored"})),
        ("filters", json!([])),
    ] {
        let mut x = v.clone();
        x["tracks"][0][key] = val;
        invalid.push(x);
    }
    for x in invalid {
        assert!(e.execute("timeline.set", &json!({"view":x})).is_err(), "{x}");
        file["timelineViews"] = json!([x]);
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&file).unwrap()).is_err(), "{x}");
    }
    for views in [vec![v.clone(); 2], vec![v.clone(); 17]] {
        file["timelineViews"] = json!(views);
        assert!(Scenario::from_json_bytes(&serde_json::to_vec(&file).unwrap()).is_err());
    }
    assert_eq!(e.scene_revision(), rev);
    assert_eq!(e.undo_len(), depth);
    assert_eq!(e.execute("timeline.list", &Value::Null).unwrap()["views"], json!([v]));
    for i in 1..=16 {
        let mut next = v.clone();
        next["name"] = json!(format!("station{i}"));
        assert_eq!(e.execute("timeline.set", &json!({"view":next})).is_ok(), i < 16);
    }
    assert_eq!(e.execute("timeline.set", &json!({"view":v})).unwrap()["count"], 16);
    assert_eq!(Scenario::from_json_bytes(&e.require_scenario().unwrap().to_json_bytes().unwrap()).unwrap().timeline_views().len(), 16);
}
