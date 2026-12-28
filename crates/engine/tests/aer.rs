//! Test report contracts on a historical public orbit. Predictions are not observed passes.
use serde_json::{Value, json};
use stkcraft_engine::Engine;

fn setup() -> (Engine, Value) {
    let mut e = Engine::new();
    assert!(e.execute("scenario.demo", &Value::Null).is_ok());
    (e, json!({"kind":"aer","from":"Madrid","to":"ISS (ZARYA)","constraints":["los"],"fromMinutes":0.0,"toMinutes":360.0,"format":"csv"}))
}

#[test]
fn aer_minutes_survive_json_round_trip_as_an_object_state_request() {
    // YARL window in the pinned NASA ISS OEM replay. Retain the actual
    // binary64 minute offset even when both values round to one TAI ns.
    let minutes = 247.59049479166666_f64;
    let request = json!({"name":"Madrid","frame":"ecef","minutes":minutes});
    let wire = serde_json::to_vec(&request).unwrap();
    let params: Value = serde_json::from_slice(&wire).unwrap();
    let (mut e, _) = setup();
    let out = e.execute("object.state", &params).unwrap();
    assert_eq!(out["minutes"].as_f64().unwrap().to_bits(), minutes.to_bits());
}

#[test]
fn aer_report_keeps_the_access_context_windows_and_exact_edges() {
    let (mut e, mut request) = setup();
    let original =
        e.execute("access.compute", &json!({"from":"Madrid","to":"ISS (ZARYA)","constraints":["los"],"startMinutes":0,"stopMinutes":360})).unwrap();
    let reply = e.execute("report.generate", &request).unwrap();
    let rows = reply["samples"].as_array().unwrap();
    assert!(!rows.is_empty());
    assert_eq!(reply["count"], rows.len());
    assert_eq!(reply["stateContext"]["access"], original["stateContext"]["access"]);
    assert_eq!(reply["stateContext"]["aer"]["axes"], "geodetic-enu");
    assert_eq!(reply["stateContext"]["accuracy"], "unverified");
    let text = reply["content"].as_str().unwrap();
    assert!(text.starts_with("# EOP: zero_default") && text.contains("unverified"));
    let mut csv = text.lines().filter(|l| !l.starts_with('#')).skip(1);
    let mut remaining = rows.as_slice();
    for (i, w) in original["windows"].as_array().unwrap().iter().enumerate() {
        let n = remaining.iter().take_while(|s| s["window"] == i + 1).count();
        let (part, tail) = remaining.split_at(n);
        assert!(part.len() >= 2);
        assert_eq!(part.first().unwrap()["minutes"], w["startMinutes"]);
        assert_eq!(part.last().unwrap()["minutes"], w["endMinutes"]);
        for row in part {
            let cells = csv.next().unwrap().split(',').collect::<Vec<_>>();
            assert_eq!(cells[0].parse::<usize>().unwrap(), i + 1);
            for (index, key) in [(1, "minutes"), (2, "azimuthDeg"), (3, "elevationDeg"), (4, "rangeKm")] {
                assert_eq!(cells[index].parse::<f64>().unwrap(), row[key]);
            }
        }
        remaining = tail;
    }
    assert!(csv.next().is_none() && remaining.is_empty());
    request["expectedContextSha256"] = original["stateContext"]["access"]["contextSha256"].clone();
    request["sampleSeconds"] = json!(19.0);
    let changed = e.execute("report.generate", &request).unwrap();
    assert_ne!(reply["count"], changed["count"]);
    assert_eq!(reply["stateContext"]["access"], changed["stateContext"]["access"]);
    request["constraints"] = json!([{"type":"minElevation","minElevationDeg":30.0}]);
    assert!(e.execute("report.generate", &request).is_err());
}

#[test]
fn aer_plots_use_sample_times_and_never_publish_changed_inputs() {
    let (mut e, mut p) = setup();
    let root = std::env::temp_dir().join(format!("aer-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("passes.svg");
    let table = e.execute("report.generate", &p).unwrap();
    p["path"] = json!(path);
    p["format"] = json!("svg");
    let plot = e.execute("report.chart", &p).unwrap();
    assert_eq!(table["stateContext"], plot["stateContext"]);
    let svg = std::fs::read_to_string(&path).unwrap();
    let samples = table["samples"].as_array().unwrap();
    assert_eq!(svg.matches("<circle ").count(), samples.len() * 3);
    for r in samples {
        let x = 104. + 648. * (r["minutes"].as_f64().unwrap() / 360.);
        assert_eq!(svg.matches(&format!("cx=\"{x}\"")).count(), 3);
    }
    assert!(
        svg.contains("EOP ZERO")
            && svg.contains("UNVERIFIED")
            && svg.contains(&table["stateContext"]["access"]["contextSha256"].as_str().unwrap().to_ascii_uppercase())
    );
    p["width"] = json!(120);
    assert!(e.execute("report.chart", &p).is_err());
    p["width"] = json!(800);
    p["format"] = json!("png");
    for mode in ["report.chart", "report.generate"] {
        if mode == "report.generate" {
            p["format"] = json!("csv");
        }
        let done = e.prepare_analysis(mode, p.clone()).unwrap().run();
        e.execute("access.settings", &json!({"stepSeconds":if mode=="report.chart"{17}else{18}})).unwrap();
        assert!(done.publish(&e).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), svg);
    }
    let png = root.join("passes.png");
    p["format"] = json!("png");
    p["path"] = json!(png);
    e.execute("report.chart", &p).unwrap();
    assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(png).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn aer_summary_has_one_row_per_window_and_uses_the_same_access() {
    let (mut e, mut p) = setup();
    let geometry = e.execute("report.preview", &p).unwrap();
    let proof = &geometry["stateContext"]["access"];
    p["expectedContextSha256"] = proof["contextSha256"].clone();
    p["series"] = json!("summary");
    let report = e.execute("report.preview", &p).unwrap();
    assert_eq!(report["series"], "summary");
    assert_eq!(report["stateContext"]["access"], *proof);
    assert_eq!(report["stateContext"]["aer"]["algorithm"], "aer-summary-enu-v1");
    assert_eq!(report["stateContext"]["aer"]["mean"], "time-weighted-simpson");
    assert_eq!(report["count"], geometry["windowCount"]);
    let rows = report["summaries"].as_array().unwrap();
    assert!(!rows.is_empty());
    let mut csv = report["content"].as_str().unwrap().lines().filter(|l| !l.starts_with('#'));
    let names = csv.next().unwrap().split(',').collect::<Vec<_>>();
    assert_eq!(names.len(), 13);
    for (i, row) in rows.iter().enumerate() {
        let samples = geometry["samples"].as_array().unwrap().iter().filter(|s| s["window"] == i + 1).collect::<Vec<_>>();
        assert_eq!(row["startMinutes"], samples.first().unwrap()["minutes"]);
        assert_eq!(row["stopMinutes"], samples.last().unwrap()["minutes"]);
        for (field, value) in names.iter().zip(csv.next().unwrap().split(',')) {
            assert_eq!(row[*field].as_f64(), Some(value.parse::<f64>().unwrap()));
        }
    }
    assert!(csv.next().is_none());
    p["format"] = json!("txt");
    assert_eq!(e.execute("report.generate", &p).unwrap()["summaries"], report["summaries"]);
    p["format"] = json!("svg");
    assert!(e.execute("report.chart", &p).is_err());
    p["format"] = json!("csv");
    p["sampleSeconds"] = json!(1e-8);
    assert!(e.execute("report.preview", &p).is_err());
    p["sampleSeconds"] = json!(60.);
    p["constraints"] = json!([{"type":"range","minKm":0.0,"maxKm":1.0}]);
    assert!(e.execute("report.preview", &p).is_err());
    p.as_object_mut().unwrap().remove("expectedContextSha256");
    let empty = e.execute("report.preview", &p).unwrap();
    assert_eq!(empty["count"], 0);
    assert_eq!(empty["summaries"], json!([]));
}

#[test]
fn aer_empty_is_valid_but_unsupported_or_untrusted_inputs_fail() {
    let (mut e, request) = setup();
    let mut empty = request.clone();
    empty["constraints"] = json!([{"type":"range","minKm":0.0,"maxKm":1.0}]);
    let r = e.execute("report.generate", &empty).unwrap();
    assert_eq!(r["count"], 0);
    assert_eq!(r["samples"], json!([]));
    assert!(r["content"].as_str().unwrap().contains("azimuthDeg"));
    for (k, v) in [
        ("sampleSeconds", json!(0)),
        ("sampleSeconds", json!(1e-10)),
        ("sampleSeconds", json!("5")),
        ("windows", json!([])),
        ("target", json!("ISS (ZARYA)")),
        ("expectedContextSha256", json!(false)),
        ("searchMode", json!("bad")),
        ("format", json!(false)),
    ] {
        let mut bad = request.clone();
        bad[k] = v;
        assert!(e.execute("report.generate", &bad).is_err(), "{k}");
    }
    let mut bad = request.clone();
    bad["from"] = request["to"].clone();
    bad["to"] = request["from"].clone();
    assert!(e.execute("report.generate", &bad).is_err());
    for kind in ["orbit", "access", "object"] {
        assert!(
            e.execute("report.generate", &json!({"kind":kind,"sampleSeconds":10.0,"target":"ISS (ZARYA)","from":"Madrid","to":"ISS (ZARYA)"}))
                .is_err()
        );
    }
}

#[test]
fn aer_rates_preserve_edges_units_and_the_access_proof() {
    let (mut engine, mut request) = setup();
    let geometry = engine.execute("report.preview", &request).unwrap();
    let proof = &geometry["stateContext"]["access"];
    request["expectedContextSha256"] = proof["contextSha256"].clone();
    request["series"] = json!("rates");
    let rates = engine.execute("report.preview", &request).unwrap();
    assert_eq!(rates["series"], "rates");
    assert_eq!(rates["stateContext"]["aer"]["formula"], "access.aer.localRates");
    assert_eq!(rates["stateContext"]["access"], *proof);
    assert_eq!(rates["count"], geometry["count"]);
    assert_eq!(rates["columns"], json!(["window", "minutesTAI", "azimuthRateDegS", "elevationRateDegS", "rangeRateKmS"]));
    let mut lines = rates["content"].as_str().unwrap().lines().filter(|l| !l.starts_with('#')).skip(1);
    for (row, at) in rates["samples"].as_array().unwrap().iter().zip(geometry["samples"].as_array().unwrap()) {
        assert_eq!(row["window"], at["window"]);
        assert_eq!(row["minutes"], at["minutes"]);
        let cells = lines.next().unwrap().split(',').collect::<Vec<_>>();
        for (index, key) in [(1, "minutes"), (2, "azimuthRateDegS"), (3, "elevationRateDegS"), (4, "rangeRateKmS")] {
            assert_eq!(cells[index].parse::<f64>().unwrap(), row[key]);
        }
    }
    assert!(lines.next().is_none());
    request["format"] = json!("txt");
    let txt = engine.execute("report.generate", &request).unwrap();
    assert_eq!(txt["samples"], rates["samples"]);
    assert!(txt["content"].as_str().unwrap().contains("rangeRateKmS"));
    request["series"] = json!("geometry");
    assert_eq!(engine.execute("report.preview", &request).unwrap()["samples"], geometry["samples"]);
    for bad in [json!("velocity"), json!(""), json!(null), json!(true)] {
        request["series"] = bad;
        assert!(engine.execute("report.preview", &request).is_err());
    }
    for kind in ["orbit", "access", "object"] {
        assert!(engine.execute("report.preview", &json!({"kind":kind,"series":"rates","target":"ISS (ZARYA)"})).is_err());
    }
}

#[test]
fn rate_plots_share_the_numeric_grid_and_protect_stale_output() {
    let (mut engine, mut p) = setup();
    p["series"] = json!("rates");
    let values = engine.execute("report.preview", &p).unwrap();
    let root = std::env::temp_dir().join(format!("aer-rate-{}-{}", std::process::id(), chrono::Utc::now().timestamp_micros()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("rates.svg");
    p["format"] = json!("svg");
    p["path"] = json!(path);
    p["expectedContextSha256"] = values["stateContext"]["access"]["contextSha256"].clone();
    assert_eq!(engine.execute("report.chart", &p).unwrap()["stateContext"], values["stateContext"]);
    let svg = std::fs::read_to_string(&path).unwrap();
    for label in ["AER RATES", "AZ DEG/S", "EL DEG/S", "RANGE KM/S"] {
        assert!(svg.contains(label));
    }
    let rows = values["samples"].as_array().unwrap();
    assert_eq!(svg.matches("<circle ").count(), 3 * rows.len());
    for r in rows {
        let x = 104. + 648. * (r["minutes"].as_f64().unwrap() / 360.);
        assert_eq!(svg.matches(&format!("cx=\"{x}\"")).count(), 3);
    }
    let mut stale = p.clone();
    stale["constraints"] = json!([{"type":"minElevation","minElevationDeg":10.}]);
    assert!(engine.execute("report.chart", &stale).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), svg);
    let png = root.join("rates.png");
    p["format"] = json!("png");
    p["path"] = json!(png);
    engine.execute("report.chart", &p).unwrap();
    assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(png).unwrap();
    std::fs::remove_dir(root).unwrap();
}
