use super::*;
use crate::panel::workspace::Catalog;
use stkcraft_engine::{
    Engine,
    compute::{Access, ComputeClient, LocalClient, PROTOCOL_VERSION, Request},
};

fn relay() -> (View, Request, Engine) {
    let mut e = Engine::new();
    e.execute("scenario.sample", &Value::Null).unwrap();
    for (name, lon) in [("West", -3.), ("East", 11.)] {
        e.execute("object.create.facility", &json!({"name":name,"body":"earth","lat":30.,"lon":lon,"height":0.})).unwrap();
    }
    e.execute("scenario.set", &json!({"startMinutes":96.,"stopMinutes":210.})).unwrap();
    let id = |name| e.require_scenario().unwrap().object(name).unwrap().id();
    let (a, b, c, d) = (id("West"), id("ISS (ZARYA)"), id("East"), id("GPS BIIR-5"));
    let edges = [(a, b), (b, c), (a, d), (d, c)].map(|(from, to)| json!({"fromId":from,"toId":to,"filters":{"los":true}}));
    e.execute("object.create.chain", &json!({"name":"Relay","definition":{"startId":a,"endId":c,"connections":edges}})).unwrap();
    let params = json!({"name":"Relay","includeTransitions":true,"durationOrder":"longest"});

    let mut v = View { scene: e.execute("scenario.info", &json!({})).unwrap(), ..View::default() };
    Catalog::read(&e.execute("object.list", &json!({})).unwrap()).unwrap().install(&mut v);
    let snapshot = LocalClient::new(&mut e, Access::ReadOnly).unwrap().snapshot();
    v.snapshot = Some(snapshot.clone());
    let req = Request { protocol_version: PROTOCOL_VERSION, request_id: 1, expected: snapshot, method: "chain.access".into(), params };
    (v, req, e)
}

#[test]
fn standalone_chain_binds_the_checked_result_without_a_saved_timeline() {
    let (mut v, req, mut e) = relay();
    let data = e.execute("chain.access", &req.params).unwrap();
    assert_eq!(v.views.len(), 1, "the project has a saved chain but no manually duplicated view");
    v.publish(&req, data, None, false).unwrap();
    assert!(v.layout().contains("data-cmd=\"chain-mode\""));
}

#[test]
fn chain_results_remain_bound_to_the_graph_and_are_atomic_on_rejection() {
    let (mut v, mut req, mut e) = relay();
    let schema = e.param_schema("chain.access").unwrap();
    assert_eq!(v.compute_params(&schema, None), Some(req.params.clone()));
    assert!(v.compute_params(&json!({}), None).is_none());
    assert!(v.compute_params(&schema, Some(Default::default())).is_none());
    let data = e.execute("chain.access", &req.params).unwrap();
    v.publish(&req, data.clone(), None, false).unwrap();
    let bytes = v.bytes.clone();
    let file = v.download_name().unwrap();
    // Same label, distinct saved timeline. The selected position must control the request.
    v.views.push(data["view"].clone());
    v.pick = 1;
    assert_eq!(v.compute_method(), "timeline.compute");
    assert!(v.publish(&req, data.clone(), None, false).is_err());
    req.method = "timeline.compute".into();
    assert!(v.publish(&req, data.clone(), None, false).is_err());
    v.pick = 0;
    assert!(v.publish(&req, data.clone(), None, false).is_err());
    req.method = "chain.access".into();
    req.expected.revision += 1;
    assert!(v.publish(&req, data.clone(), None, false).is_err());
    req.expected.revision -= 1;
    for path in [
        "/chain/objectId",
        "/chain/contextSha256",
        "/chain/routing/segments/0/strandNumber",
        "/chain/strands/0/nodeIds",
        "/tracks/0/stateContext",
        "/view/tracks/0/toId",
        "/chain/complete/totalNs",
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(path).unwrap() = Value::Null;
        assert!(v.publish(&req, bad, None, false).is_err(), "{path}");
    }
    let mut extra = data.clone();
    extra["chain"]["frame"] = json!({});
    assert!(v.publish(&req, extra, None, false).is_err());
    assert_eq!(v.bytes, bytes);
    assert_eq!(v.download_name(), Some(file));
    v.snapshot.as_mut().unwrap().scenario_revision += 1;
    assert!(v.chain_links().is_empty());
    assert!(v.download_name().is_none());
    v.clear();
    assert!(v.route.is_none());
}

#[test]
fn web_links_and_desktop_frames_agree_on_original_and_sampled_edges() {
    use stkcraft_engine::intervals::{ChainMode, DurationOrder, StrandGrid, checked_chain_playback};
    let (mut v, mut req, mut e) = relay();
    let schema = e.param_schema("chain.access").unwrap();
    assert!(!v.chain_action("chain-step", None, Some(3)));
    assert!(v.chain_action("chain-grid", None, None));
    for n in [0, 86401, usize::MAX] {
        assert!(!v.chain_action("chain-step", None, Some(n)));
    }
    assert!(v.chain_action("chain-step", None, Some(300)));
    v.busy = true;
    assert!(!v.chain_action("chain-edges", None, None));
    v.busy = false;
    let mut comparisons = 0;
    for (cmd, order) in [("chain-short", DurationOrder::Shortest), ("chain-long", DurationOrder::Longest)] {
        assert!(v.chain_action(cmd, None, None));
        for edges in [false, true] {
            if edges {
                assert!(v.chain_action("chain-edges", None, None));
            }
            req.params = v.compute_params(&schema, None).unwrap();
            let data = e.execute("chain.access", &req.params).unwrap();
            let grid = StrandGrid { step_ns: 300_000_000_000, include_edges: edges };
            let c = e.require_scenario().unwrap().chains().first().unwrap();
            let desktop = checked_chain_playback(c, &data, order, Some(grid)).unwrap();
            v.publish(&req, data.clone(), Some(1), true).unwrap();
            let mut bad = data;
            bad["chain"]["sampling"]["segments"][0]["validUntilNs"] = json!("0");
            assert!(v.publish(&req, bad, None, false).is_err());
            let board = v.board();
            assert_eq!(board.matches("data-cmd=\"chain-mode\"").count(), 3);
            assert_eq!(board.contains("class=\"expired\""), !edges);
            let sampled = desktop.route().sampling.as_ref().unwrap();
            let mut ticks = vec![5760000000000_i128, 6040000000000, 12600000000000];
            for s in &sampled.samples {
                ticks.extend([s.offset_ns - 1, s.offset_ns, s.offset_ns + 1]);
            }
            for &end in &sampled.valid_until_ns {
                ticks.extend([end - 1, end, end + 1]);
            }
            ticks.retain(|&t| (5760000000000..=12600000000000).contains(&t));
            for (lane, mode) in [("all", ChainMode::All), ("route", ChainMode::Continuous), ("grid", ChainMode::Sampled)] {
                assert!(v.chain_action("chain-clip", Some(lane), Some(0)));
                assert!(!v.chain_action("chain-clip", Some(lane), Some(usize::MAX)));
                for &t in &ticks {
                    v.model.as_mut().unwrap().seek(t as f64 / 60e9, 0);
                    let expected = desktop.frame_at_ns(t, mode).unwrap();
                    let links = v.chain_links().into_iter().map(|(a, b, _)| (a as u32, b as u32)).collect::<Vec<_>>();
                    assert_eq!(links, expected.links, "{mode:?} {t}");
                    comparisons += 1;
                }
            }
            if edges {
                assert!(v.chain_action("chain-edges", None, None));
            }
        }
    }
    assert!(comparisons > 800);
    assert!(v.chain_action("chain-clip", Some("all"), Some(0)));
    let links = v.chain_links();
    assert_eq!(links.len(), 4);
    assert!(v.model.as_mut().unwrap().move_selected(false));
    assert_eq!(v.chain_links(), links);
    v.model.as_mut().unwrap().visible[0] = false;
    assert_eq!(v.chain_links().len(), 3);
    v.model.as_mut().unwrap().solo = Some(1);
    assert_eq!(v.chain_links().len(), 1);
    v.space.hidden.insert(links[1].0);
    assert!(v.chain_links().is_empty());
    v.space.hidden.clear();
    assert!(v.chain_action("chain-mode", Some("all"), None));
    assert!(v.chain_links().is_empty());
    assert!(!v.chain_action("chain-mode", Some("other"), None));
    println!("compared {comparisons} browser and desktop frames");
}

#[test]
fn lighting_playback_follows_one_clock_without_changing_access_evidence() {
    let (mut v, chain, mut e) = relay();
    let id = u64::from(e.require_scenario().unwrap().object("ISS (ZARYA)").unwrap().id());
    assert!(v.choose_object(id));
    assert!(v.lighting_request(true).is_none());
    v.lighting_supported = true;
    let mut req = Request {
        protocol_version: PROTOCOL_VERSION,
        request_id: 2,
        expected: chain.expected.clone(),
        method: "report.preview".into(),
        params: v.lighting_request(true).unwrap(),
    };
    let report = e.execute(&req.method, &req.params).unwrap();
    let views = std::mem::take(&mut v.views);
    v.publish(&req, report.clone(), None, false).unwrap();
    assert!(v.model.is_none() && v.space.windows.timeline);
    assert!(!v.header().contains("id=\"view\""));
    let html = v.layout();
    assert_eq!(html.matches("row lighting").count(), 3);
    assert_eq!(html.matches("data-cmd=\"light-clip\"").count(), report["count"].as_u64().unwrap() as usize);
    let at = v.light_display().unwrap().play.clips[0].center();
    v.playing = true;
    assert!(v.light_seek(0) && !v.playing);
    assert_eq!(v.moment().unwrap().minutes, at);
    assert_eq!(v.space.selected, Some(id));
    assert!(v.space.frame.is_none());
    let clock = v.light.as_mut().unwrap().solo.as_mut().unwrap();
    clock.seek(at, 3);
    assert!(clock.left <= at && at <= clock.left + clock.span());
    let display = v.light_display().unwrap();
    assert!(display.phase_label(at).unwrap().contains('≈'));
    assert!(display.phase_label(-1e8).is_none());
    v.close_lighting();
    assert!(v.light_display().is_none());
    assert_eq!(v.moment().unwrap().minutes, at);
    v.publish(&req, report.clone(), None, false).unwrap();
    v.views = views;
    let access = e.execute("chain.access", &chain.params).unwrap();
    v.publish(&chain, access, None, false).unwrap();
    assert!(v.light_display().unwrap().solo.is_none());
    assert_eq!(v.model.as_ref().unwrap().cursor, at);
    let file = v.download_name().unwrap();
    let previous = v.bytes.clone();
    assert!(v.choose_object(id));
    v.publish(&req, report.clone(), None, false).unwrap();
    let original = v.light_display().unwrap().play.digest.clone();
    assert!(v.light_seek(0) && !v.light_seek(usize::MAX));
    assert_eq!(v.download_name().unwrap(), file);
    assert_eq!(v.bytes, previous);
    assert_eq!(v.moment().unwrap().minutes, at);
    let mut wrong = report.clone();
    wrong["stateContext"]["loadedKernelSetSha256"] = json!("0".repeat(64));
    assert!(v.publish(&req, wrong, None, false).is_err());
    req.expected.scenario_revision += 1;
    assert!(v.publish(&req, report.clone(), None, false).is_err());
    req.expected = chain.expected;
    assert!(v.choose_object(u64::from(e.require_scenario().unwrap().object("West").unwrap().id())));
    assert!(v.lighting_request(true).is_none());
    assert!(v.publish(&req, report, None, false).is_err());
    assert_eq!(v.light_display().unwrap().play.digest, original);
    v.snapshot.as_mut().unwrap().revision += 1;
    assert!(v.light_display().is_none() && !v.light_seek(0));
    v.clear();
    assert!(v.light.is_none());
}

#[test]
fn lighting_constraint_timeline_binds_phase_and_source_across_the_web_boundary() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine.execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":180.})).unwrap();
    let id = |name| engine.require_scenario().unwrap().object(name).unwrap().id();
    let tracks: Vec<_> = ["directSun", "penumbra", "umbra"]
        .iter()
        .enumerate()
        .map(|(i, c)| {
            json!({
        "fromId":id("ISS (ZARYA)"),"toId":id("GPS BIIR-5"),"swatch":i,"visible":true,
        "filters":{"lighting":{"from":c,"sunSource":"analyticPreview"}}})
        })
        .collect();
    engine.execute("timeline.set", &json!({"view":{"name":"Light","tracks":tracks,"compact":false,"selected":0,"left":0.,"zoomPower":0}})).unwrap();
    let scene = engine.execute("scenario.info", &json!({})).unwrap();
    let snapshot = LocalClient::new(&mut engine, Access::ReadOnly).unwrap().snapshot();
    let data = engine.execute("timeline.compute", &json!({"name":"Light","includeTransitions":true})).unwrap();
    let parse = |v: &Value| Timeline::parse(v, &data["view"], &scene, &snapshot, None);
    let live = parse(&data).unwrap();
    assert_eq!(live.tracks.len(), 3);
    let mut page = View { scene: scene.clone(), views: vec![data["view"].clone()], snapshot: Some(snapshot.clone()), ..View::default() };
    let req = Request {
        protocol_version: PROTOCOL_VERSION,
        request_id: 1,
        expected: snapshot.clone(),
        method: "timeline.compute".into(),
        params: json!({"name":"Light","includeTransitions":true}),
    };
    page.publish(&req, data.clone(), None, false).unwrap();
    let html = page.layout();
    for phase in ["日照", "半影", "本影"] {
        assert!(html.contains(&format!("起点 · {phase} · 低精度光照预览")));
    }
    let mut wrong = data.clone();
    wrong["tracks"][0]["stateContext"]["access"]["constraints"][0]["condition"] = json!("umbra");
    assert!(parse(&wrong).is_none());
}

#[test]
fn access_angles_reject_changed_axis_in_a_saved_web_track() {
    let mut e = Engine::new();
    e.execute("scenario.sample", &Value::Null).unwrap();
    e.execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":30.})).unwrap();
    e.execute("object.create.facility", &json!({"name":"Site","body":"earth","lat":47.,"lon":15.,"height":0.})).unwrap();
    let id = |name| e.require_scenario().unwrap().object(name).unwrap().id();
    let track = json!({"fromId":id("Site"),"toId":id("ISS (ZARYA)"),"swatch":0,"visible":true,
        "filters":{"fromAzimuthDeg":[350.,10.],"toAzimuthDeg":[0.,360.],"lighting":{"fromGroundElevationDeg":[-12.,90.],"sunSource":"analyticPreview"}}});
    e.execute("timeline.set", &json!({"view":{"name":"Az","tracks":[track],"compact":false,"selected":0,"left":0.,"zoomPower":0}})).unwrap();
    let scene = e.execute("scenario.info", &Value::Null).unwrap();
    let snapshot = LocalClient::new(&mut e, Access::ReadOnly).unwrap().snapshot();
    let params = json!({"name":"Az","includeTransitions":true});
    let data = e.execute("timeline.compute", &params).unwrap();
    let req = Request { protocol_version: PROTOCOL_VERSION, request_id: 1, expected: snapshot.clone(), method: "timeline.compute".into(), params };
    let mut page = View { scene: scene.clone(), views: vec![data["view"].clone()], snapshot: Some(snapshot.clone()), ..View::default() };
    page.publish(&req, data.clone(), None, false).unwrap();
    let html = page.layout();
    for hint in ["起点 · 方位角 350° → 0° → 10°", "终点 · 方位角 0° – 360°", "起点 · 地面太阳高度角 -12° – 90°", "低精度光照预览"]
    {
        assert!(html.contains(hint), "{hint}");
    }
    let mut wrong = data.clone();
    wrong["tracks"][0]["stateContext"]["access"]["geometry"]["angles"]["site"] = json!("swapped");
    assert!(Timeline::parse(&wrong, &data["view"], &scene, &snapshot, None).is_none());
}

#[test]
fn access_time_web_track_checks_cut_evidence_and_displays_both_filters() {
    let mut e = Engine::new();
    e.execute("scenario.sample", &Value::Null).unwrap();
    e.execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":30.})).unwrap();
    let id = |name| e.require_scenario().unwrap().object(name).unwrap().id();
    let track = json!({"fromId":id("ISS (ZARYA)"),"toId":id("GPS BIIR-5"),"swatch":0,"visible":true,
        "filters":{"temporal":[{"type":"intervals","endpoint":"to","action":"exclude","windowsMinutes":[[0.25,0.251]]},{"type":"duration","endpoint":"from","minSeconds":1.}]}});
    e.execute("timeline.set", &json!({"view":{"name":"Shift","tracks":[track],"compact":false,"selected":0,"left":0.,"zoomPower":0}})).unwrap();
    let scene = e.execute("scenario.info", &Value::Null).unwrap();
    let snapshot = LocalClient::new(&mut e, Access::ReadOnly).unwrap().snapshot();
    let params = json!({"name":"Shift","includeTransitions":true});
    let data = e.execute("timeline.compute", &params).unwrap();
    let req = Request { protocol_version: PROTOCOL_VERSION, request_id: 1, expected: snapshot.clone(), method: "timeline.compute".into(), params };
    let mut page = View { scene: scene.clone(), views: vec![data["view"].clone()], snapshot: Some(snapshot.clone()), ..View::default() };
    page.publish(&req, data.clone(), None, false).unwrap();
    let html = page.layout();
    for hint in ["终点 · 排除", "起点 · 持续时间", "0.251"] {
        assert!(html.contains(hint), "{hint}");
    }
    let mut wrong = data.clone();
    wrong["tracks"][0]["stateContext"]["access"]["temporal"]["cuts"] = json!(1);
    assert!(Timeline::parse(&wrong, &data["view"], &scene, &snapshot, None).is_none());
    assert!(page.detail().contains("data-cmd=\"intervals\""));
    let original = page.download_name().unwrap();
    let (filename, text) = page.interval_download().unwrap();
    assert!(filename.ends_with(".int"));
    let reimport = |e: &mut Engine, s: &str| e.execute("access.intervals.import", &json!({"text":s,"action":"include","endpoint":"from"})).unwrap();
    assert_eq!(reimport(&mut e, &text)["constraint"]["windowsMinutes"], json!([[0., 0.25], [0.251, 30.]]));
    let filter = |ns| stkcraft_compute_api::timeline::durations::DurationFilter::new(Some(ns), None).unwrap();
    assert!(page.model.as_mut().unwrap().project_duration(Some(filter(16_000_000_000)), None, None));
    let filtered = page.interval_download().unwrap().1;
    assert_eq!(reimport(&mut e, &filtered)["constraint"]["windowsMinutes"], json!([[0.251, 30.]]));
    assert_eq!(page.download_name().unwrap(), original);
    assert!(page.model.as_mut().unwrap().project_duration(Some(filter(2_000_000_000_000)), None, None));
    assert!(page.interval_download().is_none());
    assert!(page.model.as_mut().unwrap().project_duration(None, None, None));
    page.snapshot.as_mut().unwrap().revision += 1;
    assert!(page.interval_download().is_none());
}
