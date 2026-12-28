//! Longest and shortest internal gaps of a complete interval list.
//! Reference: https://help.agi.com/stk/13.1.0/Content/stk/timeTool.htm
//! Positive gaps only, first on ties, one-based adjacent rows and no
//! domain margins are explicit STKCraft conventions.
use super::WINDOWS;
use crate::timeline::durations::Span;
use serde_json::{Value, json};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_trace::function_result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdjacentGap {
    pub before: usize,
    pub after: usize,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GapExtrema {
    pub longest: AdjacentGap,
    pub shortest: AdjacentGap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GapSummary {
    pub interval_count: usize,
    /// Number of strictly positive internal gaps.
    pub count: usize,
    pub total_ns: u128,
    /// Absent for an empty list, a single row or only touching rows.
    pub extrema: Option<GapExtrema>,
}

impl GapSummary {
    /// Input is ordered, non-overlapping [start, stop) in signed TAI ns
    /// from one epoch. Contacts advance the original row number, even
    /// though they contribute no candidate. No domain boundary is added.
    pub fn from_intervals(rows: impl IntoIterator<Item = (i128, i128)>) -> Option<Self> {
        let mut read = 0usize;
        let result = (|| {
            let mut previous = None;
            let mut summary = Self { interval_count: 0, count: 0, total_ns: 0, extrema: None };
            // Complement lists can have one more row than the source budget.
            for (start, stop) in rows.into_iter().take(WINDOWS + 2) {
                read = read.checked_add(1)?;
                if read > WINDOWS + 1 || start >= stop {
                    return None;
                }
                let before = summary.interval_count;
                summary.interval_count = read;
                let Some(end) = previous.replace(stop) else { continue };
                if end == start {
                    continue;
                }
                // Also rejects an overlap or a reversal. Never sort invalid input.
                let (width_ns, total) = accumulate_interval_ns(summary.total_ns, end, start)?;
                summary.total_ns = total;
                summary.count = summary.count.checked_add(1)?;
                let gap = AdjacentGap { before, after: read, span: Span { start_ns: end, stop_ns: start, width_ns } };
                let best = summary.extrema.get_or_insert(GapExtrema { longest: gap, shortest: gap });
                if width_ns > best.longest.span.width_ns {
                    best.longest = gap;
                }
                if width_ns < best.shortest.span.width_ns {
                    best.shortest = gap;
                }
            }
            Some(summary)
        })();
        function_result("compute_api::GapSummary::from_intervals", || {
            json!({
                "input":{"rows_read":read,"time_scale":"TAI","unit":"ns"},
                "output":result.map(|s|json!({"count":s.count,"total_ns":s.total_ns.to_string(),
                    "longest_before":s.extrema.map(|e|e.longest.before),"shortest_before":s.extrema.map(|e|e.shortest.before)})),
                "error":result.is_none()
            })
        });
        result
    }

    /// Decimal strings preserve nanoseconds across Rust, MCP and Web clients.
    pub fn as_json(&self) -> Value {
        let encode = |g: AdjacentGap| {
            json!({"before":g.before,"after":g.after,
            "startOffsetNs":g.span.start_ns.to_string(),"stopOffsetNs":g.span.stop_ns.to_string(),"durationNs":g.span.width_ns.to_string()})
        };
        let value = json!({"intervalCount":self.interval_count,"count":self.count,"totalNs":self.total_ns.to_string(),
            "longest":self.extrema.map(|e|encode(e.longest)),"shortest":self.extrema.map(|e|encode(e.shortest))});
        function_result("compute_api::GapSummary::as_json", || {
            json!({
                "input":{"rows":self.interval_count,"time_scale":"TAI","unit":"ns"},"output":value
            })
        });
        value
    }
}
