//! Event discovery is heuristic. A boundary bracket bounds one observed
//! change, never the number of events between undiscovered probe pairs.
use super::*;

use stkcraft_modules::access::{DISCOVERY_LIMIT_S, MAX_WINDOWS};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rejections {
    /// Exact endpoint availability cut, independent of geometry probes.
    pub scheduled: bool,
    pub degenerate: bool,
    pub from_mask: bool,
    pub to_mask: bool,
    pub from_fov: bool,
    pub to_fov: bool,
    /// Set bit i when request.constraints[i] fails.
    pub explicit: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub angles: angles::Angles,
    pub phases: [Option<lighting::Lighting>; 2],
    pub minutes: f64,
    pub epoch: stkcraft_time::Epoch,
    // Half the range-squared derivative in Earth-fixed coordinates (km²/s).
    pub radial: f64,
    // Source and destination, absent for moving observers or vertical rays.
    pub station_rates_rad_s: [Option<f64>; 2],
    // The two excluded sides of a range band can have equal rejection masks.
    pub below_minimum: u64,
    pub rejected: Rejections,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventBoundary {
    pub lower_minutes: f64,
    pub upper_minutes: f64,
    /// All conditions rejected on the invisible side, or None for a clip.
    pub rejected: Option<Rejections>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowEvents {
    pub start: EventBoundary,
    pub stop: EventBoundary,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccessSolution {
    pub geometry: GeometryUsage,
    pub mode: SearchMode,
    pub windows: Vec<AccessWindow>,
    pub events: Vec<WindowEvents>,
    /// Includes both preflight evaluations, grid, subdivision and refinement.
    pub evaluations: u64,
    pub subdivisions: u64,
    /// Subset of subdivisions driven solely by a ground elevation rate reversal.
    pub elevation_subdivisions: u64,
    pub refinements: u64,
    /// Largest observed interval before crossing refinement, seconds.
    pub max_probe_gap_s: f64,
}

/// One snapshot and one budget for every grid, discovery and crossing evaluation.
struct Search<'a> {
    scenario: &'a Scenario,
    request: &'a AccessRequest,
    resolver: &'a StateResolver<'a>,
    light: Option<illumination::Probe<'a>>,
    solution: AccessSolution,
    allowed: bool,
    plan: &'a TemporalPlan,
    // Keep a witnessed visible time separate from the estimated boundary.
    open: Option<(EventBoundary, f64)>,
}

impl AccessRequest {
    /// Compile on the same rounded SI offsets that Scenario::time_at uses.
    pub fn temporal_plan(&self) -> Result<TemporalPlan, AccessError> {
        let selected = self.constraints.iter().enumerate().filter_map(|(i, f)| match f {
            AccessConstraint::Temporal(t) => Some((i, t)),
            _ => None,
        });
        let ticks = |s| stkcraft_time::TimeSpan::from_seconds_f64(s).ok().map(|v| v.as_nanoseconds());
        let result = TemporalPlan::compile((self.start_minutes, self.stop_minutes), selected, ticks).ok_or_else(|| {
            // A collapsed analysis domain is a request error even without filters.
            if ticks(self.start_minutes * 60.).zip(ticks(self.stop_minutes * 60.)).is_none_or(|(a, b)| a >= b) {
                AccessError::InvalidRequest("analysis interval must span distinct TAI ticks")
            } else {
                AccessError::InvalidConstraint("invalid TAI interval or duration, or too many temporal filters")
            }
        });
        stkcraft_trace::function_result("access::AccessRequest::temporal_plan", || {
            stkcraft_trace::json!({"input":{"time_scale":"TAI","range_min":[self.start_minutes,self.stop_minutes],"constraints":self.constraints.len()},
        "output":result.as_ref().ok().map(|p|p.cuts.len()),"error":result.is_err()})
        });
        result
    }
}

impl Search<'_> {
    /// A scheduled change is known at one exact tick. Apply it between
    /// the two geometric scans sharing that sample, without bisection.
    fn switch_at(&mut self, point: Sample, cut: stkcraft_modules::access::temporal::Cut) -> Result<(), AccessError> {
        let result = (|| {
            if self.allowed == cut.entering {
                return Err(AccessError::InvalidRequest("inconsistent interval transitions"));
            }
            self.allowed = cut.entering;
            if point.rejected == Rejections::default() {
                let at = point.minutes;
                let edge = EventBoundary {
                    lower_minutes: at,
                    upper_minutes: at,
                    rejected: Some(Rejections { scheduled: true, explicit: cut.rejected, ..Default::default() }),
                };
                if self.allowed {
                    self.open = Some((edge, at));
                } else {
                    self.finish_window(edge, at)?;
                }
            }
            Ok(())
        })();
        stkcraft_trace::function_result("access::Search::switch_at", || {
            stkcraft_trace::json!({"input":{"minutes":point.minutes,"tai_offset_ns":cut.tick.to_string(),"entering":cut.entering,"mask":cut.rejected.to_string()},
            "output":{"open":self.open.is_some()},"error":result.is_err()})
        });
        result
    }
}

impl Search<'_> {
    fn probe(&mut self, minutes: f64) -> Result<Sample, AccessError> {
        let result = if self.solution.evaluations >= MAX_SAMPLES {
            Err(AccessError::TooManySamples)
        } else {
            self.solution.evaluations += 1;
            evaluate(self.scenario, self.request, minutes, self.resolver, self.solution.mode, self.light, &mut self.solution.geometry)
                .map_err(|err| interior_dependency(minutes, err))
        };
        stkcraft_trace::function_result("access::Search::probe", || {
            stkcraft_trace::json!({
                "input":{"minutes":minutes,"time_scale":"TAI","frame":"ECEF","evaluation_limit":MAX_SAMPLES},
                "output":{"evaluations":self.solution.evaluations,"los_tests":self.solution.geometry.line_of_sight,"visible":result.as_ref().ok().map(|s|s.rejected==Rejections::default())},
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    fn finish_window(&mut self, stop: EventBoundary, last_visible: f64) -> Result<(), AccessError> {
        let start = self.open.take();
        let before = self.solution.windows.len();
        let result = (|| {
            let (mut start, first_visible) = start.ok_or(AccessError::InvalidRequest("missing visible interval start"))?;
            let mut stop = stop;
            if first_visible == last_visible {
                // A single hit can be a tangent or a sustained pass. Probe both
                // shoulders once more. If neither is visible, the unresolved
                // duration fits inside the requested tolerance. A repeated
                // TAI nanosecond cannot establish positive duration.
                let mut sustained = false;
                for (edge, entering) in [(&mut start, true), (&mut stop, false)] {
                    if edge.rejected.is_none() {
                        continue;
                    }
                    let time = edge.lower_minutes.midpoint(edge.upper_minutes);
                    // Neither sampled epoch is a new witness, even when
                    // minute arithmetic produces a distinct floating value.
                    let epoch = self.scenario.time_at(time)?;
                    if epoch <= self.scenario.time_at(edge.lower_minutes)? || epoch >= self.scenario.time_at(edge.upper_minutes)? {
                        continue;
                    }
                    let mid = self.probe(time)?;
                    self.solution.refinements += 1;
                    let visible = mid.rejected == Rejections::default();
                    if visible {
                        sustained = true;
                    } else {
                        edge.rejected = Some(mid.rejected);
                    }
                    if entering == visible {
                        edge.upper_minutes = time;
                    } else {
                        edge.lower_minutes = time;
                    }
                }
                if !sustained {
                    return Ok(());
                }
            }
            let events = WindowEvents { start, stop };
            if self.plan.mask != 0 && !self.plan.accepts_duration(events.timing(self.scenario)?.estimate_ns) {
                return Ok(());
            }
            if before >= MAX_WINDOWS {
                return Err(AccessError::InvalidRequest("access exceeds 10000 windows"));
            }
            self.solution.windows.push(AccessWindow {
                start_minutes: start.lower_minutes.midpoint(start.upper_minutes),
                stop_minutes: stop.lower_minutes.midpoint(stop.upper_minutes),
            });
            self.solution.events.push(events);
            Ok(())
        })();
        stkcraft_trace::function_result("access::Search::finish_window", || {
            stkcraft_trace::json!({
                "input":{"first_visible_minutes":start.map(|pair|pair.1),"last_visible_minutes":last_visible,"time_scale":"TAI",
                    "epoch_tai":self.scenario.epoch.parts().ok(),"stop_bounds_min":[stop.lower_minutes,stop.upper_minutes]},
                "output":{"retained":self.solution.windows.len()>before},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    /// Depth-first subdivision keeps only pending right halves. The work
    /// limit is global, while the depth limit protects the pending stack.
    fn scan(&mut self, first: Sample, last: Sample) -> Result<(), AccessError> {
        let before = self.solution.evaluations;
        let elevation_before = self.solution.elevation_subdivisions;
        let tolerance = self.request.tolerance_s;
        let result = (|| {
            let mut pending = vec![(first, last, 0_u32, false)];
            while let Some((a, b, depth, refining)) = pending.pop() {
                if b.minutes <= a.minutes || b.epoch <= a.epoch {
                    return Err(AccessError::InvalidRequest("sampling cannot advance at TAI or minute precision"));
                }
                // Check both the public bounds and the actual TAI instants.
                // At large offsets the two differences can round differently.
                let width_s = (b.minutes - a.minutes) * 60.0;
                let tai_s = b.epoch.tai_nanoseconds().abs_diff(a.epoch.tai_nanoseconds()) as f64 / 1e9;
                let wide = width_s.max(tai_s) > tolerance;
                let adaptive = self.solution.mode == SearchMode::Adaptive;
                let visible_a = self.allowed && a.rejected == Rejections::default();
                let visible_b = self.allowed && b.rejected == Rejections::default();
                let transition = visible_a != visible_b;
                // A Boolean acceptance test hides a whole penumbra when both full
                // phases map to the same answer. Follow the physical contact even
                // for a fixed grid. Do not stop on a direct full-to-full jump.
                use lighting::Lighting::{Sunlight, Umbra};
                let opposite = a.phases.into_iter().zip(b.phases).any(|p| matches!(p, (Some(Sunlight), Some(Umbra)) | (Some(Umbra), Some(Sunlight))));
                let phase_change = a.phases != b.phases;
                // Two rejected probes can straddle an entire narrow angular
                // pass. Also split hidden gaps when both probes are accepted.
                let angular = wide
                    && self.request.constraints.iter().any(|constraint| match constraint {
                        AccessConstraint::Angle(f) => f.crosses(a.angles.value(*f), b.angles.value(*f)),
                        _ => false,
                    });
                // Opposite range-rate signs can hide a pass or a gap, and
                // switching blockers can hide an overlap of two constraints.
                let turning = (a.radial < 0.0 && b.radial > 0.0) || (a.radial > 0.0 && b.radial < 0.0);
                let switched = a.rejected != b.rejected || a.below_minimum != b.below_minimum;
                // Closest approach and peak elevation can be separated
                // by more than a complete access. Follow both extrema
                // until a bracket appears or the time limit is reached.
                let seek_turn = adaptive && wide && !transition;
                let other_discovery = adaptive && tai_s > DISCOVERY_LIMIT_S || seek_turn && (turning || switched);
                let elevation_only = seek_turn
                    && !other_discovery
                    && a.station_rates_rad_s
                        .into_iter()
                        .zip(b.station_rates_rad_s)
                        .any(|(left, right)| left.zip(right).is_some_and(|(lo, hi)| (lo > 0. && hi < 0.) || (lo < 0. && hi > 0.)));
                let discover = other_discovery || elevation_only;
                if !discover && !refining {
                    self.solution.max_probe_gap_s = self.solution.max_probe_gap_s.max(tai_s);
                }
                if discover || opposite || angular || ((phase_change || transition) && wide) {
                    if depth >= BISECTION_STEPS {
                        return Err(AccessError::InvalidRequest("access subdivision depth exceeded"));
                    }
                    // Refusing a collapsed half before invoking the resolver
                    // prevents a duplicate observation or a misleading dependency error.
                    let t = a.minutes.midpoint(b.minutes);
                    let epoch = self.scenario.time_at(t)?;
                    if t <= a.minutes || t >= b.minutes || epoch <= a.epoch || epoch >= b.epoch {
                        return Err(AccessError::InvalidRequest("access bracket cannot be subdivided at TAI or minute precision"));
                    }
                    let mid = self.probe(t)?;
                    if discover {
                        self.solution.subdivisions += 1;
                        self.solution.elevation_subdivisions += u64::from(elevation_only);
                    } else {
                        self.solution.refinements += 1;
                    }
                    pending.push((mid, b, depth + 1, refining || !discover));
                    pending.push((a, mid, depth + 1, refining || !discover));
                    continue;
                }
                if !transition {
                    continue;
                }
                let edge = EventBoundary {
                    lower_minutes: a.minutes,
                    upper_minutes: b.minutes,
                    rejected: Some(if visible_a { b.rejected } else { a.rejected }),
                };
                if visible_b {
                    self.open = Some((edge, b.minutes));
                } else {
                    self.finish_window(edge, a.minutes)?;
                }
            }
            Ok(())
        })();
        stkcraft_trace::function_result("access::Search::scan", || {
            stkcraft_trace::json!({
                "input":{"start_minutes":first.minutes,"stop_minutes":last.minutes,"start_tai":first.epoch.parts().ok(),"stop_tai":last.epoch.parts().ok(),"time_scale":"TAI","tolerance_s":tolerance,
                    "adaptive":self.solution.mode==SearchMode::Adaptive},
                "output":{"extra_probes":self.solution.evaluations-before,"elevation_subdivisions":self.solution.elevation_subdivisions-elevation_before,"windows":self.solution.windows.len()},
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

/// Solve the conjunction and retain the final false/true brackets. No
/// partial windows escape when even one sampled dependency is unavailable.
pub fn solve_access_with_resolver(
    scenario: &Scenario,
    request: &AccessRequest,
    resolver: &StateResolver<'_>,
    mode: SearchMode,
) -> Result<AccessSolution, AccessError> {
    let result = solve_access_with_sun(scenario, request, resolver, mode, None);
    stkcraft_trace::function_result("access::solve_access_with_resolver", || {
        stkcraft_trace::json!({
            "input":{"start_minutes":request.start_minutes,"stop_minutes":request.stop_minutes,"time_scale":"TAI","frame":"ECEF",
                "from_id":scenario.object(&request.from).map(|o|o.id()),"to_id":scenario.object(&request.to).map(|o|o.id()),
                "step_s":request.step_s,"tolerance_s":request.tolerance_s,"constraints":request.constraints.len(),"adaptive":mode==SearchMode::Adaptive},
            "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"windows":s.windows.len(),"evaluations":s.evaluations,
                "subdivisions":s.subdivisions,"elevation_subdivisions":s.elevation_subdivisions,"refinements":s.refinements,"lighting_tests":s.geometry.lighting_tests,"los_tests":s.geometry.line_of_sight,"station_rates":s.geometry.station_rates,"range_rate_filters":s.geometry.range_rate_filters,"max_probe_gap_s":s.max_probe_gap_s})),
            "error":result.as_ref().err().map(error_class),"failed_at_minutes":result.as_ref().err().and_then(failed_minutes)
        })
    });
    result
}

/// Bind the same solar ephemeris to all probes. The engine verifies the
/// active leap-second kernel. Independent callers must bind its ET model.
/// Without a supplied ephemeris only an explicit analytic preview can run
/// lighting constraints. Ordinary requests require no solar data.
pub fn solve_access_with_sun(
    scenario: &Scenario,
    request: &AccessRequest,
    resolver: &StateResolver<'_>,
    mode: SearchMode,
    sun: Option<stkcraft_astro::LunisolarSource<'_>>,
) -> Result<AccessSolution, AccessError> {
    let result: Result<AccessSolution, AccessError> = (|| {
        if request.constraints.len() > u64::BITS as usize {
            return Err(AccessError::InvalidConstraint("at most 64 constraints"));
        }
        validate_request(request)?;
        if request.tolerance_s < 1e-9 {
            return Err(AccessError::InvalidRequest("tolerance below TAI nanosecond resolution"));
        }
        for name in [&request.from, &request.to] {
            if scenario.object(name).is_none() {
                return Err(AccessError::UnknownObject(name.clone()));
            }
        }
        let seconds = (request.stop_minutes - request.start_minutes) * 60.0;
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err(AccessError::InvalidRequest("time window must be positive and finite"));
        }
        let steps = stkcraft_modules::access::grid_intervals((request.start_minutes, request.stop_minutes), request.step_s)
            .ok_or(AccessError::TooManySamples)?;
        let largest_gap_s = if mode == SearchMode::Adaptive { request.step_s.min(DISCOVERY_LIMIT_S) } else { request.step_s };
        let lower_bound = (seconds / largest_gap_s).ceil();
        if lower_bound >= MAX_SAMPLES as f64 {
            // A decimal end exactly at the last affordable grid point
            // can round one interval upward. Apply the same TAI snap as
            // the loop. The live budget still covers every extra probe.
            let last = request.start_minutes + (MAX_SAMPLES - 1) as f64 * (largest_gap_s / 60.0);
            if lower_bound > MAX_SAMPLES as f64
                || (last < request.stop_minutes && scenario.time_at(last)? != scenario.time_at(request.stop_minutes)?)
            {
                return Err(AccessError::TooManySamples);
            }
        }
        // MAX_SAMPLES and 64 explicit filters bound all per-run counters.
        let mut geometry = GeometryUsage::default();
        let plan = request.temporal_plan()?;
        let mut cuts = plan.cuts.iter().copied().peekable();
        let light = illumination::Probe::bind(request, sun)?;
        let (mut previous, stop) = preflight(scenario, request, resolver, mode, light, &mut geometry)?;
        let clip = |minutes| EventBoundary { lower_minutes: minutes, upper_minutes: minutes, rejected: None };
        let mut search = Search {
            scenario,
            request,
            resolver,
            light,
            allowed: plan.initially_open,
            plan: &plan,
            solution: AccessSolution {
                geometry,
                mode,
                windows: Vec::new(),
                events: Vec::new(),
                evaluations: 2,
                subdivisions: 0,
                elevation_subdivisions: 0,
                refinements: 0,
                max_probe_gap_s: 0.0,
            },
            open: (plan.initially_open && previous.rejected == Rejections::default()).then_some((clip(previous.minutes), previous.minutes)),
        };
        let step_minutes = request.step_s / 60.0;
        for index in 1..=steps {
            let time = request.start_minutes + index as f64 * step_minutes;
            // Rounding can put the last regular sample at the stop itself.
            let end = index == steps || time >= stop.minutes || (index + 1 == steps && scenario.time_at(time)? == stop.epoch);
            let mut next = if end { stop } else { search.probe(time)? };
            let mut consumed = false;
            if cuts.peek().is_some() {
                let tick = next
                    .epoch
                    .tai_nanoseconds()
                    .checked_sub(scenario.epoch.tai_nanoseconds())
                    .ok_or(AccessError::InvalidRequest("TAI offset overflow"))?;
                while let Some(cut) = cuts.next_if(|cut| cut.tick <= tick) {
                    if cut.tick == tick {
                        // Reuse a coincident grid observation and preserve the
                        // user's offset when two floats name the same TAI tick.
                        next.minutes = cut.minutes;
                        search.scan(previous, next)?;
                        search.switch_at(next, cut)?;
                        consumed = true;
                    } else {
                        let point = search.probe(cut.minutes)?;
                        search.solution.refinements += 1;
                        search.scan(previous, point)?;
                        search.switch_at(point, cut)?;
                        previous = point;
                    }
                }
            }
            if !consumed {
                search.scan(previous, next)?;
            }
            if end {
                break;
            }
            previous = next;
        }
        if search.open.is_some() {
            search.finish_window(clip(stop.minutes), stop.minutes)?;
        }
        Ok(search.solution)
    })();
    stkcraft_trace::function_result("access::solve_access_with_sun", || {
        stkcraft_trace::json!({
            "input":{"solar_source":sun.map(stkcraft_astro::LunisolarSource::name),"start_minutes":request.start_minutes,"stop_minutes":request.stop_minutes,"time_scale":"TAI","frame":"ECEF",
                "from_id":scenario.object(&request.from).map(|o|o.id()),"to_id":scenario.object(&request.to).map(|o|o.id()),
                "step_s":request.step_s,"tolerance_s":request.tolerance_s,"constraints":request.constraints.len(),"adaptive":mode==SearchMode::Adaptive},
            "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"windows":s.windows.len(),"evaluations":s.evaluations,
                "subdivisions":s.subdivisions,"elevation_subdivisions":s.elevation_subdivisions,"refinements":s.refinements,"lighting_tests":s.geometry.lighting_tests,"los_tests":s.geometry.line_of_sight,"station_rates":s.geometry.station_rates,"range_rate_filters":s.geometry.range_rate_filters,"max_probe_gap_s":s.max_probe_gap_s})),
            "error":result.as_ref().err().map(error_class),"failed_at_minutes":result.as_ref().err().and_then(failed_minutes)
        })
    });
    result
}

#[test]
fn events_enforce_remaining_budget_and_output_limit_during_search() {
    let scenario = Scenario::sample();
    let req = AccessRequest {
        from: "ISS (ZARYA)".to_owned(),
        to: "GPS BIIR-5".to_owned(),
        start_minutes: 0.0,
        stop_minutes: 1.0,
        step_s: 60.0,
        tolerance_s: 0.1,
        constraints: Vec::new(),
    };
    let resolver = |name: &str, frame, minutes| scenario.object_state(name, frame, minutes);
    let solution = solve_access_with_resolver(&scenario, &req, &resolver, SearchMode::Adaptive).unwrap();
    assert_eq!(solution.windows.len(), 1);
    let plan = req.temporal_plan().unwrap();
    let mut search =
        Search { plan: &plan, allowed: true, scenario: &scenario, request: &req, resolver: &resolver, light: None, solution, open: None };
    // Exercise the runtime limits without propagating a million states.
    search.solution.evaluations = MAX_SAMPLES - 1;
    assert!(search.probe(0.5).is_ok());
    assert!(matches!(search.probe(0.75), Err(AccessError::TooManySamples)));
    assert_eq!(search.solution.evaluations, MAX_SAMPLES);
    let events = search.solution.events[0];
    search.solution.windows.resize(MAX_WINDOWS, search.solution.windows[0]);
    search.solution.events.resize(MAX_WINDOWS, events);
    search.open = Some((events.start, req.start_minutes));
    assert!(matches!(search.finish_window(events.stop, req.stop_minutes), Err(AccessError::InvalidRequest(_))));
    assert_eq!(search.solution.windows.len(), MAX_WINDOWS);
    assert_eq!(search.solution.events.len(), MAX_WINDOWS);
}
