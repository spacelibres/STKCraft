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
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::temp_dir", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let dir = std::env::temp_dir().join(format!("stkcraft-control-{}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

struct Harness {
    server: ControlServer,
    token: String,
    dir: PathBuf,
}

impl Drop for Harness {
    fn drop(&mut self) {
        let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::Harness::drop", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let _ = std::fs::remove_dir_all(&self.dir);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}

fn start() -> Harness {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::start", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let dir = temp_dir();
        let engine = Arc::new(Mutex::new(Engine::new()));
        let server = start_in(engine, 0, Some(dir.clone())).unwrap();
        let token = std::fs::read_to_string(&server.token_path).unwrap().trim().to_string();
        Harness { server, token, dir }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

struct Client {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Client {
    fn open(port: u16) -> Client {
        let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::Client::open", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn send(&mut self, value: &Value) -> Value {
        let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::Client::send", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let text = serde_json::to_string(value).unwrap();
            self.send_raw(&format!("{text}\n")).expect("server replied")
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn write_raw(&mut self, raw: &str) {
        let __trace =
            stkcraft_trace::begin("crates::automation::tests::control_channel::Client::write_raw", || stkcraft_trace::json!({"raw":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            self.writer.write_all(raw.as_bytes()).unwrap();
            self.writer.flush().unwrap();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn send_raw(&mut self, raw: &str) -> Option<Value> {
        let __trace =
            stkcraft_trace::begin("crates::automation::tests::control_channel::Client::send_raw", || stkcraft_trace::json!({"raw":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            self.write_raw(raw);
            let mut line = String::new();
            let read = self.reader.read_line(&mut line).unwrap();
            if read == 0 {
                return None;
            }
            Some(serde_json::from_str(line.trim()).unwrap())
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"present":__result.is_some()}));
        __result
    }
}

fn authed(token: &str, id: u64, method: &str, params: Value) -> Value {
    let __trace = stkcraft_trace::begin(
        "crates::automation::tests::control_channel::authed",
        || stkcraft_trace::json!({"token":"redacted", "id":id, "method":"redacted"}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || json!({"id": id, "token": token, "method": method, "params": params}))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn object<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::object", || stkcraft_trace::json!({"name":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name)))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"present":__result.is_some()}));
    __result
}

fn object_names(list: &Value) -> Vec<String> {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::object_names", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<String> = (move || {
        list.get("objects")
            .and_then(Value::as_array)
            .map(|objects| objects.iter().filter_map(|object| object.get("name").and_then(Value::as_str).map(str::to_string)).collect())
            .unwrap_or_default()
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

fn object_count(value: &Value) -> u64 {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::object_count", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || value.get("objectCount").and_then(Value::as_u64).unwrap_or(u64::MAX))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"value":__result}));
    __result
}

fn payload(response: &Value) -> &Value {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::payload", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || response.get("result").expect("command result"))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn random_port_token_file_and_unauthorized() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::random_port_token_file_and_unauthorized", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn scenario_sample_state_and_screenshot() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::scenario_sample_state_and_screenshot", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
        let screenshot =
            client.send(&authed(&harness.token, 3, "ui.screenshot", json!({"path": shot.to_string_lossy(), "width": 320, "height": 200})));
        assert_eq!(screenshot.get("ok").and_then(Value::as_bool), Some(true), "screenshot: {screenshot}");
        let bytes = std::fs::read(&shot).expect("screenshot file");
        assert!(bytes.len() > 100, "png has content");
        assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn screenshot_rejects_spk_satellites_and_sensors_without_overwriting() {
    let __trace = stkcraft_trace::begin(
        "crates::automation::tests::control_channel::screenshot_rejects_spk_satellites_and_sensors_without_overwriting",
        || stkcraft_trace::json!({}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        for with_sensor in [false, true] {
            let harness = start();
            let mut client = Client::open(harness.server.port);
            assert_eq!(client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null))["ok"], true);
            let created =
                client.send(&authed(&harness.token, 2, "object.create.satellite", json!({"name":"SPK-PROBE", "body":"earth", "spkTarget":-42})));
            assert_eq!(created["ok"], true, "{created}");
            if with_sensor {
                let sensor = client.send(&authed(
                    &harness.token,
                    3,
                    "object.create.sensor",
                    json!({"name":"SPK-SENSOR", "parent":"SPK-PROBE", "halfAngleDeg":10.0, "azDeg":0.0, "elDeg":0.0}),
                ));
                assert_eq!(sensor["ok"], true, "{sensor}");
            }
            let shot = harness.dir.join("existing.png");
            std::fs::write(&shot, b"existing content").unwrap();
            let result = client.send(&authed(&harness.token, 4, "ui.screenshot", json!({"path":shot, "width":320, "height":200})));
            assert_eq!(result["ok"], false, "{result}");
            assert_eq!(result["error"]["code"], "screenshot_failed");
            assert!(result["error"]["message"].as_str().unwrap().contains("SPK"));
            assert_eq!(std::fs::read(&shot).unwrap(), b"existing content");
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn bad_json_empty_and_oversized_lines_do_not_crash() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::bad_json_empty_and_oversized_lines_do_not_crash", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn errors_are_reported_without_panicking() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::errors_are_reported_without_panicking", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn concurrent_clients_are_served() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::concurrent_clients_are_served", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m1_objects_create_rename_remove_with_sensor_cascade() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::m1_objects_create_rename_remove_with_sensor_cascade", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m1_units_and_time_formats() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::m1_units_and_time_formats", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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

        let nmi = client.send(&authed(&harness.token, 7, "units.set", json!({"lengthUnit": "nmi"})));
        assert_eq!(nmi.get("result").and_then(|r| r.get("lengthUnit")).and_then(Value::as_str), Some("nmi"));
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m1_undo_redo_sequence() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::m1_undo_redo_sequence", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m4_v5_save_load_roundtrip_and_policy() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::m4_v5_save_load_roundtrip_and_policy", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let path = harness.dir.join("mission.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let mut client = Client::open(harness.server.port);
        let sample = client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        let policy_id = sample.get("result").and_then(|r| r.get("policyId")).and_then(Value::as_str).expect("policy id").to_string();
        let satellite = sample
            .get("result")
            .and_then(|result| result.get("objects"))
            .and_then(Value::as_array)
            .and_then(|objects| objects.first())
            .and_then(Value::as_str)
            .expect("satellite name")
            .to_string();
        client.send(&authed(&harness.token, 2, "object.create.facility", json!({"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})));
        client.send(&authed(&harness.token, 3, "object.create.target", json!({"name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1})));
        client.send(&authed(
            &harness.token,
            4,
            "object.create.sensor",
            json!({"name": "SENSOR-1", "parent": "STATION", "halfAngleDeg": 45.0, "azDeg": 10.0, "elDeg": 5.0}),
        ));
        client.send(&authed(&harness.token, 5, "units.set", json!({"lengthUnit": "mi"})));
        client.send(&authed(&harness.token, 51, "propagator.set", json!({"name": satellite, "propagator": "j2"})));

        let saved = client.send(&authed(&harness.token, 6, "scenario.save", json!({"path": path_text})));
        assert_eq!(saved.get("ok").and_then(Value::as_bool), Some(true), "save: {saved}");
        let saved_result = saved.get("result").expect("save result");
        assert_eq!(saved_result.get("schemaVersion").and_then(Value::as_u64), Some(11));
        assert_eq!(saved_result.get("policyId").and_then(Value::as_str), Some(policy_id.as_str()));
        assert!(saved_result.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);

        let document: Value = serde_json::from_slice(&std::fs::read(&path).expect("saved file")).expect("saved json");
        assert_eq!(document.get("schemaVersion").and_then(Value::as_u64), Some(11));
        assert_eq!(document.get("policyId").and_then(Value::as_str), Some(policy_id.as_str()));
        assert_eq!(document.get("display").and_then(|d| d.get("lengthUnit")).and_then(Value::as_str), Some("mi"));
        assert_eq!(document.get("objects").and_then(Value::as_array).map(Vec::len), Some(5));
        let satellite_document = document
            .get("objects")
            .and_then(Value::as_array)
            .and_then(|objects| objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(satellite.as_str())))
            .expect("satellite object");
        assert_eq!(satellite_document.get("orbitSource").and_then(|source| source.get("propagator")).and_then(Value::as_str), Some("j2"));

        // Mutate the live scenario, then load the saved file and compare.
        client.send(&authed(&harness.token, 7, "object.remove", json!({"name": "STATION"})));
        let loaded = client.send(&authed(&harness.token, 8, "scenario.load", json!({"path": path_text.clone()})));
        assert_eq!(loaded.get("ok").and_then(Value::as_bool), Some(true), "load: {loaded}");
        let loaded_info = loaded.get("result").expect("load result");
        assert_eq!(object_count(loaded_info), 5);
        assert_eq!(loaded_info.get("policyId").and_then(Value::as_str), Some(policy_id.as_str()));
        let loaded_propagator = loaded_info
            .get("propagators")
            .and_then(Value::as_array)
            .and_then(|propagators| propagators.iter().find(|propagator| propagator.get("name").and_then(Value::as_str) == Some(satellite.as_str())))
            .and_then(|propagator| propagator.get("propagator"))
            .and_then(Value::as_str);
        assert_eq!(loaded_propagator, Some("j2"));
        let response = client.send(&authed(&harness.token, 9, "object.list", Value::Null));
        let list = payload(&response);
        assert_eq!(object_names(list).len(), 5);
        assert!(object(list, "SENSOR-1").is_some());
        assert_eq!(list.get("lengthUnit").and_then(Value::as_str), Some("mi"));
        assert_eq!(object(list, &satellite).and_then(|object| object.get("propagator")).and_then(Value::as_str), Some("j2"));

        let missing =
            client.send(&authed(&harness.token, 10, "scenario.load", json!({"path": harness.dir.join("missing.stkcraft").to_string_lossy()})));
        assert_eq!(missing.get("ok").and_then(Value::as_bool), Some(false));

        let hostile = harness.dir.join("hostile.stkcraft");
        std::fs::write(&hostile, "{\"schemaVersion\":99}").expect("hostile file");
        let rejected = client.send(&authed(&harness.token, 11, "scenario.load", json!({"path": hostile.to_string_lossy()})));
        assert_eq!(rejected.get("ok").and_then(Value::as_bool), Some(false));

        let escape = harness.dir.join("..").join("escape.stkcraft");
        let refused = client.send(&authed(&harness.token, 12, "scenario.save", json!({"path": escape.to_string_lossy()})));
        assert_eq!(refused.get("ok").and_then(Value::as_bool), Some(false));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m1_bad_params_unknown_and_unloaded_errors() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::m1_bad_params_unknown_and_unloaded_errors", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
        let bad_lat =
            client.send(&authed(&harness.token, 13, "object.create.facility", json!({"name": "FAC", "lat": 91.0, "lon": 0.0, "height": 0.0})));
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m2_body_frame_eop_and_object_state() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::m2_body_frame_eop_and_object_state", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        let sample = client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        let name = sample
            .get("result")
            .and_then(|result| result.get("objects"))
            .and_then(Value::as_array)
            .and_then(|objects| objects.first())
            .and_then(Value::as_str)
            .expect("satellite name")
            .to_string();
        let response = client.send(&authed(&harness.token, 2, "scenario.info", Value::Null));
        let info = payload(&response);
        assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("earth"));
        assert_eq!(info.get("displayFrame").and_then(Value::as_str), Some("icrf"));
        assert!(info.get("eop").map(Value::is_null).unwrap_or(false), "no EOP by default: {info}");

        let icrf = client.send(&authed(&harness.token, 3, "object.state", json!({"name": name, "minutes": 0.0})));
        assert_eq!(icrf.get("ok").and_then(Value::as_bool), Some(true), "state icrf: {icrf}");
        let icrf = payload(&icrf);
        assert_eq!(icrf.get("frame").and_then(Value::as_str), Some("icrf"));
        assert_eq!(icrf.get("body").and_then(Value::as_str), Some("earth"));
        assert_eq!(icrf.get("unit").and_then(Value::as_str), Some("km"));
        let icrf_x = icrf.get("x").and_then(Value::as_f64).expect("icrf x");

        let ecef = client.send(&authed(&harness.token, 4, "object.state", json!({"name": name, "frame": "ecef", "minutes": 0.0})));
        assert_eq!(ecef.get("ok").and_then(Value::as_bool), Some(true), "state ecef: {ecef}");
        let ecef = payload(&ecef);
        assert_eq!(ecef.get("frame").and_then(Value::as_str), Some("ecef"));
        let ecef_x = ecef.get("x").and_then(Value::as_f64).expect("ecef x");
        assert!((ecef_x - icrf_x).abs() > 1e-9, "frame transform changes the coordinates");

        // ICRF, ECEF, TEME and ITRF are accepted by object.state; each returns the requested frame.
        for frame in ["teme", "itrf"] {
            let response = client.send(&authed(&harness.token, 10, "object.state", json!({"name": name, "frame": frame})));
            assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "{frame}: {response}");
            let state = payload(&response);
            assert_eq!(state.get("frame").and_then(Value::as_str), Some(frame));
            assert!(state.get("x").and_then(Value::as_f64).unwrap_or(0.0).is_finite(), "{frame} x is finite");
        }

        let moon = client.send(&authed(&harness.token, 20, "body.set", json!({"body": "moon"})));
        assert_eq!(moon.get("ok").and_then(Value::as_bool), Some(true), "body.set: {moon}");
        assert_eq!(payload(&moon).get("centralBody").and_then(Value::as_str), Some("moon"));
        let moon_state = client.send(&authed(&harness.token, 21, "object.state", json!({"name": name, "frame": "icrf"})));
        assert_eq!(payload(&moon_state).get("body").and_then(Value::as_str), Some("moon"));
        let response = client.send(&authed(&harness.token, 22, "scenario.info", Value::Null));
        let info = payload(&response);
        assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("moon"));

        let sun = client.send(&authed(&harness.token, 23, "body.set", json!({"centralBody": "sun"})));
        assert_eq!(payload(&sun).get("centralBody").and_then(Value::as_str), Some("sun"));
        let bad_body = client.send(&authed(&harness.token, 24, "body.set", json!({"body": "mars"})));
        assert_eq!(bad_body.get("ok").and_then(Value::as_bool), Some(false));
        assert!(bad_body.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("body"));

        let ecef_display = client.send(&authed(&harness.token, 30, "frame.set", json!({"displayFrame": "ecef"})));
        assert_eq!(payload(&ecef_display).get("displayFrame").and_then(Value::as_str), Some("ecef"));
        let default_frame = client.send(&authed(&harness.token, 31, "object.state", json!({"name": name})));
        assert_eq!(payload(&default_frame).get("frame").and_then(Value::as_str), Some("ecef"), "state uses the display frame");
        let teme_display = client.send(&authed(&harness.token, 33, "frame.set", json!({"frame": "teme"})));
        assert_eq!(payload(&teme_display).get("displayFrame").and_then(Value::as_str), Some("teme"));
        let teme_state = client.send(&authed(&harness.token, 34, "object.state", json!({"name": name})));
        assert_eq!(payload(&teme_state).get("frame").and_then(Value::as_str), Some("teme"), "default state frame follows the display frame");
        let bad_frame = client.send(&authed(&harness.token, 32, "frame.set", json!({"frame": "not-a-frame"})));
        assert_eq!(bad_frame.get("ok").and_then(Value::as_bool), Some(false));
        assert!(bad_frame.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("frame"));

        let eop = client.send(&authed(&harness.token, 40, "eop.set", json!({"ut1MinusUtcS": -0.25, "xpArcsec": 0.12, "ypArcsec": -0.08})));
        assert_eq!(eop.get("ok").and_then(Value::as_bool), Some(true), "eop.set: {eop}");
        let eop_result = payload(&eop).get("eop").expect("eop payload");
        assert_eq!(eop_result.get("ut1MinusUtcS").and_then(Value::as_f64), Some(-0.25));
        assert_eq!(eop_result.get("xpArcsec").and_then(Value::as_f64), Some(0.12));
        let response = client.send(&authed(&harness.token, 41, "scenario.info", Value::Null));
        let info = payload(&response);
        assert_eq!(info.get("eop").and_then(|e| e.get("ut1MinusUtcS")).and_then(Value::as_f64), Some(-0.25));
        let with_eop = client.send(&authed(&harness.token, 42, "object.state", json!({"name": name, "frame": "ecef"})));
        assert_eq!(with_eop.get("ok").and_then(Value::as_bool), Some(true));

        let bad_ut1 = client.send(&authed(&harness.token, 43, "eop.set", json!({"ut1MinusUtcS": 12.0})));
        assert_eq!(bad_ut1.get("ok").and_then(Value::as_bool), Some(false));
        assert!(bad_ut1.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("UT1-UTC"));
        let bad_xp = client.send(&authed(&harness.token, 44, "eop.set", json!({"xpArcsec": 3.0})));
        assert_eq!(bad_xp.get("ok").and_then(Value::as_bool), Some(false));

        client.send(&authed(&harness.token, 50, "object.create.facility", json!({"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})));
        let response = client.send(&authed(&harness.token, 51, "object.state", json!({"name": "STATION", "frame": "ecef"})));
        let facility = payload(&response);
        let radius = (facility.get("x").and_then(Value::as_f64).unwrap_or(0.0).powi(2)
            + facility.get("y").and_then(Value::as_f64).unwrap_or(0.0).powi(2)
            + facility.get("z").and_then(Value::as_f64).unwrap_or(0.0).powi(2))
        .sqrt();
        assert!((radius - (6_378.137 + 0.5)).abs() < 5.0, "facility radius {radius}");

        client.send(&authed(
            &harness.token,
            52,
            "object.create.sensor",
            json!({"name": "SENSOR", "parent": "STATION", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}),
        ));
        let sensor = client.send(&authed(&harness.token, 53, "object.state", json!({"name": "SENSOR"})));
        assert_eq!(sensor.get("ok").and_then(Value::as_bool), Some(true));
        let host = client.send(&authed(&harness.token, 55, "object.state", json!({"name":"STATION"})));
        for field in ["x", "y", "z", "vx", "vy", "vz"] {
            assert_eq!(sensor.get("result").and_then(|s| s.get(field)), host.get("result").and_then(|s| s.get(field)), "host field {field}");
        }

        let unknown = client.send(&authed(&harness.token, 54, "object.state", json!({"name": "NOPE"})));
        assert_eq!(unknown.get("ok").and_then(Value::as_bool), Some(false));
        assert!(unknown.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("unknown object"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn schema_v10_roundtrip_and_legacy_rejection_preserves_files() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::schema_v10_roundtrip_and_legacy_rejection_preserves_files", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let path = harness.dir.join("m2.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let mut client = Client::open(harness.server.port);
        let response = client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        let sample = payload(&response);
        assert!(sample.get("epochTai").and_then(|value| value.get("nanoseconds")).and_then(Value::as_u64).is_some());
        client.send(&authed(&harness.token, 2, "body.set", json!({"body": "moon"})));
        client.send(&authed(&harness.token, 3, "frame.set", json!({"frame": "ecef"})));
        client.send(&authed(&harness.token, 4, "eop.set", json!({"ut1MinusUtcS": -0.2, "xpArcsec": 0.1, "ypArcsec": -0.05})));

        let response = client.send(&authed(&harness.token, 5, "scenario.save", json!({"path": path_text})));

        let saved = payload(&response).clone();
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));
        assert_eq!(saved.get("centralBody").and_then(Value::as_str), Some("moon"));
        assert_eq!(saved.get("displayFrame").and_then(Value::as_str), Some("ecef"));
        assert_eq!(saved.get("eop").and_then(|e| e.get("ut1MinusUtcS")).and_then(Value::as_f64), Some(-0.2));

        let document: Value = serde_json::from_slice(&std::fs::read(&path).expect("saved file")).expect("saved json");
        assert_eq!(document.get("schemaVersion").and_then(Value::as_u64), Some(11));
        assert_eq!(document.get("centralBody").and_then(Value::as_str), Some("moon"));
        assert_eq!(document.get("displayFrame").and_then(Value::as_str), Some("ecef"));

        client.send(&authed(&harness.token, 6, "body.set", json!({"body": "earth"})));
        client.send(&authed(&harness.token, 7, "frame.set", json!({"frame": "icrf"})));
        let response = client.send(&authed(&harness.token, 8, "scenario.load", json!({"path": path_text})));
        let loaded = payload(&response);
        assert_eq!(loaded.get("centralBody").and_then(Value::as_str), Some("moon"));
        assert_eq!(loaded.get("displayFrame").and_then(Value::as_str), Some("ecef"));
        assert_eq!(loaded.get("eop").and_then(|e| e.get("ut1MinusUtcS")).and_then(Value::as_f64), Some(-0.2));

        for version in 1..=9 {
            let path = harness.dir.join(format!("legacy-{version}.stkcraft"));
            let mut legacy = if version == 9 { document.clone() } else { json!({}) };
            legacy["schemaVersion"] = json!(version);
            let bytes = serde_json::to_vec(&legacy).unwrap();
            std::fs::write(&path, &bytes).unwrap();
            let response = client.send(&authed(&harness.token, 9 + version, "scenario.load", json!({"path":path.to_string_lossy()})));
            assert_eq!(response.get("error").and_then(|error| error.get("code")).and_then(Value::as_str), Some("command_failed"));
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn element_and_gm_commands_require_explicit_dynamical_convention() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::element_and_gm_commands_require_explicit_dynamical_convention", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        let path = harness.dir.join("earth-gm.tpc");
        std::fs::write(&path, b"KPL/PCK\n\\begindata\nBODY399_GM = 400000\n").unwrap();
        let mut gm = json!({"body":399,"path":path,"sha256":"f12046bf3079da01a213d6b6e050a114088fbe1436971beb7b4762dde4883f7d"});
        let rejected = client.send(&authed(&harness.token, 2, "kernel.bind_gm", gm.clone()));
        assert_eq!(rejected["ok"], false);
        assert!(rejected["error"]["message"].as_str().unwrap().contains("dynamicalConvention"));
        gm["dynamicalConvention"] = json!("geocentricTtScaled");
        assert_eq!(client.send(&authed(&harness.token, 3, "kernel.bind_gm", gm))["ok"], true);

        let mut satellite = json!({"name":"EARTH-ELEMENT", "body":"earth", "orbit":{
            "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "semiMajorAxisKm":7000.0, "eccentricity":0.0,
            "inclinationDeg":0.0, "raanDeg":0.0, "argPerigeeDeg":0.0, "trueAnomalyDeg":0.0
        }});
        let rejected = client.send(&authed(&harness.token, 4, "object.create.satellite", satellite.clone()));
        assert_eq!(rejected["ok"], false);
        assert!(rejected["error"]["message"].as_str().unwrap().contains("dynamicalConvention"));
        satellite["orbit"]["dynamicalConvention"] = json!("geocentricTtScaled");
        let accepted = client.send(&authed(&harness.token, 5, "object.create.satellite", satellite));
        assert_eq!(accepted["ok"], true, "{accepted}");
        assert_eq!(accepted["result"]["elements"]["dynamicalConvention"], "geocentricTtScaled");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m2_errors_for_unknown_body_frame_and_state() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::m2_errors_for_unknown_body_frame_and_state", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        for (index, (method, params)) in [
            ("body.set", json!({"body": "earth"})),
            ("frame.set", json!({"frame": "icrf"})),
            ("eop.set", json!({"ut1MinusUtcS": 0.0})),
            ("object.state", json!({"name": "ISS (ZARYA)"})),
        ]
        .into_iter()
        .enumerate()
        {
            let response = client.send(&authed(&harness.token, index as u64 + 1, method, params));
            assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false), "{method} without scenario");
            assert_eq!(response.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("command_failed"));
        }
        client.send(&authed(&harness.token, 10, "scenario.sample", Value::Null));
        let missing_body = client.send(&authed(&harness.token, 11, "body.set", json!({})));
        assert_eq!(missing_body.get("ok").and_then(Value::as_bool), Some(false));
        let missing_frame = client.send(&authed(&harness.token, 12, "frame.set", json!({})));
        assert_eq!(missing_frame.get("ok").and_then(Value::as_bool), Some(false));
        let bad_eop = client.send(&authed(&harness.token, 13, "eop.set", json!({"ut1MinusUtcS": "x"})));
        assert_eq!(bad_eop.get("ok").and_then(Value::as_bool), Some(false));
        let missing_name = client.send(&authed(&harness.token, 14, "object.state", json!({})));
        assert_eq!(missing_name.get("ok").and_then(Value::as_bool), Some(false));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m3_propagators_and_subpoint() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::m3_propagators_and_subpoint", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        let sample = client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        let name = sample
            .get("result")
            .and_then(|result| result.get("objects"))
            .and_then(Value::as_array)
            .and_then(|objects| objects.first())
            .and_then(Value::as_str)
            .expect("satellite name")
            .to_string();

        let info = client.send(&authed(&harness.token, 2, "scenario.info", Value::Null));
        let propagators = payload(&info).get("propagators").and_then(Value::as_array).expect("propagators");
        assert_eq!(
            propagators
                .iter()
                .find(|propagator| propagator.get("name").and_then(Value::as_str) == Some(name.as_str()))
                .and_then(|propagator| propagator.get("propagator"))
                .and_then(Value::as_str),
            Some("sgp4"),
            "sample satellites default to SGP4"
        );
        let list = client.send(&authed(&harness.token, 3, "object.list", Value::Null));
        assert_eq!(object(payload(&list), &name).and_then(|object| object.get("propagator")).and_then(Value::as_str), Some("sgp4"));

        let sgp4 = client.send(&authed(&harness.token, 4, "object.state", json!({"name": name, "minutes": 60.0})));
        assert_eq!(sgp4.get("ok").and_then(Value::as_bool), Some(true), "sgp4 state: {sgp4}");
        let sgp4 = payload(&sgp4);
        assert_eq!(sgp4.get("frame").and_then(Value::as_str), Some("icrf"));
        assert_eq!(sgp4.get("velocityUnit").and_then(Value::as_str), Some("km/s"));
        assert!(sgp4.get("vx").and_then(Value::as_f64).is_some(), "state carries velocity");
        let sgp4_x = sgp4.get("x").and_then(Value::as_f64).expect("sgp4 x");

        let set = client.send(&authed(&harness.token, 5, "propagator.set", json!({"name": name, "propagator": "twobody"})));
        assert_eq!(set.get("ok").and_then(Value::as_bool), Some(true), "propagator.set: {set}");
        let set = payload(&set);
        assert_eq!(set.get("propagator").and_then(Value::as_str), Some("twobody"));
        assert!(set.get("hpop").map(Value::is_null).unwrap_or(false));
        let twobody = client.send(&authed(&harness.token, 6, "object.state", json!({"name": name, "minutes": 60.0})));
        let twobody = payload(&twobody);
        let twobody_x = twobody.get("x").and_then(Value::as_f64).expect("twobody x");
        assert!((twobody_x - sgp4_x).abs() > 1e-6, "two-body and SGP4 differ at 60 min: {sgp4_x} vs {twobody_x}");

        for propagator in ["j2", "j4"] {
            let response = client.send(&authed(&harness.token, 7, "propagator.set", json!({"name": name, "propagator": propagator})));
            assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "{propagator}: {response}");
            assert_eq!(payload(&response).get("propagator").and_then(Value::as_str), Some(propagator));
            let state = client.send(&authed(&harness.token, 8, "object.state", json!({"name": name, "minutes": 60.0})));
            assert_eq!(state.get("ok").and_then(Value::as_bool), Some(true), "{propagator} state");
            assert!(payload(&state).get("x").and_then(Value::as_f64).unwrap_or(0.0).is_finite());
        }

        let hpop = client.send(&authed(
            &harness.token,
            9,
            "propagator.set",
            json!({"name": name, "propagator": "hpop", "gravityDegree": 8, "drag": true, "srp": true, "thirdBody": false, "stepSeconds": 60.0}),
        ));
        assert_eq!(hpop.get("ok").and_then(Value::as_bool), Some(true), "hpop: {hpop}");
        let hpop_options = payload(&hpop).get("hpop").expect("hpop options");
        assert_eq!(hpop_options.get("gravityDegree").and_then(Value::as_u64), Some(8));
        assert_eq!(hpop_options.get("drag").and_then(Value::as_bool), Some(true));
        let hpop_state = client.send(&authed(&harness.token, 10, "object.state", json!({"name": name, "minutes": 60.0})));
        assert_eq!(hpop_state.get("ok").and_then(Value::as_bool), Some(true), "hpop state: {hpop_state}");
        let info = client.send(&authed(&harness.token, 11, "scenario.info", Value::Null));
        assert!(
            payload(&info)
                .get("propagators")
                .and_then(Value::as_array)
                .map(|propagators| propagators.iter().any(|propagator| propagator.get("name").and_then(Value::as_str) == Some(name.as_str())
                    && propagator.get("propagator").and_then(Value::as_str) == Some("hpop")))
                .unwrap_or(false),
            "info reflects the selected HPOP"
        );

        let bad = client.send(&authed(&harness.token, 12, "propagator.set", json!({"name": name, "propagator": "warp"})));
        assert_eq!(bad.get("ok").and_then(Value::as_bool), Some(false));
        assert!(bad.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("propagator"));
        let bad_hpop = client.send(&authed(&harness.token, 13, "propagator.set", json!({"name": name, "propagator": "hpop", "gravityDegree": 3})));
        assert_eq!(bad_hpop.get("ok").and_then(Value::as_bool), Some(false));
        assert!(bad_hpop.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("gravityDegree"));
        let bad_step = client.send(&authed(&harness.token, 14, "propagator.set", json!({"name": name, "propagator": "hpop", "stepSeconds": 0.0})));
        assert_eq!(bad_step.get("ok").and_then(Value::as_bool), Some(false));
        let unknown = client.send(&authed(&harness.token, 15, "propagator.set", json!({"name": "NOPE", "propagator": "sgp4"})));
        assert_eq!(unknown.get("ok").and_then(Value::as_bool), Some(false));

        client.send(&authed(&harness.token, 16, "propagator.set", json!({"name": name, "propagator": "sgp4"})));
        let subpoint = client.send(&authed(&harness.token, 17, "object.subpoint", json!({"name": name, "minutes": 0.0})));
        assert_eq!(subpoint.get("ok").and_then(Value::as_bool), Some(true), "subpoint: {subpoint}");
        let subpoint = payload(&subpoint);
        let lat = subpoint.get("latDeg").and_then(Value::as_f64).expect("lat");
        let lon = subpoint.get("lonDeg").and_then(Value::as_f64).expect("lon");
        let alt = subpoint.get("altKm").and_then(Value::as_f64).expect("alt");
        assert!((-90.0..=90.0).contains(&lat), "lat range: {lat}");
        assert!((-180.0..=180.0).contains(&lon), "lon range: {lon}");
        assert!((100.0..=1000.0).contains(&alt), "ISS altitude: {alt}");
        let later = client.send(&authed(&harness.token, 18, "object.subpoint", json!({"name": name, "minutes": 30.0})));
        let later = payload(&later);
        assert!((later.get("lonDeg").and_then(Value::as_f64).unwrap_or(lon) - lon).abs() > 1e-3, "subpoint moves with time");

        client.send(&authed(&harness.token, 19, "object.create.facility", json!({"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})));
        let facility = client.send(&authed(&harness.token, 20, "object.subpoint", json!({"name": "STATION"})));
        assert_eq!(facility.get("ok").and_then(Value::as_bool), Some(true), "facility subpoint: {facility}");
        assert_eq!(payload(&facility).get("latDeg").and_then(Value::as_f64), Some(10.0));

        client.send(&authed(
            &harness.token,
            21,
            "object.create.sensor",
            json!({"name": "SENSOR", "parent": "STATION", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}),
        ));
        let sensor = client.send(&authed(&harness.token, 22, "object.subpoint", json!({"name": "SENSOR"})));
        assert_eq!(sensor.get("ok").and_then(Value::as_bool), Some(false));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m3_errors_for_propagator_and_subpoint() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::m3_errors_for_propagator_and_subpoint", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        for (index, (method, params)) in
            [("propagator.set", json!({"name": "ISS (ZARYA)", "propagator": "sgp4"})), ("object.subpoint", json!({"name": "ISS (ZARYA)"}))]
                .into_iter()
                .enumerate()
        {
            let response = client.send(&authed(&harness.token, index as u64 + 1, method, params));
            assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false), "{method} without scenario");
            assert_eq!(response.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("command_failed"));
        }
        client.send(&authed(&harness.token, 10, "scenario.sample", Value::Null));
        let missing_name = client.send(&authed(&harness.token, 11, "propagator.set", json!({"propagator": "sgp4"})));
        assert_eq!(missing_name.get("ok").and_then(Value::as_bool), Some(false));
        let missing_propagator = client.send(&authed(&harness.token, 12, "propagator.set", json!({"name": "ISS (ZARYA)"})));
        assert_eq!(missing_propagator.get("ok").and_then(Value::as_bool), Some(false));
        let missing_subpoint_name = client.send(&authed(&harness.token, 13, "object.subpoint", json!({})));
        assert_eq!(missing_subpoint_name.get("ok").and_then(Value::as_bool), Some(false));
        let unknown_subpoint = client.send(&authed(&harness.token, 14, "object.subpoint", json!({"name": "NOPE"})));
        assert_eq!(unknown_subpoint.get("ok").and_then(Value::as_bool), Some(false));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m4_sensor_fov_boresight_facility_and_target() {
    let __trace =
        stkcraft_trace::begin(
            "crates::automation::tests::control_channel::m4_sensor_fov_boresight_facility_and_target",
            || stkcraft_trace::json!({}),
        );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        client.send(&authed(&harness.token, 2, "object.create.facility", json!({"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})));
        client.send(&authed(&harness.token, 3, "object.create.target", json!({"name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1})));
        let response = client.send(&authed(
            &harness.token,
            4,
            "object.create.sensor",
            json!({"name": "SENSOR-1", "parent": "STATION", "halfAngleDeg": 30.0, "azDeg": 10.0, "elDeg": 5.0}),
        ));
        let created = payload(&response);
        assert_eq!(created.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("cone"));
        assert_eq!(created.get("fov").and_then(|f| f.get("halfAngleDeg")).and_then(Value::as_f64), Some(30.0));
        assert_eq!(created.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("fixed"));
        assert_eq!(created.get("boresight").and_then(|b| b.get("azDeg")).and_then(Value::as_f64), Some(10.0));

        // Rectangular FOV with tracking boresight.
        let response = client.send(&authed(
        &harness.token,
        5,
        "sensor.set",
        json!({"name": "SENSOR-1", "fovType": "rect", "halfWidthDeg": 20.0, "halfHeightDeg": 10.0, "boresight": "tracking", "target": "ISS (ZARYA)"}),
    ));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "sensor.set: {response}");
        let sensor = payload(&response);
        assert_eq!(sensor.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("rect"));
        assert_eq!(sensor.get("fov").and_then(|f| f.get("halfWidthDeg")).and_then(Value::as_f64), Some(20.0));
        assert_eq!(sensor.get("halfAngleDeg").and_then(Value::as_f64), Some(20.0), "legacy mirror is the larger half-angle");
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));

        // Only the boresight changes; the rectangular FOV stays.
        let response =
            client.send(&authed(&harness.token, 6, "sensor.set", json!({"name": "SENSOR-1", "boresight": "fixed", "azDeg": 40.0, "elDeg": -5.0})));
        let sensor = payload(&response);
        assert_eq!(sensor.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("rect"));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("azDeg")).and_then(Value::as_f64), Some(40.0));

        // Only the FOV changes; the fixed boresight stays.
        let response = client.send(&authed(&harness.token, 7, "sensor.set", json!({"name": "SENSOR-1", "fovType": "cone", "halfAngleDeg": 5.0})));
        let sensor = payload(&response);
        assert_eq!(sensor.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("cone"));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("fixed"));

        // Facility properties and display-unit conversion.
        let response = client.send(&authed(
            &harness.token,
            8,
            "facility.set",
            json!({"name": "STATION", "lat": 11.0, "lon": 21.0, "height": 1.2, "elevationMaskDeg": 15.0, "color": [1, 2, 3]}),
        ));
        let facility = payload(&response);
        assert_eq!(facility.get("latDeg").and_then(Value::as_f64), Some(11.0));
        assert_eq!(facility.get("lonDeg").and_then(Value::as_f64), Some(21.0));
        assert_eq!(facility.get("heightKm").and_then(Value::as_f64), Some(1.2));
        assert_eq!(facility.get("elevationMaskDeg").and_then(Value::as_f64), Some(15.0));
        assert_eq!(facility.get("colorHex").and_then(Value::as_str), Some("#010203"));
        client.send(&authed(&harness.token, 9, "units.set", json!({"lengthUnit": "mi"})));
        let response = client.send(&authed(&harness.token, 10, "object.list", Value::Null));
        let list = payload(&response);
        let height = object(list, "STATION").and_then(|f| f.get("height")).and_then(Value::as_f64).expect("height mi");
        assert!((height - 1.2 * 0.621_371_192_237_334).abs() < 1e-6, "height in mi: {height}");
        assert_eq!(object(list, "STATION").and_then(|f| f.get("elevationMaskDeg")).and_then(Value::as_f64), Some(15.0));

        // Target properties.
        let response = client.send(&authed(&harness.token, 11, "target.set", json!({"name": "TARGET-1", "lat": -11.0, "elevationMaskDeg": 5.0})));
        let target = payload(&response);
        assert_eq!(target.get("latDeg").and_then(Value::as_f64), Some(-11.0));
        assert_eq!(target.get("elevationMaskDeg").and_then(Value::as_f64), Some(5.0));

        // object.info returns the same detail as object.list for one object.
        let response = client.send(&authed(&harness.token, 12, "object.info", json!({"name": "SENSOR-1"})));
        let info = payload(&response);
        assert_eq!(info.get("kind").and_then(Value::as_str), Some("sensor"));
        assert_eq!(info.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("cone"));
        let response = client.send(&authed(&harness.token, 13, "object.info", json!({"name": "STATION"})));
        assert_eq!(payload(&response).get("elevationMaskDeg").and_then(Value::as_f64), Some(15.0));

        // Tracking a target creates a dependency: removing the target removes the sensor.
        client.send(&authed(&harness.token, 14, "sensor.set", json!({"name": "SENSOR-1", "boresight": "tracking", "target": "TARGET-1"})));
        let response = client.send(&authed(&harness.token, 15, "object.remove", json!({"name": "TARGET-1"})));
        let removed = payload(&response);
        let names = removed.get("removed").and_then(Value::as_array).expect("removed names");
        assert!(names.iter().any(|name| name.as_str() == Some("TARGET-1")));
        assert!(names.iter().any(|name| name.as_str() == Some("SENSOR-1")), "sensor tracking a removed target is removed too");
        let response = client.send(&authed(&harness.token, 16, "object.list", Value::Null));
        assert!(object(payload(&response), "SENSOR-1").is_none());

        let response = client.send(&authed(&harness.token, 17, "object.info", json!({"name": "NOPE"})));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m4_v5_sensor_save_load_roundtrip() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::m4_v5_sensor_save_load_roundtrip", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let path = harness.dir.join("m4.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let mut client = Client::open(harness.server.port);
        client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        client.send(&authed(&harness.token, 2, "object.create.facility", json!({"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})));
        client.send(&authed(
            &harness.token,
            3,
            "object.create.sensor",
            json!({"name": "SENSOR", "parent": "STATION", "halfAngleDeg": 20.0, "azDeg": 0.0, "elDeg": 0.0}),
        ));
        client.send(&authed(
        &harness.token,
        4,
        "sensor.set",
        json!({"name": "SENSOR", "fovType": "rect", "halfWidthDeg": 25.0, "halfHeightDeg": 15.0, "boresight": "tracking", "target": "ISS (ZARYA)"}),
    ));
        client.send(&authed(&harness.token, 5, "facility.set", json!({"name": "STATION", "elevationMaskDeg": 12.0, "color": [9, 8, 7]})));

        let response = client.send(&authed(&harness.token, 6, "scenario.save", json!({"path": path_text.clone()})));
        let saved = payload(&response);
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));

        let document: Value = serde_json::from_slice(&std::fs::read(&path).expect("saved file")).expect("saved json");
        assert_eq!(document.get("schemaVersion").and_then(Value::as_u64), Some(11));
        let objects = document.get("objects").and_then(Value::as_array).expect("objects");
        let sensor = objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("SENSOR")).expect("saved sensor");
        assert_eq!(sensor.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("rect"));
        assert_eq!(sensor.get("fov").and_then(|f| f.get("halfWidthDeg")).and_then(Value::as_f64), Some(25.0));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));
        let facility = objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("STATION")).expect("saved facility");
        assert_eq!(facility.get("elevationMaskDeg").and_then(Value::as_f64), Some(12.0));

        let response = client.send(&authed(&harness.token, 7, "scenario.load", json!({"path": path_text})));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "load: {response}");
        let loaded = payload(&response);
        assert_eq!(object_count(loaded), 4);
        let response = client.send(&authed(&harness.token, 8, "object.list", Value::Null));
        let list = payload(&response);
        let sensor = object(list, "SENSOR").expect("loaded sensor");
        assert_eq!(sensor.get("fov").and_then(|f| f.get("type")).and_then(Value::as_str), Some("rect"));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));
        assert_eq!(object(list, "STATION").and_then(|f| f.get("elevationMaskDeg")).and_then(Value::as_f64), Some(12.0));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m4_errors_for_sensor_ground_and_info() {
    let __trace =
        stkcraft_trace::begin("crates::automation::tests::control_channel::m4_errors_for_sensor_ground_and_info", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        for (index, (method, params)) in [
            ("sensor.set", json!({"name": "S", "fovType": "cone", "halfAngleDeg": 10.0})),
            ("facility.set", json!({"name": "F"})),
            ("target.set", json!({"name": "T"})),
            ("object.info", json!({"name": "X"})),
        ]
        .into_iter()
        .enumerate()
        {
            let response = client.send(&authed(&harness.token, index as u64 + 1, method, params));
            assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false), "{method} without scenario");
            assert_eq!(response.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("command_failed"));
        }
        client.send(&authed(&harness.token, 10, "scenario.sample", Value::Null));
        client.send(&authed(&harness.token, 11, "object.create.facility", json!({"name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0})));
        client.send(&authed(
            &harness.token,
            12,
            "object.create.sensor",
            json!({"name": "SENSOR", "parent": "STATION", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}),
        ));

        let empty = client.send(&authed(&harness.token, 20, "sensor.set", json!({"name": "SENSOR"})));
        assert_eq!(empty.get("ok").and_then(Value::as_bool), Some(false));
        let bad_type = client.send(&authed(&harness.token, 21, "sensor.set", json!({"name": "SENSOR", "fovType": "fan"})));
        assert!(bad_type.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("fovType"));
        let zero_cone = client.send(&authed(&harness.token, 22, "sensor.set", json!({"name": "SENSOR", "fovType": "cone", "halfAngleDeg": 0.0})));
        assert!(zero_cone.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("halfAngleDeg"));
        let wide_cone = client.send(&authed(&harness.token, 23, "sensor.set", json!({"name": "SENSOR", "fovType": "cone", "halfAngleDeg": 200.0})));
        assert_eq!(wide_cone.get("ok").and_then(Value::as_bool), Some(false));
        let wide_rect = client.send(&authed(
            &harness.token,
            24,
            "sensor.set",
            json!({"name": "SENSOR", "fovType": "rect", "halfWidthDeg": 200.0, "halfHeightDeg": 10.0}),
        ));
        assert_eq!(wide_rect.get("ok").and_then(Value::as_bool), Some(false));
        let bad_boresight = client.send(&authed(&harness.token, 25, "sensor.set", json!({"name": "SENSOR", "boresight": "sun"})));
        assert!(bad_boresight.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("boresight"));
        let bad_az =
            client.send(&authed(&harness.token, 26, "sensor.set", json!({"name": "SENSOR", "boresight": "fixed", "azDeg": 400.0, "elDeg": 0.0})));
        assert!(bad_az.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("azDeg"));
        let bad_el =
            client.send(&authed(&harness.token, 27, "sensor.set", json!({"name": "SENSOR", "boresight": "fixed", "azDeg": 0.0, "elDeg": 100.0})));
        assert!(bad_el.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("elDeg"));
        let bad_target = client.send(&authed(&harness.token, 28, "sensor.set", json!({"name": "SENSOR", "boresight": "tracking", "target": "NOPE"})));
        assert!(bad_target.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("unknown object"));
        let self_target =
            client.send(&authed(&harness.token, 29, "sensor.set", json!({"name": "SENSOR", "boresight": "tracking", "target": "SENSOR"})));
        assert!(self_target.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("parent"));
        let unknown_sensor = client.send(&authed(&harness.token, 30, "sensor.set", json!({"name": "NOPE", "fovType": "cone", "halfAngleDeg": 5.0})));
        assert_eq!(unknown_sensor.get("ok").and_then(Value::as_bool), Some(false));

        let bad_lat = client.send(&authed(&harness.token, 31, "facility.set", json!({"name": "STATION", "lat": 91.0})));
        assert!(bad_lat.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("latitude"));
        let bad_lon = client.send(&authed(&harness.token, 32, "facility.set", json!({"name": "STATION", "lon": 181.0})));
        assert_eq!(bad_lon.get("ok").and_then(Value::as_bool), Some(false));
        let bad_height = client.send(&authed(&harness.token, 33, "facility.set", json!({"name": "STATION", "height": -5.0})));
        assert_eq!(bad_height.get("ok").and_then(Value::as_bool), Some(false));
        let bad_mask = client.send(&authed(&harness.token, 34, "facility.set", json!({"name": "STATION", "elevationMaskDeg": 91.0})));
        assert!(bad_mask.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or_default().contains("elevationMaskDeg"));
        let bad_color = client.send(&authed(&harness.token, 35, "facility.set", json!({"name": "STATION", "color": [300, 0, 0]})));
        assert_eq!(bad_color.get("ok").and_then(Value::as_bool), Some(false));
        let unknown_facility = client.send(&authed(&harness.token, 36, "facility.set", json!({"name": "NOPE"})));
        assert_eq!(unknown_facility.get("ok").and_then(Value::as_bool), Some(false));
        let bad_target_lat = client.send(&authed(&harness.token, 37, "target.set", json!({"name": "NOPE", "lat": 91.0})));
        assert_eq!(bad_target_lat.get("ok").and_then(Value::as_bool), Some(false));
        let empty_info = client.send(&authed(&harness.token, 38, "object.info", json!({})));
        assert_eq!(empty_info.get("ok").and_then(Value::as_bool), Some(false));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m5_access_settings_and_compute() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::m5_access_settings_and_compute", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        client.send(&authed(&harness.token, 2, "object.create.facility", json!({"name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0})));

        let response = client.send(&authed(&harness.token, 3, "access.settings", json!({"stepSeconds": 30.0, "toleranceSeconds": 0.5})));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "settings: {response}");
        let settings = payload(&response);
        assert_eq!(settings.get("stepSeconds").and_then(Value::as_f64), Some(30.0));
        assert_eq!(settings.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));

        let response = client.send(&authed(
            &harness.token,
            4,
            "access.compute",
            json!({
                "from": "STATION",
                "to": "ISS (ZARYA)",
                "startMinutes": 0.0,
                "stopMinutes": 1440.0,
                "constraints": [{"type": "elevation", "minElevationDeg": 10.0}]
            }),
        ));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "compute: {response}");
        let access = payload(&response);
        assert_eq!(access.get("stepSeconds").and_then(Value::as_f64), Some(30.0), "settings are the default step");
        assert_eq!(access.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
        let count = access.get("count").and_then(Value::as_u64).expect("count");
        assert!(count > 0, "ISS passes over the station in one day: {count}");
        let windows = access.get("windows").and_then(Value::as_array).expect("windows");
        assert_eq!(windows.len() as u64, count);
        for window in windows {
            let start = window.get("startMinutes").and_then(Value::as_f64).expect("start");
            let end = window.get("endMinutes").and_then(Value::as_f64).expect("end");
            assert!(end > start, "window is increasing: {window}");
            assert!((0.0..=1440.0).contains(&start) && (0.0..=1440.0).contains(&end), "window inside the request: {window}");
        }

        // Range/los constraints and a per-request step override.
        let response = client.send(&authed(
            &harness.token,
            5,
            "access.compute",
            json!({
                "from": "ISS (ZARYA)",
                "to": "STATION",
                "startMinutes": 0.0,
                "stopMinutes": 360.0,
                "stepSeconds": 120.0,
                "toleranceSeconds": 2.0,
                "constraints": ["los", {"type": "range", "minKm": 0.0, "maxKm": 3000.0}]
            }),
        ));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "range compute: {response}");
        let access = payload(&response);
        assert_eq!(access.get("stepSeconds").and_then(Value::as_f64), Some(120.0), "request overrides the setting");
        assert_eq!(access.get("toleranceSeconds").and_then(Value::as_f64), Some(2.0));

        // An impossible range yields an empty window list, not an error.
        let response = client.send(&authed(
            &harness.token,
            6,
            "access.compute",
            json!({
                "from": "STATION",
                "to": "ISS (ZARYA)",
                "startMinutes": 0.0,
                "stopMinutes": 1440.0,
                "constraints": [{"type": "range", "minKm": 1000000.0, "maxKm": 2000000.0}]
            }),
        ));
        let empty = payload(&response);
        assert_eq!(empty.get("count").and_then(Value::as_u64), Some(0));
        assert_eq!(empty.get("windows").and_then(Value::as_array).map(Vec::len), Some(0));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m5_v6_access_settings_save_load() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::m5_v6_access_settings_save_load", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let path = harness.dir.join("m5.stkcraft");
        let path_text = path.to_string_lossy().to_string();
        let mut client = Client::open(harness.server.port);
        client.send(&authed(&harness.token, 1, "scenario.sample", Value::Null));
        client.send(&authed(&harness.token, 2, "object.create.facility", json!({"name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0})));
        client.send(&authed(&harness.token, 3, "access.settings", json!({"stepSeconds": 15.0, "toleranceSeconds": 0.25})));

        let response = client.send(&authed(&harness.token, 4, "scenario.save", json!({"path": path_text.clone()})));
        let saved = payload(&response);
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));
        let document: Value = serde_json::from_slice(&std::fs::read(&path).expect("saved file")).expect("saved json");
        assert_eq!(document.get("schemaVersion").and_then(Value::as_u64), Some(11));
        assert_eq!(document.get("access").and_then(|a| a.get("stepSeconds")).and_then(Value::as_f64), Some(15.0));
        assert_eq!(document.get("access").and_then(|a| a.get("toleranceSeconds")).and_then(Value::as_f64), Some(0.25));

        let response = client.send(&authed(&harness.token, 5, "scenario.load", json!({"path": path_text})));
        assert_eq!(response.get("ok").and_then(Value::as_bool), Some(true), "load: {response}");
        let response = client.send(&authed(
            &harness.token,
            6,
            "access.compute",
            json!({"from": "STATION", "to": "ISS (ZARYA)", "startMinutes": 0.0, "stopMinutes": 720.0, "constraints": ["los"]}),
        ));
        let access = payload(&response);
        assert_eq!(access.get("stepSeconds").and_then(Value::as_f64), Some(15.0), "saved settings survive a round trip");
        assert_eq!(access.get("toleranceSeconds").and_then(Value::as_f64), Some(0.25));
        assert!(access.get("count").and_then(Value::as_u64).unwrap_or(0) > 0);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn m5_errors_for_access() {
    let __trace = stkcraft_trace::begin("crates::automation::tests::control_channel::m5_errors_for_access", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let harness = start();
        let mut client = Client::open(harness.server.port);
        for (index, (method, params)) in
            [("access.settings", json!({"stepSeconds": 30.0})), ("access.compute", json!({"from": "A", "to": "B"}))].into_iter().enumerate()
        {
            let response = client.send(&authed(&harness.token, index as u64 + 1, method, params));
            assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false), "{method} without scenario");
            assert_eq!(response.get("error").and_then(|e| e.get("code")).and_then(Value::as_str), Some("command_failed"));
        }
        client.send(&authed(&harness.token, 10, "scenario.sample", Value::Null));
        client.send(&authed(&harness.token, 11, "object.create.facility", json!({"name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0})));

        for (id, params) in [
            (20, json!({"stepSeconds": 0.0})),
            (21, json!({"stepSeconds": 100000.0})),
            (22, json!({"toleranceSeconds": 0.0})),
            (23, json!({"stepSeconds": 1.0, "toleranceSeconds": 2.0})),
            (24, json!({"stepSeconds": "x"})),
        ] {
            let response = client.send(&authed(&harness.token, id, "access.settings", params));
            assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false), "settings {id}");
        }

        for (id, params) in [
            (30, json!({ "to": "ISS (ZARYA)" })),
            (31, json!({ "from": "STATION" })),
            (32, json!({ "from": "NOPE", "to": "ISS (ZARYA)" })),
            (33, json!({ "from": "STATION", "to": "NOPE" })),
            (34, json!({ "from": "STATION", "to": "ISS (ZARYA)", "startMinutes": 10.0, "stopMinutes": 5.0 })),
            (35, json!({ "from": "STATION", "to": "ISS (ZARYA)", "stepSeconds": 0.0 })),
            (36, json!({ "from": "STATION", "to": "ISS (ZARYA)", "stepSeconds": 1.0, "toleranceSeconds": 2.0 })),
            (37, json!({ "from": "STATION", "to": "ISS (ZARYA)", "constraints": "los" })),
            (38, json!({ "from": "STATION", "to": "ISS (ZARYA)", "constraints": [{"type": "bogus"}] })),
            (39, json!({ "from": "STATION", "to": "ISS (ZARYA)", "constraints": [{"type": "elevation", "minElevationDeg": 100.0}] })),
            (40, json!({ "from": "STATION", "to": "ISS (ZARYA)", "constraints": [{"type": "range", "minKm": 5000.0, "maxKm": 1000.0}] })),
            (41, json!({ "from": "STATION", "to": "ISS (ZARYA)", "constraints": [{"type": "rect", "halfWidthDeg": 5.0}] })),
            (42, json!({ "from": "STATION", "to": "ISS (ZARYA)", "startMinutes": 0.0, "stopMinutes": 1440.0, "stepSeconds": 0.01 })),
        ] {
            let response = client.send(&authed(&harness.token, id, "access.compute", params));
            assert_eq!(response.get("ok").and_then(Value::as_bool), Some(false), "compute {id}");
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
