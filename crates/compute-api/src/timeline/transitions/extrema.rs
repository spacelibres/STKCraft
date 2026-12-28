//! Span, Longest and Shortest of a complete time interval list.
//! Reference: https://help.agi.com/stk/13.1.0/Content/stk/timeTool.htm
//! One-based numbers, first-on-tie, half-open TAI ticks and empty-list
//! semantics are STKCraft conventions. No resampling or gap filling.
use super::WINDOWS;
use crate::timeline::durations::Span;
use serde_json::{Value, json};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_trace::function_result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberedInterval {
    /// One-based original row, before display filters and pagination.
    pub number: usize,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntervalExtrema {
    /// The envelope includes internal gaps, but excludes both outer margins.
    pub span: Span,
    pub interior_gap_ns: u128,
    pub longest: NumberedInterval,
    pub shortest: NumberedInterval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntervalSummary {
    pub count: usize,
    pub total_ns: u128,
    /// Absent only for a valid empty list. Never substitute the analysis domain.
    pub extrema: Option<IntervalExtrema>,
}

impl IntervalSummary {
    /// Inspect positive ordered, non-overlapping intervals in signed TAI ns
    /// from one epoch. Touching rows stay distinct. Invalid input rejects the
    /// whole list. The complement of N source windows can have N+1 rows.
    pub fn from_intervals(rows: impl IntoIterator<Item = (i128, i128)>) -> Option<Self> {
        let mut count = 0usize;
        let result = (|| {
            let mut total_ns = 0;
            let mut extrema: Option<IntervalExtrema> = None;
            for (start_ns, stop_ns) in rows.into_iter().take(WINDOWS + 2) {
                count = count.checked_add(1)?;
                if count > WINDOWS + 1 {
                    return None;
                }
                let (width_ns, sum) = accumulate_interval_ns(total_ns, start_ns, stop_ns)?;
                let span = Span { start_ns, stop_ns, width_ns };
                let row = NumberedInterval { number: count, span };
                if let Some(e) = &mut extrema {
                    if start_ns < e.span.stop_ns {
                        return None;
                    }
                    // Strict comparisons preserve the first original number at a tie.
                    if width_ns > e.longest.span.width_ns {
                        e.longest = row;
                    }
                    if width_ns < e.shortest.span.width_ns {
                        e.shortest = row;
                    }
                    e.span.stop_ns = stop_ns;
                    e.span.width_ns = stop_ns.abs_diff(e.span.start_ns);
                    e.interior_gap_ns = e.span.width_ns.checked_sub(sum)?;
                } else {
                    extrema = Some(IntervalExtrema { span, interior_gap_ns: 0, longest: row, shortest: row });
                }
                total_ns = sum;
            }
            Some(Self { count, total_ns, extrema })
        })();
        function_result("compute_api::IntervalSummary::from_intervals", || {
            json!({
                "input":{"rows_read":count,"time_scale":"TAI","unit":"ns"},
                "output":result.map(|s|json!({"total_ns":s.total_ns.to_string(),"span_ns":s.extrema.map(|v|v.span.width_ns.to_string()),
                    "longest":s.extrema.map(|v|v.longest.number),"shortest":s.extrema.map(|v|v.shortest.number)})),
                "error":result.is_none()
            })
        });
        result
    }

    /// Lossless decimal ticks for MCP, native and WASM callers.
    pub fn as_json(&self) -> Value {
        let span = |w: Span| json!({"startOffsetNs":w.start_ns.to_string(),"stopOffsetNs":w.stop_ns.to_string(),"durationNs":w.width_ns.to_string()});
        let pick = |row: NumberedInterval| {
            let mut value = span(row.span);
            value["number"] = json!(row.number);
            value
        };
        let result = json!({"count":self.count,"totalNs":self.total_ns.to_string(),
            "span":self.extrema.map(|e|span(e.span)), "interiorGapNs":self.extrema.map(|e|e.interior_gap_ns.to_string()),
            "longest":self.extrema.map(|e|pick(e.longest)), "shortest":self.extrema.map(|e|pick(e.shortest))});
        function_result("compute_api::IntervalSummary::as_json", || {
            json!({
            "input":{"count":self.count,"time_scale":"TAI","unit":"ns"},"output":result})
        });
        result
    }
}
