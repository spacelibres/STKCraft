use super::*;

fn sample() -> Engine {
    let mut e = Engine::new();
    e.execute("scenario.sample", &Value::Null).unwrap();
    e
}

#[test]
fn interval_file_drives_access_on_the_project_clock() {
    let mut e = sample();
    let document = "stk.v.12.0\r\nBEGIN IntervalList\r\nBEGIN Intervals\r\n12 12.06\r\nEND Intervals\r\nEND IntervalList\r\n";
    let args = json!({"text":document,"endpoint":"to","action":"exclude"});
    let original = e.scene_revision().unwrap();
    let imported = e.execute("access.intervals.import", &args).unwrap();
    assert_eq!(
        imported["constraint"],
        json!({
            "type":"intervals","endpoint":"to","action":"exclude","windowsMinutes":[[0.2,0.201]]
        })
    );
    assert_eq!(imported["origin"], "scenario");
    let mut p = query();
    p["constraints"] = json!([imported["constraint"]]);
    let pass = e.execute("access.compute", &p).unwrap();
    assert_eq!(pass["count"], 2);
    assert_eq!(pass["windows"][0]["endMinutes"], 0.2);
    assert_eq!(pass["windows"][1]["startMinutes"], 0.201);
    for format in ["utcg", "epochSeconds"] {
        let out = e.execute("access.intervals.export", &json!({"windowsMinutes":[[0.2,0.201]],"format":format})).unwrap();
        let mut replay = args.clone();
        replay["text"] = out["text"].clone();
        let again = e.execute("access.intervals.import", &replay).unwrap();
        assert_eq!(again["constraint"], imported["constraint"]);
        assert_eq!(again["sourceSha256"], out["sha256"]);
    }
    assert_eq!(original, e.scene_revision().unwrap());
}

#[test]
fn interval_file_rejects_hostile_inputs_and_does_not_trace_document_data() {
    let mut e = sample();
    let doc = |rows: &str| json!({"text":format!("stk.v.13.1\nBEGIN IntervalList\nBEGIN Intervals\n{rows}\nEND Intervals\nEND IntervalList"),"endpoint":"from","action":"include"});
    let records = propagation_trace::capture(|| {
        let payload = doc("0 1 confidential-raw-field");
        let reply = e.execute("access.intervals.import", &payload).unwrap();
        assert_eq!(reply["rowsWithData"], 1);
        assert!(!reply.to_string().contains("confidential"));
        for arg in [
            doc("0 1\nconfidential-raw-field"),
            doc(""),
            doc(&"0 1\n".repeat(129)),
            doc(&"x".repeat(65536)),
            json!({"path":"secret.int","action":"include","endpoint":"from"}),
        ] {
            assert!(!e.execute("access.intervals.import", &arg).unwrap_err().to_string().contains("confidential"));
        }
        for (key, value) in [("endpoint", "invalid"), ("action", "drop")] {
            let mut bad = payload.clone();
            bad[key] = json!(value);
            assert!(e.execute("access.intervals.import", &bad).is_err());
        }
        let encode = |rows: Value| json!({"windowsMinutes":rows,"format":"utcg"});
        for rows in [json!([]), json!([[1, 1]]), json!([[1, 0]]), json!([[0., 1e-16]]), json!([[0]]), json!(vec![[0, 1]; 129])] {
            assert!(e.execute("access.intervals.export", &encode(rows)).is_err());
        }
        let out = e.execute("access.intervals.export", &encode(json!([[0, 1]]))).unwrap();
        let mut input = payload;
        input["text"] = out["text"].clone();
        assert_eq!(e.execute("access.intervals.import", &input).unwrap()["origin"], "utcg");
        input["text"] = json!(out["text"].as_str().unwrap().replacen("\"", "\"invalid ", 1));
        assert!(e.execute("access.intervals.import", &input).is_err());
        input["text"] = json!(
            "stk.v.13.1\nBEGIN IntervalList\nDateUnitAbrv UTCG\nBEGIN Intervals\n\"31 Dec 1973 23:59:59.999999999\" \"1 Jan 1974 00:00:00\"\nEND Intervals\nEND IntervalList"
        );
        assert!(e.execute("access.intervals.import", &input).is_err());
    });
    for name in [
        "engine::cmd_interval_import",
        "engine::cmd_interval_export",
        "formats::stk_int::parse",
        "formats::stk_int::boundary",
        "formats::stk_int::gregorian",
        "formats::stk_int::windows_minutes",
        "formats::stk_int::write",
    ] {
        for error in [true, false] {
            assert!(
                records.iter().any(|r| r["function"] == name
                    && if error { r["error"] == true || r["error"].is_string() } else { r["error"] == false || r["error"].is_null() }),
                "{name} {error}"
            );
        }
    }
    assert!(!json!(records).to_string().contains("confidential-raw-field"));
}

fn query() -> Value {
    json!({"from":"ISS (ZARYA)","to":"GPS BIIR-5","startMinutes":0.0,"stopMinutes":2.0,"stepSeconds":120.,"toleranceSeconds":1.,"searchMode":"fixed",
        "constraints":[{"type":"intervals","endpoint":"from","action":"include","windowsMinutes":[[1.,1.5],[0.1,0.6],[0.5,1.]]},
            {"type":"intervals","endpoint":"to","action":"exclude","windowsMinutes":[[0.2,0.201],[0.8,1.]]},
            {"type":"duration","endpoint":"from","minSeconds":6.,"maxSeconds":30.}]})
}

#[test]
fn access_time_splits_on_known_ticks_then_filters_whole_windows() {
    let mut e = sample();
    let p = query();
    let result = e.execute("access.compute", &p).unwrap();
    assert_eq!(result["count"], 2);
    for (row, (lo, hi)) in result["windows"].as_array().unwrap().iter().zip([(0.1, 0.2), (1., 1.5)]) {
        assert_eq!(row["startMinutes"], lo);
        assert_eq!(row["endMinutes"], hi);
    }
    let a = &result["stateContext"]["access"];
    assert_eq!(a["constraints"], p["constraints"]);
    for (i, indices) in [[0, 1], [1, 0]].into_iter().enumerate() {
        for (key, k) in ["start", "stop"].into_iter().zip(indices) {
            let edge = &a["events"][i][key];
            assert_eq!(edge["cause"], "timeInterval");
            assert_eq!(edge["constraintIndices"], json!([k]));
            assert_eq!(edge["tai"]["radiusNs"], "0");
        }
    }
}

#[test]
fn short_blackouts_survive_grid_collisions_and_both_search_modes() {
    let mut e = sample();
    let mut p = query();
    p["constraints"].as_array_mut().unwrap().pop();
    for mode in ["fixed", "adaptive"] {
        for step in [6., 12., 120.] {
            p["stepSeconds"] = json!(step);
            p["searchMode"] = json!(mode);
            let result = e.execute("access.compute", &p).unwrap();
            assert_eq!(result["count"], 3);
            let a = &result["stateContext"]["access"];
            assert_eq!(a["temporal"]["cuts"], 6);
            for (i, (lo, hi)) in [(0.1, 0.2), (0.201, 0.8), (1., 1.5)].into_iter().enumerate() {
                assert_eq!(result["windows"][i]["startMinutes"], lo);
                assert_eq!(result["windows"][i]["endMinutes"], hi);
            }
        }
    }
}

#[test]
fn access_time_replays_exact_edges_and_detects_rehashed_changes() {
    use stkcraft_compute_api::timeline::evidence::checked_access_events;
    let mut e = sample();
    let epoch = e.scene_revision().unwrap().timeline[0];
    let result = e.execute("access.compute", &query()).unwrap();
    let context = &result["stateContext"];
    let replay = |c: &Value| checked_access_events(c, epoch, (0., 2.), c["access"]["contextSha256"].as_str().unwrap()).is_some();
    assert!(replay(context));
    for (key, value) in [
        ("/temporal/cuts", json!(0)),
        ("/temporal/lightTime", json!(true)),
        ("/temporal/lemma", json!("other")),
        ("/constraints/2/minSeconds", json!(7.)),
        ("/constraints/1/windowsMinutes/0/0", json!(0.19)),
        ("/events/0/start/constraintIndices", json!([1])),
        ("/events/0/stop/constraintIndices", json!([2])),
        ("/events/0/start/cause", json!("analysisStart")),
        ("/events/1/stop/tai/radiusNs", json!("1")),
    ] {
        let mut c = context.clone();
        *c["access"].pointer_mut(key).unwrap() = value;
        c["access"]["contextSha256"] = json!(access_digest(&c).unwrap());
        assert!(!replay(&c), "{key}");
    }
}

#[test]
fn nanosecond_membership_signed_clips_and_coincident_constraints() {
    let mut e = sample();
    let mut p = query();
    p["startMinutes"] = json!(-1.);
    let segment = json!({"type":"intervals","endpoint":"from","action":"include","windowsMinutes":[[-1.,-0.5],[1e-9/60.,2e-9/60.],[1.,2.]]});
    p["constraints"] = json!([segment, segment]);
    p["constraints"][1]["endpoint"] = json!("to");
    let result = e.execute("access.compute", &p).unwrap();
    let events = &result["stateContext"]["access"]["events"];
    assert_eq!(result["count"], 3);
    assert_eq!(events[0]["start"]["cause"], "analysisStart");
    assert_eq!(events[1]["duration"]["estimateNs"], "1");
    for side in ["start", "stop"] {
        assert_eq!(events[1][side]["constraintIndices"], json!([0, 1]));
    }
    assert_eq!(events[2]["stop"]["cause"], "analysisStop");
    let records = propagation_trace::capture(|| {
        e.execute("access.compute", &p).unwrap();
        p["constraints"][0]["windowsMinutes"] = json!([[0., 1e-15]]);
        assert!(e.execute("access.compute", &p).is_err());
        p["constraints"][0]["windowsMinutes"] = json!([]);
        assert!(e.execute("access.compute", &p).is_err());
    });
    for name in ["modules::TemporalFilter::parse", "modules::TemporalPlan::compile", "access::AccessRequest::temporal_plan"] {
        for failed in [true, false] {
            assert!(records.iter().any(|r| r["function"] == name && r["error"] == failed), "{name} {failed}");
        }
    }
    assert!(records.iter().any(|r| r["function"] == "access::Search::switch_at"));
}

#[test]
fn access_time_track_validates_nested_lists_and_round_trips() {
    let mut e = sample();
    e.execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":2.})).unwrap();
    let id = |name| e.require_scenario().unwrap().object(name).unwrap().id();
    let constraints = query()["constraints"].clone();
    let track = json!({"fromId":id("ISS (ZARYA)"),"toId":id("GPS BIIR-5"),"swatch":1,"visible":true,"filters":{"temporal":constraints}});
    let mut p = json!({"view":{"name":"Schedule","tracks":[track],"compact":false,"selected":0,"left":0.,"zoomPower":0}});
    e.execute("timeline.set", &p).unwrap();
    let run = json!({"name":"Schedule","includeTransitions":true});
    let data = e.execute("timeline.compute", &run).unwrap();
    assert_eq!(data["tracks"][0]["stateContext"]["access"]["constraints"], constraints);
    assert_eq!(data["tracks"][0]["windows"].as_array().unwrap().len(), 2);
    for bad in [json!([[0., 0.]]), json!([["1", 2.]]), json!(vec![[0., 1.]; 129]), json!([[0., 1e-15]])] {
        p["view"]["tracks"][0]["filters"]["temporal"][0]["windowsMinutes"] = bad;
        assert!(e.execute("timeline.set", &p).is_err());
    }
    let dir = temp_dir();
    let file = json!({"path":dir.join("schedule.stkcraft")});
    e.execute("scenario.save", &file).unwrap();
    let mut reopened = Engine::new();
    reopened.execute("scenario.load", &file).unwrap();
    assert_eq!(reopened.execute("timeline.compute", &run).unwrap(), data);
    std::fs::remove_dir_all(dir).unwrap();
}
