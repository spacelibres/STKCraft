use super::*;
use crate::timeline::evidence::BoundaryEvidence;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Capture(Mutex<Vec<Value>>);

impl stkcraft_trace::Sink for Capture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, event: &'static str, fields: Value) {
        if event == "function.result" {
            self.0.lock().unwrap().push(fields);
        }
    }
}

// P2ay europe.json 715bbfd1b712caefa66d0504900d2eded2df0850e324bd60c8e382cf175f5813.
// All seven original Any rows, before grouping or paging. Reversing and
// duplicating a row below tests rejection, never event detection accuracy.
#[test]
fn europe_positive_gap_neighbors_and_order() {
    use gap_extrema::GapSummary;
    let rows = [
        (48942276763916_i128, 49540997772217_i128),
        (54684530181885, 55388236541748),
        (60462508392334, 61196862030029),
        (66296797943115, 67023894195557),
        (72119864959717, 72897957000732),
        (77930148468018, 78701307220459),
        (83817418670654, 84252400360107),
    ];
    let capture = Arc::new(Capture::default());
    let _trace = stkcraft_trace::install(capture.clone());
    let summary = GapSummary::from_intervals(rows).unwrap();
    assert_eq!((summary.interval_count, summary.count, summary.total_ns), (7, 6, 30562013854981));
    let wire = summary.as_json();
    assert_eq!(
        wire["shortest"],
        json!({"before":5,"after":6,"startOffsetNs":"72897957000732","stopOffsetNs":"77930148468018","durationNs":"5032191467286"})
    );
    assert_eq!(
        wire["longest"],
        json!({"before":1,"after":2,"startOffsetNs":"49540997772217","stopOffsetNs":"54684530181885","durationNs":"5143532409668"})
    );
    let single = GapSummary::from_intervals([rows[0]]).unwrap();
    assert_eq!(single.as_json(), json!({"intervalCount":1,"count":0,"totalNs":"0","longest":null,"shortest":null}));
    assert!(GapSummary::from_intervals(rows.into_iter().rev()).is_none());
    assert!(GapSummary::from_intervals([rows[0], rows[0]]).is_none());
    assert!(GapSummary::from_intervals([(rows[0].0, rows[0].0)]).is_none());
    let records = capture.0.lock().unwrap();
    for error in [false, true] {
        assert!(records.iter().any(|r| r["function"] == "compute_api::GapSummary::from_intervals" && r["error"] == error));
    }
    assert!(records.iter().any(|r| r["function"] == "compute_api::GapSummary::as_json" && r["output"]["count"] == 6));
}

// Project only the checked inputs of P2aw clip.json, SHA-256
// 794b41af9924aee1b6b939274d4a30a446426915c460f5f94dd40cd56b235f96.
// GRZL and both MATM filters span the full range. Hidden ZIML rises inside.
#[test]
fn clipped_iss_group_preserves_directions_distinct_votes_and_domain_limits() {
    let capture = Arc::new(Capture::default());
    let _trace = stkcraft_trace::install(capture.clone());
    let epoch = Epoch::from_tai_nanoseconds(850_910_405_000_000_000);
    let tai = |offset| Epoch::from_tai_nanoseconds(epoch.tai_nanoseconds() + offset);
    let limit = |minutes, offset| BoundaryEvidence {
        estimate_minutes: minutes,
        tai: [tai(offset); 3],
        width_ns: 0,
        radius_ns: None,
        failed_conditions: vec![],
        constraint_indices: vec![],
    };
    let stop = limit(819., 49_140_000_000_000);
    let full = [WindowEvidence {
        start: limit(818., 49_080_000_000_000),
        stop: stop.clone(),
        min_ns: 60_000_000_000,
        estimate_ns: 60_000_000_000,
        max_ns: 60_000_000_000,
    }];
    let rise = 818.312370300293;
    let partial = [WindowEvidence {
        start: BoundaryEvidence {
            estimate_minutes: rise,
            tai: [49_098_741_760_254, 49_098_742_218_018, 49_098_742_675_781].map(tai),
            width_ns: 915_527,
            radius_ns: Some(457_764),
            failed_conditions: vec!["fromMask"],
            constraint_indices: vec![],
        },
        stop,
        min_ns: 41_257_324_219,
        estimate_ns: 41_257_781_982,
        max_ns: 41_258_239_746,
    }];
    let mut inputs = [
        (2, "5625d31a0d145155e9d30f32290b895db8ef605598791cac5b8a63a5ec79b618", &full),
        (3, "cf3e81d5eb03ae2575c127bb447a1d4d6e5e5ce427469931c641df934b580df3", &partial),
        (4, "4c2f1d296ccecfd39ba0085be77909aac9121b931cdb41e0c694a2a35e4a5bc7", &full),
        (4, "a481f18e9fb8918e2a31cd901e95f7ff4278393d32b8c116ec1d728e476216f6", &full),
    ]
    .map(|(from_id, digest, events)| Input { source: Source { from_id, to_id: 1, context_sha256: digest.into() }, events });
    let range = (818., 819.);
    let check = |tracks: &[Input<'_>], query| Transitions::check(epoch, range, tracks, query);
    let q = Some((1, 2));
    let result = check(&inputs, q).unwrap();
    inputs.reverse();
    assert_eq!(check(&inputs, q).unwrap(), result);
    let slice = result.window(818., 819.).unwrap();
    assert_eq!(slice.len(), 3);
    assert_eq!(slice[0].edges.len(), 3);
    assert_eq!(slice[0].before, None);
    assert_eq!(slice[0].after, Some(Coverage { tracks: 3, members: Some(vec![2, 4]) }));
    assert_eq!(slice[0].opens, [Lane::Any, Lane::Coincidence]);
    assert_eq!(slice[1].opens, [Lane::All]);
    assert!(slice[1].closes.is_empty());
    assert_eq!(slice[1].offset_ns, 49_098_742_218_018);
    assert_eq!(slice[1].before, slice[0].after);
    assert_eq!(slice[1].after, Some(Coverage { tracks: 4, members: Some(vec![2, 3, 4]) }));
    assert_eq!(result.source(&slice[1].edges[0]).unwrap().from_id, 3);
    assert_eq!(slice[2].after, None);
    assert_eq!(slice[2].edges.len(), 4);
    assert!(slice[2].edges.iter().all(|e| !e.start && e.clipped));
    assert_eq!(slice[2].closes, [Lane::Any, Lane::All, Lane::Coincidence]);
    assert_eq!(result.focus(818., 819., 818.5).unwrap().interior, Some((&slice[1], 1, 1)));
    assert!(result.focus(818., 819., 819.).is_none());
    assert!(result.window(rise, 818.).is_none());
    assert!(result.window(818.5, 819.).is_none());
    assert!(result.matches(Lane::All, [(rise, 819.)]));
    assert!(result.matches(Lane::Coincidence, [range]));
    assert!(result.matches(Lane::Gaps, []));
    assert!(!result.matches(Lane::Any, []));
    assert!(!result.matches(Lane::Any, [(818., rise)]));
    assert!(!result.matches(Lane::All, [range]));
    assert!(!result.matches(Lane::Gaps, [range]));
    assert!(check(&inputs, Some((1, 3))).unwrap().matches(Lane::Coincidence, [(rise, 819.)]));
    assert!(!check(&inputs, None).unwrap().matches(Lane::Coincidence, []));
    let wire = result.as_json();
    assert_eq!(wire["changes"][1]["edges"][0], json!({"source":2,"window":1,"side":"start","clipped":false}));
    assert_eq!(wire["changes"][1]["offsetNs"], "49098742218018");
    assert_eq!(wire["changes"][1]["opens"], json!(["all"]));
    assert!(!wire.to_string().contains("radius"));
    // Same directed solves and threshold as P2ay clip.json. A width equal
    // to the partial ZIML pass selects the all lane, not the full union.
    let source_set = "9ea3265261a78985b6fd8c4f605db069cdd238bb647c6884c691c01daf2ea752";
    let query_id = "41807f7b787637016d8c5add170c50ccad71063421c6646200487e45cc0ea4df";
    // P2ay clip has a single common pass and no uncovered time.
    let extrema = result.interval_extrema(source_set, Some(query_id)).unwrap();
    let gaps = result.gap_extrema(source_set, Some(query_id)).unwrap();
    assert_eq!(gaps["sources"][1]["count"], 0);
    assert_eq!(gaps["gaps"], json!({"count":0,"totalNs":"0","intervalCount":0,"longest":null,"shortest":null}));
    assert_eq!(gaps["coincidence"]["contextSha256"], query_id);
    assert!(result.gap_extrema(source_set, None).is_none());
    assert!(result.gap_extrema("untrusted", Some(query_id)).is_none());
    let common = &extrema["all"];
    assert_eq!(common["span"]["durationNs"], "41257781982");
    assert_eq!(common["longest"], common["shortest"]);
    assert_eq!(common["longest"]["number"], 1);
    assert_eq!(extrema["sources"][1]["shortest"]["startOffsetNs"], "49098742218018");
    assert_eq!(extrema["gaps"]["count"], 0);
    for k in ["span", "shortest", "longest", "interiorGapNs"] {
        assert_eq!(extrema["gaps"].get(k), Some(&Value::Null));
    }
    assert!(result.interval_extrema(source_set, None).is_none());
    assert!(result.interval_extrema("untrusted", Some(query_id)).is_none());
    let rise_tick = slice[1].offset_ns;
    let stop_tick = slice[2].offset_ns;
    assert!(extrema::IntervalSummary::from_intervals([(stop_tick, rise_tick)]).is_none());
    assert!(extrema::IntervalSummary::from_intervals([(rise_tick, stop_tick), (rise_tick, stop_tick)]).is_none());
    // P2bs clip-1-1: translate the complete first pass one ns earlier.
    let shift = offset::TimeOffset::new(1, -1, source_set).unwrap();
    let schedule = result.schedule(&shift, source_set).unwrap();
    assert_eq!(schedule.digest, "bec8f38c87e54d00524b52d4ee57f8a323004f08b825bfb0933319ec7cf227e5");
    assert_eq!(schedule.rows[0].status, ScheduleStatus::ClippedStart);
    assert_eq!(schedule.rows[0].original[1].change, 3);
    assert_eq!(schedule.rows[0].retained.unwrap().width_ns, 59_999_999_999);
    // In clip-2-0 the ZIML rise is between ticks. Seeking a converted tick
    // would lose the actual solver estimate, even though the ns still match.
    let zero = offset::TimeOffset::new(2, 0, source_set).unwrap();
    let ziml = result.schedule(&zero, source_set).unwrap();
    assert_eq!(ziml.digest, "26d6387f43e2632bdbc33c344dd7bd27948eadff4097956dc91581c2fafdda3e");
    let edge = ziml.rows[0].original[0];
    assert_eq!(edge.change, 2);
    assert_eq!(edge.offset_ns, 49_098_742_218_018);
    assert_eq!(edge.minutes.to_bits(), rise.to_bits());
    assert_ne!(edge.minutes, TimeSpan::from_nanoseconds(edge.offset_ns).seconds_f64() / 60.);
    let keys = inputs.iter().map(|t| (t.source.context_sha256.as_str(), t.events.len()));
    assert_eq!(schedule.track_index(keys.clone()), Some(3));
    assert_eq!(schedule.track_index(keys.clone().cycle()), None);
    assert_eq!(schedule.track_index(keys.skip(1)), None);
    assert!(result.schedule(&shift, query_id).is_none());
    let mut invalid = result.fixed_time_offset(&shift, source_set).unwrap();
    invalid["rows"][0]["sourceStartChange"] = json!(2);
    assert!(result.bind_schedule(&invalid).is_none());
    invalid["rows"][0]["sourceStartChange"] = json!(1);
    invalid["rows"][0]["sourceStopChange"] = json!(1);
    assert!(result.bind_schedule(&invalid).is_none());
    invalid["rows"][0]["sourceStopChange"] = json!(3);
    invalid["rows"][0]["number"] = json!(2);
    assert!(result.bind_schedule(&invalid).is_none());
    invalid["rows"] = json!([]);
    assert!(result.bind_schedule(&invalid).is_none());
    let args = json!({"leftSource":1,"rightSource":2,"expectedSourceSetSha256":source_set});
    let pair = difference::SourcePair::from_params(&args).unwrap().unwrap();
    let compared = result.difference(&pair, source_set).unwrap();
    assert_eq!(compared["contextSha256"], "414d5b60ad5fcf0051e60f3daeb36089794c71fb911270fefb99263d12982020");
    assert_eq!(
        compared["minus"]["windows"],
        json!([{"startOffsetNs":"49080000000000","stopOffsetNs":"49098742218018",
        "durationNs":"18742218018","startChange":1,"stopChange":2}])
    );
    assert_eq!(compared["xor"], compared["minus"]);
    assert_eq!(compared["reverseMinus"]["count"], 0);
    assert_eq!(compared, check(&inputs, None).unwrap().difference(&pair, source_set).unwrap());
    let matm = difference::SourcePair::new(3, 4, source_set).unwrap();
    let equal = result.difference(&matm, source_set).unwrap();
    assert_ne!(equal["operands"][0]["contextSha256"], equal["operands"][1]["contextSha256"]);
    assert_eq!(equal["xor"]["totalNs"], "0");
    assert!(difference::SourcePair::new(1, 1, source_set).is_none());
    assert!(difference::SourcePair::from_params(&json!({"leftSource":1,"rightSource":2,"expectedSourceSetSha256":"untrusted"})).is_err());
    assert!(result.difference(&pair, query_id).is_none());
    let params = json!({"minimumDurationNs":"41257781982","maximumDurationNs":"41257781982"});
    let filter = filter::DurationFilter::from_params(&params).unwrap().unwrap();
    let selected = result.duration_selection(filter, source_set, Some(query_id)).unwrap();
    assert_eq!(selected["all"]["numbers"], json!([1]));
    assert_eq!(selected["sources"][1]["numbers"], json!([1]));
    assert_eq!(selected["any"]["numbers"], json!([]));
    assert_eq!(selected["coincidence"]["numbers"], json!([]));
    assert_eq!(selected["gaps"]["originalCount"], 0);
    assert!(result.duration_selection(filter, "untrusted", Some(query_id)).is_none());
    assert!(result.duration_selection(filter, source_set, None).is_none());
    assert!(filter::DurationFilter::new(Some(2), Some(1)).is_none());
    assert!(filter::DurationFilter::from_params(&json!({"minimumDurationNs":"untrusted"})).is_err());
    assert!(filter.select([(0, 0)]).is_none());
    let limit = ordinal::IntervalLimit::from_params(&json!({"lastIntervals":1})).unwrap().unwrap();
    assert!(ordinal::IntervalLimit::from_params(&json!({"firstIntervals":0})).is_err());
    assert!(limit.select([(0, 0)], None).is_none());
    let rule = crate::timeline::groups::GapRule::KeepAtLeast(1);
    assert!(rule.group([], Some(filter), Some(limit)).is_some());
    assert!(rule.group([(0, 0)], None, None).is_none());
    use crate::timeline::groups::GapRule;
    assert_eq!(GapRule::from_params(&json!({"keepGapsAtLeastNs":"1"})).unwrap(), Some(rule));
    assert_eq!(GapRule::from_params(&json!({})).unwrap(), None);
    assert_eq!(GapRule::from_params(&json!({"keepGapsAtMostNs":u128::MAX.to_string()})).unwrap(), Some(GapRule::KeepAtMost(u128::MAX)));
    for invalid in [
        json!(null),
        json!(1),
        json!(false),
        json!("-1"),
        json!(""),
        json!("+1"),
        json!(" 1"),
        json!("00"),
        json!("1.0"),
        json!("1e1"),
        json!("340282366920938463463374607431768211456"),
    ] {
        assert!(GapRule::from_params(&json!({"keepGapsAtMostNs":invalid})).is_err());
    }
    assert!(GapRule::from_params(&json!({"keepGapsAtLeastNs":"0","keepGapsAtMostNs":"0"})).is_err());
    assert!(result.gap_grouping(rule, None, None, "untrusted", Some(query_id)).is_none());
    assert!(result.gap_grouping(rule, None, None, source_set, None).is_none());
    let grouped = result.gap_grouping(rule, Some(filter), Some(limit), source_set, Some(query_id)).unwrap();
    assert_eq!(grouped["sources"][1]["groups"][0]["numbers"], json!([1]));
    assert_eq!(grouped["any"]["groups"], json!([]));
    assert_eq!(grouped["coincidence"]["contextSha256"], query_id);
    assert_eq!(grouped["durationSelectionSha256"], selected["contextSha256"]);
    let tail = result.ordinal_selection(limit, Some(filter), source_set, Some(query_id)).unwrap();
    assert_eq!(grouped["ordinalSelectionSha256"], tail["contextSha256"]);
    assert_eq!(tail["sources"][1]["numbers"], json!([1]));
    assert_eq!(tail["all"]["totalNs"], "41257781982");
    assert_eq!(tail["any"]["eligibleCount"], 0);
    assert!(result.ordinal_selection(limit, None, "untrusted", Some(query_id)).is_none());
    assert!(result.ordinal_selection(limit, None, source_set, None).is_none());
    // Deliberate invalid inputs below are rejection tests only.
    assert!(result.source(&Edge { source: usize::MAX, number: 1, start: false, clipped: true }).is_none());
    assert!(check(&[], q).is_none());
    assert!(check(&inputs, Some((1, 4))).is_none());
    assert!(check(&inputs, Some((2, 1))).is_none());
    assert!(Transitions::check(epoch, (819., 818.), &inputs, q).is_none());
    assert!(Transitions::check(tai(1), range, &inputs, q).is_none());
    let oversized = vec![full[0].clone(); WINDOWS + 1];
    inputs[0].events = &oversized;
    assert!(check(&inputs, q).is_none());
    inputs[0].events = &full;
    std::mem::swap(&mut inputs[0].source.from_id, &mut inputs[0].source.to_id);
    assert!(check(&inputs, q).is_none());
    let records = capture.0.lock().unwrap();
    assert!(records.iter().any(|v| v["function"] == "compute_api::IntervalSummary::as_json" && v["output"]["count"] == 0));
    for method in [
        "DurationFilter::new",
        "DurationFilter::from_params",
        "DurationFilter::select",
        "Transitions::duration_selection",
        "IntervalLimit::new",
        "IntervalLimit::from_params",
        "IntervalLimit::select",
        "GapRule::group",
        "GapRule::from_params",
        "Transitions::gap_grouping",
        "SourcePair::new",
        "SourcePair::from_params",
        "Transitions::schedule",
        "Transitions::interval_extrema",
        "Transitions::gap_extrema",
        "Transitions::list_index",
        "IntervalSummary::from_intervals",
        "Transitions::bind_schedule",
        "Schedule::track_index",
        "Transitions::difference",
        "Transitions::ordinal_selection",
    ] {
        for error in [false, true] {
            assert!(records.iter().any(|r| r["function"] == format!("compute_api::{method}") && r["error"] == error), "{method} {error}");
        }
    }
    assert!(!serde_json::to_string(&*records).unwrap().contains("untrusted"));
    for method in ["check", "source", "focus", "window", "matches", "as_json"] {
        let name = format!("compute_api::transitions::{method}");
        let recorded = |error| {
            records.iter().any(|row| {
                row["function"] == name && row["input"].is_object() && row.get("output").is_some() && row["error"].as_bool().unwrap_or(false) == error
            })
        };
        assert!(recorded(false), "{method} success");
        if method != "as_json" {
            assert!(recorded(true), "{method} failure");
        }
    }
}
