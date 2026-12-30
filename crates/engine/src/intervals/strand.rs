//! One projection for local, background and display-time chain analysis.
use super::*;
use stkcraft_report::intervals::route_by_duration;
use stkcraft_scenario::chain::ChainDefinition;

/// Encode decimal TAI ticks using the normal series adapter. The response binds
/// policy, candidate ranks and selected windows to the same directed graph.
fn routing_json(route: &DurationRoute, context: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        let mut service = series_json(&route.service);
        let mut segments = service["windows"].take();
        let rows = segments.as_array_mut().filter(|s| s.len() == route.steps.len()).ok_or(EngineError::AnalysisWorker)?;
        for (row, step) in rows.iter_mut().zip(&route.steps) {
            row["strandNumber"] = json!(step.strand + 1);
            row["windowNumber"] = json!(step.window + 1);
            row["rankedStrands"] = json!(step.ranked.iter().map(|id| id + 1).collect::<Vec<_>>());
            row["handover"] = json!(step.handover);
        }
        let mut value = json!({"chainContextSha256":context,"algorithm":"remaining-strand-duration-v1",
            "durationOrder":match route.order{ DurationOrder::Longest=>"longest",DurationOrder::Shortest=>"shortest" },
            "tieBreak":"strandNumberAscending","timeScale":"TAI","boundary":"[start,end)",
            "selection":"holdToWindowEnd","handoverCount":route.handovers,
            "count":route.steps.len(),"totalNs":service["totalNs"],"segments":segments,
            "theorem":"Stkcraft.duration_routing","proofSha256":stkcraft_mathlib::ROUTING_PROOF_SHA256,
            "algorithmStatus":"unproved"});
        let bytes = serde_json::to_vec(&value).map_err(|_| EngineError::AnalysisWorker)?;
        value["routingSha256"] = json!(hex_digest(&Sha256::digest(bytes).into()));
        Ok(value)
    })();
    function_result("engine::intervals::routing_json", || {
        json!({
            "input":{"order":format!("{:?}",route.order),"segments":route.steps.len(),"time_scale":"TAI"},
            "output":{"sha256":result.as_ref().ok().and_then(|v|v.get("routingSha256"))},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn project_chain(
    id: u32,
    graph: &ChainDefinition,
    output: &Value,
    order: Option<DurationOrder>,
) -> Result<(Value, Option<DurationRoute>), EngineError> {
    let result = (|| {
        let paths = graph.strands()?;
        let report = &output["intervalReport"];
        let sources = report["sourceSetSha256"]
            .as_str()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(EngineError::AnalysisWorker)?;
        // Whitelist the two integers before copying a caller-supplied epoch.
        let epoch = &report["epochTai"];
        if epoch.as_object().is_none_or(|obj| obj.len() != 2)
            || epoch["seconds"].as_i64().is_none()
            || epoch["nanoseconds"].as_u64().is_none_or(|ns| ns >= 1_000_000_000)
            || report["timeScale"] != "TAI"
            || report["trackCount"] != graph.connections.len()
        {
            return Err(EngineError::AnalysisWorker);
        }
        let range =
            (report["startMinutes"].as_f64().ok_or(EngineError::AnalysisWorker)?, report["stopMinutes"].as_f64().ok_or(EngineError::AnalysisWorker)?);
        let rows = output["tracks"].as_array().filter(|rows| rows.len() == graph.connections.len()).ok_or(EngineError::AnalysisWorker)?;
        let total = rows.iter().try_fold(0usize, |count, row| count.checked_add(row.get("windows")?.as_array()?.len()));
        if total.is_none_or(|n| n > MAX_PINNED_INTERVALS) {
            return Err(EngineError::AnalysisWorker);
        }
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
        let slices = solved.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let route = order.map(|order| route_by_duration(range, &slices, order)).transpose()?;
        let union_only;
        let union = if let Some(r) = &route {
            &r.coverage
        } else {
            union_only = intervals::combine(range, &slices)?;
            &union_only
        };
        let mut chain = json!({"objectId":id,"definition":graph,"sourceSetSha256":sources,"algorithm":"simultaneous-directed-paths-v1",
            "timeScale":"TAI","epochTai":report["epochTai"],"accuracy":"unverified","algorithmStatus":"unproved"});
        let identity = serde_json::to_vec(&chain).map_err(|_| EngineError::AnalysisWorker)?;
        chain["contextSha256"] = json!(hex_digest(&Sha256::digest(identity).into()));
        chain["strands"] = Value::Array(paths_out);
        chain["complete"] = intervals::series_json(&union.any);
        chain["gaps"] = intervals::series_json(&union.gaps);
        if let Some(r) = &route {
            chain["routing"] = routing_json(r, &chain["contextSha256"])?;
        }
        Ok((chain, route))
    })();
    function_result("engine::intervals::project_chain", || {
        json!({
            "input":{"object_id":id,"connections":graph.connections.len(),"order":order.map(|v|format!("{v:?}")),"time_scale":"TAI"},
            "output":{"total_ns":result.as_ref().ok().and_then(|(v,_)|v.pointer("/complete/totalNs"))},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Rebuild the complete chain from its supplied link windows before display.
/// The caller still checks the scenario revision and per-link source identity.
/// This consistency check never authenticates imported windows.
pub fn checked_chain_route(chain: &stkcraft_scenario::chain::Chain, output: &Value, order: DurationOrder) -> Result<DurationRoute, EngineError> {
    let result = (|| {
        // Reject unrelated projections before touching the route, including a
        // different view with the same object count and overlapping windows.
        if output.get("view") != Some(&json!(chain.timeline()?)) {
            return Err(EngineError::StaleAnalysis);
        }
        let (projection, route) = project_chain(chain.object_id, &chain.definition, output, Some(order))?;
        if output.get("chain") != Some(&projection) {
            return Err(EngineError::AnalysisWorker);
        }
        route.ok_or(EngineError::AnalysisWorker)
    })();
    function_result("engine::intervals::checked_chain_route", || {
        json!({
            "input":{"object_id":chain.object_id,"order":format!("{order:?}"),"time_scale":"TAI"},
            "output":{"segments":result.as_ref().ok().map(|r|r.steps.len())},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}
