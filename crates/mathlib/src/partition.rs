//! Independent check of the merged coverage and gap lanes on one TAI clock.
//! Source membership and completeness of the geometric search are separate.
use crate::formulas::access::accumulate_interval_ns;

/// A summary of a checked partition. Tags alternate from the first row.
/// Durations are unsigned nanoseconds relative to the same TAI origin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Partition {
    pub first_covered: bool,
    pub rows: usize,
    pub covered_ns: u128,
    pub gap_ns: u128,
}

/// Merge two ordered lanes without allocating or re-sorting them. Each item
/// is (start offset, exclusive stop offset, reported width), all in ns.
/// Reject split runs of the same lane: the report promises maximal runs.
/// A timeline has at most 20,000 source windows and one more possible gap.
/// This establishes the partition of the reported ticks, not event accuracy.
pub fn checked_partition(
    start_ns: i128,
    stop_ns: i128,
    any: impl Iterator<Item = (i128, i128, u128)>,
    gaps: impl Iterator<Item = (i128, i128, u128)>,
) -> Option<Partition> {
    const MAX_COVERED: usize = 20_000;
    let mut counts = [0usize; 2];
    let result = (|| {
        let (span, _) = accumulate_interval_ns(0, start_ns, stop_ns)?;
        let mut any = any.peekable();
        let mut gaps = gaps.peekable();
        let mut cursor = start_ns;
        let mut prior = None;
        let mut out = Partition { first_covered: false, rows: 0, covered_ns: 0, gap_ns: 0 };
        // Checking only the sum would allow an overlap to cancel a hole.
        // Advance exactly one head at the current endpoint, consuming every
        // row even if the caller appends data after the domain end.
        for _ in 0..=2 * MAX_COVERED {
            let covered = match (any.peek().map(|r| r.0), gaps.peek().map(|r| r.0)) {
                (None, None) => break,
                (a, b) if (a == Some(cursor)) != (b == Some(cursor)) => a == Some(cursor),
                _ => return None,
            };
            if prior == Some(covered) {
                return None;
            }
            let ((_, end, reported), total) = if covered {
                counts[0] += 1;
                (any.next()?, &mut out.covered_ns)
            } else {
                counts[1] += 1;
                (gaps.next()?, &mut out.gap_ns)
            };
            let (width, sum) = accumulate_interval_ns(*total, cursor, end)?;
            if end > stop_ns || width != reported {
                return None;
            }
            if prior.is_none() {
                out.first_covered = covered;
            }
            prior = Some(covered);
            out.rows += 1;
            *total = sum;
            cursor = end;
        }
        (cursor == stop_ns
            && counts[0] <= MAX_COVERED
            && counts[1] <= MAX_COVERED + 1
            && any.next().is_none()
            && gaps.next().is_none()
            && out.covered_ns.checked_add(out.gap_ns) == Some(span))
        .then_some(out)
    })();
    stkcraft_trace::function_result("mathlib::partition::checked_partition", || {
        stkcraft_trace::json!({
            "input":{"time_scale":"TAI","start_ns":start_ns.to_string(),"stop_ns":stop_ns.to_string(),
                "consumed_any":counts[0],"consumed_gaps":counts[1]},
            "output":result.as_ref().map(|p|stkcraft_trace::json!({"first_covered":p.first_covered,"rows":p.rows,
                "coverage_ns":p.covered_ns.to_string(),"gap_ns":p.gap_ns.to_string()})),"error":result.is_none()
        })
    });
    result
}

#[cfg(test)]
mod tests;
