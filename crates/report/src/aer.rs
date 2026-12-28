//! Simultaneous local horizontal geometry on the access worker's TAI span.
//! Source metadata, units and rendering formats are attached at the command boundary.
use super::*;
use stkcraft_access::AccessRequest;
use stkcraft_trace::{function_result, json};
mod plot;
mod summary;
pub use plot::{ChartContext, DailyQuality, Series};
pub use summary::{PassSummary, SummaryTable, summarize};

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sample {
    pub window: usize,
    pub minutes: f64,
    pub azimuth_deg: Option<f64>,
    pub elevation_deg: f64,
    pub range_km: f64,
}

impl Sample {
    /// Keep one scale across pan and zoom. Boundary midpoints may be
    /// slightly below a mask. Do not clamp those readings to zero.
    pub fn profile_bounds(rows: &[Self]) -> Option<[(f64, f64); 3]> {
        let bounds = (|| {
            if !(1..=MAX_REPORT_ROWS).contains(&rows.len()) {
                return None;
            }
            let (mut low, mut high, mut range) = (0_f64, 0_f64, 0_f64);
            for row in rows {
                if !(-90.0..=90.0).contains(&row.elevation_deg)
                    || !(row.range_km > 0. && row.range_km.is_finite())
                    || row.azimuth_deg.is_some_and(|v| !(0.0..360.).contains(&v))
                    || !row.minutes.is_finite()
                {
                    return None;
                }
                low = low.min(row.elevation_deg);
                high = high.max(row.elevation_deg);
                range = range.max(row.range_km);
            }
            Some([(0., 360.), (low.floor(), high.ceil().max(1.)), (0., range.ceil())])
        })();
        function_result("report::aer::Sample::profile_bounds", || {
            json!({
                "input":{"rows":rows.len(),"axes":"geodetic_enu"},"output":{"az_el_deg_range_km":bounds},"error":bounds.is_none()
            })
        });
        bounds
    }
}

/// Geometric rates per TAI second, sampled on the same exact window grid as AER.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RateSample {
    pub window: usize,
    pub minutes: f64,
    pub azimuth_rate_deg_s: Option<f64>,
    pub elevation_rate_deg_s: Option<f64>,
    pub range_rate_km_s: f64,
}

impl RateSample {
    /// Independent symmetric scales for the three signed series. An all-zero
    /// series stays on the center line. Undefined angular samples leave gaps.
    pub fn peaks(rows: &[Self]) -> Option<[f64; 3]> {
        let result = (|| {
            if !(1..=MAX_REPORT_ROWS).contains(&rows.len()) {
                return None;
            }
            let mut high = [0.0_f64; 3];
            let mut previous = None;
            for row in rows {
                if row.window == 0
                    || !row.minutes.is_finite()
                    || row.azimuth_rate_deg_s.is_some() != row.elevation_rate_deg_s.is_some()
                    || previous.is_some_and(|(w, t)| row.window < w || row.minutes <= t)
                {
                    return None;
                }
                previous = Some((row.window, row.minutes));
                for (peak, v) in high.iter_mut().zip([row.azimuth_rate_deg_s, row.elevation_rate_deg_s, Some(row.range_rate_km_s)]) {
                    if let Some(v) = v {
                        if !v.is_finite() {
                            return None;
                        }
                        *peak = peak.max(v.abs());
                    }
                }
            }
            Some(high)
        })();
        function_result("report::aer::RateSample::peaks", || {
            json!({"input":{"rows":rows.len(),"axes":"geodetic_enu","time_scale":"TAI"},
          "output":{"az_el_deg_s_range_km_s":result},"error":result.is_none()})
        });
        result
    }
}

#[derive(Debug)]
pub struct Table {
    rows: Vec<Sample>,
    rates: Vec<RateSample>,
    span: (f64, f64),
}

impl Table {
    pub fn rate_rows(&self) -> &[RateSample] {
        function_result("report::aer::Table::rate_rows", || {
            json!({"input":{"time_scale":"TAI","span_min":self.span,"axes":"geodetic_enu"},
          "output":{"count":self.rates.len(),"units":["deg/s","deg/s","km/s"]}})
        });
        &self.rates
    }

    pub fn rows(&self) -> &[Sample] {
        function_result("report::aer::Table::rows", || json!({"input":{"time_scale":"TAI","span_min":self.span},"output":{"count":self.rows.len()}}));
        &self.rows
    }
}

/// Build the whole grid before requesting any state. Keep the worker's exact
/// edge if a regular sample would round to that same nanosecond.
fn grid(scene: &Scenario, request: &AccessRequest, windows: &[AccessWindow], step: f64) -> Result<Vec<(usize, f64)>, ReportError> {
    let mut midpoints = 0;
    let result = (|| {
        if !(step.is_finite()
            && step >= 1e-9
            && request.start_minutes.is_finite()
            && request.stop_minutes.is_finite()
            && request.start_minutes < request.stop_minutes)
        {
            return Err(ReportError::InvalidRequest("invalid AER span or sampleSeconds (minimum 1 ns)"));
        }
        if windows.len() > MAX_REPORT_ROWS / 3 {
            return Err(ReportError::TooManyRows);
        }
        let instant = |m: f64| scene.time_at(m).map_err(|_| ReportError::InvalidRequest("invalid AER sample epoch"));
        let mut grid = Vec::new();
        let mut last = request.start_minutes;
        for (i, w) in windows.iter().enumerate() {
            let (a, b) = (w.start_minutes, w.stop_minutes);
            if !(last <= a && a < b && b <= request.stop_minutes) {
                return Err(ReportError::InvalidRequest("invalid AER access windows"));
            }
            let mut prior = instant(a)?;
            let end = instant(b)?;
            if prior >= end {
                return Err(ReportError::InvalidRequest("AER window below TAI resolution"));
            }
            let first = grid.len();
            if first + 3 > MAX_REPORT_ROWS {
                return Err(ReportError::TooManyRows);
            }
            grid.push((i + 1, a));
            for n in 1..=MAX_REPORT_ROWS {
                let t = a + n as f64 * (step / 60.0);
                if t >= b {
                    break;
                }
                let tai = instant(t)?;
                if tai >= end {
                    break;
                }
                if tai <= prior {
                    return Err(ReportError::InvalidRequest("sampleSeconds below representable TAI spacing"));
                }
                if grid.len() + 2 > MAX_REPORT_ROWS {
                    return Err(ReportError::TooManyRows);
                }
                grid.push((i + 1, t));
                prior = tai;
            }
            // A short pass needs an interior state even if the regular
            // grid would sample only the two crossing estimates.
            if grid.len() == first + 1 {
                let mid = a.midpoint(b);
                let tai = instant(mid)?;
                if !(prior < tai && tai < end) {
                    return Err(ReportError::InvalidRequest("no distinct TAI midpoint for short AER window"));
                }
                grid.push((i + 1, mid));
                midpoints += 1;
            }
            grid.push((i + 1, b));
            last = b;
        }
        Ok(grid)
    })();
    function_result("report::aer::grid", || {
        json!({
            "input":{"span_min":[request.start_minutes,request.stop_minutes],"time_scale":"TAI","sample_s":step,"windows":windows.len()},
            "output":{"rows":result.as_ref().ok().map(Vec::len),"inserted_midpoints":midpoints},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

struct Site<'a> {
    observer: ObjectRef<'a>,
    target: ObjectRef<'a>,
    lat: f64,
    lon: f64,
}

impl<'a> Site<'a> {
    fn resolve(scene: &'a Scenario, request: &AccessRequest) -> Result<Self, ReportError> {
        let from = scene.object(&request.from);
        let to = scene.object(&request.to);
        let result = (|| {
            let observer = from.ok_or_else(|| ReportError::UnknownTarget(request.from.clone()))?;
            let target = to.ok_or_else(|| ReportError::UnknownTarget(request.to.clone()))?;
            let site = match observer {
                ObjectRef::Sensor(s) => scene.bound_sensor_links(s).map_err(|_| ReportError::InvalidRequest("invalid AER sensor mount"))?.parent,
                other => other,
            };
            let (lat, lon) = match site {
                ObjectRef::Facility(f) if f.body == BodyId::Earth => (f.lat_deg.to_radians(), f.lon_deg.to_radians()),
                ObjectRef::Target(t) if t.body == BodyId::Earth => (t.lat_deg.to_radians(), t.lon_deg.to_radians()),
                _ => return Err(ReportError::InvalidRequest("AER requires an Earth facility, ground target or its sensor as from")),
            };
            if !lat.is_finite() || !lon.is_finite() || lat.abs() > std::f64::consts::FRAC_PI_2 {
                return Err(ReportError::InvalidRequest("invalid geodetic site"));
            }

            Ok(Self { observer, target, lat, lon })
        })();
        function_result("report::aer::Site::resolve", || {
            json!({
                "input":{"from_id":from.map(ObjectRef::id),"to_id":to.map(ObjectRef::id),"frame":"geodetic_enu"},
                "output":result.as_ref().ok().map(|s|[s.lat,s.lon]),"units":"rad","error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    fn at(&self, scene: &Scenario, resolver: &StateResolver<'_>, window: usize, minutes: f64) -> Result<(Sample, RateSample), ReportError> {
        let result = (|| {
            let state = |name: &str| {
                resolve_for_body(scene, resolver, name, Frame::Ecef, minutes, BodyId::Earth).map_err(|source| ReportError::InteriorDependency {
                    minutes,
                    source: Box::new(ReportError::State { target: name.to_string(), source }),
                })
            };
            let target = state(self.target.name())?;
            let observer = state(self.observer.name())?;
            let enu = stkcraft_frames::ecef_to_enu(target.position - observer.position, self.lat, self.lon);
            // The ENU basis of a fixed site is stationary in ECEF. The ECEF
            // velocities already account for the rotation of the Earth.
            let velocity = stkcraft_frames::ecef_to_enu(target.velocity - observer.velocity, self.lat, self.lon);
            let (az_rate, el_rate, range_rate_km_s) =
                stkcraft_mathlib::formulas::access::local_aer_rates([enu.x, enu.y, enu.z], [velocity.x, velocity.y, velocity.z])
                    .ok_or(ReportError::InvalidRequest("invalid AER relative state"))?;
            let azimuth_rate_deg_s = az_rate.map(f64::to_degrees);
            let elevation_rate_deg_s = el_rate.map(f64::to_degrees);
            if azimuth_rate_deg_s.is_some_and(|v| !v.is_finite()) || elevation_rate_deg_s.is_some_and(|v| !v.is_finite()) {
                return Err(ReportError::InvalidRequest("nonfinite AER angular rate"));
            }
            let rates = RateSample { window, minutes, azimuth_rate_deg_s, elevation_rate_deg_s, range_rate_km_s };
            let (az, el, range_km) =
                stkcraft_mathlib::formulas::access::local_aer([enu.x, enu.y, enu.z]).ok_or(ReportError::InvalidRequest("undefined AER sightline"))?;
            Ok((
                Sample { window, minutes, azimuth_deg: az.map(|r| r.to_degrees().rem_euclid(360.0)), elevation_deg: el.to_degrees(), range_km },
                rates,
            ))
        })();
        function_result("report::aer::Site::at", || {
            json!({
                "input":{"from_id":self.observer.id(),"to_id":self.target.id(),"minutes":minutes,"time_scale":"TAI","axes":"geodetic_enu","window":window},
                "output":result.as_ref().ok(),"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

pub fn sample(
    scene: &Scenario,
    request: &AccessRequest,
    windows: &[AccessWindow],
    step_s: f64,
    resolver: &StateResolver<'_>,
) -> Result<Table, ReportError> {
    let from = scene.object(&request.from);
    let to = scene.object(&request.to);
    let mut at = None;
    let result = (|| {
        let site = Site::resolve(scene, request)?;
        let times = grid(scene, request, windows, step_s)?;
        let mut rows = Vec::with_capacity(times.len());
        let mut rates = Vec::with_capacity(times.len());
        for (window, minutes) in times {
            at = Some(minutes);
            let (row, rate) = site.at(scene, resolver, window, minutes)?;
            rows.push(row);
            rates.push(rate);
        }
        Ok(Table { rows, rates, span: (request.start_minutes, request.stop_minutes) })
    })();
    function_result("report::aer::sample", || {
        json!({
            "input":{"from_id":from.map(ObjectRef::id),"to_id":to.map(ObjectRef::id),"time_scale":"TAI","frame":"ecef","axes":"geodetic_enu","sample_s":step_s,"windows":windows.len()},
            "output":result.as_ref().ok().map(|t|json!({"rows":t.rows.len(),"units":["min","deg","deg","km","deg/s","km/s"],"rate_rows":t.rates.len()})),
            "last_min":at,"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_axes_keep_signed_extrema_and_missing_angular_pairs() {
        let mut r = RateSample { window: 1, minutes: -1., azimuth_rate_deg_s: None, elevation_rate_deg_s: None, range_rate_km_s: -1. };
        assert_eq!(RateSample::peaks(&[r]), Some([0., 0., 1.]));
        assert!(RateSample::peaks(&[r, r]).is_none());
        r.azimuth_rate_deg_s = Some(-0.02);
        assert!(RateSample::peaks(&[r]).is_none());
        r.elevation_rate_deg_s = Some(0.03);
        assert_eq!(RateSample::peaks(&[r]), Some([0.02, 0.03, 1.]));
        r.range_rate_km_s = f64::INFINITY;
        assert!(RateSample::peaks(&[r]).is_none());
        assert!(RateSample::peaks(&[]).is_none());
    }

    #[test]
    fn profile_limits_keep_small_negative_boundary_values() {
        let mut row = Sample { window: 1, minutes: 0., azimuth_deg: None, elevation_deg: -0.001, range_km: 4.2 };
        assert_eq!(Sample::profile_bounds(&[row]), Some([(0., 360.), (-1., 1.), (0., 5.)]));
        row.range_km = f64::NAN;
        assert!(Sample::profile_bounds(&[row]).is_none());
        assert!(Sample::profile_bounds(&[]).is_none());
    }

    #[test]
    fn exact_grid_restarts_per_window_and_rejects_invalid_or_excess_samples() {
        let scene = Scenario::empty("grid");
        let req = AccessRequest {
            from: "A".into(),
            to: "B".into(),
            start_minutes: -2.,
            stop_minutes: 5.,
            step_s: 5.,
            tolerance_s: 0.1,
            constraints: vec![],
        };
        let w = |a, b| AccessWindow { start_minutes: a, stop_minutes: b };
        let windows = [w(-1., 0.), w(0.25, 0.3), w(2., 3.1)];
        assert_eq!(
            grid(&scene, &req, &windows, 30.).unwrap(),
            [(1, -1.), (1, -0.5), (1, 0.), (2, 0.25), (2, 0.275), (2, 0.3), (3, 2.), (3, 2.5), (3, 3.), (3, 3.1)]
        );
        assert_eq!(grid(&scene, &req, &[w(0., 1.)], 60.).unwrap(), [(1, 0.), (1, 0.5), (1, 1.)]);
        assert!(grid(&scene, &req, &[w(0., 1e-9 / 60.)], 60.).is_err());
        assert!(grid(&scene, &req, &[], 60.).unwrap().is_empty());
        assert!(matches!(grid(&scene, &req, &windows, 0.001), Err(ReportError::TooManyRows)));
        for bad in [w(f64::NAN, 2.), w(1., 1.), w(1., 1. + 1e-13), w(-3., 1.), w(4., 6.)] {
            assert!(grid(&scene, &req, &[bad], 30.).is_err());
        }
        assert!(grid(&scene, &req, &[w(0., 2.), w(1., 3.)], 1.).is_err());
    }
}
