//! All tracks share one scene snapshot. A failure discards the entire batch.
use crate::*;
use serde::Deserialize;
use stkcraft_scenario::timeline::{MAX_PINNED_INTERVALS, TimelineView};
use stkcraft_trace::function_result;

pub(crate) fn cmd_timeline_list(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let r = engine.require_scenario().map(|s| json!({"views":s.timeline_views()}));
    function_result(
        "engine::cmd_timeline_list",
        || json!({"input":{"revision":engine.scenario_revision},"output":{"views":r.as_ref().ok().and_then(|v|v.get("views")?.as_array()).map(Vec::len)},"error":r.as_ref().err().map(error_class)}),
    );
    r
}

pub(crate) fn cmd_timeline_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let r = (|| {
        let view = TimelineView::deserialize(params.get("view").filter(|v| v.is_object()).ok_or_else(|| invalid_params("expected view object"))?)
            .map_err(|_| invalid_params("invalid timeline view"))?;
        let scene = engine.require_scenario_mut()?;
        scene.set_timeline_view(view)?;
        Ok(json!({"count":scene.timeline_views().len()}))
    })();
    function_result(
        "engine::cmd_timeline_set",
        || json!({"input":{"tracks":params.pointer("/view/tracks").and_then(Value::as_array).map(Vec::len)},"output":r.as_ref().ok(),"error":r.as_ref().err().map(error_class)}),
    );
    r
}

pub(crate) fn cmd_timeline_remove(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = params.get("name").and_then(Value::as_str);
    let r = (|| {
        let scene = engine.require_scenario_mut()?;
        scene.remove_timeline_view(name.ok_or_else(|| invalid_params("missing view name"))?)?;
        Ok(json!({"count":scene.timeline_views().len()}))
    })();
    function_result(
        "engine::cmd_timeline_remove",
        || json!({"input":{"name_bytes":name.map(str::len)},"output":r.as_ref().ok(),"error":r.as_ref().err().map(error_class)}),
    );
    r
}

pub(crate) fn cmd_timeline_compute(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    compute_timeline(engine, params, None)
}

/// Both commands use this traced boundary. A transient projection must never shadow
/// a saved timeline of the same name or mutate the project to run a read-only query.
pub(super) fn compute_timeline(engine: &mut Engine, params: &Value, projected: Option<TimelineView>) -> Result<Value, EngineError> {
    let transient = projected.is_some();
    let name = params.get("name").and_then(Value::as_str);
    let anchor = params.get("anchorId").and_then(Value::as_u64);
    let minimum = params.get("minimumObjects").and_then(Value::as_u64);
    let transitions = params.get("includeTransitions").map_or(Some(false), Value::as_bool);
    let gaps = params.get("includeGapExtrema").map_or(Some(false), Value::as_bool);
    let extrema = params.get("includeIntervalExtrema").map_or(Some(false), Value::as_bool);
    let mut windows = 0_usize;
    let r = (|| {
        let include = transitions.ok_or_else(|| invalid_params("expected boolean includeTransitions"))?;
        let extrema = extrema.ok_or_else(|| invalid_params("expected boolean includeIntervalExtrema"))?;
        let gaps = gaps.ok_or_else(|| invalid_params("expected boolean includeGapExtrema"))?;
        if gaps && !include {
            return Err(invalid_params("gap extrema require includeTransitions true for boundary evidence"));
        }
        if extrema && !include {
            return Err(invalid_params("interval extrema require includeTransitions true for boundary evidence"));
        }
        let filter = intervals::DurationFilter::from_params(params).map_err(invalid_params)?;
        let limit = intervals::IntervalLimit::from_params(params).map_err(invalid_params)?;
        let grouping = intervals::GapRule::from_params(params).map_err(invalid_params)?;
        let (pair, shift) = intervals::source_queries(params).map_err(invalid_params)?;
        if shift.is_some() && !include {
            return Err(invalid_params("fixed offsets require includeTransitions true for original boundaries"));
        }
        if pair.is_some() && !include {
            return Err(invalid_params("source differences require includeTransitions true for boundary evidence"));
        }
        let scene = engine.require_scenario()?;
        let view = match projected {
            Some(view) => {
                view.validate(scene)?;
                view
            }
            None => {
                scene.timeline_views().iter().find(|v| Some(v.name.as_str()) == name).ok_or_else(|| invalid_params("unknown timeline view"))?.clone()
            }
        };
        if (pair.is_some() || shift.is_some())
            && ["leftSource", "rightSource", "offsetSource"]
                .iter()
                .any(|key| params.get(key).and_then(Value::as_u64).is_some_and(|n| n > view.tracks.len() as u64))
        {
            return Err(invalid_params("source number outside this timeline view"));
        }
        let query = if params.get("anchorId").is_some() || params.get("minimumObjects").is_some() {
            let anchor = anchor.and_then(|v| u32::try_from(v).ok()).ok_or_else(|| invalid_params("expected integer anchorId"))?;
            let minimum = minimum.and_then(|v| usize::try_from(v).ok()).ok_or_else(|| invalid_params("expected integer minimumObjects"))?;
            // Reject ambiguous groups before starting any access worker.
            let endpoints: Vec<_> = view.tracks.iter().map(|t| (t.from_id, t.to_id)).collect();
            intervals::membership(&endpoints, anchor, minimum)?;
            Some((anchor, minimum))
        } else {
            None
        };
        let names: std::collections::HashMap<_, _> = scene.objects().into_iter().map(|o| (o.id(), o.name())).collect();
        let resolve = |id: u32| {
            names
                .get(&id)
                .copied()
                .filter(|n| scene.object(n).is_some_and(|o| o.id() == id))
                .ok_or_else(|| invalid_params("unresolved timeline endpoint"))
        };
        let mut requests = Vec::new();
        for t in &view.tracks {
            requests.push(json!({"from":resolve(t.from_id)?,"to":resolve(t.to_id)?,"constraints":t.filters.constraints()}));
        }
        let revision = engine.scene_revision().ok_or(EngineError::NoScenario)?;
        let mut tracks = Vec::new();
        let mut inputs = Vec::new();
        for request in requests {
            let row = cmd_access_compute(engine, &request)?;
            let n = row.get("windows").and_then(Value::as_array).ok_or_else(|| invalid_params("missing timeline results"))?.len();
            // Bound the aggregate result even when every individual access is within budget.
            windows = windows
                .checked_add(n)
                .filter(|total| *total <= MAX_PINNED_INTERVALS)
                .ok_or_else(|| invalid_params("timeline window limit exceeded"))?;
            let proof = intervals::evidence(&row, &revision).ok_or(EngineError::AnalysisWorker)?;
            let values = intervals::windows_from_result(&row).ok_or(EngineError::AnalysisWorker)?;
            inputs.push((proof, values));
            tracks.push(row);
        }
        let rows = inputs
            .iter()
            .zip(&tracks)
            .map(|((proof, values), row)| {
                Ok(intervals::Track { proof, from: string_param(row, "from")?, to: string_param(row, "to")?, windows: values })
            })
            .collect::<Result<Vec<_>, EngineError>>()?;
        let report = match query {
            Some((anchor, minimum)) => intervals::compare_members(engine, &rows, anchor, minimum)?,
            None => intervals::compare(engine, &rows)?,
        };
        let mut response = json!({"view":view,"count":tracks.len()});
        response["intervalReport"] = report.as_json();
        if let Some(ref pair) = pair {
            response["intervalReport"]["difference"] = report
                .transitions
                .difference(pair, &report.source_set_sha256)
                .ok_or_else(|| invalid_params("source pair mismatch, check the complete timeline and sourceSetSha256"))?;
        }
        if let Some(ref query) = shift {
            response["intervalReport"]["fixedTimeOffset"] = report
                .transitions
                .fixed_time_offset(query, &report.source_set_sha256)
                .ok_or_else(|| invalid_params("invalid fixed offset, check sourceSetSha256 and signed nanosecond overflow"))?;
        }
        let coincidence = report.coincidence.as_ref().map(|c| c.context_sha256.as_str());
        if gaps {
            response["intervalReport"]["gapExtrema"] =
                report.transitions.gap_extrema(&report.source_set_sha256, coincidence).ok_or(EngineError::AnalysisWorker)?;
        }
        if extrema {
            response["intervalReport"]["intervalExtrema"] =
                report.transitions.interval_extrema(&report.source_set_sha256, coincidence).ok_or(EngineError::AnalysisWorker)?;
        }
        if let Some(filter) = filter {
            response["intervalReport"]["durationSelection"] =
                report.transitions.duration_selection(filter, &report.source_set_sha256, coincidence).ok_or(EngineError::AnalysisWorker)?;
        }
        if let Some(limit) = limit {
            response["intervalReport"]["ordinalSelection"] =
                report.transitions.ordinal_selection(limit, filter, &report.source_set_sha256, coincidence).ok_or(EngineError::AnalysisWorker)?;
        }
        if let Some(rule) = grouping {
            response["intervalReport"]["gapGrouping"] =
                report.transitions.gap_grouping(rule, filter, limit, &report.source_set_sha256, coincidence).ok_or(EngineError::AnalysisWorker)?;
        }
        if include {
            response["intervalReport"]["transitions"] = report.transitions.as_json();
        }
        response["tracks"] = Value::Array(tracks);
        // Scheduling, pair and group indexes can add payload even with no bridges. Reject the
        // whole oversized result here so direct and remote callers agree.
        if grouping.is_some() || pair.is_some() || shift.is_some() || extrema || gaps {
            stkcraft_compute_api::remote::encode(&response, stkcraft_compute_api::MAX_RESPONSE_BYTES)
                .map_err(|_| invalid_params("indexed timeline exceeds the response budget"))?;
        }
        Ok(response)
    })();
    function_result(if transient { "engine::compute_timeline" } else { "engine::cmd_timeline_compute" }, || {
        json!({"input":{"name_bytes":name.map(str::len),"anchor_id":anchor,"minimum_objects":minimum,"include_transitions":transitions,"include_interval_extrema":extrema,"include_gap_extrema":gaps,"offset_source":params.get("offsetSource").and_then(Value::as_u64),"offset_ns":params.get("timeOffsetNs").and_then(Value::as_str).filter(|v|v.len()<=40).and_then(|v|v.parse::<i128>().ok()).map(|n|n.to_string()),"left_source":params.get("leftSource").and_then(Value::as_u64),"right_source":params.get("rightSource").and_then(Value::as_u64),"has_source_pin":params.get("expectedSourceSetSha256").is_some(),"revision":engine.scenario_revision,"time_scale":"TAI","frame":"ECEF"},
        "filter":{"keep_at_least":params.get("keepGapsAtLeastNs").is_some(),"keep_at_most":params.get("keepGapsAtMostNs").is_some(),"first":params.get("firstIntervals").and_then(Value::as_u64),"last":params.get("lastIntervals").and_then(Value::as_u64),"minimum_ns_present":params.get("minimumDurationNs").is_some(),"maximum_ns_present":params.get("maximumDurationNs").is_some()},
        "output":{"tracks":r.as_ref().ok().and_then(|v|v.get("count")),"windows":windows,"gap_extrema_sha256":r.as_ref().ok().and_then(|v|v.pointer("/intervalReport/gapExtrema/contextSha256")),"extrema_sha256":r.as_ref().ok().and_then(|v|v.pointer("/intervalReport/intervalExtrema/contextSha256")),"offset_sha256":r.as_ref().ok().and_then(|v|v.pointer("/intervalReport/fixedTimeOffset/contextSha256")),"difference_sha256":r.as_ref().ok().and_then(|v|v.pointer("/intervalReport/difference/contextSha256")),"gap_sha256":r.as_ref().ok().and_then(|v|v.pointer("/intervalReport/gapGrouping/contextSha256")),"ordinal_sha256":r.as_ref().ok().and_then(|v|v.pointer("/intervalReport/ordinalSelection/contextSha256")),"selection_sha256":r.as_ref().ok().and_then(|v|v.pointer("/intervalReport/durationSelection/contextSha256")),
            "coincidence_sha256":r.as_ref().ok().and_then(|v|v.pointer("/intervalReport/coincidence/contextSha256"))},"error":r.as_ref().err().map(error_class)})
    });
    r
}
