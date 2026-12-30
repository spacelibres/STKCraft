//! One projection for local, background and display-time chain analysis.
use super::*;
use stkcraft_report::intervals::{SampledRoute, analyze_duration};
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

fn sampling_json(view: &SampledRoute, routing: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        if view.steps.len() != view.spans.len() || view.steps.len() != view.valid_until_ns.len() {
            return Err(EngineError::AnalysisWorker);
        }
        let samples = view
            .samples
            .iter()
            .map(|s| {
                json!({
                    "offsetNs":s.offset_ns.to_string(),"regular":s.regular,"strandEdge":s.edge,
                    "segmentNumber":s.step.map(|v|v+1),
                    "rankedStrands":s.ranked.iter().map(|v|v+1).collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        let segments = view
            .steps
            .iter()
            .zip(&view.spans)
            .zip(&view.valid_until_ns)
            .enumerate()
            .map(|(i, ((step, span), until))| {
                json!({"number":i+1,"strandNumber":step.strand+1,"windowNumber":step.window+1,
                "startOffsetNs":span.start_ns.to_string(),"endOffsetNs":span.end_ns.to_string(),
                "validUntilNs":until.to_string(),"handover":step.handover})
            })
            .collect::<Vec<_>>();
        let mut value = json!({
            "algorithm":"sampled-strand-duration-v1","routingSha256":routing,
            "timeScale":"TAI","boundary":"[start,end)","originOffsetNs":view.origin_ns.to_string(),
            "stepNs":view.grid.step_ns.to_string(),"includeStrandEdges":view.grid.include_edges,
            "regularCount":view.regular_count,"count":samples.len(),"samples":samples,"segments":segments,
            "validNs":view.valid_ns.to_string(),"expiredNs":view.expired_ns.to_string(),"missedNs":view.missed_ns.to_string(),
            "theorem":"Stkcraft.strand_sampling","proofSha256":stkcraft_mathlib::SAMPLING_PROOF_SHA256,
            "algorithmStatus":"unproved"
        });
        let bytes = serde_json::to_vec(&value).map_err(|_| EngineError::AnalysisWorker)?;
        value["samplingSha256"] = json!(hex_digest(&Sha256::digest(bytes).into()));
        Ok(value)
    })();
    function_result("engine::intervals::sampling_json", || {
        json!({
            "input":{"step_ns":view.grid.step_ns.to_string(),"time_scale":"TAI","edges":view.grid.include_edges,"samples":view.samples.len()},
            "output":{"sha256":result.as_ref().ok().and_then(|s|s.get("samplingSha256"))},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn project_chain(
    id: u32,
    graph: &ChainDefinition,
    output: &Value,
    order: Option<DurationOrder>,
    grid: Option<StrandGrid>,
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
        let route = order.map(|order| analyze_duration(range, &slices, order, grid)).transpose()?;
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
            if let Some(view) = &r.sampling {
                chain["sampling"] = sampling_json(view, &chain["routing"]["routingSha256"])?;
            }
        }
        Ok((chain, route))
    })();
    function_result("engine::intervals::project_chain", || {
        json!({
            "input":{"object_id":id,"connections":graph.connections.len(),"order":order.map(|v|format!("{v:?}")),"time_scale":"TAI","step_ns":grid.map(|g|g.step_ns.to_string()),"edges":grid.map(|g|g.include_edges)},
            "output":{"total_ns":result.as_ref().ok().and_then(|(v,_)|v.pointer("/complete/totalNs"))},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

#[test]
fn sampled_export_rejects_unpaired_steps_and_spans() {
    let grid = StrandGrid { step_ns: 60_000_000_000, include_edges: false };
    let mut s = analyze_duration((0., 1.), &[&[(0., 1.)]], DurationOrder::Longest, Some(grid)).unwrap().sampling.unwrap();
    let digest = json!("1".repeat(64));
    assert!(sampling_json(&s, &digest).is_ok());
    s.valid_until_ns.clear();
    assert!(sampling_json(&s, &digest).is_err());
}

/// Rebuild the complete chain from its supplied link windows before display.
/// The caller still checks the scenario revision and per-link source identity.
/// This consistency check never authenticates imported windows.
pub fn checked_chain_route(chain: &stkcraft_scenario::chain::Chain, output: &Value, order: DurationOrder) -> Result<DurationRoute, EngineError> {
    let result = checked_chain_analysis(chain, output, order, None);
    function_result("engine::intervals::checked_chain_route", || {
        json!({
            "input":{"object_id":chain.object_id,"order":format!("{order:?}"),"time_scale":"TAI"},
            "output":{"segments":result.as_ref().ok().map(|r|r.steps.len())},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Check the submitted policy and sample grid independently of response
/// metadata. Callers must still check the scene revision and source identities.
pub fn checked_chain_analysis(
    chain: &stkcraft_scenario::chain::Chain,
    output: &Value,
    order: DurationOrder,
    grid: Option<StrandGrid>,
) -> Result<DurationRoute, EngineError> {
    let result = (|| {
        // Reject unrelated projections before touching the route, including a
        // different view with the same object count and overlapping windows.
        if output.get("view") != Some(&json!(chain.timeline()?)) {
            return Err(EngineError::StaleAnalysis);
        }
        let (projection, route) = project_chain(chain.object_id, &chain.definition, output, Some(order), grid)?;
        if output.get("chain") != Some(&projection) {
            return Err(EngineError::AnalysisWorker);
        }
        route.ok_or(EngineError::AnalysisWorker)
    })();
    function_result("engine::intervals::checked_chain_analysis", || {
        json!({
            "input":{"object_id":chain.object_id,"order":format!("{order:?}"),"time_scale":"TAI","step_ns":grid.map(|g|g.step_ns.to_string()),"edges":grid.map(|g|g.include_edges)},
            "output":{"segments":result.as_ref().ok().map(|r|r.steps.len())},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}
