//! Inline documents stay local. Only a normalized filter can enter a compute request.
use crate::*;
use stkcraft_formats::stk_int::{self, Encoding, Origin};
use stkcraft_scenario::timeline::{MAX_LIST, TemporalEndpoint, TemporalFilter, WindowAction};

pub(crate) fn cmd_interval_import(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let text = params.get("text").and_then(Value::as_str);
    let result = (|| {
        let scenario = engine.require_scenario()?;
        let body = text.filter(|s| s.len() <= 65536).ok_or_else(|| invalid_params("expected inline .int text up to 65536 bytes"))?;
        let endpoint = match params.get("endpoint").and_then(Value::as_str) {
            Some("from") => TemporalEndpoint::From,
            Some("to") => TemporalEndpoint::To,
            _ => return Err(invalid_params("expected endpoint from or to")),
        };
        let action = match params.get("action").and_then(Value::as_str) {
            Some("include") => WindowAction::Include,
            Some("exclude") => WindowAction::Exclude,
            _ => return Err(invalid_params("expected action include or exclude")),
        };
        let list = stk_int::parse(body, scenario.epoch).map_err(|e| invalid_params(e.to_string()))?;
        if !(1..=MAX_LIST).contains(&list.intervals.len()) {
            return Err(invalid_params("expected 1 to 128 intervals"));
        }
        let (origin, base) = match list.origin {
            Origin::Scenario => ("scenario", Some(scenario.epoch)),
            Origin::File(epoch) => ("file", Some(epoch)),
            Origin::Utcg => ("utcg", None),
        };
        let windows_minutes = list.windows_minutes(scenario.epoch).map_err(|e| invalid_params(e.to_string()))?;
        let constraint = TemporalFilter::Intervals { endpoint, action, windows_minutes };
        Ok(json!({
            "constraint":constraint, "count":list.intervals.len(),"origin":origin,
            "version":format!("{}.{}",list.version.0,list.version.1),
            "scenarioEpochTai":scenario.epoch.parts()?,"referenceEpochTai":base.map(Epoch::parts).transpose()?,
            "rowsWithData":list.rows_with_data,"sourceSha256":format!("{:x}",Sha256::digest(body.as_bytes())),
            "lemma":stk_int::REBASE_LEMMA
        }))
    })();
    stkcraft_trace::function_result("engine::cmd_interval_import", || {
        json!({
            "input":{"bytes":text.map(str::len),"source":"inline .int","scale":"TAI"},
            "output":result.as_ref().ok().map(|v|json!({"rows":v.get("count"),"origin":v.get("origin"),"unit":"min"})),
            "error":result.is_err()
        })
    });
    result
}

pub(crate) fn cmd_interval_export(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let rows = params.get("windowsMinutes").and_then(Value::as_array);
    let result = (|| {
        let scenario = engine.require_scenario()?;
        let encoding = match params.get("format").and_then(Value::as_str) {
            Some("utcg") => Encoding::Utcg,
            Some("epochSeconds") => Encoding::EpochSeconds,
            _ => return Err(invalid_params("format must be utcg or epochSeconds")),
        };
        let rows = rows.filter(|v| (1..=MAX_LIST).contains(&v.len())).ok_or_else(|| invalid_params("expected 1 to 128 interval pairs"))?;
        let mut intervals = Vec::with_capacity(rows.len());
        for row in rows {
            let [a, b] = <[f64; 2] as serde::Deserialize>::deserialize(row).map_err(|_| invalid_params("expected two signed minute offsets"))?;
            intervals.push([scenario.time_at(a)?, scenario.time_at(b)?]);
        }
        let text = stk_int::write(&intervals, encoding, scenario.epoch).map_err(|e| invalid_params(e.to_string()))?;
        Ok(json!({"text":text,"count":intervals.len(),"scenarioEpochTai":scenario.epoch.parts()?,
            "sha256":format!("{:x}",Sha256::digest(text.as_bytes()))}))
    })();
    stkcraft_trace::function_result("engine::cmd_interval_export", || {
        json!({
            "input":{"rows":rows.map(Vec::len),"unit":"TAI min","utcg":params.get("format").and_then(Value::as_str)==Some("utcg")},
            "output":{"bytes":result.as_ref().ok().and_then(|v|v.get("text")?.as_str()).map(str::len)},"error":result.is_err()
        })
    });
    result
}
