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
    temp_path_in(&std::env::temp_dir(), &NEXT_PATH, name)
}

fn temp_path_in(root: &std::path::Path, next: &AtomicU64, name: &str) -> PathBuf {
    // A recycled PID can point at another run's files. Claim a new directory atomically.
    for _ in 0..1024 {
        let dir = root.join(format!("stkcraft-cli-{}-{}", std::process::id(), next.fetch_add(1, Ordering::Relaxed)));
        match std::fs::create_dir(&dir) {
            Ok(()) => return dir.join(name),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("cannot create CLI test directory: {e}"),
        }
    }
    panic!("no fresh CLI test directory after 1024 attempts")
}

#[test]
fn cli_temp_paths_preserve_files_after_process_id_reuse() {
    let root = temp_path("restart");
    std::fs::create_dir(&root).unwrap();
    let prior = temp_path_in(&root, &AtomicU64::new(0), "existing");
    std::fs::write(&prior, b"prior run").unwrap();
    let fresh = temp_path_in(&root, &AtomicU64::new(0), "existing");
    assert_ne!(prior, fresh);
    assert!(!fresh.exists());
    assert_eq!(std::fs::read(&prior).unwrap(), b"prior run");
    std::fs::remove_file(&prior).unwrap();
    std::fs::remove_dir(prior.parent().unwrap()).unwrap();
    std::fs::remove_dir(fresh.parent().unwrap()).unwrap();
    std::fs::remove_dir(&root).unwrap();
    std::fs::remove_dir(root.parent().unwrap()).unwrap();
}

fn cli(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_stkcraft-cli")).args(arguments).output().expect("run stkcraft-cli")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

#[test]
fn info_compute_pipe_closed_by_host_never_panics() {
    let project = temp_path("YARL.stkcraft");
    let mut engine = stkcraft_engine::Engine::new();
    engine.execute("scenario.new", &serde_json::json!({})).unwrap();
    engine
        .execute("object.create.facility", &serde_json::json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244}))
        .unwrap();
    engine.execute("scenario.save", &serde_json::json!({"path":project})).unwrap();
    for args in [
        vec!["info", "--compute"],
        vec!["run", "--script", r#"{"method":"kernel.list","params":{"summary":true}}"#],
        vec!["report", "--scenario", project.to_str().unwrap(), "--kind", "object"],
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_stkcraft-cli")).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        drop(child.stdout.take());
        let output = child.wait_with_output().unwrap();
        // A buffered write may finish first. Otherwise closing the reader is
        // an ordinary I/O error, never a Rust panic.
        assert!(output.status.success() || output.status.code() == Some(1), "{}", stderr(&output));
        assert!(!stderr(&output).contains("panicked"));
    }
    std::fs::remove_file(&project).unwrap();
    std::fs::remove_dir(project.parent().unwrap()).unwrap();
}

#[test]
fn info_compute_follows_command_schemas_and_real_task_availability() {
    let output = cli(&["info", "--compute"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let info: stkcraft_engine::compute::Capabilities = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(info.protocol_version, stkcraft_engine::compute::PROTOCOL_VERSION);
    assert_eq!(info.software_version, env!("CARGO_PKG_VERSION"));
    assert!(!info.persistent_tasks);
    let engine = stkcraft_engine::Engine::new();
    assert_eq!(info.commands.len(), engine.commands().len());
    for (row, spec) in info.commands.iter().zip(engine.commands()) {
        assert_eq!(row.id, spec.id);
        assert_eq!(row.effect, spec.effect.as_str());
        assert_eq!(row.task, stkcraft_engine::AnalysisJob::supports(spec.id));
        assert_eq!(row.input_schema, engine.param_schema(spec.id).unwrap());
    }
}

#[test]
fn info_prints_version_commands_and_mcp_status() {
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
}

fn read_png(path: &std::path::Path) -> (Value, Vec<u8>) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0u8; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    let records: Vec<_> = reader.info().uncompressed_latin1_text.iter().filter(|c| c.keyword == "STKCraft.EOP").collect();
    assert_eq!(records.len(), 1);
    (serde_json::from_str(&records[0].text).unwrap(), pixels)
}

fn read_png_orientation(path: &std::path::Path) -> Value {
    read_png(path).0
}

#[test]
fn render_writes_a_png() {
    let path = temp_path("render.png");
    let output = cli(&["render", "--out", path.to_string_lossy().as_ref(), "--width", "320", "--height", "200"]);
    assert!(output.status.success(), "render failed: {}", stderr(&output));
    let bytes = std::fs::read(&path).expect("rendered file");
    assert!(bytes.len() > 100, "png has content");
    assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert_eq!(read_png_orientation(&path)["eopSource"], "zero_default");
    assert!(stdout(&output).contains("(minutes: 0, eopSource: zero_default)"), "render names its time and EOP class: {}", stdout(&output));
}

#[test]
fn render_project_uses_its_own_time_and_preserves_existing_files() {
    use serde_json::json;
    let mut engine = stkcraft_engine::Engine::new();
    let project = temp_path("项目.stkcraft");
    engine.execute("scenario.new", &json!({"name":"Render"})).unwrap();
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let path = project.to_str().unwrap();
    let out = project.with_extension("png");
    let render = |target: &str| cli(&["render", "--project", path, "--out", target, "--minutes", "0.25", "--width", "64", "--height", "64"]);
    let before = std::fs::read(&project).unwrap();
    let output = render(out.to_str().unwrap());
    assert!(output.status.success(), "{}", stderr(&output));
    let line = stdout(&output);
    let record: Value = serde_json::from_str(line.lines().last().unwrap()).unwrap();
    assert_eq!(record["epochTai"], engine.execute("eop.at", &json!({"minutes":0.25})).unwrap()["epochTai"]);
    assert_eq!(record["eopSource"], "zero_default");
    assert_eq!(read_png_orientation(&out), record);
    assert!(record["quality"].is_null() && record["dailyEop"].is_null());
    assert!(!render(path).status.success());
    assert_eq!(std::fs::read(&project).unwrap(), before);
    let alias = project.with_file_name("copy.png");
    std::fs::hard_link(&project, &alias).unwrap();
    assert!(!render(alias.to_str().unwrap()).status.success());
    assert_eq!(std::fs::read(&project).unwrap(), before);
    assert!(!cli(&["render", "--out", path, "--eop-file", path]).status.success());
    std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
}

#[test]
fn render_draws_the_requested_minutes_and_refuses_a_non_finite_time() {
    let earlier = temp_path("earlier.png");
    let output = cli(&["render", "--out", earlier.to_string_lossy().as_ref(), "--width", "64", "--height", "64", "--minutes", "-15"]);
    assert!(output.status.success(), "render failed: {}", stderr(&output));
    assert!(stdout(&output).contains("(minutes: -15, eopSource: zero_default)"), "{}", stdout(&output));
    let later = temp_path("later.png");
    let output = cli(&["render", "--out", later.to_string_lossy().as_ref(), "--width", "64", "--height", "64", "--minutes", "30"]);
    assert!(output.status.success(), "render failed: {}", stderr(&output));
    assert!(stdout(&output).contains("(minutes: 30, eopSource: zero_default)"), "{}", stdout(&output));
    // Different metadata alone would also change the file bytes.
    assert_ne!(read_png(&earlier).1, read_png(&later).1, "different times draw different scenes");
    for bad in ["NaN", "inf"] {
        let path = temp_path("refused.png");
        std::fs::write(&path, b"unchanged").unwrap();
        let output = cli(&["render", "--out", path.to_string_lossy().as_ref(), "--width", "64", "--height", "64", "--minutes", bad]);
        assert!(!output.status.success(), "{bad} was accepted: {}", stdout(&output));
        assert!(stderr(&output).contains("minutes"), "{bad}: {}", stderr(&output));
        assert_eq!(std::fs::read(&path).unwrap(), b"unchanged", "{bad} overwrote the file");
    }
}

#[test]
fn run_script_executes_multiple_lines() {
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
}

#[test]
fn run_script_ignores_blank_lines_and_comments() {
    let script = "\n# comment\n{\"method\":\"scenario.sample\"}\n";
    let output = cli(&["run", "--script", script]);
    assert!(output.status.success(), "blank lines and comments are skipped: {}", stderr(&output));
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "one command executed: {lines:?}");
}

#[test]
fn run_script_reports_malformed_json() {
    let output = cli(&["run", "--script", "{"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("line 1"), "mentions the line number: {}", stderr(&output));
}

#[test]
fn run_script_reports_unknown_command() {
    let output = cli(&["run", "--script", "{\"method\":\"nope.nope\"}"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("unknown command"), "clear error: {}", stderr(&output));
}

#[test]
fn empty_script_is_rejected() {
    let output = cli(&["run", "--script", "   \n\n"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("no commands"), "clear error: {}", stderr(&output));
}

#[test]
fn m1_workflow_script_creates_units_undo_save_load_and_list() {
    let path = temp_path("m1-workflow.stkcraft");
    let path_text = path.to_string_lossy().to_string();
    let requests = [
        serde_json::json!({"method": "scenario.sample"}),
        serde_json::json!({"method": "object.create.facility", "params": {"body": "earth", "name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5}}),
        serde_json::json!({"method": "object.create.target", "params": {"body": "earth", "name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1}}),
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
    assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(14));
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
}

#[test]
fn run_script_reports_the_failing_line_number() {
    let requests = [
        serde_json::json!({"method": "scenario.sample"}),
        serde_json::json!({"method": "object.create.facility", "params": {"body": "earth", "name": "FAC", "lat": 91.0, "lon": 0.0, "height": 0.0}}),
        serde_json::json!({"method": "object.list"}),
    ];
    let script = requests.iter().map(|request| serde_json::to_string(request).unwrap()).collect::<Vec<_>>().join("\n");
    let output = cli(&["run", "--script", &script]);
    assert!(!output.status.success());
    let error = stderr(&output);
    assert!(error.contains("line 2"), "mentions the failing line: {error}");
    assert!(error.contains("object.create.facility"), "mentions the command: {error}");
}

#[test]
fn m2_workflow_body_frame_eop_state_save_load_info() {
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
    assert_eq!(state.get("body").and_then(Value::as_str), Some("earth"), "body is the owner, not the display body");
    assert_eq!(state.get("centralBody").and_then(Value::as_str), Some("moon"));
    let saved: Value = serde_json::from_str(lines[5]).expect("save json");
    assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(14));
    let info: Value = serde_json::from_str(lines[7]).expect("info json");
    assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("moon"));
    assert_eq!(info.get("displayFrame").and_then(Value::as_str), Some("ecef"));
    assert_eq!(info.get("eop").and_then(|e| e.get("ut1MinusUtcS")).and_then(Value::as_f64), Some(-0.2));
}

#[test]
fn m3_workflow_propagator_state_subpoint_save_load_info() {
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
    assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(14));
    let info: Value = serde_json::from_str(lines[6]).expect("info json");
    assert!(
        info.get("propagators")
            .and_then(Value::as_array)
            .map(|propagators| propagators.iter().any(|propagator| propagator.get("name").and_then(Value::as_str) == Some("ISS (ZARYA)")
                && propagator.get("propagator").and_then(Value::as_str) == Some("j2")))
            .unwrap_or(false),
        "info reflects the J2 propagator: {info}"
    );
}

#[test]
fn m4_workflow_sensor_facility_save_load_object_info() {
    let path = temp_path("m4-workflow.stkcraft");
    let path_text = path.to_string_lossy().to_string();
    let requests = [
        serde_json::json!({"method": "scenario.sample"}),
        serde_json::json!({"method": "object.create.facility", "params": {"body": "earth", "name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5}}),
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
    assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(14));
    let loaded: Value = serde_json::from_str(lines[8]).expect("loaded object.info json");
    assert_eq!(loaded.get("fov").and_then(|f| f.get("halfWidthDeg")).and_then(Value::as_f64), Some(20.0));
    assert_eq!(loaded.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));
}

#[test]
fn m5_workflow_access_settings_compute_save_load() {
    let path = temp_path("m5-workflow.stkcraft");
    let path_text = path.to_string_lossy().to_string();
    let requests = [
        serde_json::json!({"method": "scenario.sample"}),
        serde_json::json!({"method": "object.create.facility", "params": {"body": "earth", "name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0}}),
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
    assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(14));
    let after_load: Value = serde_json::from_str(lines[6]).expect("access after load json");
    assert_eq!(after_load.get("stepSeconds").and_then(Value::as_f64), Some(30.0), "settings survive save/load");
    assert_eq!(after_load.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
    assert!(after_load.get("count").and_then(Value::as_u64).unwrap_or(0) > 0);
}

#[test]
fn mission_pair_cli_distinguishes_omitted_start_from_explicit_zero() {
    let path = temp_path("offset.stkcraft");
    let mut scenario = stkcraft_scenario::Scenario::sample();
    scenario.start = scenario.epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(120.0).unwrap()).unwrap();
    scenario.stop = scenario.epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(240.0).unwrap()).unwrap();
    scenario.save_to_path(&path).unwrap();
    let path_text = path.to_string_lossy();
    let mut args = vec!["report", "--scenario", &path_text, "--kind", "orbit", "--target", "ISS (ZARYA)", "--format", "csv"];
    for expected in ["2.000,", "0.000,"] {
        let output = cli(&args);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stdout(&output).lines().find(|s| !s.starts_with('#') && !s.starts_with("minutes")).unwrap().starts_with(expected));
        args.extend(["--start-minutes", "0"]);
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn report_subcommand_generates_txt_csv_and_files() {
    let output = cli(&["report", "--kind", "orbit", "--target", "ISS (ZARYA)", "--stop-minutes", "60", "--format", "txt"]);
    assert!(output.status.success(), "report txt failed: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("minutes"), "report text: {text}");
    assert!(text.contains("x_km"));

    let output = cli(&["report", "--kind", "orbit", "--target", "ISS (ZARYA)", "--stop-minutes", "60", "--format", "csv"]);
    assert!(output.status.success(), "report csv failed: {}", stderr(&output));
    assert!(
        stdout(&output)
            .strip_prefix("# EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)\n")
            .is_some_and(|rest| rest.starts_with("minutes,")),
        "zero-EOP comment line, then the header: {}",
        stdout(&output)
    );

    let path = temp_path("report.csv");
    let output = cli(&["report", "--kind", "object", "--format", "csv", "--out", path.to_string_lossy().as_ref()]);
    assert!(output.status.success(), "report file failed: {}", stderr(&output));
    let stored = std::fs::read_to_string(&path).expect("report file");
    assert!(
        stored
            .strip_prefix("# EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)\n")
            .is_some_and(|rest| rest.starts_with("name,kind,parent")),
        "zero-EOP comment line, then the header: {}",
        stored
    );
}

#[test]
fn report_subcommand_exports_svg_and_png_charts() {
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
}

#[test]
fn report_script_runs_commands() {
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
}

#[test]
fn access_cli_preserves_conditions_and_checks_reference_before_export() {
    let project = temp_path("access.stkcraft");
    let create = serde_json::json!({"method":"scenario.demo"});
    let save = serde_json::json!({"method":"scenario.save","params":{"path":project}});
    let status = cli(&["run", "--script", &format!("{create}\n{save}")]);
    assert!(status.status.success(), "{}", stderr(&status));
    let args = [
        "report",
        "--scenario",
        project.to_str().unwrap(),
        "--kind",
        "access",
        "--from",
        "Goldstone",
        "--to",
        "ISS (ZARYA)",
        "--start-minutes",
        "1950",
        "--stop-minutes",
        "1955",
        "--step-seconds",
        "300",
        "--tolerance-seconds",
        "0.05",
        "--search-mode",
        "adaptive",
        "--format",
        "csv",
        "--constraints-json",
        r#"[{"type":"minElevation","minElevationDeg":10}]"#,
    ];
    let output = cli(&args);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("stepSeconds=300 toleranceSeconds=0.05"));
    assert_eq!(text.lines().filter(|s| !s.starts_with('#')).count(), 2);
    let hash = text.split("contextSha256=").nth(1).unwrap().split_whitespace().next().unwrap();
    let path = temp_path("checked-access.svg");
    let mut cmd = args.to_vec();
    cmd.extend(["--chart", "svg", "--out", path.to_str().unwrap(), "--expected-context-sha256", hash]);
    let chart = cli(&cmd);
    assert!(chart.status.success(), "{}", stderr(&chart));
    let svg = std::fs::read_to_string(&path).unwrap();
    assert!(svg.contains("data-lane=\"gap\""));
    cmd.pop();
    let different = "a".repeat(64);
    cmd.push(&different);
    assert!(!cli(&cmd).status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), svg);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(project).unwrap();
    for bad in ["null", "{", "{}"] {
        assert!(!cli(&["report", "--kind", "access", "--from", "Goldstone", "--to", "ISS (ZARYA)", "--constraints-json", bad]).status.success());
    }
    assert!(!cli(&["report", "--kind", "object", "--step-seconds", "2"]).status.success());
    assert!(!cli(&["report", "--kind", "access", "--from", "Goldstone", "--to", "ISS (ZARYA)", "--step-seconds", "NaN"]).status.success());
}

#[test]
fn orbit_cli_exports_exact_grid_and_velocity_chart() {
    let output = cli(&[
        "report",
        "--kind",
        "orbit",
        "--target",
        "ISS (ZARYA)",
        "--start-minutes",
        "0",
        "--stop-minutes",
        "1.25",
        "--sample-seconds",
        "30",
        "--format",
        "csv",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("orbit-icrf-v1"));
    let times = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
        .map(|line| line.split(',').next().unwrap().parse::<f64>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(times, [0.0, 0.5, 1.0, 1.25]);
    let path = temp_path("orbit-velocity.svg");
    let plot =
        cli(&["report", "--kind", "orbit", "--target", "ISS (ZARYA)", "--series", "velocity", "--chart", "svg", "--out", path.to_str().unwrap()]);
    assert!(plot.status.success(), "{}", stderr(&plot));
    assert!(std::fs::read_to_string(&path).unwrap().contains("VX KM/S"));
    std::fs::remove_file(path).unwrap();
    assert!(!cli(&["report", "--kind", "orbit", "--target", "ISS (ZARYA)", "--sample-seconds", "NaN"]).status.success());
}

#[test]
fn report_rejects_missing_project_without_disclosing_its_path() {
    let path = temp_path("private-missing-report.stkcraft");
    let out = cli(&["report", "--kind", "object", "--scenario", path.to_str().unwrap()]);
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(stderr(&out).contains("cannot load project"));
    assert!(!stderr(&out).contains("private-missing-report"));
}

#[test]
fn report_errors_are_clear() {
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
}

fn push_i32(bytes: &mut [u8], offset: usize, value: i32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn push_f64(bytes: &mut [u8], offset: usize, value: f64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

/// Minimal SPK type 9 DAF with one segment: target 42 around center 0, et -60..60.
fn synthetic_spk() -> Vec<u8> {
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
    push_i32(&mut bytes, summary + 36, 1040);
    let data = 8192;
    let states = [(-60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0), (60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0)];
    let mut word = data;
    for (_, x, y, z, vx, vy, vz) in states {
        for value in [x, y, z, vx, vy, vz] {
            push_f64(&mut bytes, word, value);
            word += 8;
        }
    }
    // NAIF type 9 layout after the states: the epochs, the degree (1) and N (2).
    for value in states.map(|state| state.0).into_iter().chain([1.0, 2.0]) {
        push_f64(&mut bytes, word, value);
        word += 8;
    }
    bytes
}
fn naif_kernel(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").join(name);
    if path.is_file() { std::fs::canonicalize(&path).ok() } else { None }
}

// Hashes are for this test's synthetic byte fixtures, not an assertion of external provenance.
const SYNTHETIC_SPK_SHA256: &str = "2989b5bc64ad91b37a7fe6759c0690b316d06d927ffb17717cd3560d2360385b";
const SECOND_SPK_SHA256: &str = "991d637479e6dd7c6868ca7c0386e015db8ad619d04e2417bce89debeb3ee9fd";

fn spk_load_spec(path: &std::path::Path, hash: &str) -> String {
    format!("spk:{hash}:{}", path.display())
}

#[test]
fn kernel_load_specs_preserve_mixed_order_and_spk_priority() {
    let root = temp_path("directory with spaces");
    std::fs::create_dir_all(&root).unwrap();
    let first = root.join("z-first.bsp");
    let second = root.join("a-last.bsp");
    let pck = root.join("params.tpc");
    let mut second_bytes = synthetic_spk();
    push_f64(&mut second_bytes, 8192, 8000.0);
    push_f64(&mut second_bytes, 8192 + 6 * 8, 7900.0);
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
}

#[test]
fn kernel_load_rejects_bad_specs_and_wrong_hash() {
    for spec in ["", "plain.bsp", "unknown:foo", "file:", "spk:abc:path", "spk:zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz:path"]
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
}

#[test]
fn spk_spec_rejects_non_spk_file() {
    let path = temp_path("wrong-type.tpc");
    std::fs::write(&path, "KPL/PCK\n\\begindata\nBODY499_GM = 42828.0\n").unwrap();
    let spec = spk_load_spec(&path, &"0".repeat(64));
    let output = cli(&["kernel", "--load", &spec, "--list"]);
    assert!(!output.status.success(), "SPK specification must reject a text PCK");
    assert!(stderr(&output).to_ascii_lowercase().contains("spk"));
}

#[test]
fn kernel_file_spec_cannot_bypass_spk_hash() {
    let path = temp_path("unverified.bsp");
    std::fs::write(&path, synthetic_spk()).unwrap();
    let spec = format!("file:{}", path.display());
    let output = cli(&["kernel", "--load", &spec, "--list"]);
    assert!(!output.status.success(), "SPK must not load through the non-SPK file spec");
    assert!(stderr(&output).to_ascii_lowercase().contains("sha"), "explicit hash requirement: {}", stderr(&output));
}

#[test]
fn lsk_load_requires_verified_text_specification() {
    // Git checkout line endings must not change which bytes each fixed test digest describes.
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
}

#[test]
fn kernel_load_list_and_state() {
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
}
#[test]
fn kernel_orientation_with_local_pck() {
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
}

#[test]
fn kernel_script_and_errors() {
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
}

fn cli_mcp(input: &str) -> Output {
    cli_mcp_args(&[], input)
}

fn cli_mcp_args(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_stkcraft-cli"))
        .arg("mcp")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn stkcraft-cli mcp");
    child.stdin.as_mut().expect("stdin").write_all(input.as_bytes()).expect("write mcp input");
    child.wait_with_output().expect("wait for mcp")
}

fn mcp_responses(output: &Output) -> Vec<Value> {
    stdout(output)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("not JSON: {line}: {error}")))
        .collect()
}

fn tool_text(response: &Value) -> Value {
    let text = response
        .get("result")
        .and_then(|result| result.get("content"))
        .and_then(Value::as_array)
        .and_then(|content| content.first())
        .and_then(|content| content.get("text"))
        .and_then(Value::as_str)
        .expect("tool text");
    serde_json::from_str(text).expect("tool text is JSON")
}

#[path = "../../../tests/support/binary_pck.rs"]
mod pck_fixture;

#[path = "cli/native_pointing.rs"]
mod native_pointing;

#[path = "cli/text_pck.rs"]
mod text_pck;

#[test]
fn verified_orientation_mcp_uses_host_selection_only() {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    let file = temp_path("private-orientation.bpc");
    let bytes = pck_fixture::binary_pck(std::f64::consts::FRAC_PI_2);
    let digest = format!("{:x}", Sha256::digest(&bytes));
    std::fs::write(&file, &bytes).unwrap();
    let path = file.to_str().unwrap();
    let args = ["--read-only", "--binary-pck", path, "--binary-pck-sha256", &digest];
    let tool =
        |id: u8, name: &str, arguments: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}});
    let init = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}});
    let invoke = |args: &[&str], requests: &[Value]| {
        let mut input = init.to_string();
        input.push('\n');
        for req in requests {
            input.push_str(&req.to_string());
            input.push('\n');
        }
        cli_mcp_args(args, &input)
    };
    let list = tool(1, "kernel.list", json!({"summary":true}));
    let first = invoke(&args, &[list]);
    assert!(first.status.success(), "{}", stderr(&first));
    let replies = mcp_responses(&first);
    let summary = &replies[1]["result"]["structuredContent"];
    assert_eq!(summary["kernels"][0]["sha256"], digest);
    let pin = summary["loadedKernelSetSha256"].as_str().unwrap();
    let result = invoke(
        &args,
        &[
            tool(1, "kernel.orientation", json!({"body":31008,"frame":1,"et":1000.,"expectedKernelSetSha256":pin})),
            tool(2, "kernel.orientation", json!({"body":31008,"frame":1,"et":0.})),
            tool(3, "kernel.orientation", json!({"body":31008,"frame":1,"et":0.,"expectedKernelSetSha256":"0".repeat(64)})),
            tool(4, "kernel.load", json!({"path":path})),
            tool(5, "kernel.orientation", json!({"body":31008,"frame":1,"et":0.,"path":path})),
        ],
    );
    assert!(result.status.success(), "{}", stderr(&result));
    assert!(!stdout(&result).contains("private-orientation.bpc"));
    let rows = mcp_responses(&result);
    assert_eq!(rows.len(), 6);
    for row in &rows[1..3] {
        let v = &row["result"]["structuredContent"];
        assert_eq!(v["kernelSha256"], digest);
        assert!(v.get("kernel").is_none());
        assert_eq!(v["eulerRatesRadS"], json!([0., 0., 0.]));
        for (i, expected) in [std::f64::consts::FRAC_1_SQRT_2, 0., 0., std::f64::consts::FRAC_1_SQRT_2].into_iter().enumerate() {
            assert!((v["quaternion"][i].as_f64().unwrap() - expected).abs() < 1e-14);
        }
    }
    assert_eq!(rows[1]["result"]["structuredContent"]["loadedKernelSetSha256"], pin);
    assert_eq!(rows[3]["result"]["structuredContent"]["class"], "stale_analysis");
    assert_eq!(rows[4]["error"]["code"], -32602);
    assert_eq!(rows[5]["error"]["code"], -32602);
    for invalid in [&args[..3], &["--binary-pck", path, "--binary-pck-sha256", &"0".repeat(64)]] {
        let failed = invoke(invalid, &[]);
        assert!(!failed.status.success() && stdout(&failed).is_empty());
    }
    std::fs::remove_file(file).unwrap();
}

#[test]
fn mcp_project_read_only_filters_list_and_invocation_even_before_initialize() {
    use serde_json::json;
    let path = temp_path("tracks.stkcraft");
    let sentinel = temp_path("existing.csv");
    std::fs::write(&sentinel, b"preserve").unwrap();
    let mut engine = stkcraft_engine::Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let scene = engine.scenario.as_ref().unwrap();
    let row = json!({"fromId":scene.object("ISS (ZARYA)").unwrap().id(),"toId":scene.object("GPS BIIR-5").unwrap().id(),
        "filters":{"los":true},"visible":false,"swatch":0});
    let view = json!({"name":"Saved","tracks":[row],"compact":false,"left":0.0,"zoomPower":0,"selected":0});
    engine.execute("timeline.set", &json!({"view":view})).unwrap();
    engine.execute("scenario.save", &json!({"path":path})).unwrap();
    let before = std::fs::read(&path).unwrap();
    let call =
        |id: usize, name: &str, arguments: Value| json!({"id":id,"jsonrpc":"2.0","method":"tools/call","params":{"name":name,"arguments":arguments}});
    let requests = [
        call(0, "scenario.new", json!({"name":"overwrite"})),
        json!({"id":1,"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"id":2,"jsonrpc":"2.0","method":"tools/list"}),
        call(3, "report.generate", json!({"kind":"object","path":sentinel})),
        call(4, "report.preview", json!({"kind":"object","path":sentinel})),
        call(5, "timeline.compute", json!({"name":"Saved"})),
        call(6, "timeline.list", json!({})),
        call(7, "report.preview", json!({"kind":"object"})),
        call(8, "timeline.compute", json!({"name":"absent"})),
        call(9, "scenario.load", json!({"path":path})),
        call(10, "scenario.info", Value::Null),
        call(11, "timeline.remove", json!({"name":"Saved"})),
        call(12, "scenario.sample", json!({})),
        call(13, "object.create.facility", json!({})),
        call(14, "object.create.sensor", json!({})),
        call(15, "sensor.set", json!({})),
        call(16, "access.settings", json!({"stepSeconds":1.0})),
        call(17, "timeline.set", json!({"view":view})),
        call(18, "scenario.set", json!({"startMinutes":1.,"stopMinutes":2.})),
        call(19, "object.create.constellation", json!({"name":"Pair","memberIds":[]})),
        call(20, "constellation.set", json!({"name":"Pair","memberIds":[]})),
        call(21, "object.create.chain", json!({})),
        call(22, "chain.set", json!({})),
        call(
            23,
            "access.intervals.import",
            json!({"text":"stk.v.13.1\nBEGIN IntervalList\nBEGIN Intervals\n0 0.06\nEND Intervals\nEND IntervalList","action":"exclude","endpoint":"to"}),
        ),
        call(24, "access.intervals.export", json!({"windowsMinutes":[[0.,0.001]],"format":"utcg"})),
        call(25, "access.intervals.export", json!({"path":sentinel,"windowsMinutes":[[0.,0.001]],"format":"utcg"})),
    ];
    let input = requests.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
    let out = cli_mcp_args(&["--project", path.to_str().unwrap(), "--read-only"], &input);
    assert!(out.status.success(), "{}", stderr(&out));
    let r = mcp_responses(&out);
    assert_eq!(r.len(), requests.len());
    assert_eq!(r[1]["result"]["protocolVersion"], "2025-06-18");
    let tools = r[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 26);
    for name in ["access.intervals.import", "access.intervals.export"] {
        assert!(tools.iter().any(|t| t["name"] == name));
    }
    assert!(tools.iter().any(|t| t["name"] == "chain.access"));
    assert!(!tools.iter().any(|t| matches!(t["name"].as_str(), Some("object.create.chain" | "chain.set"))));
    assert!(tools.iter().any(|t| t["name"] == "constellation.access"));
    assert!(!tools.iter().any(|t| matches!(t["name"].as_str(), Some("object.create.constellation" | "constellation.set"))));
    let relative = tools.iter().find(|t| t["name"] == "object.relative").unwrap();
    assert_eq!(relative["inputSchema"]["properties"]["timesMinutes"]["maxItems"], 64);
    let elements = tools.iter().find(|t| t["name"] == "object.elements").unwrap();
    assert_eq!(elements["inputSchema"]["properties"]["timesMinutes"]["maxItems"], 64);
    assert!(tools.iter().any(|tool| tool["name"] == "kernel.constants" && tool["annotations"]["readOnlyHint"] == true));
    assert!(tools.iter().any(|tool| tool["name"] == "kernel.orientation"));
    let subpoint = tools.iter().find(|t| t["name"] == "object.subpoint").unwrap();
    assert_eq!(subpoint["inputSchema"]["properties"]["kinematics"]["type"], "boolean");
    assert!(tools.iter().any(|t| t["name"] == "propagate.track"));
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let spec = engine.commands().iter().find(|s| s.id == name).unwrap();
        assert!(spec.effect.is_read_only());
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["inputSchema"], engine.param_schema(name).unwrap());
    }
    for i in [0, 3, 4, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 25] {
        assert_eq!(r[i]["error"]["code"], -32602, "{}", r[i]);
        assert!(r[i].get("result").is_none());
    }
    for i in [4, 8, 10] {
        assert_eq!(r[i]["error"]["data"]["class"], "invalid_params");
    }
    for i in [5, 6, 7, 23, 24] {
        let result = tool_text(&r[i]);
        assert_eq!(r[i]["result"]["structuredContent"], result);
        assert_eq!(result, engine.execute(requests[i]["params"]["name"].as_str().unwrap(), &requests[i]["params"]["arguments"]).unwrap());
    }
    assert_eq!(tool_text(&r[5])["view"], view);
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"preserve");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

fn iss_saved_view() -> (stkcraft_engine::Engine, Value) {
    use serde_json::json;
    use stkcraft_engine::Engine;
    let oem = PathBuf::from(std::env::var_os("STKCRAFT_ISS_OEM_XML").expect("set STKCRAFT_ISS_OEM_XML"));
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"ISS"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2026-12-18T12:00:00Z"})).unwrap();
    let scene = engine.scenario.as_mut().unwrap();
    scene.start = scene.epoch;
    scene.stop = scene.time_at(1440.0).unwrap();
    engine.execute("access.settings", &json!({"stepSeconds":5,"toleranceSeconds":0.1})).unwrap();
    let hash = "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad";
    engine.execute("object.import.oem", &json!({"path":oem,"sha256":hash,"name":"Nodes"})).unwrap();
    engine
        .execute(
            "object.import.oem",
            &json!({"path":oem,"sha256":hash,"name":"Cubic",
        "missingInterpolation":{"method":"HERMITE","degree":3}}),
        )
        .unwrap();
    for (name, lat, lon, height) in [("YARL", -29.0464, 115.3467, 0.244), ("GRZL", 47.0671, 15.4933, 0.5394), ("GODL", 39.0206, -76.8277, 0.019184)] {
        engine.execute("object.create.facility", &json!({"name":name,"body":"earth","lat":lat,"lon":lon,"height":height})).unwrap();
    }
    let id = |name: &str| engine.scenario.as_ref().unwrap().object(name).unwrap().id();
    let tracks: Vec<_> = [("YARL", 0), ("GODL", 2), ("GRZL", 1)]
        .into_iter()
        .map(|(station, swatch)| json!({"fromId":id(station),"toId":id("Cubic"),"filters":{"los":true},"visible":station!="GODL","swatch":swatch}))
        .collect();
    let view = json!({"name":"Daily","tracks":tracks,"compact":true,"selected":1,"zoomPower":1,"left":0.5});
    engine.execute("timeline.set", &json!({"view":view})).unwrap();
    (engine, view)
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn mcp_mounted_sensor_retargets_in_memory_and_preserves_the_project() {
    use serde_json::json;
    let (mut engine, _) = iss_saved_view();
    let file = std::env::var("STKCRAFT_IERS_A").unwrap();
    engine
        .execute("eop.load", &json!({"path":file,"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}))
        .unwrap();
    let project = temp_path("mounted-oem.stkcraft");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let before = std::fs::read(&project).unwrap();
    let mut calls = vec![json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}).to_string()];
    let mut expected = Vec::new();
    let mut call = |method: &str, arguments: Value| {
        calls.push(json!({"jsonrpc":"2.0","id":calls.len(),"method":"tools/call","params":{"name":method,"arguments":arguments}}).to_string());
        let result = engine.execute(method, &arguments).unwrap();
        expected.push(result.clone());
        result
    };
    let sensor = call(
        "object.create.sensor",
        json!({"name":"Look","parent":"Cubic","fovType":"cone","halfAngleDeg":1.,"boresight":"tracking","target":"YARL"}),
    );
    let pos = json!({"name":"Look","frame":"ecef","minutes":145.});
    let first = call("object.state", pos.clone());
    let look = json!({"name":"Look","minutes":145.});
    let initial = call("sensor.pointing", look.clone());
    assert_eq!(initial["stateContext"]["sources"][0], first["stateContext"]["sources"][0]);
    assert_eq!(initial["stateContext"]["sources"][1]["objectId"], sensor["boresight"]["targetId"]);
    assert_eq!(initial["stateContext"]["dailyEop"]["used"], true);
    assert_eq!(initial["frame"], "ecef");
    assert_eq!(initial["axesModel"], "local-az-el-v1");
    assert!(initial["width"].is_array() && initial["height"].is_array());
    let track = call("propagate.track", json!({"name":"Look","minutes":150.,"step":1.}));
    assert_eq!(track["stateContext"]["sources"][0]["positionSourceId"], sensor["parentId"]);
    let pair = json!({"from":"Look","to":"YARL","constraints":["los","tracking"],"startMinutes":140.,"stopMinutes":150.});
    let access = call("access.compute", pair.clone());
    assert_eq!(access["count"], 1);
    let updated = call("sensor.set", json!({"name":"Look","boresight":"tracking","target":"GRZL"}));
    assert_eq!(updated["objectId"], sensor["objectId"]);
    assert_ne!(updated["boresight"]["targetId"], sensor["boresight"]["targetId"]);
    assert_eq!(call("object.state", pos), first);
    let changed = call("sensor.pointing", look);
    assert_eq!(changed["stateContext"]["sources"][1]["objectId"], updated["boresight"]["targetId"]);
    assert_ne!(initial["boresight"], changed["boresight"]);
    let after = call("access.compute", pair);
    let hash = &access["stateContext"]["access"]["contextSha256"];
    assert_ne!(hash, &after["stateContext"]["access"]["contextSha256"]);
    let mut heights = Vec::new();
    for (mode, frame) in [("nadirEci", "icrf"), ("nadirEcf", "ecef")] {
        let state = call("sensor.set", json!({"name":"Look","boresight":mode}));
        assert_eq!(state["objectId"], sensor["objectId"]);
        let axes = call("sensor.pointing", json!({"name":"Look","minutes":145.}));
        assert_eq!(axes["stateContext"]["pointing"]["boresight"], json!({"mode":mode,"velocityFrame":frame,"velocityTimeScale":"TAI"}));
        assert_eq!(axes["stateContext"]["sources"].as_array().unwrap().len(), 1);
        heights.push(axes["height"].clone());
    }
    assert_ne!(heights[0], heights[1]);
    call("sensor.set", json!({"name":"Look","boresight":"tracking","target":"GRZL"}));
    calls.push(
        json!({"jsonrpc":"2.0","id":calls.len(),"method":"tools/call","params":{"name":"report.preview","arguments":{
          "from":"Look","to":"YARL","kind":"access","constraints":["los","tracking"],"fromMinutes":140.,"toMinutes":150.,"expectedContextSha256":hash
        }}})
        .to_string(),
    );
    let output = cli_mcp_args(&["--project", project.to_str().unwrap(), "--eop-file", &file], &calls.join("\n"));
    assert!(output.status.success(), "{}", stderr(&output));
    let replies = mcp_responses(&output);
    assert_eq!(replies.len(), calls.len());
    for (reply, reference) in replies.iter().skip(1).zip(expected) {
        assert_eq!(reply["result"]["structuredContent"], reference);
    }
    let stale = &replies.last().unwrap()["result"];
    assert_eq!(stale["isError"], true);
    assert_eq!(serde_json::from_str::<Value>(stale["content"][0]["text"].as_str().unwrap()).unwrap()["class"], "stale_analysis");
    assert_eq!(std::fs::read(&project).unwrap(), before);
    std::fs::remove_file(project).unwrap();
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn native_task_stdio_matches_iss_tracks_access_timeline_and_reports() {
    use serde_json::json;
    use std::io::{BufRead, BufReader};
    use stkcraft_engine::compute::{Access, ComputeClient, LocalClient, PROTOCOL_VERSION, Phase, Request, Submission};
    let (mut engine, _) = iss_saved_view();
    let file = std::env::var("STKCRAFT_IERS_A").unwrap();
    engine
        .execute("eop.load", &json!({"path":file,"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}))
        .unwrap();
    engine.execute("scenario.set", &json!({"startMinutes":233.,"stopMinutes":251.})).unwrap();
    let anchor = engine.require_scenario().unwrap().object("Cubic").unwrap().id();
    let start = engine.require_scenario().unwrap().object("YARL").unwrap().id();
    let end = engine.require_scenario().unwrap().object("GRZL").unwrap().id();
    let relay = json!({"name":"Relay","definition":{"startId":start,"endId":end,"connections":[
        {"fromId":start,"toId":anchor,"filters":{"los":true}},
        {"fromId":anchor,"toId":end,"filters":{"los":true}}
    ]}});
    engine.execute("object.create.chain", &relay).unwrap();
    let project = temp_path("task-replay.stkcraft");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let before = std::fs::read(&project).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_stkcraft-cli"))
        .args(["mcp", "--read-only", "--project", project.to_str().unwrap(), "--eop-file", &file])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let output = BufReader::new(child.stdout.take().unwrap());
    let (tx, rx) = mpsc::sync_channel(1);
    let reader = thread::spawn(move || {
        for line in output.lines() {
            if tx.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    {
        let mut input = child.stdin.take().unwrap();
        let mut index = 0;
        let mut rpc = |method: &str, params: Value| {
            index += 1;
            writeln!(input, "{}", json!({"jsonrpc":"2.0","id":index,"method":method,"params":params})).unwrap();
            input.flush().unwrap();
            let line = rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
            let reply: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(reply["id"], index);
            if method == "initialize" {
                writeln!(input, "{}", json!({"jsonrpc":"2.0","method":"notifications/initialized"})).unwrap();
            }
            reply
        };
        let init = rpc("initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"integration","version":"1"}}));
        assert!(init["result"]["capabilities"]["tasks"]["requests"]["tools"]["call"].is_object());
        let tasks = [
            ("chain.access", json!({"name":"Relay","includeTransitions":true})),
            ("chain.access", json!({"name":"Relay","includeTransitions":true,"durationOrder":"longest"})),
            ("chain.access", json!({"name":"Relay","durationOrder":"shortest"})),
            (
                "chain.access",
                json!({"name":"Relay","durationOrder":"shortest","sampleStepNs":"60000000000","includeStrandEdges":true,"cursorOffsetNs":"14400000000000"}),
            ),
            ("chain.access", json!({"name":"Relay","durationOrder":"longest","sampleStepNs":"60000000000"})),
            ("propagate.track", json!({"name":"Cubic","frame":"ecef","sampleSeconds":37})),
            ("access.compute", json!({"from":"YARL","to":"Cubic","constraints":["los"]})),
            ("timeline.compute", json!({"name":"Daily"})),
            ("timeline.compute", json!({"name":"Daily","anchorId":anchor,"minimumObjects":2})),
            ("timeline.compute", json!({"name":"Daily","anchorId":anchor,"minimumObjects":2,"includeTransitions":true})),
            ("timeline.compute", json!({"name":"Daily","includeTransitions":true})),
            ("timeline.compute", json!({"name":"Daily","anchorId":anchor,"minimumObjects":2,"includeTransitions":true,"minimumDurationNs":"1"})),
            ("timeline.compute", json!({"name":"Daily","maximumDurationNs":"0"})),
            ("timeline.compute", json!({"name":"Daily","firstIntervals":1})),
            (
                "timeline.compute",
                json!({"name":"Daily","anchorId":anchor,"minimumObjects":2,"includeTransitions":true,"lastIntervals":1,"minimumDurationNs":"1"}),
            ),
            ("timeline.compute", json!({"name":"Daily","lastIntervals":20001,"maximumDurationNs":"0"})),
            (
                "timeline.compute",
                json!({"name":"Daily","anchorId":anchor,"minimumObjects":2,"includeTransitions":true,
                "minimumDurationNs":"1","lastIntervals":2,"keepGapsAtLeastNs":"5143532409668"}),
            ),
            ("timeline.compute", json!({"name":"Daily","maximumDurationNs":"0","keepGapsAtMostNs":"0"})),
            ("report.preview", json!({"kind":"aer","series":"rates","from":"YARL","to":"Cubic","constraints":["los"],"sampleSeconds":5})),
        ];
        for (name, arguments) in tasks {
            let expected = engine.execute(name, &arguments).unwrap();
            let mut local = LocalClient::new(&mut engine, Access::ReadOnly).unwrap();
            let frozen = local.snapshot();
            assert!(frozen.eop_sha256.is_some());
            let ticket = Request {
                protocol_version: PROTOCOL_VERSION,
                request_id: 1,
                expected: frozen.clone(),
                method: name.into(),
                params: arguments.clone(),
            };
            let Submission::Accepted(mut job) = local.submit(ticket).unwrap() else { panic!("expected asynchronous local analysis") };
            let created = rpc("tools/call", json!({"name":name,"arguments":arguments,"task":{"ttl":60000}}));
            let task = &created["result"]["task"];
            assert_eq!(task["status"], "working");
            let key = json!({"taskId":task["taskId"]});
            let now = rpc("tools/call", json!({"name":"scenario.info","arguments":{}}));
            assert_eq!(now["result"]["structuredContent"]["startMinutes"], 233.);
            let conflict = rpc("tools/call", json!({"name":name,"arguments":arguments}));
            assert_eq!(conflict["result"]["structuredContent"]["class"], "analysis_busy");
            let competing = rpc("tools/call", json!({"name":name,"arguments":arguments,"task":{}}));
            assert_eq!(competing["error"]["code"], -32001);
            let poll = rpc("tasks/get", key.clone());
            assert!(matches!(poll["result"]["status"].as_str(), Some("working" | "completed")));
            let result = rpc("tasks/result", key.clone());
            assert_eq!(result["result"]["_meta"]["io.modelcontextprotocol/related-task"]["taskId"], task["taskId"]);
            assert_eq!(result["result"]["structuredContent"], expected);
            assert_eq!(tool_text(&result), expected);
            if name == "timeline.compute" {
                assert_eq!(expected["intervalReport"].get("transitions").is_some(), arguments["includeTransitions"] == true);
                assert_eq!(expected["intervalReport"].get("coincidence").is_some(), arguments.get("anchorId").is_some());
                let report = &expected["intervalReport"];
                if arguments.get("minimumDurationNs").is_some() || arguments.get("maximumDurationNs").is_some() {
                    let f = &report["durationSelection"];
                    assert_eq!(f["sourceSetSha256"], report["sourceSetSha256"]);
                    for lane in ["any", "all", "gaps", "coincidence"] {
                        if report.get(lane).is_none() {
                            assert!(f.get(lane).is_none());
                            continue;
                        }
                        let n = if arguments.get("maximumDurationNs").is_some() { 0 } else { report[lane]["count"].as_u64().unwrap() };
                        assert_eq!(f[lane]["numbers"], json!((1..=n).collect::<Vec<_>>()));
                        assert_eq!(f[lane]["originalCount"], report[lane]["count"]);
                    }
                } else {
                    assert!(report.get("durationSelection").is_none());
                }
                if let Some(key) = ["firstIntervals", "lastIntervals"].iter().copied().find(|k| arguments.get(k).is_some()) {
                    let index = &report["ordinalSelection"];
                    assert_eq!(index[key], arguments[key]);
                    assert_eq!(index["sourceSetSha256"], report["sourceSetSha256"]);
                    let max = arguments[key].as_u64().unwrap();
                    for name in ["any", "all", "gaps", "coincidence"] {
                        let Some(parent) = report.get(name) else {
                            assert!(index.get(name).is_none());
                            continue;
                        };
                        let n = if arguments.get("maximumDurationNs").is_some() { 0 } else { parent["count"].as_u64().unwrap() };
                        let expected = if key == "firstIntervals" { 1..=n.min(max) } else { n.saturating_sub(max) + 1..=n };
                        assert_eq!(index[name]["numbers"], json!(expected.collect::<Vec<_>>()));
                        assert_eq!(index[name]["originalCount"], parent["count"]);
                        assert_eq!(index[name]["eligibleCount"], n);
                    }
                } else {
                    assert!(report.get("ordinalSelection").is_none());
                }
                if let Some(key) = ["keepGapsAtLeastNs", "keepGapsAtMostNs"].iter().copied().find(|k| arguments.get(k).is_some()) {
                    let index = &report["gapGrouping"];
                    assert_eq!(index[key], arguments[key]);
                    assert_eq!(index["sourceSetSha256"], report["sourceSetSha256"]);
                    assert_eq!(index["durationSelectionSha256"], report["durationSelection"]["contextSha256"]);
                    assert_eq!(index["affectsCoverage"], false);
                    for lane in ["any", "all", "gaps", "coincidence"] {
                        if report.get(lane).is_none() {
                            assert!(index.get(lane).is_none());
                        } else if let Some(parent) = report.get("ordinalSelection") {
                            assert_eq!(index[lane]["selectedNs"], parent[lane]["totalNs"]);
                        } else {
                            assert_eq!(index[lane]["groups"], json!([]));
                        }
                    }
                } else {
                    assert!(report.get("gapGrouping").is_none());
                }
                assert_eq!(result["result"]["content"][0]["text"], serde_json::to_string(&expected).unwrap());
            }
            let mut calls = 0;
            let reply = (0..6000)
                .find_map(|_| {
                    let state = local.poll(&mut job).unwrap();
                    assert_eq!(state.progress.snapshot, frozen);
                    assert_eq!(state.progress.request_id, 1);
                    assert!(state.progress.state_calls >= calls);
                    calls = state.progress.state_calls;
                    if state.progress.phase == Phase::Running {
                        assert!(state.result.is_none());
                        thread::sleep(std::time::Duration::from_millis(10));
                        None
                    } else {
                        Some(state)
                    }
                })
                .expect("local task timeout");
            assert_eq!(reply.progress.phase, Phase::Completed);
            assert_eq!(reply.result.as_ref(), Some(&expected));
            assert_eq!(local.snapshot(), frozen);
            assert!(local.poll(&mut job).is_err());
            assert_eq!(rpc("tasks/get", key.clone())["result"]["status"], "completed");
            assert_eq!(rpc("tasks/result", key)["result"], result["result"]);
        }
        // No poll before cancellation. Even a queued worker result cannot publish afterwards.
        let created =
            rpc("tools/call", json!({"name":"propagate.track","arguments":{"name":"Cubic","frame":"ecef","sampleSeconds":0.125},"task":{}}));
        let key = json!({"taskId":created["result"]["task"]["taskId"]});
        assert_eq!(rpc("ping", json!({}))["result"], json!({}));
        assert_eq!(rpc("tasks/cancel", key.clone())["result"]["status"], "cancelled");
        assert_eq!(rpc("tasks/result", key.clone())["result"]["structuredContent"]["class"], "analysis_cancelled");
        assert_eq!(rpc("tasks/get", key)["result"]["status"], "cancelled");
    }
    let status = child.wait_with_output().unwrap();
    reader.join().unwrap();
    assert!(status.status.success(), "{}", stderr(&status));
    assert_eq!(std::fs::read(&project).unwrap(), before);
    std::fs::remove_file(project).unwrap();
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn mcp_cartesian_track_replays_the_saved_period_read_only() {
    use serde_json::json;
    let (mut engine, _) = iss_saved_view();
    let file = std::env::var("STKCRAFT_IERS_A").unwrap();
    engine
        .execute("eop.load", &json!({"path":file,"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}))
        .unwrap();
    engine.execute("scenario.set", &json!({"startMinutes":233.,"stopMinutes":251.})).unwrap();
    let project = temp_path("cartesian-track.stkcraft");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let before = std::fs::read(&project).unwrap();
    let mut calls = vec![json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}).to_string()];
    let mut expected = Vec::new();
    for args in [
        json!({"name":"Cubic","frame":"ecef","sampleSeconds":37.}),
        json!({"name":"Cubic","fromMinutes":234.,"toMinutes":240.,"sampleSeconds":60.}),
        json!({"name":"Nodes","fromMinutes":236.,"toMinutes":240.,"sampleSeconds":240.}),
        json!({"name":"Cubic","sampleSeconds":60.,"step":1.}),
        json!({"name":"Cubic","fromMinutes":-1.,"toMinutes":0.,"sampleSeconds":60.}),
        json!({"name":"Cubic","step":1.,"minutes":1.5}),
    ] {
        calls.push(json!({"jsonrpc":"2.0","id":calls.len(),"method":"tools/call","params":{"name":"propagate.track","arguments":args}}).to_string());
        expected.push(engine.execute("propagate.track", &args));
    }
    assert_eq!(expected.iter().map(Result::is_ok).collect::<Vec<_>>(), [true, true, false, false, false, true]);
    let output = cli_mcp_args(&["--project", project.to_str().unwrap(), "--eop-file", &file, "--read-only"], &calls.join("\n"));
    assert!(output.status.success(), "{}", stderr(&output));
    let replies = mcp_responses(&output);
    assert_eq!(replies.len(), calls.len());
    for (reply, value) in replies.iter().skip(1).zip(expected) {
        match value {
            Ok(v) => {
                assert_eq!(reply["result"]["structuredContent"], v);
                assert_eq!(tool_text(reply), v);
            }
            Err(_) => assert!(reply.get("error").is_some() || reply["result"]["isError"] == true),
        }
    }
    assert_eq!(std::fs::read(&project).unwrap(), before);
    std::fs::remove_file(project).unwrap();
}

#[test]
fn mcp_skills_are_discoverable_read_only_and_match_the_engine() {
    use serde_json::json;
    let mut engine = stkcraft_engine::Engine::new();
    let index = engine.execute("knowledge.list", &json!({})).unwrap();
    let mut expected = vec![("stkcraft://skills/stkcraft".to_string(), Value::Null), ("stkcraft://skills/index".to_string(), index.clone())];
    for entry in index["skills"].as_array().unwrap() {
        let id = entry["id"].as_str().unwrap();
        expected.push((format!("stkcraft://skills/{id}"), engine.execute("knowledge.skill", &json!({"id":id})).unwrap()));
    }
    let mut lines = vec![json!({"jsonrpc":"2.0","id":0,"method":"resources/list"}).to_string()];
    for (uri, _) in &expected {
        lines.push(json!({"jsonrpc":"2.0","id":lines.len(),"method":"resources/read","params":{"uri":uri}}).to_string());
    }
    for uri in ["stkcraft://skills/../Cargo.toml", "stkcraft://skills/skill.satellite?path=secret", "file:///secret"] {
        lines.push(json!({"jsonrpc":"2.0","id":lines.len(),"method":"resources/read","params":{"uri":uri}}).to_string());
    }
    lines
        .push(json!({"jsonrpc":"2.0","id":lines.len(),"method":"tools/call","params":{"name":"eop.load","arguments":{"path":"secret"}}}).to_string());
    let output = cli_mcp_args(&["--read-only"], &lines.join("\n"));
    assert!(output.status.success(), "{}", stderr(&output));
    let replies = mcp_responses(&output);
    assert_eq!(replies.len(), lines.len());
    let listed = replies[0]["result"]["resources"].as_array().unwrap();
    assert_eq!(listed.len(), expected.len() + 1);
    for (reply, (uri, value)) in replies.iter().skip(1).zip(&expected) {
        let resource = listed.iter().find(|r| r["uri"] == *uri).unwrap();
        let item = &reply["result"]["contents"][0];
        assert_eq!(item["uri"], *uri);
        assert_eq!(item["mimeType"], resource["mimeType"]);
        let text = item["text"].as_str().unwrap();
        if value.is_null() {
            assert_eq!(item["mimeType"], "text/markdown");
            assert!(text.starts_with("---\nname: stkcraft\n") || text.starts_with("---\r\nname: stkcraft\r\n"));
            assert!(text.contains("timeline.compute") && text.contains("rangeRateKmS"));
        } else {
            assert_eq!(item["mimeType"], "application/json");
            assert_eq!(serde_json::from_str::<Value>(text).unwrap(), *value);
            if matches!(value["objectType"].as_str(), Some("Access" | "Facility" | "Target" | "Sensor")) {
                let formulas = value["formulas"].as_array().unwrap();
                for id in ["access.aer.localHorizontal", "access.aer.localRates"] {
                    assert!(formulas.iter().any(|f| f["id"] == id));
                }
            }
        }
    }
    for r in replies.iter().skip(expected.len() + 1) {
        assert_eq!(r["error"]["code"], -32602);
        assert!(!r.to_string().contains("secret"));
    }
}

#[test]
fn mcp_daily_eop_requires_a_pinned_project() {
    let path = temp_path("未绑定 daily.stkcraft");
    let mut engine = stkcraft_engine::Engine::new();
    engine.execute("scenario.new", &serde_json::json!({"name":"empty"})).unwrap();
    engine.execute("scenario.save", &serde_json::json!({"path":path})).unwrap();
    let arg = path.to_str().unwrap();
    for args in [vec!["--eop-file", arg], vec!["--project", arg, "--eop-file", arg]] {
        let out = cli_mcp_args(&args, "");
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(!stderr(&out).contains(arg));
        if args.contains(&"--project") {
            assert!(stderr(&out).contains("no daily EOP"), "{}", stderr(&out));
        }
    }
    std::fs::remove_file(path).unwrap();
}

// Independently interpolate the pinned USNO finals2000A columns with integer
// half-second weights. Both days here have 86400 s and constant TAI−UTC, so
// linear UT1−UTC is equivalent to interpolating UT1−TAI on this interval.
fn check_bulletin_boundary(path: &str, replies: &[Value]) {
    let source = std::fs::read_to_string(path).unwrap();
    let rows = ["61341.00", "61342.00", "61343.00"].map(|mjd| {
        let line = source.lines().find(|line| line.get(7..15) == Some(mjd)).unwrap();
        let read = |a, b| line.get(a..b).unwrap().trim().replace('.', "").parse::<i64>().unwrap();
        let flag = if mjd == "61343.00" { "P" } else { "I" };
        assert_eq!(line.get(16..17), Some(flag));
        assert_eq!(line.get(57..58), Some(flag));
        [read(18, 27), read(37, 46), read(58, 68)]
    });
    assert_eq!(replies.len(), 3);
    for (i, (lo, hi, k)) in [(0, 1, 172799_i64), (1, 1, 0), (1, 2, 1)].into_iter().enumerate() {
        let sample = tool_text(&replies[i]);
        assert_eq!(sample["quality"]["ut1Predicted"], i == 2);
        assert_eq!(sample["quality"]["polarPredicted"], i == 2);
        let columns = [("xpArcsec", 1_000_000), ("ypArcsec", 1_000_000), ("ut1MinusUtcS", 10_000_000)];
        for (j, (name, scale)) in columns.into_iter().enumerate() {
            let expected = (rows[lo][j] * (172800 - k) + rows[hi][j] * k) as f64 / (172800_i64 * scale) as f64;
            let value = sample[name].as_f64().unwrap();
            // Check round-off only. The UT1 path subtracts and restores the 37 s offset.
            let tolerance = 4.0 * f64::EPSILON * if j == 2 { 37.0 } else { 1.0 };
            assert!((value - expected).abs() <= tolerance, "{i} {name}: {value} vs {expected}");
        }
    }
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn render_iss_orientation_matches_mcp_and_refuses_partial_missions() {
    use serde_json::json;
    use stkcraft_render::universe::WorldSnapshot;
    let (mut engine, _) = iss_saved_view();
    let project = temp_path("ISS.stkcraft");
    let path = project.to_str().unwrap();
    let target = project.with_extension("png");
    let file = std::env::var("STKCRAFT_IERS_A").unwrap();
    let hash = "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961";
    let render = |minutes: &str, eop: Option<&str>| {
        let mut args =
            vec!["render", "--project", path, "--out", target.to_str().unwrap(), "--width", "320", "--height", "200", "--minutes", minutes];
        if let Some(f) = eop {
            args.extend(["--eop-file", f]);
        }
        cli(&args)
    };
    for allow in [false, true] {
        engine.execute("eop.load", &json!({"path":file,"sha256":hash,"allowPredicted":allow,"replace":true})).unwrap();
        engine.execute("scenario.save", &json!({"path":project})).unwrap();
        if !allow {
            for binding in [None, Some(path), Some(file.as_str())] {
                let denied = render("0", binding);
                assert!(!denied.status.success() && !target.exists(), "{}", stdout(&denied));
            }
        }
    }
    // The original OEM nodes are four minutes apart. The node-only object
    // cannot be drawn between them, even when the cubic object resolves.
    let gap = render("2", Some(&file));
    assert!(!gap.status.success() && !target.exists() && stderr(&gap).contains("mission object"), "{}", stderr(&gap));
    let beyond = render("2000000", Some(&file));
    assert!(!beyond.status.success() && !target.exists());
    let output = render("4", Some(&file));
    assert!(output.status.success(), "{}", stderr(&output));
    let record = read_png_orientation(&target);
    assert_eq!(record, serde_json::from_str::<Value>(stdout(&output).lines().last().unwrap()).unwrap());
    assert_eq!(record["dailyEop"]["sha256"], hash);
    assert_eq!(record["quality"]["polarPredicted"], true);
    assert_eq!(record["quality"]["ut1Predicted"], true);
    // Independent fixed-column reading of the two P rows. At 12:04 UTC the
    // elapsed fraction is 724/1440 on this day with no UTC offset transition.
    let raw = std::fs::read_to_string(&file).unwrap();
    let rows = ["61392.00", "61393.00"].map(|mjd| {
        let row = raw.lines().find(|line| line.get(7..15) == Some(mjd)).unwrap();
        assert_eq!(row.get(16..17), Some("P"));
        assert_eq!(row.get(57..58), Some("P"));
        row
    });
    for (field, start, end, scale) in [("xpArcsec", 18, 27, 1.), ("ypArcsec", 37, 46, 1.), ("ut1MinusUtcS", 58, 68, 37.)] {
        let [a, b] = rows.map(|r| r.get(start..end).unwrap().trim().parse::<f64>().unwrap());
        let expected = (716. * a + 724. * b) / 1440.;
        assert!((record[field].as_f64().unwrap() - expected).abs() <= 4. * scale * f64::EPSILON, "{field}");
    }
    let query = json!({"id":1,"jsonrpc":"2.0","method":"tools/call","params":{"name":"eop.at","arguments":{"minutes":4}}});
    let response = cli_mcp_args(&["--read-only", "--project", path, "--eop-file", &file], &query.to_string());
    let point = tool_text(&mcp_responses(&response)[0]);
    for (key, v) in record.as_object().unwrap() {
        assert_eq!(&point[key], v, "{key}");
    }
    let scene = engine.require_scenario().unwrap();
    let mission = engine.mission_snapshot();
    let objects = |name: &str, frame, m| mission.mission_state(name, frame, m);
    let hosts = |body, m| engine.mission_host_position(body, m);
    let world = WorldSnapshot::build_with_resolvers(scene, 4., &stkcraft_render::SceneOptions::new(), &objects, &hosts).unwrap();
    assert_eq!(world.orientation.record(), record);
    let orbit = stkcraft_render::orbit2d::build(&world, "earth", 320, 200, 1.).unwrap();
    let map = stkcraft_render::build_map(scene, 4., 320, 200, &objects, &hosts);
    for s in [orbit, map] {
        assert_eq!(s.orientation.as_ref().unwrap().record(), record);
        stkcraft_render::render_png(&s, 320, 200, &target).unwrap();
        assert_eq!(read_png_orientation(&target), record);
    }
    let before = std::fs::read(&target).unwrap();
    let partial = WorldSnapshot::build_with_resolvers(scene, 2., &stkcraft_render::SceneOptions::new(), &objects, &hosts).unwrap();
    assert_eq!(partial.unresolved_objects, 1);
    assert!(stkcraft_render::universe::render_png(&partial, &Default::default(), 320, 200, None, &target).is_err());
    for missing in
        [stkcraft_render::orbit2d::build(&partial, "earth", 320, 200, 1.).unwrap(), stkcraft_render::build_map(scene, 2., 320, 200, &objects, &hosts)]
    {
        assert_eq!(missing.unresolved_objects, 1);
        assert!(stkcraft_render::render_png(&missing, 320, 200, &target).is_err());
    }
    let unavailable = stkcraft_render::build_map(scene, 2_000_000., 320, 200, &objects, &hosts);
    assert!(unavailable.orientation_unavailable && unavailable.orientation.is_none() && unavailable.map_anchors.is_empty());
    assert!(stkcraft_render::render_png(&unavailable, 320, 200, &target).is_err());
    assert_eq!(std::fs::read(&target).unwrap(), before);
    std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn mcp_daily_eop_matches_native_iss_and_refuses_a_changed_file() {
    use serde_json::json;
    let (mut engine, view) = iss_saved_view();
    let project = temp_path("ISS 日表.stkcraft");
    let data = std::env::var("STKCRAFT_IERS_A").unwrap();
    let hash = "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961";
    let save = json!({"path":project});
    let path = project.to_str().unwrap();
    let mut lines = vec![json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}).to_string()];
    let calls = [
        ("eop.at", json!({"minutes":0})),
        ("object.state", json!({"name":"Cubic","frame":"itrf","minutes":0})),
        ("timeline.compute", json!({"name":view["name"]})),
        ("report.preview", json!({"kind":"access","from":"GODL","to":"Cubic","constraints":["los"],"format":"csv"})),
        ("eop.at", json!({"epoch":"2026-10-28T23:59:59.500Z"})),
        ("eop.at", json!({"epoch":"2026-10-29T00:00:00Z"})),
        ("eop.at", json!({"epoch":"2026-10-29T00:00:00.500Z"})),
    ];
    for (name, args) in &calls {
        lines.push(json!({"jsonrpc":"2.0","id":lines.len(),"method":"tools/call","params":{"name":name,"arguments":args}}).to_string());
    }
    let args = ["--read-only", "--project", path, "--eop-file", &data];
    for allow in [false, true] {
        engine.execute("eop.load", &json!({"path":data,"sha256":hash,"allowPredicted":allow,"replace":true})).unwrap();
        engine.execute("scenario.save", &save).unwrap();
        let before = std::fs::read(&project).unwrap();
        let info = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"scenario.info","arguments":{}}});
        let opened = cli_mcp_args(&args, &format!("{}\n{info}", lines[0]));
        assert!(opened.status.success(), "{}", stderr(&opened));
        let snapshot = tool_text(&mcp_responses(&opened)[1]);
        assert_eq!(snapshot["canUndo"], false, "restoring the saved EOP is not a user edit");
        assert_eq!(snapshot["canRedo"], false);
        if !allow {
            let wrong = cli_mcp_args(&["--project", path, "--eop-file", path], "");
            assert!(!wrong.status.success() && wrong.stdout.is_empty());
            assert!(stderr(&wrong).contains("cannot bind daily EOP") && !stderr(&wrong).contains(path));
            let inertial = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
                "name":"object.state","arguments":{"name":"Cubic","frame":"j2000","minutes":0}
            }});
            for flags in [&args[..3], &args[..]] {
                let out = cli_mcp_args(flags, &format!("{}\n{inertial}", lines[..2].join("\n")));
                assert!(out.status.success(), "{}", stderr(&out));
                let replies = mcp_responses(&out);
                let reply = &replies[1];
                assert!(reply.get("error").is_some() || reply["result"]["isError"] == true);
                let inertial_state = tool_text(&replies[2]);
                let daily = &inertial_state["stateContext"]["dailyEop"];
                assert_eq!(daily["sha256"], hash);
                assert_eq!(daily["loaded"], flags.len() == args.len());
                assert_eq!(daily["used"], false);
                assert!(daily.get("polarPredicted").is_none() && daily.get("supportStartTai").is_none());
            }
        } else {
            let out = cli_mcp_args(&args, &lines.join("\n"));
            assert!(out.status.success(), "{}", stderr(&out));
            let replies = mcp_responses(&out);
            assert_eq!(replies.len(), lines.len());
            for (reply, (name, params)) in replies.iter().skip(1).zip(&calls) {
                let value = engine.execute(name, params).unwrap();
                assert_eq!(reply["result"]["structuredContent"], value);
                assert_eq!(tool_text(reply), value);
            }
            check_bulletin_boundary(&data, &replies[5..]);
            let sample = tool_text(&replies[1]);
            assert_eq!(sample["eop"]["sha256"], hash);
            assert_eq!(sample["quality"]["ut1Predicted"], true);
            assert_eq!(sample["quality"]["polarPredicted"], true);
            let scene = engine.require_scenario().unwrap();
            let half = stkcraft_time::TimeSpan::from_nanoseconds(500_000_000);
            let start = json!(scene.start.checked_sub(half).unwrap());
            let state = tool_text(&replies[2]);
            let daily = &state["stateContext"]["dailyEop"];
            assert_eq!(daily["used"], true);
            assert_eq!(daily["supportStartTai"], start);
            assert_eq!(daily["supportStopTai"], json!(scene.start.checked_add(half).unwrap()));
            let timeline = tool_text(&replies[3]);
            assert_eq!(timeline["view"], view);
            assert_eq!(timeline["count"], 3);
            for track in timeline["tracks"].as_array().unwrap() {
                assert_eq!(track["count"], 6);
                let daily = &track["stateContext"]["dailyEop"];
                assert_eq!(daily["used"], true);
                assert_eq!(daily["supportStartTai"], start);
                assert_eq!(daily["supportStopTai"], json!(scene.stop.checked_add(half).unwrap()));
            }
            assert_eq!(timeline["tracks"][1]["stateContext"], tool_text(&replies[4])["stateContext"]);
        }
        assert_eq!(std::fs::read(&project).unwrap(), before);
    }
    std::fs::remove_file(project).unwrap();
}

/// Same NASA OEM and approximate ILRS coordinates as the GUI timeline replay.
/// Checks transport consistency only. No independently measured pass times are assumed.
#[test]
#[ignore = "requires the pinned external STKCRAFT_ISS_OEM_XML"]
fn mcp_iss_saved_tracks_match_script_and_control() {
    use serde_json::json;
    use std::io::{BufRead, BufReader};
    use std::sync::{Arc, Mutex};
    use stkcraft_engine::Engine;

    let (mut engine, view) = iss_saved_view();
    let project = temp_path("daily.stkcraft");
    let path = json!({"path":project});
    engine.execute("scenario.save", &path).unwrap();
    let before = std::fs::read(&project).unwrap();

    let load = json!({"method":"scenario.load","params":path});
    let calls = [
        ("timeline.compute", json!({"name":"Daily"})),
        ("access.compute", json!({"from":"GODL","to":"Cubic","constraints":["los"]})),
        ("report.preview", json!({"kind":"access","from":"GODL","to":"Cubic","constraints":["los"],"format":"csv"})),
    ];
    let mut script = load.to_string();
    let mut mcp = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}).to_string();
    mcp.push('\n');
    mcp.push_str(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    for (i, (method, params)) in calls.iter().enumerate() {
        script.push_str(&format!("\n{}", json!({"method":method,"params":params})));
        mcp.push_str(&format!("\n{}", json!({"id":i+1,"jsonrpc":"2.0","method":"tools/call","params":{"name":method,"arguments":params}})));
    }
    let direct = cli(&["run", "--script", &script]);
    assert!(direct.status.success(), "{}", stderr(&direct));
    let rows = mcp_responses(&direct);
    assert_eq!(rows.len(), calls.len() + 1);
    assert_eq!(rows[1]["view"], view);
    assert_eq!(rows[1]["tracks"][1], rows[2]);
    assert!(!rows[2]["windows"].as_array().unwrap().is_empty());
    assert_eq!(rows[2]["stateContext"], rows[3]["stateContext"]);
    assert_eq!(rows[2]["count"], rows[3]["samples"].as_array().unwrap().len());
    let out = cli_mcp_args(&["--project", project.to_str().unwrap(), "--read-only"], &mcp);
    assert!(out.status.success(), "{}", stderr(&out));
    let responses = mcp_responses(&out);
    assert_eq!(responses.len(), rows.len());

    let mut loaded = Engine::new();
    loaded.execute("scenario.load", &path).unwrap();
    let server = stkcraft_automation::start_in(Arc::new(Mutex::new(loaded)), 0, project.parent().map(PathBuf::from)).unwrap();
    let token = std::fs::read_to_string(&server.token_path).unwrap();
    std::fs::remove_file(&server.token_path).unwrap();
    for (i, (method, params)) in calls.iter().enumerate() {
        let expected = &rows[i + 1];
        assert_eq!(&tool_text(&responses[i + 1]), expected);
        assert_eq!(&responses[i + 1]["result"]["structuredContent"], expected);
        let socket = std::net::TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        socket.set_read_timeout(Some(std::time::Duration::from_secs(120))).unwrap();
        let mut reader = BufReader::new(socket);
        writeln!(reader.get_mut(), "{}", json!({"token":token,"id":i+1,"method":method,"params":params})).unwrap();
        let mut reply = String::new();
        reader.read_line(&mut reply).unwrap();
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["ok"], true);
        assert_eq!(&reply["result"], expected);
    }
    assert_eq!(std::fs::read(&project).unwrap(), before);
    std::fs::remove_file(project).unwrap();
}

#[test]
fn mcp_missing_project_fails_before_serving_and_modern_errors_are_classified() {
    let path = temp_path("private-missing.stkcraft");
    let input = r#"{"id":1,"jsonrpc":"2.0","method":"tools/list"}"#;
    let out = cli_mcp_args(&["--project", path.to_str().unwrap()], input);
    assert!(!out.status.success() && stdout(&out).is_empty());
    assert!(stderr(&out).contains("cannot load project") && !stderr(&out).contains("private-missing"));
    for (asked, accepted) in [("2025-03-26", "2025-03-26"), ("unsupported", "2025-06-18")] {
        let init = serde_json::json!({"id":1,"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":asked}});
        let out = cli_mcp(&format!("{init}\n{}", r#"{"id":2,"jsonrpc":"2.0","method":"tools/call","params":{"name":"timeline.list"}}"#));
        let r = mcp_responses(&out);
        assert_eq!(r[0]["result"]["protocolVersion"], accepted);
        assert_eq!(r[1]["result"]["isError"], true);
        assert_eq!(tool_text(&r[1])["class"], "no_scenario");
    }
    let out = cli(&["run", "--script", r#"{"method":"timeline.list"}"#]);
    assert!(!out.status.success() && stderr(&out).contains("no_scenario"));
}

#[test]
fn mcp_initialize_lists_tools_and_bridges_commands() {
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"scenario.sample","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"object.list","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"object.create.facility","arguments":{"name":"GS","body":"earth","lat":0.0,"lon":0.0,"height":0.0}}}"#,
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
}

#[test]
fn mcp_notifications_and_protocol_errors() {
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
}

#[test]
fn mcp_stdout_is_json_only() {
    let input = [r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, ""].join("\n");
    let output = cli_mcp(&input);
    assert!(output.status.success());
    assert!(!stdout(&output).contains("stkcraft-cli mcp:"), "logs stay on stderr");
    for line in stdout(&output).lines().filter(|line| !line.trim().is_empty()) {
        let value: Value = serde_json::from_str(line).expect("stdout is JSON-RPC");
        assert_eq!(value.get("jsonrpc").and_then(Value::as_str), Some("2.0"));
    }
    assert!(stderr(&output).contains("stkcraft-cli mcp"), "startup log is on stderr: {}", stderr(&output));
}

fn standards_dir() -> PathBuf {
    let file = temp_path("standards-root");
    let dir = file.parent().expect("standards parent").to_path_buf();
    std::fs::write(dir.join("alpha.txt"), "alpha beta gamma standard text about NDM\n").expect("alpha.txt");
    std::fs::write(dir.join("handbook.md"), "# Handbook\n\nrevised alpha guidance\n").expect("handbook.md");
    dir
}

#[test]
fn standards_cli_mount_status_search_and_get() {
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
}

#[test]
fn ai_cli_status_consent_and_mock_ask() {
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
}

fn spawn_ai_http_server(status: &str, body: &str) -> (String, mpsc::Receiver<String>, thread::JoinHandle<()>) {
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
            let response =
                format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            socket.write_all(response.as_bytes()).ok();
        }
    });
    (format!("http://{address}"), receiver, handle)
}

#[test]
fn references_cli_sends_one_selected_excerpt_without_source_paths() {
    let dir = temp_path("scope");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("approved.md"), include_bytes!("../../../README.md")).unwrap();
    std::fs::write(dir.join("private.md"), include_bytes!("../../../CHANGELOG.md")).unwrap();
    let mut engine = stkcraft_engine::Engine::new();
    engine.execute("standards.mount", &serde_json::json!({"path":dir})).unwrap();
    let selected = engine.execute("standards.get", &serde_json::json!({"path":"approved.md"})).unwrap();
    let other = engine.execute("standards.get", &serde_json::json!({"path":"private.md"})).unwrap();
    let digest = selected["sha256"].as_str().unwrap();
    let (url, receiver, handle) = spawn_ai_http_server("200 OK", r#"{"choices":[{"message":{"role":"assistant","content":"OK"}}]}"#);
    let output = Command::new(env!("CARGO_BIN_EXE_stkcraft-cli"))
        .args([
            "ai",
            "--enable-http",
            "--endpoint",
            &url,
            "--ask",
            "STKCraft",
            "--consent",
            "--standards",
            dir.to_str().unwrap(),
            "--send-redistributable",
            digest,
        ])
        .env("DEEPSEEK_API_KEY", "loopback-only")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let response: Value = serde_json::from_str(stdout(&output).trim()).unwrap();
    assert_eq!(response["standardsSent"], 1);
    assert_eq!(response["citations"][0]["sha256"], digest);
    let wire = receiver.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    handle.join().unwrap();
    let (_, body) = wire.split_once("\r\n\r\n").unwrap();
    assert!(!body.contains(other["sha256"].as_str().unwrap()) && !body.contains("private.md") && !body.contains("approved.md"));
    let payload: Value = serde_json::from_str(body).unwrap();
    let messages = payload["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["role"], "system");
    assert!(!messages[0]["content"].as_str().unwrap().contains(digest));
    assert_eq!(messages[1]["role"], "user");
    let data: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    let refs = data["references"].as_array().unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0]["sha256"], digest);
    assert!(refs[0].get("path").is_none());
    let excerpt = refs[0]["excerpt"].as_str().unwrap();
    assert!(excerpt.contains("STKCraft") && excerpt.chars().count() <= 162);
    assert!(data["scenario"].is_null());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ai_cli_http_provider_uses_env_key_and_does_not_leak_it() {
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
}

#[test]
fn knowledge_cli_status_search_skill_and_system() {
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
}

#[test]
fn knowledge_cli_write_and_check_detect_drift() {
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
}

#[test]
fn mcp_attitude_routes_resolve_to_the_engine_proof_scope() {
    use serde_json::json;
    let mut engine = stkcraft_engine::Engine::new();
    let status = engine.execute("knowledge.status", &Value::Null).unwrap();
    let geometry = &status["modules"]["geometry"];
    let mut lines = vec![
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}).to_string(),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}).to_string(),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"knowledge.status","arguments":{}}}).to_string(),
    ];
    let mut expected = Vec::new();
    for key in ["attitude", "localAxes"] {
        let args = json!({"query":geometry[key]["formula"],"limit":1});
        let search = engine.execute("knowledge.search", &args).unwrap();
        expected.push(search);
        lines.push(
            json!({"jsonrpc":"2.0","id":1+expected.len(),"method":"tools/call",
            "params":{"name":"knowledge.search","arguments":args}})
            .to_string(),
        );
    }
    let output = cli_mcp_args(&["--read-only"], &lines.join("\n"));
    assert!(output.status.success(), "{}", stderr(&output));
    let replies = mcp_responses(&output);
    assert_eq!(replies.len(), 4);
    assert_eq!(&tool_text(&replies[1])["modules"]["geometry"], geometry);
    for (reply, reference) in replies[2..].iter().zip(expected) {
        assert_eq!(tool_text(reply), reference);
        assert_eq!(reply["result"]["structuredContent"], reference);
        assert_eq!(reference["formula"]["evidence"]["algorithmStatus"], "unproved");
    }
}

#[test]
fn mcp_discloses_the_scope_of_local_timeline_checks_without_claiming_a_certificate() {
    let request = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"knowledge.search","arguments":{"query":"access.interval.accumulate","limit":1}}}"#;
    let init = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#;
    let initialized = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    let output = cli_mcp_args(&["--read-only"], &[init, initialized, request].join("\n"));
    assert!(output.status.success(), "{}", stderr(&output));
    let replies = mcp_responses(&output);
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-11-25");
    let reply = &replies[1];
    let data = tool_text(reply);
    assert_eq!(data, reply["result"]["structuredContent"]);
    let proof = &data["formula"]["evidence"];
    let machine = &proof["fixedWidthModel"];
    assert_eq!(machine["theorem"], "Stkcraft.interval_u128");
    assert_eq!(machine["scope"], "singleIntervalArithmetic");
    assert_eq!(machine["formulaInputsSha256"], proof["scopedProof"]["inputsSha256"]);
    assert_eq!(machine["mathlibRev"], proof["scopedProof"]["mathlibRev"]);
    assert_eq!(machine["modelStatus"], "proved");
    assert_eq!(machine["algorithmStatus"], "unproved");
    assert_eq!(machine["rustCorrespondence"], "unverified");
    assert_eq!(machine["binding"], "checkedSourceSyntax");
    assert!(machine["remaining"].as_array().unwrap().contains(&serde_json::json!("eventCompleteness")));
    let audit = &proof["timelineAudit"];
    let filter = &audit["durationSelection"];
    assert_eq!(filter["theorem"], "Stkcraft.duration_selection");
    assert_eq!(filter["scope"], "orderedWidthsOnly");
    assert_eq!(filter["commandRequiresTransitions"], false);
    assert_eq!(filter["archiveRequiresTransitions"], true);
    assert_eq!(filter["parameters"], serde_json::json!(["minimumDurationNs", "maximumDurationNs"]));
    let diff = &audit["difference"];
    assert_eq!(diff["theorem"], "Stkcraft.pair_difference");
    assert_eq!(diff["returnPath"], "intervalReport.difference");
    assert_eq!(diff["registration"], "onDemandOnly");
    assert_eq!(diff["outputs"], serde_json::json!(["minus", "reverseMinus", "xor"]));
    assert_eq!(diff["rustCorrespondence"], "unverified");
    assert_eq!(diff["algorithmStatus"], "unproved");
    let groups = &audit["gapGrouping"];
    assert_eq!(groups["theorem"], "Stkcraft.gap_groups");
    assert_eq!(groups["scope"], "reportedIntervalsAndGapGroups");
    assert_eq!(groups["registration"], "onDemandOnly");
    assert_eq!(groups["mathlibRev"], machine["mathlibRev"]);
    assert_eq!(groups["archiveRequiresTransitions"], true);
    assert_eq!(groups["commandRequiresTransitions"], false);
    assert_eq!(groups["exclusiveParameters"], serde_json::json!(["keepGapsAtLeastNs", "keepGapsAtMostNs"]));
    assert_eq!(groups["returnPath"], "intervalReport.gapGrouping");
    assert_eq!(groups["affectsCoverage"], false);
    assert_eq!(groups["algorithmStatus"], "unproved");
    assert_eq!(groups["rustCorrespondence"], "unverified");
    assert!(groups["offline"].as_str().unwrap().contains("--groups"));
    assert!(groups.get("outputs").is_none());
    let ordinal = &audit["ordinalSelection"];
    assert_eq!(ordinal["theorem"], "Stkcraft.ordinal_selection");
    assert_eq!(ordinal["requiresTheorem"], filter["theorem"]);
    assert_eq!(ordinal["exclusiveParameters"], serde_json::json!(["firstIntervals", "lastIntervals"]));
    assert_eq!(ordinal["durationFirst"], true);
    assert_eq!(ordinal["rustCorrespondence"], "unverified");
    assert_eq!(ordinal["algorithmStatus"], "unproved");
    let part = &audit["partition"];
    assert_eq!(part["theorem"], "Stkcraft.timeline_partition");
    assert_eq!(part["scope"], "reportedAnyAndGapsOnly");
    assert_eq!(part["boundary"], "[start,stop)");
    assert_eq!(part["registration"], "onDemandOnly");
    assert_eq!(part["formulaInputsSha256"], proof["scopedProof"]["inputsSha256"]);
    assert_eq!(part["mathlibRev"], machine["mathlibRev"]);
    assert_eq!(part["algorithmStatus"], "unproved");
    assert_eq!(part["rustCorrespondence"], "unverified");
    assert_eq!(part["checks"], serde_json::json!(["oneHitInside", "zeroHitsOutside", "laneDurations", "coveragePlusGaps"]));
    assert!(part["offline"].as_str().unwrap().contains("--partition"));
    assert!(part.get("outputs").is_none());
    assert_eq!(proof["scopedProof"]["theorem"], "Stkcraft.interval_accumulation");
    assert_eq!(audit["finiteSetLemma"]["theorem"], "Stkcraft.timeline_group");
    assert_eq!(audit["finiteSetLemma"]["mathlibRev"], proof["scopedProof"]["mathlibRev"]);
    assert_eq!(audit["registration"], "onDemandOnly");
    assert_eq!(audit["algorithmStatus"], "unproved");
    assert!(proof["scopedProof"]["certifiedOutput"].is_null());
}

#[test]
fn mcp_exposes_knowledge_tools_and_system_resource() {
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
        contents.first().and_then(|content| content.get("text")).and_then(Value::as_str).unwrap_or_default().contains("STKCraft system knowledge")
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
}

#[test]
fn scenario_set_and_object_visibility_script() {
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
}

#[test]
fn scenario_demo_script_and_sample_unchanged() {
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
}

#[test]
fn persistent_object_identity_cli_reopens_reordered_demo() {
    use serde_json::json;

    fn run(commands: &[Value]) -> Vec<Value> {
        let script = commands.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
        let output = cli(&["run", "--script", &script]);
        assert!(output.status.success(), "{}", stderr(&output));
        let results: Vec<Value> = stdout(&output).lines().map(|line| serde_json::from_str(line).expect("command result")).collect();
        assert_eq!(results.len(), commands.len());
        results
    }

    fn object<'a>(list: &'a Value, name: &str) -> &'a Value {
        list["objects"].as_array().unwrap().iter().find(|entry| entry["name"] == name).unwrap_or_else(|| panic!("missing {name}"))
    }

    let path = temp_path("demo.stkcraft");
    let before = run(&[json!({"method":"scenario.demo"}), json!({"method":"object.list"}), json!({"method":"scenario.save","params":{"path":path}})]);
    assert_eq!(before[2]["schemaVersion"], 14);
    let original = std::fs::read(&path).unwrap();
    let mut project: Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(project["schemaVersion"], 14);
    let sensor = object(&project, "Goldstone Sensor");
    assert!(sensor.get("parent").is_none());
    assert!(sensor["boresight"].get("target").is_none());
    let parent = object(&project, "Goldstone")["objectId"].as_u64().unwrap();
    let target = object(&project, "ISS (ZARYA)")["objectId"].as_u64().unwrap();
    assert_eq!(sensor["parentId"], parent);
    assert_eq!(sensor["boresight"]["targetId"], target);

    // A fresh process must resolve forward references even when both satellite and facility order change.
    project["objects"].as_array_mut().unwrap().reverse();
    let copy = path.with_file_name("reordered.stkcraft");
    let reordered = serde_json::to_vec(&project).unwrap();
    std::fs::write(&copy, &reordered).unwrap();
    let load = json!({"method":"scenario.load","params":{"path":copy}});
    let after = run(&[
        load.clone(),
        json!({"method":"object.list"}),
        json!({"method":"object.rename","params":{"name":"ISS (ZARYA)","newName":"ISS"}}),
        json!({"method":"object.info","params":{"name":"Goldstone Sensor"}}),
    ]);
    assert_eq!(std::fs::read(&copy).unwrap(), reordered);
    let mut ids = std::collections::BTreeSet::new();
    for entry in project["objects"].as_array().unwrap() {
        let name = entry["name"].as_str().unwrap();
        let id = entry["objectId"].as_u64().unwrap();
        assert!(id > 0 && ids.insert(id), "invalid or duplicate ID for {name}");
        for list in [&before[1], &after[1]] {
            assert_eq!(object(list, name)["objectId"], id, "{name}");
        }
    }
    assert_eq!(ids.len(), 6);
    assert_eq!(project["lastObjectId"], *ids.last().unwrap());
    let sensor = object(&before[1], "Goldstone Sensor");
    assert_eq!(object(&after[1], "Goldstone Sensor"), sensor);
    assert_eq!(sensor["boresight"]["target"], "ISS (ZARYA)");
    assert_eq!(after[2]["renamed"]["objectId"], target);
    assert_eq!(after[3]["objectId"], sensor["objectId"]);
    assert_eq!(after[3]["boresight"]["target"], "ISS");
    for result in [sensor, &after[3]] {
        assert_eq!(result["parent"], "Goldstone");
        assert_eq!(result["parentId"], parent);
        assert_eq!(result["boresight"]["targetId"], target);
    }

    project["objects"].as_array_mut().unwrap().retain(|entry| entry["objectId"] != target);
    let dangling = serde_json::to_vec(&project).unwrap();
    std::fs::write(&copy, &dangling).unwrap();
    let rejected = cli(&["run", "--script", &load.to_string()]);
    assert!(!rejected.status.success());
    assert!(stderr(&rejected).contains("scenario.load failed"), "{}", stderr(&rejected));
    assert_eq!(std::fs::read(copy).unwrap(), dangling);
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn kernel_bodies_lists_segments_and_errors() {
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
}

#[test]
fn satellite_set_script_updates_tle_propagator_and_color() {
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
}

#[test]
fn kernel_trajectory_samples_segments_and_errors() {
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
    assert_eq!(trajectory.get("gaps").and_then(Value::as_u64), Some(0));

    // A range running past the SPK coverage is split, not refused: the uncovered time is an entry
    // with `covered: false` and no state.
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
        "120",
        "--step-seconds",
        "60",
    ]);
    assert!(output.status.success(), "a partly covered range must not fail: {}", stderr(&output));
    let text = stdout(&output);
    let line = text.lines().rfind(|line| !line.trim().is_empty()).expect("trajectory line");
    let partial: Value = serde_json::from_str(line).expect("trajectory JSON");
    assert_eq!(partial.get("count").and_then(Value::as_u64), Some(4), "{partial}");
    assert_eq!(partial.get("gaps").and_then(Value::as_u64), Some(1), "{partial}");
    let covered: Vec<bool> = partial["samples"].as_array().expect("samples").iter().map(|sample| sample["covered"].as_bool().unwrap()).collect();
    assert_eq!(covered, [true, true, true, false]);
    assert!(partial["samples"][3].get("x").is_none(), "{partial}");

    let output = cli(&["kernel", "--trajectory", "--target", "42"]);
    assert!(!output.status.success(), "no kernels must fail");
    assert!(stderr(&output).contains("no SPK kernel loaded"), "clear error: {}", stderr(&output));

    let output = cli(&["kernel", "--trajectory"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("--target"), "missing target: {}", stderr(&output));
}

#[test]
fn cross_body_objects_script() {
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
}

#[test]
fn satellite_set_switches_non_earth_to_earth_with_tle() {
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
}

#[test]
fn object_state_geocentric_succeeds_and_unimplemented_global_origins_fail() {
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
}

#[test]
fn object_state_bodyfixed_script_and_invalid_origin() {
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
}

#[test]
fn mcp_create_tools_require_an_explicit_owner() {
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"scenario.sample","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"object.create.facility","arguments":{"name":"GS","lat":0.0,"lon":0.0,"height":0.0}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"object.list","arguments":{}}}"#,
    ]
    .join("\n");
    let output = cli_mcp(&input);
    assert!(output.status.success(), "mcp exited: {}", stderr(&output));
    let responses = mcp_responses(&output);
    assert_eq!(responses.len(), 5, "{responses:?}");
    let tools = responses[1].get("result").and_then(|r| r.get("tools")).and_then(Value::as_array).expect("tools");
    for name in ["object.create.satellite", "object.create.facility"] {
        let tool = tools.iter().find(|tool| tool.get("name").and_then(Value::as_str) == Some(name)).expect(name);
        let schema = tool.get("inputSchema").expect("schema");
        let required = schema.get("required").and_then(Value::as_array).expect("required");
        assert!(required.iter().any(|key| key.as_str() == Some("body")), "{name} requires body: {schema}");
        assert_eq!(schema.pointer("/properties/body/type").and_then(Value::as_str), Some("string"), "{name}");
    }
    let refused = &responses[3];
    assert_eq!(refused.get("error").and_then(|e| e.get("code")).and_then(Value::as_i64), Some(-32603), "{refused}");
    let message = refused.pointer("/error/message").and_then(Value::as_str).unwrap_or_default();
    assert!(message.contains("explicit dynamical owner required"), "{message}");
    let listed = tool_text(&responses[4]);
    assert_eq!(listed.get("count").and_then(Value::as_u64), Some(2), "only the sample objects: {listed}");
    let objects = listed.get("objects").and_then(Value::as_array).expect("objects");
    assert!(objects.iter().all(|object| object.get("name").and_then(Value::as_str) != Some("GS")), "GS was not created: {listed}");
}

/// MCP tool schemas are the engine's declared parameter schemas, and a key a tool does not
/// declare is refused without echoing its value.
#[test]
fn mcp_tool_schemas_come_from_the_engine_and_unknown_keys_are_refused() {
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"scenario.sample","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"object.list","arguments":{"bogus":"SECRET-VALUE"}}}"#,
    ]
    .join("\n");
    let output = cli_mcp(&input);
    assert!(output.status.success(), "mcp exited: {}", stderr(&output));
    let responses = mcp_responses(&output);
    assert_eq!(responses.len(), 3, "{responses:?}");
    let tools = responses[0].get("result").and_then(|r| r.get("tools")).and_then(Value::as_array).expect("tools");
    assert_eq!(tools.len(), 41);
    let engine = stkcraft_engine::Engine::new();
    for (name, read) in [
        ("access.intervals.import", true),
        ("access.intervals.export", true),
        ("chain.access", true),
        ("object.create.chain", false),
        ("chain.set", false),
        ("constellation.access", true),
        ("object.create.constellation", false),
        ("constellation.set", false),
        ("object.relative", true),
        ("object.elements", true),
        ("kernel.constants", true),
        ("propagate.track", true),
        ("sensor.pointing", true),
        ("object.create.sensor", false),
        ("sensor.set", false),
        ("scenario.set", false),
        ("access.settings", false),
        ("timeline.set", false),
        ("timeline.remove", false),
    ] {
        let tool = tools.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], read);
        assert_eq!(tool["inputSchema"], engine.param_schema(name).unwrap());
    }
    let access = tools.iter().find(|tool| tool.get("name").and_then(Value::as_str) == Some("access.compute")).expect("access.compute");
    let schema = &access["inputSchema"];
    assert_eq!(schema["type"], "object");
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["required"], serde_json::json!(["from", "to"]));
    assert_eq!(schema["properties"]["stepSeconds"]["type"], "number");
    assert!(tools.iter().all(|tool| tool["inputSchema"]["additionalProperties"] == false), "every listed tool is described");
    let refused = responses[2].get("error").expect("unknown key refused");
    let message = refused.get("message").and_then(Value::as_str).unwrap_or_default();
    assert!(message.contains("bogus") && !message.contains("SECRET-VALUE"), "{message}");
}

/// Check analytic rates and pass summaries from positions only. This shares the
/// pinned ephemeris and ECEF frame model with the application.
#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn mcp_ground_rates_match_position_differences_on_real_iss_arcs() {
    use serde_json::json;
    use stkcraft_scenario::Frame;
    let (mut engine, _) = iss_saved_view();
    let file = std::env::var("STKCRAFT_IERS_A").unwrap();
    let sha = "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961";
    engine.execute("eop.load", &json!({"path":file,"sha256":sha,"allowPredicted":true})).unwrap();
    let project = temp_path("iss-aer-rates.stkcraft");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let before = std::fs::read(&project).unwrap();
    let view = engine.execute("timeline.compute", &json!({"name":"Daily"})).unwrap();
    let mut calls = vec![json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}).to_string()];
    let tracks = view["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 3);
    for series in ["rates", "summary"] {
        for track in tracks {
            let request = json!({"kind":"aer","series":series,"from":track["from"],"to":"Cubic","sampleSeconds":60.0,
            "constraints":["los"],"format":"csv","expectedContextSha256":track["stateContext"]["access"]["contextSha256"]});
            calls.push(
                json!({"jsonrpc":"2.0","id":calls.len(),"method":"tools/call","params":{"name":"report.preview","arguments":request}}).to_string(),
            );
        }
    }
    let out = cli_mcp_args(&["--read-only", "--project", project.to_str().unwrap(), "--eop-file", &file], &calls.join("\n"));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(before, std::fs::read(&project).unwrap());
    std::fs::remove_file(project).unwrap();
    let responses = mcp_responses(&out);
    assert_eq!(responses.len(), 7);
    let mission = engine.mission_snapshot();
    for ((reply, summary_reply), track) in responses[1..4].iter().zip(&responses[4..]).zip(tracks) {
        let report = tool_text(reply);
        assert_eq!(report, reply["result"]["structuredContent"]);
        assert_eq!(report["stateContext"]["access"], track["stateContext"]["access"]);
        assert_eq!(report["stateContext"]["dailyEop"], track["stateContext"]["dailyEop"]);
        assert_eq!(report["stateContext"]["dailyEop"]["ut1Predicted"], true);
        let site = track["from"].as_str().unwrap();
        let (lat, lon) = match site {
            "YARL" => (-29.0464_f64, 115.3467_f64),
            "GODL" => (39.0206, -76.8277),
            "GRZL" => (47.0671, 15.4933),
            _ => panic!("unexpected station"),
        };
        let (sl, cl) = lat.to_radians().sin_cos();
        let (sb, cb) = lon.to_radians().sin_cos();
        let position = |t: f64| {
            let at = |name| mission.mission_state(name, Frame::Ecef, t).unwrap().position;
            let d = at("Cubic") - at(site);
            let meridian = cb * d.x + sb * d.y;
            let e = cb * d.y - sb * d.x;
            let n = cl * d.z - sl * meridian;
            let u = sl * d.z + cl * meridian;
            let r = d.norm();
            (e, n, (u / r).asin(), r)
        };
        let rows = report["samples"].as_array().unwrap();
        let mut peak = [0.0_f64; 3];
        let mut seen = 0;
        let windows = track["windows"].as_array().unwrap();
        assert_eq!(windows.len(), 6);
        for (i, w) in windows.iter().enumerate() {
            let part: Vec<_> = rows.iter().filter(|r| r["window"] == i + 1).collect();
            assert_eq!(part.first().unwrap()["minutes"], w["startMinutes"]);
            assert_eq!(part.last().unwrap()["minutes"], w["endMinutes"]);
            assert!(part.first().unwrap()["rangeRateKmS"].as_f64().unwrap() < 0.);
            assert!(part.last().unwrap()["rangeRateKmS"].as_f64().unwrap() > 0.);
            for row in part {
                let t = row["minutes"].as_f64().unwrap();
                let difference = |h: f64| {
                    let (e, n, a, r) = position(t - h / 60.);
                    let (f, m, b, s) = position(t + h / 60.);
                    // Signed angle between projected directions survives north crossings.
                    [(f * n - m * e).atan2(f * e + m * n).to_degrees(), (b - a).to_degrees(), s - r].map(|v| v / (2. * h))
                };
                let fine = difference(0.125);
                let coarse = difference(0.25);
                for (k, key) in ["azimuthRateDegS", "elevationRateDegS", "rangeRateKmS"].iter().enumerate() {
                    let independent = (4. * fine[k] - coarse[k]) / 3.;
                    let delta = (independent - row[*key].as_f64().unwrap()).abs();
                    assert!(delta.is_finite());
                    peak[k] = peak[k].max(delta);
                }
                seen += 1;
            }
        }
        assert_eq!(seen, rows.len());
        // Independent position-only reference on these ISS arcs. A uniform
        // <=1 s grid brackets the best interior point. Ternary search uses
        // only the scalar values, never velocities or production AER math.
        let summary = tool_text(summary_reply);
        assert_eq!(summary, summary_reply["result"]["structuredContent"]);
        assert_eq!(summary["stateContext"]["access"], track["stateContext"]["access"]);
        assert_eq!(summary["stateContext"]["dailyEop"], track["stateContext"]["dailyEop"]);
        assert_eq!(summary["stateContext"]["aer"]["maxPanelSeconds"], 5.);
        let table = summary["summaries"].as_array().unwrap();
        assert_eq!(table.len(), windows.len());
        let mut worst = [0.0_f64; 5];
        let mut missed = [0.0_f64; 2];
        for (i, (row, w)) in table.iter().zip(windows).enumerate() {
            assert_eq!(row["window"], i + 1);
            assert_eq!(row["startMinutes"], w["startMinutes"]);
            assert_eq!(row["stopMinutes"], w["endMinutes"]);
            let val = |key: &str| row[key].as_f64().unwrap();
            let (a, b) = (val("startMinutes"), val("stopMinutes"));
            let n = ((b - a) * 60.).ceil() as usize;
            assert!((2..=1440).contains(&n));
            let step = (b - a) / n as f64;
            let coord = |t| {
                let (_, _, el, r) = position(t);
                [el.to_degrees(), r]
            };
            let time = |k: usize| if k == n { b } else { a + k as f64 * step };
            let pts = (0..=n).map(|k| coord(time(k))).collect::<Vec<_>>();
            // Two-node Gauss-Legendre on <=0.5 s intervals, independently
            // of both the production mesh and the extremum brackets.
            let k = 2 * n;
            let d = (b - a) / k as f64;
            let delta = 0.5 * d / 3_f64.sqrt();
            let mut reference = [0., 0.];
            for j in 0..k {
                let mid = a + d * (j as f64 + 0.5);
                for sample in [coord(mid - delta), coord(mid + delta)] {
                    for (sum, v) in reference.iter_mut().zip(sample) {
                        *sum += v / (2 * k) as f64;
                    }
                }
            }
            for (j, kind) in ["Elevation", "Range"].into_iter().enumerate() {
                let unit = if j == 0 { "Deg" } else { "Km" };
                for (tag, sign) in [("min", 1.), ("max", -1.)] {
                    let best = (0..=n).min_by(|&l, &r| (sign * pts[l][j]).total_cmp(&(sign * pts[r][j]))).unwrap();
                    let mut l = time(best.saturating_sub(1));
                    let mut r = time((best + 1).min(n));
                    for _ in 0..32 {
                        let x = l + (r - l) / 3.;
                        let y = r - (r - l) / 3.;
                        if sign * coord(x)[j] < sign * coord(y)[j] {
                            r = y;
                        } else {
                            l = x;
                        }
                    }
                    let t = [a, b, (l + r) * 0.5].into_iter().min_by(|&l, &r| (sign * coord(l)[j]).total_cmp(&(sign * coord(r)[j]))).unwrap();
                    let actual = val(&format!("{tag}{kind}Minutes"));
                    let value = val(&format!("{tag}{kind}{unit}"));
                    assert!((a..=b).contains(&actual));
                    worst[0] = worst[0].max((t - actual).abs() * 60.);
                    worst[j + 1] = worst[j + 1].max((coord(t)[j] - value).abs());
                    if (j == 0 && tag == "max") || (j == 1 && tag == "min") {
                        let mut coarse = sign * pts[0][j];
                        for k in 1..n {
                            let time = a + k as f64;
                            if time >= b {
                                break;
                            }
                            coarse = coarse.min(sign * coord(time)[j]);
                        }
                        coarse = coarse.min(sign * pts[n][j]);
                        missed[j] = missed[j].max(coarse - sign * value);
                    }
                }
                worst[j + 3] = worst[j + 3].max((reference[j] - val(&format!("mean{kind}{unit}"))).abs());
            }
        }
        println!("ISS_SUMMARY {site} windows={} peak_s_deg_km_mean_deg_km={worst:?} coarse_loss_deg_km={missed:?}", table.len());
        // Numerical consistency targets, not orbit or instrument accuracy.
        assert!(worst[0] < 0.005 && worst[1] < 1e-5 && worst[2] < 1e-5 && worst[3] < 1e-5 && worst[4] < 1e-5);
        println!("ISS_RATES {site} rows={seen} peak_deg_s_deg_s_km_s={peak:?}");
        // Numerical consistency with the same ephemeris, not physical accuracy.
        assert!(peak.into_iter().all(|v| v < 1e-5));
    }
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn mcp_range_rate_layers_recompute_in_memory_and_preserve_the_project() {
    use serde_json::json;
    let (mut engine, _) = iss_saved_view();
    let file = std::env::var("STKCRAFT_IERS_A").unwrap();
    engine
        .execute("eop.load", &json!({"path":file,"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}))
        .unwrap();
    let scene = engine.require_scenario().unwrap();
    let tracks:Vec<_>=[json!({"los":true,"maxRangeRateKmS":0.}),json!({"los":true,"minRangeRateKmS":0.}),json!({"los":true,"minRangeRateKmS":2.,"maxRangeRateKmS":2.001})].into_iter().enumerate()
        .map(|(i,filters)|json!({"fromId":scene.object("YARL").unwrap().id(),"toId":scene.object("Cubic").unwrap().id(),"filters":filters,"visible":true,"swatch":i})).collect();
    let project = temp_path("signed-range-rates.stkcraft");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let before = std::fs::read(&project).unwrap();
    let mut calls = vec![json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}).to_string()];
    let mut expected = Vec::new();
    let mut call = |method: &str, arguments: Value| {
        calls.push(json!({"jsonrpc":"2.0","id":calls.len(),"method":"tools/call","params":{"name":method,"arguments":arguments}}).to_string());
        let result = engine.execute(method, &arguments).unwrap();
        expected.push(result.clone());
        result
    };

    let period = call("scenario.set", json!({"startUtc":"2026-12-18T15:53:00Z","stopUtc":"2026-12-18T16:11:00Z"}));
    assert_eq!(period["minutes"], 233.);
    assert_eq!(period["stopMinutes"], 251.);
    let before_views = call("timeline.list", json!({}));
    call("access.settings", json!({"stepSeconds":60.,"toleranceSeconds":0.001}));
    call("timeline.set", json!({"view":{"name":"Signed","tracks":tracks,"selected":2,"compact":false,"zoomPower":0,"left":0.}}));
    assert_ne!(call("timeline.list", json!({})), before_views);
    let layers = call("timeline.compute", json!({"name":"Signed"}));
    assert_eq!(layers["tracks"].as_array().unwrap().len(), 3);
    for row in layers["tracks"].as_array().unwrap() {
        assert_eq!(row["count"], 1);
        let ctx = &row["stateContext"]["access"];
        assert_eq!(ctx["rangeRatePositive"], "receding");
        let report = call(
            "report.preview",
            json!({"from":"YARL","to":"Cubic","kind":"aer","series":"rates","sampleSeconds":15.,
            "constraints":ctx["constraints"],"expectedContextSha256":ctx["contextSha256"]}),
        );
        assert!(report["samples"].as_array().unwrap().len() >= 3);
    }
    let changed = call("scenario.set", json!({"startMinutes":243.,"stopMinutes":251.}));
    assert_eq!(changed["minutes"], 243.);
    let after = call("timeline.compute", json!({"name":"Signed"}));
    assert_eq!(after["tracks"][0]["count"], 0);
    assert_eq!(after["tracks"][1]["windows"][0]["startMinutes"], 243.);
    assert_ne!(after["tracks"][0]["stateContext"]["access"]["contextSha256"], layers["tracks"][0]["stateContext"]["access"]["contextSha256"]);
    call("timeline.remove", json!({"name":"Signed"}));
    assert_eq!(call("timeline.list", json!({})), before_views);
    let output = cli_mcp_args(&["--project", project.to_str().unwrap(), "--eop-file", &file], &calls.join("\n"));
    assert!(output.status.success(), "{}", stderr(&output));
    let replies = mcp_responses(&output);
    assert_eq!(replies.len(), calls.len());
    for (reply, reference) in replies.iter().skip(1).zip(expected) {
        assert_eq!(reply["result"]["structuredContent"], reference);
    }
    assert_eq!(std::fs::read(&project).unwrap(), before);
    std::fs::remove_file(project).unwrap();
}
