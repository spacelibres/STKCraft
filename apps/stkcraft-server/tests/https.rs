//! Real mission data and a disposable test PKI supplied by the host.
//! These files never belong in the repository.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::SocketAddr,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
use stkcraft_compute_https::*;

struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn request(client: &HttpsClient, id: u64, method: &str, params: Value) -> Request {
    Request { protocol_version: PROTOCOL_VERSION, request_id: id, expected: client.snapshot(), method: method.into(), params }
}
fn finish(c: &mut HttpsClient, key: &mut Ticket) -> Update {
    for _ in 0..1200 {
        let u = c.poll(key).unwrap();
        if !matches!(u.progress.phase, Phase::Running | Phase::CancelRequested) {
            return u;
        }
        assert!(u.result.is_none());
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("analysis timeout");
}

fn tls_connection(
    addr: SocketAddr,
    dir: &std::path::Path,
    authenticated: bool,
) -> rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream> {
    use rustls::{
        ClientConfig, ClientConnection, RootCertStore, StreamOwned,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    };
    let cert = |name| CertificateDer::from_pem_slice(&fs::read(dir.join(name)).unwrap()).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(cert("ca.pem")).unwrap();
    let builder = ClientConfig::builder_with_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(roots);
    let config = if authenticated {
        builder
            .with_client_auth_cert(vec![cert("client.pem")], PrivateKeyDer::from_pem_slice(&fs::read(dir.join("client.key")).unwrap()).unwrap())
            .unwrap()
    } else {
        builder.with_no_client_auth()
    };
    let conn = ClientConnection::new(config.into(), addr.ip().into()).unwrap();
    let stream = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(4)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
    stream.set_write_timeout(Some(Duration::from_secs(4))).unwrap();
    StreamOwned::new(conn, stream)
}

// Independent horizon test using the support function of the WGS 84 ellipsoid.
// Parameters: https://earth-info.nga.mil/?action=wgs84&dir=wgs84
// For a geodetic unit normal n, the tangent plane has n dot r = ||diag(a,a,b)n||.
// The offset from the surface is the site ellipsoid height. No engine event
// code, geodetic conversion routine or AER helper is called for this predicate.
fn check_site_horizons(c: &mut HttpsClient, track: &Value, timeline: &Value, eop: &str) {
    let mut samples = 0;
    let mut edges = 0;

    assert_eq!(track["stateContext"]["frame"], "ecef");
    for (site, lat, lon, h) in
        [("YARL", -29.0464_f64, 115.3467_f64, 0.244), ("GRZL", 47.0671, 15.4933, 0.5394), ("GODL", 39.0206, -76.8277, 0.019184)]
    {
        let row = timeline["tracks"].as_array().unwrap().iter().find(|r| r["from"] == site).unwrap();
        let windows = row["windows"].as_array().unwrap();
        assert_eq!(row["to"], "ISS");
        assert_eq!(row["stateContext"]["access"]["constraints"], json!(["los"]));
        let a = 6378.137;
        let b = a * (1.0 - 1.0 / 298.257223563);
        let (sp, cp) = lat.to_radians().sin_cos();
        let (sl, cl) = lon.to_radians().sin_cos();
        let plane = (a * cp).hypot(b * sp) + h;
        let clearance = |x: f64, y: f64, z: f64| cp * (cl * x + sl * y) + sp * z - plane;
        for p in track["points"].as_array().unwrap() {
            let t = p["minutes"].as_f64().unwrap();
            let predicted = windows.iter().any(|w| w["startMinutes"].as_f64().unwrap() <= t && t <= w["endMinutes"].as_f64().unwrap());
            let [x, y, z]: [f64; 3] = serde_json::from_value(p["positionKm"].clone()).unwrap();
            assert_eq!(predicted, clearance(x, y, z) >= 0.0, "{site} at {t} TAI minutes");
            samples += 1;
        }
        let events = row["stateContext"]["access"]["events"].as_array().unwrap();
        assert_eq!(events.len(), windows.len());
        for (window, event) in windows.iter().zip(events) {
            for (kind, field) in [("start", "startMinutes"), ("stop", "endMinutes")] {
                let interval = &event[kind];
                let lo = interval["lowerMinutes"].as_f64().unwrap();
                let hi = interval["upperMinutes"].as_f64().unwrap();
                assert!(lo < hi && (hi - lo) * 60.0 <= row["toleranceSeconds"].as_f64().unwrap());
                assert!((lo..=hi).contains(&window[field].as_f64().unwrap()));
                for (t, expected_visible) in [(lo, kind == "stop"), (hi, kind == "start")] {
                    let req = Request {
                        protocol_version: PROTOCOL_VERSION,
                        request_id: c.session().last_request_id + 1,
                        expected: c.snapshot(),
                        method: "object.state".into(),
                        params: json!({"name":"ISS","minutes":t,"frame":"ecef"}),
                    };
                    let Submission::Complete(reply) = c.submit(req).unwrap() else { panic!("queued state") };
                    let p = &reply.result;
                    assert_eq!(p["unit"], "km");
                    assert_eq!(p["minutes"], t);
                    assert_eq!(p["stateContext"]["frame"], "ecef");
                    assert_eq!(p["stateContext"]["dailyEop"]["sha256"], eop);
                    let signed = clearance(p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap(), p["z"].as_f64().unwrap());
                    assert_eq!(signed >= 0., expected_visible, "{site} {kind} at {t}");
                    edges += 1;
                }
            }
        }
    }
    assert_eq!(samples, 1083);
    assert_eq!(edges, 72);
}

// A clean lease end is independent of solver completion. Slow runs can
// span multiple leases. Resume only after the last checked sequence.
fn expect_completion(c: &HttpsClient, key: Ticket, first: &events::Notice) -> u64 {
    let mut seq = first.sequence;
    let mut phase = first.progress.phase;
    for lease in 0..12 {
        if phase != Phase::Running {
            break;
        }
        let mut resumed = c.subscribe(key, seq).unwrap();
        for _ in 0..300 {
            let Some(event) = resumed.recv().unwrap() else {
                eprintln!("WSS lease {} ended at sequence {seq}", lease + 1);
                break;
            };
            let events::Event::Progress(n) = event else { panic!("unexpected gap") };
            assert_eq!(n.sequence, seq + 1);
            assert_eq!(n.data_snapshot_id, first.data_snapshot_id);
            assert_eq!(n.progress.snapshot, c.snapshot());
            seq = n.sequence;
            phase = n.progress.phase;
            if phase != Phase::Running {
                break;
            }
        }
    }
    assert_eq!(phase, Phase::Completed);
    seq
}

fn test_host(dir: &std::path::Path, project: &str, table: &str, cio: Option<&std::path::Path>) -> (Host, SocketAddr) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_stkcraft-server"));
    if let Some(dir) = cio {
        command.arg("--iers-cio-dir").arg(dir);
    }
    let mut host = Host(
        command
            .args(["--project", project, "--eop-file", table])
            .arg("--cert")
            .arg(dir.join("server.pem"))
            .arg("--key")
            .arg(dir.join("server.key"))
            .arg("--client-ca")
            .arg(dir.join("ca.pem"))
            .arg("--client-cert")
            .arg(dir.join("client.pem"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(host.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let addr: SocketAddr = line.trim().strip_prefix("https://").unwrap().parse().unwrap();
    assert!(addr.ip().is_loopback());
    (host, addr)
}

#[test]
#[ignore = "requires disposable STKCRAFT_TEST_TLS_DIR, CIO project and tables, IERS A and P2bm archive"]
fn grouped_cio_replays_over_https_and_wss() {
    let params = json!({"name":"ISS · ILRS","anchorId":1,"minimumObjects":2,"includeTransitions":true,
        "minimumDurationNs":"600000000000","lastIntervals":6,"keepGapsAtLeastNs":"5143532409668"});
    let mut conflict = params.clone();
    conflict["keepGapsAtLeastNs"] = json!("5143532409669");
    replay_cio(params, conflict, "STKCRAFT_P2BM_DIR", "cio-2-0.json", "48c11ffb7aa05d275635fcc9599aee6077fb09b8435f1b9eb197217f454529b2");
}

#[test]
#[ignore = "requires disposable STKCRAFT_TEST_TLS_DIR, CIO project and tables, IERS A and P2bp archive"]
fn paired_cio_replays_over_https_and_wss() {
    let params = json!({"name":"ISS · ILRS","anchorId":1,"minimumObjects":2,"includeTransitions":true,
        "leftSource":1,"rightSource":2,"expectedSourceSetSha256":"149a50d4997bd638d70ef8be7e6ef96b0720dfd0a8a50fbaee3f7741c9485dba"});
    let mut conflict = params.clone();
    conflict["leftSource"] = json!(2);
    conflict["rightSource"] = json!(1);
    replay_cio(params, conflict, "STKCRAFT_P2BP_DIR", "cio-1-2.json", "5d00292b24adcf7f5d947ad0cec2cabcbfd3ecdfdd6f8818d87b681a260fde64");
}

fn fixed_offset_params() -> Value {
    json!({"name":"ISS · ILRS","anchorId":1,"minimumObjects":2,"includeTransitions":true,
        "offsetSource":1,"timeOffsetNs":"-8431849060060","expectedSourceSetSha256":"149a50d4997bd638d70ef8be7e6ef96b0720dfd0a8a50fbaee3f7741c9485dba"})
}

#[test]
#[ignore = "requires TLS, the pinned ISS CIO project, IERS A and CIO data"]
fn fixed_offset_cancelled_job_stays_cancelled_after_reconnect() {
    let path = |k| PathBuf::from(std::env::var_os(k).unwrap());
    let dir = path("STKCRAFT_TEST_TLS_DIR");
    let project = std::env::var("STKCRAFT_ISS_CIO_PROJECT").unwrap();
    let table = std::env::var("STKCRAFT_IERS_A").unwrap();
    let original = fs::read(&project).unwrap();
    let (_host, addr) = test_host(&dir, &project, &table, Some(&path("STKCRAFT_CIO_DIR")));
    let pem = |name| fs::read(dir.join(name)).unwrap();
    let connect = || HttpsClient::connect(addr, &pem("ca.pem"), &pem("client.pem"), &pem("client.key")).unwrap();
    let mut client = connect();
    let command = request(&client, 1, "timeline.compute", fixed_offset_params());
    let job = stkcraft_compute_api::remote::Recovery::new(client.session(), command.clone()).unwrap();
    let Submission::Accepted(mut ticket) = client.submit(command).unwrap() else { panic!("expected timeline task") };
    assert_eq!(client.cancel(&mut ticket).unwrap().phase, Phase::CancelRequested);
    drop(client);
    let mut client = connect();
    let mut retained = client.verify_retained(&job).unwrap();
    assert_eq!(retained, ticket);
    let terminal = finish(&mut client, &mut retained);
    assert_eq!(terminal.progress.phase, Phase::Cancelled);
    assert!(terminal.result.is_none());
    assert_eq!(fs::read(project).unwrap(), original);
}

#[test]
#[ignore = "requires TLS, the pinned ISS CIO project, IERS A, CIO data and P2bs reply"]
fn fixed_offset_cio_replays_over_https_and_wss() {
    let params = fixed_offset_params();
    let mut conflict = params.clone();
    conflict["timeOffsetNs"] = json!("8431849060060");
    replay_cio(params, conflict, "STKCRAFT_P2BS_DIR", "cio-1-1.json", "6f5dea4df98c2ec5fdc8dd4b70fd7d41419b82de4129dcf06df0eed652b38fb2");
}

#[test]
#[ignore = "requires test TLS, P2az Europe ISS, IERS A, P2ay and STKCRAFT_WEB_CHECK"]
fn web_workspace_reads_exact_scene_states_before_and_after_the_timeline() {
    use sha2::{Digest, Sha256};
    let path = |k| PathBuf::from(std::env::var_os(k).unwrap());
    let dir = path("STKCRAFT_TEST_TLS_DIR");
    let project = path("STKCRAFT_P2AZ_DIR").join("europe.stkcraft");
    let original = fs::read(&project).unwrap();
    let capture = fs::read(path("STKCRAFT_WEB_CHECK").join("europe.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&capture)), "ba3d896b3516aafb0b7f76d6e1948a3c39a521b43ff1b6430da2b153379a7a60");
    let expected: Value = serde_json::from_slice(&capture).unwrap();
    let (_host, addr) = test_host(&dir, project.to_str().unwrap(), path("STKCRAFT_IERS_A").to_str().unwrap(), None);
    let pem = |name| fs::read(dir.join(name)).unwrap();
    let connect = || HttpsClient::connect(addr, &pem("ca.pem"), &pem("client.pem"), &pem("client.key")).unwrap();
    let mut client = connect();
    let snapshot = client.session().snapshot.clone();
    for (method, key) in [("scenario.info", "scene"), ("timeline.list", "views"), ("object.list", "objects")] {
        let req = request(&client, client.session().last_request_id + 1, method, json!({}));
        let Submission::Complete(reply) = client.submit(req).unwrap() else { panic!("synchronous command expected") };
        assert_eq!(reply.snapshot, snapshot);
        let mut projected = expected[key].clone();
        stkcraft_engine::compute::project_sources(&mut projected);
        assert!(reply.result == projected, "{method}");
    }
    for index in [0, 3, 1] {
        if index == 3 {
            let req = request(&client, client.session().last_request_id + 1, "timeline.compute", expected["params"].clone());
            let Submission::Accepted(mut ticket) = client.submit(req).unwrap() else { panic!("analysis ticket expected") };
            let result = finish(&mut client, &mut ticket).result.unwrap();
            let raw = fs::read(path("STKCRAFT_P2AY_DIR").join("europe.json")).unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(&raw)), expected["parent"]);
            assert!(serde_json::to_vec(&result).unwrap() == raw);
        }
        client = connect();
        assert_eq!(client.session().snapshot, snapshot);
        for state in expected["frames"][index]["states"].as_array().unwrap() {
            let params = json!({"name":state["name"],"frame":"bodyfixed","minutes":state["minutes"]});
            let req = request(&client, client.session().last_request_id + 1, "object.state", params);
            let Submission::Complete(reply) = client.submit(req).unwrap() else { panic!("state response expected") };
            assert_eq!(reply.snapshot, snapshot);
            assert!(reply.result == *state);
        }
    }
    assert!(fs::read(project).unwrap() == original);
}

fn replay_cio(params: serde_json::Value, conflict: serde_json::Value, archive: &str, file: &str, pin: &str) {
    use sha2::{Digest, Sha256};
    let path = |k| PathBuf::from(std::env::var_os(k).unwrap());
    let dir = path("STKCRAFT_TEST_TLS_DIR");
    let project = std::env::var("STKCRAFT_ISS_CIO_PROJECT").unwrap();
    let table = std::env::var("STKCRAFT_IERS_A").unwrap();
    let expected = fs::read(path(archive).join(file)).unwrap();
    let digest = format!("{:x}", Sha256::digest(&expected));
    assert_eq!(digest, pin);
    let original = fs::read(&project).unwrap();
    let (_host, addr) = test_host(&dir, &project, &table, Some(&path("STKCRAFT_CIO_DIR")));
    let pem = |name| fs::read(dir.join(name)).unwrap();
    let connect = || HttpsClient::connect(addr, &pem("ca.pem"), &pem("client.pem"), &pem("client.key")).unwrap();
    let mut c = connect();
    let req = request(&c, 1, "timeline.compute", params);
    let job = stkcraft_compute_api::remote::Recovery::new(c.session(), req.clone()).unwrap();
    let Submission::Accepted(first) = c.submit(req.clone()).unwrap() else { panic!("timeline task expected") };
    let mut stream = c.subscribe(first, 0).unwrap();
    let events::Event::Progress(start) = stream.recv().unwrap().unwrap() else { panic!("missing progress") };
    assert_eq!(start.sequence, 1);
    drop(stream);
    drop(c);
    let mut c = connect();
    let mut key = c.verify_retained(&job).unwrap();
    assert_eq!(first, key);
    let mut changed = req.clone();
    changed.params = conflict;
    assert!(matches!(c.submit(changed),Err(Error::Remote(s)) if s=="request_conflict"));
    assert!(matches!(c.submit(req),Ok(Submission::Accepted(t)) if t==key));
    let seq = expect_completion(&c, key, &start);
    let result = finish(&mut c, &mut key).result.unwrap();
    assert!(serde_json::to_vec(&result).unwrap() == expected);
    let mut fresh = connect();
    assert_eq!(fresh.verify_retained(&job).unwrap(), key);
    assert_eq!(fresh.poll(&mut key).unwrap().result, Some(result));
    assert_eq!(fs::read(project).unwrap(), original);
    eprintln!("CIO {file} WSS events={seq} HTTPS bytes={} sha256={digest}", expected.len());
}

#[test]
#[ignore = "requires STKCRAFT_TEST_TLS_DIR, STKCRAFT_ISS_PROJECT and the pinned STKCRAFT_IERS_A"]
fn https_reconnects_to_iss_analysis_and_cancels() {
    let dir = PathBuf::from(std::env::var_os("STKCRAFT_TEST_TLS_DIR").unwrap());
    let project = std::env::var("STKCRAFT_ISS_PROJECT").unwrap();
    let table = std::env::var("STKCRAFT_IERS_A").unwrap();
    let original = fs::read(&project).unwrap();
    let mut engine = stkcraft_engine::Engine::new();
    engine.execute("scenario.load", &json!({"path":project})).unwrap();
    let eop = "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961";
    assert_eq!(engine.require_scenario().unwrap().daily_eop().unwrap().0.sha256, eop);
    engine.execute("eop.load", &json!({"path":table,"sha256":eop})).unwrap();
    let params = json!({"name":"ISS · ILRS","anchorId":1,"minimumObjects":2});
    let reference = engine.execute("timeline.compute", &params).unwrap();
    let cio = std::env::var_os("STKCRAFT_CIO_DIR");
    if let Some(dir) = &cio {
        engine.bind_cio_directory(std::path::Path::new(dir)).unwrap();
    }
    let open = || test_host(&dir, &project, &table, cio.as_deref().map(std::path::Path::new));
    let (host, addr) = open();
    let connect = |endpoint, root: &str, who: &str, key: &str| {
        HttpsClient::connect(endpoint, &fs::read(dir.join(root)).unwrap(), &fs::read(dir.join(who)).unwrap(), &fs::read(dir.join(key)).unwrap())
    };
    let authorized = |endpoint| connect(endpoint, "ca.pem", "client.pem", "client.key").unwrap();
    assert!(connect(addr, "ca.pem", "other.pem", "other.key").is_err());
    assert!(connect(addr, "other.pem", "client.pem", "client.key").is_err());
    assert!(connect(addr, "ca.pem", "client.pem", "other.key").is_err());
    let mut anonymous = tls_connection(addr, &dir, false);
    let auth = anonymous
        .write_all(b"GET /api/v1/session HTTP/1.1\r\nHost: localhost\r\nX-STKCraft-Protocol: 1\r\n\r\n")
        .and_then(|()| anonymous.flush())
        .and_then(|()| anonymous.read(&mut [0u8; 1]));
    assert!(auth.is_err() || matches!(auth, Ok(0)));
    let mut c = authorized(addr);
    // The snapshot digest covers the model, file hash, policy and loaded flag.
    // Check the original file identity separately from the combined identity.
    let context = &reference["tracks"][0]["stateContext"];
    assert_eq!(context["dailyEop"]["sha256"], eop);
    assert_eq!(context["dailyEop"]["polarPredicted"], true);
    assert_eq!(context["dailyEop"]["ut1Predicted"], true);
    assert_eq!(c.snapshot().eop_sha256.as_deref(), Some("93296b3d539037b0306dd0087d0d9ad722d1c06a364f9a9bec7dd286b80c5deb"));
    assert_eq!(context["eopSha256"], json!(c.snapshot().eop_sha256));
    assert!(c.supports_events());
    let cap = c.capabilities();
    assert_eq!(cap.backend_id, "stkcraft-server");
    assert!(cap.read_only && !cap.persistent_tasks);
    assert_eq!(cap.commands.iter().filter(|v| v.task).count(), 4);
    assert!(!cap.commands.iter().any(|v| v.id == "scenario.save"));
    let denied = request(&c, 1, "scenario.save", json!({"path":project}));
    assert!(matches!(c.submit(denied),Err(Error::Remote(s)) if s=="command_forbidden"));
    let c = authorized(addr);
    let req = request(&c, 1, "timeline.compute", params.clone());
    let recovery = stkcraft_compute_api::remote::Recovery::new(c.session(), req.clone()).unwrap();
    assert!(matches!(c.verify_retained(&recovery), Err(Error::Protocol)));

    // Abandon the transport after submitting. No response bytes are decoded.
    let raw = serde_json::to_vec(&req).unwrap();
    let mut stream = tls_connection(addr, &dir, true);
    write!(
        stream,
        "POST /api/v1/commands HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nX-STKCraft-Protocol: 1\r\nContent-Length: {}\r\n\r\n",
        raw.len()
    )
    .unwrap();
    stream.write_all(&raw).unwrap();
    stream.flush().unwrap();
    stream.conn.send_close_notify();
    stream.flush().unwrap();
    drop(stream);
    drop(c);
    let mut recovered = None;
    for _ in 0..60 {
        if let Ok(client) = connect(addr, "ca.pem", "client.pem", "client.key")
            && client.session().retained_task.is_some()
        {
            recovered = Some(client);
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut c = recovered.expect("lost reply must not destroy the task");
    let mut key = c.verify_retained(&recovery).unwrap();
    assert_eq!(c.session().retained_task, Some(key));
    assert_eq!(key.request_id, 1);
    let info = request(&c, 2, "object.list", json!({}));
    let Submission::Complete(reply) = c.submit(info).unwrap() else { panic!("query was queued") };
    let oem = &reply.result["objects"][0]["oem"];
    assert!(oem.get("file").is_none());
    assert_eq!(oem["sha256"], "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad");
    let busy = request(&c, 3, "timeline.compute", params.clone());
    assert!(matches!(c.submit(busy),Err(Error::Remote(s)) if s=="analysis_busy"));
    assert!(matches!(c.submit(req.clone()),Ok(Submission::Accepted(t)) if t==key));
    let mut conflict = req.clone();
    conflict.params["minimumObjects"] = json!(3);
    assert!(matches!(c.submit(conflict),Err(Error::Remote(s)) if s=="request_conflict"));
    // Observe the real solver, drop the transport and request only the suffix.
    let mut subscription = c.subscribe(key, 0).unwrap();
    let events::Event::Progress(first) = subscription.recv().unwrap().unwrap() else { panic!("event expected") };
    assert_eq!(first.sequence, 1);
    assert_eq!(first.progress.snapshot, c.snapshot());
    drop(subscription);
    let watcher = authorized(addr);
    let mut replay = watcher.subscribe(key, 0).unwrap();
    let events::Event::Progress(copy) = replay.recv().unwrap().unwrap() else { panic!("history expected") };
    assert_eq!(first.progress, copy.progress);
    drop(replay);
    let seq = expect_completion(&watcher, key, &first);
    let mut future = watcher.subscribe(key, MAX_REMOTE_ID).unwrap();
    assert!(matches!(future.recv().unwrap(),Some(events::Event::ResyncRequired(t)) if t==key));
    assert!(future.recv().unwrap().is_none());
    assert!(watcher.subscribe(key, u64::MAX).is_err());
    eprintln!("observed {seq} event(s) before HTTPS result retrieval");
    let terminal = finish(&mut c, &mut key);
    assert_eq!(terminal.progress.phase, Phase::Completed);
    assert_eq!(terminal.result.as_ref(), Some(&reference));
    let mut c = authorized(addr);
    assert_eq!(c.session().last_request_id, 3);
    assert_eq!(c.poll(&mut key).unwrap().result.as_ref(), Some(&reference));
    assert!(matches!(c.cancel(&mut key),Err(Error::Remote(s)) if s=="task_terminal"));
    let again = request(&c, 4, "timeline.compute", params);
    let Submission::Accepted(mut next) = c.submit(again).unwrap() else { panic!("not submitted") };
    assert!(matches!(c.verify_retained(&recovery), Err(Error::Protocol)));
    assert!(matches!(c.poll(&mut key), Err(Error::Protocol)));
    assert_eq!(c.cancel(&mut next).unwrap().phase, Phase::CancelRequested);
    let mut cancelled_stream = c.subscribe(next, 0).unwrap();
    let events::Event::Progress(ack) = cancelled_stream.recv().unwrap().unwrap() else { panic!("cancel acknowledgement") };
    assert_eq!(ack.progress.phase, Phase::CancelRequested);
    let events::Event::Progress(stopped) = cancelled_stream.recv().unwrap().unwrap() else { panic!("cancel completion") };
    assert_eq!(stopped.progress.phase, Phase::Cancelled);
    let mut replaced = watcher.subscribe(key, seq).unwrap();
    assert!(matches!(replaced.recv().unwrap(),Some(events::Event::ResyncRequired(t)) if t==key));
    let cancelled = finish(&mut c, &mut next);
    assert_eq!(cancelled.progress.phase, Phase::Cancelled);
    assert!(cancelled.result.is_none());
    let track = request(&c, 5, "propagate.track", json!({"name":"ISS","frame":"ecef","sampleSeconds":240}));
    let Submission::Accepted(mut ticket) = c.submit(track).unwrap() else { panic!("track submission") };
    let track = finish(&mut c, &mut ticket).result.unwrap();
    check_site_horizons(&mut c, &track, &reference, eop);
    drop(host);
    let (_new_host, addr) = open();
    let mut fresh = authorized(addr);
    assert_ne!(fresh.snapshot().session_id, key.session_id);
    assert!(matches!(fresh.poll(&mut key), Err(Error::Protocol)));
    assert!(matches!(fresh.submit(req), Err(Error::Protocol)));
    assert_eq!(fresh.session().last_request_id, 0);
    let mode = if cio.is_some() { "compare" } else { "mission" };
    let args = json!({"minutes":0.0,"rotation":mode});
    let expected = engine.execute("eop.at", &args).unwrap();
    let cmd = request(&fresh, 1, "eop.at", args);
    let Submission::Complete(reply) = fresh.submit(cmd).unwrap() else { panic!("queued orientation") };
    assert_eq!(reply.result, expected);
    assert_eq!(reply.result["earthFixed"]["comparisonAvailable"], cio.is_some());
    assert!(!reply.result.to_string().contains(&project));
    assert_eq!(fs::read(project).unwrap(), original);
}
