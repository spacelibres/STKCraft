//! State, subpoint, access and report replies name the EOP policy behind their Earth-rotation
//! results, so the zero-EOP default is never silent.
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

const SAT: &str = "ISS (ZARYA)";
/// The line report files carry without EOP; spelled out so a changed text fails here.
const ZERO_EOP_LINE: &str = "EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)";
const STATION: &str = "EOP-GS";

fn engine_with_station() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    assert!(engine.require_scenario().unwrap().eop.is_none(), "the sample has no EOP");
    engine.execute("object.create.facility", &json!({"name": STATION, "body": "earth", "lat": 10.0, "lon": 20.0, "height": 0.0})).unwrap();
    engine
}

fn replies(engine: &mut Engine, dir: &std::path::Path) -> Vec<(&'static str, Value)> {
    let chart = dir.join("chart.svg").display().to_string();
    let mut run = |command: &'static str, params: Value| (command, engine.execute(command, &params).unwrap());
    vec![
        run("satellite.state", json!({"name": SAT, "minutes": 1.0})),
        run("object.state", json!({"name": SAT, "frame": "ecef", "minutes": 1.0})),
        run("object.subpoint", json!({"name": SAT, "minutes": 1.0})),
        run("access.compute", json!({"from": STATION, "to": SAT, "startMinutes": 0.0, "stopMinutes": 120.0})),
        run("report.generate", json!({"kind": "orbit", "target": SAT, "fromMinutes": 0.0, "toMinutes": 10.0, "format": "csv"})),
        run(
            "report.chart",
            json!({"kind": "orbit", "target": SAT, "fromMinutes": 0.0, "toMinutes": 10.0, "format": "svg", "path": chart, "width": 320, "height": 200}),
        ),
    ]
}

fn position(reply: &Value) -> stkcraft_math::Vec3 {
    stkcraft_math::Vec3::new(reply["x"].as_f64().unwrap(), reply["y"].as_f64().unwrap(), reply["z"].as_f64().unwrap())
}

#[test]
fn replies_name_the_eop_source_their_results_depend_on() {
    let mut engine = engine_with_station();
    let dir = std::env::temp_dir().join(format!("stkcraft-eop-source-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (command, reply) in replies(&mut engine, &dir) {
        assert_eq!(reply["eopSource"], "zero_default", "{command}: {reply}");
    }
    let station_zero = engine.execute("object.state", &json!({"name": STATION, "frame": "icrf", "minutes": 1.0})).unwrap();
    let sat_zero = engine.execute("object.state", &json!({"name": SAT, "frame": "ecef", "minutes": 1.0})).unwrap();
    assert_eq!(station_zero["eopSource"], "zero_default");
    engine.execute("eop.set", &json!({"ut1MinusUtcS": -0.4, "xpArcsec": 0.2, "ypArcsec": 0.35})).unwrap();
    for (command, reply) in replies(&mut engine, &dir) {
        assert_eq!(reply["eopSource"], "provided", "{command}: {reply}");
    }
    let station_provided = engine.execute("object.state", &json!({"name": STATION, "frame": "icrf", "minutes": 1.0})).unwrap();
    let sat_provided = engine.execute("object.state", &json!({"name": SAT, "frame": "ecef", "minutes": 1.0})).unwrap();
    assert_eq!(station_provided["eopSource"], "provided");
    // The label is meaningful: Earth-rotation results move with the EOP it names (km).
    let station_shift = (position(&station_provided) - position(&station_zero)).norm();
    let sat_shift = (position(&sat_provided) - position(&sat_zero)).norm();
    assert!(station_shift > 1e-3, "ground station ICRF position must depend on EOP: {station_shift} km");
    assert!(sat_shift > 1e-3, "Earth-fixed satellite position must depend on EOP: {sat_shift} km");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn eop_source_is_traced_by_class_only() {
    let mut engine = engine_with_station();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    assert_eq!(eop_source(engine.require_scenario().unwrap()), "zero_default");
    engine.execute("eop.set", &json!({"ut1MinusUtcS": -0.4123, "xpArcsec": 0.2, "ypArcsec": 0.35})).unwrap();
    assert_eq!(eop_source(engine.require_scenario().unwrap()), "provided");
    drop(guard);
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::eop_source").collect();
    assert_eq!(traced.len(), 2, "{traced:?}");
    assert_eq!(traced[0]["input"]["has_eop"], false);
    assert_eq!(traced[0]["output"]["source"], "zero_default");
    assert_eq!(traced[1]["input"]["has_eop"], true);
    assert_eq!(traced[1]["output"]["source"], "provided");
    for record in &traced {
        let text = record.to_string();
        assert!(!text.contains("0.4123") && !text.contains(STATION) && !text.contains("ISS"), "value or name in trace: {text}");
    }
}

/// Report files carry the zero-EOP line (TXT under the title, CSV as a leading comment), charts in
/// their title, and `propagate.track` names the class beside its points; all of it disappears once
/// EOP is set.
#[test]
fn report_files_charts_and_tracks_name_the_zero_eop_default() {
    let mut engine = engine_with_station();
    let dir = std::env::temp_dir().join(format!("stkcraft-eop-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let chart = dir.join("chart.svg").display().to_string();
    let report = |engine: &mut Engine, format: &str| {
        engine.execute("report.generate", &json!({"kind": "orbit", "target": SAT, "fromMinutes": 0.0, "toMinutes": 10.0, "format": format})).unwrap()
    };
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let txt = report(&mut engine, "txt");
    let csv = report(&mut engine, "csv");
    drop(guard);
    let txt_content = txt["content"].as_str().unwrap();
    assert_eq!(txt_content.lines().nth(1), Some(ZERO_EOP_LINE), "{txt_content}");
    let csv_content = csv["content"].as_str().unwrap();
    assert_eq!(csv_content.lines().next().unwrap(), format!("# {}", ZERO_EOP_LINE));
    let chart_params =
        json!({"kind": "orbit", "target": SAT, "fromMinutes": 0.0, "toMinutes": 10.0, "format": "svg", "path": chart, "width": 320, "height": 200});
    let chart_reply = engine.execute("report.chart", &chart_params).unwrap();
    assert!(chart_reply["title"].as_str().unwrap().contains("zero_default"), "{chart_reply}");
    let track = engine.execute("propagate.track", &json!({"name": SAT, "minutes": 2.0, "step": 1.0})).unwrap();
    assert_eq!(track["eopSource"], "zero_default");
    assert_eq!(track["points"].as_array().unwrap().len(), 3);
    assert!(track["points"][0]["x"].is_number());
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::report_content_with_eop").collect();
    let formats: Vec<&str> = traced.iter().map(|record| record["input"]["format"].as_str().unwrap()).collect();
    assert_eq!(formats, ["txt", "csv"]);
    assert!(traced.iter().all(|record| record["output"]["eop_line"] == true && record["input"]["eop_source"] == "zero_default"));
    assert!(traced.iter().all(|record| !record.to_string().contains("ISS")), "no names in trace");
    drop(records);

    engine.execute("eop.set", &json!({"ut1MinusUtcS": -0.4, "xpArcsec": 0.2, "ypArcsec": 0.35})).unwrap();
    for format in ["txt", "csv"] {
        let content = report(&mut engine, format)["content"].as_str().unwrap().to_string();
        assert!(!content.contains("EOP:"), "{format}: {content}");
    }
    assert!(!engine.execute("report.chart", &chart_params).unwrap()["title"].as_str().unwrap().contains("EOP"));
    let track = engine.execute("propagate.track", &json!({"name": SAT, "minutes": 2.0, "step": 1.0})).unwrap();
    assert_eq!(track["eopSource"], "provided");
    std::fs::remove_dir_all(dir).unwrap();
}
