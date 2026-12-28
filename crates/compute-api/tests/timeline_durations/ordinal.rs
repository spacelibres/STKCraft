use super::*;
use stkcraft_compute_api::timeline::durations::{
    DurationFilter, IntervalEnd, IntervalLimit, checked_durations, selected_durations, selected_intervals,
};

#[test]
#[ignore = "requires the five original P2ay ISS replies with independently retained digests"]
fn first_last_matches_direct_counts_on_both_sides() {
    for (tag, pin) in PINNED {
        let bytes = read(tag, pin);
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        let r = &file["intervalReport"];
        let lanes = super::filter::widths(&file);
        let distinct = lanes.iter().flat_map(|(_, v)| v.iter().copied()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        let mid = distinct[distinct.len() / 2];
        let low = distinct[distinct.len() / 4];
        let high = distinct[3 * distinct.len() / 4];
        let mut ids = std::collections::BTreeMap::new();
        let mut queries = BTreeSet::new();
        let mut retained = 0;
        let mut empty = 0;
        let mut non_prefix = 0;
        for (lo, hi) in [(None, None), (Some(mid), None), (None, Some(mid)), (Some(mid), Some(mid)), (Some(low), Some(high)), (None, Some(0))] {
            let bounds = DurationFilter::new(lo, hi);
            for n in [1, 2, 6, 20001] {
                for end in [IntervalEnd::First, IntervalEnd::Last] {
                    let last = end == IntervalEnd::Last;
                    let limit = IntervalLimit::new(end, n).unwrap();
                    let mut s = selected_intervals(&bytes, pin, limit, bounds).unwrap();
                    assert_eq!(s["sourceSetSha256"], r["sourceSetSha256"]);
                    assert_eq!(s["sources"].as_array().unwrap().len(), r["sources"].as_array().unwrap().len());
                    assert_eq!(s.get("coincidence").is_some(), r.get("coincidence").is_some());
                    assert_eq!(s["evidence"]["theorem"], "Stkcraft.ordinal_selection");
                    assert_eq!(s["evidence"]["partitionTheorem"], "Stkcraft.ordinal_partition");
                    assert_eq!(s["evidence"]["algorithmStatus"], "unproved");
                    assert_eq!(s[if last { "lastIntervals" } else { "firstIntervals" }], n);
                    assert!(s.get(if last { "firstIntervals" } else { "lastIntervals" }).is_none());
                    assert_eq!(s.get("minimumDurationNs").cloned(), lo.map(|n| json!(n.to_string())));
                    assert_eq!(s.get("maximumDurationNs").cloned(), hi.map(|n| json!(n.to_string())));
                    let hash = s.as_object_mut().unwrap().remove("contextSha256").unwrap();
                    s.sort_all_objects();
                    assert_eq!(hash, format!("{:x}", Sha256::digest(serde_json::to_vec(&s).unwrap())));
                    // The median-only and quartile bounds can coincide on small archives.
                    let query = (lo, hi, n, last);
                    if let Some(previous) = ids.insert(hash.as_str().unwrap().to_owned(), query) {
                        assert_eq!(previous, query);
                    }
                    queries.insert(query);
                    assert_eq!(ids.len(), queries.len());
                    for (i, (name, widths)) in lanes.iter().enumerate() {
                        let lane = if *name == "source" {
                            let src = &s["sources"][i];
                            assert_eq!(src["source"], i + 1);
                            for k in ["fromId", "toId", "contextSha256"] {
                                assert_eq!(src[k], r["sources"][i][k]);
                            }
                            src
                        } else {
                            if *name == "coincidence" {
                                assert_eq!(s[*name]["contextSha256"], r[*name]["contextSha256"]);
                            }
                            &s[*name]
                        };
                        // Independent criterion: a candidate survives iff fewer than N
                        // other matches precede it (or follow it for the tail).
                        let fits = |w: u128| lo.is_none_or(|l| l <= w) && hi.is_none_or(|h| w <= h);
                        let mut numbers = Vec::new();
                        let mut total = 0u128;
                        let mut eligible = 0;
                        for (j, &w) in widths.iter().enumerate() {
                            if !fits(w) {
                                continue;
                            }
                            eligible += 1;
                            let others = widths.iter().enumerate().filter(|&(at, &width)| fits(width) && if last { at > j } else { at < j }).count();
                            if others < n {
                                numbers.push(j + 1);
                                total += w;
                            }
                        }
                        retained += numbers.len();
                        empty += usize::from(numbers.is_empty());
                        non_prefix += usize::from(numbers.first().is_some_and(|&num| num != 1));
                        assert_eq!(lane["originalCount"], widths.len());
                        assert_eq!(lane["eligibleCount"], eligible);
                        assert_eq!(lane["count"], numbers.len());
                        assert_eq!(lane["numbers"], json!(numbers), "{tag} {i} {end:?} {n} {lo:?} {hi:?}");
                        assert_eq!(lane["totalNs"], total.to_string());
                    }
                }
            }
        }
        eprintln!(
            "ORDINAL {tag} cases=48 lanes={} comparisons={} retained={retained} empty={empty} non_prefix={non_prefix} identities={}",
            lanes.len(),
            48 * lanes.len(),
            ids.len()
        );
    }
}

#[test]
#[ignore = "requires P2ay ISS archives"]
fn ordinal_replay_binds_direction_bounds_and_full_partition() {
    let (tag, pin) = PINNED[4];
    let raw = read(tag, pin);
    let mut file: Value = serde_json::from_slice(&raw).unwrap();
    let capture = std::sync::Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(capture.clone());
    let limit = IntervalLimit::new(IntervalEnd::Last, 2).unwrap();
    let bounds = DurationFilter::new(Some(600_000_000_000), Some(3_600_000_000_000)).unwrap();
    let value = selected_intervals(&raw, pin, limit, Some(bounds)).unwrap();
    let encode = |v: &Value| {
        let bytes = serde_json::to_vec(v).unwrap();
        let digest = format!("{:x}", Sha256::digest(&bytes));
        (bytes, digest)
    };
    file["intervalReport"]["durationSelection"] = selected_durations(&raw, pin, bounds).unwrap();
    let (duration_bytes, sha) = encode(&file);
    assert_eq!(selected_intervals(&duration_bytes, &sha, limit, Some(bounds)), Some(value.clone()));
    file["intervalReport"]["ordinalSelection"] = value.clone();
    let (selected, sha) = encode(&file);
    assert_eq!(selected_intervals(&selected, &sha, limit, Some(bounds)), Some(value));
    assert!(selected_intervals(&selected, &sha, limit, None).is_none());
    assert!(selected_intervals(&selected, pin, limit, Some(bounds)).is_none());
    for wrong in [IntervalLimit::new(IntervalEnd::First, 2), IntervalLimit::new(IntervalEnd::Last, 3)] {
        assert!(selected_intervals(&selected, &sha, wrong.unwrap(), Some(bounds)).is_none());
    }
    for key in [
        "/sources/0/contextSha256",
        "/sources/0/eligibleCount",
        "/any/numbers",
        "/all/count",
        "/gaps/totalNs",
        "/coincidence/contextSha256",
        "/evidence/proofSha256",
        "/minimumDurationNs",
        "/lastIntervals",
    ] {
        let mut altered = file.clone();
        let cut = &mut altered["intervalReport"]["ordinalSelection"];
        *cut.pointer_mut(key).unwrap() = Value::Null;
        cut.as_object_mut().unwrap().remove("contextSha256");
        cut.sort_all_objects();
        cut["contextSha256"] = json!(encode(cut).1);
        let (bad, pin) = encode(&altered);
        assert!(checked_durations(&bad, &pin).is_none(), "{key}");
        assert!(selected_durations(&bad, &pin, bounds).is_none(), "{key}");
    }
    for key in ["durationSelection", "transitions", "gaps"] {
        let mut partial = file.clone();
        partial["intervalReport"].as_object_mut().unwrap().remove(key);
        let (bad, sha) = encode(&partial);
        assert!(selected_intervals(&bad, &sha, limit, Some(bounds)).is_none());
    }
    let records = capture.0.lock().unwrap();
    for error in [false, true] {
        assert!(records.iter().any(|r| r["function"] == "compute_api::durations::selected_intervals" && r["error"] == error));
    }
}
