//! Raw access episodes and their complement on the requested TAI domain.
//! Keep touching episodes distinct even where interval algebra merges their union.
use super::*;
use stkcraft_time::EpochParts;
use stkcraft_trace::{function_result, json};

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sample {
    pub window: usize,
    pub start_minutes: f64,
    pub end_minutes: f64,
    pub duration_minutes: f64,
}

pub struct Table {
    rows: Vec<Sample>,
    set: intervals::Table,
}

pub struct ChartContext<'a> {
    pub epoch: EpochParts,
    pub start: EpochParts,
    pub endpoints: Option<(u32, u32)>,
    pub zero_eop: bool,
    pub table_sha256: &'a str,
}

/// Resolve intervals to scenario time once. Distinct offsets that resolve
/// to the same TAI instant may not stand for a positive event or gap.
pub fn access_report(scene: &Scenario, request: &ReportRequest, windows: &[AccessWindow]) -> Result<Table, ReportError> {
    let range = (request.from_minutes, request.to_minutes);
    let result = (|| {
        if windows.len() > MAX_REPORT_ROWS {
            return Err(ReportError::TooManyRows);
        }
        let points = windows.iter().map(|w| (w.start_minutes, w.stop_minutes)).collect::<Vec<_>>();
        let set = intervals::combine(range, &[&points])?;
        // The sweep validates the signed offsets, including every gap.
        // Check both epoch additions too, before resolving individual rows.
        let time = |m| scene.time_at(m).map_err(|_| ReportError::InvalidRequest("invalid access epoch"));
        time(range.0)?;
        time(range.1)?;
        let individual = intervals::Series::from_windows(points)?;
        let rows = individual
            .windows
            .iter()
            .zip(&individual.spans)
            .enumerate()
            .map(|(i, (&(a, b), span))| Sample { window: i + 1, start_minutes: a, end_minutes: b, duration_minutes: span.duration_ns as f64 / 60e9 })
            .collect();
        Ok(Table { rows, set })
    })();
    function_result("report::access_report", || {
        json!({"input":{"range_minutes":range,"windows":windows.len(),"time_scale":"TAI"},
        "output":result.as_ref().ok().map(|t|json!({"rows":t.rows.len(),"gap_seconds":t.set.gaps.total_seconds,"total_ns":t.set.any.total_ns.to_string(),"span_ns":t.set.span_ns.to_string()})),
        "error":result.as_ref().err().map(error_class)})
    });
    result
}

impl Table {
    pub fn rows(&self) -> &[Sample] {
        function_result(
            "report::access::Table::rows",
            || json!({"input":{"span_min":self.set.range,"time_scale":"TAI"},"output":{"count":self.rows.len()}}),
        );
        &self.rows
    }

    pub fn intervals(&self) -> &intervals::Table {
        function_result("report::access::Table::intervals", || {
            json!({"input":{"span_min":self.set.range,"time_scale":"TAI","windows":self.rows.len()},
            "output":{"gaps":self.set.gaps.windows.len(),"access_s":self.set.any.total_seconds,"gap_s":self.set.gaps.total_seconds}})
        });
        &self.set
    }

    pub fn report(&self) -> Report {
        // A fixed three-place display would erase sub-60 ms events.
        let minutes = |v: f64| {
            let text = v.to_string();
            if text.split_once('.').is_some_and(|(_, fraction)| fraction.len() > 3) { text } else { format!("{v:.3}") }
        };
        let result = Report {
            title: if self.rows.is_empty() { "Access windows (none)" } else { "Access windows" }.into(),
            columns: ["start_minutes", "end_minutes", "duration_minutes"].into_iter().map(str::to_owned).collect(),
            rows: self.rows.iter().map(|r| vec![minutes(r.start_minutes), minutes(r.end_minutes), minutes(r.duration_minutes)]).collect(),
        };
        function_result(
            "report::access::Table::report",
            || json!({"input":{"windows":self.rows.len(),"time_scale":"TAI","unit":"min"},"output":{"rows":result.rows.len()}}),
        );
        result
    }

    pub fn chart(&self, width: u32, height: u32, svg: bool, meta: &ChartContext<'_>) -> Result<Vec<u8>, ReportError> {
        use crate::plot::*;
        let digest_ok = meta.table_sha256.len() == 64 && meta.table_sha256.bytes().all(|c| c.is_ascii_hexdigit());
        let (start, stop) = self.set.range;
        let result = (|| {
            if self.rows.is_empty() {
                return Err(ReportError::Empty);
            }
            if !(320..=MAX_CHART_PIXELS).contains(&width) || !(200..=MAX_CHART_PIXELS).contains(&height) {
                return Err(ReportError::InvalidChart("access requires 320..4096 by 200..4096 pixels"));
            }
            if !digest_ok {
                return Err(ReportError::InvalidChart("invalid access table digest"));
            }
            let wide = width >= 640;
            let (left, right) = (if wide { 104. } else { 70. }, f64::from(width) - 40.);
            let top = 64.;
            let bottom = f64::from(height) - if wide { 52. } else { 68. };
            let lane = (bottom - top) * 0.5;
            let x = |m: f64| left + (right - left) * ((m - start) / (stop - start));
            let mut marks = Vec::new();
            let title = match meta.endpoints {
                Some((a, b)) => format!("ACCESS  {a} TO {b}"),
                None => "SUPPLIED INTERVALS".into(),
            };
            let eop = if meta.endpoints.is_none() {
                "UNKNOWN"
            } else if meta.zero_eop {
                "ZERO"
            } else {
                "SET"
            };
            let number = |v: f64| if v.abs() >= 1e4 || (v != 0. && v.abs() < 0.01) { format!("{v:.2E}") } else { format!("{v:.3}") };
            let ticks = if wide { 4 } else { 2 };
            let fraction = |k: i32| f64::from(k) / f64::from(ticks);
            let tick = |k| if k == ticks { stop } else { start + (stop - start) * fraction(k) };
            let relative = (0..ticks).any(|k| number(tick(k)) == number(tick(k + 1)));
            let origin = if relative { meta.start } else { meta.epoch };
            let unit = if relative { "TAI S" } else { "TAI MIN" };
            let epoch = format!("{unit} FROM {} S + {} NS", origin.seconds, origin.nanoseconds);
            let source = format!("EOP {eop}  UNVERIFIED");
            marks.push(Mark::Label((8., 5.), if wide { format!("{title}   {source}") } else { title }, INK));
            marks.push(Mark::Label((8., 23.), epoch, INK));
            // Keep ordinary daily totals at the same millisecond precision as the panel.
            let seconds = |s: f64| if (0.001..1e8).contains(&s) { format!("{s:.3}") } else { number(s) };
            let info = if wide {
                format!(
                    "{} INTERVALS   {} S ACCESS    {} GAPS   {} S GAP",
                    self.rows.len(),
                    seconds(self.set.any.total_seconds),
                    self.set.gaps.windows.len(),
                    seconds(self.set.gaps.total_seconds)
                )
            } else {
                source
            };
            marks.push(Mark::Label((8., 41.), info, INK));
            let digest = meta.table_sha256.to_ascii_uppercase();
            if wide {
                marks.push(Mark::Label((8., bottom + 30.), format!("TABLE SHA256 {digest}"), INK));
            } else {
                let (a, b) = digest.split_at(32);
                marks.push(Mark::Label((6., bottom + 30.), format!("SHA   {a}"), INK));
                marks.push(Mark::Label((6., bottom + 46.), format!("256   {b}"), INK));
            }
            for k in 0..=ticks {
                let u = left + (right - left) * fraction(k);
                let label = number(if relative { (stop - start) * fraction(k) * 60. } else { tick(k) });
                let offset = (u - label.len() as f64 * 4.).min(f64::from(width) - label.len() as f64 * 8. - 2.);
                marks.push(Mark::Label((offset, bottom + 6.), label, INK));
                marks.push(Mark::Line((u, top), (u, bottom), GRID));
            }
            for y in [top, top + lane, bottom] {
                marks.push(Mark::Line((left, y), (right, y), GRID));
            }
            for gap in [false, true] {
                let mid = top + if gap { 1.5 } else { 0.5 } * lane;
                let half = if gap { (lane * 0.15).min(16.) } else { (lane * 0.28).min(32.) };
                let (label, ink) = if gap { ("GAPS", AMBER) } else { ("ACCESS", BLUE) };
                marks.push(Mark::Label((8., mid - 5.), label.into(), ink));
                let mut bar = |a: f64, b: f64| {
                    // Compute width directly so subtraction of close pixel coordinates
                    // cannot make a real interval disappear from the vector export.
                    let w = (right - left) * ((b - a) / (stop - start));
                    marks.push(Mark::Interval { at: (x(a), mid - half), size: (w, 2. * half), gap, ink });
                };
                if gap {
                    for &(a, b) in &self.set.gaps.windows {
                        bar(a, b);
                    }
                } else {
                    for r in &self.rows {
                        bar(r.start_minutes, r.end_minutes);
                    }
                }
            }
            render(marks, width, height, svg)
        })();
        function_result("report::access::Table::chart", || {
            json!({"input":{"from_to":meta.endpoints,"span_min":[start,stop],"time_scale":"TAI",
            "table_sha256":digest_ok.then_some(meta.table_sha256),"width_px":width,"height_px":height,"svg":svg,"windows":self.rows.len(),"gaps":self.set.gaps.windows.len()},
            "output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)})
        });
        result
    }
}
