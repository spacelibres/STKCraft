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
