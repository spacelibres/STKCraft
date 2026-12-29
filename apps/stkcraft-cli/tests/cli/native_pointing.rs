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
fn replay_rejects_mismatched_results_and_never_relaxes_time_limits() {
    let mut engine = stkcraft_engine::Engine::new();
    let pin = engine.bind_pointing(bound_test_snapshot(synthetic(true))).unwrap();
    for tick in [4., 6.] {
        let args = json!({"expectedSourceSha256":pin,"encodedTicks":tick});
        let original = engine.execute("kernel.pointing", &args).unwrap();
        let mut replay = original["replayParams"].clone();
        replay["expectedResultSha256"] = json!("0".repeat(64));
        assert!(matches!(engine.execute("kernel.pointing", &replay), Err(stkcraft_engine::EngineError::StaleAnalysis)));
        for invalid in [json!(null), json!(1), json!(""), json!("z".repeat(64))] {
            replay["expectedResultSha256"] = invalid;
            assert!(engine.execute("kernel.pointing", &replay).is_err());
        }
        let mut changed = original["replayParams"].clone();
        changed["toleranceTicks"] = json!(0.25);
        assert!(matches!(engine.execute("kernel.pointing", &changed), Err(stkcraft_engine::EngineError::StaleAnalysis)));
    }
    let et = json!({"expectedSourceSha256":pin,"requestEtTdbSeconds":1025.});
    let mut replay = engine.execute("kernel.pointing", &et).unwrap()["replayParams"].clone();
    replay["maxEtOffsetSeconds"] = json!(1.);
    assert!(matches!(engine.execute("kernel.pointing", &replay), Err(stkcraft_engine::EngineError::StaleAnalysis)));
}

#[test]
fn rounded_difference_cannot_hide_an_exact_tick_excess() {
    let native = bound_test_snapshot(synthetic(false));
    // The predecessor of 1/2 is 1/2 - 2^-54. Both upper bounds
    // round to 4, and both subtractions round to 3.5 ticks.
    for (request, exceeds) in [(0.5, false), (f64::from_bits(0.5_f64.to_bits() - 1), true)] {
        let hit = native.pointing_in(request, 3.5, false, 1).unwrap().unwrap();
        assert_eq!(hit.encoded_ticks, 4.);
        assert_eq!(hit.tick_offset, 3.5);
        assert_eq!(hit.delta_exceeds_tolerance, exceeds);
    }
}

#[test]
fn replay_preserves_the_original_domain_across_a_zero_budget_et_collision() {
    let mut engine = stkcraft_engine::Engine::new();
    let pin = engine.bind_pointing(bound_test_snapshot(synthetic(true))).unwrap();
    let near = f64::from_bits(4_f64.to_bits() + 1);
    let ask = json!({"expectedSourceSha256":pin,"encodedTicks":near,"requireRates":true,"outputFrame":17});
    let miss = engine.execute("kernel.pointing", &ask).unwrap();
    assert_eq!(miss["found"], false);
    let et = json!({"expectedSourceSha256":pin,"requestEtTdbSeconds":1025.,"requireRates":true,"outputFrame":17});
    let hit = engine.execute("kernel.pointing", &et).unwrap();
    assert_eq!(hit["found"], true);
    assert_eq!(miss["tickProjection"], json!({"etTdbSeconds":1025.,"roundTripTicks":4.,"ticksPreserved":false}));
    assert!(hit.get("tickProjection").is_none());
    for response in [miss, hit] {
        let args = &response["replayParams"];
        assert_eq!(args["expectedSourceSha256"], pin);
        assert_eq!(args["outputFrame"], 17);
        assert_eq!(args["requireRates"], true);
        assert_eq!(args["toleranceTicks"], 0.);
        if response["found"] == true {
            assert_eq!(args["maxEtOffsetSeconds"], 0.);
            assert_eq!(args["requestEtTdbSeconds"], 1025.);
            assert!(args.get("encodedTicks").is_none());
        } else {
            assert_eq!(args["encodedTicks"], near);
            assert!(args.get("maxEtOffsetSeconds").is_none());
            assert!(args.get("requestEtTdbSeconds").is_none());
        }
        let wire: Value = serde_json::from_str(&args.to_string()).unwrap();
        assert_eq!(engine.execute("kernel.pointing", &wire).unwrap(), response);
        let mut other = stkcraft_engine::Engine::new();
        other.bind_pointing(bound_test_snapshot(synthetic(false))).unwrap();
        assert!(matches!(other.execute("kernel.pointing", &wire), Err(stkcraft_engine::EngineError::StaleAnalysis)));
    }
}

#[test]
fn epoch_queries_preserve_fractional_ticks_and_require_independent_limits() {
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
        "--request-et-tdb-seconds",
        "1025.125",
        "--tolerance-ticks",
        "0.5",
        "--max-et-offset-seconds",
        "0.125",
        "--output-frame",
        "17",
        "--require-rates",
    ];
    let out = cli(&args);
    assert!(out.status.success(), "{}", stderr(&out));
    let hit: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(hit["encodedTicks"], 4.5);
    assert_eq!(hit["matchedTicks"], 4.);
    assert_eq!(hit["requestEtTdbSeconds"], 1025.125);
    assert_eq!(hit["clockEtTdbSeconds"], 1025.125);
    assert_eq!(hit["clockRoundTripSeconds"], 0.);
    assert_eq!(hit["etTdbSeconds"], 1025.);
    assert_eq!(hit["etOffsetSeconds"], -0.125);
    assert_eq!(hit["maxEtOffsetSeconds"], 0.125);
    assert!(hit["angularVelocityRadS"].is_array());
    assert_eq!(hit["outputFrame"], 17);
    let pin = &hit["source"]["sha256"];
    let mut flags = args[..11].to_vec();
    flags[0] = "--read-only";
    let mut requests = vec![
        call(1, "kernel.pointing", hit["replayParams"].clone()),
        call(2, "kernel.pointing", json!({"expectedSourceSha256":pin,"requestEtTdbSeconds":1025.125})),
        call(3, "kernel.pointing", json!({"expectedSourceSha256":pin,"requestEtTdbSeconds":1025.})),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/list"}),
    ];
    for (i, mut bad) in [
        json!({}),
        json!({"encodedTicks":4.,"requestEtTdbSeconds":1025.}),
        json!({"encodedTicks":4.,"maxEtOffsetSeconds":0.}),
        json!({"requestEtTdbSeconds":null}),
        json!({"requestEtTdbSeconds":1025.,"encodedTicks":null}),
        json!({"requestEtTdbSeconds":1025.125,"toleranceTicks":0.5}),
        json!({"requestEtTdbSeconds":1025.125,"toleranceTicks":0.5,"maxEtOffsetSeconds":f64::from_bits(0.125_f64.to_bits()-1)}),
        json!({"requestEtTdbSeconds":1025.,"maxEtOffsetSeconds":-1.}),
        json!({"requestEtTdbSeconds":1025.,"maxEtOffsetSeconds":null}),
        json!({"requestEtTdbSeconds":1041.}),
        json!({"requestEtTdbSeconds":1025.,"sclk":"local-secret"}),
    ]
    .into_iter()
    .enumerate()
    {
        bad["expectedSourceSha256"] = pin.clone();
        requests.push(call(5 + i as u8, "kernel.pointing", bad));
    }
    let rows = invoke(&flags, &requests);
    assert_eq!(rows.len(), requests.len() + 1);
    assert_eq!(rows[1]["result"]["structuredContent"], hit);
    let miss = &rows[2]["result"]["structuredContent"];
    assert_eq!(miss["found"], false);
    assert_eq!(miss["encodedTicks"], 4.5);
    assert_eq!(miss["clockEtTdbSeconds"], 1025.125);
    assert_eq!(miss["maxEtOffsetSeconds"], 0.);
    for key in ["etOffsetSeconds", "etTdbSeconds", "matchedTicks", "referenceToInstrument"] {
        assert_eq!(miss.get(key), Some(&Value::Null));
    }
    assert_eq!(rows[3]["result"]["structuredContent"]["etOffsetSeconds"], 0.);
    let schema = &rows[4]["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "kernel.pointing").unwrap()["inputSchema"];
    assert_eq!(schema["oneOf"], json!([{"required":["encodedTicks"]},{"required":["requestEtTdbSeconds"]}]));
    assert_eq!(schema["dependentRequired"]["maxEtOffsetSeconds"], json!(["requestEtTdbSeconds"]));
    for row in &rows[5..] {
        assert!(row["error"].is_object() || row["result"]["isError"] == true, "{row}");
    }
    for extra in [&["--encoded-ticks", "4"][..], &["--encoded-ticks", "4", "--max-et-offset-seconds", "1"][..], &[]] {
        let mut invalid = if extra.len() == 2 { args[..13].to_vec() } else { args[..11].to_vec() };
        invalid.extend_from_slice(extra);
        assert!(!cli(&invalid).status.success());
    }
}

#[test]
fn epoch_limit_is_checked_before_and_after_selection_in_exact_units() {
    use stkcraft_ephem::spice::{CkBinding, ClockText, Type1Clock};
    let scenario = |calibration: &str| {
        let text = std::str::from_utf8(CLOCK).unwrap().replace("0 1024 0.25", calibration);
        let bytes = synthetic(true);
        Type1Clock::load(-9, ClockText { bytes: text.as_bytes(), sha256: Sha256::digest(text.as_bytes()).into() }, None)
            .unwrap()
            .into_ck_snapshot(bytes.clone(), CkBinding { spacecraft_id: -9, instrument: -901, frame: 1, ck_sha256: Sha256::digest(&bytes).into() })
            .unwrap()
    };
    // Counter 4 begins the new calibration. Request 4 maps to counter
    // 4 under the earlier coefficient but maps back to second 8.
    let gap = scenario("0 0 1 4 8 2");
    for limit in [0., f64::from_bits(4_f64.to_bits() - 1)] {
        assert!(gap.pointing_at_et(4., 0., limit, false, 1).is_err());
    }
    let accepted = gap.pointing_at_et(4., 0., 4., false, 1).unwrap();
    assert_eq!(accepted.encoded_ticks, 4.);
    assert_eq!(accepted.clock_et_tdb_s, 8.);
    assert_eq!(accepted.clock_round_trip_s, 4.);
    assert_eq!(accepted.et_offset_s, Some(4.));
    assert_eq!(accepted.pointing.unwrap().tick_offset, 0.);
    // Even on a miss, the gap must be detected before evaluating CK.
    assert!(gap.pointing_at_et(5., 0., 0., false, 1).is_err());
    // At the last partition tick the rounded ET can invert just past
    // the legal domain. A direct CK miss is still a valid response.
    let edge = scenario("0 1024 0.1").pointing_at_ticks(64., 0., false, 1).unwrap();
    assert_eq!(edge.pointing, None);
    assert_eq!(edge.round_trip_ticks, None);
    assert!(!edge.ticks_preserved);
    assert_eq!(gap.pointing_at_et(5., 0., 5., false, 1).unwrap().pointing, None);
    // Selected tick 8 crosses a change of rate at tick 7.
    let variable = scenario("0 0 1 7 7 2");
    let hit = variable.pointing_at_et(6.5, 1.5, 2.5, true, 1).unwrap();
    assert_eq!((hit.encoded_ticks, hit.pointing.unwrap().encoded_ticks), (6.5, 8.));
    assert_eq!(hit.et_offset_s, Some(2.5));
    assert!(variable.pointing_at_et(6.5, 1.5, 1.5, true, 1).is_err());
    // Subtraction alone would round this out-of-budget shift down to 1.
    let before_zero = -2_f64.powi(-55);
    assert_eq!(1. - before_zero, 1.);
    for (clock, ticks, reason) in [("0 -4 1 4 1 1", 0., "SCLK round trip"), ("0 -3 1", 1., "CK epoch")] {
        let c = scenario(clock);
        let err = c.pointing_at_et(before_zero, ticks, 1., false, 1).unwrap_err();
        assert!(err.to_string().contains(reason), "{err}");
        let ok = c.pointing_at_et(before_zero, ticks, f64::from_bits(1_f64.to_bits() + 1), false, 1).unwrap();
        assert_eq!(ok.et_offset_s, Some(1.));
    }
    for (et, limit) in [(f64::INFINITY, 0.), (f64::NAN, 1.), (4., f64::NAN), (4., f64::INFINITY), (4., -1.)] {
        assert!(gap.pointing_at_et(et, 0., limit, false, 1).is_err());
    }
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
    let mut guarded = args.to_vec();
    guarded.extend(["--expected-result-sha256", hit["replayParams"]["expectedResultSha256"].as_str().unwrap()]);
    let repeated = cli(&guarded);
    assert!(repeated.status.success());
    assert_eq!(serde_json::from_slice::<Value>(&repeated.stdout).unwrap(), hit);
    guarded.pop();
    let wrong = "0".repeat(64);
    guarded.push(&wrong);
    assert!(!cli(&guarded).status.success());
    assert_eq!(hit["tickProjection"], json!({"etTdbSeconds":1025.25,"roundTripTicks":5.,"ticksPreserved":true}));
    let pin = &hit["source"]["sha256"];
    let mut flags = args[..11].to_vec();
    flags[0] = "--read-only";
    let rows = invoke(
        &flags,
        &[
            call(1, "kernel.pointing", hit["replayParams"].clone()),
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
            call(12, "kernel.pointing", json!({"expectedSourceSha256":pin,"encodedTicks":4.,"expectedResultSha256":"0".repeat(64)})),
        ],
    );
    let tools = rows[1]["result"]["tools"].as_array().unwrap();
    let tool = tools.iter().find(|v| v["name"] == "kernel.pointing").unwrap();
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
    let properties = tool["inputSchema"]["properties"].as_object().unwrap();
    assert_eq!(properties.len(), 8);
    assert_eq!(properties["expectedResultSha256"]["minLength"], 64);
    assert_eq!(properties["expectedResultSha256"]["maxLength"], 64);
    assert_eq!(rows[12]["result"]["structuredContent"]["class"], "stale_analysis");
    assert!(rows[12]["result"]["structuredContent"].get("referenceToInstrument").is_none());
    assert_eq!(properties["requestEtTdbSeconds"]["type"], "number");
    assert_eq!(properties["maxEtOffsetSeconds"]["minimum"], 0.);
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
    let epoch = |et: f64| json!({"requestEtTdbSeconds":et,"expectedSourceSha256":pin});
    assert_eq!(engine.execute("kernel.pointing", &epoch(1025.)).unwrap()["found"], true);
    assert!(engine.execute("kernel.pointing", &epoch(1041.)).is_err());
    assert!(engine.execute("kernel.pointing", &json!({"requestEtTdbSeconds":1025.125,"toleranceTicks":0.5,"expectedSourceSha256":pin})).is_err());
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
    for name in [
        "ephem::Type1Clock::into_ck_snapshot",
        "ephem::CkSnapshot::pointing_in",
        "ephem::CkSnapshot::pointing_at_et",
        "ephem::CkSnapshot::pointing_at_ticks",
        "engine::Engine::bind_pointing",
        "engine::cmd_kernel_pointing",
    ] {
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
    // For each original endpoint, ask at its ET and the two adjacent
    // binary64 epochs. The clock, not the endpoint label, supplies the tick.
    let mut et_requests = Vec::new();
    let mut cases = Vec::new();
    for d in native.descriptors() {
        for tick in d.encoded_ticks {
            let center = clock.tick_to_et(tick).unwrap();
            for bits in [center.to_bits() - 1, center.to_bits(), center.to_bits() + 1] {
                let et = f64::from_bits(bits);
                let decoded = clock.et_to_tick(et).unwrap();
                let round_trip = clock.tick_to_et(decoded).unwrap();
                for av in [false, true] {
                    for tolerance in [0., 1.] {
                        let expected = native.pointing_in(decoded, tolerance, av, 1).unwrap();
                        // Nearby positive ET seconds have exact differences
                        // (Sterbenz's lemma). Use the measured limit and then
                        // the adjacent smaller value to test both outcomes.
                        let hit = expected.map(|p| p.et_tdb_s);
                        let limit = (round_trip - et).abs().max(hit.map_or(0., |v| (v - et).abs()));
                        let mut params = json!({"expectedSourceSha256":source["sha256"],"requestEtTdbSeconds":et,
                            "maxEtOffsetSeconds":limit,"requireRates":av,"toleranceTicks":tolerance});
                        et_requests.push(call(et_requests.len() as u8 + 1, "kernel.pointing", params.clone()));
                        cases.push(Some((et, decoded, round_trip, expected)));
                        if limit > 0. {
                            params["maxEtOffsetSeconds"] = json!(f64::from_bits(limit.to_bits() - 1));
                            et_requests.push(call(et_requests.len() as u8 + 1, "kernel.pointing", params));
                            cases.push(None);
                        }
                    }
                }
            }
        }
    }
    let responses = invoke(&args, &et_requests);
    let (mut accepted, mut hits, mut rejected, mut round_trip_shifts) = (0, 0, 0, 0);
    assert_eq!(responses.len(), cases.len() + 1);
    for (reply, case) in responses.iter().skip(1).zip(cases) {
        let Some((et, decoded, round_trip, expected)) = case else {
            assert!(reply["error"].is_object() || reply["result"]["isError"] == true);
            rejected += 1;
            continue;
        };
        let row = &reply["result"]["structuredContent"];
        assert_eq!(row["requestEtTdbSeconds"], et);
        assert_eq!(row["encodedTicks"], decoded);
        assert_eq!(row["clockEtTdbSeconds"], round_trip);
        assert_eq!(row["clockRoundTripSeconds"], round_trip - et);
        assert_eq!(row["etOffsetSeconds"], json!(expected.map(|p| p.et_tdb_s - et)));
        assert_eq!(row["etTdbSeconds"], json!(expected.map(|p| p.et_tdb_s)));
        assert_eq!(row["matchedTicks"], json!(expected.map(|p| p.encoded_ticks)));
        assert_eq!(row["referenceToInstrument"], json!(expected.map(|p| p.reference_to_instrument)));
        assert_eq!(row["angularVelocityRadS"], json!(expected.and_then(|p| p.angular_velocity_rad_s)));
        accepted += 1;
        hits += usize::from(expected.is_some());
        round_trip_shifts += usize::from(round_trip != et);
    }
    println!("Cassini ET accepted={accepted} hits={hits} limit rejections={rejected} clock offsets={round_trip_shifts}");
    assert_eq!(accepted, 48);
    assert!(hits > 0 && hits < accepted && rejected > 0);
}
