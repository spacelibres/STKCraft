//! Report and chart generation commands.

use crate::*;

mod access_product;

pub(crate) fn report_kind_name(kind: ReportKind) -> &'static str {
    match kind {
        ReportKind::Orbit => "orbit",
        ReportKind::Access => "access",
        ReportKind::Object => "object",
    }
}

pub(crate) fn report_kind_param(params: &Value) -> Result<ReportKind, EngineError> {
    let value = string_param(params, "kind")?;
    match value.to_ascii_lowercase().as_str() {
        "orbit" => Ok(ReportKind::Orbit),
        "access" => Ok(ReportKind::Access),
        "object" => Ok(ReportKind::Object),
        _ => Err(invalid_params("kind: expected orbit, access or object")),
    }
}

pub(crate) fn report_request(engine: &Engine, params: &Value) -> Result<ReportRequest, EngineError> {
    let result: Result<ReportRequest, EngineError> = (|| {
        let (start, stop) = engine.require_scenario()?.analysis_minutes()?;
        let kind = report_kind_param(params)?;
        let supplied = params.get("windows").is_some() && params.get("expectedContextSha256").is_none();
        if kind != ReportKind::Access && params.get("windows").is_some() {
            return Err(invalid_params("windows require access"));
        }
        if params.get("searchMode").is_some() && (kind != ReportKind::Access || supplied) {
            return Err(invalid_params("searchMode: requires a recomputed access report"));
        }
        if kind == ReportKind::Access {
            if params.get("format").is_some_and(|v| !v.is_string()) {
                return Err(invalid_params("format must be a string"));
            }
            if supplied && ["from", "to", "constraints", "stepSeconds", "toleranceSeconds"].iter().any(|k| params.get(k).is_some()) {
                return Err(invalid_params("windows with solve inputs require expectedContextSha256"));
            }
        }
        let request = ReportRequest {
            kind,
            target: params.get("target").and_then(Value::as_str).unwrap_or("").to_string(),
            from_minutes: optional_number(params, &["fromMinutes"], start)?,
            to_minutes: optional_number(params, &["toMinutes"], stop)?,
        };
        if kind == ReportKind::Orbit {
            if ["from", "to", "constraints", "stepSeconds", "toleranceSeconds", "windows"].iter().any(|k| params.get(k).is_some()) {
                return Err(invalid_params("orbit uses target and sampleSeconds, without access options"));
            }
            if params.get("format").is_some_and(|x| !x.is_string()) {
                return Err(invalid_params("format must be a string"));
            }
            engine.check_oem_interval(&request.target, request.from_minutes, request.to_minutes)?;
        }
        Ok(request)
    })();
    stkcraft_trace::function_result("engine::report_request", || {
        json!({
            "input":{"time_scale":"TAI","custom_start":params.get("fromMinutes").is_some(),"custom_stop":params.get("toMinutes").is_some(),
                "custom_search":params.get("searchMode").is_some(),"precomputed":params.get("windows").is_some()},
            "output":result.as_ref().ok().map(|r|json!({"kind":report_kind_name(r.kind),"from_minutes":r.from_minutes,"to_minutes":r.to_minutes})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn report_format_param(params: &Value, default: &str) -> Result<String, EngineError> {
    let value = params.get("format").and_then(Value::as_str).unwrap_or(default).to_ascii_lowercase();
    match value.as_str() {
        "txt" | "csv" => Ok(value),
        _ => Err(invalid_params("format: expected txt or csv")),
    }
}

struct ReportWindows {
    windows: Vec<AccessWindow>,
    /// Only a run performed for this request can populate search evidence.
    computed: Option<Value>,
}

fn report_windows(mission: &MissionSnapshot<'_>, params: &Value, request: &ReportRequest) -> Result<ReportWindows, EngineError> {
    let result: Result<ReportWindows, EngineError> = (|| {
        let expected = params
            .get("expectedContextSha256")
            .map(|v| {
                v.as_str()
                    .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                    .ok_or_else(|| invalid_params("expectedContextSha256: expected SHA-256"))
            })
            .transpose()?;
        let supplied = if let Some(value) = params.get("windows") {
            let values = value.as_array().ok_or_else(|| invalid_params("windows: expected an array"))?;
            // Enforce the report budget before allocating the second copy of the windows.
            if values.len() > stkcraft_report::MAX_REPORT_ROWS {
                return Err(ReportError::TooManyRows.into());
            }
            let mut windows = Vec::with_capacity(values.len());
            for value in values {
                // Do not accept conflicting aliases, undeclared durations or per-row provenance.
                if value.as_object().is_none_or(|row| row.len() != 2) {
                    return Err(invalid_params("windows: expected exactly start and end fields"));
                }
                let start = value
                    .get("startMinutes")
                    .or_else(|| value.get("start"))
                    .and_then(Value::as_f64)
                    .ok_or_else(|| invalid_params("windows: startMinutes must be a number"))?;
                let end = value
                    .get("endMinutes")
                    .or_else(|| value.get("end"))
                    .and_then(Value::as_f64)
                    .ok_or_else(|| invalid_params("windows: endMinutes must be a number"))?;
                if !start.is_finite() || !end.is_finite() || end < start {
                    return Err(invalid_params("windows: startMinutes/endMinutes must be finite and increasing"));
                }
                windows.push(AccessWindow { start_minutes: start, stop_minutes: end });
            }
            if expected.is_none() {
                return Ok(ReportWindows { windows, computed: None });
            }
            Some(windows)
        } else {
            None
        };
        let run = super::access_run(mission, params, request.from_minutes, request.to_minutes)?;
        if let Some(hash) = expected {
            let actual = run.context.pointer("/access/contextSha256").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?;
            if !hash.eq_ignore_ascii_case(actual)
                || supplied.is_some_and(|prior| {
                    prior.len() != run.windows.len()
                        || prior.iter().zip(&run.windows).any(|(a, b)| a.start_minutes != b.start_minutes || a.stop_minutes != b.stop_minutes)
                })
            {
                return Err(EngineError::StaleAnalysis);
            }
        }
        Ok(ReportWindows { windows: run.windows, computed: Some(run.context) })
    })();
    stkcraft_trace::function_result("engine::report_windows", || {
        json!({
            "input":{"kind":report_kind_name(request.kind),"time_scale":"TAI","precomputed":params.get("windows").is_some(),"expected":params.get("expectedContextSha256").is_some(),
                "from_minutes":request.from_minutes,"to_minutes":request.to_minutes},
            "output":result.as_ref().ok().map(|r|json!({"windows":r.windows.len(),"computed":r.computed.is_some(),"context_sha256":r.computed.as_ref().and_then(|c|c.pointer("/access/contextSha256"))})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn report_path(params: &Value) -> Result<PathBuf, EngineError> {
    let path = PathBuf::from(string_param(params, "path")?);
    stkcraft_scenario::validate_scenario_path(&path)?;
    Ok(path)
}

pub(crate) fn write_report_bytes(path: &Path, bytes: &[u8]) -> Result<u64, EngineError> {
    std::fs::write(path, bytes).map_err(|error| EngineError::InvalidParams(format!("path: cannot write {}: {error}", path.display())))?;
    u64::try_from(bytes.len()).map_err(|_| invalid_params("report is too large"))
}

pub(crate) fn report_dimension(params: &Value, key: &str, default: u32) -> Result<u32, EngineError> {
    match params.get(key) {
        Some(value) => {
            let number = value.as_u64().ok_or_else(|| invalid_params(format!("{key}: expected an integer in 1..={MAX_CHART_PIXELS}")))?;
            if number == 0 || number > u64::from(MAX_CHART_PIXELS) {
                return Err(invalid_params(format!("{key}: expected an integer in 1..={MAX_CHART_PIXELS}")));
            }
            u32::try_from(number).map_err(|_| invalid_params(format!("{key}: expected an integer in 1..={MAX_CHART_PIXELS}")))
        }
        None => Ok(default),
    }
}

fn numeric_orbit(
    mission: &MissionSnapshot<'_>,
    scene: &Scenario,
    request: &ReportRequest,
    params: &Value,
) -> Result<Option<stkcraft_report::orbit::Table>, EngineError> {
    let orbit = request.kind == ReportKind::Orbit;
    let step = params.get("sampleSeconds");
    let result = (|| {
        if !orbit {
            return Ok(None);
        }
        let seconds = step.map(|v| v.as_f64().ok_or_else(|| invalid_params("sampleSeconds must be a number"))).transpose()?;
        let table = stkcraft_report::orbit::sample(scene, request, seconds, &|name, frame, t| mission.mission_state(name, frame, t))?;
        Ok(Some(table))
    })();
    let count = result.as_ref().ok().and_then(Option::as_ref).map(|t| t.rows().len());
    stkcraft_trace::function_result("engine::numeric_orbit", || {
        json!({"input":{"orbit":orbit,"object_id":scene.object(&request.target).map(ObjectRef::id),
        "span_min":[request.from_minutes,request.to_minutes],"sample_s":step.and_then(Value::as_f64),"frame":"ICRF","time_scale":"TAI"},
        "output":{"samples":count},"error":result.as_ref().err().map(error_class)})
    });
    result
}

pub(crate) fn cmd_report_preview(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    // Guard direct handler calls too. All report kinds share the export-capable generator.
    let destination = params.get("path").is_some();
    let result = if destination { Err(invalid_params("report.preview does not accept a path")) } else { cmd_report_generate(engine, params) };
    stkcraft_trace::function_result("engine::cmd_report_preview", || {
        json!({"input":{"destination":destination,"time_scale":"TAI","pinned":params.get("expectedContextSha256").is_some()},
            "output":result.as_ref().ok().map(|v|json!({"kind":v.get("kind"),"rows":v.get("count"),
                "frame":v.pointer("/stateContext/frame"),"eop":v.get("eopSource"),
                "context":v.pointer("/stateContext/access/contextSha256")})),
            "error":result.as_ref().err().map(error_class)})
    });
    result
}

pub(crate) fn cmd_report_generate(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let response: Result<Value, EngineError> = (|| {
        if params.get("kind").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case("lighting")) {
            return crate::lighting::generate(engine, params);
        }
        if params.get("sunSource").is_some() {
            return Err(invalid_params("sunSource requires a lighting report"));
        }
        if params.get("kind").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case("lla")) {
            return crate::lla::generate(engine, params);
        }
        if super::aer::requested(params, false)? {
            return super::aer::generate(engine, params, false);
        }
        let request = report_request(engine, params)?;
        if request.kind == ReportKind::Access {
            return access_product::generate(engine, params, &request, false);
        }
        let format = report_format_param(params, "txt")?;
        let mission = engine.mission_snapshot();
        let scenario = engine.require_scenario()?;
        let orbit = numeric_orbit(&mission, scenario, &request, params)?;
        let mut report = match &orbit {
            Some(table) => table.report(&request.target),
            None => generate_report(scenario, &[], &request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?,
        };
        // An element sensor's binding belongs to its parent. Preserve the
        // sensor as report target while sourcing GM and host by mount.
        let elements_owner = orbit.as_ref().and_then(|_| element_satellite(scenario, &request.target));
        let gm_source = elements_owner.and_then(|sat| mission.orbit_gm_bindings().remove(&sat.name));
        if let (Some(satellite), Some(binding)) = (elements_owner, gm_source.as_ref()) {
            let OrbitSource::Elements(elements) = satellite.orbit_source else {
                return Err(invalid_params("missing element model"));
            };
            report.columns.extend(
                [
                    "frame",
                    "origin",
                    "parent_body",
                    "parent_state_source",
                    "orbit_model",
                    "element_epoch_tai_s",
                    "perturbations",
                    "dynamical_convention",
                    "velocity_time_scale",
                    "time_conversion_model",
                    "gm_naif_id",
                    "gm_variable",
                    "gm_sha256",
                    "gm_bits",
                    "gm_value",
                    "gm_unit",
                    "gm_source_kind",
                ]
                .into_iter()
                .map(str::to_string),
            );
            // Provenance uses the report's own sample grid; a mismatch is an error, never a shifted column.
            let samples = orbit.as_ref().ok_or(EngineError::AnalysisWorker)?.rows();
            if samples.len() != report.rows.len() {
                return Err(invalid_params("orbit report sample mismatch"));
            }
            for (row, sample) in report.rows.iter_mut().zip(samples) {
                let minutes = sample.minutes;
                let host_source = mission.orbit_host_source(&satellite.name, minutes)?;
                row.extend([
                    "ICRF".into(),
                    "geocentric".into(),
                    body_slug(satellite.body),
                    host_source,
                    "two-body".into(),
                    elements.epoch_tai.to_string(),
                    "none".into(),
                    match binding.dynamical_convention {
                        DynamicalConvention::GeocentricTtScaled => "geocentricTtScaled",
                        DynamicalConvention::BarycentricTdbScaled => "barycentricTdbScaled",
                    }
                    .into(),
                    "TAI".into(),
                    match binding.dynamical_convention {
                        DynamicalConvention::GeocentricTtScaled => "TT-TAI fixed offset",
                        DynamicalConvention::BarycentricTdbScaled => "TDB-scaled elements unavailable",
                    }
                    .into(),
                    binding.naif_id.to_string(),
                    binding.variable.clone(),
                    binding.sha256.clone(),
                    binding.gm_bits.clone(),
                    binding.validate()?.to_string(),
                    "km**3/s**2".into(),
                    "user-supplied".into(),
                ]);
            }
        }
        let eop = eop_source(scenario);
        let context = report_context(engine, None, &request, report.rows.len(), orbit.as_ref())?;
        let mut content = report_content_with_eop(&format, &report, eop);
        content.insert_str(0, &daily_eop_comment(&context));
        // Readers of the default ten-interval format expect the header immediately
        // after any EOP warning. Explicit cadence exports carry an extra metadata line.
        if let Some(seconds) = orbit.as_ref().and_then(|t| t.step_s) {
            let digest = context.pointer("/orbit/contextSha256").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?;
            let epoch = scenario.epoch.parts()?;
            let meta = format!(
                "# orbit-icrf-v1 geocentric ICRF TAI min km km/s unverified epochTaiSeconds={} epochTaiNanoseconds={} sampleSeconds={seconds} eopSource={eop} contextSha256={digest}\n",
                epoch.seconds, epoch.nanoseconds
            );
            let prefix = usize::from(format == "txt") + usize::from(eop == "zero_default");
            let offset = content.split_inclusive('\n').take(prefix).map(str::len).sum();
            content.insert_str(offset, &meta);
        }
        let mut result = json!({
            "kind": report_kind_name(request.kind),
            "target": request.target,
            "format": format,
            "title": report.title,
            "columns": report.columns,
            "rows": report.rows,
            "count": report.rows.len(),
            "content": content,
            "eopSource": eop,
        });
        if let Some(table) = orbit {
            result["samples"] = serde_json::to_value(table.rows()).map_err(|_| EngineError::AnalysisWorker)?;
        }
        result["stateContext"] = context;
        if let Some(binding) = gm_source {
            result["gmSource"] = json!({"body":binding.naif_id,"sha256":binding.sha256,"variable":binding.variable,"gmBits":binding.gm_bits,"gm":binding.validate()?,"unit":"km**3/s**2","sourceKind":"user-supplied","dynamicalConvention":binding.dynamical_convention,"integrity":"content-matched"});
        }
        if params.get("path").is_some() {
            let path = report_path(params)?;
            engine.check_source_output(&path)?;
            let bytes = engine.analysis.write_output(&path, content.as_bytes())?;
            result["path"] = json!(path.display().to_string());
            result["bytes"] = json!(bytes);
        }
        Ok(result)
    })();
    stkcraft_trace::function_result("engine::cmd_report_generate", || {
        json!({
            "input":{"supplied_windows":params.get("windows").is_some(),"export":params.get("path").is_some(),"time_scale":"TAI"},
            "output":response.as_ref().ok().map(|v|json!({"kind":v.get("kind"),"rows":v.get("count"),"frame":v.pointer("/stateContext/frame"),
                "position_source_id":v.pointer("/stateContext/sources/0/positionSourceId"),"mode":v.pointer("/stateContext/access/search/mode"),"eop_source":v.get("eopSource")})),
            "error":response.as_ref().err().map(error_class)
        })
    });
    response
}

/// The line report files and charts carry when the zero-EOP default was used.
pub(crate) const ZERO_EOP_REPORT_LINE: &str = "EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)";

/// Report file content: TXT gets the zero-EOP line under its title and CSV a leading `# ` comment
/// line, only when `eop` is `zero_default`. DEBUG contract `engine::report_content_with_eop`: format
/// and EOP class in; whether the line was added and the content byte count out. Report text, object
/// names and paths are never recorded.
fn report_content_with_eop(format: &str, report: &stkcraft_report::Report, eop: &'static str) -> String {
    let labelled = eop == "zero_default";
    let csv = format == "csv";
    let content = match (csv, labelled) {
        (true, false) => to_csv(report),
        (true, true) => format!("# {ZERO_EOP_REPORT_LINE}\n{}", to_csv(report)),
        (false, false) => to_txt(report),
        (false, true) => {
            let text = to_txt(report);
            match text.split_once('\n') {
                Some((title, rest)) => format!("{title}\n{ZERO_EOP_REPORT_LINE}\n{rest}"),
                None => format!("{text}\n{ZERO_EOP_REPORT_LINE}\n"),
            }
        }
    };
    stkcraft_trace::function_result(
        "engine::report_content_with_eop",
        || json!({"input": {"format": if csv { "csv" } else { "txt" }, "eop_source": eop}, "output": {"eop_line": labelled, "bytes": content.len()}}),
    );
    content
}

pub(crate) fn cmd_report_chart(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        if super::aer::requested(params, true)? {
            return super::aer::generate(engine, params, true);
        }
        let request = report_request(engine, params)?;
        if request.kind == ReportKind::Access {
            return access_product::generate(engine, params, &request, true);
        }
        // A list of objects supplies no numerical series or axis bounds.
        if request.kind == ReportKind::Object {
            return Err(invalid_params("object inventory supports TXT and CSV reports only"));
        }
        let format = string_param(params, "format")?.to_ascii_lowercase();
        if !matches!(format.as_str(), "svg" | "png") {
            return Err(invalid_params("format: expected svg or png"));
        }
        let width = report_dimension(params, "width", 800)?;
        let height = report_dimension(params, "height", 500)?;
        let mission = engine.mission_snapshot();
        if request.kind == ReportKind::Orbit
            && let Some(sat) = element_satellite(engine.require_scenario()?, &request.target)
            && mission.orbit_gm_bindings().contains_key(&sat.name)
        {
            return Err(invalid_params("element chart export unavailable: the chart format does not yet preserve GM provenance"));
        }
        let scenario = engine.require_scenario()?;
        let velocity = match params.get("series") {
            None => false,
            Some(v) if request.kind == ReportKind::Orbit && v == "velocity" => true,
            Some(v) if request.kind == ReportKind::Orbit && v == "position" => false,
            Some(_) => return Err(invalid_params("series requires orbit and position or velocity")),
        };
        let orbit = numeric_orbit(&mission, scenario, &request, params)?;
        let table = orbit.ok_or(EngineError::AnalysisWorker)?;
        let count = table.rows().len();
        let mut title = format!("Orbit state: {}", request.target);
        let eop = eop_source(scenario);
        let context = report_context(engine, None, &request, count, Some(&table))?;
        if eop == "zero_default" {
            title = format!("{title} · {ZERO_EOP_REPORT_LINE}");
        }
        let path = report_path(params)?;
        let meta = stkcraft_report::orbit::ChartContext {
            object_id: scenario.object(&request.target).ok_or(EngineError::StaleAnalysis)?.id(),
            velocity,
            epoch: scenario.epoch.parts()?,
            start: scenario.time_at(request.from_minutes)?.parts()?,
            zero_eop: eop == "zero_default",
            context_sha256: context.pointer("/orbit/contextSha256").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?,
        };
        let bytes = table.chart(width, height, format == "svg", &meta)?;
        engine.check_source_output(&path)?;
        let bytes = engine.analysis.write_output(&path, &bytes)?;
        let mut response = json!({
            "kind": report_kind_name(request.kind),
            "format": format,
            "path": path.display().to_string(),
            "bytes": bytes,
            "width": width,
            "height": height,
            "title": title,
            "count": count,
            "eopSource": eop,
        });
        response["series"] = json!(if velocity { "velocity" } else { "position" });
        response["stateContext"] = context;
        Ok(response)
    })();
    stkcraft_trace::function_result("engine::cmd_report_chart", || {
        json!({
            "input":{"width_px":params.get("width").and_then(Value::as_u64),"height_px":params.get("height").and_then(Value::as_u64),"precomputed":params.get("windows").is_some()},
            "output":result.as_ref().ok().map(|v|json!({"rows":v.get("count"),"bytes":v.get("bytes"),"frame":v.pointer("/stateContext/frame"),
                "position_source_id":v.pointer("/stateContext/sources/0/positionSourceId"),"mode":v.pointer("/stateContext/access/search/mode"),"eop_source":v.get("eopSource")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
