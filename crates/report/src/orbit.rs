//! Geocentric ICRF state samples. All consumers share these unrounded vectors.
use super::*;
use stkcraft_trace::{function_result, json};

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sample {
    pub minutes: f64,
    pub position_km: [f64; 3],
    pub velocity_km_s: [f64; 3],
}

pub struct Table {
    rows: Vec<Sample>,
    pub step_s: Option<f64>,
}

impl Sample {
    /// All three lanes use one symmetric scale. Zero vectors stay centered.
    pub fn extent(rows: &[Self], velocity: bool) -> Option<f64> {
        let result = (|| {
            if !(2..=MAX_REPORT_ROWS).contains(&rows.len()) {
                return None;
            }
            let mut last = None;
            let mut peak = 0.0_f64;
            for row in rows {
                if !row.minutes.is_finite()
                    || last.is_some_and(|m| row.minutes <= m)
                    || !row.position_km.iter().chain(&row.velocity_km_s).all(|v| v.is_finite())
                {
                    return None;
                }
                last = Some(row.minutes);
                for value in if velocity { row.velocity_km_s } else { row.position_km } {
                    peak = peak.max(value.abs());
                }
            }
            Some(peak)
        })();
        function_result(
            "report::orbit::Sample::extent",
            || json!({"input":{"rows":rows.len(),"frame":"ICRF","time_scale":"TAI","units":if velocity{"km/s"}else{"km"}},"output":{"peak":result},"error":result.is_none()}),
        );
        result
    }
}

impl Table {
    pub fn rows(&self) -> &[Sample] {
        function_result(
            "report::orbit::Table::rows",
            || json!({"input":{"sample_s":self.step_s,"time_scale":"TAI","frame":"ICRF"},"output":{"rows":self.rows.len()}}),
        );
        &self.rows
    }
    pub fn report(&self, target: &str) -> Report {
        // Keep the original minimum widths where they are sufficient. No rounding of significant digits.
        let cell = |value: f64, places: usize| {
            let s = value.to_string();
            if s.split_once('.').is_some_and(|(_, frac)| frac.len() > places) { s } else { format!("{value:.places$}") }
        };
        let result = Report {
            title: format!("Orbit state: {target}"),
            columns: ["minutes", "x_km", "y_km", "z_km", "vx_km_s", "vy_km_s", "vz_km_s"].into_iter().map(str::to_owned).collect(),
            rows: self
                .rows
                .iter()
                .map(|r| {
                    std::iter::once(cell(r.minutes, 3)).chain(r.position_km.map(|v| cell(v, 3))).chain(r.velocity_km_s.map(|v| cell(v, 6))).collect()
                })
                .collect(),
        };
        function_result(
            "report::orbit::Table::report",
            || json!({"input":{"samples":self.rows.len(),"time_scale":"TAI","frame":"ICRF","units":["min","km","km/s"]},"output":{"rows":result.rows.len()}}),
        );
        result
    }
}

/// Resolve each time before propagation. A last regular point rounding to
/// the stop nanosecond is replaced by the original endpoint.
/// Bounds use signed TAI minutes. The optional step is in TAI seconds.
pub fn grid(scene: &Scenario, request: &ReportRequest, step: Option<f64>) -> Result<Vec<f64>, ReportError> {
    let (start, stop) = (request.from_minutes, request.to_minutes);
    let result = (|| {
        let instant = |m| scene.time_at(m).map_err(|_| ReportError::InvalidRequest("invalid orbit epoch"));
        let Some(s) = step else {
            let times = orbit_sample_minutes(request)?;
            let mut previous = None;
            for &t in &times {
                let tai = instant(t)?;
                if previous.is_some_and(|p| p >= tai) {
                    return Err(ReportError::InvalidRequest("orbit grid below TAI resolution"));
                }
                previous = Some(tai);
            }
            return Ok(times);
        };
        if !(s >= 1e-9 && s.is_finite() && (stop - start).is_finite() && start < stop) {
            return Err(ReportError::InvalidRequest("orbit requires an increasing span and sampleSeconds >= 1 ns"));
        }
        let mut prior = instant(start)?;
        let end = instant(stop)?;
        if prior >= end {
            return Err(ReportError::InvalidRequest("orbit span below TAI resolution"));
        }
        let mut times = vec![start];
        for n in 1..=MAX_REPORT_ROWS {
            let m = start + n as f64 * (s / 60.);
            if m >= stop {
                break;
            }
            let now = instant(m)?;
            if now >= end {
                break;
            }
            if now <= prior {
                return Err(ReportError::InvalidRequest("orbit grid below TAI resolution"));
            }
            if times.len() + 2 > MAX_REPORT_ROWS {
                return Err(ReportError::TooManyRows);
            }
            times.push(m);
            prior = now;
        }
        times.push(stop);
        Ok(times)
    })();
    function_result(
        "report::orbit::grid",
        || json!({"input":{"span_min":[start,stop],"sample_s":step,"time_scale":"TAI"},"output":{"count":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)}),
    );
    result
}

/// Resolve the orbit-report target at the first and last report time, through the path the rows
/// use, before any interior sample, so a missing state dependency (GM, host source, kernel
/// coverage) fails at once and names the bound. DEBUG `report::preflight` records the bound,
/// TAI minutes, object ID, host, frame, origin, report kind and availability or error class.
fn preflight(
    scenario: &Scenario,
    request: &ReportRequest,
    bound: &'static str,
    minutes: f64,
    resolver: &StateResolver<'_>,
    expected: BodyId,
) -> Result<stkcraft_scenario::ObjectState, ReportError> {
    let result = resolve_for_body(scenario, resolver, &request.target, Frame::Icrf, minutes, expected)
        .map_err(|source| ReportError::State { target: request.target.clone(), source });
    stkcraft_trace::function_result("report::preflight", || {
        let input = stkcraft_trace::json!({"bound": bound, "minutes_from_scenario_epoch": minutes, "time_scale": "TAI", "frame": "ICRF",
                "kind": "orbit", "object_id": scenario.object(&request.target).map(ObjectRef::id),
                "origin": "geocentric", "expected_body_naif_id": expected.naif_id()});
        match &result {
            Ok(_) => stkcraft_trace::json!({"input": input, "output": {"available": true}}),
            Err(error) => stkcraft_trace::json!({"input": input, "error": error_class(error)}),
        }
    });
    result.map_err(|source| ReportError::Dependency { bound, minutes, source: Box::new(source) })
}

pub fn sample(scenario: &Scenario, request: &ReportRequest, step: Option<f64>, resolver: &StateResolver<'_>) -> Result<Table, ReportError> {
    let mut expected_body = None;
    let mut position_source_id = None;
    let result = grid(scenario, request, step).and_then(|times| {
        let target = scenario.object(&request.target).ok_or_else(|| ReportError::UnknownTarget(request.target.clone()))?;
        position_source_id = Some(match target {
            ObjectRef::Sensor(sensor) => sensor.parent_id(),
            terminal => terminal.id(),
        });
        let expected = match target {
            ObjectRef::Constellation(_) | ObjectRef::Chain(_) => return Err(ReportError::InvalidRequest("a group has no orbital state")),
            ObjectRef::Satellite(satellite) => satellite.body,
            ObjectRef::Facility(facility) => facility.body,
            ObjectRef::Target(target) => target.body,
            // Query the sensor itself so a resolver returning the parent ID
            // is rejected even if the two numerical states are identical.
            ObjectRef::Sensor(_) => {
                scenario
                    .state_identity(&request.target, request.from_minutes)
                    .map_err(|source| ReportError::State { target: request.target.clone(), source })?
                    .parent_body
            }
        };
        expected_body = Some(expected);

        let first = preflight(scenario, request, "start", request.from_minutes, resolver, expected)?;
        let last = preflight(scenario, request, "stop", request.to_minutes, resolver, expected)?;
        let mut rows = Vec::with_capacity(times.len());
        for t in times {
            let interior;
            let state = if t == request.from_minutes {
                &first
            } else if t == request.to_minutes {
                &last
            } else {
                interior = resolve_for_body(scenario, resolver, &request.target, Frame::Icrf, t, expected).map_err(|source| {
                    ReportError::InteriorDependency { minutes: t, source: Box::new(ReportError::State { target: request.target.clone(), source }) }
                })?;
                &interior
            };
            rows.push(Sample {
                minutes: t,
                position_km: [state.position.x, state.position.y, state.position.z],
                velocity_km_s: [state.velocity.x, state.velocity.y, state.velocity.z],
            });
        }
        Ok(Table { rows, step_s: step })
    });
    stkcraft_trace::function_result("report::orbit::sample", || {
        let input = stkcraft_trace::json!({"sample_s":step,"from_minutes": request.from_minutes, "position_source_id":position_source_id, "to_minutes": request.to_minutes,
            "time_scale": "TAI", "frame": "ICRF", "origin": "geocentric", "object_id": scenario.object(&request.target).map(ObjectRef::id),
            "expected_body_naif_id": expected_body.map(BodyId::naif_id)});
        match &result {
            Ok(report) => stkcraft_trace::json!({"input": input, "output": {"rows": report.rows.len()}}),
            Err(error) => stkcraft_trace::json!({"input": input, "error": error_class(error), "failed_at_minutes": failed_minutes(error)}),
        }
    });
    result
}

pub struct ChartContext<'a> {
    pub object_id: u32,
    pub velocity: bool,
    pub epoch: stkcraft_time::EpochParts,
    pub start: stkcraft_time::EpochParts,
    pub zero_eop: bool,
    pub context_sha256: &'a str,
}

impl Table {
    pub fn chart(&self, width: u32, height: u32, svg: bool, meta: &ChartContext<'_>) -> Result<Vec<u8>, ReportError> {
        use crate::plot::*;
        let result = (|| {
            if !(320..=MAX_CHART_PIXELS).contains(&width) || !(200..=MAX_CHART_PIXELS).contains(&height) {
                return Err(ReportError::InvalidChart("orbit requires 320..4096 by 200..4096 pixels"));
            }
            if meta.context_sha256.len() != 64 || !meta.context_sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(ReportError::InvalidChart("invalid orbit context"));
            }
            let peak = Sample::extent(&self.rows, meta.velocity).ok_or(ReportError::InvalidChart("invalid orbit samples"))?;
            let start = self.rows.first().ok_or(ReportError::Empty)?.minutes;
            let stop = self.rows.last().ok_or(ReportError::Empty)?.minutes;
            let wide = width >= 640;
            let compact = height < 384;
            let left = if wide { 104. } else { 82. };
            let right = f64::from(width) - if wide { 48. } else { 40. };
            let bottom = f64::from(height) - if wide { 48. } else { 61. };
            let top = if wide { 57. } else { 46. };
            let lane = (bottom - top) / 3.;
            let x = |m: f64| left + (right - left) * ((m - start) / (stop - start)).clamp(0., 1.);
            let number = |v: f64| if v.abs() >= 1e4 || (v != 0. && v.abs() < 1e-2) { format!("{v:.2E}") } else { format!("{v:.3}") };
            let mut marks = Vec::new();
            let eop = if meta.zero_eop { "ZERO" } else { "SET" };
            let digest = meta.context_sha256.to_ascii_uppercase();
            let head = if wide {
                format!("ORBIT  {}   GEOCENTRIC ICRF   EOP {eop}   UNVERIFIED", meta.object_id)
            } else {
                format!("GEO ICRF  EOP {eop}  UNVERIFIED")
            };
            marks.push(Mark::Label((8., 7.), head, INK));
            // Use elapsed seconds from an explicit TAI origin when rounded
            // minute ticks become indistinguishable (e.g. subsecond reports).
            let ticks = if wide { 4 } else { 2 };
            let offset = |k: i32| (stop - start) * (f64::from(k) / f64::from(ticks));
            let tick = |k: i32| if k == ticks { stop } else { start + offset(k) };
            let relative = (0..ticks).any(|k| number(tick(k)) == number(tick(k + 1)));
            let epoch = if relative {
                format!("TAI START {} S + {} NS", meta.start.seconds, meta.start.nanoseconds)
            } else {
                format!("TAI {} S + {} NS", meta.epoch.seconds, meta.epoch.nanoseconds)
            };
            let cadence = self.step_s.map(|s| format!("STEP {} S", number(s))).unwrap_or_else(|| "10 INTERVALS".into());
            marks.push(Mark::Label((8., 24.), if wide { format!("{epoch}    {cadence}") } else { epoch }, INK));
            if wide {
                marks.push(Mark::Label((8., bottom + 29.), format!("SHA256 {digest}"), INK));
            } else {
                let (a, b) = digest.split_at(32);
                marks.push(Mark::Label((6., bottom + 24.), format!("SHA    {a}"), INK));
                marks.push(Mark::Label((6., bottom + 40.), format!("256    {b}"), INK));
            }
            marks.push(Mark::Label((8., bottom + 6.), if relative { "TAI S" } else { "TAI MIN" }.into(), INK));
            for k in 0..=ticks {
                let label = number(if relative { offset(k) * 60. } else { tick(k) });
                let u = left + (right - left) * f64::from(k) / f64::from(ticks);
                let label_x = (u - label.len() as f64 * 4.).min(f64::from(width) - label.len() as f64 * 8. - 2.).max(70.);
                marks.push(Mark::Label((label_x, bottom + 6.), label, INK));
            }
            let labels = if meta.velocity { ["VX KM/S", "VY KM/S", "VZ KM/S"] } else { ["X KM", "Y KM", "Z KM"] };
            for (k, (title, ink)) in labels.into_iter().zip([BLUE, GREEN, AMBER]).enumerate() {
                let a = top + lane * k as f64;
                let b = a + lane - if compact { 5. } else { 15. };
                let mid = (a + b) / 2.;
                marks.push(Mark::Label((8., mid - 5.), title.into(), ink));
                if !compact {
                    marks.push(Mark::Label((8., a), number(peak), INK));
                    marks.push(Mark::Label((8., b - 9.), number(-peak), INK));
                } else {
                    marks.push(Mark::Label(
                        (4., a - 3.),
                        format!("+/-{}", if peak != 0. && !(0.1..1e4).contains(&peak) { format!("{peak:.1E}") } else { format!("{peak:.1}") }),
                        INK,
                    ));
                }
                for j in 0..=ticks {
                    let u = left + (right - left) * f64::from(j) / f64::from(ticks);
                    marks.push(Mark::Line((u, a), (u, b), GRID));
                }
                for y in [a, mid, b] {
                    marks.push(Mark::Line((left, y), (right, y), GRID));
                }
                let mut prior = None;
                for s in &self.rows {
                    let v = if meta.velocity { s.velocity_km_s } else { s.position_km };
                    let value = *v.get(k).ok_or(ReportError::InvalidChart("unknown component"))?;
                    let p = (x(s.minutes), if peak == 0. { mid } else { mid - (b - a) * 0.5 * (value / peak) });
                    if let Some(q) = prior {
                        marks.push(Mark::Line(q, p, ink));
                    }
                    marks.push(Mark::Dot(p, ink));
                    prior = Some(p);
                }
            }
            render(marks, width, height, svg)
        })();
        function_result(
            "report::orbit::Table::chart",
            || json!({"input":{"object_id":meta.object_id,"context_sha256":(meta.context_sha256.len()==64 && meta.context_sha256.bytes().all(|b|b.is_ascii_hexdigit())).then_some(meta.context_sha256),"rows":self.rows.len(),"width_px":width,"height_px":height,"svg":svg,"units":if meta.velocity{"km/s"}else{"km"},"time_scale":"TAI","frame":"ICRF","origin":"geocentric"},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)}),
        );
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids_budget_both_ends_and_reuse_preflight_states() {
        let scene = Scenario::sample();
        let mut req = ReportRequest { kind: ReportKind::Orbit, target: "ISS (ZARYA)".into(), from_minutes: 0., to_minutes: 9999. };
        let limit = grid(&scene, &req, Some(60.)).unwrap();
        assert_eq!(limit.len(), MAX_REPORT_ROWS);
        assert_eq!(limit.last(), Some(&9999.));
        req.to_minutes = 9999.001;
        let calls = std::cell::RefCell::new(Vec::new());
        let resolve = |name: &str, frame: Frame, t: f64| {
            calls.borrow_mut().push(t);
            scene.object_state(name, frame, t)
        };
        assert!(matches!(sample(&scene, &req, Some(60.), &resolve), Err(ReportError::TooManyRows)));
        assert!(calls.borrow().is_empty());
        req.to_minutes = 2.25;
        let table = sample(&scene, &req, Some(60.), &resolve).unwrap();
        assert_eq!(*calls.borrow(), [0., 2.25, 1., 2.]);
        assert_eq!(table.rows.iter().map(|s| s.minutes).collect::<Vec<_>>(), [0., 1., 2., 2.25]);
        let meta = ChartContext {
            epoch: scene.epoch.parts().unwrap(),
            start: scene.epoch.parts().unwrap(),
            zero_eop: true,
            object_id: scene.object(&req.target).unwrap().id(),
            context_sha256: "",
            velocity: false,
        };
        assert!(table.chart(320, 200, true, &meta).is_err());
        assert!(table.chart(319, 200, true, &meta).is_err());
        assert!(table.chart(320, 199, false, &meta).is_err());
    }

    #[test]
    fn profiles_reject_unsorted_times_and_nonfinite_values_on_either_series() {
        let scene = Scenario::sample();
        let req = ReportRequest { kind: ReportKind::Orbit, target: "ISS (ZARYA)".into(), from_minutes: -1., to_minutes: 1. };
        let mut rows = sample(&scene, &req, None, &|n, f, m| scene.object_state(n, f, m)).unwrap().rows;
        for velocity in [false, true] {
            assert!(Sample::extent(&rows, velocity).unwrap() > 0.);
            assert!(Sample::extent(&[], velocity).is_none());
        }
        rows.swap(0, 1);
        assert!(Sample::extent(&rows, true).is_none());
        rows.swap(0, 1);
        rows[0].velocity_km_s[1] = f64::NAN;
        assert!(Sample::extent(&rows, false).is_none());
    }
}
