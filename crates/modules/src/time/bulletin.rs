//! Source layout https://maia.usno.navy.mil/ser7/readme.finals2000A
//! File size and numeric limits are host admission bounds, not IERS accuracy claims.
use serde_json::{Value, json};
use stkcraft_trace::function_result;

pub const MAX_UT1_DAYS: usize = 32_768;
pub const MAX_FINALS_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DUT1_SECONDS: f64 = 10.0;
pub const THEOREM: &str = "Stkcraft.module_eop_support";

pub fn contract() -> Value {
    let value = json!({
        "product":"finals2000A","series":"A","source":"https://maia.usno.navy.mil/ser7/readme.finals2000A",
        "entry":"stkcraft_time::DailyUt1::from_finals2000a","frames":"stkcraft_frames::Finals2000A::sample",
        "coverage":"consecutive UTC midnights","knots":"exact","interior":"both endpoints",
        "allowPredictedDefault":false,"independentFlags":["polarPredicted","ut1Predicted"],
        "dut1Unit":"s","polarUnit":"arcsec","interpolationScale":"TAI","extrapolation":false,
        "maxRows":MAX_UT1_DAYS,"maxBytes":MAX_FINALS_BYTES,
        "theorem":THEOREM,"scope":"support and forecast permission","offsetIdentity":"Stkcraft.module_dut1","wholeAlgorithmProof":false
    });
    function_result("modules::time::bulletin::contract", || json!({"input":{"source":crate::releases::TIME_REVISION},"output":value,"error":false}));
    value
}
