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
// Nonzero tolerance and non-native frames are outside this command's scope.
#[test]
#[ignore = "requires STKCRAFT_GEOCALC_GOLDEN from GeoCalc 0.2.18"]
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
            [103, 97, 1176, 672, 24],
        ),
        (
            "ck5",
            -750,
            "bc5b03ee64f286c63d975b3bc5853a739a719e6c4f0c8599b85397be2c080ac6",
            "cdd48795a264e0b605f57c2d37f00856c4c0b77108560a1fb22cc29389ed21c3",
            [236, 148, 12288, 6400, 0],
        ),
        (
            "ck6",
            -760,
            "8f9de98b29c838f5e2c274c811114dfc8b4a092648857daddddf7df094e5d378",
            "271834c17ee513b8342ac4f773141496166b3680796164ee4ba9795c2ddc12c8",
            [34, 46, 4320, 2032, 0],
        ),
    ] {
        let clock = Type1Clock::load(id, source, None).unwrap();
        let bytes = fs::read(dir.join(format!("{name}.bc"))).unwrap();
        let csv = fs::read_to_string(dir.join(format!("{name}.csv"))).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(csv.as_bytes())), ref_hash);
        let mut groups = BTreeMap::new();
        let mut counts = [0; 5];
        for line in csv.lines().skip(1) {
            let row: Vec<_> = line.split(',').collect();
            if row[2].parse::<f64>().unwrap() != 0. {
                counts[2] += 1;
                continue;
            }
            let key = (row[0].parse::<i32>().unwrap(), row[4].parse::<i32>().unwrap());
            groups.entry(key).or_insert_with(Vec::new).push(row);
        }
        for ((instrument, frame), rows) in groups {
            let binding = CkBinding { spacecraft_id: id, instrument, frame, ck_sha256: pin(hash) };
            let snapshot = match clock.clone().into_ck_snapshot(bytes.clone(), binding) {
                Ok(value) => value,
                Err(stkcraft_ephem::spice::SpiceError::OutOfRange) => {
                    counts[3] += rows.len();
                    continue;
                }
                Err(error) => panic!("{name}: {error}"),
            };
            let mut engine = stkcraft_engine::Engine::new();
            let source = engine.bind_pointing(snapshot).unwrap();
            let mut request = String::new();
            let mut wanted = Vec::new();
            for row in rows {
                let ticks = row[1].parse::<f64>().unwrap();
                let rates = row[3] == "1";
                let arguments = json!({"expectedSourceSha256":source,"encodedTicks":ticks,"requireRates":rates});
                let msg =
                    json!({"jsonrpc":"2.0","id":wanted.len()+1,"method":"tools/call","params":{"name":"kernel.pointing","arguments":arguments}});
                request.push_str(&msg.to_string());
                request.push('\n');
                wanted.push((ticks, rates, row));
            }
            let mut output = Vec::new();
            stkcraft_mcp::serve(&mut engine, stkcraft_mcp::Access::ReadOnly, request.as_bytes(), &mut output).unwrap();
            let text = std::str::from_utf8(&output).unwrap();
            assert_eq!(text.lines().count(), wanted.len());
            for (i, ((tick, av, row), line)) in wanted.into_iter().zip(text.lines()).enumerate() {
                let reply: Value = serde_json::from_str(line).unwrap();
                assert_eq!(reply["id"], i + 1);
                if tick < 0. {
                    assert_eq!(reply["error"]["code"], -32603);
                    assert_eq!(reply["error"]["data"]["class"], "invalid_params");
                    counts[4] += 1;
                    continue;
                }
                // Compatibility mode before MCP 2025-06-18 returns JSON as text.
                let result: Value = serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
                assert_eq!(result["source"]["sha256"], source, "{reply}");
                assert_eq!(result["source"]["instrument"], instrument);
                assert_eq!(result["source"]["frame"], frame);
                assert_eq!(result["requireRates"], av);
                assert_eq!(result["encodedTicks"].as_f64().unwrap().to_bits(), tick.to_bits());
                match row[5] {
                    "0" | "NONE" => {
                        assert_eq!(result["found"], false);
                        assert!(result["referenceToInstrument"].is_null() && result["angularVelocityRadS"].is_null());
                        counts[1] += 1;
                    }
                    "1" | "FOUND" => {
                        assert_eq!(result["found"], true);
                        assert_eq!(result["etTdbSeconds"].as_f64().unwrap().to_bits(), clock.tick_to_et(tick).unwrap().to_bits());
                        let matrix: [[f64; 3]; 3] = serde_json::from_value(result["referenceToInstrument"].clone()).unwrap();
                        let rate: Option<[f64; 3]> = serde_json::from_value(result["angularVelocityRadS"].clone()).unwrap();
                        assert_eq!(av, rate.is_some());
                        let values = std::iter::once(tick).chain(matrix.into_iter().flatten()).chain(rate.into_iter().flatten());
                        for (index, actual) in values.enumerate() {
                            let reference = row[6 + index].parse::<f64>().unwrap();
                            assert_eq!(actual.to_bits(), reference.to_bits(), "{name} {instrument} {tick} field {index}");
                        }
                        counts[0] += 1;
                    }
                    other => panic!("unreviewed state {other}"),
                }
            }
        }
        println!("{name} hits, misses, nonzero tolerance, unsupported frame pairs, negative ticks: {counts:?}");
        assert_eq!(counts, expected);
    }
}
