//! Access constraint parsing, settings and computation commands.

use crate::*;

pub(crate) fn access_constraint(value: &Value) -> Result<AccessConstraint, EngineError> {
    if let Some(text) = value.as_str() {
        return match text.to_ascii_lowercase().as_str() {
            "los" => Ok(AccessConstraint::LineOfSight),
            "tracking" => Ok(AccessConstraint::Tracking),
            _ => Err(invalid_params(format!("constraint: unknown type {text}"))),
        };
    }
    let kind = value
        .get("type")
        .or_else(|| value.get("kind"))
        .and_then(Value::as_str)
        .ok_or_else(|| invalid_params("constraint: expected an object with type"))?;
    match kind.to_ascii_lowercase().as_str() {
        "minelevation" | "min_elevation" | "elevation" => {
            Ok(AccessConstraint::MinElevationDeg(required_number(value, &["minElevationDeg", "minElevation", "value"])?))
        }
        "range" => Ok(AccessConstraint::RangeKm {
            min: required_number(value, &["minKm", "min", "minimumKm"])?,
            max: required_number(value, &["maxKm", "max", "maximumKm"])?,
        }),
        "los" => Ok(AccessConstraint::LineOfSight),
        "cone" => Ok(AccessConstraint::ConeHalfAngleDeg(required_number(value, &["halfAngleDeg", "halfAngle", "value"])?)),
        "rect" | "rectangular" => Ok(AccessConstraint::RectangularFov {
            half_width_deg: required_number(value, &["halfWidthDeg", "halfWidth"])?,
            half_height_deg: required_number(value, &["halfHeightDeg", "halfHeight"])?,
        }),
        "tracking" => Ok(AccessConstraint::Tracking),
        _ => Err(invalid_params(format!("constraint: unknown type {kind}"))),
    }
}

pub(crate) fn access_constraints(params: &Value) -> Result<Vec<AccessConstraint>, EngineError> {
    let Some(value) = params.get("constraints") else {
        return Ok(Vec::new());
    };
    let values = value.as_array().ok_or_else(|| invalid_params("constraints: expected an array"))?;
    values.iter().map(access_constraint).collect()
}

pub(crate) fn cmd_access_settings(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let current = engine.require_scenario()?.access;
    let step_seconds = optional_number(params, &["stepSeconds", "step"], current.step_seconds)?;
    let tolerance_seconds = optional_number(params, &["toleranceSeconds", "tolerance"], current.tolerance_seconds)?;
    let settings = AccessSettings { step_seconds, tolerance_seconds };
    let settings = engine.require_scenario_mut()?.set_access_settings(settings)?;
    Ok(json!({"stepSeconds": settings.step_seconds, "toleranceSeconds": settings.tolerance_seconds}))
}

pub(crate) fn cmd_access_compute(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let from = string_param(params, "from")?;
    let to = string_param(params, "to")?;
    let scenario = engine.require_scenario()?;
    let default_stop = scenario.stop.duration_since(scenario.epoch)?.seconds_f64() / 60.0;
    let start_minutes = optional_number(params, &["startMinutes", "start"], 0.0)?;
    let stop_minutes = optional_number(params, &["stopMinutes", "stop"], default_stop)?;
    let step_s = optional_number(params, &["stepSeconds", "step"], scenario.access.step_seconds)?;
    let tolerance_s = optional_number(params, &["toleranceSeconds", "tolerance"], scenario.access.tolerance_seconds)?;
    let constraints = access_constraints(params)?;
    let request = AccessRequest { from: from.to_string(), to: to.to_string(), start_minutes, stop_minutes, step_s, tolerance_s, constraints };
    let mission = engine.mission_snapshot();
    let windows = compute_access_with_resolver(scenario, &request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?;
    let windows = windows.iter().map(|window| json!({"startMinutes": window.start_minutes, "endMinutes": window.stop_minutes})).collect::<Vec<_>>();
    Ok(json!({
        "from": from,
        "to": to,
        "startMinutes": start_minutes,
        "stopMinutes": stop_minutes,
        "stepSeconds": step_s,
        "toleranceSeconds": tolerance_s,
        "count": windows.len(),
        "windows": windows,
        "eopSource": eop_source(scenario),
    }))
}
