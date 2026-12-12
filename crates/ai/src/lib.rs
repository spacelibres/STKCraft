//! L4 AI provider implementations. Applications inject these into the command engine.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
use std::path::Path;
use std::time::Duration;
pub use stkcraft_ai_api::*;
#[cfg(test)]
use stkcraft_standards::Library;
#[cfg(not(target_arch = "wasm32"))]
const MAX_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;

/// Construct the concrete service at the application boundary; no request is made here.
pub fn http_provider(config: &AiConfig, key: String, timeout: Duration) -> Result<Box<dyn Provider>, AiError> {
    let __trace = stkcraft_trace::begin(
        "ai::http_provider",
        || serde_json::json!({"enabled":config.enabled,"credentials_redacted":true,"endpoint_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Result<Box<dyn Provider>, AiError> = (|| Ok(Box::new(HttpProvider::new(config, key, timeout)?) as Box<dyn Provider>))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(_) => serde_json::json!({"status":"ok","content_redacted":true}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// A DeepSeek/OpenAI-compatible HTTP provider. Construction validates configuration and key
/// presence; the key is only used in the Authorization header and never appears in errors.
#[cfg(not(target_arch = "wasm32"))]
pub struct HttpProvider {
    config: AiConfig,
    key: String,
    agent: ureq::Agent,
}

#[cfg(not(target_arch = "wasm32"))]
impl HttpProvider {
    pub fn new(config: &AiConfig, key: String, timeout: Duration) -> Result<Self, AiError> {
        let __trace =
            stkcraft_trace::begin("ai::new", || serde_json::json!({"enabled":config.enabled,"credentials_redacted":true,"endpoint_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !config.enabled {
                return Err(AiError::Disabled);
            }
            if key.trim().is_empty() {
                return Err(AiError::MissingKey(config.api_key_env.clone()));
            }
            if timeout.is_zero() {
                return Err(AiError::InvalidRequest("timeout must be positive"));
            }
            if !(config.endpoint.starts_with("http://") || config.endpoint.starts_with("https://")) {
                return Err(AiError::InvalidRequest("endpoint must be an HTTP(S) URL"));
            }
            let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into();
            Ok(Self { config: config.clone(), key, agent })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(_) => serde_json::json!({"status":"ok","content_redacted":true}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn from_config(config: &AiConfig, settings_file: Option<&Path>) -> Result<Self, AiError> {
        let __trace = stkcraft_trace::begin(
            "ai::from_config",
            || serde_json::json!({"enabled":config.enabled,"credentials_redacted":true,"path_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !config.enabled {
                return Err(AiError::Disabled);
            }
            let key = resolve_api_key(config, settings_file)?;
            Self::new(config, key, Duration::from_secs(30))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(_) => serde_json::json!({"status":"ok","content_redacted":true}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    fn map_transport(error: ureq::Error) -> AiError {
        let __trace = stkcraft_trace::begin("ai::map_transport", || serde_json::json!({"transport_error_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match error {
            ureq::Error::StatusCode(code) => AiError::Provider(format!("HTTP {code}")),
            ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Io(_) | ureq::Error::Timeout(_) => AiError::Offline,
            ureq::Error::BadUri(message) => AiError::Provider(format!("bad endpoint: {message}")),
            other => AiError::Provider(other.to_string()),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"error_kind":format!("{:?}",std::mem::discriminant(value))})
        });
        __result
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Provider for HttpProvider {
    fn chat(&self, messages: &[Message]) -> Result<String, AiError> {
        let __trace = stkcraft_trace::begin("ai::chat", || serde_json::json!({"message_count":messages.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !self.config.enabled {
                return Err(AiError::Disabled);
            }
            let request = build_request(&self.config, messages);
            let body = serde_json::to_string(&request).map_err(|error| AiError::InvalidResponse(error.to_string()))?;
            let mut response = self
                .agent
                .post(&self.config.endpoint)
                .header("Authorization", format!("Bearer {}", self.key))
                .header("Content-Type", "application/json")
                .send(body.as_bytes())
                .map_err(Self::map_transport)?;
            let status = response.status();
            let body = response.body_mut().with_config().limit(MAX_RESPONSE_BYTES).read_to_string().map_err(Self::map_transport)?;
            if !status.is_success() {
                return Err(AiError::Provider(format!("HTTP {}", status.as_u16())));
            }
            parse_response(&body)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(_) => serde_json::json!({"status":"ok","content_redacted":true}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

/// Browser builds retain the provider interface without bundling a native TCP/TLS client.
/// A browser transport is not implemented; default-off and unavailable states stay explicit.
#[cfg(target_arch = "wasm32")]
pub struct HttpProvider {
    _unavailable: (),
}

#[cfg(target_arch = "wasm32")]
impl HttpProvider {
    pub fn new(config: &AiConfig, _key: String, _timeout: Duration) -> Result<Self, AiError> {
        let __trace =
            stkcraft_trace::begin("ai::new", || serde_json::json!({"enabled":config.enabled,"credentials_redacted":true,"endpoint_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !config.enabled {
                return Err(AiError::Disabled);
            }
            Err(AiError::Offline)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(_) => serde_json::json!({"status":"ok","content_redacted":true}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn from_config(config: &AiConfig, _settings_file: Option<&Path>) -> Result<Self, AiError> {
        let __trace = stkcraft_trace::begin(
            "ai::from_config",
            || serde_json::json!({"enabled":config.enabled,"credentials_redacted":true,"path_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !config.enabled {
                return Err(AiError::Disabled);
            }
            Err(AiError::Offline)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(_) => serde_json::json!({"status":"ok","content_redacted":true}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

#[cfg(target_arch = "wasm32")]
impl Provider for HttpProvider {
    fn chat(&self, messages: &[Message]) -> Result<String, AiError> {
        let __trace = stkcraft_trace::begin("ai::chat", || serde_json::json!({"message_count":messages.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Err(AiError::Offline))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(_) => serde_json::json!({"status":"ok","content_redacted":true}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
mod browser_tests {
    use super::*;

    #[test]
    fn browser_provider_is_disabled_by_default_and_offline_when_enabled() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::browser_provider_is_disabled_by_default_and_offline_when_enabled", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(matches!(HttpProvider::from_config(&AiConfig::default(), None), Err(AiError::Disabled)));
            let enabled = AiConfig { enabled: true, ..AiConfig::default() };
            assert!(matches!(HttpProvider::from_config(&enabled, None), Err(AiError::Offline)));
            assert!(matches!(HttpProvider::new(&enabled, "unused".into(), Duration::from_secs(1)), Err(AiError::Offline)));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc;
    use std::thread;

    fn spawn_server(status: &str, body: &str, delay: Duration) -> (String, mpsc::Receiver<String>, thread::JoinHandle<()>) {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::spawn_server", || stkcraft_trace::json!({"status":"redacted", "body":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            listener.set_nonblocking(true).unwrap();
            let address = listener.local_addr().unwrap();
            let (sender, receiver) = mpsc::channel();
            let status = status.to_string();
            let body = body.to_string();
            let handle = thread::spawn(move || {
                // A timed-out client may never connect. Bound accept so a failed test
                // cannot leave the entire workspace quality gate waiting forever.
                let mut socket = None;
                for _ in 0..200 {
                    match listener.accept() {
                        Ok((accepted, _)) => {
                            socket = Some(accepted);
                            break;
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
                if let Some(mut socket) = socket {
                    socket.set_nonblocking(false).unwrap();
                    socket.set_read_timeout(Some(Duration::from_secs(2))).ok();
                    let mut request = Vec::new();
                    let mut buffer = [0u8; 4096];
                    loop {
                        let read = socket.read(&mut buffer).unwrap_or(0);
                        if read == 0 {
                            break;
                        }
                        request.extend_from_slice(&buffer[..read]);
                        if let Some(header_end) = find_headers(&request) {
                            if let Some(length) = content_length(&request[..header_end]) {
                                if request.len() >= header_end + 4 + length {
                                    break;
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    sender.send(String::from_utf8_lossy(&request).to_string()).ok();
                    if !delay.is_zero() {
                        thread::sleep(delay);
                    }
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    socket.write_all(response.as_bytes()).ok();
                }
            });
            (format!("http://{}", address), receiver, handle)
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn find_headers(request: &[u8]) -> Option<usize> {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::find_headers", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || request.windows(4).position(|window| window == b"\r\n\r\n"))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"present":__result.is_some()}));
        __result
    }

    fn content_length(headers: &[u8]) -> Option<usize> {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::content_length", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let text = String::from_utf8_lossy(headers);
            text.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                if name.eq_ignore_ascii_case("content-length") { value.trim().parse().ok() } else { None }
            })
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"present":__result.is_some()}));
        __result
    }

    fn enabled_config(endpoint: &str) -> AiConfig {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::enabled_config", || stkcraft_trace::json!({"endpoint":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || AiConfig { enabled: true, endpoint: endpoint.to_string(), ..AiConfig::default() })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn test_server_stops_when_no_client_connects() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::test_server_stops_when_no_client_connects", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let (_url, _requests, server) = spawn_server("200 OK", "{}", Duration::ZERO);
            let (done, result) = mpsc::channel();
            thread::spawn(move || {
                let _ = done.send(server.join().is_ok());
            });
            assert_eq!(result.recv_timeout(Duration::from_secs(4)), Ok(true), "test server must not wait forever for a client");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn http_success_sends_bearer_and_parses_json() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::http_success_sends_bearer_and_parses_json", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let (url, receiver, handle) = spawn_server("200 OK", r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}]}"#, Duration::ZERO);
            let provider = HttpProvider::new(&enabled_config(&url), "super-secret".to_string(), Duration::from_secs(2)).unwrap();
            let reply = provider.chat(&[Message { role: "user".to_string(), content: "hi".to_string() }]).unwrap();
            assert_eq!(reply, "ok");
            let request = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
            assert!(request.to_ascii_lowercase().contains("authorization: bearer super-secret"));
            assert!(request.contains(r#""model":"deepseek-chat""#));
            handle.join().unwrap();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn http_error_does_not_leak_key() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::http_error_does_not_leak_key", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let (url, _receiver, handle) = spawn_server("401 Unauthorized", "{}", Duration::ZERO);
            let provider = HttpProvider::new(&enabled_config(&url), "super-secret-key".to_string(), Duration::from_secs(2)).unwrap();
            let error = provider.chat(&[]).unwrap_err();
            let text = error.to_string();
            assert!(!text.contains("super-secret-key"));
            assert!(matches!(error, AiError::Provider(_)));
            handle.join().unwrap();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn invalid_json_and_offline_are_distinct() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::invalid_json_and_offline_are_distinct", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let (url, _receiver, handle) = spawn_server("200 OK", "not json", Duration::ZERO);
            let provider = HttpProvider::new(&enabled_config(&url), "key".to_string(), Duration::from_secs(2)).unwrap();
            assert!(matches!(provider.chat(&[]), Err(AiError::InvalidResponse(_))));
            handle.join().unwrap();
            let provider = HttpProvider::new(&enabled_config("http://127.0.0.1:1/chat"), "key".to_string(), Duration::from_millis(300)).unwrap();
            assert!(matches!(provider.chat(&[]), Err(AiError::Offline)));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn timeout_is_offline() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::timeout_is_offline", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let (url, receiver, handle) = spawn_server("200 OK", "{}", Duration::from_millis(800));
            let provider = HttpProvider::new(&enabled_config(&url), "key".to_string(), Duration::from_millis(300)).unwrap();
            assert!(matches!(provider.chat(&[]), Err(AiError::Offline)));
            assert!(receiver.recv_timeout(Duration::from_secs(2)).is_ok(), "timeout must occur after the server received the request");
            handle.join().unwrap();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn disabled_and_missing_key_are_errors() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::disabled_and_missing_key_are_errors", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(matches!(HttpProvider::new(&AiConfig::default(), "key".to_string(), Duration::from_secs(1)), Err(AiError::Disabled)));
            assert!(matches!(
                HttpProvider::new(&enabled_config("https://example.com"), String::new(), Duration::from_secs(1)),
                Err(AiError::MissingKey(_))
            ));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    fn temp_library() -> std::path::PathBuf {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::temp_library", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut path = std::env::temp_dir();
            path.push(format!("stkcraft-ai-test-{}-{}", std::process::id(), NEXT_TEMP.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("doc.md"), "Orbit determination uses CCSDS ODM and OEM messages.").unwrap();
            path
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rag_context_has_citation_and_consent_is_enforced() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::rag_context_has_citation_and_consent_is_enforced", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let directory = temp_library();
            let library = Library::mount(&directory).unwrap();
            let context = build_rag_context(&library, "orbit", 3).unwrap();
            assert!(!context.hits.is_empty());
            assert_eq!(context.hits[0].citation.relative_path, "doc.md");
            assert_eq!(context.hits[0].citation.sha256_hex.len(), 64);
            assert!(context.text().contains("sha256:"));

            let mut config = enabled_config("https://example.com");
            assert!(matches!(require_consent(&config, Some(&context), None), Err(AiError::ConsentRequired(_))));
            config.send_standards_text = true;
            require_consent(&config, Some(&context), None).unwrap();
            let messages = prepare_messages(&config, "Which format?", Some(&context), None).unwrap();
            assert_eq!(messages.len(), 2);
            assert!(messages[0].content.contains("doc.md"));
            assert!(messages[0].content.contains(&context.hits[0].citation.sha256_hex));

            config.send_scenario_context = false;
            assert!(matches!(prepare_messages(&config, "q", None, Some("satellite at 500 km")), Err(AiError::ConsentRequired(_))));
            config.send_scenario_context = true;
            let messages = prepare_messages(&config, "q", None, Some("satellite at 500 km")).unwrap();
            assert!(messages[0].content.contains("satellite at 500 km"));
            std::fs::remove_dir_all(directory).ok();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rag_rejects_empty_query() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::rag_rejects_empty_query", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let directory = temp_library();
            let library = Library::mount(&directory).unwrap();
            assert!(build_rag_context(&library, "", 3).is_err());
            assert!(build_rag_context(&library, "orbit", 0).is_err());
            std::fs::remove_dir_all(directory).ok();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn disabled_by_default() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::disabled_by_default", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let config = AiConfig::default();
            assert!(!config.enabled);
            assert!(!config.send_standards_text);
            assert!(!config.send_scenario_context);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn request_is_openai_compatible() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::request_is_openai_compatible", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let config = AiConfig::default();
            let messages = vec![Message { role: "user".into(), content: "hi".into() }];
            let value = serde_json::to_value(build_request(&config, &messages)).unwrap_or_default();
            assert_eq!(value["model"], "deepseek-chat");
            assert_eq!(value["stream"], false);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn parses_choice_content() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::parses_choice_content", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let body = r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}]}"#;
            assert_eq!(parse_response(body).unwrap_or_default(), "ok");
            assert!(parse_response("{}").is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn mock_provider_returns_reply() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::mock_provider_returns_reply", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let provider = MockProvider { reply: "suggestion".to_string() };
            let out = provider.chat(&[]).unwrap_or_default();
            assert_eq!(out, "suggestion");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn missing_key_is_an_error() {
        let __trace = stkcraft_trace::begin("crates::ai::src::lib::missing_key_is_an_error", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let config = AiConfig { api_key_env: "STKCRAFT_TEST_MISSING_KEY_12345".to_string(), ..AiConfig::default() };
            assert!(resolve_api_key(&config, None).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
