//! Orbit-report provenance columns use the report's own sample grid and the mission snapshot.
use super::*;

#[derive(Default)]
struct TraceCapture(std::sync::Mutex<Vec<Value>>);

impl stkcraft_trace::Sink for TraceCapture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

fn engine_with_element_satellite(dir: &std::path::Path) -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let pck = dir.join("earth-gm.tpc");
    let pck_bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
    std::fs::write(&pck, pck_bytes).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399, "path":pck, "sha256":format!("{:x}", Sha256::digest(pck_bytes)), "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":7000.0, "eccentricity":0.001, "inclinationDeg":51.6, "raanDeg":10.0, "argPerigeeDeg":20.0, "trueAnomalyDeg":30.0});
    engine.execute("object.create.satellite", &json!({"name":"ELEMENTS", "body":"earth", "orbit": orbit})).unwrap();
    engine
}

fn column(report: &Value, name: &str) -> usize {
    report["columns"].as_array().unwrap().iter().position(|value| value == name).unwrap_or_else(|| panic!("missing column {name}"))
}

fn cell(row: &Value, index: usize) -> f64 {
    row[index].as_str().and_then(|text| text.parse().ok()).unwrap_or_else(|| panic!("non-numeric cell {index} in {row}"))
}

#[test]
fn provenance_follows_each_report_row_through_the_mission_snapshot() {
    let dir = std::env::temp_dir().join(format!("stkcraft-report-provenance-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut engine = engine_with_element_satellite(&dir);
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let report = engine
        .execute("report.generate", &json!({"kind":"orbit", "target":"ELEMENTS", "fromMinutes":3.0, "toMinutes":53.0, "format":"csv"}))
        .unwrap();
    drop(guard);
    let rows = report["rows"].as_array().unwrap();
    assert_eq!(rows.len(), stkcraft_report::ORBIT_REPORT_SAMPLES + 1);
    let (minutes_at, source_at) = (column(&report, "minutes"), column(&report, "parent_state_source"));
    let (x_at, y_at, z_at) = (column(&report, "x_km"), column(&report, "y_km"), column(&report, "z_km"));
    let row_minutes: Vec<f64> = rows.iter().map(|row| cell(row, minutes_at)).collect();
    for (row, minutes) in rows.iter().zip(&row_minutes) {
        assert_eq!(row[source_at], "identity (Earth geocentric origin)");
        let state = engine.execute("object.state", &json!({"name":"ELEMENTS", "frame":"icrf", "minutes": minutes})).unwrap();
        for (index, key) in [(x_at, "x"), (y_at, "y"), (z_at, "z")] {
            assert!((cell(row, index) - state[key].as_f64().unwrap()).abs() < 1e-3, "{key} at {minutes} min");
        }
    }
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::orbit_host_source").collect();
    // Each provenance query is made at its own row's time (bounded by the per-function trace cap).
    let checked = traced.len().min(row_minutes.len());
    assert!(checked >= 2, "provenance queries must be traced: {}", traced.len());
    for (record, minutes) in traced.iter().zip(&row_minutes).take(checked) {
        let traced_minutes = record["input"]["minutes"].as_f64().unwrap();
        assert!((traced_minutes - minutes).abs() < 5e-4, "provenance at {traced_minutes} min for the row at {minutes} min");
        assert_eq!(record["output"]["source_class"], "identity");
        assert_eq!(record["input"]["owner_naif_id"], 399);
        assert_eq!(record["input"]["time_scale"], "TAI");
    }
    let dir_text = dir.display().to_string();
    for record in
        records.iter().filter(|record| record["function"] == "engine::orbit_host_source" || record["function"] == "report::orbit_sample_minutes")
    {
        let text = record.to_string();
        assert!(!text.contains("ELEMENTS") && !text.contains(&dir_text), "name or path in trace: {text}");
    }
    drop(records);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn host_provenance_is_refused_for_non_element_satellites_and_unknown_names() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let tle = engine.require_scenario().unwrap().satellites[0].name.clone();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let mission = engine.mission_snapshot();
    assert!(mission.orbit_host_source(&tle, 0.0).unwrap_err().to_string().contains("only for element satellites"));
    assert!(mission.orbit_host_source("NOPE", 0.0).is_err());
    assert!(mission.orbit_host_source(&tle, f64::NAN).is_err());
    drop(guard);
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::orbit_host_source").collect();
    assert!(traced.iter().any(|record| record["error_class"] == "invalid_value" && record["input"]["owner_naif_id"] == 399));
    assert!(traced.iter().any(|record| record["error_class"] == "unknown_object" && record["input"]["owner_naif_id"].is_null()));
    assert!(traced.iter().all(|record| !record.to_string().contains(&tle) && !record.to_string().contains("NOPE")));
}
