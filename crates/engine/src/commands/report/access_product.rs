//! Timeline clips are assertions when accompanied by the originating solve
//! digest. Without that digest external rows remain explicitly unverified.
use super::*;
use stkcraft_report::access::{ChartContext, access_report};
use stkcraft_trace::function_result;

pub(super) fn generate(engine: &mut Engine, params: &Value, request: &ReportRequest, chart: bool) -> Result<Value, EngineError> {
    let result = (|| {
        let format = if chart {
            let f = string_param(params, "format")?.to_ascii_lowercase();
            if !matches!(f.as_str(), "svg" | "png") {
                return Err(invalid_params("format: expected svg or png"));
            }
            f
        } else {
            report_format_param(params, "txt")?
        };
        let scene = engine.require_scenario()?;
        let mission = engine.mission_snapshot();
        let ReportWindows { windows, computed } = report_windows(&mission, params, request)?;
        let table = access_report(scene, request, &windows)?;
        let rows = table.rows();
        let set = table.intervals();
        let (start, stop) = set.range;
        let epoch = scene.epoch.parts()?;
        let mut ids = None;
        let (source, eop, solve) = if let Some(ctx) = &computed {
            let from = scene.object(string_param(params, "from")?).ok_or(EngineError::StaleAnalysis)?.id();
            let to = scene.object(string_param(params, "to")?).ok_or(EngineError::StaleAnalysis)?.id();
            ids = Some((from, to));
            let hash = ctx.pointer("/access/contextSha256").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?;
            let mode = ctx.pointer("/access/search/mode").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?;
            let step = ctx.pointer("/access/stepSeconds").and_then(Value::as_f64).ok_or(EngineError::AnalysisWorker)?;
            let tol = ctx.pointer("/access/toleranceSeconds").and_then(Value::as_f64).ok_or(EngineError::AnalysisWorker)?;
            (
                "computed",
                eop_source(scene),
                format!(" fromId={from} toId={to} searchMode={mode} stepSeconds={step} toleranceSeconds={tol} contextSha256={hash}"),
            )
        } else {
            ("supplied", "unverified", String::new())
        };
        let context = report_context(engine, computed, request, rows.len(), None)?;
        // A context digest identifies solve inputs. Bind ordered output values
        // and full domain separately, including when no solve was performed.
        let source_hash = context.pointer("/access/contextSha256");
        let algorithm = "access-intervals-tai-v2";
        let formula = formula_reference("access.interval.accumulate");
        let inputs = formula["inputsSha256"].as_str().ok_or(EngineError::AnalysisWorker)?;
        let encoded = serde_json::to_vec(&(algorithm, epoch, start, stop, source, source_hash, rows, inputs, set.any.total_ns, set.gaps.total_ns))
            .map_err(|_| invalid_params("cannot encode access table"))?;
        let digest = format!("{:x}", Sha256::digest(encoded));
        let mut reply = json!({"kind":"access","format":format,"count":rows.len(),"eopSource":eop,
            "intervalSummary":{"algorithm":algorithm,"formula":formula,"algorithmStatus":"unproved",
                "spanNs":set.span_ns.to_string(),"accessNs":set.any.total_ns.to_string(),"gapNs":set.gaps.total_ns.to_string(),"epochTai":epoch,"fromMinutes":start,"toMinutes":stop,"timeScale":"TAI",
                "accessSeconds":set.any.total_seconds,"gapCount":set.gaps.windows.len(),"gapSeconds":set.gaps.total_seconds,
                "source":source,"accuracy":"unverified","tableSha256":digest}});
        reply["stateContext"] = context;
        let bytes = if chart {
            let width = report_dimension(params, "width", 800)?;
            let height = report_dimension(params, "height", 500)?;
            let meta =
                ChartContext { epoch, start: scene.time_at(start)?.parts()?, endpoints: ids, zero_eop: eop == "zero_default", table_sha256: &digest };
            let image = table.chart(width, height, format == "svg", &meta)?;
            let title = match eop {
                "zero_default" => format!("Access windows · {ZERO_EOP_REPORT_LINE}"),
                "unverified" => "Supplied windows · unverified".into(),
                _ => "Access windows".into(),
            };
            reply["title"] = json!(title);
            reply["width"] = json!(width);
            reply["height"] = json!(height);
            Some(image)
        } else {
            let report = table.report();
            let mut content = report_content_with_eop(&format, &report, eop);
            let prefix = usize::from(format == "txt") + usize::from(eop == "zero_default");
            let offset = content.split_inclusive('\n').take(prefix).map(str::len).sum();
            let meta = format!(
                "# {algorithm} TAI min unverified source={source} epochTaiSeconds={} epochTaiNanoseconds={} fromMinutes={start} toMinutes={stop} eopSource={eop}{solve} tableSha256={digest} accessNs={} gapNs={} spanNs={} accumulateInputsSha256={inputs}\n",
                epoch.seconds, epoch.nanoseconds, set.any.total_ns, set.gaps.total_ns, set.span_ns
            );
            content.insert_str(offset, &geometry_comments(&reply["stateContext"]));
            content.insert_str(offset, &daily_eop_comment(&reply["stateContext"]));
            content.insert_str(offset, &meta);
            reply["target"] = json!(request.target);
            reply["title"] = json!(report.title);
            reply["columns"] = json!(report.columns);
            reply["rows"] = json!(report.rows);
            reply["samples"] = serde_json::to_value(rows).map_err(|_| EngineError::AnalysisWorker)?;
            let output = params.get("path").map(|_| content.as_bytes().to_vec());
            reply["content"] = Value::String(content);
            output
        };
        if let Some(bytes) = bytes {
            let path = report_path(params)?;
            engine.check_source_output(&path)?;
            let written = engine.analysis.write_output(&path, &bytes)?;
            reply["path"] = json!(path.display().to_string());
            reply["bytes"] = json!(written);
        }
        Ok(reply)
    })();
    function_result("engine::access_product::generate", || {
        json!({
        "input":{"chart":chart,"export":params.get("path").is_some(),"span_min":[request.from_minutes,request.to_minutes],
            "expected":params.get("expectedContextSha256").is_some(),"time_scale":"TAI","unit":"min"},
        "output":result.as_ref().ok().map(|v|json!({"windows":v.get("count"),"bytes":v.get("bytes"),"source":v.pointer("/intervalSummary/source"),
            "total_ns":v.pointer("/intervalSummary/accessNs"),"span_ns":v.pointer("/intervalSummary/spanNs"),
            "los_tests":v.pointer("/stateContext/access/geometry/lineOfSightTests"),"context_sha256":v.pointer("/stateContext/access/contextSha256"),"table_sha256":v.pointer("/intervalSummary/tableSha256")})),
        "error":result.as_ref().err().map(error_class)})
    });
    result
}
