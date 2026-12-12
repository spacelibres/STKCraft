//! NAIF's documented LSK model for converting TT and ET/TDB.
//!
//! The model's physical error is distinct from integer epoch resolution. SPK ET
//! is an f64 boundary. Parameters must come from a validated LSK, not a filename.
//! https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html
use crate::{Epoch, TimeError, TimeSpan};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiceTimeModel {
    delta_t_a: f64,
    k: f64,
    eccentricity: f64,
    mean_at_j2000: f64,
    mean_rate: f64,
}

impl SpiceTimeModel {
    pub fn new(delta_t_a: f64, k: f64, eccentricity: f64, mean_at_j2000: f64, mean_rate: f64) -> Result<Self, TimeError> {
        stkcraft_trace::function(
            "SpiceTimeModel::new",
            || serde_json::json!({"delta_t_a_s":delta_t_a,"k_s":k,"eccentricity":eccentricity,"mean_at_j2000_rad":mean_at_j2000,"mean_rate_rad_s":mean_rate}),
            || {
                if ![delta_t_a, k, eccentricity, mean_at_j2000, mean_rate].into_iter().all(f64::is_finite)
                    || !(0.0..1.0).contains(&eccentricity)
                    || k.abs() > 1.0
                    || (delta_t_a - crate::TT_MINUS_TAI_SECONDS).abs() > 1e-12
                    || k.abs() * (1.0 + eccentricity) * mean_rate.abs() >= 0.5
                {
                    return Err(TimeError::OutOfRange);
                }
                Ok(Self { delta_t_a, k, eccentricity, mean_at_j2000, mean_rate })
            },
            |value| match value {
                Ok(model) => {
                    serde_json::json!({"result":"ok","delta_t_a_s":model.delta_t_a,"k_s":model.k,"eccentricity":model.eccentricity,"mean_at_j2000_rad":model.mean_at_j2000,"mean_rate_rad_s":model.mean_rate})
                }
                Err(error) => serde_json::json!({"result":"error","error":error.to_string()}),
            },
        )
    }

    fn correction(self, et: f64) -> Result<f64, TimeError> {
        stkcraft_trace::function(
            "SpiceTimeModel::correction",
            || serde_json::json!({"et_tdb_s":et,"k_s":self.k,"eccentricity":self.eccentricity,"mean_at_j2000_rad":self.mean_at_j2000,"mean_rate_rad_s":self.mean_rate}),
            || {
                let mean = self.mean_at_j2000 + self.mean_rate * et;
                if !mean.is_finite() {
                    return Err(TimeError::OutOfRange);
                }
                Ok(self.k * (mean + self.eccentricity * mean.sin()).sin())
            },
            |value| match value {
                Ok(value) => serde_json::json!({"result":"ok","correction_s":value}),
                Err(error) => serde_json::json!({"result":"error","error":error.to_string()}),
            },
        )
    }

    /// ET in TDB seconds past J2000, using the supplied LSK approximation.
    pub fn et_from_epoch(self, epoch: Epoch) -> Result<f64, TimeError> {
        stkcraft_trace::function(
            "SpiceTimeModel::et_from_epoch",
            || serde_json::json!({"tai_nanoseconds":epoch.tai_nanoseconds().to_string(),"delta_t_a_s":self.delta_t_a,"k_s":self.k,"eccentricity":self.eccentricity,"mean_at_j2000_rad":self.mean_at_j2000,"mean_rate_rad_s":self.mean_rate}),
            || {
                let seconds = epoch.tai_seconds_f64();
                if !seconds.is_finite() || seconds.abs() > 10_000_000_000_000.0 {
                    return Err(TimeError::OutOfRange);
                }
                let shifted = epoch.checked_sub(TimeSpan::from_nanoseconds(43_168_000_000_000))?;
                let tt = shifted.tai_seconds_f64() + self.delta_t_a;
                let mut et = tt;
                // The bounded derivative guarantees convergence; reject rather than return
                // a partially converged result for hostile coefficients.
                for _ in 0..64 {
                    let next = tt + self.correction(et)?;
                    if next == et {
                        return Ok(next);
                    }
                    et = next;
                }
                Err(TimeError::OutOfRange)
            },
            |value| match value {
                Ok(value) => serde_json::json!({"result":"ok","et_tdb_s":value}),
                Err(error) => serde_json::json!({"result":"error","error":error.to_string()}),
            },
        )
    }

    /// Convert the f64 ET boundary back to the closest representable TAI nanosecond.
    pub fn epoch_from_et(self, et: f64) -> Result<Epoch, TimeError> {
        stkcraft_trace::function(
            "SpiceTimeModel::epoch_from_et",
            || serde_json::json!({"et_tdb_s":et,"delta_t_a_s":self.delta_t_a,"k_s":self.k,"eccentricity":self.eccentricity,"mean_at_j2000_rad":self.mean_at_j2000,"mean_rate_rad_s":self.mean_rate}),
            || {
                if !et.is_finite() {
                    return Err(TimeError::OutOfRange);
                }
                let tt = et - self.correction(et)?;
                Epoch::from_tai_nanoseconds(43_168_000_000_000).checked_add(TimeSpan::from_seconds_f64(tt - self.delta_t_a)?)
            },
            |value| match value {
                Ok(value) => serde_json::json!({"result":"ok","tai_nanoseconds":value.tai_nanoseconds().to_string()}),
                Err(error) => serde_json::json!({"result":"error","error":error.to_string()}),
            },
        )
    }

    /// dET/dTAI for converting SPK velocities from TDB seconds to TAI seconds.
    pub fn rate_from_epoch(self, epoch: Epoch) -> Result<f64, TimeError> {
        stkcraft_trace::function(
            "SpiceTimeModel::rate_from_epoch",
            || serde_json::json!({"tai_nanoseconds":epoch.tai_nanoseconds().to_string(),"delta_t_a_s":self.delta_t_a,"k_s":self.k,"eccentricity":self.eccentricity,"mean_at_j2000_rad":self.mean_at_j2000,"mean_rate_rad_s":self.mean_rate}),
            || {
                let et = self.et_from_epoch(epoch)?;
                let mean = self.mean_at_j2000 + self.mean_rate * et;
                let derivative = self.k * (mean + self.eccentricity * mean.sin()).cos() * (1.0 + self.eccentricity * mean.cos()) * self.mean_rate;
                let result = 1.0 / (1.0 - derivative);
                if !result.is_finite() {
                    return Err(TimeError::OutOfRange);
                }
                Ok(result)
            },
            |value| match value {
                Ok(value) => serde_json::json!({"result":"ok","et_per_tai_second":value}),
                Err(error) => serde_json::json!({"result":"error","error":error.to_string()}),
            },
        )
    }
}
