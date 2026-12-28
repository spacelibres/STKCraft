//! Recompute the P2ay references by interval inclusion, without the production
//! sweep, quantizer, accumulator or member update. No solver result is synthesized.
#![cfg(feature = "access-evidence")]
#![allow(clippy::unwrap_used, clippy::panic)]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, env, fs, path::PathBuf};

#[path = "timeline_durations/difference.rs"]
mod difference;
#[path = "timeline_durations/extrema.rs"]
mod extrema;
#[path = "timeline_durations/filter.rs"]
mod filter;
#[path = "timeline_durations/grouping.rs"]
mod grouping;
#[path = "timeline_durations/groups.rs"]
mod groups;
#[path = "timeline_durations/offset.rs"]
mod offset;
#[path = "timeline_durations/ordinal.rs"]
mod ordinal;

const PINNED: [(&str, &str); 5] = [
    ("clip", "f23b60eb14991b86b7cf5c545961eb19d750acded4884b8b3f4004e41c5faa18"),
    ("plain", "86a0b6274d854296b9d92bf4ad3651e05024a9f3e3ab2bc369216ae970523af1"),
    ("first", "7a89c842dfb64ca1696d1da9f6ea6466277c0392e1fa9eb591421f1168b6e461"),
    ("europe", "715bbfd1b712caefa66d0504900d2eded2df0850e324bd60c8e382cf175f5813"),
    ("cio", "7f08a9c7ab4548cf5d98a91bdf4cd10e0336aabd548ae8ffe4ff277be42a5c08"),
];

fn read(tag: &str, pin: &str) -> Vec<u8> {
    let path = PathBuf::from(env::var_os("STKCRAFT_P2AY_DIR").unwrap()).join(format!("{tag}.json"));
    let data = fs::read(path).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&data)), pin);
    data
}

fn ns(v: &Value) -> i128 {
    i128::from(v["seconds"].as_i64().unwrap()) * 1_000_000_000 + i128::from(v["nanoseconds"].as_u64().unwrap())
}

#[test]
#[ignore = "requires the original P2ay ISS files in STKCRAFT_P2AY_DIR"]
fn independent_iss_interval_inclusion() {
    for (tag, pin) in PINNED {
        let data = read(tag, pin);
        let file: Value = serde_json::from_slice(&data).unwrap();
        let r = &file["intervalReport"];
        let checked = stkcraft_compute_api::timeline::durations::checked_durations(&data, pin).unwrap();
        let epoch = ns(&r["epochTai"]);
        let tracks = file["tracks"].as_array().unwrap();
        let first = ns(&tracks[0]["stateContext"]["startTai"]) - epoch;
        let last = ns(&tracks[0]["stateContext"]["stopTai"]) - epoch;
        let anchor = r["coincidence"]["anchorId"].as_u64();
        let k = r["coincidence"]["minimumObjects"].as_u64();
        let mut ticks = BTreeSet::from([first, last]);
        let mut sources = Vec::new();
        let mut rows = 0;
        for t in tracks {
            let ctx = &t["stateContext"];
            let ids = &ctx["sources"];
            let from = ids[0]["objectId"].as_u64().unwrap();
            let to = ids[1]["objectId"].as_u64().unwrap();
            let member = if Some(from) == anchor { to } else { from };
            let mut previous = first;
            let mut windows = Vec::new();
            for event in ctx["access"]["events"].as_array().unwrap() {
                let a = ns(&event["start"]["tai"]["estimate"]) - epoch;
                let b = ns(&event["stop"]["tai"]["estimate"]) - epoch;
                assert!(previous <= a && a < b && b <= last);
                assert_eq!(event["duration"]["estimateNs"], (b - a).to_string());
                windows.push((a, b));
                previous = b;
                ticks.extend([a, b]);
                rows += 1;
            }
            let total: i128 = windows.iter().map(|(a, b)| b - a).sum();
            let source = r["sources"].as_array().unwrap().iter().find(|s| s["contextSha256"] == ctx["access"]["contextSha256"]).unwrap();
            assert_eq!(source["totalNs"], total.to_string());
            let canonical = r["sources"].as_array().unwrap().iter().position(|s| s == source).unwrap();
            extrema::verify(&checked.series[canonical], &windows);
            sources.push((member, windows));
        }
        let ticks: Vec<_> = ticks.into_iter().collect();
        let changes = r["transitions"]["changes"].as_array().unwrap();
        assert_eq!(changes.len(), ticks.len());
        assert!(changes.first().unwrap()["before"].is_null() && changes.last().unwrap()["after"].is_null());
        for (c, t) in changes.iter().zip(&ticks) {
            assert_eq!(c["offsetNs"], t.to_string());
            assert_eq!(c["edges"].as_array().unwrap().len(), sources.iter().flat_map(|(_, w)| w).filter(|(a, b)| a == t || b == t).count());
        }
        let mut totals = Vec::new();
        let mut duplicates = 0;
        for name in ["any", "all", "gaps", "coincidence"] {
            if name == "coincidence" && k.is_none() {
                assert!(r.get(name).is_none());
                continue;
            }
            let mut expected: Vec<(i128, i128)> = Vec::new();
            let mut sum = 0;
            for (i, p) in ticks.windows(2).enumerate() {
                let (a, b) = (p[0], p[1]);
                let active: Vec<_> = sources.iter().filter(|(_, w)| w.iter().any(|(start, end)| *start <= a && b <= *end)).map(|(m, _)| *m).collect();
                let members = active.iter().copied().collect::<BTreeSet<_>>();
                if name == "coincidence" && members.len() < active.len() {
                    duplicates += 1;
                }
                let side = json!({"trackCount":active.len(),"memberIds":k.map(|_|&members)});
                assert_eq!(changes[i]["after"], side);
                assert_eq!(changes[i + 1]["before"], side);
                let include = match name {
                    "any" => !active.is_empty(),
                    "all" => active.len() == tracks.len(),
                    "gaps" => active.is_empty(),
                    _ => members.len() as u64 >= k.unwrap(),
                };
                if !include {
                    continue;
                }
                sum += b - a;
                match expected.last_mut() {
                    Some((_, end)) if *end == a => *end = b,
                    _ => expected.push((a, b)),
                }
            }
            let stats = extrema::verify(checked.series.iter().find(|s| s.label == name).unwrap(), &expected);
            let lane = &r[name];
            assert_eq!(lane["longestNumber"], json!(stats.extrema.map(|e| e.longest.number)));
            let windows = lane["windows"].as_array().unwrap();
            assert_eq!(expected.len(), windows.len());
            for ((a, b), w) in expected.iter().zip(windows) {
                assert_eq!(w["startOffsetNs"], a.to_string());
                assert_eq!(w["endOffsetNs"], b.to_string());
                assert_eq!(w["durationNs"], (b - a).to_string());
            }
            assert_eq!(lane["totalNs"], sum.to_string());
            totals.push(sum);
        }
        assert_eq!(totals[0] + totals[2], last - first);
        println!("INCLUSION {tag} sources={} rows={rows} endpoints={} duplicate_spans={duplicates} totals_ns={totals:?}", tracks.len(), ticks.len());
        assert_eq!(checked.domain.width_ns, (last - first) as u128);
        let actual = checked.series.iter().skip(tracks.len()).map(|s| i128::try_from(s.total_ns).unwrap()).collect::<Vec<_>>();
        assert_eq!(actual, totals);

        // Independent of the merged lanes, each adjacent span inherits its
        // expected tag from the raw per-source TAI event estimates.
        let lanes = |name| checked.series.iter().find(|s| s.label == name).unwrap();
        let any = lanes("any");
        let gaps = lanes("gaps");
        let mut first_tick = None;
        for pair in ticks.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let active = sources.iter().any(|(_, windows)| windows.iter().any(|&(lo, hi)| lo <= a && b <= hi));
            first_tick.get_or_insert(active);
            for (lane, expected) in [(any, active), (gaps, !active)] {
                let hits = lane.spans.iter().filter(|v| v.start_ns <= a && b <= v.stop_ns).count();
                assert_eq!(hits, usize::from(expected));
            }
        }
        let row = |s: &stkcraft_compute_api::timeline::durations::Span| (s.start_ns, s.stop_ns, s.width_ns);
        let part = stkcraft_mathlib::partition::checked_partition(first, last, any.spans.iter().map(row), gaps.spans.iter().map(row)).unwrap();
        assert_eq!(part.first_covered, first_tick.unwrap());
        assert_eq!(part.rows, any.spans.len() + gaps.spans.len());
        assert_eq!((part.covered_ns, part.gap_ns), (totals[0] as u128, totals[2] as u128));
        println!("PARTITION {tag} adjacent={} runs={} first_covered={}", ticks.len() - 1, part.rows, part.first_covered);
        if !any.spans.is_empty() && !gaps.spans.is_empty() {
            // Shift one whole run into its neighbour without changing its width
            // or either lane total. Only the intentionally damaged copy is used.
            let mut moved: Vec<_> = any.spans.iter().map(row).collect();
            let delta = if part.first_covered { 1 } else { -1 };
            moved[0].0 += delta;
            moved[0].1 += delta;
            assert_eq!(moved.iter().map(|(a, b, _)| b - a).sum::<i128>(), totals[0]);
            assert!(stkcraft_mathlib::partition::checked_partition(first, last, moved.into_iter(), gaps.spans.iter().map(row)).is_none());
        }
    }
}

#[test]
fn empty_or_non_timeline_input_has_no_duration_evidence() {
    for bytes in [b"".as_slice(), b"null", b"{", b"{}", b"[]"] {
        let sha = format!("{:x}", Sha256::digest(bytes));
        assert!(stkcraft_compute_api::timeline::durations::checked_durations(bytes, &sha).is_none());
    }
}

#[derive(Default)]
struct Capture(std::sync::Mutex<Vec<Value>>);
impl stkcraft_trace::Sink for Capture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, event: &'static str, fields: Value) {
        if event == "function.result"
            && fields["function"].as_str().is_some_and(|name| {
                name.starts_with("compute_api::durations::")
                    || matches!(
                        name,
                        "compute_api::Transitions::fixed_time_offset" | "compute_api::TimeOffset::new" | "compute_api::timeline::source_queries"
                    )
            })
        {
            self.0.lock().unwrap().push(fields);
        }
    }
}

#[test]
#[ignore = "requires the original P2ay ISS clip and independent SHA-256"]
fn reject_substitutions_even_when_the_file_is_rehashed() {
    use stkcraft_compute_api::timeline::durations::checked_durations;
    let (tag, pin) = PINNED[0];
    let bytes = read(tag, pin);
    let capture = std::sync::Arc::new(Capture::default());
    let _trace = stkcraft_trace::install(capture.clone());
    assert!(checked_durations(&bytes, pin).is_some());
    assert!(checked_durations(&bytes, PINNED[1].1).is_none());
    let positive = stkcraft_compute_api::timeline::durations::DurationFilter::new(Some(1), None).unwrap();
    let select = stkcraft_compute_api::timeline::durations::selected_durations;
    assert!(select(&bytes, pin, positive).is_some());
    assert!(select(&bytes, PINNED[1].1, positive).is_none());
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    for key in [
        "/tracks/0/windows/0/endMinutes",
        "/intervalReport/coincidence/contextSha256",
        "/intervalReport/any/windows/0/durationNs",
        "/intervalReport/timing/formula/inputsSha256",
        "/intervalReport/transitions/finiteSetLemma/proofSha256",
        "/intervalReport/transitions/changes/0/edges/0/source",
        "/intervalReport/sources/0/totalNs",
        "/intervalReport/any/totalNs",
        "/intervalReport/all/windows/0/startOffsetNs",
        "/intervalReport/gaps/longestNumber",
        "/intervalReport/coincidence/memberIds/0",
        "/intervalReport/any/totalSeconds",
        "/intervalReport/spanNs",
        "/intervalReport/transitions",
        "/tracks/0/stateContext/access/events/0/duration/estimateNs",
    ] {
        let mut corrupted = original.clone();
        *corrupted.pointer_mut(key).unwrap() = json!("untrusted_input");
        let encoded = serde_json::to_vec(&corrupted).unwrap();
        let digest = format!("{:x}", Sha256::digest(&encoded));
        assert!(checked_durations(&encoded, &digest).is_none(), "{key}");
    }
    let mut duplicate = bytes.clone();
    duplicate.splice(1..1, br#""count":4,"#.iter().copied());
    assert!(checked_durations(&duplicate, &format!("{:x}", Sha256::digest(&duplicate))).is_none());
    let records = capture.0.lock().unwrap();
    for method in ["replay", "selected_durations", "checked_durations", "track", "query", "derived"] {
        let name = format!("compute_api::durations::{method}");
        for error in [false, true] {
            assert!(
                records.iter().any(|r| r["function"] == name && r["error"] == error && r["input"].is_object() && r.get("output").is_some()),
                "{name} {error}"
            );
        }
    }
    assert!(!serde_json::to_string(&*records).unwrap().contains("untrusted_input"));
}
