#![allow(clippy::unwrap_used, clippy::panic)]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::PathBuf};
use stkcraft_ephem::spice::{CkBinding, ClockText, Type1Clock};
fn pin(s: &str) -> [u8; 32] {
    std::array::from_fn(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
}
// Only the original, digest-pinned CK4/5/6 tables and kernels from the
// reviewed GeoCalc corpus. Compare serialized values, including signed zeros.
// The original frame stays bound. A CSV frame is an output request, not a
// filter on the instrument's segments. No negative clock enters evaluation.
#[test]
#[ignore = "requires STKCRAFT_GEOCALC_GOLDEN matching the pinned file digests"]
fn native_clock_corpus() {
    let dir = PathBuf::from(std::env::var_os("STKCRAFT_GEOCALC_GOLDEN").unwrap());
    let pool = fs::read(dir.join("ck_extended.tsc")).unwrap();
    let source = ClockText { bytes: &pool, sha256: pin("c48d2050918fdb404b7daa09755ec583d7269acdac39b7f848395eb8e30965db") };
    for (name, id, hash, ref_hash, expected) in [
        (
            "ck4",
            -740,
            "ed09fd7afaeab7d390b17b5fe153ff27c34ccd1334d78b27d507d9ad92d113b8",
            "c53da13bed188281069638f26d0948d47705d90077ba17026e9c4f89f7a8c851",
            [1258, 622, 192, 1152, 216, 0],
        ),
        (
            "ck5",
            -750,
            "bc5b03ee64f286c63d975b3bc5853a739a719e6c4f0c8599b85397be2c080ac6",
            "cdd48795a264e0b605f57c2d37f00856c4c0b77108560a1fb22cc29389ed21c3",
            [12672, 6400, 0, 17920, 2400, 48],
        ),
        (
            "ck6",
            -760,
            "8f9de98b29c838f5e2c274c811114dfc8b4a092648857daddddf7df094e5d378",
            "271834c17ee513b8342ac4f773141496166b3680796164ee4ba9795c2ddc12c8",
            [3846, 2586, 0, 6208, 648, 0],
        ),
    ] {
        let clock = Type1Clock::load(id, source, None).unwrap();
        let bytes = fs::read(dir.join(format!("{name}.bc"))).unwrap();
        let csv = fs::read_to_string(dir.join(format!("{name}.csv"))).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(csv.as_bytes())), ref_hash);
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), hash);
        let mut native = BTreeMap::new();
        for segment in stkcraft_modules::geometry::CkKernel::from_bytes(bytes.clone()).unwrap().segments() {
            let frame = native.entry(segment.instrument).or_insert(segment.reference_frame);
            assert_eq!(*frame, segment.reference_frame);
        }
        let mut groups = BTreeMap::new();
        let mut counts = [0; 6];
        let mut reverse_counts = [0; 2];
        let mut epoch_counts = [0usize; 5];
        let mut exact_change = false;
        for line in csv.lines().skip(1) {
            let row: Vec<_> = line.split(',').collect();
            groups.entry(row[0].parse::<i32>().unwrap()).or_insert_with(Vec::new).push(row);
        }
        for (instrument, rows) in groups {
            let frame = native[&instrument];
            let binding = CkBinding { spacecraft_id: id, instrument, frame, ck_sha256: pin(hash) };
            let snapshot = clock.clone().into_ck_snapshot(bytes.clone(), binding).unwrap();
            let mut engine = stkcraft_engine::Engine::new();
            let source = engine.bind_pointing(snapshot).unwrap();
            let mut history = Vec::new();
            let mut request = String::new();
            let mut wanted = Vec::new();
            for row in rows {
                let ticks = row[1].parse::<f64>().unwrap();
                let rates = row[3] == "1";
                let tolerance = row[2].parse::<f64>().unwrap();
                let output_frame = row[4].parse::<i32>().unwrap();
                let arguments = json!({"expectedSourceSha256":source,"encodedTicks":ticks,"requireRates":rates,
                    "toleranceTicks":tolerance,"outputFrame":output_frame});
                let msg =
                    json!({"jsonrpc":"2.0","id":wanted.len()+1,"method":"tools/call","params":{"name":"kernel.pointing","arguments":arguments}});
                request.push_str(&msg.to_string());
                request.push('\n');
                wanted.push((ticks, rates, tolerance, output_frame, row));
            }
            let mut output = Vec::new();
            stkcraft_mcp::serve(&mut engine, stkcraft_mcp::Access::ReadOnly, request.as_bytes(), &mut output).unwrap();
            let text = std::str::from_utf8(&output).unwrap();
            assert_eq!(text.lines().count(), wanted.len());
            for (i, ((tick, av, tolerance, output_frame, row), line)) in wanted.into_iter().zip(text.lines()).enumerate() {
                let reply: Value = serde_json::from_str(line).unwrap();
                assert_eq!(reply["id"], i + 1);
                if tick < 0. {
                    assert_eq!(reply["error"]["code"], -32603);
                    assert_eq!(reply["error"]["data"]["class"], "invalid_params");
                    counts[2] += 1;
                    continue;
                }
                // Compatibility mode before MCP 2025-06-18 returns JSON as text.
                let result: Value = serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
                assert_eq!(result["source"]["sha256"], source, "{reply}");
                assert_eq!(result["source"]["instrument"], instrument);
                assert_eq!(result["source"]["frame"], frame);
                assert_eq!(result["outputFrame"], output_frame);
                // The supplied SCLK for CK4-6 has a single exact rate of 1/8 s.
                // Compare the clock mapping against this independent specialization.
                let et = 1000. + tick / 8.;
                let converted = (et - 1000.) * 8.;
                let projection = &result["tickProjection"];
                assert_eq!(projection, &json!({"etTdbSeconds":et,"roundTripTicks":converted,"ticksPreserved":converted == tick}));
                let replay = &result["replayParams"];
                let digest = replay["expectedResultSha256"].as_str().unwrap();
                assert_eq!(digest.len(), 64);
                assert!(digest.bytes().all(|b| b.is_ascii_hexdigit()));
                assert_eq!(
                    replay,
                    &json!({"expectedSourceSha256":source,"expectedResultSha256":digest,"encodedTicks":tick,"requireRates":av,
                    "toleranceTicks":tolerance,"outputFrame":output_frame})
                );
                assert_eq!(engine.execute("kernel.pointing", replay).unwrap().to_string(), result.to_string());
                history.push(result.clone());
                let mut query = json!({"expectedSourceSha256":source, "requestEtTdbSeconds":et, "toleranceTicks":tolerance,
                    "outputFrame":output_frame, "requireRates":av});
                // Expanded budget only for the probe. Never used as product policy.
                query["maxEtOffsetSeconds"] = json!(f64::MAX);
                let observation = engine.execute("kernel.pointing", &query).unwrap();
                assert_eq!(observation["encodedTicks"], converted);
                assert_eq!(observation["clockEtTdbSeconds"], et);
                let expected = if converted == tick {
                    result.clone()
                } else {
                    engine
                        .execute(
                            "kernel.pointing",
                            &json!({"expectedSourceSha256":source,"encodedTicks":converted,
                        "requireRates":av,"toleranceTicks":tolerance,"outputFrame":output_frame}),
                        )
                        .unwrap()
                };
                for (key, value) in expected.as_object().unwrap() {
                    if !matches!(key.as_str(), "tickProjection" | "replayParams") {
                        assert_eq!(&observation[key], value);
                    }
                }
                assert!(observation.get("tickProjection").is_none());
                let mut probe = observation["replayParams"].clone();
                assert!(probe.as_object_mut().unwrap().remove("expectedResultSha256").unwrap().is_string());
                assert_eq!(probe, query);
                let limit = observation["etOffsetSeconds"].as_f64().unwrap_or(0.).abs();
                query["maxEtOffsetSeconds"] = json!(limit);
                let bounded = engine.execute("kernel.pointing", &query).unwrap();
                let wire: Value = serde_json::from_str(&bounded["replayParams"].to_string()).unwrap();
                query["expectedResultSha256"] = wire["expectedResultSha256"].clone();
                assert_eq!(wire, query);
                query.as_object_mut().unwrap().remove("expectedResultSha256");
                assert_eq!(engine.execute("kernel.pointing", &wire).unwrap().to_string(), bounded.to_string());
                history.push(bounded);
                epoch_counts[0] += 1;
                epoch_counts[1] += usize::from(converted != tick);
                epoch_counts[2] += usize::from(result["found"] != observation["found"]);
                exact_change |= limit == 0. && result["found"] != observation["found"];
                epoch_counts[3] += usize::from(result["matchedTicks"] != observation["matchedTicks"]);
                if limit > 0. {
                    query["maxEtOffsetSeconds"] = json!(f64::from_bits(limit.to_bits() - 1));
                    assert!(engine.execute("kernel.pointing", &query).is_err());
                    epoch_counts[4] += 1;
                }
                counts[3] += usize::from(output_frame != frame);
                assert_eq!(result["toleranceTicks"].as_f64().unwrap().to_bits(), tolerance.to_bits());
                assert_eq!(result["windowTicks"], json!([tick - tolerance, tick + tolerance]));
                assert_eq!(result["requireRates"], av);
                assert_eq!(result["encodedTicks"].as_f64().unwrap().to_bits(), tick.to_bits());
                match row[5] {
                    "0" | "NONE" => {
                        assert_eq!(result["found"], false);
                        assert!(result["matchedTicks"].is_null() && result["etTdbSeconds"].is_null());
                        assert!(result["referenceToInstrument"].is_null() && result["angularVelocityRadS"].is_null());
                        counts[1] += 1;
                    }
                    "1" | "FOUND" => {
                        assert_eq!(result["found"], true);
                        let matched = result["matchedTicks"].as_f64().unwrap();
                        assert!((tick - tolerance..=tick + tolerance).contains(&matched));
                        assert_eq!(result["etTdbSeconds"].as_f64().unwrap().to_bits(), clock.tick_to_et(matched).unwrap().to_bits());
                        assert_eq!(result["tickOffset"].as_f64().unwrap().to_bits(), (matched - tick).to_bits());
                        // Check Sterbenz's condition before using subtraction
                        // as an independent exact reference on this corpus.
                        assert!((0.5 * tick..=2. * tick).contains(&matched) || tick == 0. || matched == 0.);
                        assert_eq!(result["deltaExceedsTolerance"], (matched - tick).abs() > tolerance);
                        counts[4] += usize::from(matched != tick);
                        counts[5] += usize::from((matched - tick).abs() > tolerance);
                        let matrix: [[f64; 3]; 3] = serde_json::from_value(result["referenceToInstrument"].clone()).unwrap();
                        let rate: Option<[f64; 3]> = serde_json::from_value(result["angularVelocityRadS"].clone()).unwrap();
                        assert_eq!(av, rate.is_some());
                        let values = std::iter::once(matched).chain(matrix.into_iter().flatten()).chain(rate.into_iter().flatten());
                        for (index, actual) in values.enumerate() {
                            let reference = row[6 + index].parse::<f64>().unwrap();
                            assert_eq!(actual.to_bits(), reference.to_bits(), "{name} {instrument} {tick} field {index}");
                        }
                        counts[0] += 1;
                    }
                    other => panic!("unreviewed state {other}"),
                }
            }
            // Native CK6 can reuse a rate rounded on a previous gap crossing.
            // The ungated control and guarded reader see the same reverse order.
            let fresh = || {
                let mut other = stkcraft_engine::Engine::new();
                assert_eq!(other.bind_pointing(clock.clone().into_ck_snapshot(bytes.clone(), binding).unwrap()).unwrap(), source);
                other
            };
            let (mut control, mut guarded) = (fresh(), fresh());
            for original in history.into_iter().rev() {
                let args = &original["replayParams"];
                let mut unpinned = args.clone();
                unpinned.as_object_mut().unwrap().remove("expectedResultSha256").unwrap();
                let current = control.execute("kernel.pointing", &unpinned).unwrap();
                let retry = guarded.execute("kernel.pointing", args);
                // Compare the wire bytes too. Numeric equality collapses signed zero.
                let original_bytes = serde_json::to_vec(&original).unwrap();
                if serde_json::to_vec(&current).unwrap() == original_bytes {
                    assert_eq!(serde_json::to_vec(&retry.unwrap()).unwrap(), original_bytes);
                    reverse_counts[0] += 1;
                } else {
                    assert_eq!(name, "ck6");
                    assert_ne!(current["angularVelocityRadS"], original["angularVelocityRadS"]);
                    for (key, v) in original.as_object().unwrap() {
                        if !matches!(key.as_str(), "angularVelocityRadS" | "replayParams") {
                            assert_eq!(current[key].to_string(), v.to_string());
                        }
                    }
                    assert!(matches!(retry, Err(stkcraft_engine::EngineError::StaleAnalysis)));
                    reverse_counts[1] += 1;
                }
            }
        }
        println!("{name} reverse identical, stale: {reverse_counts:?}");
        assert_eq!(reverse_counts[0] + reverse_counts[1], 2 * epoch_counts[0]);
        assert_eq!(reverse_counts[1], if name == "ck6" { 384 } else { 0 });
        println!("{name} hits, misses, negative ticks, converted requests, shifted hits, rounded boundaries: {counts:?}");
        assert_eq!(counts, expected);
        // An epoch projection is lossy. Preserve the tick query for exact replay.
        let epoch_expected = match name {
            "ck4" => [1880, 888, 0, 522, 216],
            "ck5" => [19072, 7808, 168, 3528, 2232],
            "ck6" => [6432, 1472, 0, 624, 648],
            _ => panic!("unreviewed clock fixture"),
        };
        println!("{name} ET probes, changed counts, changed availability, different matches, rejected tighter limits: {epoch_counts:?}");
        assert_eq!(epoch_counts, epoch_expected);
        assert_eq!(exact_change, name == "ck5");
    }
}
