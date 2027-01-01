//! Exact time evidence for a detected bracket, conditional on the
//! corresponding event lying between its two sampled instants.
use super::*;
use stkcraft_time::Epoch;
use stkcraft_trace::{function_result, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundaryTiming {
    pub lower: Epoch,
    pub estimate: Epoch,
    pub upper: Epoch,
    pub width_ns: u128,
    /// None at a domain clip. The estimate is the quantized minute midpoint.
    pub radius_ns: Option<u128>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowTiming {
    pub start: BoundaryTiming,
    pub stop: BoundaryTiming,
    /// Duration at the reported estimates, restricted to the analysis domain.
    pub estimate_ns: u128,
    /// Conditional duration bounds if each edge lies in its own bracket.
    /// Clipped edges are held fixed at their analysis instants.
    pub minimum_ns: u128,
    pub maximum_ns: u128,
}

impl EventBoundary {
    /// Convert the public offsets through the same TAI interface as the
    /// resolver. Rounding the two ends and averaging their ticks would
    /// describe a different instant in general.
    pub fn timing(self, scenario: &Scenario) -> Result<BoundaryTiming, AccessError> {
        let result = (|| {
            let (lo, hi) = (self.lower_minutes, self.upper_minutes);
            let lower = scenario.time_at(lo)?;
            let estimate = scenario.time_at(lo.midpoint(hi))?;
            let upper = scenario.time_at(hi)?;
            let (width_ns, radius_ns) = match self.rejected {
                None if lo == hi => (0, None),
                Some(r)
                    if (r.scheduled
                        && lo == hi
                        && r.explicit != 0
                        && r == Rejections { scheduled: true, explicit: r.explicit, ..Default::default() })
                        || (!r.scheduled && r != Rejections::default() && lower < upper) =>
                {
                    let (width, radius) = stkcraft_mathlib::formulas::access::bracket_bounds_ns(
                        lower.tai_nanoseconds(),
                        estimate.tai_nanoseconds(),
                        upper.tai_nanoseconds(),
                    )
                    .ok_or(AccessError::InvalidRequest("event estimate outside TAI bracket"))?;
                    (width, Some(radius))
                }
                _ => return Err(AccessError::InvalidRequest("invalid clip or indistinguishable event endpoints")),
            };
            Ok(BoundaryTiming { lower, estimate, upper, width_ns, radius_ns })
        })();
        function_result("access::EventBoundary::timing", || {
            json!({
                "input":{"epoch_tai":scenario.epoch.parts().ok(),"lower_min":self.lower_minutes,"upper_min":self.upper_minutes,"clipped":self.rejected.is_none()},
                "output":result.as_ref().ok().map(|p|json!({"lower_tai":p.lower.parts().ok(),"estimate_tai":p.estimate.parts().ok(),
                    "upper_tai":p.upper.parts().ok(),"width_ns":p.width_ns.to_string(),"radius_ns":p.radius_ns.map(|n|n.to_string())})),
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

impl WindowEvents {
    /// Durations refer to the reported, possibly clipped window only.
    /// An isolated visible tick cannot establish a positive interval.
    pub fn timing(self, scenario: &Scenario) -> Result<WindowTiming, AccessError> {
        let result = (|| {
            let start = self.start.timing(scenario)?;
            let stop = self.stop.timing(scenario)?;
            let ticks = |edge: BoundaryTiming| [edge.lower, edge.estimate, edge.upper].map(|t| t.tai_nanoseconds());
            let [minimum_ns, estimate_ns, maximum_ns] = stkcraft_mathlib::formulas::access::window_duration_ns(ticks(start), ticks(stop))
                .ok_or(AccessError::InvalidRequest("access lacks distinct visible TAI instants"))?;
            Ok(WindowTiming { start, stop, estimate_ns, minimum_ns, maximum_ns })
        })();
        function_result("access::WindowEvents::timing", || {
            json!({
                "input":{"epoch_tai":scenario.epoch.parts().ok(),"start_min":[self.start.lower_minutes,self.start.upper_minutes],
                    "stop_min":[self.stop.lower_minutes,self.stop.upper_minutes]},
                "output":result.as_ref().ok().map(|t|json!({"estimate_ns":t.estimate_ns.to_string(),"min_ns":t.minimum_ns.to_string(),"max_ns":t.maximum_ns.to_string()})),
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}
