//! The host accepts consecutive UTC midnights in source order. STKCraft-time
//! owns the Bulletin A DUT1 decoder and leap-aware interpolation.
use crate::{Epoch, TimeError, julian, mission_lsk, provider};
use chrono::TimeZone;
use stkcraft_trace::{function_result, json};

pub use provider::EopSample as DailyUt1Sample;
pub use provider::bulletin::{MAX_DUT1_SECONDS, MAX_FINALS_BYTES, MAX_UT1_DAYS};
mod finals;

#[derive(Debug)]
pub struct DailyUt1 {
    values: provider::EopTable,
    midnights: Vec<Epoch>,
}

/// A validated query. Its read-only support can also drive polar motion.
/// The value is only evaluated after the caller checks the polar flags.
#[derive(Debug)]
pub struct Ut1Window<'a> {
    series: &'a DailyUt1,
    query: Epoch,
    support: Ut1Support,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ut1Support {
    pub lower: usize,
    pub upper: usize,
    pub fraction: f64,
    pub predicted: bool,
}

impl DailyUt1 {
    /// No sorting, deduplication or gap filling. An observed flag applies
    /// to a single midnight, never to the whole following UTC day.
    pub fn new(samples: Vec<DailyUt1Sample>) -> Result<Self, TimeError> {
        let count = samples.len();
        let result = (|| {
            if count > MAX_UT1_DAYS || samples.windows(2).any(|w| matches!(w, [l,r] if r.mjd <= l.mjd || r.mjd != l.mjd + 1.)) {
                return Err(TimeError::OutOfRange);
            }
            Self::from_table(provider::EopTable::new(samples).map_err(|_| TimeError::OutOfRange)?)
        })();
        function_result("time::DailyUt1::new", || {
            json!({
                "input":{"rows":count,"scale":"UTC","units":"MJD,s"},
                "output":{"coverage_mjd":result.as_ref().ok().map(|s|s.values.range())},"error":result.is_err()
            })
        });
        result
    }

    // EopTable guarantees finite, integral MJDs. Require actual UTC midnights
    // in the host policy before any floating-point day becomes an index.
    fn from_table(values: provider::EopTable) -> Result<Self, TimeError> {
        let count = values.len();
        let result = (|| {
            let mut midnights = Vec::with_capacity(count);
            for row in values.samples() {
                if row.ut1_minus_utc.abs() > MAX_DUT1_SECONDS {
                    return Err(TimeError::OutOfRange);
                }
                let jdn = (row.mjd as i64).checked_add(julian::MJD_ZERO_JDN).ok_or(TimeError::OutOfRange)?;
                let date = julian::calendar(jdn).ok_or(TimeError::OutOfRange)?;
                let midnight = date.and_hms_opt(0, 0, 0).ok_or(TimeError::OutOfRange)?;
                midnights.push(Epoch::from_utc(chrono::Utc.from_utc_datetime(&midnight))?);
            }
            Ok(Self { values, midnights })
        })();
        function_result("time::DailyUt1::from_table", || {
            json!({"input":{"rows":count,"policy":crate::POLICY_ID,"source":"stkcraft-time"},
                "output":{"coverage_mjd_utc":result.as_ref().ok().map(|s|s.values.range())},"error":result.is_err()})
        });
        result
    }

    /// Inspect source data with its observation flags. Use window for evaluation.
    pub fn rows(&self) -> impl ExactSizeIterator<Item = (Epoch, DailyUt1Sample)> + '_ {
        let rows = self.midnights.iter().copied().zip(self.values.samples().iter().copied());
        function_result(
            "time::DailyUt1::rows",
            || json!({"input":{"coverage_mjd_utc":self.values.range()},"output":{"rows":rows.len()},"error":false}),
        );
        rows
    }

    /// Exact midnights need only that row, including the last or only observation.
    /// Between rows, both endpoints must be observed unless explicitly allowed.
    pub fn window(&self, t: Epoch, allow_predicted: bool) -> Result<Ut1Window<'_>, TimeError> {
        let result = (|| {
            let (lower, upper, fraction) = match self.midnights.binary_search(&t) {
                Ok(i) => (i, i, 0.0),
                Err(i) => {
                    let k = i.checked_sub(1).ok_or(TimeError::OutOfRange)?;
                    let a = self.midnights.get(k).ok_or(TimeError::OutOfRange)?;
                    let b = self.midnights.get(i).ok_or(TimeError::OutOfRange)?;
                    // Consecutive UTC days fit exactly in binary64 integer nanoseconds.
                    let elapsed = t.duration_since(*a)?.as_nanoseconds();
                    let span = b.duration_since(*a)?.as_nanoseconds();
                    (k, i, elapsed as f64 / span as f64)
                }
            };
            let row = |i: usize| self.values.samples().get(i).ok_or(TimeError::OutOfRange);
            let predicted = !row(lower)?.observed || !row(upper)?.observed;
            if predicted && !allow_predicted {
                return Err(TimeError::PredictedUt1);
            }
            Ok(Ut1Window { series: self, query: t, support: Ut1Support { lower, upper, fraction, predicted } })
        })();
        function_result("time::DailyUt1::window", || {
            json!({"input":{"epoch_tai":t.parts().ok(),"coverage_mjd_utc":self.values.range(),"allow_predicted":allow_predicted},
                "output":result.as_ref().ok().map(|w|json!({"lower":w.support.lower,"upper":w.support.upper,
                    "fraction":w.support.fraction,"predicted":w.support.predicted})),
                "error":result.is_err(),"denied":matches!(result,Err(TimeError::PredictedUt1))})
        });
        result
    }

    /// Observations only. Retain the original half-open interpolation domain.
    /// For an exact final knot or an explicitly authorized forecast use window.
    pub fn interpolate(&self, t: Epoch) -> Result<f64, TimeError> {
        let result = (|| {
            if self.midnights.last() == Some(&t) {
                return Err(TimeError::OutOfRange);
            }
            self.window(t, false)?.value()
        })();
        function_result("time::DailyUt1::interpolate", || {
            json!({"input":{"epoch_tai":t.parts().ok(),"coverage_mjd":self.values.range(),"policy":crate::POLICY_ID,"source":"stkcraft-time"},
                "output":{"ut1_minus_utc_s":result.as_ref().ok()},"error":result.is_err()})
        });
        result
    }
}

impl Ut1Window<'_> {
    pub fn support(&self) -> Ut1Support {
        let s = self.support;
        function_result("time::Ut1Window::support", || {
            json!({"input":{"epoch_tai":self.query.parts().ok()},"output":{"lower":s.lower,"upper":s.upper,
                "fraction":s.fraction,"predicted":s.predicted},"error":false})
        });
        s
    }

    /// Exact knots preserve the source value. Interior interpolation is always
    /// delegated to the leap-aware time provider, never the raw MJD interpolator.
    pub fn value(&self) -> Result<f64, TimeError> {
        let s = self.support;
        let result = (|| {
            if s.lower == s.upper {
                return self.series.values.samples().get(s.lower).map(|r| r.ut1_minus_utc).ok_or(TimeError::OutOfRange);
            }
            let offset = provider::ut1_minus_utc(self.query.to_module()?, mission_lsk()?, &self.series.values).map_err(|_| TimeError::OutOfRange)?;
            // Translating the next DUT1 by a leap can move even bounded inputs
            // outside the host limit. Apply the same guard as the frame consumer.
            if offset.abs() <= MAX_DUT1_SECONDS { Ok(offset) } else { Err(TimeError::OutOfRange) }
        })();
        function_result("time::Ut1Window::value", || {
            json!({"input":{"epoch_tai":self.query.parts().ok(),"policy":crate::POLICY_ID,"source":"stkcraft-time",
                    "interpolated":s.lower!=s.upper,"predicted":s.predicted},
                "output":{"ut1_minus_utc_s":result.as_ref().ok()},"error":result.is_err()})
        });
        result
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::TimeSpan;

    #[test]
    fn daily_ut1_does_not_apply_forecasts_by_default() {
        // Synthetic quality flags exercise policy only.
        let a = DailyUt1Sample { mjd: 57_753., ut1_minus_utc: 0., observed: true };
        let b = DailyUt1Sample { mjd: 57_754., ut1_minus_utc: 0., observed: false };
        let t = Epoch::from_iso_utc("2016-12-31T00:00:00Z").unwrap();
        let day = DailyUt1::new(vec![a, b]).unwrap();
        assert_eq!(day.interpolate(t).unwrap(), a.ut1_minus_utc);
        assert!(day.interpolate(t.checked_add(TimeSpan::from_nanoseconds(1)).unwrap()).is_err());
        assert!(day.interpolate(Epoch::from_iso_utc("2016-12-31T23:59:60Z").unwrap()).is_err());
    }

    #[test]
    fn daily_ut1_checks_interpolated_offsets_and_the_last_knot() {
        // Deliberately extreme guard inputs, not physical measurements.
        let a = DailyUt1Sample { mjd: 57_753., ut1_minus_utc: -MAX_DUT1_SECONDS, observed: true };
        let b = DailyUt1Sample { mjd: 57_754., observed: false, ..a };
        let end = Epoch::from_iso_utc("2017-01-01T00:00:00Z").unwrap();
        let before = end.checked_sub(TimeSpan::from_nanoseconds(1)).unwrap();
        let series = DailyUt1::new(vec![a, b]).unwrap();
        assert!(matches!(series.window(before, false), Err(TimeError::PredictedUt1)));
        assert!(series.window(before, true).unwrap().value().is_err());
        assert!(series.window(end, false).is_err());
        let last = series.window(end, true).unwrap();
        assert_eq!(last.support(), Ut1Support { lower: 1, upper: 1, fraction: 0., predicted: true });
        assert_eq!(last.value().unwrap().to_bits(), b.ut1_minus_utc.to_bits());
        assert!(series.window(end.checked_add(TimeSpan::from_nanoseconds(1)).unwrap(), true).is_err());
        let one = DailyUt1::new(vec![DailyUt1Sample { observed: true, ..b }]).unwrap();
        assert_eq!(one.window(end, false).unwrap().value().unwrap(), b.ut1_minus_utc);
        assert!(one.window(before, true).is_err());
    }

    #[test]
    fn daily_ut1_rejects_an_unrepresentable_day_even_if_adding_one_is_a_noop() {
        let a = DailyUt1Sample { mjd: 9_007_199_254_740_992., ut1_minus_utc: 0., observed: true };
        assert!(DailyUt1::new(vec![a, a]).is_err());
        assert!(DailyUt1::new(vec![a]).is_err());
    }

    #[test]
    fn observed_bulletin_a_step_does_not_smear_across_the_leap_day() {
        // IERS finals2000A Bulletin A, DUT1 column. Digest and full-file
        // verification are in crates/frames/tests/finals.rs.
        let left = DailyUt1Sample { mjd: 57753., ut1_minus_utc: -0.4077601, observed: true };
        let right = DailyUt1Sample { mjd: 57754., ut1_minus_utc: 0.5912821, observed: true };
        let series = DailyUt1::new(vec![left, right]).unwrap();
        let end = Epoch::from_iso_utc("2017-01-01T00:00:00Z").unwrap();
        let leap = end.checked_sub(TimeSpan::from_nanoseconds(500_000_000)).unwrap();
        let expected = ((left.ut1_minus_utc - 36.) * 0.5 + (right.ut1_minus_utc - 37.) * 86400.5) / 86401.;
        assert!((series.interpolate(leap).unwrap() - 36. - expected).abs() < 2e-14);
        assert!(series.interpolate(end).is_err());
        assert!(series.interpolate(Epoch::from_tai_nanoseconds(i128::MAX)).is_err());
        assert!(DailyUt1::new(vec![left]).unwrap().interpolate(leap).is_err());
        assert!(DailyUt1::new(vec![right, left]).is_err());
        assert!(DailyUt1::new(vec![left, DailyUt1Sample { mjd: 57755., ..right }]).is_err());
        assert!(DailyUt1::new(vec![DailyUt1Sample { ut1_minus_utc: f64::NAN, ..left }]).is_err());
        assert!(DailyUt1::new(Vec::new()).is_err());
    }
}
