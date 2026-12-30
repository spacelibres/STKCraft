#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use serde_json::{Value, json};
mod recovery;

#[test]
#[ignore = "requires the trusted P2az ISS project, original XML OEM and pinned IERS A"]
fn service_startup_uses_the_saved_daily_policy_without_a_synthetic_edit() {
    // Test prepare and the in-process route only. No listener or TLS material is needed.
    let mut args = Args::try_parse_from([
        "stkcraft-server",
        "--project",
        "unused",
        "--cert",
        "unused",
        "--key",
        "unused",
        "--client-ca",
        "unused",
        "--client-cert",
        "unused",
    ])
    .unwrap();
    args.project = std::env::var_os("STKCRAFT_ISS_PROJECT").unwrap().into();
    args.eop_file = Some(args.project.clone());
    let mut engine = Engine::new();
    assert!(prepare(&mut engine, &args).is_err());
    assert!(engine.scenario.is_none());
    args.eop_file = Some(std::env::var_os("STKCRAFT_IERS_A").unwrap().into());
    prepare(&mut engine, &args).unwrap();
    let (daily, table) = engine.require_scenario().unwrap().daily_eop().unwrap();
    assert!(table.is_some());
    let digest = daily.sha256.clone();
    assert!(!engine.can_undo() && !engine.can_redo());
    let mut service = Service::new(&mut engine).unwrap();
    let state = message(&service, 1, "object.state", json!({"name":"ISS","frame":"itrf","minutes":0}));
    let (code, reply) = call(&mut service, &state);
    assert_eq!(code, 200);
    let wire = reply.to_string();
    assert!(wire.contains(&digest));
    assert!(!wire.contains("europe.stkcraft") && !wire.contains("finals2000A.all"));
}

fn message(s: &Service<'_>, n: u64, method: &str, params: Value) -> Vec<u8> {
    serde_json::to_vec(&Request { protocol_version: 1, request_id: n, expected: s.snapshot(), method: method.into(), params }).unwrap()
}
fn call(s: &mut Service<'_>, bytes: &[u8]) -> (u16, Value) {
    let (code, body) = s.route("POST", "/api/v1/commands", bytes);
    (code, serde_json::from_slice(&body).unwrap())
}

#[test]
fn authorized_project_methods_are_exactly_the_read_only_session_selection() {
    let mut engine = Engine::new();
    let mut service = Service::new(&mut engine).unwrap();
    let (status, body) = service.route("GET", "/api/v1/session", &[]);
    let Response::Session(session) = remote::decode(status, &body).unwrap() else { panic!() };
    let capabilities = session.capabilities;
    assert!(capabilities.read_only);
    assert!(capabilities.commands.iter().any(|c| c.id == "chain.access" && c.task));
    assert!(!capabilities.commands.iter().any(|c| matches!(c.id.as_str(), "object.create.chain" | "chain.set")));
    assert_eq!(capabilities.commands.len(), PROJECT_QUERIES.len());
    for id in PROJECT_QUERIES {
        assert_eq!(PROJECT_QUERIES.iter().filter(|&&name| name == id).count(), 1);
        let command = capabilities.commands.iter().find(|c| c.id == id).unwrap();
        assert!(engine.commands().iter().any(|s| s.id == id && s.effect.is_read_only()));
        assert_eq!(command.input_schema, engine.param_schema(id).unwrap());
    }
}

#[test]
fn allowlist_retries_and_foreign_revisions() {
    let mut engine = Engine::new();
    let mut s = Service::new(&mut engine).unwrap();
    let a = message(&s, 1, "kernel.list", json!({"summary":true}));
    for forbidden in ["scenario.load", "scenario.new", "report.generate", "object.import.oem", "eop.load", "kernel.load"] {
        let bytes = message(&s, 1, forbidden, json!({}));
        assert_eq!(call(&mut s, &bytes).0, 403);
    }
    let with_path = message(&s, 1, "report.preview", json!({"path":"private"}));
    assert_eq!(call(&mut s, &with_path).0, 403);
    let mut stale: Request = serde_json::from_slice(&a).unwrap();
    stale.expected.scenario_revision += 1;
    assert_eq!(call(&mut s, &serde_json::to_vec(&stale).unwrap()).0, 409);
    let first = call(&mut s, &a);
    assert_eq!(first.0, 200);
    assert_eq!(first, call(&mut s, &a));
    let mut changed = a.clone();
    changed.push(b' ');
    assert_eq!(call(&mut s, &changed).0, 409);
    assert_eq!(s.route("GET", "/api/v1/tasks/0/1", &[]).0, 404);
    assert_eq!(s.route("GET", "/api/v1/sessions/0/snapshot", &[]).0, 404);
    assert_eq!(s.route("GET", "/api/v1/session", &[]).0, 200);
    assert_eq!(call(&mut s, b"{}").0, 400);
    let bad = message(&s, 2, "kernel.state", json!({}));
    let rejected = call(&mut s, &bad);
    assert_eq!(rejected.0, 422);
    assert_eq!(rejected, call(&mut s, &bad));
    assert_eq!(call(&mut s, &a).0, 409);
    drop(s);
    let mut other = Service::new(&mut engine).unwrap();
    assert_eq!(call(&mut other, &a).0, 409);
    assert_eq!(other.last, 0);
}

#[test]
fn source_projection_discards_paths_and_diagnostics() {
    let mut data = json!({"gmBindings":[{"path":"private","status":"private","sha256":"retain"}],"objects":[{"oem":{"file":"private"}}]});
    stkcraft_engine::compute::project_sources(&mut data);
    assert_eq!(data, json!({"gmBindings":[{"sha256":"retain"}],"objects":[{"oem":{}}]}));
}

#[test]
fn strict_framing_limits_and_origin_check() {
    let head = "POST /api/v1/commands HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nX-STKCraft-Protocol: 1\r\n";
    let request = format!("{head}Content-Length: 2\r\n\r\n{{}}");
    assert!(transport::request(request.as_bytes()).is_ok());
    for extra in ["Transfer-Encoding: chunked", "Content-Length: 2", "Content-Encoding: gzip", "Origin: https://example.org", "Host: elsewhere"] {
        let bad = format!("{head}{extra}\r\nContent-Length: 2\r\n\r\n{{}}");
        assert!(transport::request(bad.as_bytes()).is_err());
    }
    for bad in [
        format!("{head}Content-Length: 8388609\r\n\r\n"),
        format!("{head}Content-Length: 2\r\n\r\n{{"),
        request.replace("X-STKCraft-Protocol: 1\r\n", ""),
        request.replace("application/json", "text/plain"),
        "a".repeat(17000),
    ] {
        assert!(transport::request(bad.as_bytes()).is_err());
    }
}

#[test]
fn browser_profile_binds_origin_authority_and_exact_assets() {
    let addr = "127.0.0.1:8443".parse().unwrap();
    let api = "POST /api/v1/commands HTTP/1.1\r\nHost: 127.0.0.1:8443\r\nOrigin: https://127.0.0.1:8443\r\nSec-Fetch-Site: same-origin\r\nX-STKCraft-Protocol: 1\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}";
    assert!(transport::request(api.as_bytes()).is_err());
    assert!(transport::web_request(api.replace("Origin: https://127.0.0.1:8443\r\n", "").as_bytes(), addr).is_err());
    let secure = "[::1]:443".parse().unwrap();
    assert!(transport::web_request(api.replace("127.0.0.1:8443", "[::1]").as_bytes(), secure).is_ok());
    assert_eq!(transport::authority(secure), "[::1]");
    assert_eq!(transport::authority(addr), "127.0.0.1:8443");
    assert_eq!(transport::web_request(api.as_bytes(), addr).unwrap().2, b"{}");
    for bad in [
        api.replace("Origin: https", "Origin: http"),
        api.replace("Origin: https://127.0.0.1:8443", "Origin: null"),
        api.replace("Host: 127.0.0.1", "Host: elsewhere"),
        api.replace("8443", "8444"),
        api.replace("same-origin", "cross-site"),
        api.replace("Origin: ", "Origin: https://127.0.0.1:8443\r\nOrigin: "),
        api.replace("X-STKCraft-Protocol: 1\r\n", ""),
    ] {
        assert!(transport::web_request(bad.as_bytes(), addr).is_err());
    }
    for path in ["/", "/stkcraft.js", "/stkcraft_bg.wasm", "/icon-white.svg"] {
        let raw = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8443\r\n\r\n");
        assert!(transport::request(raw.as_bytes()).is_err());
        assert_eq!(transport::web_request(raw.as_bytes(), addr).unwrap().1, path);
    }
    for path in ["/../server.key", "/stkcraft.js?x", "//", "/api/v1/session", "/%2e%2e/project", "/stkcraft_bg.wasm/"] {
        let raw = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8443\r\n\r\n");
        assert!(transport::web_request(raw.as_bytes(), addr).is_err());
    }
}

#[test]
fn validate_client_against_service_and_reject_wrong_envelopes() {
    use stkcraft_compute_api::remote::{Fault, decode};
    let mut engine = Engine::new();
    let mut s = Service::new(&mut engine).unwrap();
    let (status, body) = s.route("GET", "/api/v1/session", &[]);
    let Response::Session(mut hello) = decode(status, &body).unwrap() else { panic!("session") };
    assert!(hello.compatible());
    hello.capabilities.read_only = false;
    assert!(!hello.compatible());
    hello.capabilities.read_only = true;
    let msg = message(&s, 1, "kernel.list", json!({"summary":true}));
    let mut req: Request = serde_json::from_slice(&msg).unwrap();
    let mut large = req.clone();
    large.request_id = MAX_REMOTE_ID;
    // Escaping can exceed the wire limit even when the input tree fits.
    large.params = json!({"text":"\0".repeat(MAX_REQUEST_BYTES/6+1)});
    assert!(validate_params(&large.params).is_ok());
    assert_eq!(hello.reserve(&large), Err(remote::EncodeError::Limit));
    assert_eq!(hello.last_request_id, 0);
    assert_eq!(hello.reserve(&req).unwrap(), msg);
    let (code, response) = s.route("POST", "/api/v1/commands", &msg);
    assert!(matches!(hello.submission(&req, decode(code, &response).unwrap()), Some(Submission::Complete(_))));
    assert_eq!(decode(202, &response).unwrap_err(), Fault::Protocol);
    let ticket = Ticket { session_id: hello.snapshot.session_id, request_id: 1 };
    assert!(hello.submission(&req, Response::Accepted(ticket)).is_none());
    req.method = "timeline.compute".into();
    let accepted = serde_json::to_vec(&Response::Accepted(ticket)).unwrap();
    assert!(matches!(hello.submission(&req, decode(202, &accepted).unwrap()), Some(Submission::Accepted(_))));
    req.expected.revision += 1;
    assert_eq!(hello.reserve(&req), Err(remote::EncodeError::Protocol));
    let update = |phase| {
        Response::Task(Update {
            progress: Progress { request_id: 1, snapshot: hello.snapshot.clone(), phase, state_calls: 0, error_class: None },
            result: None,
        })
    };
    assert!(hello.update(ticket, true, update(Phase::Running)).is_none());
    assert!(hello.update(ticket, true, update(Phase::CancelRequested)).is_some());
    assert!(hello.update(ticket, false, update(Phase::Completed)).is_none());
    assert!(hello.update(Ticket { request_id: 2, ..ticket }, false, update(Phase::Running)).is_none());
    let err = |class: &str| serde_json::to_vec(&Response::Error { class: class.into() }).unwrap();
    assert_eq!(decode(409, &err("task_terminal")).unwrap_err(), Fault::Rejected("task_terminal".into()));
    assert_eq!(decode(409, &err("private/path")).unwrap_err(), Fault::Protocol);
    assert_eq!(decode(200, &err("task_terminal")).unwrap_err(), Fault::Protocol);
}

#[test]
fn web_bundle_pins_bytes_and_rejects_broken_assets() {
    let root = std::env::temp_dir().join(format!("stkcraft-bundle-test-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let module = root.join("stkcraft.js");
    let wasm = root.join("stkcraft_bg.wasm");
    let mark = root.join("icon-white.svg");
    assert!(web::Bundle::load(&root).is_err());
    std::fs::write(&module, b" ").unwrap();
    std::fs::write(&wasm, b"invalid").unwrap();
    assert!(web::Bundle::load(&root).is_err());
    std::fs::write(&wasm, b"\0asm\x01\0\0\0").unwrap();
    let bundle = web::Bundle::load(&root).unwrap();
    std::fs::write(&mark, b"untrusted").unwrap();
    assert!(web::Bundle::load(&root).is_err());
    for path in ["/icon-white.svg", "/../server.key", "/stkcraft.js?x"] {
        assert!(bundle.get(path).is_none())
    }
    assert_eq!(bundle.get("/stkcraft_bg.wasm").unwrap().0, "application/wasm");
    std::fs::remove_file(&mark).unwrap();
    std::fs::File::create(&module).unwrap().set_len(2 * 1024 * 1024 + 1).unwrap();
    assert!(web::Bundle::load(&root).is_err());
    assert_eq!(bundle.get("/stkcraft.js").unwrap().1.as_ref(), b" ");
    std::fs::remove_file(&wasm).unwrap();
    std::fs::remove_file(&module).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn websocket_profile_requires_authenticated_protocol_and_bound_origin() {
    let addr = "127.0.0.1:8443".parse().unwrap();
    let base = "GET /api/v1/events HTTP/1.1\r\nHost: 127.0.0.1:8443\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: stkcraft.events.v1\r\n";
    let web = format!("{base}Origin: https://127.0.0.1:8443\r\nSec-Fetch-Site: same-origin\r\n\r\n");
    let native = format!("{base}X-STKCraft-Protocol: 1\r\n\r\n");
    // RFC 6455 section 1.3 handshake test vector.
    let parse = |s: &str, enabled| transport::incoming(s.as_bytes(), addr, enabled);
    assert!(matches!(parse(&web,true),Ok(transport::Incoming::Events(key)) if key=="s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
    assert!(matches!(parse(&native, false), Ok(transport::Incoming::Events(_))));
    assert!(parse(&web, false).is_err());
    assert!(transport::web_request(web.as_bytes(), addr).is_err());
    for s in [
        format!("{base}\r\n"),
        web.replace("same-origin", "cross-site"),
        web.replace("https://127.0.0.1", "https://other"),
        web.replace("Origin: https://127.0.0.1:8443\r\n", ""),
        web.replace("Connection: Upgrade", "Connection: close"),
        web.replace("stkcraft.events.v1", "stkcraft.events.v2"),
        web.replace("Version: 13", "Version: 12"),
        web.replace("GET ", "POST "),
        web.replace("Host: 127", "Host: 128"),
        web.replace("Key: dGhl", "Key: dGVzdA==\r\nSec-WebSocket-Key: dGhl"),
        web.replace("dGhlIHNhbXBsZSBub25jZQ==", "dGVzdA=="),
        web.replace("Upgrade: websocket", "Upgrade: websocket\r\nContent-Length: 1"),
        web.replace("events HTTP", "events?x HTTP"),
        format!("{web}bytes"),
    ] {
        assert!(parse(&s, true).is_err(), "{s:?}");
    }
}
