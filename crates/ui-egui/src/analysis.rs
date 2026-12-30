//! Panel intent and the single live analysis mailbox. Only the frame thread
//! can accept results, after applying all edits seen during that frame.
use crate::*;
use stkcraft_engine::{EngineError, PendingAnalysis};
use stkcraft_scenario::AccessSettings;

pub(crate) struct PanelAnalysis {
    pub job: PendingAnalysis,
    pub intent: AnalysisIntent,
    pub stopping: Option<StopReason>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopReason {
    Cancel,
    InputsChanged,
}

pub(crate) enum AnalysisIntent {
    Timeline { name: String, order: Option<crate::timeline::ChainRequest> },
    Access { from: String, to: String, constraints: Vec<serde_json::Value>, sampling: Option<AccessSettings> },
    Report { draft: ReportDraft, output: ReportOutput },
}

pub(crate) enum ReportOutput {
    Preview,
    Save(String),
    Chart { path: String, format: String, width: u32, height: u32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AccessOrientation {
    Zero,
    Constant,
    Bulletin,
    Predicted,
    Unused,
    Unverified,
}

impl AccessOrientation {
    pub(crate) fn read(value: &serde_json::Value, verified: bool) -> Option<Self> {
        let result = (|| {
            let orientation = match (verified, value.get("eopSource")?.as_str()?, value.pointer("/stateContext/dailyEop")) {
                (false, "unverified", None) => AccessOrientation::Unverified,
                (true, "zero_default", None) => AccessOrientation::Zero,
                (true, "provided", None) => AccessOrientation::Constant,
                (true, "provided", Some(d)) => {
                    let loaded = d.get("loaded")?.as_bool()?;
                    match d.get("used")?.as_bool()? {
                        false if d.get("polarPredicted").is_none() && d.get("ut1Predicted").is_none() => AccessOrientation::Unused,
                        true if loaded => {
                            let polar = d.get("polarPredicted")?.as_bool()?;
                            let ut1 = d.get("ut1Predicted")?.as_bool()?;
                            if polar || ut1 {
                                if !d.get("allowPredicted")?.as_bool()? {
                                    return None;
                                }
                                AccessOrientation::Predicted
                            } else {
                                AccessOrientation::Bulletin
                            }
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            };
            Some(orientation)
        })();
        stkcraft_trace::function_result("ui::AccessOrientation::read", || {
            json!({
                "input":{"verified":verified,"daily":value.pointer("/stateContext/dailyEop").is_some(),"time_scale":"TAI"},
                "output":{"predicted":result==Some(Self::Predicted),"unused":result==Some(Self::Unused)},"error":result.is_none()
            })
        });
        result
    }

    pub(crate) fn label(self, lang: Language) -> &'static str {
        let label = match self {
            Self::Zero => "EOP 0",
            Self::Constant => "EOP SET",
            Self::Bulletin => lang.t("I · Bulletin A"),
            Self::Predicted => lang.t("P · Predicted"),
            Self::Unused => lang.t("EOP · Not used"),
            Self::Unverified => "EOP ?",
        };
        stkcraft_trace::function_result("ui::AccessOrientation::label", || {
            json!({
                "input":{"language":lang.code(),"orientation":format!("{self:?}")},"output":{"bytes":label.len()}
            })
        });
        label
    }
}

pub(crate) struct AccessPreview {
    pub rows: Vec<stkcraft_engine::AccessSample>,
    pub table_sha256: String,
    pub context_sha256: Option<String>,
    pub gaps: u64,
    pub gap_seconds: f64,
    pub span: (f64, f64),
    pub orientation: AccessOrientation,
}

impl AccessPreview {
    pub(crate) fn read(value: &mut serde_json::Value) -> Option<Self> {
        let count = value.get("count").and_then(|n| n.as_u64());
        let result = (|| {
            let samples = value.get_mut("samples")?.as_array_mut()?;
            if samples.len() > stkcraft_engine::MAX_REPORT_ROWS || count != Some(samples.len() as u64) {
                return None;
            }
            let rows: Vec<stkcraft_engine::AccessSample> = serde_json::from_value(serde_json::Value::Array(std::mem::take(samples))).ok()?;
            let summary = value.get("intervalSummary")?;
            let hash = |v: &serde_json::Value| v.as_str().filter(|h| h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit())).map(str::to_owned);
            let table_sha256 = hash(summary.get("tableSha256")?)?;
            let context_sha256 = match summary.get("source")?.as_str()? {
                "computed" if matches!(value.get("eopSource")?.as_str()?, "provided" | "zero_default") => {
                    Some(hash(value.pointer("/stateContext/access/contextSha256")?)?)
                }
                "supplied" if value.get("eopSource")? == "unverified" && value.pointer("/stateContext/kind")? == "suppliedWindows" => None,
                _ => return None,
            };
            let start = summary.get("fromMinutes")?.as_f64()?;
            let stop = summary.get("toMinutes")?.as_f64()?;
            let gaps = summary.get("gapCount")?.as_u64()?;
            let gap_seconds = summary.get("gapSeconds")?.as_f64()?;
            if start >= stop
                || gap_seconds < 0.
                || gaps > rows.len() as u64 + 1
                || value.get("content")?.as_str()?.is_empty()
                || summary.get("timeScale")? != "TAI"
            {
                return None;
            }
            // A minute difference is not the duration of two separately
            // quantized instants. Check both individual and merged rows.
            let series = stkcraft_engine::intervals::Series::from_windows(rows.iter().map(|s| (s.start_minutes, s.end_minutes)).collect()).ok()?;
            let table = stkcraft_engine::intervals::combine((start, stop), &[&series.windows]).ok()?;
            if summary.get("algorithm")? != "access-intervals-tai-v2"
                || summary.get("accessNs")? != &json!(series.total_ns.to_string())
                || summary.get("gapNs")? != &json!(table.gaps.total_ns.to_string())
                || summary.get("spanNs")? != &json!(table.span_ns.to_string())
                || summary.get("accessSeconds")?.as_f64()? != table.any.total_seconds
                || gap_seconds != table.gaps.total_seconds
                || gaps != table.gaps.windows.len() as u64
            {
                return None;
            }
            for (i, (row, span)) in rows.iter().zip(&series.spans).enumerate() {
                if row.window != i + 1 || row.duration_minutes != span.duration_ns as f64 / 60e9 {
                    return None;
                }
            }
            let orientation = AccessOrientation::read(value, context_sha256.is_some())?;
            Some(Self { rows, table_sha256, context_sha256, gaps, gap_seconds, span: (start, stop), orientation })
        })();
        stkcraft_trace::function_result("ui::AccessPreview::read", || {
            json!({"input":{"count":count,"time_scale":"TAI","unit":"min","quantization":"ns"},
            "output":result.as_ref().map(|t|json!({"rows":t.rows.len(),"span_min":t.span,"table_sha256":t.table_sha256,"context_sha256":t.context_sha256,"daily_unused":t.orientation==AccessOrientation::Unused})),
            "error":result.is_none()})
        });
        result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AerMode {
    Geometry,
    Rates,
    Summary,
}

pub(crate) struct LlaPreview {
    pub orientation: AccessOrientation,
    pub digest: String,
    pub plots: [LlaPlot; crate::menus::LLA_VIEWS.len()],
}

pub(crate) struct LlaPlot {
    pub labels: [&'static str; 3],
    pub units: &'static str,
    pub cyclic: Option<usize>,
    pub rows: Vec<(f64, [Option<f64>; 3])>,
    pub bounds: [Option<(f64, f64)>; 3],
}

impl LlaPreview {
    pub(crate) fn read(value: &mut serde_json::Value, draft: &ReportDraft) -> Option<Self> {
        let result = (|| {
            let orientation = AccessOrientation::read(value, true)?;
            let raw = value.get_mut("samples")?;
            let array = raw.as_array()?;
            if !(2..=stkcraft_engine::MAX_REPORT_ROWS).contains(&array.len())
                || array.iter().any(|r| {
                    ["lonDeg", "centricLonDeg", "latRateDegS", "lonRateDegS", "azimuthDeg", "elevationDeg"].into_iter().any(|k| r.get(k).is_none())
                })
            {
                return None;
            }
            let rows = serde_json::from_value::<Vec<stkcraft_engine::LlaSample>>(raw.take()).ok()?;
            let context = value.get("stateContext")?;
            let meta = context.get("lla")?;
            let digest = meta.get("contextSha256")?.as_str()?;
            let epoch: stkcraft_time::Epoch = serde_json::from_value(meta.get("epochTai")?.clone()).ok()?;
            let start = meta.get("fromMinutes")?.as_f64()?;
            let stop = meta.get("toMinutes")?.as_f64()?;
            if value.get("kind")? != "lla"
                || value.get("format")?.as_str()? != draft.format
                || meta.get("centricCoordinates")? != "normal-foot-on-ellipsoid"
                || meta.get("angleUnit")? != "deg"
                || meta.get("angularRateUnit")? != "deg/s"
                || meta.get("lengthUnit")? != "km"
                || meta.get("speedUnit")? != "km/s"
                || meta.get("height")? != "ellipsoidal"
                || meta.get("lightTime")? != false
                || meta.get("grid")? != "start-plus-exact-end"
                || value.get("target")?.as_str()? != draft.target
                || value.get("count")?.as_u64()? != rows.len() as u64
                || value.get("content")?.as_str()?.is_empty()
                || context.get("frame")? != "itrf"
                || context.get("timeScale")? != "TAI"
                || context.get("startTai")? != &json!(rows.first()?.epoch_tai)
                || context.get("stopTai")? != &json!(rows.last()?.epoch_tai)
                || meta.get("sampleSeconds")?.as_f64()? != draft.sample_s
                || meta.get("datum")? != "WGS84"
                || meta.get("formula")? != "frames.geodetic.motion"
                || digest.len() != 64
                || !digest.bytes().all(|b| b.is_ascii_hexdigit())
                || rows.windows(2).any(|pair| matches!(pair,[a,b] if a.minutes>=b.minutes||a.epoch_tai>=b.epoch_tai))
            {
                return None;
            }
            // The click target uses minutes, while the CSV also carries
            // exact TAI. A partial or shifted grid must not become seekable.
            let instant = |m: f64| epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(m * 60.).ok()?).ok();
            for (i, row) in rows.iter().enumerate() {
                let last = i + 1 == rows.len();
                let regular = start + i as f64 * (draft.sample_s / 60.);
                if row.minutes != if last { stop } else { regular }
                    || instant(row.minutes)? != row.epoch_tai
                    || (last && regular < stop && instant(regular)? < row.epoch_tai)
                    || row.lon_deg != row.centric_lon_deg
                {
                    return None;
                }
            }
            // Project once per accepted result. An absent angle stays a gap in
            // the table, cursor readout and curve, even on a stationary site.
            let plot = |labels, units, cyclic| LlaPlot { labels, units, cyclic, rows: Vec::with_capacity(rows.len()), bounds: [None; 3] };
            let mut plots = [
                plot(["Lat °", "Lon °", "h km"], "deg,deg,km", Some(1)),
                plot(["Lat °/s", "Lon °/s", "h km/s"], "deg/s,deg/s,km/s", None),
                plot(["Az °", "El °", "H km/s"], "deg,deg,km/s", Some(0)),
                plot(["V km/s", "H km/s", "Sub km/s"], "km/s", None),
                plot(["LatC °", "LonC °", "Rsub km"], "deg,deg,km", Some(1)),
            ];
            for row in rows {
                for (p, values) in plots.iter_mut().zip([
                    [Some(row.lat_deg), row.lon_deg, Some(row.alt_km)],
                    [row.lat_rate_deg_s, row.lon_rate_deg_s, Some(row.alt_rate_km_s)],
                    [row.azimuth_deg, row.elevation_deg, Some(row.horizontal_speed_km_s)],
                    [Some(row.speed_km_s), Some(row.horizontal_speed_km_s), Some(row.subpoint_speed_km_s)],
                    [Some(row.centric_lat_deg), row.centric_lon_deg, Some(row.subpoint_radius_km)],
                ]) {
                    for (bound, v) in p.bounds.iter_mut().zip(values) {
                        if let Some(v) = v {
                            let (lo, hi) = bound.unwrap_or((v, v));
                            *bound = Some((lo.min(v), hi.max(v)));
                        }
                    }
                    p.rows.push((row.minutes, values));
                }
            }
            Some(Self { orientation, digest: digest.into(), plots })
        })();
        stkcraft_trace::function_result("ui::LlaPreview::read", || {
            json!({
                "input":{"frame":"ITRF","time_scale":"TAI","sample_s":draft.sample_s,"rows":value.get("count").and_then(|v|v.as_u64())},
                "output":{"context_sha256":result.as_ref().map(|v|&v.digest)},"error":result.is_none()
            })
        });
        result
    }
}

/// Every completed run has its own shared event buffer, including zero
/// windows. A weak identity detects track switches without retaining events.
pub(crate) struct ReportDraft {
    pub lighting: Option<Arc<stkcraft_engine::LightingPlayback>>,
    pub lighting_analytic: bool,
    pub access: Option<Arc<AccessPreview>>,
    pub sample_s: f64,
    pub orbit: Option<Arc<Vec<stkcraft_engine::OrbitSample>>>,
    pub lla: Option<Arc<LlaPreview>>,
    pub chart_velocity: Option<bool>,
    pub aer: Option<Arc<Vec<stkcraft_engine::AerSample>>>,
    pub aer_mode: AerMode,
    pub summary: Option<Arc<Vec<stkcraft_engine::AerPassSummary>>>,
    pub aer_orientation: Option<AccessOrientation>,
    pub rates: Option<Arc<Vec<stkcraft_engine::AerRateSample>>>,
    pub source: Option<std::sync::Weak<Vec<serde_json::Value>>>,
    pub kind: String,
    pub format: String,
    pub target: String,
    pub to: String,
    pub linked: bool,
    pub sampling: Option<AccessSettings>,
}

impl ReportDraft {
    pub(crate) fn matches(&self, app: &StkApp, engine: &Engine) -> bool {
        let pair = matches!(self.kind.as_str(), "access" | "aer");
        let current = self.kind == app.report_kind
            && (self.kind != "lighting" || self.lighting_analytic == app.lighting_analytic)
            && self.format == app.report_format
            && self.linked == (pair && app.report_use_access)
            && (self.kind != "aer" || (self.sample_s == app.report_sample_s && self.aer_mode == app.aer_mode))
            && (!matches!(self.kind.as_str(), "orbit" | "lla") || Some(self.sample_s) == app.orbit_cadence(engine))
            && self.chart_velocity.is_none_or(|v| v == app.orbit_velocity)
            && (!pair || self.sampling == app.access_draft.as_ref().map(|(_, value)| *value))
            && if self.linked {
                self.source
                    .as_ref()
                    .is_some_and(|source| app.displayed_access(engine, false).is_some_and(|run| source.ptr_eq(&Arc::downgrade(&run.events))))
            } else {
                self.target == app.report_target && (!pair || self.to == app.report_access_to)
            };
        stkcraft_trace::function_result(
            "ui::ReportDraft::matches",
            || json!({"input":{"linked":self.linked,"lighting": self.kind=="lighting","analytic":self.lighting_analytic,"csv":self.format=="csv","orbit":self.kind=="orbit","lla":self.kind=="lla","sample_s":self.sample_s,"aer_mode":format!("{:?}",self.aer_mode),"chart_velocity":self.chart_velocity,"kernel_generation":engine.kernel_generation()},"output":{"current":current}}),
        );
        current
    }
}

impl StkApp {
    pub(crate) fn clear_stale_preview(&mut self) -> bool {
        let stale = self.report_preview.as_ref().is_some_and(|(revision, draft)| {
            !self.engine.lock().is_ok_and(|e| e.scene_revision().as_ref() == Some(revision) && draft.matches(self, &e))
        });
        stkcraft_trace::function_result(
            "ui::clear_stale_preview",
            || json!({"input":{"preview":self.report_preview.is_some()},"output":{"expired":stale}}),
        );
        if stale {
            self.report_preview = None;
            self.report_content.clear();
            self.report_status = self.language.t("Inputs changed. Run again.").into();
        }
        stale
    }

    pub(crate) fn cancel_analysis(&mut self) -> bool {
        let mut tab = self.startup_analysis.take();
        let waiting = tab.is_some();
        if let Some(pending) = self.panel_analysis.as_mut().filter(|p| p.stopping.is_none()) {
            pending.job.cancel();
            pending.stopping = Some(StopReason::Cancel);
            tab = Some(match pending.intent {
                AnalysisIntent::Access { .. } | AnalysisIntent::Timeline { .. } => RightTab::Access,
                AnalysisIntent::Report { .. } => RightTab::Report,
            });
        }
        if let Some(tab) = tab {
            self.timeline.batch = None;
            self.timeline.startup_stations = false;
            let status = if tab == RightTab::Access { &mut self.access_status } else { &mut self.report_status };
            // There is no worker to acknowledge an abandoned startup preset.
            *status = self.language.t(if waiting { "Analysis cancelled" } else { "Cancellation requested" }).into();
        }
        stkcraft_trace::function_result(
            "ui::cancel_analysis",
            || json!({"input":{"panel":tab.map(RightTab::as_key),"waiting":waiting},"output":{"requested":tab.is_some()}}),
        );
        tab.is_some()
    }

    /// Keep cancellation available even if the user closes the originating panel.
    pub(crate) fn draw_analysis(&mut self, ui: &mut egui::Ui, kernel_loading: bool) {
        let progress = self.panel_analysis.as_ref().map(|pending| {
            let key = match pending.intent {
                AnalysisIntent::Access { .. } => "Compute access",
                AnalysisIntent::Timeline { .. } => "Recompute view",
                AnalysisIntent::Report { output: ReportOutput::Chart { .. }, .. } => "Export chart",
                AnalysisIntent::Report { output: ReportOutput::Save(_), .. } => "Save",
                AnalysisIntent::Report { .. } => "Report",
            };
            (key, pending.job.state_calls())
        });
        let waiting = self.startup_analysis.is_some() && kernel_loading;
        let stopping = self.panel_analysis.as_ref().is_some_and(|p| p.stopping.is_some());
        let mut cancel = false;
        if progress.is_some() || waiting {
            egui::Panel::bottom("analysis-status")
                .frame(egui::Frame::NONE.fill(Tokens::get().chrome_dark).inner_margin(egui::Margin::symmetric(8, 4)))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        // Keep the button fixed as the evaluation counter gains digits.
                        if stopping {
                            ui.strong(self.language.t("Cancellation requested"));
                        } else {
                            cancel = icons::button(ui, Icon::Stop, 18., self.language.t("Cancel analysis")).clicked();
                        }
                        if let Some((key, calls)) = progress {
                            ui.strong(self.language.t(key));
                            ui.label("·");
                            ui.label(self.language.t("State evaluations"));
                            ui.monospace(calls.to_string());
                        } else {
                            ui.strong(self.language.t("Waiting for kernels"));
                        }
                    });
                });
            if cancel {
                self.run_command("ui.analysis.cancel");
            }
        }
        stkcraft_trace::function_result(
            "ui::draw_analysis",
            || json!({"input":{"waiting":waiting,"stopping":stopping,"state_calls":progress.map(|(_,n)|n)},"output":{"cancel":cancel,"visible":waiting||progress.is_some()}}),
        );
    }

    pub(crate) fn poll_analysis(&mut self, ctx: &egui::Context) {
        // Control connections can edit the engine without an egui wakeup.
        // A late edit can even arrive after the panel has painted this frame.
        let expired_preview = self.clear_stale_preview();
        let expired_access = self.access_run.is_some() && !self.engine.lock().is_ok_and(|e| self.current_access(&e).is_some());
        if expired_access {
            self.access_run = None;
            self.timeline.expired = true;
            self.access_page = 0;
            self.access_status = self.language.t("Access changed. Recompute.").into();
        }
        let expired = expired_preview || expired_access;
        if expired {
            ctx.request_repaint();
        }
        let Some(mut pending) = self.panel_analysis.take() else {
            let visible_preview = self.report_preview.is_some() && self.windows.inspector && self.active_tab == RightTab::Report;
            // A linked report displays the pair even with no preview and zero
            // windows. Non-empty windows also drive the canvas with tools closed.
            let linked_summary =
                self.active_tab == RightTab::Report && matches!(self.report_kind.as_str(), "access" | "aer") && self.report_use_access;
            let visible_access = self.access_run.as_ref().is_some_and(|run| {
                (self.windows.inspector && (self.active_tab == RightTab::Access || linked_summary)) || !run.overlay.windows.is_empty()
            });
            // Remote clock changes also move the timeline when access is empty.
            let watch = !expired && !self.playing && (visible_preview || visible_access || self.windows.timeline);
            if watch {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
            stkcraft_trace::function_result("ui::poll_analysis", || {
                json!({"input":{"pending":false,"playing":self.playing,"preview":visible_preview,"access":visible_access,"timeline":self.windows.timeline},
                    "output":{"idle":true,"preview_expired":expired_preview,"access_expired":expired_access,
                        "immediate_repaint":expired,"refresh_ms":watch.then_some(250)}})
            });
            return;
        };
        let result = match self.engine.lock() {
            Err(_) => Some(Err(EngineError::AnalysisWorker)),
            Ok(engine) => {
                let current = pending.job.is_current(&engine)
                    && match &pending.intent {
                        AnalysisIntent::Timeline { name, .. } => self.timeline.view_name == *name,
                        AnalysisIntent::Access { from, to, constraints, sampling } => {
                            self.access_from.as_ref() == Some(from)
                                && self.access_to.as_ref() == Some(to)
                                && *constraints == self.access_constraints()
                                && *sampling == self.access_draft.as_ref().map(|(_, value)| *value)
                        }
                        AnalysisIntent::Report { draft, output } => {
                            draft.matches(self, &engine)
                                && match output {
                                    ReportOutput::Preview => true,
                                    ReportOutput::Save(path) => *path == self.report_save_path,
                                    ReportOutput::Chart { format, width, height, .. } => {
                                        *format == self.report_chart_format && *width == self.report_width && *height == self.report_height
                                    }
                                }
                        }
                    };
                // try_finish can publish a staged export. Latch cancellation first
                // so even a ready result or a later revert cannot publish stale work.
                if !current && pending.stopping.is_none() {
                    pending.job.cancel();
                    pending.stopping = Some(StopReason::InputsChanged);
                }
                pending.job.try_finish(&engine).map(|result| match result {
                    Err(EngineError::AnalysisCancelled) if pending.stopping == Some(StopReason::InputsChanged) => Err(EngineError::StaleAnalysis),
                    other => other.and_then(|value| engine.scene_revision().map(|r| (value, r)).ok_or(EngineError::StaleAnalysis)),
                })
            }
        };
        stkcraft_trace::function_result("ui::poll_analysis", || {
            json!({"input":{"pending":true,"access":matches!(pending.intent,AnalysisIntent::Access{..}),"state_calls":pending.job.state_calls()},
            "output":{"ready":result.is_some(),"published":result.as_ref().is_some_and(Result::is_ok),
                "preview_expired":expired_preview,"access_expired":expired_access},
            "error":result.as_ref().and_then(|r|r.as_ref().err()).map(|err|match err {
                EngineError::StaleAnalysis => "stale", EngineError::AnalysisCancelled => "cancelled", EngineError::AnalysisWorker => "worker", _ => "command"
            })})
        });
        let Some(result) = result else {
            self.panel_analysis = Some(pending);
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        };
        let notice = match &result {
            Err(EngineError::StaleAnalysis) => Some(self.language.t("Inputs changed. Run again.")),
            Err(EngineError::AnalysisCancelled) => Some(self.language.t("Analysis cancelled")),
            _ => None,
        };
        match pending.intent {
            AnalysisIntent::Timeline { order, .. } => {
                if let Some(notice) = notice {
                    self.timeline.view_status = notice.into();
                } else {
                    self.finish_timeline_view(result, order);
                }
            }
            AnalysisIntent::Access { from, to, constraints, .. } => {
                if let Some(notice) = notice {
                    self.access_status = notice.into();
                } else {
                    self.finish_access(from, to, constraints, result);
                }
                if self.timeline.batch.is_some() {
                    if self.access_run.is_none() {
                        self.timeline.batch = None;
                    } else if self.timeline_command("pin") {
                        self.next_station();
                    } else {
                        self.timeline.batch = None;
                        self.timeline.notice = Some(if self.engine.lock().is_ok_and(|e| self.current_access(&e).is_some()) {
                            "Track limit reached"
                        } else {
                            "Inputs changed. Run again."
                        });
                    }
                }
            }
            AnalysisIntent::Report { draft, output } => {
                if let Some(notice) = notice {
                    self.report_status = notice.into();
                } else {
                    self.finish_report(draft, output, result);
                }
            }
        }
        ctx.request_repaint();
    }
}
