//! One timeline solve per distinct connection. A simultaneous path requires
//! every leg in that same path. A working network requires at least one path.
use crate::*;
use serde::Deserialize;
use stkcraft_scenario::{chain::ChainDefinition, timeline::MAX_PINNED_INTERVALS};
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
        let paths = graph.strands()?;
        let query = json!({"name":name,"includeTransitions":optional_bool(params,"includeTransitions",false)?});
        let mut output = super::timeline::compute_timeline(engine, &query, Some(view))?;
        let report = &output["intervalReport"];
        let sources = report["sourceSetSha256"].as_str().ok_or(EngineError::AnalysisWorker)?;
        let range =
            (report["startMinutes"].as_f64().ok_or(EngineError::AnalysisWorker)?, report["stopMinutes"].as_f64().ok_or(EngineError::AnalysisWorker)?);
        let rows = output["tracks"].as_array().ok_or(EngineError::AnalysisWorker)?;
        let windows = rows.iter().map(intervals::windows_from_result).collect::<Option<Vec<_>>>().ok_or(EngineError::AnalysisWorker)?;
        let mut paths_out = Vec::new();
        let mut solved = Vec::new();
        let mut count = 0usize;
        for path in paths {
            let mut nodes = vec![graph.start_id];
            let mut legs = Vec::new();
            let mut numbers = Vec::new();
            for i in path {
                let edge = graph.connections.get(i).ok_or(EngineError::AnalysisWorker)?;
                nodes.push(edge.to_id);
                legs.push(windows.get(i).ok_or(EngineError::AnalysisWorker)?.as_slice());
                numbers.push(i + 1);
            }
            let common = intervals::combine(range, &legs)?.all;
            // A shared trunk may appear in many paths. Bound the expanded
            // result before allocating any more serialized window rows.
            count = count
                .checked_add(common.windows.len())
                .filter(|n| *n <= MAX_PINNED_INTERVALS)
                .ok_or_else(|| invalid_params("chain strand window limit"))?;
            paths_out.push(json!({"nodeIds":nodes,"connectionNumbers":numbers,"access":intervals::series_json(&common)}));
            solved.push(common.windows);
        }
        let union = intervals::combine(range, &solved.iter().map(Vec::as_slice).collect::<Vec<_>>())?;
        let mut chain = json!({"objectId":id,"definition":graph,"sourceSetSha256":sources,"algorithm":"simultaneous-directed-paths-v1",
            "timeScale":"TAI","epochTai":report["epochTai"],"accuracy":"unverified","algorithmStatus":"unproved"});
        let identity = serde_json::to_vec(&chain).map_err(|_| EngineError::AnalysisWorker)?;
        chain["contextSha256"] = json!(hex_digest(&Sha256::digest(identity).into()));
        chain["strands"] = Value::Array(paths_out);
        chain["complete"] = intervals::series_json(&union.any);
        chain["gaps"] = intervals::series_json(&union.gaps);
        output["chain"] = chain;
        stkcraft_compute_api::remote::encode(&output, stkcraft_compute_api::MAX_RESPONSE_BYTES)
            .map_err(|_| invalid_params("chain result exceeds response budget"))?;
        Ok(output)
    })();
    function_result("engine::cmd_chain_access", || {
        json!({
            "input":{"object_id":chain_id,"source":"timeline.compute","frame":"ECEF","time_scale":"TAI"},
            "output":{"context_sha256":result.as_ref().ok().and_then(|v|v.pointer("/chain/contextSha256")),"complete_ns":result.as_ref().ok().and_then(|v|v.pointer("/chain/complete/totalNs"))},
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
