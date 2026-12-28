//! Bulletin A only. USNO https://maia.usno.navy.mil/ser7/readme.finals2000A
//! Daily linear model. No subdaily tides, LOD, dX/dY or Bulletin B substitution.

use super::*;
use sha2::{Digest, Sha256};

pub use stkcraft_time::MAX_FINALS_BYTES;
pub(super) const MAX_DAYS: usize = stkcraft_time::MAX_UT1_DAYS;

#[derive(Debug)]
pub(super) struct Day {
    pub(super) entry: EopEntry,
    epoch: Epoch,
    polar_predicted: bool,
    ut1_predicted: bool,
}

#[derive(Debug)]
pub struct Finals2000A {
    pub(super) days: Vec<Day>,
    ut1: stkcraft_time::DailyUt1,
    sha256: String,
    spans: Vec<EopSpan>,
}

/// Open interpolation intervals with the same combined support flags.
/// At a knot sample() alone determines its flags, including the last I before a P.
#[derive(Debug)]
pub struct EopSpan {
    pub start: Epoch,
    pub stop: Epoch,
    pub polar_predicted: bool,
    pub ut1_predicted: bool,
}

#[derive(Debug)]
pub struct EopSample {
    pub value: Eop,
    pub polar_predicted: bool,
    pub ut1_predicted: bool,
    pub lower_mjd: f64,
    pub upper_mjd: f64,
}

impl Finals2000A {
    /// Parse the exact file bytes, including line endings in the source digest.
    pub fn parse(bytes: &[u8]) -> Result<Self, FrameError> {
        use FrameError::InvalidEop as bad;
        let result = (|| {
            let ut1 = stkcraft_time::DailyUt1::from_finals2000a(bytes).map_err(|_| bad("invalid daily UT1 series"))?;
            let text = std::str::from_utf8(bytes).map_err(|_| bad("encoding"))?;
            let mut rows = text.lines();
            let mut days = Vec::with_capacity(ut1.rows().len());
            // The time adapter has verified source order and a populated prefix.
            // Decode only polar motion here, never a second UT1 series.
            for (epoch, sample) in ut1.rows() {
                let line = rows.next().ok_or(bad("missing polar row"))?;
                let get = |start, end| line.get(start..end).ok_or(bad("short row"));
                let polar = |start, end| {
                    let s = get(start, end)?.trim_start();
                    let (whole, fraction) = s.split_once('.').ok_or(bad("decimal"))?;
                    let whole = whole.strip_prefix('-').unwrap_or(whole);
                    if whole.is_empty() || fraction.len() != 6 || !whole.bytes().chain(fraction.bytes()).all(|c| c.is_ascii_digit()) {
                        return Err(bad("decimal width"));
                    }
                    parse_f64(s, "polar motion")
                };
                if get(17, 18)? != " " || get(36, 37)? != " " {
                    return Err(bad("misplaced polar fields"));
                }
                let polar_predicted = match get(16, 17)? {
                    "P" => true,
                    "I" => false,
                    _ => return Err(bad("invalid polar quality flag")),
                };
                let entry = EopEntry { mjd: sample.mjd, xp_arcsec: polar(18, 27)?, yp_arcsec: polar(37, 46)?, ut1_minus_utc_s: sample.ut1_minus_utc };
                validate_entry(&entry)?;
                days.push(Day { entry, epoch, polar_predicted, ut1_predicted: !sample.observed });
            }
            // Merge once on ingestion. Cursor changes must not rescan all daily rows.
            let mut spans: Vec<EopSpan> = Vec::new();
            for (a, b) in days.iter().zip(days.iter().skip(1)) {
                let polar_predicted = a.polar_predicted || b.polar_predicted;
                let ut1_predicted = a.ut1_predicted || b.ut1_predicted;
                if let Some(s) = spans.last_mut()
                    && s.polar_predicted == polar_predicted
                    && s.ut1_predicted == ut1_predicted
                {
                    s.stop = b.epoch;
                } else {
                    spans.push(EopSpan { start: a.epoch, stop: b.epoch, polar_predicted, ut1_predicted });
                }
            }
            Ok(Self { days, ut1, spans, sha256: format!("{:x}", Sha256::digest(bytes)) })
        })();
        stkcraft_trace::function_result("frames::Finals2000A::parse", || {
            json!({
                "input":{"bytes":bytes.len(),"product":"finals2000A Bulletin A"},
                "output":result.as_ref().ok().map(|t|json!({"rows":t.days.len(),"sha256":t.sha256})),"error":result.is_err()
            })
        });
        result
    }

    pub fn spans(&self) -> &[EopSpan] {
        stkcraft_trace::function_result("frames::Finals2000A::spans", || {
            json!({
                "input":{"sha256":self.sha256},"output":{"spans":self.spans.len(),"scale":"TAI"}
            })
        });
        &self.spans
    }

    pub fn sha256(&self) -> &str {
        stkcraft_trace::function_result("frames::Finals2000A::sha256", || json!({"input":{"rows":self.days.len()},"output":{"sha256":self.sha256}}));
        &self.sha256
    }

    /// First and last populated UTC midnight and number of knots.
    pub fn coverage(&self) -> Option<(Epoch, Epoch, usize)> {
        let span = self.days.first().zip(self.days.last()).map(|(a, b)| (a.epoch, b.epoch, self.days.len()));
        stkcraft_trace::function_result("frames::Finals2000A::coverage", || {
            json!({
                "input":{"sha256":self.sha256},"output":span.map(|(a,b,n)|json!({"first_tai":a.parts().ok(),"last_tai":b.parts().ok(),"rows":n}))
            })
        });
        span
    }

    /// Include both supporting knots of fractional endpoints and every
    /// intervening day, even when the access sampling grid skips a knot.
    pub fn prediction_flags(&self, start: Epoch, stop: Epoch) -> Result<(bool, bool), FrameError> {
        let result = (|| {
            if stop < start {
                return Err(FrameError::InvalidEop("reversed EOP interval"));
            }
            let a = self.sample(start, true)?;
            let b = self.sample(stop, true)?;
            let lo = self.days.partition_point(|d| d.epoch <= start);
            let hi = self.days.partition_point(|d| d.epoch < stop);
            let middle = self.days.get(lo..hi).unwrap_or_default();
            Ok((
                a.polar_predicted || b.polar_predicted || middle.iter().any(|d| d.polar_predicted),
                a.ut1_predicted || b.ut1_predicted || middle.iter().any(|d| d.ut1_predicted),
            ))
        })();
        stkcraft_trace::function_result("frames::Finals2000A::prediction_flags", || {
            json!({
               "input":{"sha256":self.sha256,"start_tai":start.parts().ok(),"stop_tai":stop.parts().ok()},
               "output":result.as_ref().ok().map(|(p,u)|json!({"polar_predicted":p,"ut1_predicted":u})),"error":result.is_err()
            })
        });
        result
    }

    /// Interpolate UT1−TAI over actual elapsed SI seconds, then restore the
    /// query's offset. The endpoint jump in UTC must not smear across the day.
    pub fn sample(&self, t: Epoch, allow_predicted: bool) -> Result<EopSample, FrameError> {
        let result = (|| {
            let outside = || FrameError::InvalidEop("outside finals2000A coverage");
            let denied = || FrameError::InvalidEop("predicted Bulletin A values require allowPredicted");
            let window = self.ut1.window(t, allow_predicted).map_err(|e| match e {
                stkcraft_time::TimeError::PredictedUt1 => denied(),
                _ => outside(),
            })?;
            let support = window.support();
            let a = self.days.get(support.lower).ok_or_else(outside)?;
            let b = self.days.get(support.upper).ok_or_else(outside)?;
            let polar_predicted = a.polar_predicted || b.polar_predicted;
            let ut1_predicted = support.predicted;
            if polar_predicted && !allow_predicted {
                return Err(denied());
            }
            let mut value = a.entry.to_eop("finals2000A-A", &self.sha256);
            if support.lower != support.upper {
                value.xp_arcsec += support.fraction * (b.entry.xp_arcsec - a.entry.xp_arcsec);
                value.yp_arcsec += support.fraction * (b.entry.yp_arcsec - a.entry.yp_arcsec);
                value.ut1_minus_utc_s = window.value().map_err(|_| FrameError::InvalidEop("UT1 interpolation unavailable"))?;
                value.validate()?;
            }
            Ok(EopSample { value, polar_predicted, ut1_predicted, lower_mjd: a.entry.mjd, upper_mjd: b.entry.mjd })
        })();
        stkcraft_trace::function_result("frames::Finals2000A::sample", || {
            json!({
                "input":{"epoch_tai":t.parts().ok(),"sha256":self.sha256,"allow_predicted":allow_predicted},
                "output":result.as_ref().ok().map(|s|json!({"ut1_minus_utc_s":s.value.ut1_minus_utc_s,"xp_arcsec":s.value.xp_arcsec,
                   "yp_arcsec":s.value.yp_arcsec,"polar_predicted":s.polar_predicted,"ut1_predicted":s.ut1_predicted})),
                "error":result.is_err()
            })
        });
        result
    }
}
