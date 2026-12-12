#![cfg(not(target_arch = "wasm32"))]
#![allow(clippy::unwrap_used)]
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use stkcraft_engine::{AiProvider, Engine};
fn spawn_ai_http_server(status: &str, body: &str) -> (String, mpsc::Receiver<String>, thread::JoinHandle<()>) {
    let __trace = stkcraft_trace::begin(
        "crates::ai::tests::engine_service::spawn_ai_http_server",
        || stkcraft_trace::json!({"status":"redacted", "body":"redacted"}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, receiver) = mpsc::channel();
        let status = status.to_string();
        let body = body.to_string();
        let handle = thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                socket.set_read_timeout(Some(Duration::from_secs(5))).ok();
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
fn ai_http_provider_uses_key_and_does_not_leak_it() {
    let __trace =
        stkcraft_trace::begin("crates::ai::tests::engine_service::ai_http_provider_uses_key_and_does_not_leak_it", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let (url, receiver, handle) = spawn_ai_http_server("200 OK", r#"{"choices":[{"message":{"role":"assistant","content":"http answer"}}]}"#);
        let mut engine = Engine::new();
        engine.set_ai_http_factory(stkcraft_ai::http_provider);
        engine.set_ai_provider(AiProvider::Http);
        engine.set_ai_enabled(true);
        engine.ai_config_mut().endpoint = url;
        engine.ai_config_mut().api_key_env = "STKCRAFT_TEST_HTTP_KEY_UNSET".to_string();
        engine.set_ai_api_key(Some("super-secret-key".to_string()));
        let status = engine.execute("ai.status", &Value::Null).unwrap();
        assert_eq!(status.get("provider").and_then(Value::as_str), Some("http"));
        assert_eq!(status.get("enabled").and_then(Value::as_bool), Some(true));
        assert_eq!(status.get("keyAvailable").and_then(Value::as_bool), Some(true));

        let answer = engine.execute("ai.ask", &json!({"question": "hello", "consent": true})).unwrap();
        assert_eq!(answer.get("provider").and_then(Value::as_str), Some("http"));
        assert_eq!(answer.get("mock").and_then(Value::as_bool), Some(false));
        assert_eq!(answer.get("text").and_then(Value::as_str), Some("http answer"));
        assert!(!answer.to_string().contains("super-secret-key"));
        let request = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(request.to_ascii_lowercase().contains("authorization: bearer super-secret-key"));
        handle.join().unwrap();
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn ai_http_errors_are_clear_and_do_not_leak_key() {
    let __trace =
        stkcraft_trace::begin("crates::ai::tests::engine_service::ai_http_errors_are_clear_and_do_not_leak_key", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mut engine = Engine::new();
        engine.set_ai_http_factory(stkcraft_ai::http_provider);
        engine.set_ai_provider(AiProvider::Http);
        engine.set_ai_enabled(true);
        engine.ai_config_mut().api_key_env = "STKCRAFT_TEST_HTTP_MISSING_KEY_95".to_string();
        engine.set_ai_api_key(None);
        let missing = engine.execute("ai.ask", &json!({"question": "hello", "consent": true}));
        assert!(missing.is_err());
        let text = missing.unwrap_err().to_string();
        assert!(text.contains("STKCRAFT_TEST_HTTP_MISSING_KEY_95"), "clear key error: {text}");

        engine.set_ai_api_key(Some("another-secret".to_string()));
        engine.ai_config_mut().endpoint = "http://127.0.0.1:1/chat/completions".to_string();
        let offline = engine.execute("ai.ask", &json!({"question": "hello", "consent": true}));
        assert!(offline.is_err());
        let text = offline.unwrap_err().to_string();
        assert!(text.contains("offline"), "clear offline error: {text}");
        assert!(!text.contains("another-secret"));

        engine.set_ai_enabled(false);
        let disabled = engine.execute("ai.ask", &json!({"question": "hello", "consent": true}));
        assert!(disabled.is_err());
        assert!(disabled.unwrap_err().to_string().contains("AI is disabled"));
        let no_consent = engine.execute("ai.ask", &json!({"question": "hello"}));
        assert!(no_consent.is_err());
        assert!(no_consent.unwrap_err().to_string().contains("consent"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
