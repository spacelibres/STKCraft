//! Report and chart generation commands.

use crate::*;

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
    let scenario = engine.require_scenario()?;
    let kind = report_kind_param(params)?;
    let target = params.get("target").and_then(Value::as_str).unwrap_or("").to_string();
    let from_minutes = optional_number(params, &["fromMinutes"], 0.0)?;
    let default_stop = scenario.stop.duration_since(scenario.epoch)?.seconds_f64() / 60.0;
    let to_minutes = optional_number(params, &["toMinutes"], default_stop)?;
    Ok(ReportRequest { kind, target, from_minutes, to_minutes })
}

pub(crate) fn report_format_param(params: &Value, default: &str) -> Result<String, EngineError> {
    let value = params.get("format").and_then(Value::as_str).unwrap_or(default).to_ascii_lowercase();
    match value.as_str() {
        "txt" | "csv" => Ok(value),
        _ => Err(invalid_params("format: expected txt or csv")),
    }
}

pub(crate) fn report_windows(
    engine: &Engine,
    mission: &MissionSnapshot<'_>,
    params: &Value,
    request: &ReportRequest,
) -> Result<Vec<AccessWindow>, EngineError> {
    if let Some(value) = params.get("windows") {
        let values = value.as_array().ok_or_else(|| invalid_params("windows: expected an array"))?;
        let mut windows = Vec::with_capacity(values.len());
        for value in values {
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
        return Ok(windows);
    }
    if request.kind != ReportKind::Access {
        return Ok(Vec::new());
    }
    let scenario = engine.require_scenario()?;
    let from = string_param(params, "from")?;
    let to = string_param(params, "to")?;
    let step_s = optional_number(params, &["stepSeconds"], scenario.access.step_seconds)?;
    let tolerance_s = optional_number(params, &["toleranceSeconds"], scenario.access.tolerance_seconds)?;
    let constraints = access_constraints(params)?;
    let access_request = AccessRequest {
        from: from.to_string(),
        to: to.to_string(),
        start_minutes: request.from_minutes,
        stop_minutes: request.to_minutes,
        step_s,
        tolerance_s,
        constraints,
    };
    Ok(compute_access_with_resolver(scenario, &access_request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?)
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

pub(crate) fn cmd_report_generate(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let request = report_request(engine, params)?;
    let format = report_format_param(params, "txt")?;
    let mission = engine.mission_snapshot();
    let windows = report_windows(engine, &mission, params, &request)?;
    let scenario = engine.require_scenario()?;
    let mut report = generate_report(scenario, &windows, &request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?;
    let gm_source = if request.kind == ReportKind::Orbit { mission.orbit_gm_bindings().remove(&request.target) } else { None };
    if let Some(binding) = gm_source.as_ref() {
        let satellite = scenario.satellite(&request.target)?;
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
                "gm_path",
                "gm_source_kind",
            ]
            .into_iter()
            .map(str::to_string),
        );
        // Provenance uses the report's own sample grid; a mismatch is an error, never a shifted column.
        let times = orbit_sample_minutes(&request)?;
        if times.len() != report.rows.len() {
            return Err(invalid_params("orbit report rows do not match the report sample grid"));
        }
        for (row, minutes) in report.rows.iter_mut().zip(times) {
            let host_source = mission.orbit_host_source(&request.target, minutes)?;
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
                binding.path.clone(),
                "user-supplied".into(),
            ]);
        }
    }
    let eop = eop_source(engine.require_scenario()?);
    let content = report_content_with_eop(&format, &report, eop);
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
    if let Some(binding) = gm_source {
        result["gmSource"] = json!({"body":binding.naif_id,"path":binding.path,"sha256":binding.sha256,"variable":binding.variable,"gmBits":binding.gm_bits,"gm":binding.validate()?,"unit":"km**3/s**2","sourceKind":"user-supplied","dynamicalConvention":binding.dynamical_convention,"integrity":"content-matched"});
    }
    if params.get("path").is_some() {
        let path = report_path(params)?;
        let bytes = write_report_bytes(&path, content.as_bytes())?;
        result["path"] = json!(path.display().to_string());
        result["bytes"] = json!(bytes);
    }
    Ok(result)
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
    let request = report_request(engine, params)?;
    let format = string_param(params, "format")?.to_ascii_lowercase();
    if !matches!(format.as_str(), "svg" | "png") {
        return Err(invalid_params("format: expected svg or png"));
    }
    let width = report_dimension(params, "width", 800)?;
    let height = report_dimension(params, "height", 500)?;
    let mission = engine.mission_snapshot();
    if request.kind == ReportKind::Orbit && mission.orbit_gm_bindings().contains_key(&request.target) {
        return Err(invalid_params("element chart export unavailable: the chart format does not yet preserve GM provenance"));
    }
    let windows = report_windows(engine, &mission, params, &request)?;
    let scenario = engine.require_scenario()?;
    let mut report = generate_report(scenario, &windows, &request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?;
    let eop = eop_source(scenario);
    if eop == "zero_default" {
        // The chart image carries the zero-EOP line in its title, like the report files.
        report.title = format!("{} · {ZERO_EOP_REPORT_LINE}", report.title);
    }
    let path = report_path(params)?;
    let bytes = match format.as_str() {
        "svg" => chart_svg(&report, width, height).into_bytes(),
        _ => chart_png(&report, width, height)?,
    };
    let bytes = write_report_bytes(&path, &bytes)?;
    Ok(json!({
        "kind": report_kind_name(request.kind),
        "format": format,
        "path": path.display().to_string(),
        "bytes": bytes,
        "width": width,
        "height": height,
        "title": report.title,
        "count": report.rows.len(),
        "eopSource": eop,
    }))
}
