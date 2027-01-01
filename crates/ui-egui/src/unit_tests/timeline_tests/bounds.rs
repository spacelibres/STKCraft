//! Input files are the archived P2aw Rust / read-only MCP responses.
use super::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[path = "bounds/difference.rs"]
mod difference;
#[path = "bounds/duration.rs"]
mod duration;
#[path = "bounds/grouping.rs"]
mod grouping;
#[path = "bounds/ordinal.rs"]
mod ordinal;
#[path = "bounds/schedule.rs"]
mod schedule;

#[test]
fn ordered_matm_filters_follow_the_solve() {
    use stkcraft_scenario::timeline::TrackFilters;
    // Constraint arrays from P2aw clip.json, MATM rows 3 and 4.
    let plain = TrackFilters { los: true, ..Default::default() };
    let elevated = TrackFilters { min_elevation_deg: Some(5.), ..plain.clone() };
    let first = json!({"access":{"constraints":["los"]}});
    let mut second = json!({"access":{"constraints":[{"type":"minElevation","minElevationDeg":5.0},"los"]}});
    assert!(plain.matches_access_context(&first) && elevated.matches_access_context(&second));
    assert!(!plain.matches_access_context(&second) && !elevated.matches_access_context(&first));
    second["access"]["constraints"].as_array_mut().unwrap().reverse();
    assert!(!elevated.matches_access_context(&second));
}

fn capture(tag: &str) -> (StkApp, egui::Context, Value) {
    let root = PathBuf::from(std::env::var_os("STKCRAFT_P2AW_DIR").unwrap());
    let hash = match tag {
        "clip" => "794b41af9924aee1b6b939274d4a30a446426915c460f5f94dd40cd56b235f96",
        "first" => "62a7d2e6d5846edf7c5a987a85c9ec5ee3b5b4349cafbbbdc659665d0fd1806e",
        "europe" => "28fbd4ecb19b791fcf2bc6ec47b15cb6e30c7f83021d43b714e6645b9d971e95",
        "cio" => "a51b51ee6f2d0066f1c68ac065c8547d118a480d52a5721f1cecd47064beeedf",
        _ => panic!("unknown capture"),
    };
    let bytes = std::fs::read(root.join(format!("{tag}.json"))).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), hash);
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    let mut e = Engine::new();
    let project = if tag == "cio" {
        e.bind_cio_directory(&PathBuf::from(std::env::var_os("STKCRAFT_CIO_DIR").unwrap())).unwrap();
        PathBuf::from(std::env::var_os("STKCRAFT_ISS_CIO_PROJECT").unwrap())
    } else {
        let mut paths = std::fs::read_dir(&root).unwrap().map(|item| item.unwrap().path()).filter(|path| {
            path.extension().is_some_and(|ext| ext == "stkcraft") && path.file_name().unwrap().to_string_lossy().starts_with(&format!("case-{tag}-"))
        });
        let project = paths.next().unwrap();
        assert!(paths.next().is_none(), "ambiguous project");
        project
    };
    e.execute("scenario.load", &json!({"path":project})).unwrap();
    e.execute(
        "eop.load",
        &json!({"path":std::env::var("STKCRAFT_IERS_A").unwrap(),"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961"}),
    )
    .unwrap();
    let mut app = StkApp::new(Arc::new(Mutex::new(e)));
    app.language = Language::En;
    app.windows.timeline = true;
    app.timeline.view_name = data["view"]["name"].as_str().unwrap().into();
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.);
    (app, ctx, data)
}

fn publish(app: &mut StkApp, data: Value) {
    let rev = app.engine.lock().unwrap().scene_revision().unwrap();
    app.finish_timeline_view(Ok((data, rev)), None);
}

#[test]
#[ignore = "requires the P2aw clip project, response and IERS A"]
fn swapped_filters_cannot_replace_published_sources() {
    let (mut app, _, mut data) = capture("clip");
    publish(&mut app, data.clone());
    assert_eq!(app.timeline.view_status, "View recomputed");
    let original = app.displayed_access(&app.engine.lock().unwrap(), false).unwrap().events.clone();
    data["tracks"].as_array_mut().unwrap().swap(2, 3);
    publish(&mut app, data);
    assert!(
        Arc::ptr_eq(&original, &app.displayed_access(&app.engine.lock().unwrap(), false).unwrap().events),
        "same endpoints with different filters were published"
    );
    assert_ne!(app.timeline.view_status, "View recomputed");
}

#[test]
#[ignore = "requires the P2aw clip project, response and IERS A"]
fn clock_and_keyboard_follow_the_current_source_and_combined_windows() {
    let (mut app, ctx, data) = capture("clip");
    publish(&mut app, data.clone());
    assert_eq!(app.timeline.view_status, "View recomputed");
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":818.5})).unwrap();
    frame(&mut app, &ctx, vec![]);
    mark_key(&mut app, &ctx, egui::Key::B, egui::Modifiers::NONE);
    let fixed = frame(&mut app, &ctx, vec![]);
    assert!(fixed.has("60000000000"), "no native TAI duration for the double clip");
    assert!(!fixed.has("Search radius"));
    app.run_command("ui.timeline.next");
    let ziml = frame(&mut app, &ctx, vec![]);
    for v in ["457764", "915527", "41257324219", "41257781982", "41258239746", "Source elevation mask"] {
        assert!(ziml.has(v), "{v}");
    }
    app.run_command("ui.timeline.down");
    assert!(frame(&mut app, &ctx, vec![]).has("457764"));
    app.run_command("ui.timeline.next");
    assert!(!frame(&mut app, &ctx, vec![]).has("457764"));
    app.run_command("ui.timeline.intervals");
    app.run_command("ui.timeline.any");
    let union = frame(&mut app, &ctx, vec![]);
    assert!(!union.has("Search radius") && !union.has("Window bounds"));
    assert!(union.has("Window sources #1"), "no provenance for the union");
    assert!(union.has("Within window 1/1") && union.has("49098742218018 ns"));
    assert!(union.has("Distinct objects — → 2") && union.has("Track count — → 3"));
    assert!(union.has("4c2f1d296c") && union.has("a481f18e9f"));
    assert!(union.has("L3 MATM") && union.has("L4 MATM"));
    mark_key(&mut app, &ctx, egui::Key::B, egui::Modifiers::NONE);
    assert!(!frame(&mut app, &ctx, vec![]).has("Window sources #1"));
    app.run_command("ui.timeline.all");
    assert!(app.timeline_command("bounds"));
    let all = frame(&mut app, &ctx, vec![]);
    assert!(all.has("49098742218018 ns") && !all.has("Within window"));
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":819.})).unwrap();
    assert!(!frame(&mut app, &ctx, vec![]).has("Window sources #1"));
    assert!(!app.timeline_command("bounds"));
    app.engine.lock().unwrap().execute("time.set", &json!({"minutes":818.5})).unwrap();
    app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":30.})).unwrap();
    assert!(!app.timeline_command("bounds"));
    assert!(!frame(&mut app, &ctx, vec![]).has("Window sources #1"));
}

#[test]
#[ignore = "requires P2aw ISS projects and results, IERS A, CIO and STKCRAFT_ISS_CIO_PROJECT"]
fn all_native_windows_match_the_read_only_mcp_captures() {
    let mut totals = [0; 4];
    let tick = |v: &Value| i128::from(v["seconds"].as_i64().unwrap()) * 1_000_000_000 + i128::from(v["nanoseconds"].as_u64().unwrap());
    for tag in ["first", "clip", "europe", "cio"] {
        let (mut app, ctx, data) = capture(tag);
        let name = app.timeline.view_name.clone();
        let actual = app.engine.lock().unwrap().execute("timeline.compute", &json!({"name":name,"anchorId":1,"minimumObjects":2})).unwrap();
        assert!(actual == data, "{tag} changed relative to P2aw");
        publish(&mut app, actual);
        assert_eq!(app.timeline.view_status, "View recomputed");
        let rows = data["tracks"].as_array().unwrap();
        let first = data["view"]["selected"].as_u64().unwrap() as usize;
        let mut open = false;
        for offset in 0..rows.len() {
            if offset > 0 {
                mark_key(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::ALT);
            }
            let track = &rows[(first + offset) % rows.len()];
            let access = &track["stateContext"]["access"];
            let pin = access["contextSha256"].as_str().unwrap();
            let raw = access["events"].as_array().unwrap();
            totals[0] += 1;
            {
                let e = app.engine.lock().unwrap();
                let proof = app.displayed_access(&e, false).unwrap().evidence.as_ref().unwrap();
                assert_eq!(proof.context_sha256(), pin);
                assert_eq!(proof.events().len(), raw.len());
                for (native, item) in proof.events().iter().zip(raw) {
                    totals[1] += 1;
                    for (edge, side) in [(&native.start, "start"), (&native.stop, "stop")] {
                        let t = &item[side]["tai"];
                        let expected = ["lower", "estimate", "upper"].map(|field| tick(&t[field]));
                        assert_eq!(edge.tai.map(|t| t.tai_nanoseconds()), expected);
                        if let Some(r) = edge.radius_ns {
                            totals[2] += 1;
                            assert_eq!(r, expected[1].abs_diff(expected[0]).max(expected[2].abs_diff(expected[1])));
                        } else {
                            totals[3] += 1;
                            assert_eq!(expected, [expected[1]; 3]);
                        }
                    }
                    let (a, b) = (&item["start"]["tai"], &item["stop"]["tai"]);
                    for (v, left, right) in
                        [(native.min_ns, "upper", "lower"), (native.estimate_ns, "estimate", "estimate"), (native.max_ns, "lower", "upper")]
                    {
                        assert_eq!(v, tick(&b[right]).abs_diff(tick(&a[left])));
                    }
                }
            }
            if raw.is_empty() {
                assert!(!app.timeline_command("bounds"));
                let view = frame(&mut app, &ctx, vec![]);
                assert!(view.has("No access intervals") && !view.has("Window bounds #"));
            }
            for (i, w) in track["windows"].as_array().unwrap().iter().enumerate() {
                let mid = w["startMinutes"].as_f64().unwrap().midpoint(w["endMinutes"].as_f64().unwrap());
                app.engine.lock().unwrap().execute("time.set", &json!({"minutes":mid})).unwrap();
                if !open {
                    mark_key(&mut app, &ctx, egui::Key::B, egui::Modifiers::NONE);
                    open = true;
                }
                let frame = frame(&mut app, &ctx, vec![]);
                assert!(frame.has(&format!("Window bounds #{}", i + 1)) && frame.has(pin), "{tag} {offset} {i}");
                assert!(frame.has(raw[i]["duration"]["estimateNs"].as_str().unwrap()));
            }
        }
        println!("NATIVE {tag} tracks={} windows={} equal=true", rows.len(), rows.iter().map(|r| r["count"].as_u64().unwrap()).sum::<u64>());
    }
    assert_eq!(totals, [15, 48, 89, 7]);
}

#[test]
#[ignore = "requires P2aw ISS projects and results, IERS A and CIO"]
fn bounds_follow_selection_replay_and_scene_edits() {
    for tag in ["cio", "clip", "europe"] {
        let (mut app, ctx, data) = capture(tag);
        publish(&mut app, data.clone());
        let selected = data["view"]["selected"].as_u64().unwrap() as usize;
        let source = &data["tracks"][selected];
        let pin = source["stateContext"]["access"]["contextSha256"].as_str().unwrap();
        let w = &source["windows"][0];
        let mid = w["startMinutes"].as_f64().unwrap().midpoint(w["endMinutes"].as_f64().unwrap());
        app.engine.lock().unwrap().execute("time.set", &json!({"minutes":mid})).unwrap();
        frame(&mut app, &ctx, vec![]);
        let button = frame(&mut app, &ctx, vec![]).position("Window bounds");
        click(&mut app, &ctx, button);
        let open = frame(&mut app, &ctx, vec![]);
        assert!(open.has("Window bounds #1"), "no bounds on {tag}");
        assert!(open.has(pin), "{tag} missing digest");
        assert!(open.has(source["stateContext"]["access"]["events"][0]["duration"]["estimateNs"].as_str().unwrap()));
        click(&mut app, &ctx, button);
        assert!(!frame(&mut app, &ctx, vec![]).has(pin));
        app.run_command("ui.timeline.bounds");
        assert!(frame(&mut app, &ctx, vec![]).has(pin));
        if tag == "clip" {
            mark_key(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::ALT);
            assert!(frame(&mut app, &ctx, vec![]).has("457764"));
            app.run_command("ui.timeline.replay");
            crate::tests::finish_panel_analysis(&mut app);
            assert_eq!(app.timeline.view_status, "View recomputed");
            app.run_command("ui.timeline.views");
            let reset = frame(&mut app, &ctx, vec![]);
            assert!(reset.has(pin) && !reset.has("457764"));
        } else {
            app.engine.lock().unwrap().execute("time.set", &json!({"minutes":0.})).unwrap();
            assert!(!frame(&mut app, &ctx, vec![]).has("Window bounds #1"));
            app.engine.lock().unwrap().execute("time.set", &json!({"minutes":mid})).unwrap();
            assert!(frame(&mut app, &ctx, vec![]).has("Window bounds #1"));
        }
        app.engine.lock().unwrap().execute("access.settings", &json!({"stepSeconds":30.})).unwrap();
        let stale = frame(&mut app, &ctx, vec![]);
        assert!(!stale.has(pin) && !stale.has("Window bounds #1"));
        assert!(!app.timeline_command("bounds"));
    }
}
