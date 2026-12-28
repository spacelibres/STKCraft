use super::*;
use stkcraft_compute_api::timeline::durations::{DurationFilter, checked_durations, selected_durations};

// Compute reference widths from the original endpoints and group rows by
// directed solve identity, never by track color or display position.
pub(super) fn widths(file: &Value) -> Vec<(&str, Vec<u128>)> {
    let r = &file["intervalReport"];
    let mut reference = Vec::new();
    for s in r["sources"].as_array().unwrap() {
        let t = file["tracks"].as_array().unwrap().iter().find(|t| t["stateContext"]["access"]["contextSha256"] == s["contextSha256"]).unwrap();
        let events = t["stateContext"]["access"]["events"].as_array().unwrap();
        let list = events.iter().map(|v| u128::try_from(ns(&v["stop"]["tai"]["estimate"]) - ns(&v["start"]["tai"]["estimate"])).unwrap()).collect();
        reference.push(("source", list));
    }
    for name in ["any", "all", "gaps", "coincidence"] {
        if let Some(lane) = r.get(name) {
            let list = lane["windows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    let offset = |k: &str| v[k].as_str().unwrap().parse::<i128>().unwrap();
                    u128::try_from(offset("endOffsetNs") - offset("startOffsetNs")).unwrap()
                })
                .collect();
            reference.push((name, list));
        }
    }
    reference
}

#[test]
#[ignore = "requires the five original P2ay ISS results and independent pins"]
fn actual_widths_and_adjacent_nanoseconds_select_the_original_rows() {
    for (tag, pin) in PINNED {
        let data = read(tag, pin);
        let file: Value = serde_json::from_slice(&data).unwrap();
        let r = &file["intervalReport"];
        let rows = widths(&file);
        let unique: BTreeSet<_> = rows.iter().flat_map(|(_, w)| w.iter().copied()).collect();
        let mut ids = BTreeSet::new();
        let mut empty = 0usize;
        let mut matched = 0usize;
        for &width in &unique {
            for (lo, hi) in [(Some(width), Some(width)), (Some(width), None), (None, Some(width)), (Some(width + 1), None), (None, Some(width - 1))] {
                let filter = DurationFilter::new(lo, hi).unwrap();
                let mut s = selected_durations(&data, pin, filter).unwrap();
                assert_eq!(s["sourceSetSha256"], r["sourceSetSha256"]);
                assert_eq!(s["sources"].as_array().unwrap().len(), r["sources"].as_array().unwrap().len());
                assert_eq!(s.get("coincidence").is_some(), r.get("coincidence").is_some());
                assert_eq!(s.get("minimumDurationNs").cloned(), lo.map(|n| json!(n.to_string())));
                assert_eq!(s.get("maximumDurationNs").cloned(), hi.map(|n| json!(n.to_string())));
                assert_eq!(s["evidence"]["algorithmStatus"], "unproved");
                let hash = s.as_object_mut().unwrap().remove("contextSha256").unwrap();
                assert_eq!(hash, format!("{:x}", Sha256::digest(serde_json::to_vec(&s).unwrap())));
                ids.insert(hash.as_str().unwrap().to_owned());
                for (idx, (lane, widths)) in rows.iter().enumerate() {
                    let actual = if *lane == "source" {
                        let a = &s["sources"][idx];
                        assert_eq!(a["source"], idx + 1);
                        for k in ["contextSha256", "fromId", "toId"] {
                            assert_eq!(a[k], r["sources"][idx][k]);
                        }
                        a
                    } else {
                        if *lane == "coincidence" {
                            assert_eq!(s[*lane]["contextSha256"], r[*lane]["contextSha256"]);
                        }
                        &s[*lane]
                    };
                    let mut sum = 0u128;
                    let mut indices = Vec::new();
                    for (i, &w) in widths.iter().enumerate() {
                        if lo.is_some_and(|n| w < n) || hi.is_some_and(|n| w > n) {
                            continue;
                        }
                        indices.push(i + 1);
                        sum += w;
                    }
                    if lo == hi {
                        matched += indices.len();
                    }
                    if indices.is_empty() {
                        empty += 1;
                    }
                    assert_eq!(actual["numbers"], json!(indices), "{tag} {lane} {lo:?} {hi:?}");
                    assert_eq!(actual["count"], indices.len());
                    assert_eq!(actual["originalCount"], widths.len());
                    assert_eq!(actual["totalNs"], sum.to_string());
                }
            }
        }
        assert_eq!(matched, rows.iter().map(|(_, v)| v.len()).sum::<usize>());
        assert!(empty > 0);
        assert_eq!(data, serde_json::to_vec(&file).unwrap());
        println!(
            "FILTER {tag} lanes={} widths={} requests={} identities={} matched={matched} empty_lanes={empty}",
            rows.len(),
            unique.len(),
            unique.len() * 5,
            ids.len()
        );
    }
}

#[test]
#[ignore = "requires the original P2ay Europe result and independent pin"]
fn reject_changed_indices_even_if_rehashed() {
    let (tag, pin) = PINNED[3];
    let bytes = read(tag, pin);
    let mut file: Value = serde_json::from_slice(&bytes).unwrap();
    let filter = DurationFilter::new(Some(1), None).unwrap();
    let selected = selected_durations(&bytes, pin, filter).unwrap();
    file["intervalReport"]["durationSelection"] = selected.clone();
    let encode = |f: &Value| {
        let data = serde_json::to_vec(f).unwrap();
        let digest = format!("{:x}", Sha256::digest(&data));
        (data, digest)
    };
    let (data, digest) = encode(&file);
    assert_eq!(selected_durations(&data, &digest, filter), Some(selected));
    assert!(checked_durations(&data, &digest).is_some());
    assert!(selected_durations(&data, &digest, DurationFilter::new(Some(2), None).unwrap()).is_none());
    assert!(selected_durations(&data, pin, filter).is_none());
    for key in [
        "/sources/0/fromId",
        "/sources/0/contextSha256",
        "/sources/0/source",
        "/coincidence/contextSha256",
        "/sourceSetSha256",
        "/any/numbers/0",
        "/any/totalNs",
        "/gaps/count",
        "/evidence/proofSha256",
        "/minimumDurationNs",
    ] {
        let mut copy = file.clone();
        let selection = &mut copy["intervalReport"]["durationSelection"];
        *selection.pointer_mut(key).unwrap() = Value::Null;
        selection.as_object_mut().unwrap().remove("contextSha256");
        selection["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(&selection).unwrap())));
        let (data, digest) = encode(&copy);
        assert!(checked_durations(&data, &digest).is_none(), "{key}");
    }
}
