use super::{cli, cli_mcp_args, mcp_responses, stderr, stdout, temp_path};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn synthetic(rate: bool) -> Vec<u8> {
    // Two discrete CK1 records. There is no sample at tick 6.
    let mut bytes = vec![0u8; 4096];
    bytes[..8].copy_from_slice(b"DAF/CK  ");
    bytes[88..96].copy_from_slice(b"LTL-IEEE");
    let mut words = vec![1., 0., 0., 0.];
    if rate {
        words.extend([0.125, 0., -1.]);
    }
    words.extend([0., 0., 0., 1.]);
    if rate {
        words.extend([0., 1., 0.]);
    }
    words.extend([4., 8., 2.]);
    for (i, n) in [
        (8, 2i32),
        (12, 6),
        (76, 2),
        (80, 2),
        (84, 385 + words.len() as i32),
        (1064, -901),
        (1068, 1),
        (1072, 1),
        (1076, i32::from(rate)),
        (1080, 385),
        (1084, 384 + words.len() as i32),
    ] {
        bytes[i..i + 4].copy_from_slice(&n.to_le_bytes());
    }
    for (i, n) in [(1040, 1f64), (1048, 4.), (1056, 8.)].into_iter().chain(words.into_iter().enumerate().map(|(i, v)| (3072 + 8 * i, v))) {
        bytes[i..i + 8].copy_from_slice(&n.to_le_bytes());
    }
    bytes
}

fn fixture(name: &str, data: &[u8]) -> String {
    let path = temp_path(name);
    std::fs::write(&path, data).unwrap();
    format!("{:x}:{}", Sha256::digest(data), path.display())
}

const CLOCK: &[u8] = b"KPL/SCLK\n\\begindata\nSCLK_DATA_TYPE_9=1\nSCLK01_TIME_SYSTEM_9=1\nSCLK01_N_FIELDS_9=1\nSCLK01_MODULI_9=(100)\nSCLK01_OFFSETS_9=(0)\nSCLK01_OUTPUT_DELIM_9=2\nSCLK_PARTITION_START_9=(0)\nSCLK_PARTITION_END_9=(64)\nSCLK01_COEFFICIENTS_9=(0 1024 0.25)\n\\begintext\n";

fn source(rate: bool) -> (String, String) {
    let clock = CLOCK;
    (fixture("local-secret.bc", &synthetic(rate)), fixture("local-secret.tsc", clock))
}

fn invoke(args: &[&str], req: &[Value]) -> Vec<Value> {
    let mut input = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}).to_string();
    for r in req {
        input.push('\n');
        input.push_str(&r.to_string());
    }
    input.push('\n');
    let out = cli_mcp_args(args, &input);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!stdout(&out).contains("local-secret"));
    mcp_responses(&out)
}

fn call(id: u8, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}})
}

// Two overlapping CK1 segments. The first supplies rates, the higher priority
// second segment has a different attitude and no rates. Tick 6 is interior.
fn overlapping(frame: i32) -> Vec<u8> {
    let mut image = synthetic(true);
    image[1040..1048].copy_from_slice(&2_f64.to_le_bytes());
    let mut word = 385_i32;
    for (desc, av, reference) in [(1048, true, 1i32), (1088, false, frame)] {
        image[desc..desc + 8].copy_from_slice(&4_f64.to_le_bytes());
        image[desc + 8..desc + 16].copy_from_slice(&8_f64.to_le_bytes());
        let mut records = Vec::<f64>::new();
        for _ in 0..3 {
            if av {
                records.extend([1., 0., 0., 0., 0., 0., 0.]);
            } else {
                records.extend([0., 0., 0., 1.]);
            }
        }
        records.extend([4., 6., 8., 3.]);
        let end = word + records.len() as i32 - 1;
        for (i, n) in [-901, reference, 1, i32::from(av), word, end].into_iter().enumerate() {
            let at = desc + 16 + i * 4;
            image[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }
        for n in records {
            let at = (word as usize - 1) * 8;
            image[at..at + 8].copy_from_slice(&n.to_le_bytes());
            word += 1;
        }
    }
    image[84..88].copy_from_slice(&word.to_le_bytes());
    image
}

fn bound_test_snapshot(bytes: Vec<u8>) -> stkcraft_ephem::spice::CkSnapshot<'static> {
    use stkcraft_ephem::spice::{CkBinding, ClockText, Type1Clock};
    let clock = Type1Clock::load(-9, ClockText { bytes: CLOCK, sha256: Sha256::digest(CLOCK).into() }, None).unwrap();
    let binding = CkBinding { instrument: -901, spacecraft_id: -9, frame: 1, ck_sha256: Sha256::digest(&bytes).into() };
    clock.into_ck_snapshot(bytes, binding).unwrap()
}

#[test]
fn rate_selection_does_not_change_later_attitudes() {
    let snapshot = bound_test_snapshot(overlapping(1));
    let cold = snapshot.pointing(6., false).unwrap().unwrap();
    assert_eq!(cold.reference_to_instrument[0][0], -1.);
    let rate = snapshot.pointing(6., true).unwrap().unwrap();
    assert_eq!(rate.reference_to_instrument[0][0], 1.);
    assert_eq!(rate.angular_velocity_rad_s, Some([0.; 3]));
    assert_eq!(snapshot.pointing(6., false).unwrap().unwrap(), cold);
    for frame in [1, 17] {
        let higher = snapshot.pointing_in(5., 1., false, frame).unwrap().unwrap();
        let lower = snapshot.pointing_in(5., 1., true, frame).unwrap().unwrap();
        assert_ne!(higher.reference_to_instrument, lower.reference_to_instrument);
        assert_eq!(snapshot.pointing_in(5., 1., false, frame).unwrap(), Some(higher));
    }
}

#[test]
fn mixed_and_non_inertial_frames_cannot_be_relabelled() {
    let mixed = bound_test_snapshot(overlapping(2));
    assert!(mixed.pointing(6., false).is_err());
    assert!(mixed.pointing_in(6., 0., true, 2).is_err());
    assert!(mixed.pointing_in(6., 0., true, 17).is_err());
    assert!(mixed.pointing(6., true).unwrap().is_some());
    let native = bound_test_snapshot(synthetic(false));
    for output_frame in [0, -1, 22, i32::MAX] {
        assert!(native.pointing_in(6., 0., false, output_frame).is_err());
    }
    for (t, tol) in [(f64::NAN, 0.), (4., -1.), (4., f64::NAN), (4., f64::INFINITY), (f64::MAX, f64::MAX), (65., 100.)] {
        assert!(native.pointing_in(t, tol, false, 1).is_err());
    }
    let right = native.pointing_in(7., 1., false, 1).unwrap().unwrap();
    assert_eq!((right.requested_ticks, right.encoded_ticks, right.et_tdb_s, right.tick_offset), (7., 8., 1026., 1.));
    assert_eq!(right.reference_frame, 1);
    assert!(!right.delta_exceeds_tolerance);
    assert_eq!(native.pointing_in(7., f64::from_bits(1_f64.to_bits() - 1), false, 1).unwrap(), None);
}

#[test]
fn tolerance_uses_the_selected_tick_and_requested_axes() {
    let (ck, clock) = source(true);
    let args = [
        "pointing",
        "--ck",
        &ck,
        "--sclk",
        &clock,
        "--spacecraft",
        "-9",
        "--instrument",
        "-901",
        "--frame",
        "1",
        "--encoded-ticks",
        "5",
        "--tolerance-ticks",
        "1",
        "--output-frame",
        "17",
        "--require-rates",
    ];
    let out = cli(&args);
    assert!(out.status.success(), "{}", stderr(&out));
    let hit: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(hit["encodedTicks"], 5.);
    assert_eq!(hit["matchedTicks"], 4.);
    assert_eq!(hit["tickOffset"], -1.);
    assert_eq!(hit["etTdbSeconds"], 1025.);
    assert_eq!(hit["source"]["frame"], 1);
    assert_eq!(hit["outputFrame"], 17);
    assert!(hit["angularVelocityRadS"].is_array());
    assert_eq!(hit["deltaExceedsTolerance"], false);
    let pin = &hit["source"]["sha256"];
    let mut flags = args[..11].to_vec();
    flags[0] = "--read-only";
    let rows = invoke(
        &flags,
        &[
            call(
                1,
                "kernel.pointing",
                json!({"expectedSourceSha256":pin,"encodedTicks":5.,"toleranceTicks":1.,"outputFrame":17,"requireRates":true}),
            ),
            call(2, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":5.,"toleranceTicks":f64::from_bits(1_f64.to_bits()-1)})),
            call(3, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":5.,"outputFrame":22})),
            call(4, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":5.,"toleranceTicks":-1.})),
        ],
    );
    assert_eq!(rows[1]["result"]["structuredContent"], hit);
    let miss = &rows[2]["result"]["structuredContent"];
    assert_eq!(miss["found"], false);
    for key in ["matchedTicks", "etTdbSeconds", "tickOffset", "deltaExceedsTolerance", "referenceToInstrument", "angularVelocityRadS"] {
        assert_eq!(miss.get(key), Some(&Value::Null));
    }
    for row in &rows[3..] {
        assert!(row["error"].is_object() || row["result"]["isError"] == true);
    }
}

#[test]
fn native_pointing_agrees_across_cli_and_mcp_and_refuses_rebinding() {
    let (ck, clock) = source(false);
    let mut args =
        vec!["pointing", "--ck", &ck, "--sclk", &clock, "--spacecraft", "-9", "--instrument", "-901", "--frame", "1", "--encoded-ticks", "4"];
    let out = cli(&args);
    assert!(out.status.success(), "{}", stderr(&out));
    let hit: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(hit["found"], true);
    assert_eq!(hit["etTdbSeconds"], 1025.);
    assert_eq!(hit["referenceToInstrument"], json!([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]));
    assert_eq!(hit["angularVelocityRadS"], Value::Null);
    assert_eq!(hit["source"]["ckSha256"], &ck[..64]);
    assert_eq!(hit["source"]["sclkSha256"], &clock[..64]);
    assert_eq!(hit["source"]["lskSha256"], Value::Null);
    let pin = &hit["source"]["sha256"];
    assert_eq!(pin.as_str().unwrap().len(), 64);
    args.truncate(11);
    args[0] = "--read-only";
    let list = json!({"id":1,"jsonrpc":"2.0","method":"tools/list","params":{}});
    let rows = invoke(
        &args,
        &[
            list.clone(),
            call(2, "kernel.list", json!({"summary":true})),
            call(3, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":4.})),
            call(4, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":6.})),
            call(5, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":4.,"requireRates":true})),
            call(6, "kernel.pointing", json!({"expectedSourceSha256":"0".repeat(64),"encodedTicks":4.})),
            call(7, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":4.,"path":"untrusted"})),
            call(8, "kernel.pointing", json!({"expectedSourceSha256":pin,"et":4.})),
            call(9, "kernel.pointing", json!({"encodedTicks":4.})),
            call(10, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":65.})),
            call(11, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":8.})),
        ],
    );
    let tools = rows[1]["result"]["tools"].as_array().unwrap();
    let tool = tools.iter().find(|v| v["name"] == "kernel.pointing").unwrap();
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
    let properties = tool["inputSchema"]["properties"].as_object().unwrap();
    assert_eq!(properties.len(), 5);
    assert_eq!(properties["outputFrame"]["type"], "integer");
    assert_eq!(properties["toleranceTicks"]["minimum"], 0.);
    let result = |i: usize| &rows[i]["result"]["structuredContent"];
    assert_eq!(result(2)["pointingSource"], hit["source"]);
    assert_eq!(result(3), &hit);
    for i in [4, 5] {
        assert_eq!(result(i)["found"], false);
        assert!(result(i)["referenceToInstrument"].is_null());
    }
    assert_eq!(result(6)["class"], "stale_analysis");
    for i in [7, 8, 9] {
        assert_eq!(rows[i]["error"]["code"], -32602);
    }
    assert_ne!(rows[10]["result"]["isError"], false);
    assert!(result(10)["found"].is_null());
    assert_eq!(result(11)["referenceToInstrument"], json!([[-1., 0., 0.], [0., -1., 0.], [0., 0., 1.]]));
    let unbound = invoke(&["--read-only"], &[list, call(2, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":4.}))]);
    assert!(!unbound[1]["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "kernel.pointing"));
    assert!(unbound[2].get("error").is_some());
}

#[test]
fn legacy_fixture_cannot_claim_measured_zero_rates() {
    // The old five-integer fixture stores ET and four components only.
    let mut bytes = synthetic(false);
    for (offset, field) in [(12, 5i32), (1072, 3), (1076, 385), (1080, 394)] {
        bytes[offset..offset + 4].copy_from_slice(&field.to_le_bytes());
    }
    for (i, word) in [4f64, 1., 0., 0., 0., 8., 0., 0., 0., 1.].into_iter().enumerate() {
        bytes[3072 + i * 8..3080 + i * 8].copy_from_slice(&word.to_le_bytes());
    }
    let path = temp_path("five-int.bc");
    std::fs::write(&path, &bytes).unwrap();
    let mut engine = stkcraft_engine::Engine::new();
    engine.execute("kernel.load", &json!({"path":path,"expectedKind":"non-spk"})).unwrap();
    for et in [4., 6., 8.] {
        let reply = engine.execute("kernel.orientation", &json!({"instrument":-901,"frame":1,"et":et})).unwrap();
        assert_eq!(reply.get("angularVelocityRadS"), Some(&Value::Null));
        assert_eq!(reply["legacyFixture"], true);
        assert_eq!(reply["certified"], false);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn native_pointing_requires_a_complete_trusted_source() {
    let (ck, clock) = source(true);
    let args = [
        "pointing",
        "--ck",
        &ck,
        "--sclk",
        &clock,
        "--spacecraft",
        "-9",
        "--instrument",
        "-901",
        "--frame",
        "1",
        "--encoded-ticks",
        "4",
        "--require-rates",
    ];
    let out = cli(&args);
    assert!(out.status.success(), "{}", stderr(&out));
    let hit: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(hit["angularVelocityRadS"], json!([0.125, 0., -1.]));
    for (i, value) in [
        (2, format!("{}:{}", "0".repeat(64), &ck[65..])),
        (4, format!("{}:{}", "0".repeat(64), &clock[65..])),
        (6, "-10".into()),
        (8, "-902".into()),
        (10, "2".into()),
        (12, "NaN".into()),
        (2, "no-digest".into()),
    ] {
        let mut invalid = args;
        invalid[i] = &value;
        let out = cli(&invalid);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    let incomplete = cli_mcp_args(&["--sclk", &clock], "");
    assert!(!incomplete.status.success() && incomplete.stdout.is_empty());
}

#[test]
fn pointing_source_is_immutable_and_traced_independently_of_orbit_sources() {
    use std::sync::{Arc, Mutex};
    use stkcraft_ephem::spice::{CkBinding, ClockText, Type1Clock};
    #[derive(Default)]
    struct Capture(Mutex<Vec<(&'static str, Value)>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, name: &'static str, fields: Value) {
            self.0.lock().unwrap().push((name, fields));
        }
    }
    let capture = Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(capture.clone());
    let make = |mut bytes: Vec<u8>, frame| {
        let clock = Type1Clock::load(-9, ClockText { bytes: CLOCK, sha256: Sha256::digest(CLOCK).into() }, None).unwrap();
        let binding = CkBinding { instrument: -901, spacecraft_id: -9, frame, ck_sha256: Sha256::digest(&bytes).into() };
        if frame == 0 {
            bytes[0] ^= 1;
        }
        clock.into_ck_snapshot(bytes, binding)
    };
    let mut engine = stkcraft_engine::Engine::new();
    let before = engine.execute("kernel.list", &json!({"summary":true})).unwrap();
    assert!(!engine.has_pointing_source());
    assert!(make(synthetic(false), 0).is_err());
    let pin = engine.bind_pointing(make(synthetic(false), 1).unwrap()).unwrap();
    assert!(engine.has_pointing_source());
    assert!(engine.bind_pointing(make(synthetic(true), 1).unwrap()).is_err());
    let after = engine.execute("kernel.list", &json!({"summary":true})).unwrap();
    assert_eq!(before["loadedKernelSetSha256"], after["loadedKernelSetSha256"]);
    assert_eq!(after["pointingSource"]["sha256"], pin);
    let ask = |ticks: f64| json!({"encodedTicks":ticks,"expectedSourceSha256":pin});
    assert_eq!(engine.execute("kernel.pointing", &ask(4.)).unwrap()["found"], true);
    for input in [
        ask(-1.),
        ask(65.),
        json!({"expectedSourceSha256":pin,"encodedTicks":4.,"outputFrame":1.5}),
        json!({"expectedSourceSha256":pin,"encodedTicks":4.,"toleranceTicks":null}),
        json!({"expectedSourceSha256":pin,"encodedTicks":4.,"toleranceTicks":-1.}),
        json!({"expectedSourceSha256":"private-invalid-pin","encodedTicks":4.}),
        json!({"expectedSourceSha256":pin,"encodedTicks":4.,"requireRates":"true"}),
    ] {
        assert!(engine.execute("kernel.pointing", &input).is_err());
    }
    drop(_guard);
    let records = capture.0.lock().unwrap();
    for name in
        ["ephem::Type1Clock::into_ck_snapshot", "ephem::CkSnapshot::pointing_in", "engine::Engine::bind_pointing", "engine::cmd_kernel_pointing"]
    {
        for success in [true, false] {
            assert!(
                records.iter().any(|(op, fields)| *op == "function.result"
                    && fields["function"] == name
                    && (fields["error"] == false || fields["error"].is_null()) == success),
                "{name} success={success}"
            );
        }
    }
    assert!(!format!("{records:?}").contains("private-invalid-pin"));
}

#[test]
#[ignore = "requires original STKCRAFT_CASSINI_CK and adjacent naif0012.tls"]
fn cassini_ck_native_pointing_replays_endpoint_neighbors_through_read_only_mcp() {
    use stkcraft_ephem::spice::{CkBinding, ClockText, Type1Clock};
    let dir = std::path::PathBuf::from(std::env::var_os("STKCRAFT_CASSINI_CK").unwrap());
    let load = |name: &str, expected: &str| {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).unwrap();
        let sha: [u8; 32] = Sha256::digest(&bytes).into();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected);
        (bytes, sha, format!("{expected}:{}", path.display()))
    };
    let (ck, ck_sha256, image) = load("12289_12294ra.bc", "8bfca82a7ac6e0827ee27c79a6efd59fbc1a18ae773bf23c613c5fadfb207b82");
    let (sclk, sh, pool) = load("cas00172.tsc", "066c3e7e4af11512a33d64d518c214b4b2637bcfd7f5b7c6077116019d377f0d");
    let (lsk, lh, leaps) = load("../naif0012.tls", "678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b");
    let clock = Type1Clock::load(-82, ClockText { bytes: &sclk, sha256: sh }, Some(ClockText { bytes: &lsk, sha256: lh })).unwrap();
    let native = clock.ck_snapshot(ck, CkBinding { spacecraft_id: -82, instrument: -82000, frame: 1, ck_sha256 }).unwrap();
    let mut args = vec!["--read-only", "--ck", &image, "--sclk", &pool, "--spacecraft", "-82", "--instrument", "-82000", "--frame", "1"];
    assert!(!cli_mcp_args(&args, "").status.success());
    args.extend(["--clock-lsk", &leaps]);
    let list = invoke(&args, &[call(1, "kernel.list", json!({"summary":true}))]);
    let source = &list[1]["result"]["structuredContent"]["pointingSource"];
    assert_eq!(source["clockSystem"], "TDT");
    assert_eq!(source["lskSha256"], &leaps[..64]);
    assert_eq!(source["descriptors"], 2);
    let mut requests = vec![];
    let mut expected = vec![];
    for d in native.descriptors() {
        for t in d.encoded_ticks {
            for tick in [t.next_down(), t, t.next_up()] {
                for av in [false, true] {
                    requests.push(call(
                        requests.len() as u8 + 1,
                        "kernel.pointing",
                        json!({"expectedSourceSha256":source["sha256"],"encodedTicks":tick,"requireRates":av}),
                    ));
                    expected.push((tick, av, native.pointing(tick, av).unwrap()));
                }
            }
        }
    }
    let replies = invoke(&args, &requests);
    assert_eq!((requests.len(), replies.len()), (24, 25));
    let mut hits = 0;
    for ((tick, av, value), reply) in expected.into_iter().zip(&replies[1..]) {
        let output = &reply["result"]["structuredContent"];
        assert_eq!(&output["source"], source);
        assert_eq!(output["encodedTicks"].as_f64().unwrap().to_bits(), tick.to_bits());
        assert_eq!(output["requireRates"], av);
        assert_eq!(output["found"], value.is_some());
        if let Some(found) = value {
            hits += 1;
            assert_eq!(output["etTdbSeconds"].as_f64().unwrap().to_bits(), found.et_tdb_s.to_bits());
            let matrix: [[f64; 3]; 3] = serde_json::from_value(output["referenceToInstrument"].clone()).unwrap();
            assert_eq!(matrix.map(|r| r.map(f64::to_bits)), found.reference_to_instrument.map(|r| r.map(f64::to_bits)));
            let rate: Option<[f64; 3]> = serde_json::from_value(output["angularVelocityRadS"].clone()).unwrap();
            assert_eq!(rate.map(|r| r.map(f64::to_bits)), found.angular_velocity_rad_s.map(|r| r.map(f64::to_bits)));
        } else {
            assert!(output["referenceToInstrument"].is_null() && output["angularVelocityRadS"].is_null());
        }
    }
    assert_eq!(hits, 20);
}
