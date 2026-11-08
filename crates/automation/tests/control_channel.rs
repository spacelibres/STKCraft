#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Integration tests for the loopback control channel.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use stkcraft_automation::{ControlServer, start_in};
use stkcraft_engine::Engine;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-control-{}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Harness {
    server: ControlServer,
    token: String,
    dir: PathBuf,
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn start() -> Harness {
    let dir = temp_dir();
    let engine = Arc::new(Mutex::new(Engine::new()));
    let server = start_in(engine, 0, Some(dir.clone())).unwrap();
    let token = std::fs::read_to_string(&server.token_path).unwrap().trim().to_string();
    Harness { server, token, dir }
}

struct Client {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Client {
    fn open(port: u16) -> Client {
        for _ in 0..100 {
            if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
                stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
                stream.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
                let writer = stream.try_clone().unwrap();
                return Client { reader: BufReader::new(stream), writer };
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("control channel did not accept a connection on port {port}");
    }

    fn send(&mut self, value: &Value) -> Value {
        let text = serde_json::to_string(value).unwrap();
        self.send_raw(&format!("{text}\n")).expect("server replied")
    }

    fn write_raw(&mut self, raw: &str) {
        self.writer.write_all(raw.as_bytes()).unwrap();
        self.writer.flush().unwrap();
    }

    fn send_raw(&mut self, raw: &str) -> Option<Value> {
        self.write_raw(raw);
        let mut line = String::new();
        let read = self.reader.read_line(&mut line).unwrap();
        if read == 0 {
            return None;
        }
        Some(serde_json::from_str(line.trim()).unwrap())
    }
}

fn authed(token: &str, id: u64, method: &str, params: Value) -> Value {
    json!({"id": id, "token": token, "method": method, "params": params})
}

fn object<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
    list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name))
}

fn object_names(list: &Value) -> Vec<String> {
    list.get("objects")
        .and_then(Value::as_array)
        .map(|objects| objects.iter().filter_map(|object| object.get("name").and_then(Value::as_str).map(str::to_string)).collect())
        .unwrap_or_default()
}

fn object_count(value: &Value) -> u64 {
    value.get("objectCount").and_then(Value::as_u64).unwrap_or(u64::MAX)
}

fn payload(response: &Value) -> &Value {
    response.get("result").expect("command result")
}

#[test]
fn random_port_token_file_and_unauthorized() {
    let harness = start();
    assert_ne!(harness.server.port, 0, "port 0 must resolve to a real port");
    assert!(harness.server.token_path.exists(), "token file must exist");
    assert_eq!(harness.token.len(), 64, "token is 64 hex chars");
    assert!(harness.token.chars().all(|c| c.is_ascii_hexdigit()));

    let mut client = Client::open(harness.server.port);
    let unauthorized = client.send(&json!({"id": 1, "method": "ping"}));
    assert_eq!(unauthorized.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("unauthorized"));

    let pong = client.send(&authed(&harness.token, 2, "ping", Value::Null));
    assert_eq!(pong.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(pong.get("result").and_then(|r| r.get("pong")).and_then(Value::as_bool), Some(true));
}

#[test]
fn scenario_sample_state_and_screenshot() {
    let harness = start();
    let mut client = Client::open(harness.server.port);

    let sample = client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
    assert_eq!(sample.get("ok").and_then(Value::as_bool), Some(true));
    let objects = sample.get("result").and_then(|r| r.get("objects")).and_then(Value::as_array).expect("objects array");
    assert!(!objects.is_empty());
    let name = objects.first().and_then(Value::as_str).expect("object name").to_string();

    let state = client.send(&authed(&harness.token, 2, "satellite.state", json!({"name": name, "minutes": 1.0})));
    assert_eq!(state.get("ok").and_then(Value::as_bool), Some(true));
    let result = state.get("result").expect("state result");
    for axis in ["x", "y", "z"] {
        assert!(result.get(axis).and_then(Value::as_f64).is_some(), "state has {axis}");
    }

    let shot = harness.dir.join("shot.png");
    let screenshot = client.send(&authed(&harness.token, 3, "ui.screenshot", json!({"path": shot.to_string_lossy(), "width": 320, "height": 200})));
    assert_eq!(screenshot.get("ok").and_then(Value::as_bool), Some(true), "screenshot: {screenshot}");
    let bytes = std::fs::read(&shot).expect("screenshot file");
    assert!(bytes.len() > 100, "png has content");
    assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
}

#[test]
fn bad_json_empty_and_oversized_lines_do_not_crash() {
    let harness = start();
    let mut client = Client::open(harness.server.port);

    let bad = client.send_raw("{\n").expect("bad json reply");
    assert_eq!(bad.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("bad_json"));

    // Empty lines are ignored; the connection stays usable.
    client.write_raw("\n");
    let pong = client.send(&authed(&harness.token, 1, "ping", Value::Null));
    assert_eq!(pong.get("ok").and_then(Value::as_bool), Some(true));

    // Oversized line: a structured error or a closed connection, never a panic.
    let oversized = "x".repeat(1_200_000) + "\n";
    let outcome = client.send_raw(&oversized);
    if let Some(reply) = outcome {
        assert_eq!(reply.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("line_too_long"));
    }

    // A fresh connection still works after the oversized line.
    let mut second = Client::open(harness.server.port);
    let pong = second.send(&authed(&harness.token, 2, "ping", Value::Null));
    assert_eq!(pong.get("ok").and_then(Value::as_bool), Some(true));
}

#[test]
fn errors_are_reported_without_panicking() {
    let harness = start();
    let mut client = Client::open(harness.server.port);

    let no_scenario = client.send(&authed(&harness.token, 1, "satellite.state", json!({"name": "ISS (ZARYA)"})));
    assert_eq!(no_scenario.get("ok").and_then(Value::as_bool), Some(false));
    assert_eq!(no_scenario.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("command_failed"));

    let unknown = client.send(&authed(&harness.token, 2, "nope.nope", Value::Null));
    assert_eq!(unknown.get("ok").and_then(Value::as_bool), Some(false));

    let screenshot = client.send(&authed(&harness.token, 3, "ui.screenshot", json!({"path": harness.dir.join("missing.png").to_string_lossy()})));
    assert_eq!(screenshot.get("ok").and_then(Value::as_bool), Some(false));
    assert_eq!(screenshot.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("screenshot_failed"));
}

#[test]
fn concurrent_clients_are_served() {
    let harness = Arc::new(start());
    let mut handles = Vec::new();
    for index in 0..4u64 {
        let harness = Arc::clone(&harness);
        handles.push(std::thread::spawn(move || {
            let mut client = Client::open(harness.server.port);
            let sample = client.send(&authed(&harness.token, index, "scenario.sample", Value::Null));
            assert_eq!(sample.get("ok").and_then(Value::as_bool), Some(true));
            let list = client.send(&authed(&harness.token, index + 100, "object.list", Value::Null));
            assert_eq!(list.get("ok").and_then(Value::as_bool), Some(true));
        }));
    }
    for handle in handles {
        handle.join().expect("client thread");
    }
}

#[test]
fn m1_objects_create_rename_remove_with_sensor_cascade() {
    let harness = start();
    let mut client = Client::open(harness.server.port);
    client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));

    let facility =
        client.send(&authed(&harness.token, 2, "object.create.facility", json!({"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})));
    assert_eq!(facility.get("ok").and_then(Value::as_bool), Some(true), "facility: {facility}");
    let result = facility.get("result").expect("facility result");
    assert_eq!(result.get("kind").and_then(Value::as_str), Some("facility"));
    assert_eq!(result.get("latDeg").and_then(Value::as_f64), Some(10.0));
    assert_eq!(result.get("heightKm").and_then(Value::as_f64), Some(0.5));
    assert_eq!(result.get("unit").and_then(Value::as_str), Some("km"));

    let target =
        client.send(&authed(&harness.token, 3, "object.create.target", json!({"name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1})));
    assert_eq!(target.get("result").and_then(|r| r.get("kind")).and_then(Value::as_str), Some("target"));

    let sensor = client.send(&authed(
        &harness.token,
        4,
        "object.create.sensor",
        json!({"name": "SENSOR-1", "parent": "STATION", "halfAngleDeg": 45.0, "azDeg": 10.0, "elDeg": 5.0}),
    ));
    assert_eq!(sensor.get("ok").and_then(Value::as_bool), Some(true), "sensor: {sensor}");
    let sensor_result = sensor.get("result").expect("sensor result");
    assert_eq!(sensor_result.get("kind").and_then(Value::as_str), Some("sensor"));
    assert_eq!(sensor_result.get("parent").and_then(Value::as_str), Some("STATION"));
    assert_eq!(sensor_result.get("halfAngleDeg").and_then(Value::as_f64), Some(45.0));

    let response = client.send(&authed(&harness.token, 5, "object.list", Value::Null));
    let list = payload(&response);
    assert_eq!(list.get("count").and_then(Value::as_u64), Some(5));
    assert!(object(list, "STATION").is_some());
    assert!(object(list, "TARGET-1").is_some());
    assert_eq!(object(list, "SENSOR-1").and_then(|o| o.get("parent")).and_then(Value::as_str), Some("STATION"));

    let renamed = client.send(&authed(&harness.token, 6, "object.rename", json!({"name": "STATION", "newName": "STATION-2"})));
    assert_eq!(renamed.get("ok").and_then(Value::as_bool), Some(true));
    let response = client.send(&authed(&harness.token, 7, "object.list", Value::Null));
    let list = payload(&response);
    assert!(object(list, "STATION").is_none());
    assert_eq!(object(list, "SENSOR-1").and_then(|o| o.get("parent")).and_then(Value::as_str), Some("STATION-2"));

    let removed = client.send(&authed(&harness.token, 8, "object.remove", json!({"name": "STATION-2"})));
    assert_eq!(removed.get("ok").and_then(Value::as_bool), Some(true), "remove: {removed}");
    let names = removed.get("result").and_then(|r| r.get("removed")).and_then(Value::as_array).expect("removed names");
    assert!(names.iter().any(|name| name.as_str() == Some("STATION-2")));
    assert!(names.iter().any(|name| name.as_str() == Some("SENSOR-1")), "sensor removed with parent");
    let response = client.send(&authed(&harness.token, 9, "object.list", Value::Null));
    let list = payload(&response);
    assert_eq!(list.get("count").and_then(Value::as_u64), Some(3));
    assert!(object(list, "SENSOR-1").is_none());

    let again = client.send(&authed(&harness.token, 10, "object.remove", json!({"name": "STATION-2"})));
    assert_eq!(again.get("ok").and_then(Value::as_bool), Some(false));
}

#[test]
fn m1_units_and_time_formats() {
    let harness = start();
    let mut client = Client::open(harness.server.port);
    let sample = client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
    let name = sample
        .get("result")
        .and_then(|r| r.get("objects"))
        .and_then(Value::as_array)
        .and_then(|objects| objects.first())
        .and_then(Value::as_str)
        .expect("satellite name")
        .to_string();
    let km = client.send(&authed(&harness.token, 2, "satellite.state", json!({"name": name, "minutes": 0.0})));
    let x_km = km.get("result").and_then(|r| r.get("x")).and_then(Value::as_f64).expect("x km");
    assert_eq!(km.get("result").and_then(|r| r.get("unit")).and_then(Value::as_str), Some("km"));

    client.send(&authed(&harness.token, 3, "object.create.facility", json!({"name": "STATION", "lat": 1.0, "lon": 2.0, "height": 1.0})));

    let mi = client.send(&authed(&harness.token, 4, "units.set", json!({"lengthUnit": "mi"})));
    assert_eq!(mi.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(mi.get("result").and_then(|r| r.get("lengthUnit")).and_then(Value::as_str), Some("mi"));
    let state = client.send(&authed(&harness.token, 5, "satellite.state", json!({"name": name, "minutes": 0.0})));
    let x_mi = state.get("result").and_then(|r| r.get("x")).and_then(Value::as_f64).expect("x mi");
    assert!((x_mi - x_km * 0.621_371_192_237_334).abs() < 1e-6, "{x_km} km to {x_mi} mi");
    assert_eq!(state.get("result").and_then(|r| r.get("unit")).and_then(Value::as_str), Some("mi"));
    let response = client.send(&authed(&harness.token, 6, "object.list", Value::Null));
    let list = payload(&response);
    assert_eq!(list.get("lengthUnit").and_then(Value::as_str), Some("mi"));
    let height = object(list, "STATION").and_then(|o| o.get("height")).and_then(Value::as_f64).expect("height mi");
    assert!((height - 0.621_371_192_237_334).abs() < 1e-6);

    let nm = client.send(&authed(&harness.token, 7, "units.set", json!({"lengthUnit": "nm"})));
    assert_eq!(nm.get("result").and_then(|r| r.get("lengthUnit")).and_then(Value::as_str), Some("nm"));
    let bad_unit = client.send(&authed(&harness.token, 8, "units.set", json!({"lengthUnit": "parsec"})));
    assert_eq!(bad_unit.get("ok").and_then(Value::as_bool), Some(false));
    assert!(bad_unit.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("lengthUnit"));

    for (index, format) in ["iso", "utcg", "jd", "mjd"].iter().enumerate() {
        let response = client.send(&authed(&harness.token, 20 + index as u64, "time.format", json!({"format": format})));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "format {format}: {response}");
        assert_eq!(response.get("result").and_then(|r| r.get("timeFormat")).and_then(Value::as_str), Some(*format));
        let epoch = response.get("result").and_then(|r| r.get("epoch")).and_then(Value::as_str).expect("epoch");
        match *format {
            "iso" => assert!(epoch.contains('T') && epoch.ends_with('Z'), "iso: {epoch}"),
            "utcg" => assert!(epoch.contains(' ') && !epoch.contains('T'), "utcg: {epoch}"),
            "jd" => {
                let value: f64 = epoch.parse().expect("jd number");
                assert!((2_400_000.0..3_000_000.0).contains(&value), "jd range: {value}");
            }
            "mjd" => {
                let value: f64 = epoch.parse().expect("mjd number");
                assert!((50_000.0..100_000.0).contains(&value), "mjd range: {value}");
            }
            _ => {}
        }
    }
    let info = client.send(&authed(&harness.token, 30, "scenario.info", Value::Null));
    assert_eq!(info.get("result").and_then(|r| r.get("timeFormat")).and_then(Value::as_str), Some("mjd"));
    let bad_format = client.send(&authed(&harness.token, 31, "time.format", json!({"format": "nope"})));
    assert_eq!(bad_format.get("ok").and_then(Value::as_bool), Some(false));
}

#[test]
fn m1_undo_redo_sequence() {
    let harness = start();
    let mut client = Client::open(harness.server.port);
    client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));

    let undo_empty = client.send(&authed(&harness.token, 2, "edit.undo", Value::Null));
    assert_eq!(undo_empty.get("ok").and_then(Value::as_bool), Some(false));
    assert!(undo_empty.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("nothing to undo"));

    client.send(&authed(&harness.token, 3, "object.create.facility", json!({"name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})));
    let info = client.send(&authed(&harness.token, 4, "scenario.info", Value::Null));
    assert_eq!(info.get("result").and_then(|r| r.get("canUndo")).and_then(Value::as_bool), Some(true));
    assert_eq!(object_count(info.get("result").expect("info")), 3);

    let undo = client.send(&authed(&harness.token, 5, "edit.undo", Value::Null));
    assert_eq!(undo.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(undo.get("result").and_then(|r| r.get("undone")).and_then(Value::as_bool), Some(true));
    let undone_info = undo.get("result").and_then(|r| r.get("info")).expect("undo info");
    assert_eq!(object_count(undone_info), 2);
    assert_eq!(undo.get("result").and_then(|r| r.get("canRedo")).and_then(Value::as_bool), Some(true));

    let redo = client.send(&authed(&harness.token, 6, "edit.redo", Value::Null));
    assert_eq!(redo.get("ok").and_then(Value::as_bool), Some(true));
    assert_eq!(object_count(redo.get("result").and_then(|r| r.get("info")).expect("redo info")), 3);

    client.send(&authed(&harness.token, 7, "edit.undo", Value::Null));
    client.send(&authed(&harness.token, 8, "object.create.target", json!({"name": "T", "lat": 0.0, "lon": 0.0, "height": 0.0})));
    let info = client.send(&authed(&harness.token, 9, "scenario.info", Value::Null));
    assert_eq!(info.get("result").and_then(|r| r.get("canRedo")).and_then(Value::as_bool), Some(false), "a new edit clears redo");
}

#[test]
fn m1_save_load_v2_roundtrip_and_policy() {
    let harness = start();
    let path = harness.dir.join("mission.stkcraft");
    let path_text = path.to_string_lossy().to_string();
    let mut client = Client::open(harness.server.port);
    let sample = client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
    let policy_id = sample.get("result").and_then(|r| r.get("policyId")).and_then(Value::as_str).expect("policy id").to_string();
    client.send(&authed(&harness.token, 2, "object.create.facility", json!({"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})));
    client.send(&authed(&harness.token, 3, "object.create.target", json!({"name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1})));
    client.send(&authed(
        &harness.token,
        4,
        "object.create.sensor",
        json!({"name": "SENSOR-1", "parent": "STATION", "halfAngleDeg": 45.0, "azDeg": 10.0, "elDeg": 5.0}),
    ));
    client.send(&authed(&harness.token, 5, "units.set", json!({"lengthUnit": "mi"})));

    let saved = client.send(&authed(&harness.token, 6, "scenario.save", json!({"path": path_text})));
    assert_eq!(saved.get("ok").and_then(Value::as_bool), Some(true), "save: {saved}");
    let saved_result = saved.get("result").expect("save result");
    assert_eq!(saved_result.get("schemaVersion").and_then(Value::as_u64), Some(2));
    assert_eq!(saved_result.get("policyId").and_then(Value::as_str), Some(policy_id.as_str()));
    assert!(saved_result.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);

    let document: Value = serde_json::from_slice(&std::fs::read(&path).expect("saved file")).expect("saved json");
    assert_eq!(document.get("schemaVersion").and_then(Value::as_u64), Some(2));
    assert_eq!(document.get("policyId").and_then(Value::as_str), Some(policy_id.as_str()));
    assert_eq!(document.get("display").and_then(|d| d.get("lengthUnit")).and_then(Value::as_str), Some("mi"));
    assert_eq!(document.get("objects").and_then(Value::as_array).map(Vec::len), Some(5));

    // Mutate the live scenario, then load the saved file and compare.
    client.send(&authed(&harness.token, 7, "object.remove", json!({"name": "STATION"})));
    let loaded = client.send(&authed(&harness.token, 8, "scenario.load", json!({"path": path_text.clone()})));
    assert_eq!(loaded.get("ok").and_then(Value::as_bool), Some(true), "load: {loaded}");
    let loaded_info = loaded.get("result").expect("load result");
    assert_eq!(object_count(loaded_info), 5);
    assert_eq!(loaded_info.get("policyId").and_then(Value::as_str), Some(policy_id.as_str()));
    let response = client.send(&authed(&harness.token, 9, "object.list", Value::Null));
    let list = payload(&response);
    assert_eq!(object_names(list).len(), 5);
    assert!(object(list, "SENSOR-1").is_some());
    assert_eq!(list.get("lengthUnit").and_then(Value::as_str), Some("mi"));

    let missing = client.send(&authed(&harness.token, 10, "scenario.load", json!({"path": harness.dir.join("missing.stkcraft").to_string_lossy()})));
    assert_eq!(missing.get("ok").and_then(Value::as_bool), Some(false));

    let hostile = harness.dir.join("hostile.stkcraft");
    std::fs::write(&hostile, "{\"schemaVersion\":99}").expect("hostile file");
    let rejected = client.send(&authed(&harness.token, 11, "scenario.load", json!({"path": hostile.to_string_lossy()})));
    assert_eq!(rejected.get("ok").and_then(Value::as_bool), Some(false));

    let escape = harness.dir.join("..").join("escape.stkcraft");
    let refused = client.send(&authed(&harness.token, 12, "scenario.save", json!({"path": escape.to_string_lossy()})));
    assert_eq!(refused.get("ok").and_then(Value::as_bool), Some(false));
}

#[test]
fn m1_bad_params_unknown_and_unloaded_errors() {
    let harness = start();
    let mut client = Client::open(harness.server.port);

    for (index, method) in ["object.list", "units.set", "time.format", "object.create.facility", "edit.undo"].iter().enumerate() {
        let params = match *method {
            "units.set" => json!({"lengthUnit": "km"}),
            "time.format" => json!({"format": "iso"}),
            "object.create.facility" => json!({"name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0}),
            _ => Value::Null,
        };
        let response = client.send(&authed(&harness.token, index as u64 + 1, method, params));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false), "{method} without scenario");
        assert_eq!(response.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("command_failed"));
    }

    let unknown = client.send(&authed(&harness.token, 10, "nope.nope", Value::Null));
    assert_eq!(unknown.get("ok").and_then(Value::as_bool), Some(false));
    assert!(unknown.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("unknown command"));

    client.send(&authed(&harness.token, 11, "scenario.sample", Value::Null));
    let missing_lat = client.send(&authed(&harness.token, 12, "object.create.facility", json!({"name": "FAC", "lon": 0.0, "height": 0.0})));
    assert_eq!(missing_lat.get("ok").and_then(Value::as_bool), Some(false));
    let bad_lat = client.send(&authed(&harness.token, 13, "object.create.facility", json!({"name": "FAC", "lat": 91.0, "lon": 0.0, "height": 0.0})));
    assert_eq!(bad_lat.get("ok").and_then(Value::as_bool), Some(false));
    let duplicate =
        client.send(&authed(&harness.token, 14, "object.create.facility", json!({"name": "ISS (ZARYA)", "lat": 0.0, "lon": 0.0, "height": 0.0})));
    assert_eq!(duplicate.get("ok").and_then(Value::as_bool), Some(false));
    let missing_parent = client.send(&authed(
        &harness.token,
        15,
        "object.create.sensor",
        json!({"name": "S", "parent": "NOPE", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}),
    ));
    assert_eq!(missing_parent.get("ok").and_then(Value::as_bool), Some(false));
    let rename_missing = client.send(&authed(&harness.token, 16, "object.rename", json!({"name": "NOPE", "newName": "X"})));
    assert_eq!(rename_missing.get("ok").and_then(Value::as_bool), Some(false));
    let missing_param = client.send(&authed(&harness.token, 17, "object.remove", json!({})));
    assert_eq!(missing_param.get("ok").and_then(Value::as_bool), Some(false));
}
