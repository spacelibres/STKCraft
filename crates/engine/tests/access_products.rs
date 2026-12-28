//! Access product contracts. Geometric edge cases exercise the renderer only.
use serde_json::{Value, json};
use stkcraft_engine::Engine;

fn session() -> Engine {
    let mut e = Engine::new();
    assert!(e.execute("scenario.demo", &Value::Null).is_ok());
    e
}

fn folder(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("access-{name}-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    assert!(std::fs::create_dir(&path).is_ok());
    path
}

#[test]
fn access_charts_keep_scale_labels_in_small_and_large_domains() {
    let mut e = session();
    let dir = folder("scales");
    let file = dir.join("access.svg");
    let mut p = json!({"kind":"access","windows":[{"start":0,"end":1}],"fromMinutes":0,"toMinutes":1440,"path":file,
        "format":"svg","width":640,"height":200});
    e.execute("report.chart", &p).unwrap();
    let svg = std::fs::read_to_string(&file).unwrap();
    assert!(svg.contains("86340.000 S GAP"));
    for (dimension, value) in [("width", 319), ("height", 199)] {
        let mut bad = p.clone();
        bad[dimension] = json!(value);
        assert!(e.execute("report.chart", &bad).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), svg);
    }
    p["fromMinutes"] = json!(22.);
    p["toMinutes"] = json!(22.000001);
    p["windows"] = json!([{"start":22.0000001,"end":22.0000009}]);
    p["width"] = json!(320);
    let reply = e.execute("report.chart", &p).unwrap();
    let svg = std::fs::read_to_string(&file).unwrap();
    assert!(svg.contains("TAI S FROM") && svg.contains("6.00E-5"));
    let digest = reply["intervalSummary"]["tableSha256"].as_str().unwrap().to_ascii_uppercase();
    assert!(svg.contains(&digest[..32]) && svg.contains(&digest[32..]));
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn access_spans_keep_both_outer_gaps_and_subpixel_edges() {
    let mut e = session();
    let mut p = json!({"kind":"access","fromMinutes":-2.0,"toMinutes":6.0,"format":"csv",
        "windows":[{"start":-1,"end":0},{"start":0,"end":1},{"start":3.00001,"end":3.00002}]});
    let r = e.execute("report.generate", &p).unwrap();
    assert_eq!(r["samples"][0], json!({"window":1,"startMinutes":-1.,"endMinutes":0.,"durationMinutes":1.}));
    assert_eq!(r["samples"][2]["endMinutes"], 3.00002);
    assert_eq!(r["intervalSummary"]["gapCount"], 3);
    let summary = &r["intervalSummary"];
    assert_eq!(summary["algorithm"], "access-intervals-tai-v2");
    assert_eq!(summary["formula"]["id"], "access.interval.accumulate");
    assert_eq!(summary["spanNs"], "480000000000");
    assert_eq!(summary["accessNs"], "120000600000");
    assert_eq!(summary["gapNs"], "359999400000");
    assert!(r["content"].as_str().unwrap().contains("accessNs=120000600000 gapNs=359999400000 spanNs=480000000000"));
    assert_eq!(r["intervalSummary"]["fromMinutes"], -2.);
    assert_eq!(r["intervalSummary"]["toMinutes"], 6.);
    let total = |k: &str| r["intervalSummary"][k].as_f64().unwrap();
    assert!((total("accessSeconds") + total("gapSeconds") - 480.).abs() < 1e-11);
    let digest = r["intervalSummary"]["tableSha256"].as_str().unwrap();
    assert_eq!(digest.len(), 64);
    let csv = r["content"].as_str().unwrap();
    assert!(csv.contains("source=supplied") && csv.contains("eopSource=unverified") && csv.contains(digest));
    let dir = folder("span");
    let path = dir.join("span.svg");
    p["path"] = json!(path);
    p["width"] = json!(960);
    p["height"] = json!(300);
    p["format"] = json!("svg");
    let chart = e.execute("report.chart", &p).unwrap();
    assert_eq!(chart["intervalSummary"], r["intervalSummary"]);
    let svg = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    assert!(svg.contains("SUPPLIED") && svg.contains("UNVERIFIED") && svg.contains(&digest.to_ascii_uppercase()));
    assert_eq!(svg.matches("data-lane=\"access\"").count(), 3);
    assert_eq!(svg.matches("data-lane=\"gap\"").count(), 3);
    // 104..920 pixels, eight minutes. A 0.00001 min interval is much shorter than one pixel.
    assert!(svg.contains("data-lane=\"access\" x=\"206\""));
    assert!(svg.contains("data-lane=\"gap\" x=\"104\""));
    let small = svg.split("data-lane=\"access\"").last().unwrap();
    let w = small.split("width=\"").nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap();
    assert!((w - 0.00102).abs() < 1e-10);
}

#[test]
fn access_exports_require_matching_inputs_and_every_recomputed_edge() {
    let mut e = session();
    let pair = json!({"from":"Goldstone","to":"ISS (ZARYA)","startMinutes":1950,"stopMinutes":1955,"stepSeconds":300,
        "toleranceSeconds":0.05,"constraints":[{"type":"minElevation","minElevationDeg":10}]});
    let source = e.execute("access.compute", &pair).unwrap();
    assert_eq!(source["count"], 1);
    let mut p = pair;
    p.as_object_mut().unwrap().remove("startMinutes");
    p.as_object_mut().unwrap().remove("stopMinutes");
    p["kind"] = json!("access");
    p["fromMinutes"] = json!(1950);
    p["toMinutes"] = json!(1955);
    p["format"] = json!("csv");
    let direct = e.execute("report.generate", &p).unwrap();
    let hash = &source["stateContext"]["access"]["contextSha256"];
    p["expectedContextSha256"] = hash.clone();
    let pinned = e.execute("report.generate", &p).unwrap();
    assert_eq!(pinned, direct);
    p["windows"] = source["windows"].clone();
    let verified = e.execute("report.generate", &p).unwrap();
    assert_eq!(verified, direct);
    assert_eq!(verified["stateContext"], source["stateContext"]);
    let duration = &source["stateContext"]["access"]["events"][0]["duration"]["estimateNs"];
    assert_eq!(verified["intervalSummary"]["accessNs"], *duration);
    assert_eq!(verified["samples"][0]["durationMinutes"], duration.as_str().unwrap().parse::<u128>().unwrap() as f64 / 60e9);
    assert!(verified["content"].as_str().unwrap().contains(hash.as_str().unwrap()));
    assert_eq!(verified["samples"][0]["endMinutes"], source["windows"][0]["endMinutes"]);
    let dir = folder("verify");
    let path = dir.join("preserve");
    std::fs::write(&path, b"keep").unwrap();
    p["path"] = json!(path);
    for (command, format) in [("report.generate", "csv"), ("report.chart", "png")] {
        p["format"] = json!(format);
        for (k, v) in [
            ("expectedContextSha256", json!("a".repeat(64))),
            ("expectedContextSha256", json!(false)),
            ("stepSeconds", json!(60)),
            ("toMinutes", json!(1956)),
            ("windows", json!([])),
            ("windows", json!([{"start":1951,"end":1952}])),
        ] {
            let mut bad = p.clone();
            bad[k] = v;
            assert!(e.execute(command, &bad).is_err(), "{k}");
            assert_eq!(std::fs::read(&path).unwrap(), b"keep");
        }
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn access_reports_reject_ambiguous_sources_invalid_ranges_and_collapsed_tai() {
    let mut e = session();
    let base = json!({"kind":"access","windows":[{"start":0,"end":1}],"fromMinutes":-1,"toMinutes":2});
    for (key, v) in [
        ("fromMinutes", json!(0.2)),
        ("toMinutes", json!(0.2)),
        ("toMinutes", json!(-1)),
        ("stepSeconds", json!(1)),
        ("format", json!(42)),
        ("constraints", json!([])),
        ("from", json!("Goldstone")),
        ("windows", json!([{"start":0.,"end":1e-13}])),
        ("windows", json!([{"start":0,"startMinutes":0.2,"end":1}])),
        ("windows", json!([{"start":0,"end":1,"durationMinutes":2}])),
    ] {
        let mut p = base.clone();
        p[key] = v;
        assert!(e.execute("report.generate", &p).is_err(), "accepted {key}");
    }
    let empty = e.execute("report.generate", &json!({"kind":"access","fromMinutes":-1,"toMinutes":2,"windows":[]})).unwrap();
    assert_eq!(empty["samples"], json!([]));
    assert_eq!(empty["intervalSummary"]["gapSeconds"], 180.);
    let mut longer = base.clone();
    longer["toMinutes"] = json!(3.);
    assert_ne!(
        e.execute("report.generate", &base).unwrap()["intervalSummary"]["tableSha256"],
        e.execute("report.generate", &longer).unwrap()["intervalSummary"]["tableSha256"]
    );
}
