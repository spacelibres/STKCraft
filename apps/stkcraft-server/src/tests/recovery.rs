//! In-process service routes. No sockets, credentials or fabricated solver output.
#![cfg(not(target_arch = "wasm32"))]
#![allow(clippy::disallowed_methods)] // Native test-only monotonic clock for bounded waits and timings.
use super::*;
use std::time::Duration;
use stkcraft_compute_api::remote::decode;

fn handshake(s: &mut Service<'_>) -> Handshake {
    let (status, bytes) = s.route("GET", "/api/v1/session", &[]);
    let Response::Session(hello) = decode(status, &bytes).unwrap() else { panic!("session") };
    assert!(hello.compatible());
    hello
}

fn accept(s: &mut Service<'_>, body: &[u8]) -> Ticket {
    let (status, bytes) = s.route("POST", "/api/v1/commands", body);
    let Response::Accepted(ticket) = decode(status, &bytes).unwrap() else { panic!("ticket") };
    ticket
}

fn route(t: Ticket) -> String {
    format!("/api/v1/tasks/{}/{}", t.session_id, t.request_id)
}

fn result(s: &mut Service<'_>, t: Ticket) -> Arc<[u8]> {
    let path = route(t);
    let start = Instant::now();
    loop {
        let (status, bytes) = s.route("GET", &path, &[]);
        let Response::Task(update) = decode(status, &bytes).unwrap() else { panic!("task") };
        if !matches!(update.progress.phase, Phase::Running | Phase::CancelRequested) {
            return bytes;
        }
        assert!(start.elapsed() < Duration::from_secs(300));
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn open(tag: &str) -> Engine {
    let path = |key| std::path::PathBuf::from(std::env::var_os(key).unwrap());
    let mut engine = Engine::new();
    let project = if tag == "cio" {
        engine.bind_cio_directory(&path("STKCRAFT_CIO_DIR")).unwrap();
        path("STKCRAFT_ISS_CIO_PROJECT")
    } else {
        path("STKCRAFT_P2AZ_DIR").join(format!("{}.stkcraft", if tag == "plain" { "clip" } else { tag }))
    };
    engine.execute("scenario.load", &json!({"path":project})).unwrap();
    engine
        .execute("eop.load", &json!({"path":path("STKCRAFT_IERS_A"),"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961"}))
        .unwrap();
    engine
}

fn query(tag: &str) -> Value {
    if tag == "plain" {
        json!({"name":"Europe","includeTransitions":true})
    } else {
        json!({"name":if tag=="cio" {"ISS · ILRS"} else {"Europe"},"minimumObjects":2,"anchorId":1,"includeTransitions":true})
    }
}

#[test]
#[ignore = "requires the P2az clip project, pinned NASA ISS OEM and IERS A"]
fn replaced_iss_ticket_rejects_a_delayed_real_completion() {
    let mut engine = open("clip");
    let mut s = Service::new(&mut engine).unwrap();
    let first = message(&s, 1, "timeline.compute", query("clip"));
    let old = accept(&mut s, &first);
    let bytes = result(&mut s, old);
    let original = handshake(&mut s);
    assert!(original.update(old, false, decode(200, &bytes).unwrap()).unwrap().result.is_some());
    let next = message(&s, 2, "timeline.compute", query("plain"));
    let current = accept(&mut s, &next);
    let fresh = handshake(&mut s);
    assert_eq!(fresh.snapshot, original.snapshot);
    assert_eq!(fresh.retained_task, Some(current));
    assert_eq!(s.route("GET", &route(old), &[]).0, 404);
    assert!(fresh.update(old, false, decode(200, &bytes).unwrap()).is_none(), "accepted a replaced ISS result after reconnect");
}

fn verify(s: &mut Service<'_>, task: &remote::Recovery, hello: &Handshake) -> Ticket {
    let (ticket, bytes) = task.verification(hello).unwrap();
    let last = s.last;
    let (status, reply) = s.route("POST", &format!("{}/verify", route(ticket)), &bytes);
    assert_eq!(s.last, last);
    assert!(matches!(decode(status,&reply), Ok(Response::Accepted(t)) if t == ticket));
    ticket
}

#[test]
#[ignore = "requires the P2az Europe ISS project, pinned IERS A and P2bi Europe export"]
fn indexed_iss_job_retains_exact_fields_across_cancel_and_reconnect() {
    use sha2::{Digest, Sha256};
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2BI_DIR").unwrap());
    let expected = std::fs::read(root.join("europe-1.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&expected)), "a969f2a5124f1c764b570c5c8c70a7edd9d0f8cfddbcc7195b637edd9d49b7f1");
    let mut engine = open("europe");
    let mut s = Service::new(&mut engine).unwrap();
    let mut params = query("europe");
    params["minimumDurationNs"] = json!("1");
    params["lastIntervals"] = json!(2);
    let hello = handshake(&mut s);
    let schema = &hello.capabilities.commands.iter().find(|c| c.id == "timeline.compute").unwrap().input_schema;
    for (key, ty) in [
        ("includeTransitions", "boolean"),
        ("firstIntervals", "integer"),
        ("lastIntervals", "integer"),
        ("maximumDurationNs", "string"),
        ("minimumDurationNs", "string"),
    ] {
        assert_eq!(schema["properties"][key]["type"], ty);
    }
    let body = message(&s, 1, "timeline.compute", params.clone());
    let mut cancelled = remote::Recovery::new(&hello, serde_json::from_slice(&body).unwrap()).unwrap();
    let ticket = accept(&mut s, &body);
    let (code, bytes) = s.route("POST", &format!("{}/cancel", route(ticket)), b"{}");
    let fresh = handshake(&mut s);
    let ack = fresh.update(ticket, true, decode(code, &bytes).unwrap()).unwrap();
    assert!(cancelled.observe(&fresh, &ack.progress, None));
    assert_eq!(verify(&mut s, &cancelled, &fresh), ticket);
    let stopped = fresh.update(ticket, false, decode(200, &result(&mut s, ticket)).unwrap()).unwrap();
    assert_eq!(stopped.progress.phase, Phase::Cancelled);
    assert!(stopped.result.is_none() && cancelled.observe(&fresh, &stopped.progress, None));

    let next = message(&s, 2, "timeline.compute", params.clone());
    let mut job = remote::Recovery::new(&handshake(&mut s), serde_json::from_slice(&next).unwrap()).unwrap();
    // Lose the acceptance and reconnect. Verification must not create a third solve.
    assert_eq!(s.route("POST", "/api/v1/commands", &next).0, 202);
    let fresh = handshake(&mut s);
    assert!(cancelled.verification(&fresh).is_none());
    let t = verify(&mut s, &job, &fresh);
    let mut other = params.clone();
    other.as_object_mut().unwrap().remove("lastIntervals");
    other["firstIntervals"] = json!(2);
    params["lastIntervals"] = json!(1);
    for bad in [other, params] {
        let changed = message(&s, 2, "timeline.compute", bad);
        assert_eq!(s.route("POST", &format!("{}/verify", route(t)), &changed).0, 409);
    }
    let lost = result(&mut s, t);
    let fresh = handshake(&mut s);
    assert_eq!(verify(&mut s, &job, &fresh), t);
    let restored = result(&mut s, t);
    assert!(Arc::ptr_eq(&lost, &restored));
    let done = fresh.update(t, false, decode(200, &restored).unwrap()).unwrap();
    assert_eq!(done.progress.phase, Phase::Completed);
    assert!(job.observe(&fresh, &done.progress, None));
    assert!(remote::encode(&done.result.unwrap(), MAX_RESPONSE_BYTES).unwrap() == expected);
    assert_eq!(s.last, 2);
}

#[test]
#[ignore = "requires the P2az Europe ISS project, pinned IERS A and P2bm grouped reply"]
fn grouped_iss_recovery_binds_direction_threshold_and_parent_cut() {
    use sha2::{Digest, Sha256};
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2BM_DIR").unwrap());
    let expected = std::fs::read(root.join("europe-1-0.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&expected)), "08cf8d057717a9424468fa48ce1a4afc4b78a43345a8b5d471cb13dfdc1cb573");
    let mut params = query("europe");
    params["minimumDurationNs"] = json!("1");
    params["lastIntervals"] = json!(2);
    params["keepGapsAtLeastNs"] = json!("5143532409668");
    let job_params = params.clone();
    let mut without = params.clone();
    let threshold = without.as_object_mut().unwrap().remove("keepGapsAtLeastNs").unwrap();
    let mut reversed = without.clone();
    reversed["keepGapsAtMostNs"] = threshold;
    let mut changed = params.clone();
    changed["keepGapsAtLeastNs"] = json!("5143532409669");
    params["lastIntervals"] = json!(1);
    check_iss_retention(job_params, [without, reversed, changed, params], &expected);
}

#[test]
#[ignore = "requires the P2az Europe ISS project, IERS A and P2bp paired reply"]
fn paired_iss_recovery_requires_the_original_order_and_source_set() {
    use sha2::{Digest, Sha256};
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2BP_DIR").unwrap());
    let expected = std::fs::read(root.join("europe-1-2.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&expected)), "21d6c01d267a68ab6d439ca411552935a9b270ebc17dc69dad06cc57858b6509");
    let mut params = query("europe");
    params["leftSource"] = json!(1);
    params["rightSource"] = json!(2);
    params["expectedSourceSetSha256"] = json!("d30e3d7d0deef6f14ac139eba3079c8e69bff3ad6828125314b4b7ec9f9a48fa");
    let mut reversed = params.clone();
    reversed["leftSource"] = json!(2);
    reversed["rightSource"] = json!(1);
    let mut other = params.clone();
    other["rightSource"] = json!(3);
    let mut stale = params.clone();
    stale["expectedSourceSetSha256"] = json!("149a50d4997bd638d70ef8be7e6ef96b0720dfd0a8a50fbaee3f7741c9485dba");
    let mut partial = params.clone();
    partial.as_object_mut().unwrap().remove("expectedSourceSetSha256");
    check_iss_retention(params, [reversed, other, stale, partial], &expected);
}

#[test]
#[ignore = "requires P2az Europe ISS, IERS A and the P2bs fixed offset reply"]
fn fixed_offset_iss_recovery_binds_source_sign_and_pin() {
    use sha2::{Digest, Sha256};
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2BS_DIR").unwrap());
    let expected = std::fs::read(root.join("europe-1-1.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&expected)), "c8bfa6e9223b6c001078956cf57a0b0f9b22698fafaaeb758ce9c7aab9f4d35c");
    let mut params = query("europe");
    params["offsetSource"] = json!(1);
    params["timeOffsetNs"] = json!("-49065124969483");
    params["expectedSourceSetSha256"] = json!("d30e3d7d0deef6f14ac139eba3079c8e69bff3ad6828125314b4b7ec9f9a48fa");
    let mut reversed = params.clone();
    reversed["timeOffsetNs"] = json!("49065124969483");
    let mut other = params.clone();
    other["offsetSource"] = json!(2);
    let mut stale = params.clone();
    stale["expectedSourceSetSha256"] = json!("149a50d4997bd638d70ef8be7e6ef96b0720dfd0a8a50fbaee3f7741c9485dba");
    let mut partial = params.clone();
    partial.as_object_mut().unwrap().remove("timeOffsetNs");
    check_iss_retention(params, [reversed, other, stale, partial], &expected);
}

fn check_iss_retention(params: serde_json::Value, conflicts: [serde_json::Value; 4], expected: &[u8]) {
    let mut engine = open("europe");
    let mut s = Service::new(&mut engine).unwrap();
    let hello = handshake(&mut s);
    let schema = &hello.capabilities.commands.iter().find(|c| c.id == "timeline.compute").unwrap().input_schema;
    for key in ["keepGapsAtLeastNs", "keepGapsAtMostNs"] {
        assert_eq!(schema["properties"][key]["type"], "string");
    }
    for (key, ty) in [
        ("leftSource", "integer"),
        ("rightSource", "integer"),
        ("offsetSource", "integer"),
        ("timeOffsetNs", "string"),
        ("expectedSourceSetSha256", "string"),
    ] {
        assert_eq!(schema["properties"][key]["type"], ty);
    }
    let body = message(&s, 1, "timeline.compute", params.clone());
    let job = remote::Recovery::new(&hello, serde_json::from_slice(&body).unwrap()).unwrap();
    let ticket = accept(&mut s, &body);
    let fresh = handshake(&mut s);
    assert_eq!(verify(&mut s, &job, &fresh), ticket);
    for other in conflicts {
        let bad = message(&s, 1, "timeline.compute", other);
        assert_eq!(s.route("POST", &format!("{}/verify", route(ticket)), &bad).0, 409);
    }
    let first = result(&mut s, ticket);
    let fresh = handshake(&mut s);
    assert_eq!(verify(&mut s, &job, &fresh), ticket);
    let repeated = result(&mut s, ticket);
    assert!(Arc::ptr_eq(&first, &repeated));
    let done = fresh.update(ticket, false, decode(200, &repeated).unwrap()).unwrap();
    assert_eq!(done.progress.phase, Phase::Completed);
    assert!(remote::encode(&done.result.unwrap(), MAX_RESPONSE_BYTES).unwrap() == expected);
    assert_eq!(s.last, 1);

    // The next job replaces the retained ticket. A lost cancellation
    // acknowledgement must not resurrect the previous successful download.
    let next = message(&s, 2, "timeline.compute", job.request().params.clone());
    let mut cancel = remote::Recovery::new(&fresh, serde_json::from_slice(&next).unwrap()).unwrap();
    let t = accept(&mut s, &next);
    let (code, bytes) = s.route("POST", &format!("{}/cancel", route(t)), b"{}");
    let fresh = handshake(&mut s);
    assert!(job.verification(&fresh).is_none());
    assert!(fresh.update(ticket, false, decode(200, &first).unwrap()).is_none());
    let ack = fresh.update(t, true, decode(code, &bytes).unwrap()).unwrap();
    assert!(cancel.observe(&fresh, &ack.progress, None));
    let resumed = handshake(&mut s);
    assert_eq!(verify(&mut s, &cancel, &resumed), t);
    let stopped = resumed.update(t, false, decode(200, &result(&mut s, t)).unwrap()).unwrap();
    assert!(cancel.observe(&resumed, &stopped.progress, None));
    assert_eq!(stopped.progress.phase, Phase::Cancelled);
    assert!(stopped.result.is_none());
    assert_eq!(s.last, 2);
}

#[test]
fn verify_never_resubmits_and_binds_the_request_and_backend() {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({})).unwrap();
    e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let mut service = Service::new(&mut e).unwrap();
    let hello = handshake(&mut service);
    let body = message(&service, 1, "propagate.track", json!({"name":"YARL","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37}));
    let req: Request = serde_json::from_slice(&body).unwrap();
    let recovery = remote::Recovery::new(&hello, req.clone()).unwrap();
    assert!(recovery.verification(&hello).is_none());
    let t = accept(&mut service, &body);
    let path = format!("{}/verify", route(t));
    let mut fresh = handshake(&mut service);
    assert!(remote::Recovery::new(&fresh, req).is_none());
    assert_eq!(verify(&mut service, &recovery, &fresh), t);
    let mut changed = body.clone();
    changed.push(b' ');
    assert_eq!(service.route("POST", &path, &changed).0, 409);
    assert_eq!(service.route("POST", &path, &vec![b' '; MAX_REQUEST_BYTES + 1]).0, 413);
    assert_eq!(service.route("GET", &path, &[]).0, 404);
    fresh.capabilities.backend_id.clear();
    assert!(recovery.verification(&fresh).is_none());
    let mut fresh = handshake(&mut service);
    fresh.snapshot.scenario_revision += 1;
    assert!(recovery.verification(&fresh).is_none());
    let mut fresh = handshake(&mut service);
    fresh.retained_task = None;
    assert!(recovery.verification(&fresh).is_none());
    let next = message(&service, 2, "propagate.track", recovery.request().params.clone());
    assert_eq!(call(&mut service, &next).0, 409);
    let mut fresh = handshake(&mut service);
    assert_eq!(verify(&mut service, &recovery, &fresh), t);
    let bytes = result(&mut service, t);
    let completed = fresh.update(t, false, decode(200, &bytes).unwrap()).unwrap();
    assert_eq!(completed.progress.phase, Phase::Completed);
    let mut guard = recovery.clone();
    assert!(guard.observe(&fresh, &completed.progress, Some(1)));
    assert_eq!(guard.stream_after(), None);
    assert_eq!(guard.terminal_notice(), Some(1));
    assert!(guard.observe(&fresh, &completed.progress, None));
    let mut wrong = completed.progress.clone();
    wrong.state_calls += 1;
    assert!(!guard.observe(&fresh, &wrong, None));
    wrong.error_class = Some("analysis_failed".into());
    assert!(fresh.update(t, false, Response::Task(Update { progress: wrong, result: completed.result })).is_none());
    let next = message(&service, 3, "propagate.track", recovery.request().params.clone());
    let new = accept(&mut service, &next);
    fresh = handshake(&mut service);
    assert_eq!(service.route("POST", &path, &body).0, 404);
    assert!(fresh.update(t, false, decode(200, &bytes).unwrap()).is_none());
    assert!(recovery.verification(&fresh).is_none());
    assert!(fresh.submission(recovery.request(), Response::Accepted(t)).is_none(), "late acceptance replaced a newer ticket");
    assert_eq!(fresh.retained_task, Some(new));
    assert!(fresh.update(new, false, decode(200, &result(&mut service, new)).unwrap()).is_some());
    drop(service);
    let mut restarted = Service::new(&mut e).unwrap();
    let restarted_hello = handshake(&mut restarted);
    assert_ne!(hello.snapshot.session_id, restarted_hello.snapshot.session_id);
    assert!(recovery.verification(&restarted_hello).is_none());
    assert_eq!(restarted.route("POST", &path, &body).0, 404);
    assert_eq!(restarted.last, 0);
}

#[test]
fn recovered_cancellation_rejects_old_progress_and_completions() {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({})).unwrap();
    e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let mut s = Service::new(&mut e).unwrap();
    let body = message(&s, 1, "propagate.track", json!({"name":"YARL","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37}));
    let mut recovery = remote::Recovery::new(&handshake(&mut s), serde_json::from_slice(&body).unwrap()).unwrap();
    let t = accept(&mut s, &body);
    let (status, reply) = s.route("POST", &format!("{}/cancel", route(t)), b"{}");
    let hello = handshake(&mut s);
    let ack = hello.update(t, true, decode(status, &reply).unwrap()).unwrap().progress;
    assert_eq!(ack.phase, Phase::CancelRequested);
    assert!(!recovery.observe(&hello, &ack, Some(2)));
    assert_eq!(recovery.stream_after(), Some(0));
    assert!(recovery.observe(&hello, &ack, None));
    let fresh = handshake(&mut s);
    assert_eq!(verify(&mut s, &recovery, &fresh), t);
    assert!(recovery.stream_after().is_none());
    assert!(!recovery.observe(&fresh, &ack, Some(1)));
    for phase in [Phase::Running, Phase::Completed] {
        let regression = Progress { phase, ..ack.clone() };
        assert!(!recovery.observe(&fresh, &regression, None));
    }
    let stopped = fresh.update(t, false, decode(200, &result(&mut s, t)).unwrap()).unwrap();
    assert!(recovery.observe(&fresh, &stopped.progress, None));
    assert_eq!(stopped.progress.phase, Phase::Cancelled);
    assert!(stopped.result.is_none());
    assert!(!recovery.observe(&fresh, &ack, None));
}

#[test]
#[ignore = "requires P2az projects, P2ay reports, pinned EOP, CIO tables and NASA ISS OEM"]
fn recover_iss_timeline_after_lost_acceptance_and_lost_result_get() {
    use stkcraft_compute_api::events::{Cursor, Event, Subscription};
    for tag in ["clip", "plain", "first", "europe", "cio"] {
        let mut engine = open(tag);
        let mut s = Service::new(&mut engine).unwrap();
        let expected = std::fs::read(std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2AY_DIR").unwrap()).join(format!("{tag}.json"))).unwrap();
        let initial = handshake(&mut s);
        let bytes = message(&s, 1, "timeline.compute", query(tag));
        let mut recovery = remote::Recovery::new(&initial, serde_json::from_slice(&bytes).unwrap()).unwrap();
        let start = Instant::now();
        // Discard the acceptance. A fresh handshake and verification must suffice.
        assert_eq!(s.route("POST", "/api/v1/commands", &bytes).0, 202);
        let fresh = handshake(&mut s);
        let t = verify(&mut s, &recovery, &fresh);
        let wrong = message(&s, 1, "timeline.compute", query(if tag == "plain" { "clip" } else { "plain" }));
        assert_eq!(s.route("POST", &format!("{}/verify", route(t)), &wrong).0, 409);
        let mut sequence = 0;
        let terminal = loop {
            assert!(start.elapsed() < Duration::from_secs(300));
            let sub = Subscription { ticket: t, after: sequence };
            let Some(event) = s.event(sub, true) else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };
            let mut cursor = Cursor::new(&fresh, sub).unwrap();
            let Some(Event::Progress(n)) = cursor.decode(&serde_json::to_vec(&event).unwrap()) else { panic!("missing progress") };
            sequence = n.sequence;
            assert!(recovery.observe(&fresh, &n.progress, Some(sequence)));
            if n.progress.phase == Phase::Completed {
                break n.progress;
            }
            assert_eq!(n.progress.phase, Phase::Running);
            assert_eq!(recovery.stream_after(), Some(sequence));
            std::thread::sleep(Duration::from_millis(10));
        };
        let ready = start.elapsed();
        assert_eq!(recovery.terminal_notice(), Some(sequence));
        if sequence > 64 {
            let missed = Subscription { ticket: t, after: 0 };
            assert!(matches!(s.event(missed, true), Some(Event::ResyncRequired(_))));
        }
        assert!(s.event(Subscription { ticket: t, after: sequence }, true).is_some_and(|e| matches!(e, Event::ResyncRequired(_))));
        let first = result(&mut s, t);
        let then = Instant::now();
        let reconnect = handshake(&mut s);
        assert_eq!(verify(&mut s, &recovery, &reconnect), t);
        let reply = result(&mut s, t);
        assert!(Arc::ptr_eq(&first, &reply));
        let update = reconnect.update(t, false, decode(200, &reply).unwrap()).unwrap();
        assert!(recovery.observe(&reconnect, &update.progress, None));
        assert_eq!(terminal, update.progress);
        let data = remote::encode(&update.result.unwrap(), MAX_RESPONSE_BYTES).unwrap();
        assert!(data == expected);
        let elapsed = then.elapsed();
        println!(
            "RECOVERY {tag} ready_us={} resume_us={} notices={sequence} calls={} retained_bytes={} result_bytes={}",
            ready.as_micros(),
            elapsed.as_micros(),
            terminal.state_calls,
            reply.len(),
            data.len()
        );
        assert_eq!(s.last, 1);
    }
}

// Use the first measured response as the budget. All request IDs in this
// session have the same wire width. No bytes are appended to the result.
fn check_budget(s: &mut Service<'_>, method: &str, params: Value, tag: &str, archive: Option<&[u8]>) {
    use stkcraft_compute_api::events::{Event, Subscription};
    use stkcraft_compute_api::remote::Fault;

    let first = message(s, 1, method, params.clone());
    let t = accept(s, &first);
    let original = result(s, t);
    let Response::Task(update) = decode(200, &original).unwrap() else { panic!("baseline") };
    assert_eq!(update.progress.phase, Phase::Completed);
    let bytes = remote::encode(&update.result.unwrap(), MAX_RESPONSE_BYTES).unwrap();
    if let Some(expected) = archive {
        assert!(bytes == expected);
    }
    let size = original.len();
    s.task_response_limit = size;
    let exact = message(s, 2, method, params.clone());
    let t = accept(s, &exact);
    let fresh = handshake(s);
    let mut sub = Subscription { ticket: t, after: 0 };
    let start = Instant::now();
    let completed = loop {
        assert!(start.elapsed() < Duration::from_secs(300));
        match s.event(sub, true) {
            Some(Event::Progress(n)) => {
                assert_eq!(n.sequence, sub.after + 1);
                if n.progress.phase == Phase::Completed {
                    break n.progress;
                }
                assert_eq!(n.progress.phase, Phase::Running);
                sub.after = n.sequence;
            }
            Some(Event::ResyncRequired(_)) => panic!("exact response lost progress"),
            None => {}
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let exact_reply = result(s, t);
    assert_eq!(exact_reply.len(), size);
    let u = fresh.update(t, false, decode(200, &exact_reply).unwrap()).unwrap();
    assert!(remote::encode(&u.result.unwrap(), MAX_RESPONSE_BYTES).unwrap() == bytes);
    assert_eq!(completed, u.progress);
    assert!(Arc::ptr_eq(&exact_reply, &result(s, t)));

    s.task_response_limit = size - 1;
    for id in [3, 4] {
        let body = message(s, id, method, params.clone());
        let recovery = remote::Recovery::new(&handshake(s), serde_json::from_slice(&body).unwrap()).unwrap();
        let ticket = accept(s, &body);
        let path = route(ticket);
        let mut sub = Subscription { ticket, after: 0 };
        let start = Instant::now();
        let failure = loop {
            assert!(start.elapsed() < Duration::from_secs(300));
            if id == 3 {
                let (status, body) = s.route("GET", &path, &[]);
                if status == 413 {
                    break body;
                }
                let Response::Task(v) = decode(status, &body).unwrap() else { panic!("unexpected response") };
                assert_eq!(v.progress.phase, Phase::Running);
                if let Some(Event::Progress(n)) = s.event(sub, false) {
                    assert_eq!(n.progress, v.progress);
                    sub.after = n.sequence;
                }
            } else {
                match s.event(sub, true) {
                    Some(Event::ResyncRequired(t)) => {
                        assert_eq!(t, ticket);
                        let (status, body) = s.route("GET", &path, &[]);
                        assert_eq!(status, 413);
                        break body;
                    }
                    Some(Event::Progress(n)) => {
                        assert_eq!(n.progress.phase, Phase::Running);
                        sub.after = n.sequence;
                    }
                    None => {}
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(matches!(decode(413, &failure), Err(Fault::Rejected(c)) if c == "response_limit"));
        let fresh = handshake(s);
        assert_eq!(verify(s, &recovery, &fresh), ticket);
        for after in [sub.after, 0] {
            match s.event(Subscription { ticket, after }, false) {
                Some(Event::ResyncRequired(t)) => assert_eq!(t, ticket),
                Some(Event::Progress(n)) => panic!("{tag} replay after 413 exposed {:?}, request {id}", n.progress.phase),
                None => panic!("missing resync"),
            }
        }
        assert_eq!(s.route("POST", &format!("{path}/cancel"), b"{}").0, 409);
        let (status, again) = s.route("GET", &path, &[]);
        assert_eq!(status, 413);
        assert!(Arc::ptr_eq(&failure, &again));
        assert_eq!(s.last, id);
        println!(
            "BUDGET {tag} exact={size} reduced={} first={} status={status} error_bytes={}",
            size - 1,
            if id == 3 { "GET" } else { "event" },
            failure.len()
        );
    }

    // A replacement is an explicit new request. The smaller budget must
    // still allow the real cancellation acknowledgement and terminal reply.
    let next = message(s, 5, method, params);
    let ticket = accept(s, &next);
    let (status, ack) = s.route("POST", &format!("{}/cancel", route(ticket)), b"{}");
    let fresh = handshake(s);
    let stopping = fresh.update(ticket, true, decode(status, &ack).unwrap()).unwrap();
    assert_eq!(stopping.progress.phase, Phase::CancelRequested);
    let terminal = result(s, ticket);
    let cancelled = fresh.update(ticket, false, decode(200, &terminal).unwrap()).unwrap();
    assert_eq!(cancelled.progress.phase, Phase::Cancelled);
    assert!(cancelled.result.is_none());
    let Some(Event::Progress(n)) = s.event(Subscription { ticket, after: 0 }, false) else { panic!("missing cancellation") };
    assert_eq!(n.progress, stopping.progress);
    let Some(Event::Progress(n)) = s.event(Subscription { ticket, after: n.sequence }, false) else { panic!("missing terminal") };
    assert_eq!(n.progress, cancelled.progress);
}

#[test]
fn task_response_limit_preserves_only_deliverable_events() {
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({})).unwrap();
    engine.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    let mut service = Service::new(&mut engine).unwrap();
    check_budget(
        &mut service,
        "propagate.track",
        json!({"name":"YARL","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37}),
        "YARL",
        None,
    );
}

#[test]
#[ignore = "requires P2az projects, P2ay reports, pinned EOP, CIO tables and NASA ISS OEM"]
fn iss_task_response_limit_matches_archives_and_recovers_the_same_error() {
    for tag in ["clip", "plain", "first", "europe", "cio"] {
        let mut engine = open(tag);
        let mut s = Service::new(&mut engine).unwrap();
        let expected = std::fs::read(std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2AY_DIR").unwrap()).join(format!("{tag}.json"))).unwrap();
        check_budget(&mut s, "timeline.compute", query(tag), tag, Some(&expected));
    }
}
