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
            let response =
                format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            socket.write_all(response.as_bytes()).ok();
        }
    });
    (format!("http://{address}"), receiver, handle)
}

#[test]
fn references_question_consent_does_not_authorize_http_library_access_or_execute_replies() {
    let dir = std::env::temp_dir().join(format!("stkcraft-http-scope-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = dir.join("local-only.md");
    let content = "# Internal\nReferenceMarker for orbit determination";
    std::fs::write(&doc, content).unwrap();
    let (url, receiver, handle) = spawn_ai_http_server(
        "200 OK",
        r#"{"choices":[{"message":{"role":"assistant","content":"{\"method\":\"scenario.new\",\"params\":{\"name\":\"changed\"}}"}}]}"#,
    );
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let before = engine.execute("scenario.info", &Value::Null).unwrap();
    engine.set_ai_http_factory(stkcraft_ai::http_provider);
    engine.set_ai_provider(AiProvider::Http);
    engine.set_ai_enabled(true);
    engine.ai_config_mut().endpoint = url;
    engine.ai_config_mut().api_key_env = "STKCRAFT_TEST_UNSET_SCOPE_KEY".into();
    engine.set_ai_api_key(Some("loopback-only".into()));
    engine.execute("standards.mount", &json!({"path":dir})).unwrap();
    let answer = engine.execute("ai.ask", &json!({"question":"orbit","consent":true})).unwrap();
    let request = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
    handle.join().unwrap();
    assert!(!request.contains("ReferenceMarker") && !request.contains("local-only.md") && !request.contains("sha256:"));
    assert_eq!(answer["citations"], json!([]));
    assert_eq!(engine.execute("scenario.info", &Value::Null).unwrap(), before);
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), content);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn references_http_refuses_partial_or_stale_grants_before_connecting() {
    let dir = std::env::temp_dir().join(format!("stkcraft-http-refusal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("guide.md"), include_bytes!("../../../README.md")).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut engine = Engine::new();
    engine.set_ai_http_factory(stkcraft_ai::http_provider);
    engine.set_ai_provider(AiProvider::Http);
    engine.ai_config_mut().endpoint = format!("http://{}", listener.local_addr().unwrap());
    engine.ai_config_mut().api_key_env = "STKCRAFT_TEST_UNSET_SCOPE_KEY".into();
    let mount = json!({"path":dir});
    engine.execute("standards.mount", &mount).unwrap();
    let doc = engine.execute("standards.get", &json!({"path":"guide.md"})).unwrap();
    let digest = doc["sha256"].as_str().unwrap();
    let ask = json!({"question":"STKCraft","consent":true,"standardsSha256":[digest]});
    assert!(engine.execute("ai.ask", &ask).is_err());
    engine.set_ai_enabled(true);
    assert!(engine.execute("ai.ask", &ask).is_err());
    engine.set_ai_api_key(Some("loopback-only".into()));
    assert!(engine.execute("ai.ask", &ask).is_err());
    engine.ai_config_mut().send_standards_text = true;
    assert!(engine.execute("ai.ask", &ask).is_err());
    engine.execute("standards.mount", &json!({"path":dir,"redistributableSha256":[digest]})).unwrap();
    for bad in [json!([]), json!([digest, digest.to_ascii_uppercase()]), json!([digest, "0".repeat(64)]), json!(vec![digest; 6]), json!(true)] {
        let mut request = ask.clone();
        request["standardsSha256"] = bad;
        assert!(engine.execute("ai.ask", &request).is_err());
    }
    let mut refused = ask.clone();
    refused["consent"] = json!(false);
    assert!(engine.execute("ai.ask", &refused).is_err());
    let mut unrelated = ask.clone();
    unrelated["question"] = json!("termNotInReadmeScopeTest");
    assert!(engine.execute("ai.ask", &unrelated).is_err());
    engine.execute("standards.mount", &mount).unwrap();
    assert!(engine.execute("ai.ask", &ask).is_err());
    assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn references_http_does_not_replay_question_on_redirect() {
    let destination = TcpListener::bind("127.0.0.1:0").unwrap();
    destination.set_nonblocking(true).unwrap();
    let status = format!("307 Temporary Redirect\r\nLocation: http://{}/other", destination.local_addr().unwrap());
    let (url, receiver, handle) = spawn_ai_http_server(&status, "");
    let mut engine = Engine::new();
    engine.set_ai_http_factory(stkcraft_ai::http_provider);
    engine.set_ai_provider(AiProvider::Http);
    engine.set_ai_enabled(true);
    engine.ai_config_mut().endpoint = url;
    engine.ai_config_mut().api_key_env = "STKCRAFT_TEST_UNSET_SCOPE_KEY".into();
    engine.set_ai_api_key(Some("loopback-only".into()));
    assert!(engine.execute("ai.ask", &json!({"question":"STKCraft","consent":true})).is_err());
    receiver.recv_timeout(Duration::from_secs(5)).unwrap();
    handle.join().unwrap();
    assert_eq!(destination.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
}

#[test]
fn ai_http_provider_uses_key_and_does_not_leak_it() {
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
}

#[test]
fn ai_http_errors_are_clear_and_do_not_leak_key() {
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
}
