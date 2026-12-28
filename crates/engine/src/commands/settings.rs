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
    let (undo, redo) = (engine.undo_len(), engine.redo_len());
    let result: Result<Value, EngineError> = (|| {
        let current = engine.scenario.as_mut().ok_or(EngineError::NoScenario)?;
        let mut previous = engine.undo_stack.pop().ok_or(EngineError::NothingToUndo)?;
        if (current.start, current.stop) != (previous.start, previous.stop) {
            engine.minutes = previous.analysis_minutes()?.0;
        }
        // A new branch must never issue an ID from a discarded creation.
        previous.retain_object_ids_from(current);
        // Undo restores the document, never a past kernel or verification session.
        previous.invalidate_state_sources();
        push_limited(&mut engine.redo_stack, std::mem::replace(current, previous));
        // Restore the current external bytes and policy, never a stale history cache.
        engine.verify_oem_sources();
        let info = cmd_scenario_info(engine, &Value::Null)?;
        Ok(json!({"undone": true, "canUndo": engine.can_undo(), "canRedo": engine.can_redo(), "info": info}))
    })();
    stkcraft_trace::function_result("engine::cmd_edit_undo", || {
        json!({
            "input":{"undo_depth":undo,"redo_depth":redo},
            "output":{"undo_depth":engine.undo_len(),"redo_depth":engine.redo_len(),"minutes":engine.minutes,"time_scale":"TAI"},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_edit_redo(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let (undo, redo) = (engine.undo_len(), engine.redo_len());
    let result: Result<Value, EngineError> = (|| {
        let current = engine.scenario.as_mut().ok_or(EngineError::NoScenario)?;
        let mut next = engine.redo_stack.pop().ok_or(EngineError::NothingToRedo)?;
        if (current.start, current.stop) != (next.start, next.stop) {
            engine.minutes = next.analysis_minutes()?.0;
        }
        next.retain_object_ids_from(current);
        next.invalidate_state_sources();
        push_limited(&mut engine.undo_stack, std::mem::replace(current, next));
        // Restore the current external bytes and policy, never a stale history cache.
        engine.verify_oem_sources();
        let info = cmd_scenario_info(engine, &Value::Null)?;
        Ok(json!({"redone": true, "canUndo": engine.can_undo(), "canRedo": engine.can_redo(), "info": info}))
    })();
    stkcraft_trace::function_result("engine::cmd_edit_redo", || {
        json!({
            "input":{"undo_depth":undo,"redo_depth":redo},
            "output":{"undo_depth":engine.undo_len(),"redo_depth":engine.redo_len(),"minutes":engine.minutes,"time_scale":"TAI"},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}
