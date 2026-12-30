//! Shared adapter for the in-memory access results used by the editor and
//! timeline.compute. No command accepts previously calculated rows as input.
use crate::*;
mod strand;
pub use stkcraft_compute_api::timeline::durations::{
    IntervalEnd, IntervalLimit, OrdinalSelection, checked_difference, checked_grouping, checked_time_offset, parse_duration_seconds,
    selected_difference, selected_intervals, selected_time_offset,
};
pub use stkcraft_compute_api::timeline::evidence::{BoundaryEvidence, WindowEvidence};
pub use stkcraft_compute_api::timeline::groups::{GapRule, GroupedIntervals, IntervalGroup};
pub use stkcraft_compute_api::timeline::transitions::difference::SourcePair;
pub use stkcraft_compute_api::timeline::transitions::extrema::IntervalSummary;
pub use stkcraft_compute_api::timeline::transitions::filter::{DurationFilter, Selected as DurationSelection};
pub use stkcraft_compute_api::timeline::transitions::gap_extrema::GapSummary;
pub use stkcraft_compute_api::timeline::transitions::offset::{TimeOffset, source_queries};
pub use stkcraft_compute_api::timeline::transitions::{Change, Coverage, Lane, Schedule, ScheduleRow, ScheduleStatus, Transitions};
use stkcraft_compute_api::timeline::transitions::{Input, Source};
use stkcraft_compute_api::timeline::{COINCIDENCE_ALGORITHM, INTERVAL_ALGORITHM, report_digest};
pub use stkcraft_report::intervals::{DurationOrder, DurationRoute, StrandGrid};
pub use stkcraft_report::intervals::{Operation, Series, Span, Table, combine};
use stkcraft_scenario::timeline::{MAX_PINNED_INTERVALS, MAX_TRACKS};
use stkcraft_trace::function_result;
pub use strand::{ChainFrame, ChainMode, ChainPlayback, checked_chain_analysis, checked_chain_playback, checked_chain_route};
pub(crate) use strand::{cursor_offset, project_chain};

/// Read machine values once. Never parse the formatted report columns.
pub fn windows_from_result(row: &Value) -> Option<Vec<(f64, f64)>> {
    let values = row.get("windows").and_then(Value::as_array);
    let parsed = (|| {
        let values = values?;
        if values.len() > MAX_PINNED_INTERVALS || row.get("count").is_some_and(|n| n.as_u64() != Some(values.len() as u64)) {
            return None;
        }
        let mut windows = Vec::with_capacity(values.len());
        for window in values {
            let a = window.get("startMinutes")?.as_f64()?;
            let b = window.get("endMinutes")?.as_f64()?;
            if !a.is_finite() || !b.is_finite() || b <= a || windows.last().is_some_and(|&(_, end)| end > a) {
                return None;
            }
            windows.push((a, b));
        }
        Some(windows)
    })();
    function_result("engine::intervals::windows_from_result", || {
        json!({"input":{"time_scale":"TAI","unit":"min","windows":values.map(Vec::len)},
        "output":{"count":parsed.as_ref().map(Vec::len)},"error":parsed.is_none()})
    });
    parsed
}

#[derive(Clone, Debug, PartialEq)]
pub struct Evidence {
    digest: String,
    range: (f64, f64),
    windows: Arc<[(f64, f64)]>,
    events: Arc<[WindowEvidence]>,
    revision: SceneRevision,
    from: u32,
    to: u32,
}

impl Evidence {
    /// Checked timing bounds in the same order as the original solve.
    /// Empty means no detected windows. No bound transfers to a combined interval.
    pub fn events(&self) -> &[WindowEvidence] {
        function_result("engine::intervals::Evidence::events", || {
            json!({"input":{"context_sha256":self.digest,"revision":self.revision.revision,"time_scale":"TAI"},
                "output":{"events":self.events.len(),"unit":"ns"}})
        });
        &self.events
    }

    /// Check the ordered endpoints and full analysis range for a UI result.
    /// The caller must separately check that the scene revision is still current.
    pub fn matches_source(&self, scene: &Scenario, from: &str, to: &str) -> bool {
        let ids = [from, to].map(|name| scene.object(name).map(|o| o.id()));
        let range = scene.analysis_minutes().ok();
        let matches = ids == [Some(self.from), Some(self.to)] && range == Some(self.range) && self.revision.timeline.first() == Some(&scene.epoch);
        function_result("engine::intervals::Evidence::matches_source", || {
            json!({"input":{"context_sha256":self.digest,"source_ids":ids,"range_min":range,"epoch_tai":scene.epoch.parts().ok()},
                "output":{"matches":matches},"error":(!matches).then_some("different_source_or_range")})
        });
        matches
    }

    /// Bind a new report to this solve without accepting cached windows as external input.
    pub fn context_sha256(&self) -> &str {
        function_result("engine::intervals::Evidence::context_sha256", || {
            json!({
                "input":{"from_id":self.from, "to_id":self.to,"revision":self.revision.revision},
                "output":{"context_sha256":self.digest}
            })
        });
        &self.digest
    }
}

/// Extract only metadata emitted by the access worker. A raw list of
/// intervals has no solve domain. Never use it to infer missing coverage.
pub fn evidence(row: &Value, revision: &SceneRevision) -> Option<Evidence> {
    let result = (|| {
        let ctx = row.get("stateContext")?;
        let digest = ctx.pointer("/access/contextSha256")?.as_str()?;
        let count = usize::try_from(row.get("count")?.as_u64()?).ok()?;
        let a = row.get("startMinutes")?.as_f64()?;
        let b = row.get("stopMinutes")?.as_f64()?;
        let [step, tol] = revision.sampling_bits.map(f64::from_bits);
        let [epoch, _, _] = revision.timeline;
        if count > MAX_PINNED_INTERVALS
            || ctx.get("eopSource")? != if revision.eop.is_some() { "provided" } else { "zero_default" }
            // Only the adaptive solve is eligible for an interactive timeline.
            // The shared replay check validates its algorithm and budget.
            || ctx.pointer("/access/search/mode")? != "adaptive"
            || ctx.pointer("/access/events")?.as_array()?.len() != count
            || row.get("windows")?.as_array()?.len() != count
            || row.get("stepSeconds")?.as_f64()? != step
            || row.get("toleranceSeconds")?.as_f64()? != tol
            || ctx.pointer("/access/stepSeconds")?.as_f64()? != step
            || ctx.pointer("/access/toleranceSeconds")?.as_f64()? != tol
            || ctx.get("loadedKernelSetSha256")? != &json!(revision.kernel_set_sha256())
            || ctx.get("eopSha256")? != &json!(revision.eop_sha256())
            || !a.is_finite()
            || !b.is_finite()
            || a >= b
        {
            return None;
        }
        // The same checked witnesses back native and Web displays. A digest
        // alone cannot establish the duration, filter indices or timing scope.
        let events = stkcraft_compute_api::timeline::evidence::checked_access_events(ctx, epoch, (a, b), digest)?;
        let windows = windows_from_result(row)?;
        if windows.iter().zip(&events).any(|(&(lo, hi), event)| (lo, hi) != (event.start.estimate_minutes, event.stop.estimate_minutes)) {
            return None;
        }
        let id = |path: &str| u32::try_from(ctx.pointer(path)?.as_u64()?).ok();
        Some(Evidence {
            digest: digest.into(),
            range: (a, b),
            windows: windows.into(),
            events: events.into(),
            revision: revision.clone(),
            from: id("/sources/0/objectId")?,
            to: id("/sources/1/objectId")?,
        })
    })();
    function_result("engine::intervals::evidence", || {
        json!({
            "input":{"revision":revision.revision,"time_scale":"TAI","frame":"ecef","count":row.get("count").and_then(Value::as_u64)},
            "output":result.as_ref().map(|s|json!({"from_id":s.from,"to_id":s.to,"range_minutes":s.range,"context_sha256":s.digest,"timing":BRACKET_MODEL})),
            "error":result.is_none()
        })
    });
    result
}

pub struct Track<'a> {
    pub proof: &'a Evidence,
    pub from: &'a str,
    pub to: &'a str,
    pub windows: &'a [(f64, f64)],
}

/// One directed hop. Distinct objects may share parents, but repeated
/// filters on the same counterpart must not inflate the threshold.
#[derive(Debug)]
pub struct Coincidence {
    pub anchor_id: u32,
    pub anchor_role: &'static str,
    pub minimum_objects: usize,
    pub member_ids: Vec<u32>,
    pub context_sha256: String,
    pub series: Series,
}

pub(crate) fn membership(pairs: &[(u32, u32)], anchor: u32, minimum: usize) -> Result<(&'static str, Vec<u32>), EngineError> {
    let result = (|| {
        if !(1..=MAX_TRACKS).contains(&pairs.len()) || anchor == 0 || pairs.iter().any(|&(a, b)| a == b || a == 0 || b == 0) {
            return Err(invalid_params("expected directed tracks with distinct endpoints"));
        }
        let role = if pairs.iter().all(|p| p.0 == anchor) {
            "from"
        } else if pairs.iter().all(|p| p.1 == anchor) {
            "to"
        } else {
            return Err(invalid_params("anchorId must be the same fromId or the same toId on every track"));
        };
        let mut ids: Vec<_> = pairs.iter().map(|&(a, b)| if a == anchor { b } else { a }).collect();
        ids.sort_unstable();
        ids.dedup();
        if !(1..=ids.len()).contains(&minimum) {
            return Err(invalid_params("minimumObjects exceeds the distinct member count or is zero"));
        }
        Ok((role, ids))
    })();
    function_result("engine::intervals::membership", || {
        json!({
            "input":{"pairs":pairs.get(..pairs.len().min(MAX_TRACKS)),"anchor_id":anchor,"minimum_objects":minimum},
            "output":result.as_ref().ok().map(|(role,ids)|json!({"anchor_role":role,"member_ids":ids})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Infer a shared endpoint only for an unambiguous group of at least two
/// members. A single pair can be queried explicitly in either direction.
pub fn common_anchor(rows: &[Track<'_>]) -> Option<u32> {
    let result = (|| {
        if !(2..=MAX_TRACKS).contains(&rows.len()) {
            return None;
        }
        let first = rows.first()?.proof;
        let pairs: Vec<_> = rows.iter().map(|r| (r.proof.from, r.proof.to)).collect();
        [first.from, first.to].into_iter().find(|a| membership(&pairs, *a, 2).is_ok())
    })();
    function_result("engine::intervals::common_anchor", || {
        json!({
            "input":{"tracks":rows.len()},"output":{"anchor_id":result},"error":result.is_none()
        })
    });
    result
}

/// Validate the source evidence and bind the directed query separately
/// from the order-independent set of access solves.
pub fn compare_members(engine: &Engine, rows: &[Track<'_>], anchor_id: u32, minimum_objects: usize) -> Result<Comparison, EngineError> {
    let result = analyze(engine, rows, Some((anchor_id, minimum_objects)));
    function_result("engine::intervals::compare_members", || {
        json!({
            "input":{"tracks":rows.len(),"anchor_id":anchor_id,"minimum_objects":minimum_objects,"time_scale":"TAI","frame":"ecef","revision":engine.scenario_revision},
            "output":result.as_ref().ok().and_then(|r|r.coincidence.as_ref()).map(|c|json!({"context_sha256":c.context_sha256,
                 "count":c.series.windows.len(),"total_seconds":c.series.total_seconds})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

#[derive(Debug)]
pub struct Comparison {
    pub coincidence: Option<Coincidence>,
    pub table: Table,
    pub transitions: Transitions,
    pub source_set_sha256: String,
    epoch: stkcraft_time::EpochParts,
    eop: &'static str,
    step: f64,
    tolerance: f64,
    sources: Vec<(u32, u32, String, u128)>,
    formula: Value,
}

pub fn compare(engine: &Engine, rows: &[Track<'_>]) -> Result<Comparison, EngineError> {
    let result = analyze(engine, rows, None);
    function_result("engine::intervals::compare", || {
        json!({
            "input":{"tracks":rows.len(),"revision":engine.scenario_revision,"time_scale":"TAI","frame":"ecef"},
            "output":result.as_ref().ok().map(|r|json!({"source_set_sha256":r.source_set_sha256,"gaps":r.table.gaps.windows.len()})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

fn analyze(engine: &Engine, rows: &[Track<'_>], query: Option<(u32, usize)>) -> Result<Comparison, EngineError> {
    let result: Result<Comparison, EngineError> = (|| {
        if !(1..=MAX_TRACKS).contains(&rows.len()) {
            return Err(invalid_params("expected pinned tracks"));
        }
        let scene = engine.require_scenario()?;
        let revision = engine.scene_revision().ok_or(EngineError::NoScenario)?;
        let range = scene.analysis_minutes()?;
        let mut sources = Vec::with_capacity(rows.len());
        for r in rows {
            let stamp = r.proof;
            if stamp.revision != revision || stamp.windows.as_ref() != r.windows || !stamp.matches_source(scene, r.from, r.to) {
                return Err(EngineError::StaleAnalysis);
            }
            sources.push((stamp.from, stamp.to, stamp.digest.clone()));
        }
        let epoch = scene.epoch.parts()?;
        let formula = formula_reference("access.interval.accumulate");
        if !formula["inputsSha256"].is_string() {
            return Err(EngineError::AnalysisWorker);
        }
        let (table, lane) = if let Some((anchor, minimum)) = query {
            let pairs: Vec<_> = sources.iter().map(|&(a, b, _)| (a, b)).collect();
            let (role, ids) = membership(&pairs, anchor, minimum)?;
            let tracks: Vec<_> = rows.iter().map(|r| (if r.proof.from == anchor { r.proof.to } else { r.proof.from }, r.windows)).collect();
            let (table, series) = stkcraft_report::intervals::combine_at_least(range, &tracks, minimum)?;
            (table, Some((anchor, minimum, role, ids, series)))
        } else {
            let spans: Vec<_> = rows.iter().map(|r| r.windows).collect();
            (stkcraft_report::intervals::combine(range, &spans)?, None)
        };
        // Bind each total before sorting. Display order, zoom and visibility
        // must leave both the source set and the aggregation identity intact.
        if table.track_totals_ns.len() != sources.len() {
            return Err(EngineError::AnalysisWorker);
        }
        let mut sources: Vec<_> = sources.into_iter().zip(&table.track_totals_ns).map(|((a, b, s), &ns)| (a, b, s, ns)).collect();
        sources.sort_unstable();
        let identity = serde_json::to_vec(&(epoch, range, &sources, &formula)).map_err(|_| invalid_params("interval identity"))?;
        let source_set_sha256 = report_digest(&identity, false).ok_or_else(|| invalid_params("interval identity size"))?;
        let coincidence = if let Some((anchor_id, minimum_objects, anchor_role, member_ids, series)) = lane {
            let identity = serde_json::to_vec(&(&source_set_sha256, anchor_id, anchor_role, minimum_objects, &member_ids))
                .map_err(|_| invalid_params("coincidence identity"))?;
            let context_sha256 = report_digest(&identity, true).ok_or_else(|| invalid_params("coincidence identity size"))?;
            Some(Coincidence { anchor_id, anchor_role, minimum_objects, member_ids, context_sha256, series })
        } else {
            None
        };
        let inputs: Vec<_> = rows
            .iter()
            .map(|r| Input {
                source: Source { from_id: r.proof.from, to_id: r.proof.to, context_sha256: r.proof.digest.clone() },
                events: &r.proof.events,
            })
            .collect();
        let transitions = Transitions::check(scene.epoch, range, &inputs, query).ok_or(EngineError::AnalysisWorker)?;
        // Verify every boundary against the checked solves before publishing
        // the batch. The source-set hash alone does not bind derived rows.
        if !transitions.matches(Lane::Any, table.any.windows.iter().copied())
            || !transitions.matches(Lane::All, table.all.windows.iter().copied())
            || !transitions.matches(Lane::Gaps, table.gaps.windows.iter().copied())
            || coincidence.as_ref().is_some_and(|c| !transitions.matches(Lane::Coincidence, c.series.windows.iter().copied()))
        {
            return Err(EngineError::AnalysisWorker);
        }
        Ok(Comparison {
            transitions,
            coincidence,
            table,
            source_set_sha256,
            formula,
            epoch,
            eop: eop_source(scene),
            step: scene.access.step_seconds,
            tolerance: scene.access.tolerance_seconds,
            sources,
        })
    })();
    function_result("engine::intervals::analyze", || {
        json!({"input":{"query":query,"algorithm":INTERVAL_ALGORITHM,"tracks":rows.len(),"revision":engine.scenario_revision,"time_scale":"TAI","frame":"ecef"},
        "output":result.as_ref().ok().map(|r|json!({"source_set_sha256":r.source_set_sha256,"gaps":r.table.gaps.windows.len(),"transitions_checked":true})),
        "error":result.as_ref().err().map(error_class)})
    });
    result
}

/// Shared timeline and chain representation. Exact TAI offsets remain decimal strings.
pub fn series_json(s: &Series) -> Value {
    let windows: Vec<_> = s
        .windows
        .iter()
        .zip(&s.spans)
        .enumerate()
        .map(|(i, (&(a, b), span))| {
            json!({
                "number":i+1,"startMinutes":a,"endMinutes":b,"durationSeconds":span.duration_ns as f64/1e9,
                "startOffsetNs":span.start_ns.to_string(),"endOffsetNs":span.end_ns.to_string(),"durationNs":span.duration_ns.to_string()
            })
        })
        .collect();
    let value = json!({"count":s.windows.len(),"totalSeconds":s.total_seconds,"totalNs":s.total_ns.to_string(),"longestNumber":s.longest.map(|v|v+1),"windows":windows});
    function_result(
        "engine::intervals::series_json",
        || json!({"input":{"windows":s.windows.len(),"time_scale":"TAI","unit":"ns"},"output":{"count":value.get("count"),"total_ns":s.total_ns.to_string()}}),
    );
    value
}

impl Comparison {
    pub fn series(&self, op: Operation) -> &Series {
        let series = match op {
            Operation::Any => &self.table.any,
            Operation::All => &self.table.all,
            Operation::Gaps => &self.table.gaps,
        };
        function_result("engine::intervals::Comparison::series", || {
            json!({"input":{"operation":format!("{op:?}"),"algorithm":INTERVAL_ALGORITHM,"source_set_sha256":self.source_set_sha256},
            "output":{"count":series.windows.len(),"total_seconds":series.total_seconds,"total_ns":series.total_ns.to_string()}})
        });
        series
    }

    pub fn as_json(&self) -> Value {
        let encode = series_json;
        let sources: Vec<_> =
            self.sources.iter().map(|(a, b, s, ns)| json!({"fromId":a,"toId":b,"contextSha256":s,"totalNs":ns.to_string()})).collect();
        let table = &self.table;
        let mut value = json!({"algorithm":INTERVAL_ALGORITHM,"spanNs":table.span_ns.to_string(),
            "timing":{"unit":"ns","encoding":"decimalString","offsetOrigin":"epochTai","algorithmStatus":"unproved","formula":self.formula},
            "accuracy":"unverified","timeScale":"TAI","epochTai":self.epoch,
            "sourceSetSha256":self.source_set_sha256,"sources":sources,"trackCount":table.count,"eopSource":self.eop,
            "stepSeconds":self.step,"toleranceSeconds":self.tolerance,"startMinutes":table.range.0,"stopMinutes":table.range.1,
            "any":encode(&table.any),"all":encode(&table.all),"gaps":encode(&table.gaps)});
        if let Some(c) = &self.coincidence {
            let mut lane = encode(&c.series);
            lane["algorithm"] = json!(COINCIDENCE_ALGORITHM);
            lane["anchorId"] = json!(c.anchor_id);
            lane["anchorRole"] = json!(c.anchor_role);
            lane["minimumObjects"] = json!(c.minimum_objects);
            lane["memberIds"] = json!(c.member_ids);
            lane["contextSha256"] = json!(c.context_sha256);
            value["coincidence"] = lane;
        }
        function_result("engine::intervals::Comparison::as_json", || {
            json!({"input":{"source_set_sha256":self.source_set_sha256,"time_scale":"TAI"},
            "output":{"coincidence_sha256":self.coincidence.as_ref().map(|c|&c.context_sha256),"tracks":table.count,"span_ns":table.span_ns.to_string(),"any":table.any.windows.len(),"all":table.all.windows.len(),"gaps":table.gaps.windows.len()}})
        });
        value
    }

    /// A separately selected lane has its own schema. A zero-window result
    /// retains the query identity in a summary row with blank event fields.
    pub fn coincidence_csv(&self) -> Option<String> {
        use std::fmt::Write;
        let result=self.coincidence.as_ref().map(|c|{
            let ids=c.member_ids.iter().map(u32::to_string).collect::<Vec<_>>().join("|");
            let mut csv=String::from("series,number,startMinutes,endMinutes,durationSeconds,anchorId,anchorRole,minimumObjects,memberIds,count,totalSeconds,analysisStartMinutes,analysisStopMinutes,epochTaiSeconds,epochTaiNanoseconds,stepSeconds,toleranceSeconds,eopSource,sourceSetSha256,contextSha256,algorithm,accuracy,startOffsetNs,endOffsetNs,durationNs,totalNs,spanNs,accumulateInputsSha256\n");
            let meta=format!("{},{},{},{ids},{},{},{},{},{},{},{},{},{},{},{},{COINCIDENCE_ALGORITHM},unverified",c.anchor_id,c.anchor_role,c.minimum_objects,c.series.windows.len(),c.series.total_seconds,self.table.range.0,self.table.range.1,self.epoch.seconds,self.epoch.nanoseconds,self.step,self.tolerance,self.eop,self.source_set_sha256,c.context_sha256);
            let totals=format!("{},{},{}",c.series.total_ns,self.table.span_ns,self.formula["inputsSha256"].as_str().unwrap_or_default());
            if c.series.windows.is_empty(){let _=writeln!(csv,"coincidence,,,,,{meta},,,,{totals}");}
            for (i,(&(a,b),span)) in c.series.windows.iter().zip(&c.series.spans).enumerate(){
                let _=writeln!(csv,"coincidence,{},{a},{b},{},{meta},{},{},{},{totals}",i+1,span.duration_ns as f64/1e9,span.start_ns,span.end_ns,span.duration_ns);
            }
            csv
        });
        function_result("engine::intervals::Comparison::coincidence_csv", || {
            json!({
                "input":{"time_scale":"TAI","context_sha256":self.coincidence.as_ref().map(|c|&c.context_sha256)},
                "output":{"bytes":result.as_ref().map(String::len),"total_ns":self.coincidence.as_ref().map(|c|c.series.total_ns.to_string())},"error":result.is_none()
            })
        });
        result
    }

    /// Constant ASCII labels and numeric values only. No user-controlled
    /// strings, localized cells, spreadsheet formulas or reformatted times.
    pub fn to_csv(&self) -> String {
        use std::fmt::Write;
        let mut csv = String::from(
            "series,number,startMinutes,endMinutes,durationSeconds,trackCount,analysisStartMinutes,analysisStopMinutes,epochTaiSeconds,epochTaiNanoseconds,stepSeconds,toleranceSeconds,eopSource,sourceSetSha256,accuracy,startOffsetNs,endOffsetNs,durationNs,totalNs,spanNs,accumulateInputsSha256,algorithm\n",
        );
        let t = &self.table;
        let mut rows = 0;
        for (kind, s) in [("any", &t.any), ("all", &t.all), ("gaps", &t.gaps)] {
            for (i, (&(a, b), span)) in s.windows.iter().zip(&s.spans).enumerate() {
                let _ = writeln!(
                    csv,
                    "{kind},{},{a},{b},{},{},{},{},{},{},{},{},{},{},unverified,{},{},{},{},{},{},{INTERVAL_ALGORITHM}",
                    i + 1,
                    span.duration_ns as f64 / 1e9,
                    t.count,
                    t.range.0,
                    t.range.1,
                    self.epoch.seconds,
                    self.epoch.nanoseconds,
                    self.step,
                    self.tolerance,
                    self.eop,
                    self.source_set_sha256,
                    span.start_ns,
                    span.end_ns,
                    span.duration_ns,
                    s.total_ns,
                    t.span_ns,
                    self.formula["inputsSha256"].as_str().unwrap_or_default()
                );
                rows += 1;
            }
        }
        function_result("engine::intervals::Comparison::to_csv", || {
            json!({"input":{"source_set_sha256":self.source_set_sha256,"time_scale":"TAI"},
            "output":{"rows":rows,"bytes":csv.len(),"span_ns":t.span_ns.to_string()}})
        });
        csv
    }
}
