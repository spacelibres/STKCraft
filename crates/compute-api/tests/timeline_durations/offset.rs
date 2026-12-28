//! Check schedules against split-TAI event estimates. No visibility is
//! inferred outside the domain or at the translated times.
use super::*;
use stkcraft_compute_api::timeline::{
    durations::{
        checked_difference, checked_durations, checked_grouping, checked_schedule, checked_time_offset, selected_schedule, selected_time_offset,
    },
    transitions::{
        ScheduleStatus,
        offset::{TimeOffset, source_queries},
    },
};

#[test]
fn fixed_offset_requests_are_canonical_and_pinned() {
    let pin = PINNED[0].1;
    assert_eq!(source_queries(&json!({})), Ok((None, None)));
    for ns in [i128::MIN, -1, 0, 1, i128::MAX] {
        let args = json!({"offsetSource":1,"timeOffsetNs":ns.to_string(),"expectedSourceSetSha256":pin});
        assert_eq!(source_queries(&args), Ok((None, Some(TimeOffset::new(1, ns, pin).unwrap()))));
    }
    let args = json!({"offsetSource":1,"timeOffsetNs":"0","expectedSourceSetSha256":pin});
    for value in [
        json!(""),
        json!("+1"),
        json!("-0"),
        json!("00"),
        json!("-01"),
        json!(" 1"),
        json!(1),
        json!("1.0"),
        json!("1e0"),
        json!("170141183460469231731687303715884105728"),
        json!("-170141183460469231731687303715884105729"),
        json!("0".repeat(1000)),
        Value::Null,
    ] {
        let mut bad = args.clone();
        bad["timeOffsetNs"] = value;
        assert!(source_queries(&bad).is_err());
    }
    for value in [json!(0), json!(9), json!(u64::MAX), json!(-1), json!("1"), json!(1.2), Value::Null] {
        let mut bad = args.clone();
        bad["offsetSource"] = value;
        assert!(source_queries(&bad).is_err());
    }
    for k in ["leftSource", "rightSource"] {
        let mut bad = args.clone();
        bad[k] = json!(1);
        assert!(source_queries(&bad).is_err());
    }
    for k in ["offsetSource", "timeOffsetNs", "expectedSourceSetSha256"] {
        let mut bad = args.clone();
        bad.as_object_mut().unwrap().remove(k);
        assert!(source_queries(&bad).is_err());
    }
    assert!(TimeOffset::new(1, 0, &pin.to_uppercase()).is_none());
    assert!(TimeOffset::new(1, 0, &pin[1..]).is_none());
    assert!(checked_time_offset(&[], pin, &args).is_none());
    assert!(selected_time_offset(&[], pin, &TimeOffset::new(1, 0, pin).unwrap()).is_none());
}

fn compare_schedule(file: &Value, number: usize, d: i128, index: &Value) -> [usize; 5] {
    let report = &file["intervalReport"];
    let source = &report["sources"][number - 1];
    let events = super::difference::rows(file, source);
    let changes = report["transitions"]["changes"].as_array().unwrap();
    let ctx = &file["tracks"][0]["stateContext"];
    let epoch = ns(&report["epochTai"]);
    let (lo, hi) = (ns(&ctx["startTai"]) - epoch, ns(&ctx["stopTai"]) - epoch);
    assert_eq!(index["domainStartNs"], lo.to_string());
    assert_eq!(index["domainStopNs"], hi.to_string());
    assert_eq!(index["offsetSource"], number);
    assert_eq!(index["timeOffsetNs"], d.to_string());
    assert_eq!(index["sourceSetSha256"], report["sourceSetSha256"]);
    assert_eq!(index["scope"], "scheduleOnly");
    for key in ["fromId", "toId", "contextSha256"] {
        assert_eq!(index["source"][key], source[key]);
    }
    let rows = index["rows"].as_array().unwrap();
    assert_eq!(rows.len(), events.len());
    let mut stats = [0; 5];
    let mut previous = lo;
    let mut total = 0;
    for (j, (&(x, y), r)) in events.iter().zip(rows).enumerate() {
        assert_eq!(r["number"], j + 1);
        for (key, t) in [("sourceStartChange", x), ("sourceStopChange", y)] {
            let change = r[key].as_u64().unwrap() as usize;
            assert_eq!(changes[change - 1]["offsetNs"], t.to_string());
        }
        let tick = |key: &str| r[key].as_str().unwrap().parse::<i128>().unwrap();
        let raw = (tick("shiftedStartNs"), tick("shiftedStopNs"));
        assert_eq!((raw.0 - d, raw.1 - d), (x, y));
        assert_eq!(raw.1 - raw.0, y - x);
        // Invert the displacement on the domain instead of shifting the
        // input. Partition at all four endpoints and test membership.
        let cut = BTreeSet::from([lo - d, hi - d, x, y]).into_iter().collect::<Vec<_>>();
        let hits = cut.windows(2).filter(|w| x <= w[0] && w[0] < y && lo <= w[0] + d && w[0] + d < hi).collect::<Vec<_>>();
        let v = &r["window"];
        if hits.is_empty() {
            assert!(v.is_null());
            let before = y <= lo - d;
            assert!(before || x >= hi - d);
            assert_eq!(r["status"], if before { "beforeDomain" } else { "afterDomain" });
            stats[if before { 0 } else { 1 }] += 1;
        } else {
            assert_eq!(hits.len(), 1);
            let (a, b) = (hits[0][0] + d, hits[0][1] + d);
            assert!(previous <= a && a < b && b <= hi);
            assert_eq!(v["startOffsetNs"], a.to_string());
            assert_eq!(v["stopOffsetNs"], b.to_string());
            assert_eq!(v["durationNs"], (b - a).to_string());
            previous = b;
            total += b - a;
            let k = if a - d != x {
                2
            } else if b - d != y {
                3
            } else {
                4
            };
            stats[k] += 1;
            assert_eq!(r["status"], ["clippedStart", "clippedStop", "inside"][k - 2]);
        }
    }
    assert_eq!(index["count"], stats[2..].iter().sum::<usize>());
    assert_eq!(index["totalNs"], total.to_string());
    if d == 0 {
        assert_eq!(source["totalNs"], index["totalNs"]);
    }
    stats
}

#[test]
#[ignore = "requires the P2ay ISS source archives"]
fn fixed_offsets_match_inverse_domain_on_real_iss_events() {
    let mut tested = 0;
    for (tag, pin) in PINNED {
        let raw = read(tag, pin);
        let file: Value = serde_json::from_slice(&raw).unwrap();
        let r = &file["intervalReport"];
        let source_set = r["sourceSetSha256"].as_str().unwrap();
        let ctx = &file["tracks"][0]["stateContext"];
        let epoch = ns(&r["epochTai"]);
        let (lo, hi) = (ns(&ctx["startTai"]) - epoch, ns(&ctx["stopTai"]) - epoch);
        for (i, s) in r["sources"].as_array().unwrap().iter().enumerate() {
            let events = super::difference::rows(&file, s);
            let mut shifts = BTreeSet::from([0, -1, 1, lo - hi, hi - lo]);
            for &(a, b) in &events {
                // Exact contact, intact alignment and a one-nanosecond
                // residual at either boundary of a real detected interval.
                shifts.extend([lo - b, lo - b + 1, lo - a, hi - b, hi - a - 1, hi - a]);
            }
            for d in shifts {
                let q = TimeOffset::new(i + 1, d, source_set).unwrap();
                let v = selected_time_offset(&raw, pin, &q).unwrap();
                compare_schedule(&file, i + 1, d, &v);
                tested += 1;
            }
        }
    }
    println!("INVERSE {tested} source/offset cases");
}

#[test]
#[ignore = "requires the 95 P2bs Rust/MCP replies and the original P2ay ISS files"]
fn fixed_offset_captures_match_the_original_event_partitions() {
    let root = PathBuf::from(env::var_os("STKCRAFT_P2BS_DIR").unwrap());
    let mut batch = Sha256::new();
    let mut cases = 0;
    for (tag, pin) in PINNED {
        let parent: Value = serde_json::from_slice(&read(tag, pin)).unwrap();
        let r = &parent["intervalReport"];
        let ctx = &parent["tracks"][0]["stateContext"];
        let epoch = ns(&r["epochTai"]);
        let (lo, hi) = (ns(&ctx["startTai"]) - epoch, ns(&ctx["stopTai"]) - epoch);
        for (i, s) in r["sources"].as_array().unwrap().iter().enumerate() {
            let n = i + 1;
            let events = super::difference::rows(&parent, s);
            let shifts = match (events.first(), events.last()) {
                (Some(&(x, _)), Some(&(_, y))) => [0, lo - x - 1, hi - y + 1, lo - y, hi - x],
                _ => [0, -1, 1, lo - hi, hi - lo],
            };
            for (j, d) in shifts.into_iter().enumerate() {
                let name = format!("{tag}-{n}-{j}.json");
                let raw = fs::read(root.join(&name)).unwrap();
                let digest = Sha256::digest(&raw);
                batch.update(name);
                batch.update(digest);
                let mut params = json!({"name":parent["view"]["name"],"includeTransitions":true,
                    "offsetSource":n,"timeOffsetNs":d.to_string(),"expectedSourceSetSha256":r["sourceSetSha256"]});
                if tag != "plain" {
                    params["anchorId"] = json!(1);
                    params["minimumObjects"] = json!(2);
                }
                let index = checked_time_offset(&raw, &format!("{digest:x}"), &params).unwrap();
                compare_schedule(&parent, n, d, &index);
                let view = checked_schedule(&raw, &format!("{digest:x}"), &params).unwrap();
                assert_eq!(view.source, n);
                assert_eq!(view.offset, d);
                assert_eq!(view.digest, index["contextSha256"]);
                assert_eq!(view.identity.context_sha256, s["contextSha256"]);
                let tracks = parent["tracks"].as_array().unwrap();
                let ordered = tracks
                    .iter()
                    .rev()
                    .map(|t| (t["stateContext"]["access"]["contextSha256"].as_str().unwrap(), t["windows"].as_array().unwrap().len()));
                let at = view.track_index(ordered).unwrap();
                let windows = tracks.iter().rev().nth(at).unwrap()["windows"].as_array().unwrap();
                assert_eq!(view.rows.len(), windows.len());
                assert_eq!(view.rows.len(), events.len());
                for (k, row) in view.rows.iter().enumerate() {
                    assert_eq!(row.number, k + 1);
                    let w = &index["rows"][k];
                    for (side, key, minute, tick) in
                        [(0, "sourceStartChange", "startMinutes", events[k].0), (1, "sourceStopChange", "endMinutes", events[k].1)]
                    {
                        let edge = row.original[side];
                        assert_eq!(edge.change, w[key]);
                        assert_eq!(edge.offset_ns, tick);
                        assert_eq!(edge.minutes.to_bits(), windows[k][minute].as_f64().unwrap().to_bits());
                        assert_eq!(row.shifted[side], tick + d);
                    }
                    assert_eq!(
                        match row.status {
                            ScheduleStatus::Inside => "inside",
                            ScheduleStatus::ClippedStart => "clippedStart",
                            ScheduleStatus::ClippedStop => "clippedStop",
                            ScheduleStatus::BeforeDomain => "beforeDomain",
                            ScheduleStatus::AfterDomain => "afterDomain",
                        },
                        w["status"]
                    );
                    assert_eq!(row.retained.is_none(), w["window"].is_null());
                    if let Some(span) = row.retained {
                        assert_eq!(span.start_ns.to_string(), w["window"]["startOffsetNs"]);
                        assert_eq!(span.stop_ns.to_string(), w["window"]["stopOffsetNs"]);
                        assert_eq!(span.width_ns.to_string(), w["window"]["durationNs"]);
                    }
                }
                let mut file: Value = serde_json::from_slice(&raw).unwrap();
                assert_eq!(file["intervalReport"].as_object_mut().unwrap().remove("fixedTimeOffset"), Some(index));
                assert_eq!(file, parent);
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 95);
    assert_eq!(format!("{:x}", batch.finalize()), "0c554e5f150c81f8be67d00684c316dca26b9a7ef25f84a047f153b915ef4995");
}

#[test]
#[ignore = "requires the P2bs combined ISS capture and P2ay Europe parent"]
fn offset_replay_rejects_changed_intent_rehashed_tampering_and_overflow() {
    let pin = "b337820608c96fb3b6a3ad516e00bc4d97340be9b80009bd4403367845a41a37";
    let bytes = fs::read(PathBuf::from(env::var_os("STKCRAFT_P2BS_DIR").unwrap()).join("joined.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), pin);
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    let parent = PINNED[3].1;
    let raw = read("europe", parent);
    let source = checked_durations(&raw, parent).unwrap().source_set_sha256;
    let args = json!({"name":"Europe","includeTransitions":true,"anchorId":1,"minimumObjects":2,
        "offsetSource":2,"timeOffsetNs":"-1","leftSource":1,"rightSource":2,"expectedSourceSetSha256":source,
        "keepGapsAtLeastNs":"5143532409668","minimumDurationNs":"1","lastIntervals":2});
    let log = std::sync::Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(log.clone());
    let schedule = checked_time_offset(&bytes, pin, &args).unwrap();
    let shift = source_queries(&args).unwrap().1.unwrap();
    let view = checked_schedule(&bytes, pin, &args).unwrap();
    assert_eq!(selected_schedule(&raw, parent, &shift), Some(view.clone()));
    assert!(checked_schedule(&raw, parent, &args).is_none());
    assert!(checked_schedule(&bytes, parent, &args).is_none());
    assert!(selected_schedule(&raw, parent, &TimeOffset::new(2, 1, pin).unwrap()).is_none());
    let mut bindings: Vec<_> = data["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["stateContext"]["access"]["contextSha256"].as_str().unwrap(), t["windows"].as_array().unwrap().len()))
        .collect();
    let chosen = view.track_index(bindings.iter().copied()).unwrap();
    let other = (chosen + 1) % bindings.len();
    let mut incomplete = bindings.clone();
    incomplete.remove(other);
    assert_eq!(view.track_index(incomplete), None);
    bindings[other].1 += 1;
    assert_eq!(view.track_index(bindings.iter().copied()), None);
    bindings[other] = bindings[chosen];
    assert_eq!(view.track_index(bindings), None);
    let mut missing = data.clone();
    missing["intervalReport"]["fixedTimeOffset"]["rows"].as_array_mut().unwrap().pop().unwrap();
    let broken = serde_json::to_vec(&missing).unwrap();
    assert!(checked_schedule(&broken, &format!("{:x}", Sha256::digest(&broken)), &args).is_none());
    assert_eq!(selected_time_offset(&raw, parent, &shift), Some(schedule.clone()));
    assert_eq!(selected_time_offset(&bytes, pin, &shift), Some(schedule));
    assert!(checked_time_offset(&raw, parent, &args).is_none());
    assert!(checked_time_offset(&bytes, parent, &args).is_none());
    assert!(selected_time_offset(&bytes, pin, &TimeOffset::new(2, 0, &source).unwrap()).is_none());
    assert!(selected_time_offset(&raw, parent, &TimeOffset::new(2, i128::MAX, &source).unwrap()).is_none());
    assert!(selected_time_offset(&raw, parent, &TimeOffset::new(2, 1, pin).unwrap()).is_none());
    assert!(TimeOffset::new(0, 0, &source).is_none());
    assert!(source_queries(&json!({"timeOffsetNs":"private-draft","offsetSource":1,"expectedSourceSetSha256":source})).is_err());
    assert!(checked_grouping(&bytes, pin, &args, &source).is_some());
    assert!(checked_difference(&bytes, pin, &args).is_some());
    for key in args.as_object().unwrap().keys() {
        let mut wrong = args.clone();
        wrong.as_object_mut().unwrap().remove(key);
        assert!(checked_time_offset(&bytes, pin, &wrong).is_none(), "{key}");
    }
    for (k, v) in [("offsetSource", json!(1)), ("timeOffsetNs", json!("1")), ("expectedSourceSetSha256", json!(pin)), ("extra", json!(true))] {
        let mut wrong = args.clone();
        wrong[k] = v;
        assert!(checked_time_offset(&bytes, pin, &wrong).is_none());
        assert!(checked_difference(&bytes, pin, &wrong).is_none());
        assert!(checked_grouping(&bytes, pin, &wrong, &source).is_none());
    }
    for path in [
        "/offsetSource",
        "/timeOffsetNs",
        "/sourceSetSha256",
        "/source/contextSha256",
        "/domainStopNs",
        "/rows/0/sourceStartChange",
        "/rows/0/sourceStopChange",
        "/rows/0/shiftedStartNs",
        "/rows/0/shiftedStopNs",
        "/rows/0/window/startOffsetNs",
        "/rows/0/window/durationNs",
        "/rows/0/number",
        "/rows/0/status",
        "/count",
        "/totalNs",
        "/scope",
        "/algorithmStatus",
        "/evidence/proofSha256",
        "/evidence/rustSourceSha256",
    ] {
        let mut bad = data.clone();
        let index = &mut bad["intervalReport"]["fixedTimeOffset"];
        let v = index.pointer_mut(path).unwrap();
        *v = if v.is_number() { json!(999) } else { json!("999") };
        index.as_object_mut().unwrap().remove("contextSha256");
        index.sort_all_objects();
        index["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(index).unwrap())));
        let wire = serde_json::to_vec(&bad).unwrap();
        let digest = format!("{:x}", Sha256::digest(&wire));
        assert!(checked_durations(&wire, &digest).is_none(), "{path}");
        assert!(checked_time_offset(&wire, &digest, &args).is_none(), "{path}");
        assert!(checked_schedule(&wire, &digest, &args).is_none(), "{path}");
    }
    let records = log.0.lock().unwrap();
    for name in [
        "durations::checked_schedule",
        "durations::selected_schedule",
        "durations::checked_time_offset",
        "durations::selected_time_offset",
        "Transitions::fixed_time_offset",
        "TimeOffset::new",
        "timeline::source_queries",
    ] {
        for error in [true, false] {
            assert!(records.iter().any(|r| r["function"] == format!("compute_api::{name}") && r["error"] == error), "{name} {error}");
        }
    }
    assert!(!serde_json::to_string(&*records).unwrap().contains("private-draft"));
}
