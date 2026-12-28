//! Shared plot geometry for SVG and PNG. All caption content is fixed
//! ASCII, finite numbers or a validated digest. No external assets.
use super::*;
use crate::plot::*;

pub struct ChartContext<'a> {
    pub epoch: stkcraft_time::EpochParts,
    pub zero_eop: bool,
    pub step_s: f64,
    pub context_sha256: &'a str,
    pub from_id: u32,
    pub to_id: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Series {
    Geometry,
    Rates,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DailyQuality {
    Unused,
    Bulletin,
    Predicted,
}

impl Table {
    pub fn chart(&self, width: u32, height: u32, svg: bool, meta: &ChartContext<'_>) -> Result<Vec<u8>, ReportError> {
        let result = self.chart_series(width, height, svg, meta, Series::Geometry, None);
        function_result("report::aer::Table::chart", || {
            json!({
                "input":{"width_px":width,"height_px":height,"svg":svg,"rows":self.rows.len(),"span_min":self.span,"time_scale":"TAI",
                "from_id":meta.from_id,"to_id":meta.to_id,"axes":"geodetic_enu","zero_eop":meta.zero_eop},
                "output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    pub fn chart_series(
        &self,
        width: u32,
        height: u32,
        svg: bool,
        meta: &ChartContext<'_>,
        series: Series,
        daily: Option<DailyQuality>,
    ) -> Result<Vec<u8>, ReportError> {
        let rates = series == Series::Rates;
        let (start, stop) = self.span;
        let result = (|| {
            if self.rows.is_empty() {
                return Err(ReportError::Empty);
            }
            if !(640..=MAX_CHART_PIXELS).contains(&width) || !(384..=MAX_CHART_PIXELS).contains(&height) {
                return Err(ReportError::InvalidChart("AER requires 640..4096 by 384..4096 pixels"));
            }
            if meta.context_sha256.len() != 64
                || !meta.context_sha256.bytes().all(|b| b.is_ascii_hexdigit())
                || !meta.step_s.is_finite()
                || meta.step_s <= 0.
                || !((stop - start).is_finite() && stop > start)
            {
                return Err(ReportError::InvalidChart("invalid AER context"));
            }
            let mut marks = Vec::new();
            let eop = match (meta.zero_eop, daily) {
                (true, None) => "ZERO",
                (true, Some(_)) => return Err(ReportError::InvalidChart("conflicting EOP flags")),
                (false, None) => "PROVIDED",
                (false, Some(DailyQuality::Unused)) => "UNUSED",
                (false, Some(DailyQuality::Bulletin)) => "BULLETIN A",
                (false, Some(DailyQuality::Predicted)) => "PREDICTED",
            };
            let product = if rates { "AER RATES" } else { "AER" };
            let compact = |v: f64| if v.abs() >= 1e5 || (v != 0. && v.abs() < 1e-3) { format!("{v:.2E}") } else { format!("{v:.3}") };
            marks.push(Mark::Label(
                (16., 14.),
                format!("{product}   {} TO {}    GEOMETRIC ENU    EOP {}    UNVERIFIED", meta.from_id, meta.to_id, eop),
                INK,
            ));
            marks.push(Mark::Label(
                (16., 34.),
                format!("TAI EPOCH {} S + {} NS    SAMPLE {} S", meta.epoch.seconds, meta.epoch.nanoseconds, compact(meta.step_s)),
                INK,
            ));
            let left = 104.;
            let right = f64::from(width) - 48.;
            let x = |t: f64| left + (right - left) * ((t - start) / (stop - start)).clamp(0., 1.);
            let lane = (f64::from(height) - 117.) / 3.;
            let bounds = if rates { RateSample::peaks(&self.rates).map(|peaks| peaks.map(|m| (-m, m))) } else { Sample::profile_bounds(&self.rows) }
                .ok_or(ReportError::InvalidChart("invalid AER samples"))?;
            let bottom = f64::from(height) - 60.;
            for i in 0..=4 {
                let minutes = start + (stop - start) * f64::from(i) / 4.;
                let label = compact(minutes);
                marks.push(Mark::Label((x(minutes) - label.len() as f64 * 4., bottom + 7.), label, INK));
            }
            marks.push(Mark::Label((16., bottom + 7.), "TAI MIN".into(), INK));
            marks.push(Mark::Label((16., bottom + 31.), format!("SHA256 {}", meta.context_sha256.to_ascii_uppercase()), INK));
            let labels = if rates { ["AZ DEG/S", "EL DEG/S", "RANGE KM/S"] } else { ["AZ DEG", "EL DEG", "RANGE KM"] };
            for (k, ((title, color), (lo, hi))) in labels.into_iter().zip([BLUE, GREEN, AMBER]).zip(bounds).enumerate() {
                let top = 57. + lane * k as f64;
                let base = top + lane - 15.;
                let missing = rates && k < 2 && self.rates.iter().all(|s| s.azimuth_rate_deg_s.is_none());
                marks.push(Mark::Label((16., top), if missing { "N/A".into() } else { compact(hi) }, INK));
                marks.push(Mark::Label((16., (top + base) * 0.5 - 5.), title.into(), color));
                if !missing && hi != lo {
                    marks.push(Mark::Label((16., base - 9.), compact(lo), INK));
                }
                for i in 0..=4 {
                    let t = left + (right - left) * f64::from(i) / 4.;
                    marks.push(Mark::Line((t, top), (t, base), GRID));
                }
                for y in [top, (top + base) * 0.5, base] {
                    marks.push(Mark::Line((left, y), (right, y), GRID));
                }
                let mut prior: Option<(usize, f64, Point)> = None;
                for (s, d) in self.rows.iter().zip(&self.rates) {
                    let value = match (rates, k) {
                        (true, 0) => d.azimuth_rate_deg_s,
                        (true, 1) => d.elevation_rate_deg_s,
                        (true, _) => Some(d.range_rate_km_s),
                        (false, 0) => s.azimuth_deg,
                        (false, 1) => Some(s.elevation_deg),
                        (false, _) => Some(s.range_km),
                    };
                    let Some(v) = value else {
                        prior = None;
                        continue;
                    };
                    let scale = if !rates {
                        (v - lo) / (hi - lo)
                    } else if hi == 0. {
                        0.5
                    } else {
                        0.5 + 0.5 * (v / hi)
                    };
                    let p = (x(s.minutes), base - (base - top) * scale.clamp(0., 1.));
                    if let Some((window, before, q)) = prior
                        && window == s.window
                        && (rates || k != 0 || (v - before).abs() <= 180.)
                    {
                        marks.push(Mark::Line(q, p, color));
                    }
                    marks.push(Mark::Dot(p, color));
                    prior = Some((s.window, v, p));
                }
            }
            render(marks, width, height, svg)
        })();
        function_result("report::aer::Table::chart_series", || {
            json!({
                "input":{"span_min":self.span,"time_scale":"TAI","axes":"geodetic_enu","rows":self.rows.len(),"width_px":width,"height_px":height,
                    "svg":svg,"zero_eop":meta.zero_eop,"from_id":meta.from_id,"to_id":meta.to_id,"rates":rates,"daily":daily.map(|d|format!("{d:?}"))},
                "output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}
