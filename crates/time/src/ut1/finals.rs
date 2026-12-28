//! Bounded Bulletin A admission before the provider can sort or deduplicate.
//! USNO layout https://maia.usno.navy.mil/ser7/readme.finals2000A
use super::*;
use chrono::NaiveDate;

impl DailyUt1 {
    /// Read the UT1 series only. For combined polar motion and UT1 use
    /// stkcraft_frames::Finals2000A, which also validates the polar fields.
    pub fn from_finals2000a(bytes: &[u8]) -> Result<Self, TimeError> {
        let bad = || TimeError::OutOfRange;
        let result = (|| {
            if bytes.len() > MAX_FINALS_BYTES || !bytes.is_ascii() {
                return Err(bad());
            }
            let text = std::str::from_utf8(bytes).map_err(|_| bad())?;
            let mut last = None;
            let mut populated = 0;
            let mut end = 0;
            let mut consumed = 0;
            for (i, raw) in text.split_inclusive('\n').enumerate() {
                let line = raw.strip_suffix("\r\n").or_else(|| raw.strip_suffix('\n')).unwrap_or(raw);
                if i >= MAX_UT1_DAYS || line.len() > 256 || line.bytes().any(|b| b.is_ascii_control()) {
                    return Err(bad());
                }
                consumed += raw.len();
                let get = |start, end| line.get(start..end).ok_or_else(bad);
                let number = |field: &str| {
                    let digits = field.trim_start();
                    if !digits.bytes().all(|d| d.is_ascii_digit()) {
                        return Err(bad());
                    }
                    digits.parse::<u32>().map_err(|_| bad())
                };
                let mjd = number(get(7, 15)?.strip_suffix(".00").ok_or_else(bad)?)?;
                let year = number(get(0, 2)?)? as i32 + if mjd < 51_544 { 1900 } else { 2000 };
                let date = NaiveDate::from_ymd_opt(year, number(get(2, 4)?)?, number(get(4, 6)?)?).ok_or_else(bad)?;
                if get(6, 7)? != " " || julian::midnight(date).mjd != i64::from(mjd) || last.is_some_and(|prev| mjd != prev + 1) {
                    return Err(bad());
                }
                last = Some(mjd);
                // A dated, blank tail is not coverage. Reject subsequent values,
                // including after a short placeholder the upstream decoder cannot read.
                if line.get(15..).is_some_and(|rest| rest.trim().is_empty()) {
                    continue;
                }
                if populated != i || get(15, 16)? != " " || get(55, 57)? != "  " {
                    return Err(bad());
                }
                let field = get(58, 68)?.trim_start();
                let (whole, fraction) = field.strip_prefix('-').unwrap_or(field).split_once('.').ok_or_else(bad)?;
                if whole.is_empty() || fraction.len() != 7 || !whole.bytes().chain(fraction.bytes()).all(|c| c.is_ascii_digit()) {
                    return Err(bad());
                }
                populated += 1;
                end = consumed;
            }
            // Delegate numeric decoding and independent UT1 quality to the pinned
            // provider. No skipped, deduplicated or substituted observation may enter.
            let values = provider::EopTable::from_finals2000a(text.get(..end).ok_or_else(bad)?).map_err(|_| bad())?;
            if values.len() != populated {
                return Err(bad());
            }
            Self::from_table(values)
        })();
        function_result("time::DailyUt1::from_finals2000a", || {
            json!({"input":{"bytes":bytes.len(),"product":"finals2000A Bulletin A","source":"stkcraft-time::EopTable::from_finals2000a"},
                "output":result.as_ref().ok().map(|s|json!({"rows":s.values.len(),"coverage_mjd_utc":s.values.range()})),
                "error":result.is_err()})
        });
        result
    }
}
