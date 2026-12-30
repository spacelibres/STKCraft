//! Shared projection from bounded, completed link windows. No mission I/O or event search.
//! The caller checks the project revision, command parameters and evidence for each leg.
use crate::intervals::{self, DurationRoute, SampledRoute, Series, Span, analyze_duration};
pub use crate::intervals::{DurationOrder, StrandGrid};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_scenario::{chain::ChainDefinition, timeline::MAX_PINNED_INTERVALS};
use stkcraft_trace::function_result;

#[derive(Debug, thiserror::Error)]
pub enum ProjectionError {
    #[error("invalid chain parameter: {0}")]
    Parameter(&'static str),
    #[error("unusable chain projection")]
    Invalid,
    #[error("chain differs from the requested view")]
    Stale,
    #[error(transparent)]
    Scenario(#[from] stkcraft_scenario::ScenarioError),
    #[error(transparent)]
    Report(#[from] crate::ReportError),
}

impl ProjectionError {
    // Used only by the trace closures below. Never include messages derived from project data.
    fn class(&self) -> &'static str {
        match self {
            Self::Parameter(_) => "parameter",
            Self::Invalid => "invalid",
            Self::Stale => "stale",
            Self::Scenario(_) => "scenario",
            Self::Report(_) => "report",
        }
    }
}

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
    function_result("report::chain::windows_from_result", || {
        json!({"input":{"time_scale":"TAI","unit":"min","windows":values.map(Vec::len)},
        "output":{"count":parsed.as_ref().map(Vec::len)},"error":parsed.is_none()})
    });
    parsed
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
        "report::chain::series_json",
        || json!({"input":{"windows":s.windows.len(),"time_scale":"TAI","unit":"ns"},"output":{"count":value.get("count"),"total_ns":s.total_ns.to_string()}}),
    );
    value
}

/// Source for animated links. All modes use exactly the same analyzed windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainMode {
    All,
    Continuous,
    Sampled,
}

/// Zero-based strand indices and unique, directed object ID pairs. An expired
/// sample is reported separately. It never contributes a drawable connection.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ChainFrame {
    pub strands: Vec<usize>,
    pub links: Vec<(u32, u32)>,
    pub expired: Option<usize>,
}

/// Construct only through checked_chain_playback. Keep the routing table and
/// complete strand windows together even when callers reorder their displays.
#[derive(Debug)]
pub struct ChainPlayback {
    route: DurationRoute,
    paths: Vec<(Vec<u32>, Series)>,
}

pub fn cursor_offset(value: &Value) -> Result<i128, ProjectionError> {
    let offset = value
        .as_str()
        .filter(|s| (1..=40).contains(&s.len()))
        .and_then(|s| s.parse::<i128>().ok().filter(|n| n.to_string() == s))
        .ok_or(ProjectionError::Parameter("expected canonical signed decimal cursorOffsetNs"));
    function_result("report::chain::cursor_offset", || {
        json!({"input":{"bytes":value.as_str().map(str::len)},
        "output":{"offset_ns":offset.as_ref().ok().map(i128::to_string),"time_scale":"TAI"},"error":offset.is_err()})
    });
    offset
}

impl ChainPlayback {
    pub fn into_route(self) -> DurationRoute {
        function_result(
            "report::chain::ChainPlayback::into_route",
            || json!({"input":{"paths":self.paths.len()},"output":{"steps":self.route.steps.len()}}),
        );
        self.route
    }

    pub fn project_frame(&self, t: i128) -> Result<Value, ProjectionError> {
        let result = (|| {
            let tick = |m: f64| stkcraft_time::TimeSpan::from_seconds_f64(m * 60.).map(|s| s.as_nanoseconds()).map_err(|_| ProjectionError::Invalid);
            let (a, b) = self.route.coverage.range;
            if t < tick(a)? || t > tick(b)? {
                return Err(ProjectionError::Parameter("cursorOffsetNs outside analysis range"));
            }
            let encode = |mode| {
                let f = self.frame_at_ns(t, mode).ok_or(ProjectionError::Invalid)?;
                Ok::<_, ProjectionError>(json!({"strandNumbers":f.strands.iter().map(|i|i+1).collect::<Vec<_>>(),
                    "links":f.links.iter().map(|&(from,to)|json!({"fromId":from,"toId":to})).collect::<Vec<_>>(),
                    "expiredStrandNumber":f.expired.map(|i|i+1)}))
            };
            let mut frame = json!({"offsetNs":t.to_string(),"timeScale":"TAI","boundary":"[start,end)",
                "theorem":"Stkcraft.strand_frame","proofSha256":stkcraft_mathlib::FRAME_PROOF_SHA256,
                "all":encode(ChainMode::All)?,"continuous":encode(ChainMode::Continuous)?});
            if self.route.sampling.is_some() {
                frame["sampled"] = encode(ChainMode::Sampled)?;
            }
            Ok(frame)
        })();
        function_result("report::chain::ChainPlayback::project_frame", || {
            json!({"input":{"offset_ns":t.to_string(),"time_scale":"TAI"},
            "output":{"links":result.as_ref().ok().and_then(|v|v.pointer("/all/links")?.as_array()).map(Vec::len)},
            "error":result.as_ref().err().map(ProjectionError::class)})
        });
        result
    }

    pub fn route(&self) -> &DurationRoute {
        function_result("report::chain::ChainPlayback::route", || {
            json!({"input":{"paths":self.paths.len()},
            "output":{"decisions":self.route.steps.len(),"sampled":self.route.sampling.is_some()}})
        });
        &self.route
    }

    /// Signed TAI nanoseconds relative to the analysis epoch. None indicates
    /// unavailable sampling or inconsistent internal data. A gap is an empty
    /// frame. The bounds checked when building the graph limit paths and edges.
    pub fn frame_at_ns(&self, t: i128, mode: ChainMode) -> Option<ChainFrame> {
        let containing = |spans: &[Span]| {
            let i = spans.partition_point(|s| s.end_ns <= t);
            spans.get(i).filter(|s| s.start_ns <= t && t < s.end_ns).map(|_| i)
        };
        let result = (|| {
            let mut frame = ChainFrame::default();
            match mode {
                ChainMode::All => {
                    for (i, (_, series)) in self.paths.iter().enumerate() {
                        if containing(&series.spans).is_some() {
                            frame.strands.push(i);
                        }
                    }
                }
                ChainMode::Continuous => {
                    if let Some(i) = containing(&self.route.service.spans) {
                        frame.strands.push(self.route.steps.get(i)?.strand);
                    }
                }
                ChainMode::Sampled => {
                    let sampled = self.route.sampling.as_ref()?;
                    if let Some(i) = containing(&sampled.spans) {
                        let strand = sampled.steps.get(i)?.strand;
                        // A later window on the same path cannot revive an old decision.
                        if t < *sampled.valid_until_ns.get(i)? {
                            frame.strands.push(strand);
                        } else {
                            frame.expired = Some(strand);
                        }
                    }
                }
            }
            for &i in &frame.strands {
                let (nodes, series) = self.paths.get(i)?;
                containing(&series.spans)?;
                for (&a, &b) in nodes.iter().zip(nodes.iter().skip(1)) {
                    if !frame.links.contains(&(a, b)) {
                        frame.links.push((a, b));
                    }
                }
            }
            Some(frame)
        })();
        function_result("report::chain::ChainPlayback::frame_at_ns", || {
            json!({
                "input":{"offset_ns":t.to_string(),"time_scale":"TAI","mode":format!("{mode:?}"),"paths":self.paths.len()},
                "output":result.as_ref().map(|f|json!({"strands":f.strands.len(),"links":f.links.len(),"expired":f.expired})),
                "error":result.is_none()
            })
        });
        result
    }
}

/// Encode decimal TAI ticks using the normal series adapter. The response binds
/// policy, candidate ranks and selected windows to the same directed graph.
fn routing_json(route: &DurationRoute, context: &Value) -> Result<Value, ProjectionError> {
    let result = (|| {
        let mut service = series_json(&route.service);
        let mut segments = service["windows"].take();
        let rows = segments.as_array_mut().filter(|s| s.len() == route.steps.len()).ok_or(ProjectionError::Invalid)?;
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
        let bytes = serde_json::to_vec(&value).map_err(|_| ProjectionError::Invalid)?;
        value["routingSha256"] = json!(format!("{:x}", Sha256::digest(bytes)));
        Ok(value)
    })();
    function_result("report::chain::routing_json", || {
        json!({
            "input":{"order":format!("{:?}",route.order),"segments":route.steps.len(),"time_scale":"TAI"},
            "output":{"sha256":result.as_ref().ok().and_then(|v|v.get("routingSha256"))},"error":result.as_ref().err().map(ProjectionError::class)
        })
    });
    result
}

fn sampling_json(view: &SampledRoute, routing: &Value) -> Result<Value, ProjectionError> {
    let result = (|| {
        if view.steps.len() != view.spans.len() || view.steps.len() != view.valid_until_ns.len() {
            return Err(ProjectionError::Invalid);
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
        let bytes = serde_json::to_vec(&value).map_err(|_| ProjectionError::Invalid)?;
        value["samplingSha256"] = json!(format!("{:x}", Sha256::digest(bytes)));
        Ok(value)
    })();
    function_result("report::chain::sampling_json", || {
        json!({
            "input":{"step_ns":view.grid.step_ns.to_string(),"time_scale":"TAI","edges":view.grid.include_edges,"samples":view.samples.len()},
            "output":{"sha256":result.as_ref().ok().and_then(|s|s.get("samplingSha256"))},"error":result.as_ref().err().map(ProjectionError::class)
        })
    });
    result
}

pub fn project_chain(
    id: u32,
    graph: &ChainDefinition,
    output: &Value,
    order: Option<DurationOrder>,
    grid: Option<StrandGrid>,
) -> Result<(Value, Option<ChainPlayback>), ProjectionError> {
    let result = (|| {
        let paths = graph.strands()?;
        let report = &output["intervalReport"];
        let sources = report["sourceSetSha256"]
            .as_str()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(ProjectionError::Invalid)?;
        // Whitelist the two integers before copying a caller-supplied epoch.
        let epoch = &report["epochTai"];
        if epoch.as_object().is_none_or(|obj| obj.len() != 2)
            || epoch["seconds"].as_i64().is_none()
            || epoch["nanoseconds"].as_u64().is_none_or(|ns| ns >= 1_000_000_000)
            || report["timeScale"] != "TAI"
            || report["trackCount"] != graph.connections.len()
        {
            return Err(ProjectionError::Invalid);
        }
        let range =
            (report["startMinutes"].as_f64().ok_or(ProjectionError::Invalid)?, report["stopMinutes"].as_f64().ok_or(ProjectionError::Invalid)?);
        let rows = output["tracks"].as_array().filter(|rows| rows.len() == graph.connections.len()).ok_or(ProjectionError::Invalid)?;
        let total = rows.iter().try_fold(0usize, |count, row| count.checked_add(row.get("windows")?.as_array()?.len()));
        if total.is_none_or(|n| n > MAX_PINNED_INTERVALS) {
            return Err(ProjectionError::Invalid);
        }
        let windows = rows.iter().map(windows_from_result).collect::<Option<Vec<_>>>().ok_or(ProjectionError::Invalid)?;
        let mut paths_out = Vec::new();
        let mut solved = Vec::new();
        let mut count = 0usize;
        for path in paths {
            let mut nodes = vec![graph.start_id];
            let mut legs = Vec::new();
            let mut numbers = Vec::new();
            for i in path {
                let edge = graph.connections.get(i).ok_or(ProjectionError::Invalid)?;
                nodes.push(edge.to_id);
                legs.push(windows.get(i).ok_or(ProjectionError::Invalid)?.as_slice());
                numbers.push(i + 1);
            }
            let common = intervals::combine(range, &legs)?.all;
            // A shared trunk may appear in many paths. Bound the expanded
            // result before allocating any more serialized window rows.
            count = count
                .checked_add(common.windows.len())
                .filter(|n| *n <= MAX_PINNED_INTERVALS)
                .ok_or(ProjectionError::Parameter("chain strand window limit"))?;
            paths_out.push(json!({"nodeIds":nodes,"connectionNumbers":numbers,"access":series_json(&common)}));
            solved.push((nodes, common));
        }
        let slices = solved.iter().map(|(_, series)| series.windows.as_slice()).collect::<Vec<_>>();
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
        let identity = serde_json::to_vec(&chain).map_err(|_| ProjectionError::Invalid)?;
        chain["contextSha256"] = json!(format!("{:x}", Sha256::digest(identity)));
        chain["strands"] = Value::Array(paths_out);
        chain["complete"] = series_json(&union.any);
        chain["gaps"] = series_json(&union.gaps);
        if let Some(r) = &route {
            chain["routing"] = routing_json(r, &chain["contextSha256"])?;
            if let Some(view) = &r.sampling {
                chain["sampling"] = sampling_json(view, &chain["routing"]["routingSha256"])?;
            }
        }
        Ok((chain, route.map(|route| ChainPlayback { route, paths: solved })))
    })();
    function_result("report::chain::project_chain", || {
        json!({
            "input":{"object_id":id,"connections":graph.connections.len(),"order":order.map(|v|format!("{v:?}")),"time_scale":"TAI","step_ns":grid.map(|g|g.step_ns.to_string()),"edges":grid.map(|g|g.include_edges)},
            "output":{"total_ns":result.as_ref().ok().and_then(|(v,_)|v.pointer("/complete/totalNs"))},"error":result.as_ref().err().map(ProjectionError::class)
        })
    });
    result
}

#[test]
fn shared_trunks_are_unique_and_a_reopened_path_cannot_revive_a_sample() {
    use ChainMode::*;
    let a = Series::from_windows(vec![(0., 1.), (2., 4.)]).unwrap();
    let b = Series::from_windows(vec![(0., 4.)]).unwrap();
    let grid = StrandGrid { step_ns: 180_000_000_000, include_edges: false };
    let route = analyze_duration((0., 4.), &[&a.windows, &b.windows], DurationOrder::Shortest, Some(grid)).unwrap();
    let play = ChainPlayback { route, paths: vec![(vec![1, 2, 3, 5], a), (vec![1, 2, 4, 5], b)] };
    let at = |minute, mode| play.frame_at_ns(minute * 60_000_000_000i128, mode).unwrap();
    assert_eq!(at(0i128, All).links, [(1, 2), (2, 3), (3, 5), (2, 4), (4, 5)]);
    assert_eq!(at(2, Sampled), ChainFrame { expired: Some(0), ..Default::default() });
    assert_eq!(at(2, Continuous).strands, [1]);
    assert_eq!(at(2, All).strands, [0, 1]);
    assert_eq!(at(3, Sampled).strands, [0]);
    assert_eq!(at(4, All), ChainFrame::default());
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

/// Reconstruct and compare every projected interval, decision and digest.
/// The host must verify source identities and
/// the live revision separately. Indices follow the saved graph, never the UI.
pub fn checked_chain_playback(
    chain: &stkcraft_scenario::chain::Chain,
    output: &Value,
    order: DurationOrder,
    grid: Option<StrandGrid>,
) -> Result<ChainPlayback, ProjectionError> {
    let result = (|| {
        // Reject unrelated projections before touching the route, including a
        // different view with the same object count and overlapping windows.
        if output.get("view") != Some(&json!(chain.timeline()?)) {
            return Err(ProjectionError::Stale);
        }
        let (mut projection, route) = project_chain(chain.object_id, &chain.definition, output, Some(order), grid)?;
        let playback = route.ok_or(ProjectionError::Invalid)?;
        if let Some(frame) = output.pointer("/chain/frame") {
            projection["frame"] = playback.project_frame(cursor_offset(&frame["offsetNs"])?)?;
        }
        if output.get("chain") != Some(&projection) {
            return Err(ProjectionError::Invalid);
        }
        Ok(playback)
    })();
    function_result("report::chain::checked_chain_playback", || {
        json!({
            "input":{"object_id":chain.object_id,"order":format!("{order:?}"),"time_scale":"TAI","step_ns":grid.map(|g|g.step_ns.to_string()),"edges":grid.map(|g|g.include_edges)},
            "output":{"segments":result.as_ref().ok().map(|p|p.route.steps.len())},"error":result.as_ref().err().map(ProjectionError::class)
        })
    });
    result
}
