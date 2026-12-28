//! Bulletin A only. USNO https://maia.usno.navy.mil/ser7/readme.finals2000A
//! Daily linear model. No subdaily tides, LOD, dX/dY or Bulletin B substitution.

use super::*;
use sha2::{Digest, Sha256};

pub const MAX_FINALS_BYTES: usize = 8 * 1024 * 1024;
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
            if bytes.len() > MAX_FINALS_BYTES || !bytes.is_ascii() {
                return Err(bad("expected bounded ASCII finals2000A"));
            }
            let text = std::str::from_utf8(bytes).map_err(|_| bad("encoding"))?;
            let mut days = Vec::new();
            let mut last = None;
            let mut tail = false;
            for (index, line) in text.lines().enumerate() {
                if index >= MAX_DAYS || line.len() > 256 || line.bytes().any(|b| b.is_ascii_control()) {
                    return Err(bad("invalid line or row limit"));
                }
                let get = |start, end| line.get(start..end).ok_or(bad("short row"));
                let decimal = |start, end, digits| {
                    let s = get(start, end)?.trim_start();
                    let (whole, fraction) = s.split_once('.').ok_or(bad("decimal"))?;
                    let whole = whole.strip_prefix('-').unwrap_or(whole);
                    if whole.is_empty() || fraction.len() != digits || !whole.bytes().chain(fraction.bytes()).all(|c| c.is_ascii_digit()) {
                        return Err(bad("decimal width"));
                    }
                    parse_f64(s, "decimal")
                };
                let mjd = decimal(7, 15, 2)?;
                let date = |start, end| {
                    let field = get(start, end)?.trim_start();
                    if !field.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(bad("date digits"));
                    }
                    parse_int(field, "date")
                };
                let year = date(0, 2)? + if mjd < 51_544.0 { 1900 } else { 2000 };
                let month = date(2, 4)?;
                let day = date(4, 6)?;
                if get(6, 7)? != " " || date_to_mjd(year, month, day)? != mjd || last.is_some_and(|prev: f64| mjd != prev + 1.0) {
                    return Err(bad("expected consecutive UTC dates with matching MJD"));
                }
                last = Some(mjd);
                if line.get(15..).is_some_and(|rest| rest.trim().is_empty()) {
                    // Product dates may extend past published values. Never count them as coverage.
                    tail = true;
                    continue;
                }
                if tail || get(15, 16)? != " " || get(17, 18)? != " " || get(36, 37)? != " " || get(55, 57)? != "  " {
                    return Err(bad("interior gap or misplaced fields"));
                }
                let predicted = |s: &str| match s {
                    "P" => Ok(true),
                    "I" => Ok(false),
                    _ => Err(bad("invalid quality flag")),
                };
                let xp_arcsec = decimal(18, 27, 6)?;
                let yp_arcsec = decimal(37, 46, 6)?;
                let ut1_minus_utc_s = decimal(58, 68, 7)?;
                validate_entry(mjd, year, month, day, xp_arcsec, yp_arcsec, ut1_minus_utc_s)?;
                let dt =
                    utc_date(year, month.try_into().map_err(|_| bad("month"))?, day.try_into().map_err(|_| bad("day"))?).map_err(|_| bad("date"))?;
                days.push(Day {
                    entry: EopEntry { mjd, xp_arcsec, yp_arcsec, ut1_minus_utc_s },
                    epoch: Epoch::from_utc(dt).map_err(|_| bad("UTC epoch"))?,
                    polar_predicted: predicted(get(16, 17)?)?,
                    ut1_predicted: predicted(get(57, 58)?)?,
                });
            }
            if days.is_empty() {
                return Err(bad("no populated days"));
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
            let ut1 = stkcraft_time::DailyUt1::new(
                days.iter()
                    .map(|day| stkcraft_time::DailyUt1Sample {
                        mjd: day.entry.mjd,
                        ut1_minus_utc: day.entry.ut1_minus_utc_s,
                        observed: !day.ut1_predicted,
                    })
                    .collect(),
            )
            .map_err(|_| bad("invalid daily UT1 series"))?;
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
            let outside = FrameError::InvalidEop("outside finals2000A coverage");
            let (a, b) = match self.days.binary_search_by_key(&t, |d| d.epoch) {
                Ok(i) => {
                    let d = self.days.get(i).ok_or(outside)?;
                    (d, d)
                }
                Err(i) => i.checked_sub(1).and_then(|k| self.days.get(k)).zip(self.days.get(i)).ok_or(outside)?,
            };
            let polar_predicted = a.polar_predicted || b.polar_predicted;
            let ut1_predicted = a.ut1_predicted || b.ut1_predicted;
            if !allow_predicted && (polar_predicted || ut1_predicted) {
                return Err(FrameError::InvalidEop("predicted Bulletin A values require allowPredicted"));
            }
            let mut value = a.entry.to_eop("finals2000A-A", &self.sha256);
            if t != a.epoch {
                let elapsed = |at: Epoch| at.duration_since(a.epoch).map(|d| d.as_nanoseconds() as f64).map_err(|_| FrameError::TimeOutOfRange);
                let f = elapsed(t)? / elapsed(b.epoch)?;
                value.xp_arcsec += f * (b.entry.xp_arcsec - a.entry.xp_arcsec);
                value.yp_arcsec += f * (b.entry.yp_arcsec - a.entry.yp_arcsec);
                // Only interpolate inside a supported interval. An exact knot
                // (including the final observation) needs no following day.
                value.ut1_minus_utc_s = self.ut1.interpolate(t).map_err(|_| FrameError::InvalidEop("UT1 interpolation unavailable"))?;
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
