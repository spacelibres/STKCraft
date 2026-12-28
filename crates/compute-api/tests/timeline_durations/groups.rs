use super::*;
use stkcraft_compute_api::timeline::{
    durations::{DurationFilter, IntervalEnd, IntervalLimit, checked_durations},
    groups::GapRule::{KeepAtLeast, KeepAtMost},
};

// First two union windows of the pinned P2ay Europe replay. These are
// integer offsets in that output, not independent physical event truth.
#[test]
fn europe_boundary_keeps_equality_in_both_directions() {
    let rows = [(48_942_276_763_916, 49_540_997_772_217), (54_684_530_181_885, 55_388_236_541_748)];
    let n = 5_143_532_409_668;
    for rule in [KeepAtLeast(n), KeepAtMost(n), KeepAtLeast(n - 1), KeepAtMost(n + 1)] {
        let separate = rule.group(rows, None, None).unwrap();
        assert_eq!(separate.groups.len(), 2);
        assert_eq!(separate.bridged_ns, 0);
    }
    for rule in [KeepAtLeast(n + 1), KeepAtMost(n - 1)] {
        let joined = rule.group(rows, None, None).unwrap();
        assert_eq!(joined.groups.len(), 1);
        assert_eq!(joined.groups[0].numbers, [1, 2]);
        assert_eq!(joined.bridged_ns, n);
        assert_eq!(joined.selected_ns, 598_721_008_301 + 703_706_359_863);
    }
}

// Integer domain and malformed input checks only. No mission observations.
#[test]
fn touching_extremes_and_hostile_tails_are_bounded() {
    let touching = [(i128::MIN, 0), (0, i128::MAX)];
    for rule in [KeepAtLeast(0), KeepAtMost(0), KeepAtMost(u128::MAX)] {
        let got = rule.group(touching, None, None).unwrap();
        assert_eq!((got.groups.len(), got.selected_ns, got.bridged_ns), (2, u128::MAX, 0));
    }
    let one = KeepAtLeast(1).group(touching, None, None).unwrap();
    assert_eq!(one.groups[0].gaps_ns, [0]);
    assert_eq!(one.groups[0].selected_ns, u128::MAX);
    let rule = KeepAtMost(0);
    let extreme = rule.group([(i128::MIN, i128::MIN + 1), (i128::MAX - 1, i128::MAX)], None, None).unwrap();
    assert_eq!((extreme.selected_ns, extreme.bridged_ns), (2, u128::MAX - 2));
    assert!(rule.group([], None, None).unwrap().groups.is_empty());
    let first = IntervalLimit::new(IntervalEnd::First, 1);
    for tail in [(0, 1), (1, 1), (2, 1)] {
        assert!(rule.group([(0, 1), tail], None, first).is_none());
    }
    let mut read = 0;
    let rows = (0_i128..).map(|i| (i, i + 1)).inspect(|_| read += 1);
    assert!(rule.group(rows, None, first).is_none());
    assert_eq!(read, 20002);
}

#[test]
#[ignore = "requires the five pinned P2ay ISS exports"]
fn every_gap_at_and_around_equality_preserves_original_ordinals() {
    for (tag, pin) in PINNED {
        let bytes = read(tag, pin);
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        let data = checked_durations(&bytes, pin).unwrap();
        let mut counts = [0usize; 4];
        let widths = super::filter::widths(&file);
        assert_eq!(widths.len(), data.series.len());
        for ((name, widths), lane) in widths.iter().zip(&data.series) {
            assert_eq!(*name, lane.label);
            let rows = lane.spans.iter().map(|s| (s.start_ns, s.stop_ns)).collect::<Vec<_>>();
            assert_eq!(rows.len(), widths.len());
            let gap = |i: usize| u128::try_from(rows[i].0 - rows[i - 1].1).unwrap();
            let mut bounds = BTreeSet::from([0, u128::MAX]);
            for i in 1..rows.len() {
                let n = gap(i);
                bounds.extend([n.saturating_sub(1), n, n.saturating_add(1)]);
                counts[0] += 1;
            }
            for n in bounds {
                for (large, rule) in [(true, KeepAtLeast(n)), (false, KeepAtMost(n))] {
                    for (min, end, limit) in [(0, IntervalEnd::First, 20001), (1, IntervalEnd::Last, 2), (600_000_000_000, IntervalEnd::Last, 6)] {
                        let filtered = min != 0;
                        let filter = filtered.then(|| DurationFilter::new(Some(min), None).unwrap());
                        let take = filtered.then(|| IntervalLimit::new(end, limit).unwrap());
                        let got = rule.group(rows.iter().copied(), filter, take).unwrap();
                        let eligible = (0..widths.len()).filter(|&i| widths[i] >= min).collect::<Vec<_>>();
                        assert_eq!(got.original_count, rows.len());
                        assert_eq!(got.eligible_count, eligible.len());
                        let selected = &eligible[eligible.len().saturating_sub(limit)..];
                        // Derive a cut set independently, then compare the maximal
                        // components instead of replaying the forward accumulator.
                        let components = selected.chunk_by(|&i, &j| j == i + 1 && !(if large { gap(j) >= n } else { gap(j) <= n }));
                        assert_eq!(
                            got.groups.iter().flat_map(|g| g.numbers.iter().copied()).collect::<Vec<_>>(),
                            selected.iter().map(|i| i + 1).collect::<Vec<_>>()
                        );
                        let mut crossed = 0;
                        let mut blocks = 0;
                        for members in components {
                            let g = &got.groups[blocks];
                            let first = members[0];
                            let last = *members.last().unwrap();
                            assert_eq!(g.numbers, (first + 1..=last + 1).collect::<Vec<_>>());
                            assert_eq!((g.start_ns, g.stop_ns), (rows[first].0, rows[last].1));
                            assert_eq!(g.gaps_ns, (first + 1..=last).map(gap).collect::<Vec<_>>());
                            let hit = widths[first..=last].iter().sum::<u128>();
                            assert_eq!(g.selected_ns, hit);
                            let missing = u128::try_from(rows[last].1 - rows[first].0).unwrap() - hit;
                            assert_eq!(g.bridged_ns, missing);
                            crossed += missing;
                            blocks += 1;
                        }
                        assert_eq!(got.groups.len(), blocks);
                        assert_eq!(got.selected_ns, selected.iter().map(|&i| widths[i]).sum::<u128>());
                        assert_eq!(got.bridged_ns, crossed);
                        counts[1] += 1;
                        counts[2] += usize::from(blocks == 0);
                        counts[3] += usize::from(got.groups.iter().any(|g| g.numbers.len() > 2));
                    }
                }
            }
        }
        let [gaps, checks, empty, multi] = counts;
        println!("GROUPS {tag} lanes={} boundaries={gaps} checks={checks} empty={empty} multi={multi}", data.series.len());
    }
}

#[test]
#[ignore = "requires the CIO ISS export with an independently pinned digest"]
fn rejected_cio_passes_are_never_counted_as_gap_time() {
    let (tag, pin) = PINNED.iter().find(|p| p.0 == "cio").unwrap();
    let input = checked_durations(&read(tag, pin), pin).unwrap();
    let any = input.series.iter().find(|s| s.label == "any").unwrap();
    let bounds = DurationFilter::new(Some(600_000_000_000), None);
    let last = IntervalLimit::new(IntervalEnd::Last, 6);
    let groups = KeepAtLeast(u128::MAX).group(any.spans.iter().map(|s| (s.start_ns, s.stop_ns)), bounds, last).unwrap();
    assert_eq!(groups.groups.iter().map(|g| g.numbers.as_slice()).collect::<Vec<_>>(), [&[9][..], &[11, 12, 13, 14], &[16]]);
    assert_eq!(groups.selected_ns, 3_838_234_252_930);
    assert_eq!(groups.groups[1].gaps_ns, [1_250_248_413_086, 2_271_856_079_101, 391_732_788_086]);
}
