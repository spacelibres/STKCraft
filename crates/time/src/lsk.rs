//! Mission constraints on external LSK records. The upstream time library
//! resolves kernel calendar literals. A literal by itself has no time scale.
use crate::{provider, utc_date};
use stkcraft_trace::{function_result, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LskLeap {
    pub effective_utc_unix: i64,
    pub tai_minus_utc: i32,
}

impl LskLeap {
    /// Parse the flattened DELTET/DELTA_AT vector in file order. No sorting,
    /// deduplication or replacement with the built-in mission policy.
    pub fn from_delta_at(fields: &str) -> Result<Vec<Self>, &'static str> {
        let result = (|| {
            if fields.len() > 4096 {
                return Err("LSK leap-second vector exceeds size limit");
            }
            let mut words = fields.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|s| !s.is_empty());
            let mut rows: Vec<Self> = Vec::new();
            while let Some(token) = words.next() {
                if rows.len() >= provider::MAX_LSK_TRANSITIONS {
                    return Err("too many LSK transitions");
                }
                let offset = exact_offset(token).ok_or("invalid LSK leap offset")?;
                let effective = words.next().and_then(effective_midnight).ok_or("invalid LSK leap date")?;
                if let Some(prev) = rows.last() {
                    if effective <= prev.effective_utc_unix || (offset - prev.tai_minus_utc).abs() != 1 {
                        return Err("unordered or invalid LSK leap transition");
                    }
                }
                rows.push(Self { effective_utc_unix: effective, tai_minus_utc: offset });
            }
            if rows.is_empty() {
                return Err("empty LSK leap-second table");
            }
            Ok(rows)
        })();
        function_result("time::LskLeap::from_delta_at", || {
            json!({"input":{"bytes":fields.len(),"source":"DELTET/DELTA_AT","scale":"UTC"},
                   "output":{"entries":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err()})
        });
        result
    }
}

// The general kernel reader can expand two-digit years and roll a date like
// 2001-FEB-29 forward. Neither is an acceptable correction to a leap table.
fn effective_midnight(token: &str) -> Option<i64> {
    let result = (|| {
        let (year, rest) = token.strip_prefix('@')?.split_once('-')?;
        let (month, day) = rest.split_once('-')?;
        if year.len() != 4
            || !year.bytes().all(|b| b.is_ascii_digit())
            || month.len() != 3
            || !month.bytes().all(|b| b.is_ascii_alphabetic())
            || !(1..=2).contains(&day.len())
            || !day.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let parsed = provider::parse_kernel_date(token).ok()?;
        if parsed.year != year.parse::<i32>().ok()?
            || parsed.day != day.parse::<u8>().ok()?
            || parsed.hour != 0
            || parsed.minute != 0
            || parsed.second != 0.0
        {
            return None;
        }
        Some(utc_date(parsed.year, parsed.month.into(), parsed.day.into()).ok()?.timestamp())
    })();
    function_result("time::lsk::effective_midnight", || {
        json!({"input":{"bytes":token.len(),"source":"stkcraft-time/parse_kernel_date"},
               "output":{"effective_utc_unix_s":result},"error":result.is_none()})
    });
    result
}

// Retain the host's 0..=100 s bound and Fortran exponent syntax. A fractional
// decimal can round to a whole binary64 second, so check the digits directly.
fn exact_offset(token: &str) -> Option<i32> {
    let result = (|| {
        let (mantissa, exponent) = match token.split_once(['D', 'd', 'E', 'e']) {
            Some((mantissa, exponent)) => (mantissa, exponent.parse::<i32>().ok()?),
            None => (token, 0),
        };
        let unsigned = mantissa.strip_prefix('+').or_else(|| mantissa.strip_prefix('-')).unwrap_or(mantissa);
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let digits = format!("{whole}{fraction}");
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let nonzero = digits.trim_start_matches('0');
        if nonzero.is_empty() {
            return Some(0);
        }
        if mantissa.starts_with('-') {
            return None;
        }
        let coefficient = nonzero.trim_end_matches('0');
        let shift = exponent.checked_sub(i32::try_from(fraction.len()).ok()?)?.checked_add(i32::try_from(nonzero.len() - coefficient.len()).ok()?)?;
        if !(0..=2).contains(&shift) || coefficient.len() > 3 {
            return None;
        }
        let seconds = coefficient.parse::<i32>().ok()? * 10_i32.pow(shift as u32);
        (seconds <= 100).then_some(seconds)
    })();
    function_result("time::lsk::exact_offset", || {
        json!({"input":{"bytes":token.len(),"source":"DELTET/DELTA_AT"},
               "output":{"tai_minus_utc_s":result},"error":result.is_none()})
    });
    result
}
