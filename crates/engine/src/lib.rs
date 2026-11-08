//! Command registry. Every user-visible behaviour is a CommandSpec; M0 ships the
//! scenario/satellite commands and JSON execution for the UI, CLI and control channel.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::PathBuf;

use serde_json::{Value, json};
use stkcraft_scenario::{SCENARIO_SCHEMA_VERSION, Satellite, Scenario, ScenarioError};
use stkcraft_time::{TaiSeconds, format_utc};
use thiserror::Error;

const DEFAULT_TRACK_MINUTES: f64 = 60.0;
const DEFAULT_TRACK_STEP_MINUTES: f64 = 1.0;
const MAX_TRACK_MINUTES: f64 = 10_080.0;
const MAX_TRACK_STEP_MINUTES: f64 = 1_440.0;
const MAX_TRACK_SAMPLES: usize = 100_000;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("unknown command {0}")]
    UnknownCommand(String),
    #[error("invalid params: {0}")]
    InvalidParams(String),
    #[error("no scenario loaded")]
    NoScenario,
    #[error(transparent)]
    Scenario(#[from] ScenarioError),
}

pub type CommandFn = fn(&mut Engine, &Value) -> Result<Value, EngineError>;

#[derive(Clone)]
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub menu: &'static str,
    pub run: CommandFn,
}

pub struct Engine {
    pub scenario: Option<Scenario>,
    pub minutes: f64,
    commands: Vec<CommandSpec>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            scenario: None,
            minutes: 0.0,
            commands: vec![
                CommandSpec { id: "scenario.new", label: "New Scenario", menu: "Scenario", run: cmd_scenario_new },
                CommandSpec { id: "scenario.sample", label: "Load Sample", menu: "Scenario", run: cmd_scenario_sample },
                CommandSpec { id: "scenario.info", label: "Scenario Info", menu: "Scenario", run: cmd_scenario_info },
                CommandSpec { id: "scenario.save", label: "Save Scenario", menu: "Scenario", run: cmd_scenario_save },
                CommandSpec { id: "scenario.load", label: "Open Scenario", menu: "Scenario", run: cmd_scenario_load },
                CommandSpec { id: "object.list", label: "List Objects", menu: "Scenario", run: cmd_object_list },
                CommandSpec { id: "object.create.satellite", label: "Create Satellite", menu: "Object", run: cmd_object_create_satellite },
                CommandSpec { id: "object.delete", label: "Delete Object", menu: "Object", run: cmd_object_delete },
                CommandSpec { id: "propagate.track", label: "Propagate Track", menu: "Satellite", run: cmd_propagate_track },
                CommandSpec { id: "satellite.state", label: "Satellite State", menu: "Satellite", run: cmd_satellite_state },
                CommandSpec { id: "time.set", label: "Set Time", menu: "Tools", run: cmd_time_set },
            ],
        }
    }

    pub fn commands(&self) -> &[CommandSpec] {
        &self.commands
    }

    pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value, EngineError> {
        let spec = self.commands.iter().find(|c| c.id == id).cloned().ok_or_else(|| EngineError::UnknownCommand(id.to_string()))?;
        (spec.run)(self, params)
    }

    pub fn require_scenario(&self) -> Result<&Scenario, EngineError> {
        self.scenario.as_ref().ok_or(EngineError::NoScenario)
    }

    pub fn require_scenario_mut(&mut self) -> Result<&mut Scenario, EngineError> {
        self.scenario.as_mut().ok_or(EngineError::NoScenario)
    }
}

fn invalid_params(message: impl Into<String>) -> EngineError {
    EngineError::InvalidParams(message.into())
}

fn string_param<'a>(params: &'a Value, key: &str) -> Result<&'a str, EngineError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| invalid_params(format!("{key}: expected a non-empty string")))
}

fn f64_param(params: &Value, key: &str, default: f64) -> Result<f64, EngineError> {
    match params.get(key) {
        Some(value) => value.as_f64().ok_or_else(|| invalid_params(format!("{key}: expected a number"))),
        None => Ok(default),
    }
}

fn tle_lines(params: &Value) -> Result<(&str, &str), EngineError> {
    if let Some(value) = params.get("tle") {
        let lines = value.as_array().ok_or_else(|| invalid_params("tle: expected an array of two strings"))?;
        if lines.len() != 2 {
            return Err(invalid_params("tle: expected exactly two lines"));
        }
        let line1 = lines.first().and_then(Value::as_str).ok_or_else(|| invalid_params("tle[0]: expected a string"))?;
        let line2 = lines.get(1).and_then(Value::as_str).ok_or_else(|| invalid_params("tle[1]: expected a string"))?;
        Ok((line1, line2))
    } else {
        Ok((string_param(params, "line1")?, string_param(params, "line2")?))
    }
}

fn object_json(satellite: &Satellite) -> Value {
    let color = satellite.color;
    json!({
        "name": satellite.name,
        "type": "satellite",
        "color": color,
        "colorHex": format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]),
        "orbit": satellite.orbit_summary(),
    })
}

fn cmd_scenario_new(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("Scenario");
    stkcraft_scenario::validate_object_name(name)?;
    let mut scenario = Scenario::sample();
    scenario.name = name.to_string();
    engine.scenario = Some(scenario);
    engine.minutes = 0.0;
    cmd_scenario_info(engine, &Value::Null)
}

fn cmd_scenario_sample(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    engine.scenario = Some(Scenario::sample());
    engine.minutes = 0.0;
    cmd_scenario_info(engine, &Value::Null)
}

fn cmd_scenario_info(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let scenario = engine.require_scenario()?;
    Ok(json!({
        "name": scenario.name,
        "epoch": format_utc(scenario.epoch).unwrap_or_default(),
        "objects": scenario.object_names(),
        "minutes": engine.minutes,
    }))
}

fn cmd_object_list(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let scenario = engine.require_scenario()?;
    Ok(json!(scenario.satellites.iter().map(object_json).collect::<Vec<_>>()))
}

fn cmd_object_create_satellite(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let (line1, line2) = tle_lines(params)?;
    let satellite = {
        let scenario = engine.require_scenario_mut()?;
        scenario.add_satellite(name, line1, line2, None)?.clone()
    };
    Ok(object_json(&satellite))
}

fn cmd_object_delete(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let removed = engine.require_scenario_mut()?.remove_satellite(name)?;
    let object_count = engine.scenario.as_ref().map_or(0, |scenario| scenario.satellites.len());
    Ok(json!({"deleted": removed.name, "objectCount": object_count}))
}

fn cmd_propagate_track(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let minutes = f64_param(params, "minutes", DEFAULT_TRACK_MINUTES)?;
    let step = f64_param(params, "step", DEFAULT_TRACK_STEP_MINUTES)?;
    if !minutes.is_finite() || !(0.0..=MAX_TRACK_MINUTES).contains(&minutes) {
        return Err(invalid_params(format!("minutes: expected a finite value in [0, {MAX_TRACK_MINUTES}]")));
    }
    if !step.is_finite() || !(f64::MIN_POSITIVE..=MAX_TRACK_STEP_MINUTES).contains(&step) {
        return Err(invalid_params(format!("step: expected a finite value in (0, {MAX_TRACK_STEP_MINUTES}]")));
    }
    let raw_samples = minutes / step + 1.0;
    if !raw_samples.is_finite() || raw_samples > MAX_TRACK_SAMPLES as f64 {
        return Err(invalid_params(format!("minutes/step: more than {MAX_TRACK_SAMPLES} samples")));
    }
    let sample_count = raw_samples.floor() as usize;
    let scenario = engine.require_scenario()?;
    let mut points = Vec::with_capacity(sample_count);
    for index in 0..sample_count {
        let track_minutes = index as f64 * step;
        if track_minutes > minutes + 1e-9 {
            break;
        }
        let position = scenario.state_eci(name, track_minutes)?;
        points.push(json!({"minutes": track_minutes, "x": position.x, "y": position.y, "z": position.z}));
    }
    Ok(Value::Array(points))
}

fn cmd_scenario_save(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let path = PathBuf::from(string_param(params, "path")?);
    let scenario = engine.require_scenario()?;
    let bytes = scenario.save_to_path(&path)?;
    Ok(json!({"path": path.display().to_string(), "bytes": bytes, "schemaVersion": SCENARIO_SCHEMA_VERSION}))
}

fn cmd_scenario_load(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let path = PathBuf::from(string_param(params, "path")?);
    let scenario = Scenario::load_from_path(&path)?;
    engine.scenario = Some(scenario);
    engine.minutes = 0.0;
    cmd_scenario_info(engine, &Value::Null)
}

fn cmd_satellite_state(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let minutes = f64_param(params, "minutes", engine.minutes)?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    let scenario = engine.require_scenario()?;
    let position = scenario.state_eci(name, minutes)?;
    Ok(json!({"name": name, "minutes": minutes, "x": position.x, "y": position.y, "z": position.z}))
}

fn cmd_time_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let minutes = params.get("minutes").and_then(Value::as_f64).ok_or_else(|| invalid_params("minutes: expected a number"))?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    engine.minutes = minutes;
    Ok(json!({"minutes": minutes}))
}

/// TAI seconds represented by the engine clock (scenario epoch + minutes).
pub fn engine_tai(engine: &Engine) -> TaiSeconds {
    engine.scenario.as_ref().map(|s| TaiSeconds(s.epoch.0 + engine.minutes * 60.0)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use stkcraft_scenario::MAX_SCENARIO_BYTES;

    const L1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
    const L2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";
    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn sample_engine() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine
    }

    fn first_name(engine: &Engine) -> String {
        engine.scenario.as_ref().and_then(|scenario| scenario.object_names().first().cloned()).unwrap_or_default()
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stkcraft-engine-test-{}-{}", std::process::id(), TEST_COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sample_and_list() {
        let mut engine = sample_engine();
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        assert!(info.get("objects").is_some());
        assert!(info.get("name").is_some());
        assert!(info.get("epoch").is_some());
        assert!(info.get("minutes").is_some());
        assert!(!engine.commands().is_empty());
    }

    #[test]
    fn state_works() {
        let mut engine = sample_engine();
        let name = first_name(&engine);
        let state = engine.execute("satellite.state", &json!({"name": name, "minutes": 1.0})).unwrap();
        assert!(state.get("x").is_some());
        assert!(state.get("y").is_some());
        assert!(state.get("z").is_some());
    }

    #[test]
    fn unknown_command_errors() {
        let mut engine = Engine::new();
        assert!(engine.execute("nope.nope", &Value::Null).is_err());
    }

    #[test]
    fn create_satellite_and_list_details() {
        let mut engine = sample_engine();
        let before = engine.scenario.as_ref().map_or(0, |scenario| scenario.satellites.len());
        let created = engine.execute("object.create.satellite", &json!({"name": "TEST-SAT", "tle": [L1, L2]})).unwrap();
        assert_eq!(created.get("type").and_then(Value::as_str), Some("satellite"));
        assert!(created.get("color").and_then(Value::as_array).is_some());
        let orbit = created.get("orbit").and_then(Value::as_object).expect("orbit object");
        assert!(orbit.get("inclinationDeg").and_then(Value::as_f64).is_some());
        assert!(orbit.get("periodMinutes").and_then(Value::as_f64).is_some());

        let list = engine.execute("object.list", &Value::Null).unwrap();
        let items = list.as_array().expect("array");
        assert_eq!(items.len(), before + 1);
        let item = items.last().expect("last");
        assert_eq!(item.get("name").and_then(Value::as_str), Some("TEST-SAT"));
        assert_eq!(item.get("type").and_then(Value::as_str), Some("satellite"));
        assert!(item.get("orbit").and_then(Value::as_object).is_some());
    }

    #[test]
    fn create_satellite_rejects_bad_input() {
        let mut engine = sample_engine();
        assert!(engine.execute("object.create.satellite", &json!({"name": "X"})).is_err());
        assert!(engine.execute("object.create.satellite", &json!({"name": "X", "tle": [L1]})).is_err());
        assert!(engine.execute("object.create.satellite", &json!({"name": "X", "tle": [L1, L2]})).is_ok());
        assert!(engine.execute("object.create.satellite", &json!({"name": "X", "tle": [L1, L2]})).is_err());
        assert!(engine.execute("object.create.satellite", &json!({"name": "a/b", "tle": [L1, L2]})).is_err());
        assert!(engine.execute("object.create.satellite", &json!({"name": 7, "tle": [L1, L2]})).is_err());
        assert!(engine.execute("object.create.satellite", &json!({"name": "Y", "tle": ["short", "short"]})).is_err());
    }

    #[test]
    fn delete_object() {
        let mut engine = sample_engine();
        engine.execute("object.create.satellite", &json!({"name": "DELETE-ME", "tle": [L1, L2]})).unwrap();
        let deleted = engine.execute("object.delete", &json!({"name": "DELETE-ME"})).unwrap();
        assert_eq!(deleted.get("deleted").and_then(Value::as_str), Some("DELETE-ME"));
        assert!(engine.execute("object.delete", &json!({"name": "DELETE-ME"})).is_err());
        assert!(engine.execute("object.delete", &json!({})).is_err());
    }

    #[test]
    fn propagate_track_returns_array() {
        let mut engine = sample_engine();
        let name = first_name(&engine);
        let track = engine.execute("propagate.track", &json!({"name": name, "minutes": 10.0, "step": 1.0})).unwrap();
        let points = track.as_array().expect("track array");
        assert_eq!(points.len(), 11);
        assert_eq!(points[0].get("minutes").and_then(Value::as_f64), Some(0.0));
        let last = points.last().and_then(|point| point.get("minutes")).and_then(Value::as_f64).unwrap_or(-1.0);
        assert!((0.0..=10.0).contains(&last));
        assert!(points.iter().all(|point| point.get("x").and_then(Value::as_f64).is_some()));
    }

    #[test]
    fn propagate_track_rejects_bad_input() {
        let mut engine = sample_engine();
        let name = first_name(&engine);
        assert!(engine.execute("propagate.track", &json!({"name": "nope"})).is_err());
        assert!(engine.execute("propagate.track", &json!({"name": name, "minutes": -1.0})).is_err());
        assert!(engine.execute("propagate.track", &json!({"name": name, "minutes": 10.0, "step": 0.0})).is_err());
        assert!(engine.execute("propagate.track", &json!({"name": name, "minutes": 10.0, "step": -2.0})).is_err());
        assert!(engine.execute("propagate.track", &json!({"name": name, "minutes": 1000.0, "step": 0.001})).is_err());
        assert!(engine.execute("propagate.track", &json!({"name": name, "minutes": "x"})).is_err());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = temp_dir();
        let path = dir.join("mission.stkcraft");
        let mut engine = sample_engine();
        let expected_name = engine.scenario.as_ref().map(|scenario| scenario.name.clone()).unwrap_or_default();
        let saved = engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(u64::from(SCENARIO_SCHEMA_VERSION)));
        assert!(saved.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
        let document: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(document.get("schemaVersion").and_then(Value::as_u64), Some(1));

        let mut loaded = Engine::new();
        loaded.execute("scenario.load", &json!({"path": path.display().to_string()})).unwrap();
        assert_eq!(loaded.scenario.as_ref().map(|scenario| scenario.name.clone()), Some(expected_name));
        assert_eq!(loaded.minutes, 0.0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_rejects_path_escape() {
        let dir = temp_dir();
        let escape = dir.join("..").join("escape.stkcraft");
        let mut engine = sample_engine();
        assert!(engine.execute("scenario.save", &json!({"path": escape.display().to_string()})).is_err());
        assert!(engine.execute("scenario.load", &json!({"path": escape.display().to_string()})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn load_rejects_corrupt_and_oversized_files() {
        let dir = temp_dir();
        let corrupt = dir.join("corrupt.stkcraft");
        std::fs::write(&corrupt, b"{not json").unwrap();
        let mut engine = Engine::new();
        assert!(engine.execute("scenario.load", &json!({"path": corrupt.display().to_string()})).is_err());

        let huge = dir.join("huge.stkcraft");
        let file = std::fs::File::create(&huge).unwrap();
        file.set_len(MAX_SCENARIO_BYTES + 1).unwrap();
        assert!(engine.execute("scenario.load", &json!({"path": huge.display().to_string()})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
