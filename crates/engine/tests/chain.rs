//! Exercise the public engine, never inject precomputed windows.
use serde_json::{Value, json};
use stkcraft_engine::Engine;

#[cfg(test)]
fn network() -> (Engine, Value) {
    let mut e = Engine::new();
    e.execute("scenario.sample", &Value::Null).unwrap();
    for (name, longitude) in [("East", 11.), ("West", 10.), ("Far", 170.)] {
        e.execute("object.create.facility", &json!({"name":name,"body":"earth","lat":30.,"lon":longitude,"height":0.})).unwrap();
    }
    let id = |name| e.require_scenario().unwrap().object(name).unwrap().id();
    let (s, t, r) = (id("West"), id("East"), id("ISS (ZARYA)"));
    let args = json!({"name":"Relay","definition":{"startId":s,"endId":t,"connections":[
        {"fromId":r,"toId":t,"filters":{"los":true}},
        {"fromId":s,"toId":r,"filters":{"los":true,"minElevationDeg":5.0}}
    ]}});
    (e, args)
}

#[test]
fn chain_playback_uses_the_original_window_at_nanosecond_boundaries() {
    use stkcraft_engine::intervals::{ChainMode, DurationOrder, StrandGrid, checked_chain_playback};
    let (mut e, _) = network();
    e.execute("scenario.set", &json!({"startMinutes":96.,"stopMinutes":210.})).unwrap();
    let id = |name| e.require_scenario().unwrap().object(name).unwrap().id();
    let (a, b, c, d) = (id("West"), id("ISS (ZARYA)"), id("East"), id("GPS BIIR-5"));
    let pairs = [(a, b), (b, c), (a, d), (d, c)];
    let links = pairs.map(|(from, to)| json!({"fromId":from,"toId":to,"filters":{"los":true}}));
    e.execute("object.create.chain", &json!({"name":"Relay","definition":{"startId":a,"endId":c,"connections":links}})).unwrap();
    let mut params = json!({"name":"Relay","durationOrder":"shortest","sampleStepNs":"300000000000","cursorOffsetNs":"6300000000000"});
    let mut result = e.execute("chain.access", &params).unwrap();
    let frame = &result["chain"]["frame"];
    assert_eq!(frame["all"]["strandNumbers"], json!([2]));
    assert_eq!(frame["continuous"]["links"], json!([{"fromId":a,"toId":d},{"fromId":d,"toId":c}]));
    assert_eq!(frame["sampled"]["expiredStrandNumber"], 1);
    assert_eq!(frame["sampled"]["links"], json!([]));
    let chain = e.require_scenario().unwrap().chains().first().unwrap();
    let grid = Some(StrandGrid { step_ns: 300_000_000_000, include_edges: false });
    let play = checked_chain_playback(chain, &result, DurationOrder::Shortest, grid).unwrap();
    let at = |t, m| play.frame_at_ns(t, m).unwrap();
    let loss = play.route().service.spans[0].end_ns;
    assert_eq!(at(loss - 1, ChainMode::Sampled).links, &pairs[..2]);
    assert_eq!(at(loss - 1, ChainMode::All).links, pairs);
    assert_eq!(at(loss, ChainMode::Sampled).expired, Some(0));
    assert_eq!(at(loss, ChainMode::Continuous).links, &pairs[2..]);
    for t in [i128::MIN, 96 * 60_000_000_000 - 1, 210 * 60_000_000_000, i128::MAX] {
        for m in [ChainMode::All, ChainMode::Continuous, ChainMode::Sampled] {
            assert!(at(t, m).links.is_empty());
        }
    }
    result["chain"]["frame"]["sampled"]["links"] = json!([{"fromId":a,"toId":b}]);
    assert!(checked_chain_playback(chain, &result, DurationOrder::Shortest, grid).is_err());
    for bad in [json!(0), json!(null), json!("+1"), json!("01"), json!("-0"), json!("0"), json!("12600000000001"), json!("7".repeat(41))] {
        params["cursorOffsetNs"] = bad;
        assert!(e.execute("chain.access", &params).is_err());
    }
    assert!(e.execute("chain.access", &json!({"name":"Relay","cursorOffsetNs":"6300000000000"})).is_err());
    let raw = e.execute("chain.access", &json!({"name":"Relay","durationOrder":"longest","cursorOffsetNs":"12600000000000"})).unwrap();
    assert!(raw["chain"]["frame"].get("sampled").is_none());
    assert_eq!(raw["chain"]["frame"]["continuous"]["links"], json!([]));
    let chain = e.require_scenario().unwrap().chains().first().unwrap();
    let direct = checked_chain_playback(chain, &raw, DurationOrder::Longest, None).unwrap();
    assert!(direct.frame_at_ns(loss, ChainMode::Sampled).is_none());
}

#[test]
fn sampling_supplements_the_boundary_report_and_rejects_ambiguous_grids() {
    let (mut engine, args) = network();
    engine.execute("object.create.chain", &args).unwrap();
    engine.execute("scenario.set", &json!({"startMinutes":96,"stopMinutes":210})).unwrap();
    let original = json!({"name":"Relay","durationOrder":"shortest"});
    let baseline = engine.execute("chain.access", &original).unwrap();
    let mut digests = Vec::new();
    for edges in [false, true] {
        let mut p = original.clone();
        p["sampleStepNs"] = json!("60000000000");
        p["includeStrandEdges"] = json!(edges);
        let mut v = engine.prepare_analysis("chain.access", p).unwrap().run().publish(&engine).unwrap();
        let view = v["chain"].as_object_mut().unwrap().remove("sampling").unwrap();
        assert_eq!(v, baseline);
        assert_eq!(view["routingSha256"], baseline["chain"]["routing"]["routingSha256"]);
        assert_eq!(view["originOffsetNs"], "5760000000000");
        assert_eq!(view["regularCount"], 114);
        assert_eq!(view["samples"][0]["offsetNs"], view["originOffsetNs"]);
        if edges {
            assert_eq!(view["missedNs"], "0");
            assert_eq!(view["expiredNs"], "0");
            assert_eq!(view["validNs"], baseline["chain"]["complete"]["totalNs"]);
            assert!(view["samples"].as_array().unwrap().len() > 114);
        } else {
            assert_eq!(view["samples"].as_array().unwrap().len(), 114);
            assert_ne!(view["expiredNs"], "0");
        }
        digests.push(view["samplingSha256"].as_str().unwrap().to_owned());
    }
    assert_ne!(digests[0], digests[1]);
    for (key, bad) in [
        ("sampleStepNs", json!(0)),
        ("sampleStepNs", json!("0")),
        ("sampleStepNs", json!("01")),
        ("sampleStepNs", json!("1")),
        ("sampleStepNs", json!("+1")),
        ("sampleStepNs", json!(null)),
        ("sampleStepNs", json!("18446744073709551616")),
        ("includeStrandEdges", json!(false)),
    ] {
        let mut p = original.clone();
        p[key] = bad;
        assert!(engine.execute("chain.access", &p).is_err());
    }
    assert!(engine.execute("chain.access", &json!({"name":"Relay","sampleStepNs":"60000000000"})).is_err());
    assert!(
        engine
            .execute("chain.access", &json!({"name":"Relay","durationOrder":"shortest","sampleStepNs":"60000000000","includeStrandEdges":null}))
            .is_err()
    );
}

#[test]
fn duration_route_is_opt_in_and_uses_the_same_chain_snapshot() {
    let (mut e, create) = network();
    e.execute("object.create.chain", &create).unwrap();
    let revision = e.scene_revision();
    let legacy = e.execute("chain.access", &json!({"name":"Relay"})).unwrap();
    assert!(legacy["chain"].get("routing").is_none());
    let mut digests = Vec::new();
    for order in ["longest", "shortest"] {
        let params = json!({"name":"Relay","durationOrder":order});
        let mut value = e.prepare_analysis("chain.access", params).unwrap().run().publish(&e).unwrap();
        let route = value["chain"].as_object_mut().unwrap().remove("routing").unwrap();
        assert_eq!(value, legacy);
        assert_eq!(route["durationOrder"], order);
        assert_eq!(route["chainContextSha256"], legacy["chain"]["contextSha256"]);
        assert_eq!(route["totalNs"], legacy["chain"]["complete"]["totalNs"]);
        assert_eq!(route["handoverCount"], 0);
        assert_eq!(route["segments"].as_array().unwrap().len(), legacy["chain"]["complete"]["count"].as_u64().unwrap() as usize);
        assert!(route["segments"].as_array().unwrap().iter().all(|v| v["strandNumber"] == 1 && v["rankedStrands"] == json!([1])));
        digests.push(route["routingSha256"].as_str().unwrap().to_owned());
    }
    assert_ne!(digests[0], digests[1]);
    for bad in [json!(""), json!("distance"), json!(null), json!(1), json!(["longest"])] {
        assert!(e.execute("chain.access", &json!({"name":"Relay","durationOrder":bad})).is_err());
    }
    assert_eq!(revision, e.scene_revision());
}

#[test]
fn chain_jobs_reject_replaced_connections_even_if_the_name_and_endpoints_survive() {
    let (mut engine, mut edit) = network();
    let args = json!({"name":"Relay"});
    assert!(engine.prepare_analysis("chain.access", args.clone()).is_err());
    engine.execute("object.create.chain", &edit).unwrap();
    let job = engine.prepare_analysis("chain.access", args.clone()).unwrap();
    edit["definition"]["connections"][1]["filters"]["minElevationDeg"] = json!(25.);
    engine.execute("chain.set", &edit).unwrap();
    assert!(matches!(job.run().publish(&engine), Err(stkcraft_engine::EngineError::StaleAnalysis)));
    let mut job = engine.prepare_analysis("chain.access", args.clone()).unwrap();
    job.set_cancel_probe(|_| true);
    assert!(matches!(job.run().publish(&engine), Err(stkcraft_engine::EngineError::AnalysisCancelled)));
    let result = engine.prepare_analysis("chain.access", args.clone()).unwrap().run().publish(&engine).unwrap();
    assert_eq!(result, engine.execute("chain.access", &args).unwrap());
}

#[test]
fn parallel_routes_do_not_splice_disjoint_relays_or_double_count_overlap() {
    let (mut e, mut edit) = network();
    let gps = e.require_scenario().unwrap().object("GPS BIIR-5").unwrap().id();
    let s = edit["definition"]["startId"].as_u64().unwrap();
    let t = edit["definition"]["endId"].as_u64().unwrap();
    let links = edit["definition"]["connections"].as_array_mut().unwrap();
    links.push(json!({"fromId":s,"toId":gps,"filters":{"los":true}}));
    links.push(json!({"fromId":gps,"toId":t,"filters":{"los":true}}));
    let id = e.execute("object.create.chain", &edit).unwrap()["objectId"].clone();
    let request = json!({"name":"Relay"});
    let a = e.execute("chain.access", &request).unwrap();
    let lanes = &a["chain"]["strands"];
    assert_eq!(lanes.as_array().unwrap().len(), 2);
    assert_eq!(lanes[1]["connectionNumbers"], json!([3, 4]));
    // Independent reference: classify every elementary span of the four legs
    // using a Boolean expression on its left endpoint in signed TAI ticks.
    let tick = |w: &Value, k: &str| w[k].as_str().unwrap().parse::<i128>().unwrap();
    let intervals =
        |v: &Value| v["windows"].as_array().unwrap().iter().map(|w| (tick(w, "startOffsetNs"), tick(w, "endOffsetNs"))).collect::<Vec<_>>();
    let mut legs = vec![];
    for item in a["tracks"].as_array().unwrap() {
        let v = stkcraft_engine::intervals::windows_from_result(item).unwrap();
        let ns = |x| stkcraft_time::TimeSpan::from_seconds_f64(x * 60.).unwrap().as_nanoseconds();
        legs.push(v.into_iter().map(|(a, b)| (ns(a), ns(b))).collect::<Vec<_>>());
    }
    let edges = legs.iter().flatten().flat_map(|&(a, b)| [a, b]).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
    let mut reference: Vec<(i128, i128)> = vec![];
    let mut overlap = 0;
    for edge in edges.windows(2) {
        let (lo, hi) = (edge[0], edge[1]);
        let active = |i: usize| legs[i].iter().any(|&(a, b)| a <= lo && lo < b);
        let (iss, gps) = (active(0) && active(1), active(2) && active(3));
        if iss && gps {
            overlap += hi - lo;
        }
        if iss || gps {
            if let Some(last) = reference.last_mut().filter(|l| l.1 == lo) {
                last.1 = hi;
            } else {
                reference.push((lo, hi));
            }
        }
    }
    assert!(!reference.is_empty());
    assert!(overlap > 0);
    assert_eq!(reference, intervals(&a["chain"]["complete"]));
    assert_eq!(reference.iter().map(|(a, b)| b - a).sum::<i128>(), tick(&a["chain"]["complete"], "totalNs"));
    // Both relays still have one live leg, but neither has a complete route.
    for i in [0, 2] {
        edit["definition"]["connections"][i]["filters"]["rangeKm"] = json!([0., 1.]);
    }
    assert_eq!(e.execute("chain.set", &edit).unwrap()["objectId"], id);
    let b = e.execute("chain.access", &request).unwrap();
    assert_ne!(a["chain"]["contextSha256"], b["chain"]["contextSha256"]);
    assert!(b["intervalReport"]["any"]["count"].as_u64().unwrap() > 0);
    assert_eq!(b["chain"]["complete"]["count"], 0);
    assert_eq!(b["chain"]["gaps"]["totalNs"], b["intervalReport"]["spanNs"]);
}

#[test]
fn enumerate_all_directed_four_node_networks_against_a_fixed_path_catalog() {
    use stkcraft_scenario::{
        chain::{ChainDefinition, Connection},
        timeline::TrackFilters,
    };
    let candidates = [(1, 2), (1, 3), (1, 4), (2, 3), (3, 2), (2, 4), (3, 4)];
    for mask in 0..128 {
        let connections = candidates
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, &(from_id, to_id))| Connection { from_id, to_id, filters: TrackFilters { los: true, ..Default::default() } })
            .collect();
        let graph = ChainDefinition { start_id: 1, end_id: 4, connections };
        let mut used = std::collections::BTreeSet::new();
        let mut expected = vec![];
        for path in [vec![1, 4], vec![1, 2, 4], vec![1, 3, 4], vec![1, 2, 3, 4], vec![1, 3, 2, 4]] {
            let indices =
                path.windows(2).map(|p| graph.connections.iter().position(|e| (e.from_id, e.to_id) == (p[0], p[1]))).collect::<Option<Vec<_>>>();
            if let Some(indices) = indices {
                used.extend(indices.iter().copied());
                expected.push(indices);
            }
        }
        if expected.is_empty() || mask & 24 == 24 || used.len() != graph.connections.len() {
            assert!(graph.strands().is_err(), "{mask}");
        } else {
            expected.sort();
            assert_eq!(graph.strands().unwrap(), expected, "{mask}");
        }
    }
}

#[test]
fn directed_relay_is_the_intersection_of_the_actual_legs() {
    let (mut e, create) = network();
    let chain = e.execute("object.create.chain", &create).unwrap();
    assert_eq!(chain["kind"], "chain");
    assert_eq!(chain["definition"], create["definition"]);
    let query = json!({"name":"Relay","includeTransitions":true});
    let revision = e.scene_revision();
    let original = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let out = e.execute("chain.access", &query).unwrap();
    assert_eq!(revision, e.scene_revision());
    assert_eq!(original, e.require_scenario().unwrap().to_json_bytes().unwrap());
    assert!(e.require_scenario().unwrap().timeline_views().is_empty());
    assert_eq!(out["chain"]["objectId"], chain["objectId"]);
    assert_eq!(out["chain"]["strands"][0]["connectionNumbers"], json!([2, 1]));
    assert!(out["chain"]["complete"]["count"].as_u64().unwrap() > 0);
    assert_eq!(out["chain"]["complete"], out["intervalReport"]["all"]);
    assert_eq!(out["chain"]["complete"], out["chain"]["strands"][0]["access"]);
    assert_eq!(out["chain"]["sourceSetSha256"], out["intervalReport"]["sourceSetSha256"]);
    e.execute("timeline.set", &json!({"view":out["view"]})).unwrap();
    let snapshot = e.execute("timeline.compute", &query).unwrap();
    assert_eq!(snapshot["tracks"], out["tracks"]);
    assert_eq!(snapshot["intervalReport"], out["intervalReport"]);
    assert!(e.execute("chain.access", &json!({"name":"Relay","includeTransitions":null})).is_err());
}

#[test]
fn graph_errors_are_transactional_and_cannot_be_restored_from_disk() {
    let (mut e, create) = network();
    let chain = e.execute("object.create.chain", &create).unwrap();
    let before = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let def = &create["definition"];
    let links = &def["connections"];
    let back = json!({"fromId":def["endId"],"toId":def["startId"],"filters":{"los":true}});
    let dangling = json!({"fromId":def["startId"],"toId":999999,"filters":{"los":true}});
    let mut no_los = links.clone();
    no_los[1]["filters"] = json!({});
    for bad in [
        json!([]),
        json!([links[0]]),
        json!([links[1], links[0], back]),
        json!([links[1], links[0], links[0]]),
        json!([links[1], links[0], dangling]),
        no_los,
        json!(vec![links[0].clone(); 9]),
        json!([1]),
        Value::Null,
    ] {
        let mut input = create.clone();
        input["definition"]["connections"] = bad;
        assert!(e.execute("chain.set", &input).is_err(), "{input}");
        let mut archive: Value = serde_json::from_slice(&before).unwrap();
        archive["chains"][0]["definition"] = input["definition"].clone();
        assert!(stkcraft_scenario::Scenario::from_json_bytes(&serde_json::to_vec(&archive).unwrap()).is_err(), "{archive}");
    }
    assert_eq!(before, e.require_scenario().unwrap().to_json_bytes().unwrap());
    assert!(e.execute("object.create.constellation", &json!({"name":"Group","memberIds":[chain["objectId"]]})).is_err());
    for id in ["object.state", "object.visible"] {
        assert!(e.execute(id, &json!({"name":"Relay"})).is_err());
    }
    e.execute("object.rename", &json!({"name":"East","newName":"Renamed"})).unwrap();
    let saved = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let mut restored = Engine::new();
    restored.scenario = Some(stkcraft_scenario::Scenario::from_json_bytes(&saved).unwrap());
    let info = json!({"name":"Relay"});
    assert_eq!(restored.execute("object.info", &info).unwrap(), chain);
    restored.execute("object.remove", &json!({"name":"Renamed"})).unwrap();
    assert!(restored.execute("object.info", &info).is_err());
    restored.execute("edit.undo", &Value::Null).unwrap();
    assert_eq!(restored.execute("object.info", &info).unwrap(), chain);
}
