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
