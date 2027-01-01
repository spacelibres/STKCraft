use super::*;

fn sample() -> Engine {
    let mut e = Engine::new();
    e.execute("scenario.sample", &Value::Null).unwrap();
    e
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
