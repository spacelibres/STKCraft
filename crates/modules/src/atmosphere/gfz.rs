//! Offline GFZ Potsdam JSON inputs for SpaceEnv. See https://kp.gfz.de/en/data
//! and https://ccmc.gsfc.nasa.gov/models/NRLMSIS~00/. Day boundaries are UTC
//! calendar boundaries, including across leap seconds. No model or transport.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use super::{Activity, Ap};
use chrono::{DateTime, NaiveDateTime, TimeDelta, Timelike, Utc};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use stkcraft_trace::function_result;

pub const ID: &str = "nrlmsise00.gfz.observed.v1";
pub const CENTERED_DAYS: i64 = 81;
/// Bound temporary JSON allocations before parsing. Split longer archives at
/// the host, retaining the 40 days of support on either side of a trial.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy)]
pub struct PinnedJson<'a> {
    pub bytes: &'a [u8],
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherError {
    Source,
    Format,
    Time,
    Altitude,
    MissingFlux,
    MissingDailyAp,
    MissingHistory,
    SolarTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApMode {
    Daily,
    History,
}

/// All fields are private so a sample always uses the reviewed original bytes.
pub struct GfzArchive {
    flux: Series,
    daily: Series,
    three: Option<Series>,
}

struct Series {
    records: BTreeMap<NaiveDateTime, f64>,
    digest: [u8; 32],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata<'a> {
    license: &'a str,
    source: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table<'a> {
    #[serde(borrow)]
    datetime: Vec<&'a str>,
    #[serde(borrow)]
    meta: Metadata<'a>,
    #[serde(rename = "Fobs", default)]
    flux: Vec<Option<f64>>,
    #[serde(rename = "Ap", default)]
    daily: Vec<Option<f64>>,
    #[serde(rename = "Apstatus", default, borrow)]
    daily_quality: Vec<&'a str>,
    #[serde(default)]
    ap: Vec<Option<f64>>,
    #[serde(default, borrow)]
    status: Vec<&'a str>,
}

#[derive(Clone, Copy)]
enum Field {
    Flux,
    Daily,
    Three,
}

impl Series {
    fn read(data: PinnedJson<'_>, field: Field) -> Result<Self, WeatherError> {
        use WeatherError::{Format, Source};
        let result = (|| {
            if data.bytes.is_empty() || data.bytes.len() > MAX_BYTES || <[u8; 32]>::from(Sha256::digest(data.bytes)) != data.sha256 {
                return Err(Source);
            }
            let table: Table<'_> = serde_json::from_slice(data.bytes).map_err(|_| Format)?;
            if table.meta.source != "GFZ Potsdam" || table.meta.license != "CC BY 4.0" || table.datetime.is_empty() {
                return Err(Source);
            }
            // The two geomagnetic series have different case-sensitive keys
            // and quality columns. A nowcast cannot stand for a definitive bin.
            let (values, quality) = match field {
                Field::Flux if table.daily.is_empty() && table.ap.is_empty() && table.status.is_empty() && table.daily_quality.is_empty() => {
                    (table.flux, None)
                }
                Field::Daily if table.flux.is_empty() && table.ap.is_empty() && table.status.is_empty() => (table.daily, Some(table.daily_quality)),
                Field::Three if table.flux.is_empty() && table.daily.is_empty() && table.daily_quality.is_empty() => (table.ap, Some(table.status)),
                _ => return Err(Format),
            };
            if values.len() != table.datetime.len() || quality.as_ref().is_some_and(|v| v.len() != values.len()) {
                return Err(Format);
            }
            let mut records = BTreeMap::new();
            let mut previous = None;
            for (i, (timestamp, value)) in table.datetime.into_iter().zip(values).enumerate() {
                let t = NaiveDateTime::parse_from_str(timestamp, "%Y-%m-%dT%H:%M:%SZ").map_err(|_| Format)?;
                if timestamp.len() != 20
                    || t.format("%Y-%m-%dT%H:%M:%SZ").to_string() != timestamp
                    || t.num_seconds_from_midnight() % (if matches!(field, Field::Three) { 10800 } else { 86400 }) != 0
                    || t.nanosecond() != 0
                    || previous.is_some_and(|last| t <= last)
                {
                    return Err(Format);
                }
                previous = Some(t);
                if quality.as_ref().is_some_and(|q| q.get(i) != Some(&"def")) {
                    continue;
                }
                let Some(x) = value else { continue };
                if x == -1. {
                    continue;
                }
                if !x.is_finite()
                    || match field {
                        Field::Flux => x <= 0.,
                        // GFZ reports integral amplitudes. NOAA's planetary
                        // scale runs through 400 (Kp = 9), including quiet zero.
                        Field::Daily | Field::Three => !(0.0..=400.).contains(&x) || x.fract() != 0.,
                    }
                {
                    return Err(Format);
                }
                records.insert(t, x);
            }
            Ok(Self { records, digest: data.sha256 })
        })();
        function_result("modules::gfz::Series::read", || {
            json!({
                "input":{"field":match field{Field::Flux=>"Fobs",Field::Daily=>"Ap",Field::Three=>"ap"},"bytes":data.bytes.len(),"sha256":data.sha256},
                "output":{"usable":result.as_ref().ok().map(|s|s.records.len())},"error":result.as_ref().err().map(|e|format!("{e:?}"))
            })
        });
        result
    }
}

impl GfzArchive {
    /// SHA-256 values must come from the host's reviewed data inventory.
    pub fn open(observed: PinnedJson<'_>, daily: PinnedJson<'_>, three: Option<PinnedJson<'_>>) -> Result<Self, WeatherError> {
        let result = (|| -> Result<_, WeatherError> {
            Ok(Self {
                flux: Series::read(observed, Field::Flux)?,
                daily: Series::read(daily, Field::Daily)?,
                three: three.map(|data| Series::read(data, Field::Three)).transpose()?,
            })
        })();
        function_result("modules::gfz::GfzArchive::open", || {
            json!({
                "input":{"id":ID,"Fobs":observed.sha256,"Ap":daily.sha256,"ap":three.map(|p|p.sha256)},
                "output":{"loaded":result.is_ok()},"error":result.as_ref().err().map(|e|format!("{e:?}"))
            })
        });
        result
    }

    /// Select an observed retrospective run only. Caller supplies apparent
    /// solar hours and the solar-source pin. No fallback from history to daily.
    pub fn activity(&self, utc: DateTime<Utc>, mode: ApMode, solar_hours: f64, solar_pin: [u8; 32]) -> Result<(Activity, [u8; 32]), WeatherError> {
        use WeatherError::*;
        let result = (|| {
            if !(0.0..24.).contains(&solar_hours) || solar_pin == [0; 32] {
                return Err(SolarTime);
            }
            if utc.nanosecond() >= 1_000_000_000 {
                return Err(Time);
            }
            let date = utc.date_naive().and_hms_opt(0, 0, 0).ok_or(Time)?;
            let mut total = 0.;
            let half = CENTERED_DAYS / 2;
            for delta in -half..=half {
                let t = date.checked_add_signed(TimeDelta::days(delta)).ok_or(Time)?;
                total += self.flux.records.get(&t).ok_or(MissingFlux)?;
            }
            if !total.is_finite() {
                return Err(MissingFlux);
            }
            let yesterday = date.checked_sub_signed(TimeDelta::days(1)).ok_or(Time)?;
            let daily_f107_sfu = *self.flux.records.get(&yesterday).ok_or(MissingFlux)?;
            let daily = *self.daily.records.get(&date).ok_or(MissingDailyAp)?;
            let mut digest = Sha256::new();
            digest.update(ID.as_bytes());
            digest.update(self.flux.digest);
            digest.update(self.daily.digest);
            let ap = match mode {
                ApMode::Daily => {
                    digest.update([0]);
                    Ap::Daily(daily)
                }
                ApMode::History => {
                    let history = self.three.as_ref().ok_or(MissingHistory)?;
                    digest.update([1]);
                    digest.update(history.digest);
                    let bin = i64::from(utc.hour() / 3);
                    let mut bins = [0.; 20];
                    for (lag, x) in (0_i64..20).zip(&mut bins) {
                        let at = date.checked_add_signed(TimeDelta::hours((bin - lag) * 3)).ok_or(Time)?;
                        *x = *history.records.get(&at).ok_or(MissingHistory)?;
                    }
                    let [now, h3, h6, h9, ..] = bins;
                    let first = bins.iter().skip(4).take(8).sum::<f64>() / 8.;
                    let second = bins.iter().skip(12).sum::<f64>() / 8.;
                    Ap::History([daily, now, h3, h6, h9, first, second])
                }
            };
            digest.update(solar_pin);
            Ok((
                Activity { daily_f107_sfu, mean81_f107_sfu: total / CENTERED_DAYS as f64, ap, local_apparent_solar_time_hours: solar_hours },
                <[u8; 32]>::from(digest.finalize()),
            ))
        })();
        function_result("modules::gfz::GfzArchive::activity", || {
            json!({
                "input":{"id":ID,"utc_unix_seconds":utc.timestamp(),"utc_nanos":utc.timestamp_subsec_nanos(),"ap_mode":format!("{mode:?}"),"solar_hours":solar_hours,"solar_sha256":solar_pin},
                "output":result.as_ref().ok().map(|(a,pin)|json!({"daily_f107_sfu":a.daily_f107_sfu,"mean81_f107_sfu":a.mean81_f107_sfu,"ap":format!("{:?}",a.ap),"source_sha256":pin})),
                "error":result.as_ref().err().map(|e|format!("{e:?}"))
            })
        });
        result
    }
}
