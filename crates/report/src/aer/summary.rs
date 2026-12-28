//! Per-window extrema, with time averages from composite Simpson quadrature.
//! Search uses geometric rates, not differences of the displayed samples.
use super::*;

const LIMIT: u64 = stkcraft_access::MAX_SAMPLES;
const INVALID_TIME: &str = "AER summary subdivision below TAI resolution";
type Point = (Sample, RateSample);

/// Elapsed TAI minutes from the scenario epoch. Ties use the first time.
/// Means are duration weighted. No statistics span an access gap.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PassSummary {
    pub window: usize,
    pub start_minutes: f64,
    pub stop_minutes: f64,
    pub min_elevation_deg: f64,
    pub min_elevation_minutes: f64,
    pub max_elevation_deg: f64,
    pub max_elevation_minutes: f64,
    pub mean_elevation_deg: f64,
    pub min_range_km: f64,
    pub min_range_minutes: f64,
    pub max_range_km: f64,
    pub max_range_minutes: f64,
    pub mean_range_km: f64,
}

impl PassSummary {
    /// Reject invalid worker results before using their times as seek targets.
    pub fn valid_rows(rows: &[Self]) -> bool {
        let mut prior = f64::NEG_INFINITY;
        let valid = rows.len() <= MAX_REPORT_ROWS
            && rows.iter().enumerate().all(|(i, r)| {
                let ok = r.window == i + 1
                    && r.start_minutes.is_finite()
                    && r.stop_minutes.is_finite()
                    && prior <= r.start_minutes
                    && r.start_minutes < r.stop_minutes
                    && [r.min_elevation_minutes, r.max_elevation_minutes, r.min_range_minutes, r.max_range_minutes]
                        .iter()
                        .all(|m| (r.start_minutes..=r.stop_minutes).contains(m))
                    && r.min_elevation_deg >= -90.
                    && r.max_elevation_deg <= 90.
                    && (r.min_elevation_deg..=r.max_elevation_deg).contains(&r.mean_elevation_deg)
                    && r.min_range_km > 0.
                    && r.max_range_km.is_finite()
                    && (r.min_range_km..=r.max_range_km).contains(&r.mean_range_km);
                prior = r.stop_minutes;
                ok
            });
        function_result("report::aer::PassSummary::valid_rows", || {
            json!({
                "input":{"rows":rows.len(),"time_scale":"TAI","units":["min","deg","km"]},"output":{"valid":valid}
            })
        });
        valid
    }
}

#[derive(Debug)]
pub struct SummaryTable {
    pub rows: Vec<PassSummary>,
    /// Upper bound on quadrature panel width, before midpoint subdivision.
    pub max_panel_seconds: f64,
    /// Limit on the final width of a bracket with a detected rate reversal.
    pub refinement_seconds: f64,
    pub evaluations: u64,
}

/// Use the smaller of the requested interval and the access search step.
/// Multiple reversals between probes can go undetected. The refinement
/// bound is not an error bound for the physical state or for the means.
pub fn summarize(
    scene: &Scenario,
    request: &AccessRequest,
    windows: &[AccessWindow],
    sample_seconds: f64,
    resolver: &StateResolver<'_>,
) -> Result<SummaryTable, ReportError> {
    let mut evaluations = 0;
    let mut last = None;
    let result = (|| {
        if !request.step_s.is_finite()
            || !request.tolerance_s.is_finite()
            || request.tolerance_s < 1e-9
            || request.tolerance_s > request.step_s
            || !sample_seconds.is_finite()
            || sample_seconds < 1e-9
            || !request.start_minutes.is_finite()
            || !request.stop_minutes.is_finite()
            || request.start_minutes >= request.stop_minutes
        {
            return Err(ReportError::InvalidRequest("invalid AER summary settings"));
        }
        if windows.len() > MAX_REPORT_ROWS {
            return Err(ReportError::TooManyRows);
        }
        let site = Site::resolve(scene, request)?;
        let max_panel_seconds = sample_seconds.min(request.step_s);
        let refinement_seconds = request.tolerance_s.min(0.001);
        let mut prior = request.start_minutes;
        let mut cost = 0_u64;
        let mut plan = Vec::with_capacity(windows.len());
        for w in windows {
            let (a, b) = (w.start_minutes, w.stop_minutes);
            if !(prior <= a && a < b && b <= request.stop_minutes) {
                return Err(ReportError::InvalidRequest("invalid AER summary windows"));
            }
            let panels = ((b - a) * 60. / max_panel_seconds).ceil();
            if !(1.0..=LIMIT as f64).contains(&panels) {
                return Err(ReportError::InvalidRequest("AER summary evaluation limit"));
            }
            // Preflight all panels before resolving a state. Bisections below
            // also spend this budget, including unsuccessful probes.
            let n = panels as u64;
            cost += 4 * n + 1;
            if cost > LIMIT {
                return Err(ReportError::InvalidRequest("AER summary evaluation limit"));
            }
            plan.push((w, n));
            prior = b;
        }
        let mut rows = Vec::with_capacity(plan.len());
        for (i, (w, n)) in plan.into_iter().enumerate() {
            let mut at = |minutes| {
                if evaluations >= LIMIT {
                    return Err(ReportError::InvalidRequest("AER summary evaluation limit"));
                }
                evaluations += 1;
                last = Some(minutes);
                site.at(scene, resolver, i + 1, minutes)
            };
            rows.push(pass(scene, *w, n, refinement_seconds, &mut at)?);
        }
        if !PassSummary::valid_rows(&rows) {
            return Err(ReportError::InvalidRequest("invalid AER summary result"));
        }
        Ok(SummaryTable { rows, max_panel_seconds, refinement_seconds, evaluations })
    })();
    function_result("report::aer::summarize", || {
        json!({
            "input":{"from_id":scene.object(&request.from).map(ObjectRef::id),"to_id":scene.object(&request.to).map(ObjectRef::id),
            "time_scale":"TAI","axes":"geodetic_enu","windows":windows.len(),"step_s":request.step_s,"sample_s":sample_seconds,"tolerance_s":request.tolerance_s},
            "output":result.as_ref().ok().map(|t|json!({"rows":t.rows.len(),"max_panel_s":t.max_panel_seconds,"refinement_s":t.refinement_seconds})),
            "evaluations":evaluations,"last_min":last,"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

fn pass(
    scene: &Scenario,
    w: AccessWindow,
    n: u64,
    tolerance: f64,
    at: &mut impl FnMut(f64) -> Result<Point, ReportError>,
) -> Result<PassSummary, ReportError> {
    let (start, stop) = (w.start_minutes, w.stop_minutes);
    let result = (|| {
        let mut a = at(start)?;
        let window = a.0.window;
        let mut low = a.0;
        let mut high = low;
        let mut near = low;
        let mut far = low;
        let mut observe = |s: Sample| {
            if s.elevation_deg < low.elevation_deg || (s.elevation_deg == low.elevation_deg && s.minutes < low.minutes) {
                low = s;
            }
            if s.elevation_deg > high.elevation_deg || (s.elevation_deg == high.elevation_deg && s.minutes < high.minutes) {
                high = s;
            }
            if s.range_km < near.range_km || (s.range_km == near.range_km && s.minutes < near.minutes) {
                near = s;
            }
            if s.range_km > far.range_km || (s.range_km == far.range_km && s.minutes < far.minutes) {
                far = s;
            }
        };
        let midpoint = |l: f64, r: f64| {
            let m = l + (r - l) * 0.5;
            let epoch = |v| scene.time_at(v).map_err(|_| ReportError::InvalidRequest(INVALID_TIME));
            let mid = epoch(m)?;
            if !(epoch(l)? < mid && mid < epoch(r)?) {
                return Err(ReportError::InvalidRequest(INVALID_TIME));
            }
            Ok(m)
        };
        let mut means = [0., 0.];
        let mut stack = Vec::with_capacity(25);
        for i in 1..=n {
            let end = if i == n { stop } else { start + (stop - start) * (i as f64 / n as f64) };
            let mid = at(midpoint(a.0.minutes, end)?)?;
            let b = at(end)?;
            // Compare one Simpson panel with two half panels. The difference
            // controls subdivision, not a claimed bound on model error. Push
            // right first so all accepted subintervals arrive in time order.
            stack.push((a, mid, b, 0_u8));
            while let Some((l, c, r, depth)) = stack.pop() {
                let q = at(midpoint(l.0.minutes, c.0.minutes)?)?;
                let s = at(midpoint(c.0.minutes, r.0.minutes)?)?;
                let simpson = |left: Sample, center: Sample, right: Sample| {
                    let mean = |x: f64, y: f64, z: f64| y + ((x - y) / 6. + (z - y) / 6.);
                    [mean(left.elevation_deg, center.elevation_deg, right.elevation_deg), mean(left.range_km, center.range_km, right.range_km)]
                };
                let rough = simpson(l.0, c.0, r.0);
                let first = simpson(l.0, q.0, c.0);
                let last = simpson(c.0, s.0, r.0);
                let split = [(first[0] * 0.5 + last[0] * 0.5), (first[1] * 0.5 + last[1] * 0.5)];
                if (rough[0] - split[0]).abs() > 1e-7 || (rough[1] - split[1]).abs() > 1e-6 {
                    if depth >= 24 {
                        return Err(ReportError::InvalidRequest("AER summary quadrature limit"));
                    }
                    stack.push((c, s, r, depth + 1));
                    stack.push((l, q, c, depth + 1));
                    continue;
                }
                for p in [q, c, s, r] {
                    observe(p.0);
                }
                let fraction = (r.0.minutes - l.0.minutes) / (r.0.minutes - start);
                for (mean, panel) in means.iter_mut().zip(split) {
                    *mean += (panel - *mean) * fraction;
                }
                for (left, right) in [(l, q), (q, c), (c, s), (s, r)] {
                    for elevation in [true, false] {
                        let slope = |p: Point| if elevation { p.1.elevation_rate_deg_s } else { Some(p.1.range_rate_km_s) };
                        let (Some(dl), Some(dr)) = (slope(left), slope(right)) else {
                            continue;
                        };
                        // A zero or vertical sample is already a candidate.
                        if dl == 0. || dr == 0. || dl.is_sign_positive() == dr.is_sign_positive() {
                            continue;
                        }
                        let (mut l, mut r) = (left.0.minutes, right.0.minutes);
                        for _ in 0..64 {
                            if (r - l) * 60. <= tolerance {
                                break;
                            }
                            let time = midpoint(l, r)?;
                            let p = at(time)?;
                            observe(p.0);
                            match slope(p) {
                                None | Some(0.) => {
                                    l = time;
                                    r = time;
                                    break;
                                }
                                Some(d) if d.is_sign_positive() == dl.is_sign_positive() => l = time,
                                Some(_) => r = time,
                            }
                        }
                        if (r - l) * 60. > tolerance {
                            return Err(ReportError::InvalidRequest("AER summary refinement limit"));
                        }
                    }
                }
            }
            a = b;
        }
        let [mean_elevation_deg, mean_range_km] = means;
        Ok(PassSummary {
            window,
            start_minutes: start,
            stop_minutes: stop,
            min_elevation_deg: low.elevation_deg,
            min_elevation_minutes: low.minutes,
            max_elevation_deg: high.elevation_deg,
            max_elevation_minutes: high.minutes,
            mean_elevation_deg,
            min_range_km: near.range_km,
            min_range_minutes: near.minutes,
            max_range_km: far.range_km,
            max_range_minutes: far.minutes,
            mean_range_km,
        })
    })();
    function_result("report::aer::summary::pass", || {
        json!({
            "input":{"span_min":[start,stop],"time_scale":"TAI","panels":n,"tolerance_s":tolerance,"axes":"geodetic_enu"},
            "output":result.as_ref().ok(),"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    // Closed forms for the quadrature, event detection and ties. These
    // functions test the numerical primitives, not satellite accuracy.
    #[test]
    fn quadratic_integrals_and_disjoint_stationary_times() {
        let scene = Scenario::empty("quadrature");
        let w = AccessWindow { start_minutes: 0., stop_minutes: 1. };
        let mut point = |t: f64| {
            Ok((
                Sample { window: 1, minutes: t, azimuth_deg: None, elevation_deg: 40. - (t - 0.3).powi(2), range_km: 1. + (t - 0.7).powi(2) },
                RateSample {
                    window: 1,
                    minutes: t,
                    azimuth_rate_deg_s: Some(0.),
                    elevation_rate_deg_s: Some((0.3 - t) / 30.),
                    range_rate_km_s: (t - 0.7) / 30.,
                },
            ))
        };
        let row = pass(&scene, w, 1, 0.001, &mut point).unwrap();
        let integral = (0.3_f64.powi(3) + 0.7_f64.powi(3)) / 3.;
        assert!((row.mean_elevation_deg - 40. + integral).abs() < 1e-12);
        assert!((row.mean_range_km - 1. - integral).abs() < 1e-12);
        assert!((row.max_elevation_minutes - 0.3).abs() * 60. < 0.001);
        assert!((row.min_range_minutes - 0.7).abs() * 60. < 0.001);
        assert_eq!(row.min_elevation_minutes, 1.);
        assert_eq!(row.max_range_minutes, 0.);
        assert!(PassSummary::valid_rows(&[row]));
        for bad in [
            PassSummary { start_minutes: f64::NAN, ..row },
            PassSummary { min_range_minutes: 1.1, ..row },
            PassSummary { mean_range_km: 0., ..row },
            PassSummary { mean_elevation_deg: 42., ..row },
        ] {
            assert!(!PassSummary::valid_rows(&[bad]));
        }
        let short = AccessWindow { stop_minutes: 1e-5, ..w };
        let row = pass(&scene, short, 1, 0.001, &mut point).unwrap();
        assert_eq!(row.max_elevation_minutes, short.stop_minutes);
        assert_eq!(row.max_range_minutes, short.start_minutes);
        assert!(pass(&scene, AccessWindow { stop_minutes: 1e-11, ..w }, 1, 0.001, &mut point).is_err());
    }

    #[test]
    fn vertical_turn_keeps_peak_and_first_of_equal_ranges() {
        let scene = Scenario::empty("vertical");
        let w = AccessWindow { start_minutes: -0.5, stop_minutes: 0.5 };
        // A meridian crossing at constant slant range.
        let mut line = |t: f64| {
            Ok((
                Sample { window: 1, minutes: t, azimuth_deg: None, elevation_deg: 90. - t.abs(), range_km: 1. },
                RateSample {
                    window: 1,
                    minutes: t,
                    azimuth_rate_deg_s: None,
                    elevation_rate_deg_s: (t != 0.).then_some(-t.signum() / 60.),
                    range_rate_km_s: 0.,
                },
            ))
        };
        let row = pass(&scene, w, 1, 0.001, &mut line).unwrap();
        assert_eq!(row.max_elevation_deg, 90.);
        assert_eq!(row.max_elevation_minutes, 0.);
        assert_eq!(row.min_elevation_minutes, -0.5);
        assert_eq!(row.mean_elevation_deg, 89.75);
        assert_eq!((row.min_range_minutes, row.max_range_minutes), (-0.5, -0.5));
    }

    #[test]
    fn rejects_invalid_plans_before_state_queries_and_reports_missing_interior_time() {
        let mut scene = Scenario::sample();
        scene.add_facility("YARL", -29.0464, 115.3467, 0.244, None).unwrap();
        let req = AccessRequest {
            from: "YARL".into(),
            to: "ISS (ZARYA)".into(),
            start_minutes: 0.,
            stop_minutes: 2.,
            step_s: 60.,
            tolerance_s: 0.1,
            constraints: vec![],
        };
        let window = AccessWindow { start_minutes: 0., stop_minutes: 1. };
        let mut probes = Vec::new();
        for (windows, sample) in [(vec![window, window], 5.), (vec![window], 1e-7), (vec![window], f64::NAN)] {
            let result = summarize(&scene, &req, &windows, sample, &|_, _, _| panic!("unexpected state probe"));
            assert!(matches!(result, Err(ReportError::InvalidRequest(_))));
        }
        let record = std::cell::RefCell::new(&mut probes);
        let result = summarize(&scene, &req, &[window], 60., &|name, frame, t| {
            record.borrow_mut().push(t);
            if t == 0.25 {
                return Err(ScenarioError::UnknownObject(name.into()));
            }
            scene.object_state(name, frame, t)
        });
        assert!(matches!(result, Err(ReportError::InteriorDependency { minutes: 0.25, .. })));
        assert!(probes.contains(&0.5));
    }
}
