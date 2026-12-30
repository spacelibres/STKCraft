//! One timeline solve per distinct connection. A simultaneous path requires
//! every leg in that same path. A working network requires at least one path.
use crate::*;
use serde::Deserialize;
use stkcraft_scenario::chain::ChainDefinition;
use stkcraft_trace::function_result;

pub(crate) fn cmd_create_chain(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    edit(engine, params, true)
}
pub(crate) fn cmd_set_chain(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    edit(engine, params, false)
}

// Both registry entry points share the same atomic edit and named trace boundary.
fn edit(engine: &mut Engine, params: &Value, create: bool) -> Result<Value, EngineError> {
    let definition = params.get("definition");
    let result = (|| {
        let name = string_param(params, "name")?;
        let value = definition.filter(|v| v.is_object()).ok_or_else(|| invalid_params("expected chain definition"))?;
        let graph = ChainDefinition::deserialize(value).map_err(|_| invalid_params("invalid chain definition"))?;
        let scene = engine.require_scenario_mut()?;
        let unit = scene.display.length_unit;
        let chain = scene.set_chain(name, graph, create)?;
        Ok(object_json(ObjectRef::Chain(chain), unit))
    })();
    function_result(if create { "engine::cmd_create_chain" } else { "engine::cmd_set_chain" }, || {
        json!({
            "input":{"create":create,"connections":params.pointer("/definition/connections").and_then(Value::as_array).map(Vec::len)},
            "output":{"object_id":result.as_ref().ok().and_then(|v|v.get("objectId"))},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_chain_access(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let mut chain_id = None;
    let result = (|| {
        let name = string_param(params, "name")?;
        let Some(ObjectRef::Chain(c)) = engine.require_scenario()?.object(name) else { return Err(invalid_params("expected chain")) };
        let id = c.object_id;
        chain_id = Some(id);
        let view = c.timeline()?;
        let graph = c.definition.clone();
        let order = match params.get("durationOrder") {
            None => None,
            Some(Value::String(v)) if v == "longest" => Some(intervals::DurationOrder::Longest),
            Some(Value::String(v)) if v == "shortest" => Some(intervals::DurationOrder::Shortest),
            _ => return Err(invalid_params("durationOrder must be longest or shortest")),
        };
        let grid = match params.get("sampleStepNs") {
            Some(raw) if order.is_some() => {
                let step_ns = raw
                    .as_str()
                    .filter(|s| s.len() <= 20 && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or_else(|| invalid_params("sampleStepNs must be a positive canonical u64 decimal string"))?;
                Some(intervals::StrandGrid { step_ns, include_edges: optional_bool(params, "includeStrandEdges", false)? })
            }
            Some(_) => return Err(invalid_params("sampleStepNs requires durationOrder")),
            None if params.get("includeStrandEdges").is_some() => return Err(invalid_params("includeStrandEdges requires sampleStepNs")),
            None => None,
        };
        let cursor = params.get("cursorOffsetNs").map(intervals::cursor_offset).transpose()?;
        if cursor.is_some() && order.is_none() {
            return Err(invalid_params("cursorOffsetNs requires durationOrder"));
        }
        let query = json!({"name":name,"includeTransitions":optional_bool(params,"includeTransitions",false)?});
        let mut output = super::timeline::compute_timeline(engine, &query, Some(view))?;
        let (mut chain, playback) = intervals::project_chain(id, &graph, &output, order, grid)?;
        if let Some(t) = cursor {
            chain["frame"] = playback.ok_or(EngineError::AnalysisWorker)?.project_frame(t)?;
        }
        output["chain"] = chain;
        stkcraft_compute_api::remote::encode(&output, stkcraft_compute_api::MAX_RESPONSE_BYTES)
            .map_err(|_| invalid_params("chain result exceeds response budget"))?;
        Ok(output)
    })();
    function_result("engine::cmd_chain_access", || {
        json!({
            "input":{"object_id":chain_id,"source":"timeline.compute","frame":"ECEF","time_scale":"TAI","sampled":params.get("sampleStepNs").is_some(),"edges":params.get("includeStrandEdges").and_then(Value::as_bool),"cursor":params.get("cursorOffsetNs").is_some()},
            "output":{"context_sha256":result.as_ref().ok().and_then(|v|v.pointer("/chain/contextSha256")),"complete_ns":result.as_ref().ok().and_then(|v|v.pointer("/chain/complete/totalNs"))},
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
