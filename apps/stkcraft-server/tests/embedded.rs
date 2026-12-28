//! Exercise only the consumable Cargo interface, with independent host sessions.
#![allow(clippy::unwrap_used)]
use serde_json::json;
use stkcraft_compute_api::{PROTOCOL_VERSION, Request, Response, remote};
use stkcraft_engine::Engine;
use stkcraft_server::Service;

#[test]
fn embedded_hosts_cannot_reuse_snapshots_or_request_mutation() {
    let mut first = Engine::new();
    let mut second = Engine::new();
    let mut a = Service::new(&mut first).unwrap();
    let mut b = Service::new(&mut second).unwrap();
    let (status, bytes) = a.route("GET", "/api/v1/session", &[]);
    assert!(matches!(remote::decode(status, &bytes), Ok(Response::Session(h)) if h.compatible()));
    let mut req = Request {
        protocol_version: PROTOCOL_VERSION,
        request_id: 1,
        expected: a.snapshot(),
        method: "kernel.list".into(),
        params: json!({"summary":true}),
    };
    let body = serde_json::to_vec(&req).unwrap();
    assert_eq!(a.route("POST", "/api/v1/commands", &body).0, 200);
    assert_eq!(b.route("POST", "/api/v1/commands", &body).0, 409);
    req.expected = b.snapshot();
    req.method = "scenario.new".into();
    let body = serde_json::to_vec(&req).unwrap();
    assert_eq!(b.route("POST", "/api/v1/commands", &body).0, 403);
    assert!(!b.snapshot().has_scenario);
}
