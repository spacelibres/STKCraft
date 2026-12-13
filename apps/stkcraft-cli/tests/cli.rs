#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Integration tests for the headless CLI.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;

use serde_json::Value;

static NEXT_PATH: AtomicU64 = AtomicU64::new(0);

fn temp_path(name: &str) -> PathBuf {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::temp_path", || stkcraft_trace::json!({"name":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let dir = std::env::temp_dir().join(format!("stkcraft-cli-{}-{}", std::process::id(), NEXT_PATH.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn cli(arguments: &[&str]) -> Output {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::cli", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || Command::new(env!("CARGO_BIN_EXE_stkcraft-cli")).args(arguments).output().expect("run stkcraft-cli"))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn stdout(output: &Output) -> String {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::stdout", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || String::from_utf8_lossy(&output.stdout).to_string())();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn stderr(output: &Output) -> String {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::stderr", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || String::from_utf8_lossy(&output.stderr).to_string())();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn info_prints_version_commands_and_mcp_status() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::info_prints_version_commands_and_mcp_status", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["info"]);
        assert!(output.status.success(), "info failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("STKCraft"), "info mentions STKCraft: {text}");
        assert!(text.contains("scenario.sample"), "info lists commands: {text}");
        for command in [
            "object.create.facility",
            "edit.undo",
            "scenario.save",
            "time.format",
            "units.set",
            "body.set",
            "frame.set",
            "eop.set",
            "object.state",
            "propagator.set",
            "object.subpoint",
        ] {
            assert!(text.contains(command), "info lists {command}: {text}");
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn render_writes_a_png() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::render_writes_a_png", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("render.png");
        let output = cli(&["render", "--out", path.to_string_lossy().as_ref(), "--width", "320", "--height", "200"]);
        assert!(output.status.success(), "render failed: {}", stderr(&output));
        let bytes = std::fs::read(&path).expect("rendered file");
        assert!(bytes.len() > 100, "png has content");
        assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn run_script_executes_multiple_lines() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::run_script_executes_multiple_lines", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let script = "{\"method\":\"scenario.sample\"}\n{\"method\":\"satellite.state\",\"params\":{\"name\":\"ISS (ZARYA)\",\"minutes\":0}}\n";
        let output = cli(&["run", "--script", script]);
        assert!(output.status.success(), "run failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), 2, "one line per command: {lines:?}");
        let first: Value = serde_json::from_str(lines[0]).expect("sample json");
        assert!(first.get("objects").is_some(), "sample result: {first}");
        let second: Value = serde_json::from_str(lines[1]).expect("state json");
        assert!(second.get("x").is_some(), "state result: {second}");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn run_script_ignores_blank_lines_and_comments() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::run_script_ignores_blank_lines_and_comments", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let script = "\n# comment\n{\"method\":\"scenario.sample\"}\n";
        let output = cli(&["run", "--script", script]);
        assert!(output.status.success(), "blank lines and comments are skipped: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), 1, "one command executed: {lines:?}");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn run_script_reports_malformed_json() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::run_script_reports_malformed_json", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["run", "--script", "{"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("line 1"), "mentions the line number: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn run_script_reports_unknown_command() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::run_script_reports_unknown_command", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["run", "--script", "{\"method\":\"nope.nope\"}"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("unknown command"), "clear error: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn empty_script_is_rejected() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::empty_script_is_rejected", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["run", "--script", "   \n\n"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("no commands"), "clear error: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m1_workflow_script_creates_units_undo_save_load_and_list() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::m1_workflow_script_creates_units_undo_save_load_and_list", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("m1-workflow.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.create.facility", "params": {"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5}}),
            serde_json::json!({"method": "object.create.target", "params": {"name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1}}),
            serde_json::json!({"method": "object.create.sensor", "params": {"name": "SENSOR-1", "parent": "STATION", "halfAngleDeg": 45.0, "azDeg": 10.0, "elDeg": 5.0}}),
            serde_json::json!({"method": "units.set", "params": {"lengthUnit": "mi"}}),
            serde_json::json!({"method": "edit.undo"}),
            serde_json::json!({"method": "scenario.save", "params": {"path": path_text}}),
            serde_json::json!({"method": "scenario.load", "params": {"path": path_text}}),
            serde_json::json!({"method": "object.list"}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "m1 workflow failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len(), "one line per command: {lines:?}");

        let saved: Value = serde_json::from_str(lines[6]).expect("save json");
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));
        assert!(saved.get("policyId").and_then(Value::as_str).is_some());

        let list: Value = serde_json::from_str(lines[8]).expect("list json");
        assert_eq!(list.get("count").and_then(Value::as_u64), Some(5));
        assert_eq!(list.get("lengthUnit").and_then(Value::as_str), Some("km"), "the undo reverted units.set");
        let names: Vec<&str> = list
            .get("objects")
            .and_then(Value::as_array)
            .map(|objects| objects.iter().filter_map(|object| object.get("name").and_then(Value::as_str)).collect())
            .unwrap_or_default();
        for name in ["STATION", "TARGET-1", "SENSOR-1"] {
            assert!(names.contains(&name), "list keeps {name}: {names:?}");
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn run_script_reports_the_failing_line_number() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::run_script_reports_the_failing_line_number", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.create.facility", "params": {"name": "FAC", "lat": 91.0, "lon": 0.0, "height": 0.0}}),
            serde_json::json!({"method": "object.list"}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(!output.status.success());
        let error = stderr(&output);
        assert!(error.contains("line 2"), "mentions the failing line: {error}");
        assert!(error.contains("object.create.facility"), "mentions the command: {error}");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m2_workflow_body_frame_eop_state_save_load_info() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::m2_workflow_body_frame_eop_state_save_load_info", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("m2-workflow.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "body.set", "params": {"body": "moon"}}),
            serde_json::json!({"method": "frame.set", "params": {"frame": "ecef"}}),
            serde_json::json!({"method": "eop.set", "params": {"ut1MinusUtcS": -0.2, "xpArcsec": 0.1, "ypArcsec": -0.05}}),
            serde_json::json!({"method": "object.state", "params": {"name": "ISS (ZARYA)", "minutes": 0.0}}),
            serde_json::json!({"method": "scenario.save", "params": {"path": path_text}}),
            serde_json::json!({"method": "scenario.load", "params": {"path": path_text}}),
            serde_json::json!({"method": "scenario.info"}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "m2 workflow failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len(), "one line per command: {lines:?}");

        let body: Value = serde_json::from_str(lines[1]).expect("body json");
        assert_eq!(body.get("centralBody").and_then(Value::as_str), Some("moon"));
        let frame: Value = serde_json::from_str(lines[2]).expect("frame json");
        assert_eq!(frame.get("displayFrame").and_then(Value::as_str), Some("ecef"));
        let eop: Value = serde_json::from_str(lines[3]).expect("eop json");
        assert_eq!(eop.get("eop").and_then(|e| e.get("ut1MinusUtcS")).and_then(Value::as_f64), Some(-0.2));
        let state: Value = serde_json::from_str(lines[4]).expect("state json");
        assert_eq!(state.get("frame").and_then(Value::as_str), Some("ecef"));
        assert_eq!(state.get("body").and_then(Value::as_str), Some("moon"));
        let saved: Value = serde_json::from_str(lines[5]).expect("save json");
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));
        let info: Value = serde_json::from_str(lines[7]).expect("info json");
        assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("moon"));
        assert_eq!(info.get("displayFrame").and_then(Value::as_str), Some("ecef"));
        assert_eq!(info.get("eop").and_then(|e| e.get("ut1MinusUtcS")).and_then(Value::as_f64), Some(-0.2));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m3_workflow_propagator_state_subpoint_save_load_info() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::m3_workflow_propagator_state_subpoint_save_load_info", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("m3-workflow.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "propagator.set", "params": {"name": "ISS (ZARYA)", "propagator": "j2"}}),
            serde_json::json!({"method": "object.state", "params": {"name": "ISS (ZARYA)", "minutes": 60.0}}),
            serde_json::json!({"method": "object.subpoint", "params": {"name": "ISS (ZARYA)", "minutes": 0.0}}),
            serde_json::json!({"method": "scenario.save", "params": {"path": path_text}}),
            serde_json::json!({"method": "scenario.load", "params": {"path": path_text}}),
            serde_json::json!({"method": "scenario.info"}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "m3 workflow failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len(), "one line per command: {lines:?}");

        let propagator: Value = serde_json::from_str(lines[1]).expect("propagator json");
        assert_eq!(propagator.get("propagator").and_then(Value::as_str), Some("j2"));
        let state: Value = serde_json::from_str(lines[2]).expect("state json");
        assert!(state.get("vx").and_then(Value::as_f64).is_some(), "state carries velocity: {state}");
        let subpoint: Value = serde_json::from_str(lines[3]).expect("subpoint json");
        let lat = subpoint.get("latDeg").and_then(Value::as_f64).expect("lat");
        let lon = subpoint.get("lonDeg").and_then(Value::as_f64).expect("lon");
        assert!((-90.0..=90.0).contains(&lat));
        assert!((-180.0..=180.0).contains(&lon));
        let saved: Value = serde_json::from_str(lines[4]).expect("save json");
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));
        let info: Value = serde_json::from_str(lines[6]).expect("info json");
        assert!(
            info.get("propagators")
                .and_then(Value::as_array)
                .map(|propagators| propagators.iter().any(|propagator| propagator.get("name").and_then(Value::as_str) == Some("ISS (ZARYA)")
                    && propagator.get("propagator").and_then(Value::as_str) == Some("j2")))
                .unwrap_or(false),
            "info reflects the J2 propagator: {info}"
        );
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m4_workflow_sensor_facility_save_load_object_info() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::m4_workflow_sensor_facility_save_load_object_info", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("m4-workflow.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.create.facility", "params": {"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5}}),
            serde_json::json!({"method": "object.create.sensor", "params": {"name": "SENSOR", "parent": "STATION", "halfAngleDeg": 30.0, "azDeg": 10.0, "elDeg": 5.0}}),
            serde_json::json!({"method": "sensor.set", "params": {"name": "SENSOR", "fovType": "rect", "halfWidthDeg": 20.0, "halfHeightDeg": 10.0, "boresight": "tracking", "target": "ISS (ZARYA)"}}),
            serde_json::json!({"method": "object.info", "params": {"name": "SENSOR"}}),
            serde_json::json!({"method": "facility.set", "params": {"name": "STATION", "elevationMaskDeg": 15.0, "color": [1, 2, 3]}}),
            serde_json::json!({"method": "scenario.save", "params": {"path": path_text}}),
            serde_json::json!({"method": "scenario.load", "params": {"path": path_text}}),
            serde_json::json!({"method": "object.info", "params": {"name": "SENSOR"}}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "m4 workflow failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len(), "one line per command: {lines:?}");

        let sensor_set: Value = serde_json::from_str(lines[3]).expect("sensor.set json");
        assert_eq!(sensor_set.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("rect"));
        assert_eq!(sensor_set.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
        assert_eq!(sensor_set.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));
        let info: Value = serde_json::from_str(lines[4]).expect("object.info json");
        assert_eq!(info.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("rect"));
        let facility: Value = serde_json::from_str(lines[5]).expect("facility.set json");
        assert_eq!(facility.get("elevationMaskDeg").and_then(Value::as_f64), Some(15.0));
        let saved: Value = serde_json::from_str(lines[6]).expect("save json");
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));
        let loaded: Value = serde_json::from_str(lines[8]).expect("loaded object.info json");
        assert_eq!(loaded.get("fov").and_then(|f| f.get("halfWidthDeg")).and_then(Value::as_f64), Some(20.0));
        assert_eq!(loaded.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m5_workflow_access_settings_compute_save_load() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::m5_workflow_access_settings_compute_save_load", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("m5-workflow.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.create.facility", "params": {"name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0}}),
            serde_json::json!({"method": "access.settings", "params": {"stepSeconds": 30.0, "toleranceSeconds": 0.5}}),
            serde_json::json!({"method": "access.compute", "params": {"from": "STATION", "to": "ISS (ZARYA)", "startMinutes": 0.0, "stopMinutes": 1440.0, "constraints": [{"type": "elevation", "minElevationDeg": 10.0}]}}),
            serde_json::json!({"method": "scenario.save", "params": {"path": path_text}}),
            serde_json::json!({"method": "scenario.load", "params": {"path": path_text}}),
            serde_json::json!({"method": "access.compute", "params": {"from": "STATION", "to": "ISS (ZARYA)", "startMinutes": 0.0, "stopMinutes": 1440.0, "constraints": ["los"]}}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "m5 workflow failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len(), "one line per command: {lines:?}");

        let settings: Value = serde_json::from_str(lines[2]).expect("settings json");
        assert_eq!(settings.get("stepSeconds").and_then(Value::as_f64), Some(30.0));
        let access: Value = serde_json::from_str(lines[3]).expect("access json");
        assert_eq!(access.get("stepSeconds").and_then(Value::as_f64), Some(30.0));
        assert!(access.get("count").and_then(Value::as_u64).unwrap_or(0) > 0, "access windows: {access}");
        assert!(access.get("windows").and_then(Value::as_array).map(|windows| !windows.is_empty()).unwrap_or(false));
        let saved: Value = serde_json::from_str(lines[4]).expect("save json");
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));
        let after_load: Value = serde_json::from_str(lines[6]).expect("access after load json");
        assert_eq!(after_load.get("stepSeconds").and_then(Value::as_f64), Some(30.0), "settings survive save/load");
        assert_eq!(after_load.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
        assert!(after_load.get("count").and_then(Value::as_u64).unwrap_or(0) > 0);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn report_subcommand_generates_txt_csv_and_files() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::report_subcommand_generates_txt_csv_and_files", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["report", "--kind", "orbit", "--target", "ISS (ZARYA)", "--stop-minutes", "60", "--format", "txt"]);
        assert!(output.status.success(), "report txt failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("minutes"), "report text: {text}");
        assert!(text.contains("x_km"));

        let output = cli(&["report", "--kind", "orbit", "--target", "ISS (ZARYA)", "--stop-minutes", "60", "--format", "csv"]);
        assert!(output.status.success(), "report csv failed: {}", stderr(&output));
        assert!(stdout(&output).starts_with("minutes,"));

        let path = temp_path("report.csv");
        let output = cli(&["report", "--kind", "object", "--format", "csv", "--out", path.to_string_lossy().as_ref()]);
        assert!(output.status.success(), "report file failed: {}", stderr(&output));
        let stored = std::fs::read_to_string(&path).expect("report file");
        assert!(stored.starts_with("name,kind,parent"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn report_subcommand_exports_svg_and_png_charts() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::report_subcommand_exports_svg_and_png_charts", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let svg_path = temp_path("report.svg");
        let output = cli(&[
            "report",
            "--kind",
            "orbit",
            "--target",
            "ISS (ZARYA)",
            "--stop-minutes",
            "60",
            "--chart",
            "svg",
            "--out",
            svg_path.to_string_lossy().as_ref(),
            "--width",
            "320",
            "--height",
            "200",
        ]);
        assert!(output.status.success(), "svg chart failed: {}", stderr(&output));
        let svg = std::fs::read_to_string(&svg_path).expect("svg file");
        assert!(svg.starts_with("<svg"));

        let png_path = temp_path("report.png");
        let output = cli(&[
            "report",
            "--kind",
            "orbit",
            "--target",
            "ISS (ZARYA)",
            "--stop-minutes",
            "60",
            "--chart",
            "png",
            "--out",
            png_path.to_string_lossy().as_ref(),
            "--width",
            "320",
            "--height",
            "200",
        ]);
        assert!(output.status.success(), "png chart failed: {}", stderr(&output));
        let bytes = std::fs::read(&png_path).expect("png file");
        assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn report_script_runs_commands() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::report_script_runs_commands", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("script-report.svg");
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "report.generate", "params": {"kind": "orbit", "target": "ISS (ZARYA)", "fromMinutes": 0.0, "toMinutes": 30.0, "format": "csv"}}),
            serde_json::json!({"method": "report.chart", "params": {"kind": "orbit", "target": "ISS (ZARYA)", "fromMinutes": 0.0, "toMinutes": 30.0, "format": "svg", "path": path.to_string_lossy(), "width": 320, "height": 200}}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "report script failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("minutes,"), "report csv on stdout: {text}");
        assert!(std::fs::read_to_string(&path).expect("script svg").starts_with("<svg"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn report_errors_are_clear() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::report_errors_are_clear", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["report", "--kind", "bogus"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("kind"), "unknown kind: {}", stderr(&output));

        let output = cli(&["report", "--kind", "orbit", "--target", "NOPE", "--stop-minutes", "60"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("unknown report target"), "unknown target: {}", stderr(&output));

        let output = cli(&["report", "--kind", "orbit", "--target", "ISS (ZARYA)", "--chart", "svg"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("--out"), "chart needs out: {}", stderr(&output));

        let path = temp_path("escape.csv");
        let escape = path.parent().expect("parent").join("..").join("escape.csv");
        let output = cli(&["report", "--kind", "object", "--format", "csv", "--out", escape.to_string_lossy().as_ref()]);
        assert!(!output.status.success(), "path escape must fail");
        assert!(stderr(&output).contains("path"), "path error: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn push_i32(bytes: &mut [u8], offset: usize, value: i32) {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::push_i32", || stkcraft_trace::json!({"offset":offset, "value":value}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn push_f64(bytes: &mut [u8], offset: usize, value: f64) {
    let __trace = stkcraft_trace::begin(
        "apps::stkcraft-cli::tests::cli::push_f64",
        || stkcraft_trace::json!({"offset":offset, "value":stkcraft_trace::number(value)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

/// Minimal SPK type 9 DAF with one segment: target 42 around center 0, et -60..60.
fn synthetic_spk() -> Vec<u8> {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::synthetic_spk", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mut bytes = vec![0u8; 1024 * 9];
        bytes[0..8].copy_from_slice(b"DAF/SPK ");
        push_i32(&mut bytes, 8, 2);
        push_i32(&mut bytes, 12, 6);
        push_i32(&mut bytes, 76, 2);
        push_f64(&mut bytes, 1024, 0.0);
        push_f64(&mut bytes, 1032, 0.0);
        push_f64(&mut bytes, 1040, 1.0);
        let summary = 1048;
        push_f64(&mut bytes, summary, -60.0);
        push_f64(&mut bytes, summary + 8, 60.0);
        push_i32(&mut bytes, summary + 16, 42);
        push_i32(&mut bytes, summary + 20, 0);
        push_i32(&mut bytes, summary + 24, 1);
        push_i32(&mut bytes, summary + 28, 9);
        push_i32(&mut bytes, summary + 32, 1025);
        push_i32(&mut bytes, summary + 36, 1041);
        let data = 8192;
        push_f64(&mut bytes, data, 0.0);
        push_f64(&mut bytes, data + 8, 1.0);
        push_f64(&mut bytes, data + 16, 2.0);
        let states = [(-60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0), (60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0)];
        let mut word = data + 24;
        for (time, x, y, z, vx, vy, vz) in states {
            for value in [time, x, y, z, vx, vy, vz] {
                push_f64(&mut bytes, word, value);
                word += 8;
            }
        }
        bytes
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}
fn naif_kernel(name: &str) -> Option<PathBuf> {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::naif_kernel", || stkcraft_trace::json!({"name":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").join(name);
        if path.is_file() { std::fs::canonicalize(&path).ok() } else { None }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"present":__result.is_some()}));
    __result
}

// Hashes are for this test's synthetic byte fixtures, not an assertion of external provenance.
const SYNTHETIC_SPK_SHA256: &str = "a3f1fc4785ac43668274e4f1e7a3bc002c7003c57d427bcc9dec44f7e895af22";
const SECOND_SPK_SHA256: &str = "1255100c6eb60360cbf9e9da52aab7e2a1b7883162b874be1f421d0004a6a938";

fn spk_load_spec(path: &std::path::Path, hash: &str) -> String {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::spk_load_spec", || stkcraft_trace::json!({"path":"redacted", "hash":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || format!("spk:{hash}:{}", path.display()))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn kernel_load_specs_preserve_mixed_order_and_spk_priority() {
    let __trace =
        stkcraft_trace::begin(
            "apps::stkcraft-cli::tests::cli::kernel_load_specs_preserve_mixed_order_and_spk_priority",
            || stkcraft_trace::json!({}),
        );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = temp_path("directory with spaces");
        std::fs::create_dir_all(&root).unwrap();
        let first = root.join("z-first.bsp");
        let second = root.join("a-last.bsp");
        let pck = root.join("params.tpc");
        let mut second_bytes = synthetic_spk();
        push_f64(&mut second_bytes, 8224, 8000.0);
        push_f64(&mut second_bytes, 8280, 7900.0);
        std::fs::write(&first, synthetic_spk()).unwrap();
        std::fs::write(&second, second_bytes).unwrap();
        std::fs::write(&pck, "KPL/PCK\n\\begindata\nBODY499_GM = 42828.0\n").unwrap();
        let a = spk_load_spec(&first, SYNTHETIC_SPK_SHA256);
        let b = format!("file:{}", pck.display());
        let c = spk_load_spec(&second, SECOND_SPK_SHA256);
        let output = cli(&["kernel", "--load", &a, "--load", &b, "--load", &c, "--target", "42", "--center", "0", "--et", "0", "--list"]);
        assert!(output.status.success(), "{}", stderr(&output));
        let lines: Vec<Value> = stdout(&output).lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let list = lines.last().unwrap()["kernels"].as_array().unwrap();
        assert_eq!(list.len(), 3);
        assert!(list[0]["path"].as_str().unwrap().ends_with("z-first.bsp"));
        assert!(list[1]["path"].as_str().unwrap().ends_with("params.tpc"));
        assert!(list[2]["path"].as_str().unwrap().ends_with("a-last.bsp"));
        let state = &lines[lines.len() - 2];
        assert!((state["x"].as_f64().unwrap() - 7950.0).abs() < 1.0, "later SPK must win: {state}");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn kernel_load_rejects_bad_specs_and_wrong_hash() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::kernel_load_rejects_bad_specs_and_wrong_hash", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        for spec in
            ["", "plain.bsp", "unknown:foo", "file:", "spk:abc:path", "spk:zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz:path"]
        {
            let output = cli(&["kernel", "--load", spec]);
            assert!(!output.status.success(), "invalid spec accepted: {spec}");
            assert!(stderr(&output).contains("load specification"), "clear input error: {}", stderr(&output));
        }
        let path = temp_path("hash mismatch.bsp");
        std::fs::write(&path, synthetic_spk()).unwrap();
        let spec = spk_load_spec(&path, &"0".repeat(64));
        let output = cli(&["kernel", "--load", &spec]);
        assert!(!output.status.success());
        assert!(stderr(&output).to_ascii_lowercase().contains("sha-256"), "must report integrity failure: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn spk_spec_rejects_non_spk_file() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::spk_spec_rejects_non_spk_file", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("wrong-type.tpc");
        std::fs::write(&path, "KPL/PCK\n\\begindata\nBODY499_GM = 42828.0\n").unwrap();
        let spec = spk_load_spec(&path, &"0".repeat(64));
        let output = cli(&["kernel", "--load", &spec, "--list"]);
        assert!(!output.status.success(), "SPK specification must reject a text PCK");
        assert!(stderr(&output).to_ascii_lowercase().contains("spk"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn kernel_file_spec_cannot_bypass_spk_hash() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::kernel_file_spec_cannot_bypass_spk_hash", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("unverified.bsp");
        std::fs::write(&path, synthetic_spk()).unwrap();
        let spec = format!("file:{}", path.display());
        let output = cli(&["kernel", "--load", &spec, "--list"]);
        assert!(!output.status.success(), "SPK must not load through the non-SPK file spec");
        assert!(stderr(&output).to_ascii_lowercase().contains("sha"), "explicit hash requirement: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn lsk_load_requires_verified_text_specification() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::lsk_load_requires_verified_text_specification", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        // Checkout line endings must not change which bytes each fixed test digest describes.
        let lf = include_str!("../../../crates/engine/tests/support/time-fixture.tls").replace("\r\n", "\n");
        for (ending, hash) in [
            ("\n", "11b06d82878ce7e0852ea1be7809add80a407a26fc4132e1e51261995d333909"),
            ("\r\n", "6bc8f0daf451827efb1f26ae637c910647389d39fcab984b894087e7e3a9f011"),
        ] {
            let path = temp_path("time-fixture.tls");
            std::fs::write(&path, lf.replace('\n', ending)).unwrap();
            let unverified = cli(&["kernel", "--load", &format!("file:{}", path.display()), "--list"]);
            assert!(!unverified.status.success());
            let verified = cli(&["kernel", "--load", &format!("text:{hash}:{}", path.display()), "--list"]);
            assert!(verified.status.success(), "{}", stderr(&verified));
            let bad = cli(&["kernel", "--load", &format!("text:{}:{}", "0".repeat(64), path.display()), "--list"]);
            assert!(!bad.status.success());
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn kernel_load_list_and_state() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::kernel_load_list_and_state", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("synthetic.bsp");
        std::fs::write(&path, synthetic_spk()).expect("synthetic spk");
        let path_text = spk_load_spec(&path, SYNTHETIC_SPK_SHA256);
        let output = cli(&["kernel", "--load", &path_text, "--list"]);
        assert!(output.status.success(), "kernel list failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("spk"), "list names the SPK kind: {text}");
        assert!(text.contains("\"target\":42"), "list shows the segment target: {text}");

        let output = cli(&["kernel", "--load", &path_text, "--target", "42", "--center", "0", "--et", "0"]);
        assert!(output.status.success(), "kernel state failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("\"x\""), "state has coordinates: {text}");
        assert!(text.contains("km"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
#[test]
fn kernel_orientation_with_local_pck() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::kernel_orientation_with_local_pck", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let Some(pck_path) = naif_kernel("moon_pa_de440_200625.bpc") else {
            return;
        };
        let path = format!("file:{}", pck_path.display());
        let output = cli(&["kernel", "--load", &path, "--list"]);
        assert!(output.status.success(), "pck list failed: {}", stderr(&output));
        let text = stdout(&output);
        let list_line = text.lines().rfind(|line| !line.trim().is_empty()).expect("list line");
        let list: Value = serde_json::from_str(list_line).expect("list json");
        let pck = list
            .get("kernels")
            .and_then(Value::as_array)
            .and_then(|kernels| kernels.iter().find(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("pck")))
            .expect("pck kernel");
        let segment = pck.get("segments").and_then(Value::as_array).and_then(|segments| segments.first()).expect("pck segment");
        let body = segment.get("body").and_then(Value::as_i64).expect("body").to_string();
        let frame = segment.get("frame").and_then(Value::as_i64).expect("frame").to_string();
        let start = segment.get("startEt").and_then(Value::as_f64).expect("start");
        let stop = segment.get("stopEt").and_then(Value::as_f64).expect("stop");
        let et = ((start + stop) * 0.5).to_string();
        let output = cli(&["kernel", "--load", &path, "--body", &body, "--frame", &frame, "--et", &et]);
        assert!(output.status.success(), "orientation failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("quaternion"), "orientation has a quaternion: {text}");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn kernel_script_and_errors() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::kernel_script_and_errors", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["kernel", "--target", "3", "--et", "0"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("no SPK kernel loaded"), "clear error: {}", stderr(&output));

        let output = cli(&["kernel", "--list"]);
        assert!(output.status.success(), "empty list: {}", stderr(&output));
        assert!(stdout(&output).contains("\"count\":0"));

        let missing = temp_path("missing.bsp");
        let output = cli(&["kernel", "--load", &format!("file:{}", missing.display()), "--list"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("kernel"), "load error: {}", stderr(&output));

        let spk_path = temp_path("script.bsp");
        std::fs::write(&spk_path, synthetic_spk()).expect("synthetic spk");
        let path = spk_path.to_string_lossy().to_string();
        let requests = [
            serde_json::json!({"method": "kernel.load", "params": {"path": path, "sha256": SYNTHETIC_SPK_SHA256}}),
            serde_json::json!({"method": "kernel.state", "params": {"target": 42, "center": 0, "et": 0.0}}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "kernel script failed: {}", stderr(&output));
        assert!(stdout(&output).contains("\"x\""));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn cli_mcp(input: &str) -> Output {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::cli_mcp", || stkcraft_trace::json!({"input":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mut child = Command::new(env!("CARGO_BIN_EXE_stkcraft-cli"))
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn stkcraft-cli mcp");
        child.stdin.as_mut().expect("stdin").write_all(input.as_bytes()).expect("write mcp input");
        child.wait_with_output().expect("wait for mcp")
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn mcp_responses(output: &Output) -> Vec<Value> {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::mcp_responses", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<Value> = (move || {
        stdout(output)
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("not JSON: {line}: {error}")))
            .collect()
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

fn tool_text(response: &Value) -> Value {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::tool_text", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let text = response
            .get("result")
            .and_then(|result| result.get("content"))
            .and_then(Value::as_array)
            .and_then(|content| content.first())
            .and_then(|content| content.get("text"))
            .and_then(Value::as_str)
            .expect("tool text");
        serde_json::from_str(text).expect("tool text is JSON")
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn mcp_initialize_lists_tools_and_bridges_commands() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::mcp_initialize_lists_tools_and_bridges_commands", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"scenario.sample","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"object.list","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"object.create.facility","arguments":{"name":"GS","lat":0.0,"lon":0.0,"height":0.0}}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"access.compute","arguments":{"from":"GS","to":"ISS (ZARYA)","startMinutes":0.0,"stopMinutes":60.0,"constraints":[{"type":"range","minKm":0.0,"maxKm":1000000.0}]}}}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"report.generate","arguments":{"kind":"object","format":"txt"}}}"#,
        r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"kernel.list","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"kernel.state","arguments":{"target":42,"center":0,"et":0.0}}}"#,
    ]
    .join("\n");
        let output = cli_mcp(&input);
        assert!(output.status.success(), "mcp exited: {}", stderr(&output));
        let responses = mcp_responses(&output);
        assert_eq!(responses.len(), 9, "one response per request, notification ignored: {responses:?}");
        for (index, response) in responses.iter().enumerate() {
            assert_eq!(response.get("jsonrpc").and_then(Value::as_str), Some("2.0"));
            assert_eq!(response.get("id").and_then(Value::as_u64), Some(index as u64 + 1));
        }
        assert_eq!(responses[0].get("result").and_then(|r| r.get("protocolVersion")).and_then(Value::as_str), Some("2024-11-05"));
        let tools = responses[1].get("result").and_then(|r| r.get("tools")).and_then(Value::as_array).expect("tools");
        for name in [
            "scenario.sample",
            "scenario.new",
            "object.list",
            "object.create.satellite",
            "object.create.facility",
            "access.compute",
            "report.generate",
            "kernel.list",
            "kernel.state",
        ] {
            assert!(tools.iter().any(|tool| tool.get("name").and_then(Value::as_str) == Some(name)), "tool list has {name}");
        }
        let sample = tool_text(&responses[2]);
        assert!(sample.get("objects").and_then(Value::as_array).is_some(), "sample output: {sample}");
        let listed = tool_text(&responses[3]);
        assert_eq!(listed.get("count").and_then(Value::as_u64), Some(2));
        let access = tool_text(&responses[5]);
        let windows = access.get("windows").and_then(Value::as_array).expect("access windows");
        assert_eq!(access.get("count").and_then(Value::as_u64), Some(windows.len() as u64));
        assert_eq!(access.get("from").and_then(Value::as_str), Some("GS"));
        assert_eq!(access.get("to").and_then(Value::as_str), Some("ISS (ZARYA)"));
        let report = tool_text(&responses[6]);
        assert!(report.get("content").and_then(Value::as_str).unwrap_or_default().contains("name"));
        let kernels = tool_text(&responses[7]);
        assert_eq!(kernels.get("count").and_then(Value::as_u64), Some(0));
        assert_eq!(responses[8].get("error").and_then(|e| e.get("code")).and_then(Value::as_i64), Some(-32603));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn mcp_notifications_and_protocol_errors() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::mcp_notifications_and_protocol_errors", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let input = [
            r#"not json"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"bogus"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bogus"}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":"bad"}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"initialize"}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"object.list","arguments":{}}}"#,
        ]
        .join("\n");
        let output = cli_mcp(&input);
        assert!(output.status.success(), "mcp exited: {}", stderr(&output));
        let responses = mcp_responses(&output);
        assert_eq!(responses.len(), 6, "notification is ignored: {responses:?}");
        let codes: Vec<Option<i64>> =
            responses.iter().map(|response| response.get("error").and_then(|e| e.get("code")).and_then(Value::as_i64)).collect();
        assert_eq!(codes, vec![Some(-32700), Some(-32601), Some(-32602), Some(-32602), None, Some(-32603)]);
        assert_eq!(responses[4].get("id").and_then(Value::as_u64), Some(5));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn mcp_stdout_is_json_only() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::mcp_stdout_is_json_only", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let input = [r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, ""].join("\n");
        let output = cli_mcp(&input);
        assert!(output.status.success());
        assert!(!stdout(&output).contains("stkcraft-cli mcp:"), "logs stay on stderr");
        for line in stdout(&output).lines().filter(|line| !line.trim().is_empty()) {
            let value: Value = serde_json::from_str(line).expect("stdout is JSON-RPC");
            assert_eq!(value.get("jsonrpc").and_then(Value::as_str), Some("2.0"));
        }
        assert!(stderr(&output).contains("stkcraft-cli mcp"), "startup log is on stderr: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn standards_dir() -> PathBuf {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::standards_dir", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let file = temp_path("standards-root");
        let dir = file.parent().expect("standards parent").to_path_buf();
        std::fs::write(dir.join("alpha.txt"), "alpha beta gamma standard text about NDM\n").expect("alpha.txt");
        std::fs::write(dir.join("handbook.md"), "# Handbook\n\nrevised alpha guidance\n").expect("handbook.md");
        dir
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn standards_cli_mount_status_search_and_get() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::standards_cli_mount_status_search_and_get", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["standards", "--status"]);
        assert!(output.status.success(), "status failed: {}", stderr(&output));
        assert!(stdout(&output).contains("\"mounted\":false"));

        let dir = standards_dir();
        let dir_text = dir.to_string_lossy().to_string();
        let output = cli(&["standards", "--mount", &dir_text, "--status"]);
        assert!(output.status.success(), "mount failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("\"mounted\":true"), "status: {text}");
        assert!(text.contains("\"documents\":2"), "documents: {text}");

        let output = cli(&["standards", "--mount", &dir_text, "--search", "alpha"]);
        assert!(output.status.success(), "search failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("alpha.txt"), "search hits: {text}");
        assert!(text.contains("\"count\""));

        let output = cli(&["standards", "--mount", &dir_text, "--get-path", "alpha.txt"]);
        assert!(output.status.success(), "get failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("\"sha256\""), "document metadata: {text}");
        assert!(text.contains("\"citation\""), "citation: {text}");

        let output = cli(&["standards", "--search", "alpha"]);
        assert!(!output.status.success(), "search without mount must fail");
        assert!(stderr(&output).contains("not mounted"), "clear error: {}", stderr(&output));

        let missing = temp_path("missing-standards").to_string_lossy().to_string();
        let output = cli(&["standards", "--mount", &missing]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("cannot mount standards library"), "mount error: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn ai_cli_status_consent_and_mock_ask() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::ai_cli_status_consent_and_mock_ask", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["ai", "--status"]);
        assert!(output.status.success(), "ai status failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("\"enabled\":false"), "default off: {text}");
        assert!(text.contains("\"consentRequired\":true"));

        let output = cli(&["ai", "--ask", "alpha"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("--consent"), "consent gate: {}", stderr(&output));

        let output = cli(&["ai", "--ask", "alpha", "--consent"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("AI is disabled"), "disabled: {}", stderr(&output));

        let dir = standards_dir();
        let output = cli(&["ai", "--standards", dir.to_string_lossy().as_ref(), "--enable-mock", "--ask", "alpha", "--consent"]);
        assert!(output.status.success(), "mock ask failed: {}", stderr(&output));
        let answer: Value = serde_json::from_str(stdout(&output).trim()).expect("ai answer JSON");
        assert_eq!(answer.get("provider").and_then(Value::as_str), Some("mock"));
        assert!(!answer.get("text").and_then(Value::as_str).unwrap_or_default().is_empty());
        assert!(answer.get("citations").and_then(Value::as_array).map(|citations| !citations.is_empty()).unwrap_or(false), "citations: {answer}");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn spawn_ai_http_server(status: &str, body: &str) -> (String, mpsc::Receiver<String>, thread::JoinHandle<()>) {
    let __trace = stkcraft_trace::begin(
        "apps::stkcraft-cli::tests::cli::spawn_ai_http_server",
        || stkcraft_trace::json!({"status":"redacted", "body":"redacted"}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock AI server");
        let address = listener.local_addr().expect("local addr");
        let (sender, receiver) = mpsc::channel();
        let status = status.to_string();
        let body = body.to_string();
        let handle = thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                socket.set_read_timeout(Some(std::time::Duration::from_secs(5))).ok();
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                loop {
                    let read = socket.read(&mut buffer).unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    if let Some(position) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..position]).to_string();
                        let length = headers.lines().find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            if name.eq_ignore_ascii_case("content-length") { value.trim().parse::<usize>().ok() } else { None }
                        });
                        if length.is_none_or(|length| request.len() >= position + 4 + length) {
                            break;
                        }
                    }
                }
                sender.send(String::from_utf8_lossy(&request).to_string()).ok();
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).ok();
            }
        });
        (format!("http://{address}"), receiver, handle)
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn ai_cli_http_provider_uses_env_key_and_does_not_leak_it() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::ai_cli_http_provider_uses_env_key_and_does_not_leak_it", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let (url, receiver, handle) = spawn_ai_http_server("200 OK", r#"{"choices":[{"message":{"role":"assistant","content":"http answer"}}]}"#);
        let output = Command::new(env!("CARGO_BIN_EXE_stkcraft-cli"))
            .args(["ai", "--enable-http", "--endpoint", url.as_str(), "--ask", "hello", "--consent"])
            .env("DEEPSEEK_API_KEY", "super-secret-key")
            .output()
            .expect("run ai http");
        assert!(output.status.success(), "ai http failed: {}", stderr(&output));
        let answer: Value = serde_json::from_str(stdout(&output).trim()).expect("ai http answer JSON");
        assert_eq!(answer.get("provider").and_then(Value::as_str), Some("http"));
        assert_eq!(answer.get("text").and_then(Value::as_str), Some("http answer"));
        assert!(!stdout(&output).contains("super-secret-key"));
        assert!(!stderr(&output).contains("super-secret-key"));
        let request = receiver.recv_timeout(std::time::Duration::from_secs(5)).expect("captured request");
        assert!(request.to_ascii_lowercase().contains("authorization: bearer super-secret-key"));
        handle.join().expect("mock server thread");

        let status = Command::new(env!("CARGO_BIN_EXE_stkcraft-cli"))
            .args(["ai", "--provider", "http", "--status"])
            .env_remove("DEEPSEEK_API_KEY")
            .output()
            .expect("ai http status");
        assert!(status.status.success());
        let value: Value = serde_json::from_str(stdout(&status).trim()).expect("status JSON");
        assert_eq!(value.get("provider").and_then(Value::as_str), Some("http"));
        assert_eq!(value.get("enabled").and_then(Value::as_bool), Some(false));

        let missing = Command::new(env!("CARGO_BIN_EXE_stkcraft-cli"))
            .args(["ai", "--enable-http", "--ask", "hello", "--consent"])
            .env_remove("DEEPSEEK_API_KEY")
            .output()
            .expect("ai http missing key");
        assert!(!missing.status.success());
        assert!(stderr(&missing).contains("DEEPSEEK_API_KEY"), "missing key error: {}", stderr(&missing));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn knowledge_cli_status_search_skill_and_system() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::knowledge_cli_status_search_skill_and_system", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = cli(&["knowledge", "--status"]);
        assert!(output.status.success(), "knowledge status failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("\"skills\":12"), "status: {text}");
        assert!(text.contains("\"objects\":12"));

        let output = cli(&["knowledge", "--list"]);
        assert!(output.status.success());
        assert!(stdout(&output).contains("\"skills\""));

        let output = cli(&["knowledge", "--search", "satellite", "--limit", "3"]);
        assert!(output.status.success(), "knowledge search failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("satellite.state") || text.contains("Satellite"), "search: {text}");

        let output = cli(&["knowledge", "--skill", "Satellite"]);
        assert!(output.status.success(), "knowledge skill failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("\"objectType\":\"Satellite\""), "skill: {text}");
        assert!(text.contains("\"properties\""));

        let output = cli(&["knowledge", "--system"]);
        assert!(output.status.success(), "knowledge system failed: {}", stderr(&output));
        assert!(stdout(&output).contains("STKCraft system knowledge"));

        let output = cli(&["knowledge", "--skill", "NO-SUCH-SKILL"]);
        assert!(!output.status.success());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn knowledge_cli_write_and_check_detect_drift() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::knowledge_cli_write_and_check_detect_drift", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root_file = temp_path("knowledge-root");
        let root = root_file.parent().expect("root parent").to_path_buf();
        let _ = std::fs::remove_dir_all(&root);
        let root_text = root.to_string_lossy().to_string();
        let output = cli(&["knowledge", "--write", "--root", &root_text]);
        assert!(output.status.success(), "knowledge write failed: {}", stderr(&output));
        assert!(root.join("pack.json").is_file());
        assert!(root.join("system/knowledge.md").is_file());
        let output = cli(&["knowledge", "--check", "--root", &root_text]);
        assert!(output.status.success(), "knowledge check failed: {}", stderr(&output));
        assert!(stdout(&output).contains("\"upToDate\":true"));

        let pack_path = root.join("pack.json");
        let mut contents = std::fs::read_to_string(&pack_path).expect("pack.json");
        contents.push(' ');
        std::fs::write(&pack_path, contents).expect("mutate pack.json");
        let output = cli(&["knowledge", "--check", "--root", &root_text]);
        assert!(!output.status.success(), "drift must fail the check");
        let text = stdout(&output);
        assert!(text.contains("\"upToDate\":false"), "drift report: {text}");
        assert!(text.contains("pack.json"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn mcp_exposes_knowledge_tools_and_system_resource() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::mcp_exposes_knowledge_tools_and_system_resource", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"stkcraft://knowledge/system"}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"knowledge.status","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"knowledge.search","arguments":{"query":"satellite","limit":3}}}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"knowledge.skill","arguments":{"id":"Satellite"}}}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"knowledge.system","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":8,"method":"resources/read","params":{"uri":"stkcraft://unknown"}}"#,
        ]
        .join("\n");
        let output = cli_mcp(&input);
        assert!(output.status.success(), "mcp failed: {}", stderr(&output));
        let responses = mcp_responses(&output);
        assert_eq!(responses.len(), 8);
        let tools = responses[0].get("result").and_then(|result| result.get("capabilities")).and_then(|capabilities| capabilities.get("resources"));
        assert!(tools.is_some(), "initialize advertises resources");
        let resources = responses[1].get("result").and_then(|result| result.get("resources")).and_then(Value::as_array).expect("resources");
        assert!(resources.iter().any(|resource| resource.get("uri").and_then(Value::as_str) == Some("stkcraft://knowledge/system")));
        let contents = responses[2].get("result").and_then(|result| result.get("contents")).and_then(Value::as_array).expect("contents");
        assert!(
            contents
                .first()
                .and_then(|content| content.get("text"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .contains("STKCraft system knowledge")
        );
        let status = tool_text(&responses[3]);
        assert_eq!(status.get("skills").and_then(Value::as_u64), Some(12));
        let search = tool_text(&responses[4]);
        assert!(search.get("hits").and_then(Value::as_array).map(|hits| !hits.is_empty()).unwrap_or(false));
        let skill = tool_text(&responses[5]);
        assert_eq!(skill.get("objectType").and_then(Value::as_str), Some("Satellite"));
        let system = tool_text(&responses[6]);
        assert!(system.get("markdown").and_then(Value::as_str).unwrap_or_default().contains("STKCraft system knowledge"));
        assert_eq!(responses[7].get("error").and_then(|error| error.get("code")).and_then(Value::as_i64), Some(-32602));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn scenario_set_and_object_visibility_script() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::scenario_set_and_object_visibility_script", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "scenario.set", "params": {"name": "Mission X", "duration": 60.0, "centralBody": "moon", "display": {"lengthUnit": "mi", "timeFormat": "utcg"}}}),
            serde_json::json!({"method": "object.visible", "params": {"name": "ISS (ZARYA)", "visible": false}}),
            serde_json::json!({"method": "object.list"}),
            serde_json::json!({"method": "object.info", "params": {"name": "ISS (ZARYA)"}}),
            serde_json::json!({"method": "scenario.info"}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "scenario script failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len(), "one line per command: {lines:?}");
        let set: Value = serde_json::from_str(lines[1]).expect("scenario.set JSON");
        assert_eq!(set.get("name").and_then(Value::as_str), Some("Mission X"));
        assert_eq!(set.get("durationMinutes").and_then(Value::as_f64), Some(60.0));
        assert_eq!(set.get("centralBody").and_then(Value::as_str), Some("moon"));
        let visible: Value = serde_json::from_str(lines[2]).expect("object.visible JSON");
        assert_eq!(visible.get("visible").and_then(Value::as_bool), Some(false));
        let list: Value = serde_json::from_str(lines[3]).expect("object.list JSON");
        assert_eq!(
            list.get("objects")
                .and_then(Value::as_array)
                .and_then(|objects| objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("ISS (ZARYA)")))
                .and_then(|object| object.get("visible"))
                .and_then(Value::as_bool),
            Some(false)
        );
        let info: Value = serde_json::from_str(lines[5]).expect("scenario.info JSON");
        assert_eq!(info.get("lengthUnit").and_then(Value::as_str), Some("mi"));
        assert_eq!(info.get("timeFormat").and_then(Value::as_str), Some("utcg"));
        assert_eq!(info.get("durationMinutes").and_then(Value::as_f64), Some(60.0));

        let bad = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.visible", "params": {"name": "NOPE", "visible": false}}),
        ]
        .iter()
        .map(|request| serde_json::to_string(request).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
        let failed = cli(&["run", "--script", &bad]);
        assert!(!failed.status.success());
        assert!(stderr(&failed).contains("line 2"), "failing line: {}", stderr(&failed));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn scenario_demo_script_and_sample_unchanged() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::scenario_demo_script_and_sample_unchanged", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let requests = [
            serde_json::json!({"method": "scenario.demo"}),
            serde_json::json!({"method": "object.list"}),
            serde_json::json!({"method": "access.settings"}),
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.list"}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "demo script failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len(), "one line per command: {lines:?}");
        let demo: Value = serde_json::from_str(lines[0]).expect("demo info JSON");
        assert_eq!(demo.get("name").and_then(Value::as_str), Some("Demo Scenario (historical TLE: 2026-11-08)"));
        assert_eq!(demo.get("objectCount").and_then(Value::as_u64), Some(6));
        let list: Value = serde_json::from_str(lines[1]).expect("object.list JSON");
        let names: Vec<&str> = list
            .get("objects")
            .and_then(Value::as_array)
            .map(|objects| objects.iter().filter_map(|object| object.get("name").and_then(Value::as_str)).collect())
            .unwrap_or_default();
        for name in ["Goldstone", "Madrid", "Target-A", "Goldstone Sensor"] {
            assert!(names.contains(&name), "demo list has {name}: {names:?}");
        }
        let sensor = list
            .get("objects")
            .and_then(Value::as_array)
            .and_then(|objects| objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("Goldstone Sensor")))
            .expect("demo sensor");
        assert_eq!(sensor.get("fov").and_then(|fov| fov.get("type")).and_then(Value::as_str), Some("cone"));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
        let settings: Value = serde_json::from_str(lines[2]).expect("access.settings JSON");
        assert_eq!(settings.get("stepSeconds").and_then(Value::as_f64), Some(30.0));
        assert_eq!(settings.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
        let sample: Value = serde_json::from_str(lines[3]).expect("sample info JSON");
        assert_eq!(sample.get("objectCount").and_then(Value::as_u64), Some(2));
        let sample_list: Value = serde_json::from_str(lines[4]).expect("sample list JSON");
        assert_eq!(sample_list.get("count").and_then(Value::as_u64), Some(2));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn kernel_bodies_lists_segments_and_errors() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::kernel_bodies_lists_segments_and_errors", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("bodies.bsp");
        std::fs::write(&path, synthetic_spk()).expect("synthetic spk");
        let path_text = spk_load_spec(&path, SYNTHETIC_SPK_SHA256);
        let output = cli(&["kernel", "--load", &path_text, "--bodies", "--et", "0"]);
        assert!(output.status.success(), "kernel bodies failed: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("\"target\":42"), "bodies: {text}");
        assert!(text.contains("\"unit\":\"km\""), "units: {text}");

        let output = cli(&["kernel", "--bodies"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("no SPK kernel loaded"), "clear error: {}", stderr(&output));

        let output = cli(&["kernel", "--load", &path_text, "--bodies", "--et", "1000"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("outside"), "coverage error: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn satellite_set_script_updates_tle_propagator_and_color() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::satellite_set_script_updates_tle_propagator_and_color", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "satellite.set", "params": {
                "name": "ISS (ZARYA)",
                "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345",
                "propagator": "j2",
                "color": [9, 8, 7]
            }}),
            serde_json::json!({"method": "object.info", "params": {"name": "ISS (ZARYA)"}}),
            serde_json::json!({"method": "object.state", "params": {"name": "ISS (ZARYA)", "minutes": 0.0}}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "satellite.set script failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len(), "one line per command: {lines:?}");
        let set: Value = serde_json::from_str(lines[1]).expect("satellite.set JSON");
        assert_eq!(set.get("kind").and_then(Value::as_str), Some("satellite"));
        assert_eq!(set.get("propagator").and_then(Value::as_str), Some("j2"));
        assert_eq!(set.get("colorHex").and_then(Value::as_str), Some("#090807"));
        let state: Value = serde_json::from_str(lines[3]).expect("state JSON");
        assert!(state.get("x").and_then(Value::as_f64).is_some());

        let bad = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "satellite.set", "params": {"name": "ISS (ZARYA)", "tle1": "only one line"}}),
        ]
        .iter()
        .map(|request| serde_json::to_string(request).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
        let failed = cli(&["run", "--script", &bad]);
        assert!(!failed.status.success());
        assert!(stderr(&failed).contains("line 2"), "failing line: {}", stderr(&failed));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn kernel_trajectory_samples_segments_and_errors() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::kernel_trajectory_samples_segments_and_errors", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = temp_path("trajectory.bsp");
        std::fs::write(&path, synthetic_spk()).expect("synthetic spk");
        let path_text = spk_load_spec(&path, SYNTHETIC_SPK_SHA256);
        let output = cli(&[
            "kernel",
            "--load",
            &path_text,
            "--trajectory",
            "--target",
            "42",
            "--center",
            "0",
            "--start-et",
            "-60",
            "--stop-et",
            "60",
            "--step-seconds",
            "30",
        ]);
        assert!(output.status.success(), "kernel trajectory failed: {}", stderr(&output));
        let text = stdout(&output);
        let trajectory_line = text.lines().rfind(|line| !line.trim().is_empty()).expect("trajectory line");
        let trajectory: Value = serde_json::from_str(trajectory_line).expect("trajectory JSON");
        assert_eq!(trajectory.get("count").and_then(Value::as_u64), Some(5));
        let samples = trajectory.get("samples").and_then(Value::as_array).expect("samples");
        assert_eq!(samples.first().and_then(|sample| sample.get("et")).and_then(Value::as_f64), Some(-60.0));

        let output = cli(&["kernel", "--trajectory", "--target", "42"]);
        assert!(!output.status.success(), "no kernels must fail");
        assert!(stderr(&output).contains("no SPK kernel loaded"), "clear error: {}", stderr(&output));

        let output = cli(&["kernel", "--trajectory"]);
        assert!(!output.status.success());
        assert!(stderr(&output).contains("--target"), "missing target: {}", stderr(&output));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn cross_body_objects_script() {
    let __trace = stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::cross_body_objects_script", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.create.satellite", "params": {"name": "MARS-ORBITER", "body": "mars", "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0, "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame": "icrf", "dynamicalConvention": "barycentricTdbScaled", "trueAnomalyDeg": 10.0}}}),
            serde_json::json!({"method": "object.create.facility", "params": {"name": "MARS-BASE", "body": "mars", "lat": 10.0, "lon": 20.0, "height": 0.5}}),
            serde_json::json!({"method": "object.list"}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "cross-body script failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), requests.len());
        let satellite: Value = serde_json::from_str(lines[1]).expect("satellite JSON");
        assert_eq!(satellite.get("body").and_then(Value::as_str), Some("mars"));
        assert_eq!(satellite.get("orbitType").and_then(Value::as_str), Some("elements"));
        assert_eq!(satellite["elements"]["epochTai"], serde_json::json!({"seconds":0,"nanoseconds":0}));
        assert_eq!(satellite["elements"]["frame"], "icrf");
        assert_eq!(satellite["elements"]["dynamicalConvention"], "barycentricTdbScaled");
        let list: Value = serde_json::from_str(lines[3]).expect("list JSON");
        assert_eq!(
            list.get("objects")
                .and_then(Value::as_array)
                .and_then(|objects| objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("MARS-ORBITER")))
                .and_then(|object| object.get("body"))
                .and_then(Value::as_str),
            Some("mars")
        );
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn satellite_set_switches_non_earth_to_earth_with_tle() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::satellite_set_switches_non_earth_to_earth_with_tle", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "satellite.set", "params": {"name": "ISS (ZARYA)", "body": "mars", "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0, "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame": "icrf", "dynamicalConvention": "barycentricTdbScaled", "trueAnomalyDeg": 10.0}}}),
            serde_json::json!({"method": "satellite.set", "params": {"name": "ISS (ZARYA)", "body": "earth", "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999", "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345"}}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "switch script failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(lines.len(), 3);
        let mars: Value = serde_json::from_str(lines[1]).expect("mars JSON");
        assert_eq!(mars.get("body").and_then(Value::as_str), Some("mars"));
        let earth: Value = serde_json::from_str(lines[2]).expect("earth JSON");
        assert_eq!(earth.get("body").and_then(Value::as_str), Some("earth"));
        assert_eq!(earth.get("orbitType").and_then(Value::as_str), Some("tle"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn object_state_geocentric_succeeds_and_unimplemented_global_origins_fail() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::object_state_geocentric_succeeds_and_unimplemented_global_origins_fail", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.list"}),
            serde_json::json!({"method": "object.state", "params": {"name": "ISS (ZARYA)", "minutes": 0.0}}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "origin script failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        let geo: Value = serde_json::from_str(lines[2]).expect("geo JSON");
        assert_eq!(geo.get("origin").and_then(Value::as_str), Some("geocentric"));
        for origin in ["ssb", "heliocentric"] {
            let bad = [
                serde_json::json!({"method": "scenario.sample"}),
                serde_json::json!({"method": "object.state", "params": {"name": "ISS (ZARYA)", "origin": origin}}),
            ]
            .iter()
            .map(|request| serde_json::to_string(request).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
            let failed = cli(&["run", "--script", &bad]);
            assert!(!failed.status.success());
            assert!(stderr(&failed).contains("geocentric to barycentric"), "unsupported {origin}: {}", stderr(&failed));
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn object_state_bodyfixed_script_and_invalid_origin() {
    let __trace =
        stkcraft_trace::begin("apps::stkcraft-cli::tests::cli::object_state_bodyfixed_script_and_invalid_origin", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let requests = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.state", "params": {"name": "ISS (ZARYA)", "frame": "bodyfixed", "minutes": 0.0}}),
            serde_json::json!({"method": "object.state", "params": {"name": "ISS (ZARYA)", "frame": "body_fixed", "minutes": 0.0}}),
        ];
        let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "bodyfixed script failed: {}", stderr(&output));
        let text = stdout(&output);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        let fixed: Value = serde_json::from_str(lines[1]).expect("bodyfixed JSON");
        assert_eq!(fixed.get("frame").and_then(Value::as_str), Some("bodyfixed"));
        assert_eq!(fixed.get("body").and_then(Value::as_str), Some("earth"));
        assert!(fixed.get("x").and_then(Value::as_f64).is_some());

        let bad = [
            serde_json::json!({"method": "scenario.sample"}),
            serde_json::json!({"method": "object.state", "params": {"name": "ISS (ZARYA)", "frame": "bodyfixed", "origin": "ssb"}}),
        ]
        .iter()
        .map(|request| serde_json::to_string(request).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
        let failed = cli(&["run", "--script", &bad]);
        assert!(!failed.status.success());
        assert!(stderr(&failed).contains("line 2"), "invalid bodyfixed/origin: {}", stderr(&failed));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
