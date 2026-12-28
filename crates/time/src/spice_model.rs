//! Compatibility boundary for the selected LSK. Validation, the implicit
//! ET fixed point, its inverse and the matching velocity scale belong to
//! stkcraft-time. The host retains the project epoch and error convention.
use crate::{Epoch, TimeError, provider};
use stkcraft_trace::{function_result, json};

const SOURCE: &str = "stkcraft-time/implicit_et";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiceTimeModel(provider::ImplicitEtModel);

impl SpiceTimeModel {
    pub fn new(delta_t_a: f64, k: f64, eccentricity: f64, mean_at_j2000: f64, mean_rate: f64) -> Result<Self, TimeError> {
        let result = provider::ImplicitEtModel::new(delta_t_a, k, eccentricity, mean_at_j2000, mean_rate);
        function_result("time::SpiceTimeModel::new", || {
            json!({
                "source":SOURCE,
                "input":{"tt_minus_tai_s":delta_t_a, "k_s":k, "eb":eccentricity,"m0_rad":mean_at_j2000, "m1_rad_s":mean_rate},
                "output":{"validated":result.is_ok()},"error":result.err().map(|e|format!("{e:?}"))
            })
        });
        result.map(Self).map_err(|_| TimeError::OutOfRange)
    }

    /// Evaluate the implicit ET and dET/dTAI together for a single SPK query.
    pub fn evaluate(self, epoch: Epoch) -> Result<provider::EtEvaluation, TimeError> {
        // Preserve the archived mission range in its original UTC-midnight origin.
        let result = if epoch.tai_seconds_f64().abs() > 10_000_000_000_000.0 {
            Err(provider::ImplicitEtError::OutOfRange)
        } else {
            epoch.to_module().map_err(|_| provider::ImplicitEtError::OutOfRange).and_then(|value| self.0.evaluate(value))
        };
        function_result("time::SpiceTimeModel::evaluate", || {
            json!({
                "source":SOURCE, "input":{"mission_tai":epoch.parts().ok()},
                "output":result.ok().map(|v|json!({"et_j2000_s":v.et_seconds,"d_et_d_tai":v.d_et_d_tai})),
                "error":result.err().map(|e|format!("{e:?}"))
            })
        });
        result.map_err(|_| TimeError::OutOfRange)
    }

    /// ET in TDB seconds past J2000, using the supplied LSK approximation.
    pub fn et_from_epoch(self, epoch: Epoch) -> Result<f64, TimeError> {
        let result = self.evaluate(epoch).map(|sample| sample.et_seconds);
        function_result("time::SpiceTimeModel::et_from_epoch", || {
            json!({
                "source":SOURCE,"input":{"mission_tai":epoch.parts().ok()},
                "output":{"et_j2000_s":result.as_ref().ok()},"error":result.as_ref().err().map(|_|"OutOfRange")
            })
        });
        result
    }

    /// Convert the f64 ET boundary back to the closest representable TAI nanosecond.
    pub fn epoch_from_et(self, et: f64) -> Result<Epoch, TimeError> {
        let result = self.0.epoch_from_et(et).map_err(|_| TimeError::OutOfRange).and_then(Epoch::from_module);
        function_result("time::SpiceTimeModel::epoch_from_et", || {
            json!({
                "source":SOURCE,"input":{"et_j2000_s":et, "finite":et.is_finite()},
                "output":{"mission_tai":result.as_ref().ok().and_then(|t|t.parts().ok())},
                "error":result.as_ref().err().map(|_|"OutOfRange")
            })
        });
        result
    }

    /// dET/dTAI for converting SPK velocities from TDB seconds to TAI seconds.
    pub fn rate_from_epoch(self, epoch: Epoch) -> Result<f64, TimeError> {
        let result = self.evaluate(epoch).map(|sample| sample.d_et_d_tai);
        function_result("time::SpiceTimeModel::rate_from_epoch", || {
            json!({
                "source":SOURCE,"input":{"mission_tai":epoch.parts().ok()},
                "output":{"d_et_d_tai":result.as_ref().ok()},"error":result.as_ref().err().map(|_|"OutOfRange")
            })
        });
        result
    }
}
