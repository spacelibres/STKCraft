//! UT1 interpolation adapter. The data owner validates source, dates,
//! polar motion and permission to use forecasts before requesting an interpolation.
use crate::{Epoch, TimeError, mission_lsk, provider};
use stkcraft_trace::{function_result, json};

pub use provider::EopSample as DailyUt1Sample;
pub const MAX_UT1_DAYS: usize = 32_768;

/// Daily UT1−UTC values in SI seconds at UTC midnight. This wrapper hides
/// the provider's raw MJD interpolator, which does not handle leap seconds.
#[derive(Debug)]
pub struct DailyUt1(provider::EopTable);

impl DailyUt1 {
    /// Keep the same coverage as the source. Sorting or bridging an internal
    /// gap would make a missing day appear to have observational support.
    pub fn new(samples: Vec<DailyUt1Sample>) -> Result<Self, TimeError> {
        let count = samples.len();
        let result = (|| {
            if count > MAX_UT1_DAYS || samples.windows(2).any(|w| matches!(w,[l,r] if r.mjd!=l.mjd+1.)) {
                return Err(TimeError::OutOfRange);
            }
            provider::EopTable::new(samples).map(Self).map_err(|_| TimeError::OutOfRange)
        })();
        function_result("time::DailyUt1::new", || {
            json!({
                "input":{"rows":count,"scale":"UTC","units":"MJD,s"},
                "output":{"coverage_mjd":result.as_ref().ok().map(|s|s.0.range())},"error":result.is_err()
            })
        });
        result
    }

    /// Use only between two approved daily samples. Exact knots (including
    /// the final midnight) are original observations read by the data owner.
    pub fn interpolate(&self, t: Epoch) -> Result<f64, TimeError> {
        let result = (|| provider::ut1_minus_utc(t.to_module()?, mission_lsk()?, &self.0).map_err(|_| TimeError::OutOfRange))();
        function_result("time::DailyUt1::interpolate", || {
            json!({
                "input":{"epoch_tai":t.parts().ok(),"coverage_mjd":self.0.range(),"policy":crate::POLICY_ID,"source":"stkcraft-time"},
                "output":{"ut1_minus_utc_s":result.as_ref().ok()},"error":result.is_err()
            })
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
