//! One time axis for native interval tracks and the map. Fractions are for
//! display only. A selected bar always resolves to its original window index.
use stkcraft_scenario::Scenario;

#[derive(Debug, PartialEq)]
pub struct TimelineBar {
    pub index: usize,
    pub left: f64,
    pub right: f64,
}

pub struct Timeline {
    pub range: (f64, f64),
    pub cursor: Option<f64>,
    pub bars: Vec<TimelineBar>,
}

impl Timeline {
    /// Project sorted windows onto the full scenario span. Do not turn a
    /// missing or malformed range into an apparently valid empty track.
    pub fn project(scene: &Scenario, minutes: f64, windows: &[(f64, f64)]) -> Option<Self> {
        let result = (|| {
            let (start, stop) = scene.analysis_minutes().ok()?;
            let span = stop - start;
            // The solver admits at most 10,000 intervals. Bound public overlay inputs too.
            if !span.is_finite() || span <= 0.0 || windows.len() > 10_000 {
                return None;
            }
            let fraction = |m: f64| (m - start) / span;
            let cursor = (start..=stop).contains(&minutes).then(|| fraction(minutes));
            let mut previous = None;
            let mut bars = Vec::with_capacity(windows.len());
            for (index, &(left, right)) in windows.iter().enumerate() {
                if !left.is_finite() || !right.is_finite() || left >= right || previous.is_some_and(|p| p > left) {
                    return None;
                }
                previous = Some(right);
                if left < stop && right > start {
                    bars.push(TimelineBar { index, left: fraction(left.max(start)), right: fraction(right.min(stop)) });
                }
            }
            Some(Self { range: (start, stop), cursor, bars })
        })();
        stkcraft_trace::function_result("render::Timeline::project", || {
            stkcraft_trace::json!({
                "input":{"minutes":minutes,"time_scale":"TAI","windows":windows.len()},
                "output":result.as_ref().map(|axis|stkcraft_trace::json!({"range_minutes":axis.range,"cursor":axis.cursor,"bars":axis.bars.len()})),
                "error":result.is_none().then_some("invalid_span_or_windows")
            })
        });
        result
    }

    /// The endpoints are returned directly so cancellation cannot change
    /// the last instant for short ranges far from the epoch.
    pub fn minute_at(&self, fraction: f64) -> Option<f64> {
        let (start, stop) = self.range;
        let result = ((0.0..=1.0).contains(&fraction) && (stop - start).is_finite() && start < stop)
            .then(|| if fraction == 1.0 { stop } else { (start + fraction * (stop - start)).clamp(start, stop) });
        stkcraft_trace::function_result("render::Timeline::minute_at", || {
            stkcraft_trace::json!({
                "input":{"range_minutes":self.range,"fraction":fraction,"time_scale":"TAI"},
                "output":{"minutes":result},"error":result.is_none().then_some("out_of_range")
            })
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_retains_indices_and_subpixel_intervals_do_not_gain_duration() {
        let mut scene = Scenario::sample();
        scene.start = scene.time_at(-0.125).unwrap();
        scene.stop = scene.time_at(0.125).unwrap();
        let windows = [(-1.0, -0.5), (-0.25, -0.0625), (0.0, 1.0e-7), (0.0625, 1.0), (2.0, 3.0)];
        let axis = Timeline::project(&scene, 0.0, &windows).unwrap();
        assert_eq!(axis.cursor, Some(0.5));
        assert_eq!(axis.bars.len(), 3);
        assert_eq!(axis.bars[0], TimelineBar { index: 1, left: 0.0, right: 0.25 });
        assert_eq!(axis.bars[2], TimelineBar { index: 3, left: 0.75, right: 1.0 });
        assert!((axis.minute_at(axis.bars[1].right).unwrap() - 1.0e-7).abs() < 1e-16);
        assert_eq!(axis.minute_at(0.0), Some(-0.125));
        assert_eq!(axis.minute_at(0.5), Some(0.0));
        assert_eq!(axis.minute_at(1.0), Some(0.125));
        for f in [f64::NAN, -0.5, 1.5] {
            assert!(axis.minute_at(f).is_none());
        }
        assert_eq!(Timeline::project(&scene, 0.5, &[]).unwrap().cursor, None);
    }

    #[test]
    fn invalid_timeline_data_never_appears_as_a_successfully_empty_track() {
        let mut scene = Scenario::sample();
        for windows in [vec![(0.0, f64::NAN)], vec![(1.0, 1.0)], vec![(0.0, 5.0), (4.0, 7.0)], vec![(0.0, 1.0); 10_001]] {
            assert!(Timeline::project(&scene, 0.0, &windows).is_none());
        }
        scene.stop = scene.start;
        assert!(Timeline::project(&scene, 0.0, &[]).is_none());
    }
}
