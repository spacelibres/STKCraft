//! Group adjacent intervals of one solved lane. All endpoints are signed
//! TAI nanoseconds relative to the same epoch. A group does not assert
//! continuous access. The reported runs and their complement stay intact.
//!
//! The public STK Time Tool and Connect TimeTool Interval List describe
//! gap filters. The equality, composition and omitted-row rules below
//! are STKCraft's contract. See docs/runtime-and-data-services.md.
use super::durations::{DurationFilter, IntervalEnd, IntervalLimit};
use super::transitions::ordinal::MAX_INTERVALS;
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_trace::{function_result, json};

/// The condition describes the boundaries to **retain**. Equality always
/// separates groups. Both thresholds are in integer TAI nanoseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapRule {
    /// Bridge gaps strictly shorter than this threshold.
    KeepAtLeast(u128),
    /// Bridge gaps strictly longer than this threshold.
    KeepAtMost(u128),
}

/// Nonempty group in chronological order. The full span is exactly
/// `selected_ns + bridged_ns`. Only `selected_ns` belongs to the input lane.
#[derive(Debug, PartialEq, Eq)]
pub struct IntervalGroup {
    pub start_ns: i128,
    pub stop_ns: i128,
    /// One-based original lane positions, including a non-prefix selection.
    pub numbers: Vec<usize>,
    /// One separation per consecutive pair. Touching contributes zero.
    pub gaps_ns: Vec<u128>,
    pub selected_ns: u128,
    pub bridged_ns: u128,
}

#[derive(Debug, PartialEq, Eq)]
pub struct GroupedIntervals {
    pub original_count: usize,
    /// Count after duration filtering and before the ordinal cut.
    pub eligible_count: usize,
    pub groups: Vec<IntervalGroup>,
    pub selected_ns: u128,
    /// Only the gaps inside groups. Retained boundaries are excluded.
    pub bridged_ns: u128,
}

impl GapRule {
    /// Validate the whole lane, apply inclusive duration bounds, take the
    /// first or last matches, then group. A removed row always forces a cut.
    /// Returns None for overlapping, inverted, empty-width or oversized inputs.
    /// An empty lane is valid. No allocation depends on an iterator size hint.
    pub fn group(
        self,
        rows: impl IntoIterator<Item = (i128, i128)>,
        duration: Option<DurationFilter>,
        limit: Option<IntervalLimit>,
    ) -> Option<GroupedIntervals> {
        let mut offsets = Vec::new();
        let result = (|| {
            let all = IntervalLimit::new(IntervalEnd::First, MAX_INTERVALS)?;
            // Selection consumes at most MAX_INTERVALS and one rejection
            // sentinel. A short prefix must never conceal a malformed tail.
            let selection = limit.unwrap_or(all).select(rows.into_iter().inspect(|pair| offsets.push(*pair)), duration)?;
            let mut groups: Vec<IntervalGroup> = Vec::new();
            let mut bridged_ns = 0_u128;
            for number in selection.numbers {
                let &(start, stop) = offsets.get(number.checked_sub(1)?)?;
                if let Some(last) = groups.last_mut()
                    && last.numbers.last()?.checked_add(1)? == number
                {
                    // The selector established stop <= next start. abs_diff
                    // also represents a separation spanning both signs of i128.
                    let gap = start.abs_diff(last.stop_ns);
                    let bridge = match self {
                        Self::KeepAtLeast(n) => gap < n,
                        Self::KeepAtMost(n) => gap > n,
                    };
                    if bridge {
                        last.selected_ns = accumulate_interval_ns(last.selected_ns, start, stop)?.1;
                        last.bridged_ns = last.bridged_ns.checked_add(gap)?;
                        bridged_ns = bridged_ns.checked_add(gap)?;
                        last.stop_ns = stop;
                        last.numbers.push(number);
                        last.gaps_ns.push(gap);
                        continue;
                    }
                }
                groups.push(IntervalGroup {
                    start_ns: start,
                    stop_ns: stop,
                    numbers: vec![number],
                    gaps_ns: Vec::new(),
                    selected_ns: stop.abs_diff(start),
                    bridged_ns: 0,
                });
            }
            Some(GroupedIntervals {
                original_count: selection.original_count,
                eligible_count: selection.eligible_count,
                groups,
                selected_ns: selection.total_ns,
                bridged_ns,
            })
        })();
        function_result("compute_api::GapRule::group", || {
            json!({
                "input":{"rule":format!("{self:?}"),"time_scale":"TAI","unit":"ns","rows_read":offsets.len(),
                    "duration_seconds":duration.map(DurationFilter::seconds_text),"limit":limit.map(|v|format!("{v:?}"))},
                "output":result.as_ref().map(|g|json!({"eligible":g.eligible_count,"groups":g.groups.len(),
                    "selected_ns":g.selected_ns.to_string(),"bridged_ns":g.bridged_ns.to_string()})),"error":result.is_none()
            })
        });
        result
    }
}
