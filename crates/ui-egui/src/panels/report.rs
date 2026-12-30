//! Report, chart and PNG export actions and the report panel.

use crate::*;
use stkcraft_engine::MissionSnapshot;

/// What a PNG export drew beside its scene, for the export trace: the bodies drawn from the
/// analytic ephemeris and whether the zero-EOP line was among the labels.
#[derive(Default)]
struct ExportDrawn {
    analytic: Vec<&'static str>,
    eop_line: bool,
}

impl StkApp {
    /// Scene PNG export (Orbit2d, universe views or map) from the same verified mission snapshot
    /// as the interactive view. DEBUG contract `ui::export_png_to`: view, pixel size, GM source
    /// class, element satellite count, scenario epoch (TAI) and kernel generation in; an outcome
    /// class out. The export path, object names and error texts are never recorded.
    pub(crate) fn export_png_to(&mut self, path: &str, width: u32, height: u32) {
        // The export writes exactly the inputs of the view it exports: refresh the view's cached
        // scene inputs for the current epoch, as the next frame would, then use them.
        self.refresh_spice_positions();
        // A poisoned engine lock leaves no engine to trace through; nothing is written.
        let Ok(guard) = self.engine.lock() else {
            return;
        };
        let engine: &Engine = &guard;
        let trace_scope = engine.debug_trace_scope();
        let verified = self.gm_validation.mission(engine);
        let gm_source = verified.class();
        let mission = verified.snapshot();
        let mut drawn = ExportDrawn::default();
        let (outcome, status) = if let Err(err) = engine.check_source_output(Path::new(path)) {
            ("refused_source", format!("Export PNG: {err}"))
        } else {
            match self.scene_inputs_gate(engine) {
                Ok(()) => {
                    let options = self.view_scene_options(engine, mission.as_ref());
                    let result = self.export_png_outcome(engine, mission.as_ref(), &options, path, (width, height), &mut drawn);
                    // Trace the full export boundary here, including early refusals. Only the fixed
                    // outcome class is safe to record, as the status line can include a project path.
                    stkcraft_trace::function_result("ui::export_png_outcome", || {
                        json!({"input":{"minutes":engine.minutes,"time_scale":"TAI","view":self.view.trace_name(),"gm_source":gm_source,
                        "width_px":width,"height_px":height,"hidden":options.hidden_objects.len()},"output":{"outcome":result.0}})
                    });
                    result
                }
                Err("kernel_error") => ("scene_error", format!("Export PNG: {}", self.spice_error.as_deref().unwrap_or("scene inputs unavailable"))),
                Err(_) => ("refused_stale_scene_inputs", "Export PNG: scene inputs changed; retry export".to_string()),
            }
        };
        if matches!(outcome, "exported" | "render_error" | "unavailable_on_web") {
            self.frame_selected = false;
        }
        let elements = engine.scenario.as_ref().map_or(0, |scenario| {
            scenario.satellites.iter().filter(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_))).count()
        });
        let view = self.view.trace_name();
        let eop_class = engine.scenario.as_ref().map(|scenario| scenario.eop_source());
        stkcraft_trace::function_result("ui::export_png_to", || {
            stkcraft_trace::json!({
                "input": {"view": view, "width_px": width, "height_px": height, "gm_source": gm_source, "element_satellites": elements,
                    "epoch_tai": engine.current_epoch().ok().and_then(|epoch| epoch.parts().ok()), "time_scale": "TAI",
                    "kernel_generation": engine.kernel_generation(), "eop_source": eop_class},
                "output": {"outcome": outcome, "analytic_bodies": drawn.analytic, "eop_line": drawn.eop_line},
            })
        });
        drop(trace_scope);
        self.status = status;
    }

    /// The world the Orbit2d and universe exports render from the visible scenario, resolved like the
    /// interactive view.
    pub(crate) fn export_world(
        &self,
        engine: &Engine,
        mission: Option<&MissionSnapshot<'_>>,
        scenario: &Scenario,
        options: &SceneOptions,
    ) -> Result<WorldSnapshot, String> {
        WorldSnapshot::build_with_resolvers(
            scenario,
            engine.minutes,
            options,
            &|name, frame, minutes| export_state(engine, mission, name, frame, minutes),
            &|body, minutes| engine.mission_host_position(body, minutes),
        )
        .map_err(|error| error.to_string())
    }

    /// The 2D map the export renders from the visible scenario, resolved like the interactive map.
    pub(crate) fn export_map_scene(
        &self,
        engine: &Engine,
        mission: Option<&MissionSnapshot<'_>>,
        scenario: &Scenario,
        options: &SceneOptions,
        (width, height): (u32, u32),
    ) -> stkcraft_render::Scene {
        let mut scene = build_map_with_options(
            scenario,
            engine.minutes,
            width,
            height,
            options,
            &|name, frame, t| export_state(engine, mission, name, frame, t),
            &|body, t| engine.mission_host_position(body, t),
        );
        let drawn = self.apply_chain_map(engine, &mut scene, width, height);
        stkcraft_trace::function_result("ui::StkApp::export_map_scene", || {
            json!({
                "input":{"minutes":engine.minutes,"time_scale":"TAI","frame":"ECEF","size_px":[width,height]},
                "output":{"links":drawn,"lines":scene.lines.len()},"error":scene.orientation_unavailable
            })
        });
        scene
    }

    fn export_png_outcome(
        &self,
        engine: &Engine,
        mission: Option<&MissionSnapshot<'_>>,
        options: &SceneOptions,
        path: &str,
        (width, height): (u32, u32),
        drawn: &mut ExportDrawn,
    ) -> (&'static str, String) {
        let label = self.language.t("Export PNG");
        let Some(scenario) = &engine.scenario else {
            return ("no_scenario", "Export PNG: no scenario".to_string());
        };
        // Hidden objects do not gate the export. The mission resolver and renderer must share
        // the very same scenario instance, including objects referenced by visible sensors.
        if !export_elements_resolve(engine, scenario, mission, options) {
            return (
                "refused_unverified_elements",
                format!("{label}: {}", self.language.t("Interactive element export unavailable pending background PCK verification")),
            );
        }
        if scenario.satellites.iter().any(|satellite| {
            !options.hidden_objects.contains(&satellite.name) && matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Spk(_))
        }) {
            return (
                "refused_spk",
                format!("{label}: {}", self.language.t("SPK mission object export unavailable until coordinate-scale-aware states are implemented")),
            );
        }
        let world = match self.export_world(engine, mission, scenario, options) {
            Ok(world) => world,
            Err(error) => return ("scene_error", format!("{label}: {error}")),
        };
        if let Some(notice) = world.notices.first() {
            return ("refused_notice", format!("{label}: {}", scene_notice_text(self.language, notice)));
        }
        // Bodies drawn from the analytic ephemeris beside kernel bodies are labelled, not refused.
        drawn.analytic = world.analytic_body_ids();
        let export_labels = export_scene_labels(self.language, &drawn.analytic, world.eop_source, Some(&world.orientation));
        // Trace only whether the export carries an EOP line.
        drawn.eop_line = world.orientation.quality.is_some() || export_labels.iter().any(|line| line.as_str() == self.language.t(ZERO_EOP_LABEL));
        #[cfg(not(target_arch = "wasm32"))]
        let overlay = self.access_overlay(engine).filter(|access| access.active_at(engine.minutes));
        if self.view == View::Orbit2d {
            return match stkcraft_render::orbit2d::build(&world, self.central_body.body_id(), width, height, f64::from(self.camera.zoom)) {
                Ok(mut scene) => {
                    let notes: Vec<String> = export_labels.iter().chain(scene.notes.iter()).cloned().collect();
                    scene.labels.extend(stkcraft_render::note_labels(&notes, width, height, 5, [235, 185, 95]));
                    match render_png(&scene, width, height, Path::new(path)) {
                        Ok(()) => ("exported", format!("Exported {path} ({width}x{height})")),
                        Err(error) => ("render_error", format!("Export PNG failed: {error}")),
                    }
                }
                Err(error) => ("render_error", format!("Export PNG failed: {error}")),
            };
        }
        if self.view != View::Map {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let mut world = world;
                self.apply_chain_3d(engine, &mut world);
                let overlay_class = match export_access_overlay(&mut world, overlay, &options.hidden_objects) {
                    Ok(class) => class,
                    Err(err) => return ("render_error", format!("Export PNG failed: {err}")),
                };
                return match (|| {
                    let mut camera = self.universe.camera.clone();
                    camera.set_reference(self.display_frame, &world)?;
                    universe::render_png(&world, &camera, width, height, options.selected.as_deref(), Path::new(path))
                })() {
                    // The 3D raster carries no text, so the label goes with the status line.
                    Ok(()) => ("exported", {
                        let mut status = format!("Exported {path} ({width}x{height})");
                        for line in &export_labels {
                            status.push_str("; ");
                            status.push_str(line);
                        }
                        if overlay_class == "endpoint_hidden" {
                            status.push_str("; access line omitted: endpoint hidden");
                        }
                        status
                    }),
                    Err(err) => ("render_error", format!("Export PNG failed: {err}")),
                };
            }
            #[cfg(target_arch = "wasm32")]
            {
                return ("unavailable_on_web", "3D PNG export is not available on web yet".to_string());
            }
        }
        let mut scene = self.export_map_scene(engine, mission, scenario, options, (width, height));
        // The map draws only its terminator Sun from the scene bodies; label it like the 3D views and
        // report the map's own list, not the 3D world's.
        drawn.analytic = scene.analytic_bodies.clone();
        let notes: Vec<String> = export_scene_labels(self.language, &drawn.analytic, scene.eop_source, scene.orientation.as_ref())
            .into_iter()
            .chain(scene.notes.iter().cloned())
            .take(4)
            .collect();
        drawn.eop_line = scene.orientation.as_ref().is_some_and(|o| o.quality.is_some())
            || notes.iter().any(|line| line.as_str() == self.language.t(ZERO_EOP_LABEL));
        scene.labels.extend(stkcraft_render::note_labels(&notes, width, height, 4, [235, 185, 95]));
        match render_png(&scene, width, height, Path::new(path)) {
            Ok(()) => ("exported", format!("Exported {path} ({width}x{height})")),
            Err(err) => ("render_error", format!("Export PNG failed: {err}")),
        }
    }

    /// UI density is a display choice, never a propagation or accuracy setting.
    /// Keep up to 1440 intervals in auto mode. A manual value is never coarsened.
    pub(crate) fn orbit_cadence(&self, engine: &Engine) -> Option<f64> {
        let span = engine.scenario.as_ref().and_then(|s| s.analysis_minutes().ok()).map(|(a, b)| (b - a) * 60.);
        let step = self.orbit_sample_s.or_else(|| span.map(|s| (s / 1440.).ceil().max(60.).min(s / 10.).max(1e-9)));
        stkcraft_trace::function_result(
            "ui::orbit_cadence",
            || json!({"input":{"span_s":span,"manual_s":self.orbit_sample_s,"time_scale":"TAI"},"output":{"sample_s":step},"error":step.is_none()}),
        );
        step
    }

    /// Validate and freeze the exact linked windows under the same guard
    /// as the submission. Manual reports remain an explicit choice.
    fn run_report(&mut self, output: ReportOutput) -> bool {
        let aer = self.report_kind == "aer";
        let orbit = self.report_kind == "orbit";
        let lla = self.report_kind == "lla";
        let linked = (self.report_kind == "access" || aer) && self.report_use_access;
        let preview = matches!(output, ReportOutput::Preview);
        let chart = matches!(output, ReportOutput::Chart { .. });
        let mut source = None;
        let mut seconds = self.report_sample_s;
        let result = (|| {
            let engine = self.engine.lock().map_err(|_| self.language.t("No scenario").to_string())?;
            let mut params = json!({"kind":self.report_kind,"format":self.report_format});
            if self.report_kind == "lighting" {
                params = stkcraft_engine::LightingPlayback::request(&self.report_target, self.lighting_analytic, &self.report_format);
                if matches!(output, ReportOutput::Save(_)) {
                    let hash = self
                        .report_preview
                        .as_ref()
                        .and_then(|(revision, d)| {
                            if engine.scene_revision().as_ref() == Some(revision) && d.matches(self, &engine) {
                                d.lighting.as_ref().map(|p| &p.digest)
                            } else {
                                None
                            }
                        })
                        .ok_or_else(|| self.language.t("Inputs changed. Run again.").to_string())?;
                    params["expectedContextSha256"] = json!(hash);
                }
            }
            if aer {
                match self.aer_mode {
                    AerMode::Rates => params["series"] = json!("rates"),
                    AerMode::Summary => params["series"] = json!("summary"),
                    AerMode::Geometry => {}
                }
            }
            if aer || orbit || lla {
                if orbit || lla {
                    seconds = self.orbit_cadence(&engine).ok_or_else(|| self.language.t("No time span").to_string())?;
                }
                params["sampleSeconds"] = json!(seconds);
            }
            if linked {
                let run = self.displayed_access(&engine, false).ok_or_else(|| self.language.t("Access changed. Recompute.").to_string())?;
                source = Some(Arc::downgrade(&run.events));
                if run.overlay.windows.len() > stkcraft_engine::MAX_REPORT_ROWS {
                    return Err(format!("{} > {}", run.overlay.windows.len(), stkcraft_engine::MAX_REPORT_ROWS));
                }
                if let Some(proof) = run.evidence.as_ref() {
                    params["from"] = json!(run.overlay.from);
                    params["to"] = json!(run.overlay.to);
                    params["constraints"] = json!(run.constraints);
                    params["expectedContextSha256"] = json!(proof.context_sha256());
                } else if aer {
                    return Err(self.language.t("Access changed. Recompute.").into());
                }
                if !aer {
                    params["windows"] = serde_json::Value::Array(
                        run.overlay.windows.iter().map(|(start, stop)| json!({"startMinutes":start,"endMinutes":stop})).collect(),
                    );
                }
            } else if self.report_kind == "access" || aer {
                params["from"] = json!(self.report_target);
                params["to"] = json!(self.report_access_to);
            } else {
                params["target"] = json!(self.report_target);
            }
            if lla
                && matches!(output, ReportOutput::Save(_))
                && let Some((revision, draft)) = &self.report_preview
                && let Some(data) = &draft.lla
            {
                if engine.scene_revision().as_ref() != Some(revision) || !draft.matches(self, &engine) {
                    return Err(self.language.t("Inputs changed. Run again.").into());
                }
                params["expectedContextSha256"] = json!(data.digest);
            }
            let command = match &output {
                ReportOutput::Chart { path, width, height, format } => {
                    if orbit {
                        params["series"] = json!(if self.orbit_velocity { "velocity" } else { "position" });
                    }
                    params["format"] = json!(format);
                    params["path"] = json!(path);
                    params["width"] = json!(width);
                    params["height"] = json!(height);
                    "report.chart"
                }
                ReportOutput::Save(path) => {
                    params["path"] = json!(path);
                    "report.generate"
                }
                ReportOutput::Preview => "report.preview",
            };
            engine.start_analysis(command, params).map_err(|error| error.to_string())
        })();
        let submitted = result.is_ok();
        if preview {
            self.report_content.clear();
            self.report_preview = None;
        }
        match result {
            Ok(job) => {
                let draft = ReportDraft {
                    lighting: None,
                    lighting_analytic: self.lighting_analytic,
                    sample_s: seconds,
                    access: None,
                    orbit: None,
                    lla: None,
                    chart_velocity: (orbit && chart).then_some(self.orbit_velocity),
                    aer: None,
                    rates: None,
                    aer_mode: self.aer_mode,
                    summary: None,
                    aer_orientation: None,
                    source,
                    kind: self.report_kind.clone(),
                    format: self.report_format.clone(),
                    target: self.report_target.clone(),
                    to: self.report_access_to.clone(),
                    linked,
                    sampling: self.access_draft.as_ref().map(|(_, value)| *value),
                };
                self.panel_analysis = Some(PanelAnalysis { job, intent: AnalysisIntent::Report { draft, output }, stopping: None });
                self.report_status.clear();
            }
            Err(err) => {
                let key = if chart { "Chart export failed" } else { "Report failed" };
                self.report_status = format!("{}: {err}", self.language.t(key));
            }
        }
        stkcraft_trace::function_result("ui::run_report", || {
            json!({"input":{"linked":linked,"preview":preview,"chart":chart,"time_scale":"TAI","aer_sample_s":aer.then_some(self.report_sample_s),"aer_mode":format!("{:?}",self.aer_mode),"lla_sample_s":lla.then_some(seconds),"orbit_sample_s":orbit.then_some(seconds),"velocity":orbit&&self.orbit_velocity},
                "output":{"submitted":submitted},"error":!submitted})
        });
        submitted
    }

    pub(crate) fn generate_report(&mut self) {
        let submitted = self.run_report(ReportOutput::Preview);
        stkcraft_trace::function_result(
            "ui::generate_report",
            || json!({"input":{"csv":self.report_format=="csv"},"output":{"submitted":submitted},"error":!submitted}),
        );
    }

    pub(crate) fn save_report(&mut self) {
        let submitted = self.run_report(ReportOutput::Save(self.report_save_path.clone()));
        stkcraft_trace::function_result(
            "ui::save_report",
            || json!({"input":{"csv":self.report_format=="csv"},"output":{"submitted":submitted},"error":!submitted}),
        );
    }

    pub(crate) fn export_chart_to(&mut self, path: &str, width: u32, height: u32) {
        self.report_width = width;
        self.report_height = height;
        let submitted = self.run_report(ReportOutput::Chart { path: path.into(), format: self.report_chart_format.clone(), width, height });
        stkcraft_trace::function_result("ui::export_chart_to", || {
            json!({"input":{"width_px":width,"height_px":height,"svg":self.report_chart_format=="svg"},
                "output":{"submitted":submitted},"error":!submitted})
        });
    }

    pub(crate) fn export_chart(&mut self) {
        let path = format!("dist/report-chart.{}", self.report_chart_format);
        self.export_chart_to(&path, self.report_width, self.report_height);
        stkcraft_trace::function_result("ui::export_chart", || {
            json!({"input":{"width_px":self.report_width,"height_px":self.report_height,"svg":self.report_chart_format=="svg"},
                "output":{"pending":self.panel_analysis.is_some()}})
        });
    }

    pub(crate) fn finish_report(
        &mut self,
        mut draft: ReportDraft,
        output: ReportOutput,
        result: Result<(serde_json::Value, stkcraft_engine::SceneRevision), stkcraft_engine::EngineError>,
    ) {
        let chart = matches!(output, ReportOutput::Chart { .. });
        let access_preview = draft.kind == "access" && matches!(output, ReportOutput::Preview);
        let lla_preview = draft.kind == "lla" && matches!(output, ReportOutput::Preview);
        let orbit_preview = draft.kind == "orbit" && matches!(output, ReportOutput::Preview);
        let lighting_preview = draft.kind == "lighting" && matches!(output, ReportOutput::Preview);
        let aer_preview = draft.kind == "aer" && matches!(output, ReportOutput::Preview);
        // A partial worker response must not make a clickable profile available
        // or get traced as a successful preview. A valid empty table has headers.
        let result = result.and_then(|(mut value, revision)| {
            if lighting_preview {
                let invalid = || stkcraft_engine::EngineError::AnalysisWorker;
                let engine = self.engine.lock().map_err(|_| invalid())?;
                if engine.scene_revision().as_ref() != Some(&revision)
                    || !draft.matches(self, &engine)
                    || value.pointer("/stateContext/loadedKernelSetSha256") != Some(&json!(revision.kernel_set_sha256()))
                    || value.pointer("/stateContext/eopSha256") != Some(&json!(revision.eop_sha256()))
                {
                    return Err(stkcraft_engine::EngineError::StaleAnalysis);
                }
                let scene = engine.scenario.as_ref().ok_or_else(invalid)?;
                let id = scene.object(&draft.target).ok_or_else(invalid)?.id();
                let request = stkcraft_engine::LightingPlayback::request(&draft.target, draft.lighting_analytic, &draft.format);
                draft.lighting = Some(Arc::new(
                    stkcraft_engine::LightingPlayback::checked(&value, &request, id, [scene.epoch, scene.start, scene.stop]).ok_or_else(invalid)?,
                ));
            }
            if access_preview {
                let data = crate::analysis::AccessPreview::read(&mut value).ok_or(stkcraft_engine::EngineError::AnalysisWorker)?;
                draft.access = Some(Arc::new(data));
            }
            if lla_preview {
                draft.lla =
                    Some(Arc::new(crate::analysis::LlaPreview::read(&mut value, &draft).ok_or(stkcraft_engine::EngineError::AnalysisWorker)?));
            }
            if orbit_preview {
                let samples = value
                    .get_mut("samples")
                    .filter(|v| v.as_array().is_some_and(|rows| rows.len() <= stkcraft_engine::MAX_REPORT_ROWS))
                    .and_then(|v| serde_json::from_value::<Vec<stkcraft_engine::OrbitSample>>(v.take()).ok())
                    .ok_or(stkcraft_engine::EngineError::AnalysisWorker)?;
                if value.get("content").and_then(|v| v.as_str()).is_none_or(str::is_empty)
                    || value.get("count").and_then(|v| v.as_u64()) != Some(samples.len() as u64)
                    || value.pointer("/stateContext/orbit/sampleSeconds").and_then(|v| v.as_f64()) != Some(draft.sample_s)
                    || stkcraft_engine::OrbitSample::extent(&samples, false).is_none()
                {
                    return Err(stkcraft_engine::EngineError::AnalysisWorker);
                }
                draft.orbit = Some(Arc::new(samples));
            }
            if aer_preview {
                let invalid = || stkcraft_engine::EngineError::AnalysisWorker;
                let count = value.get("count").and_then(|v| v.as_u64()).ok_or_else(invalid)?;
                let verified = value
                    .pointer("/stateContext/access/contextSha256")
                    .and_then(|v| v.as_str())
                    .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
                if !verified {
                    return Err(invalid());
                }
                draft.aer_orientation = Some(crate::analysis::AccessOrientation::read(&value, verified).ok_or_else(invalid)?);
                if value.get("content").and_then(|v| v.as_str()).is_none_or(str::is_empty)
                    || value.get("series").and_then(|v| v.as_str())
                        != match draft.aer_mode {
                            AerMode::Rates => Some("rates"),
                            AerMode::Summary => Some("summary"),
                            AerMode::Geometry => None,
                        }
                    || value.pointer("/stateContext/aer/sampleSeconds").and_then(|v| v.as_f64()) != Some(draft.sample_s)
                {
                    return Err(invalid());
                }
                let rows = value
                    .get_mut(if draft.aer_mode == AerMode::Summary { "summaries" } else { "samples" })
                    .filter(|a| a.as_array().is_some_and(|r| r.len() <= stkcraft_engine::MAX_REPORT_ROWS && r.len() as u64 == count))
                    .ok_or_else(invalid)?
                    .take();
                if draft.aer_mode == AerMode::Summary {
                    let samples = serde_json::from_value::<Vec<stkcraft_engine::AerPassSummary>>(rows).map_err(|_| invalid())?;
                    if value.pointer("/stateContext/aer/algorithm").is_none_or(|v| v != "aer-summary-enu-v1")
                        || value.get("windowCount").and_then(|v| v.as_u64()) != Some(count)
                        || !stkcraft_engine::AerPassSummary::valid_rows(&samples)
                    {
                        return Err(invalid());
                    }
                    // A well-formed summary can still belong to a different
                    // access. Never attach seek targets to the wrong track.
                    if draft.linked {
                        let engine = self.engine.lock().map_err(|_| invalid())?;
                        let run = self.displayed_access(&engine, false).ok_or_else(invalid)?;
                        let expected = run.evidence.as_ref().ok_or_else(invalid)?.context_sha256();
                        if value.pointer("/stateContext/access/contextSha256").and_then(|v| v.as_str()) != Some(expected)
                            || run.revision != revision
                            || run.overlay.windows.len() != samples.len()
                            || samples.iter().zip(&run.overlay.windows).any(|(s, &w)| (s.start_minutes, s.stop_minutes) != w)
                        {
                            return Err(invalid());
                        }
                    }
                    draft.summary = Some(Arc::new(samples));
                } else if draft.aer_mode == AerMode::Rates {
                    let samples = serde_json::from_value::<Vec<stkcraft_engine::AerRateSample>>(rows).map_err(|_| invalid())?;
                    if value.pointer("/stateContext/aer/formula").is_none_or(|v| v != "access.aer.localRates")
                        || (!samples.is_empty() && stkcraft_engine::AerRateSample::peaks(&samples).is_none())
                    {
                        return Err(invalid());
                    }
                    draft.rates = Some(Arc::new(samples));
                } else {
                    let samples = serde_json::from_value::<Vec<stkcraft_engine::AerSample>>(rows).map_err(|_| invalid())?;
                    if !samples.is_empty() && stkcraft_engine::AerSample::profile_bounds(&samples).is_none() {
                        return Err(invalid());
                    }
                    draft.aer = Some(Arc::new(samples));
                }
            }
            Ok((value, revision))
        });
        stkcraft_trace::function_result("ui::finish_report", || {
            json!({"input":{"linked":draft.linked,"chart":chart,"csv":draft.format=="csv","time_scale":"TAI",
                "access_preview":access_preview,"aer_preview":aer_preview,"aer_mode":format!("{:?}",draft.aer_mode),"lla_preview":lla_preview,"orbit_preview":orbit_preview,"sample_s":(orbit_preview||aer_preview||lla_preview).then_some(draft.sample_s)},
                "output":result.as_ref().ok().map(|(v,r)|json!({"rows":v.get("count"),"bytes":v.get("bytes"),
                    "context_sha256":v.pointer("/stateContext/access/contextSha256").or_else(||v.pointer("/stateContext/orbit/contextSha256")).or_else(||v.pointer("/stateContext/lla/contextSha256")).or_else(||v.pointer("/stateContext/lighting/contextSha256")),"kernel_set":r.kernel_set_sha256(),"eop":r.eop_sha256()})),
                "error":result.is_err()})
        });
        match result {
            Ok((mut value, revision)) => {
                let bytes = value.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.report_status = match output {
                    ReportOutput::Preview => {
                        if let Some(serde_json::Value::String(content)) = value.get_mut("content") {
                            self.report_content = std::mem::take(content);
                        }
                        if draft.lighting.is_some() {
                            self.windows.timeline = true;
                        }
                        self.report_preview = Some((revision, draft));
                        let rows = value.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0);
                        format!("{}: {} · {}", self.language.t("Report"), rows, self.report_format)
                    }
                    ReportOutput::Save(path) => format!("{}: {path} ({bytes})", self.language.t("Report saved")),
                    ReportOutput::Chart { path, width, height, .. } => {
                        format!("{}: {path} ({bytes} · {width}x{height})", self.language.t("Chart exported"))
                    }
                };
            }
            Err(err) => {
                if lighting_preview {
                    self.windows.inspector = true;
                    self.active_tab = RightTab::Report;
                }
                let key = if chart { "Chart export failed" } else { "Report failed" };
                self.report_status = format!("{}: {err}", self.language.t(key));
            }
        }
    }

    pub(crate) fn draw_report(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(self.language.t("Kind"));
            let caption = |kind: &str| match kind {
                "lla" => "LLA".to_string(),
                "lighting" => self.language.t("Satellite lighting").into(),
                "aer" => "AER".to_string(),
                other => other.to_string(),
            };
            egui::ComboBox::from_id_salt("report-kind").selected_text(caption(&self.report_kind)).show_ui(ui, |ui| {
                for kind in ["orbit", "lla", "lighting", "access", "aer", "object"] {
                    changed |= ui.selectable_value(&mut self.report_kind, kind.to_string(), caption(kind)).changed();
                }
            });
            egui::ComboBox::from_id_salt("report-format").selected_text(&self.report_format).show_ui(ui, |ui| {
                for format in ["txt", "csv"] {
                    changed |= ui.selectable_value(&mut self.report_format, format.to_string(), format).changed();
                }
            });
        });
        let aer = self.report_kind == "aer";
        let orbit = self.report_kind == "orbit";
        let lla = self.report_kind == "lla";
        if self.report_kind == "lighting" {
            ui.horizontal_wrapped(|ui| {
                let tip = self.language.t("Low precision lighting preview");
                if tool(ui, Icon::Sun, "DE440s · naif0012.tls", true, !self.lighting_analytic).clicked() {
                    changed |= self.lighting_analytic;
                    self.lighting_analytic = false
                }
                if tool(ui, Icon::Warning, tip, true, self.lighting_analytic).clicked() {
                    changed |= !self.lighting_analytic;
                    self.lighting_analytic = true
                }
                ui.label(if self.lighting_analytic { "≈ Meeus" } else { "DE440s" }).on_hover_text(self.language.t("Unverified"));
            });
        }
        let pair = self.report_kind == "access" || aer;
        if pair {
            changed |= ui.checkbox(&mut self.report_use_access, self.language.t("Recompute selected track")).changed();
        }
        if aer || orbit || lla {
            ui.horizontal_wrapped(|ui| {
                ui.label(self.language.t(if aer && self.aer_mode == AerMode::Summary { "Max integration step" } else { "Sample interval" }));
                if orbit || lla {
                    let effective = self.engine.lock().ok().and_then(|e| self.orbit_cadence(&e));
                    let mut auto = self.orbit_sample_s.is_none();
                    if ui.checkbox(&mut auto, self.language.t("Auto")).changed() {
                        self.orbit_sample_s = if auto { None } else { effective };
                        changed = true;
                    }
                    if let Some(seconds) = &mut self.orbit_sample_s {
                        changed |= ui.add(egui::DragValue::new(seconds).range(1e-9..=f64::MAX).suffix(" s")).changed();
                    } else if let Some(s) = effective {
                        ui.monospace(format!("{s} s"));
                    }
                } else {
                    changed |= ui.add(egui::DragValue::new(&mut self.report_sample_s).range(1e-9..=f64::MAX).suffix(" s")).changed();
                }
            });
            if aer {
                ui.horizontal_wrapped(|ui| {
                    for (mode, key, help, id) in [
                        (
                            AerMode::Rates,
                            "AER rates",
                            "Range rate is positive when receding. Angular rates are unavailable at the vertical.",
                            "ui.report.aer_rates",
                        ),
                        (AerMode::Summary, "AER summary", "Per pass: extrema and time averages", "ui.report.aer_summary"),
                    ] {
                        if tool(
                            ui,
                            if mode == AerMode::Rates { Icon::Rates } else { Icon::Summary },
                            &format!("{}\n{}", self.language.t(key), self.language.t(help)),
                            self.panel_analysis.is_none() && self.startup_analysis.is_none(),
                            self.aer_mode == mode,
                        )
                        .clicked()
                        {
                            self.run_command(id);
                        }
                    }
                    if let Some(orientation) = self.report_preview.as_ref().and_then(|(_, draft)| draft.aer_orientation).filter(|_| !changed) {
                        ui.colored_label(Tokens::get().warn, format!("{} · {}", orientation.label(self.language), self.language.t("Unverified")));
                    } else {
                        ui.label(self.language.t("Geometric AER · unverified"));
                    }
                });
            } else if lla {
                ui.horizontal_wrapped(|ui| {
                    for (index, (id, key, icon)) in crate::menus::LLA_VIEWS.into_iter().enumerate() {
                        if tool(ui, icon, self.language.t(key), true, self.lla_view == index).clicked() {
                            self.run_command(id);
                        }
                    }
                    ui.label("ITRF · WGS84");
                });
                let orientation = self.report_preview.as_ref().and_then(|(_, draft)| draft.lla.as_ref()).filter(|_| !changed);
                let note = self.language.t("Unverified");
                ui.colored_label(
                    Tokens::get().warn,
                    orientation.map_or_else(|| note.to_string(), |p| format!("{} · {note}", p.orientation.label(self.language))),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    for (velocity, key, action) in [(false, "Position", "ui.timeline.position"), (true, "Velocity", "ui.timeline.velocity")] {
                        if tool(
                            ui,
                            if velocity { Icon::Velocity } else { Icon::Position },
                            self.language.t(key),
                            true,
                            self.orbit_velocity == velocity,
                        )
                        .clicked()
                        {
                            self.run_command(action);
                        }
                    }
                    ui.label(if self.orbit_velocity { "ICRF · km/s" } else { "ICRF · km" });
                });
                ui.label(self.language.t("Geocentric · unverified"));
            }
        }
        let linked = pair && self.report_use_access;
        let mut available = true;
        let mut duration_minutes = None;
        if linked {
            let engine = self.engine.lock().ok();
            if let Some(run) = engine.as_ref().and_then(|e| self.displayed_access(e, false)) {
                ui.strong(format!("{} → {}", run.overlay.from, run.overlay.to));
                duration_minutes = Some(run.duration_minutes);
                ui.label(format!(
                    "{} {}  ·  {}",
                    run.overlay.windows.len(),
                    self.language.t("window(s)"),
                    crate::timeline::duration_label(run.duration_minutes)
                ));
            } else {
                available = false;
                ui.colored_label(Tokens::get().warn, self.language.t("Access changed. Recompute."));
            }
        } else if self.report_kind != "object" {
            ui.horizontal_wrapped(|ui| {
                ui.label(if pair { self.language.t("From") } else { self.language.t("Target") });
                changed |= ui.add(egui::TextEdit::singleline(&mut self.report_target).desired_width(140.0)).changed();
            });
            if pair {
                ui.horizontal_wrapped(|ui| {
                    ui.label(self.language.t("To"));
                    changed |= ui.add(egui::TextEdit::singleline(&mut self.report_access_to).desired_width(140.0)).changed();
                });
            }
        }
        self.clear_stale_preview();
        if changed {
            self.report_preview = None;
            self.report_content.clear();
            self.report_status = self.language.t("Report: idle").into();
        }
        let idle = self.panel_analysis.is_none() && self.startup_analysis.is_none();
        ui.add_enabled_ui(available, |ui| {
            ui.horizontal_wrapped(|ui| {
                if tool(ui, Icon::Report, self.language.t("Generate"), idle, false).clicked() {
                    self.generate_report();
                }
                if tool(ui, Icon::Save, self.language.t("Save"), idle && (self.report_kind != "lighting" || self.report_preview.is_some()), false)
                    .clicked()
                {
                    self.save_report();
                }
                ui.add(egui::TextEdit::singleline(&mut self.report_save_path).desired_width(160.0));
            });
            // Keep the outcome visible above the independently scrolling
            // table, even when the timeline takes space from the inspector.
            if (lla || self.report_kind == "lighting") && !self.report_status.is_empty() {
                let status = egui::Label::new(&self.report_status).truncate();
                ui.add(status).on_hover_text(&self.report_status);
            }
            if orbit || lla {
                self.draw_state_rows(ui);
            } else if aer {
                if self.aer_mode == AerMode::Summary {
                    self.draw_summary_rows(ui);
                } else {
                    self.draw_aer_rows(ui);
                }
            } else if pair {
                self.draw_access_report_rows(ui);
            } else {
                egui::ScrollArea::vertical().max_height(180.0).id_salt("report-preview").show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut self.report_content).desired_rows(10).desired_width(f32::INFINITY).interactive(false));
                });
            }
            if (orbit || pair) && !(aer && self.aer_mode == AerMode::Summary) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(self.language.t("Chart"));
                    egui::ComboBox::from_id_salt("chart-format").selected_text(&self.report_chart_format).show_ui(ui, |ui| {
                        for format in ["svg", "png"] {
                            ui.selectable_value(&mut self.report_chart_format, format.to_string(), format);
                        }
                    });
                    ui.add(egui::DragValue::new(&mut self.report_width).range(1..=4096).prefix("w "));
                    ui.add(egui::DragValue::new(&mut self.report_height).range(1..=4096).prefix("h "));
                    if tool(ui, Icon::Chart, self.language.t("Export chart"), idle, false).clicked() {
                        self.export_chart();
                    }
                });
            }
            if !lla {
                ui.label(&self.report_status);
            }
        });
        stkcraft_trace::function_result("ui::draw_report", || {
            json!({
                "input":{"linked":linked,"lla_view":lla.then_some(self.lla_view),"idle":idle,"duration_min":duration_minutes,"time_scale":"TAI","aer_mode":format!("{:?}",self.aer_mode)},"output":{"chart_controls":(orbit||pair)&&!(aer&&self.aer_mode==AerMode::Summary),"available":available,"preview":!self.report_content.is_empty()}
            })
        });
    }
}

/// The access line of a 3D export: drawn when active and both endpoints are visible, omitted when
/// the user hid an endpoint (the view cannot draw it either), and any other endpoint failure is an
/// error. DEBUG contract `ui::export_access_overlay`: whether an overlay is active in; the class out
/// (none, drawn or endpoint_hidden) or an error class. Endpoint names are never recorded.
#[cfg(not(target_arch = "wasm32"))]
fn export_access_overlay(
    world: &mut WorldSnapshot,
    overlay: Option<&AccessOverlay>,
    hidden: &std::collections::HashSet<String>,
) -> Result<&'static str, universe::UniverseError> {
    let result = match overlay {
        None => Ok("none"),
        Some(access) if hidden.contains(&access.from) || hidden.contains(&access.to) => Ok("endpoint_hidden"),
        Some(access) => world.add_access(&access.from, &access.to, access.color).map(|()| "drawn"),
    };
    stkcraft_trace::function_result("ui::export_access_overlay", || {
        let input = stkcraft_trace::json!({"active": overlay.is_some()});
        match &result {
            Ok(class) => stkcraft_trace::json!({"input": input, "output": {"class": class}}),
            Err(_) => stkcraft_trace::json!({"input": input, "error_class": "endpoint_unavailable"}),
        }
    });
    result
}

/// The export's single state resolver: the verified snapshot when present, otherwise the
/// interactive resolver (reached only for scenarios without element satellites).
fn export_state(
    engine: &Engine,
    mission: Option<&MissionSnapshot<'_>>,
    name: &str,
    frame: stkcraft_scenario::Frame,
    minutes: f64,
) -> Result<stkcraft_scenario::ObjectState, stkcraft_scenario::ScenarioError> {
    mission.map_or_else(|| engine.interactive_mission_state(name, frame, minutes), |mission| mission.mission_state(name, frame, minutes))
}

/// Element satellites, and sensors on them, are exported only when every one resolves from the
/// verified snapshot: an unverified GM refuses the export instead of dropping the object.
fn export_elements_resolve(engine: &Engine, scenario: &Scenario, mission: Option<&MissionSnapshot<'_>>, options: &SceneOptions) -> bool {
    let visible = |name: &str| !options.hidden_objects.contains(name);
    let elements: std::collections::HashMap<_, _> = scenario
        .satellites
        .iter()
        .filter(|satellite| visible(&satellite.name) && matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_)))
        .map(|satellite| (satellite.name.as_str(), satellite.body))
        .collect();
    let ready = elements.is_empty()
        || mission.is_some_and(|mission| {
            let resolve = |name: &str, frame, minutes| mission.mission_state(name, frame, minutes);
            let sensors = scenario
                .sensors
                .iter()
                .filter(|sensor| visible(&sensor.name))
                .filter_map(|sensor| elements.get(sensor.parent.as_str()).map(|host| (sensor.name.as_str(), *host)));
            elements.iter().map(|(&name, &host)| (name, host)).chain(sensors).all(|(name, host)| {
                stkcraft_scenario::resolve_for_body(scenario, &resolve, name, stkcraft_scenario::Frame::Icrf, engine.minutes, host).is_ok()
            })
        });
    stkcraft_trace::function_result("ui::export_elements_resolve", || {
        json!({"input":{"minutes":engine.minutes,"time_scale":"TAI","frame":"icrf","units":["km","km/s"],
            "elements":elements.len(),"verified_gm":mission.is_some()},"output":{"ready":ready},"error":!ready})
    });
    ready
}
