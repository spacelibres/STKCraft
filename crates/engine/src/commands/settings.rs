//! Display unit, time format, clock and undo/redo commands.

use crate::*;

pub(crate) fn cmd_units_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let unit = length_unit_param(params)?;
    engine.require_scenario_mut()?.display.length_unit = unit;
    let scenario = engine.require_scenario()?;
    Ok(json!({
        "lengthUnit": unit.symbol(),
        "timeFormat": scenario.display.time_format.as_str(),
        "policyId": scenario.policy_id.clone(),
        "policyVersion": scenario.policy_version,
    }))
}

pub(crate) fn cmd_time_format(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let format = time_format_param(params)?;
    engine.require_scenario_mut()?.display.time_format = format;
    let scenario = engine.require_scenario()?;
    let epoch = format_time(scenario, scenario.epoch)?;
    Ok(json!({"timeFormat": format.as_str(), "epoch": epoch, "policyId": scenario.policy_id.clone(), "policyVersion": scenario.policy_version}))
}

pub(crate) fn cmd_time_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let minutes = params.get("minutes").and_then(Value::as_f64).ok_or_else(|| invalid_params("minutes: expected a number"))?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    engine.minutes = minutes;
    Ok(json!({"minutes": minutes}))
}

pub(crate) fn cmd_edit_undo(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let current = engine.scenario.clone().ok_or(EngineError::NoScenario)?;
    let previous = engine.undo_stack.pop().ok_or(EngineError::NothingToUndo)?;
    push_limited(&mut engine.redo_stack, current);
    engine.scenario = Some(previous);
    engine.refresh_gm_bindings();
    let info = cmd_scenario_info(engine, &Value::Null)?;
    Ok(json!({"undone": true, "canUndo": engine.can_undo(), "canRedo": engine.can_redo(), "info": info}))
}

pub(crate) fn cmd_edit_redo(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let current = engine.scenario.clone().ok_or(EngineError::NoScenario)?;
    let next = engine.redo_stack.pop().ok_or(EngineError::NothingToRedo)?;
    push_limited(&mut engine.undo_stack, current);
    engine.scenario = Some(next);
    engine.refresh_gm_bindings();
    let info = cmd_scenario_info(engine, &Value::Null)?;
    Ok(json!({"redone": true, "canUndo": engine.can_undo(), "canRedo": engine.can_redo(), "info": info}))
}
