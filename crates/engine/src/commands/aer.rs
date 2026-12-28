//! Ground-based geometric AER over a freshly solved access. Both reports
//! and charts take this path, including guarded background publication.
use crate::*;
use stkcraft_report::aer::{ChartContext, DailyQuality, Series, sample, summarize};
use stkcraft_trace::function_result;

pub(super) fn requested(params: &Value, chart: bool) -> Result<bool, EngineError> {
    let aer = params.get("kind").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case("aer"));
    let sample = params.get("sampleSeconds").is_some();
    let expected = params.get("expectedContextSha256").is_some();
    let options = sample || expected;
    let kind = params.get("kind").and_then(Value::as_str);
    let access = kind.is_some_and(|s| s.eq_ignore_ascii_case("access"));
    let orbit = kind.is_some_and(|s| s.eq_ignore_ascii_case("orbit"));
    let result = if params.get("series").is_some() && !(aer || (orbit && chart)) {
        Err(invalid_params("series requires AER or an orbit chart"))
    } else if !aer && ((expected && !access) || (sample && !orbit)) {
        Err(invalid_params("sampleSeconds requires orbit or aer, expectedContextSha256 requires access or aer"))
    } else {
        Ok(aer)
    };
    function_result(
        "engine::aer::requested",
        || json!({"input":{"aer_options":options,"chart":chart,"access":access,"expected":expected,"sample":sample},"output":{"aer":aer},"error":result.is_err()}),
    );
    result
}

pub(super) fn generate(engine: &mut Engine, params: &Value, chart: bool) -> Result<Value, EngineError> {
    let result = (|| {
        if params.get("target").is_some() || params.get("windows").is_some() {
            return Err(invalid_params("AER requires from and to, without target or supplied windows"));
        }
        let series = match params.get("series") {
            None => Some(Series::Geometry),
            Some(v) if v == "geometry" => Some(Series::Geometry),
            Some(v) if v == "rates" => Some(Series::Rates),
            Some(v) if v == "summary" && !chart => None,
            Some(_) => return Err(invalid_params("AER series requires geometry, rates or summary (table only)")),
        };
        let rates = series == Some(Series::Rates);
        let step = optional_number(params, &["sampleSeconds"], 60.)?;
        if !step.is_finite() || step < 1e-9 {
            return Err(invalid_params("sampleSeconds must be at least 1 ns"));
        }
        let expected = params
            .get("expectedContextSha256")
            .map(|v| {
                v.as_str()
                    .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or_else(|| invalid_params("expectedContextSha256: expected SHA-256"))
            })
            .transpose()?;
        let format = if chart {
            let format = string_param(params, "format")?.to_ascii_lowercase();
            if !matches!(format.as_str(), "png" | "svg") {
                return Err(invalid_params("format: expected svg or png"));
            }
            format
        } else {
            if params.get("format").is_some_and(|s| !s.is_string()) {
                return Err(invalid_params("format: expected csv or txt"));
            }
            report_format_param(params, "txt")?
        };
        let scene = engine.require_scenario()?;
        let (start, stop) = scene.analysis_minutes()?;
        let span = (optional_number(params, &["fromMinutes"], start)?, optional_number(params, &["toMinutes"], stop)?);
        let mission = engine.mission_snapshot();
        let run = super::access_run(&mission, params, span.0, span.1)?;
        let mut context = run.context;
        let digest = context.pointer("/access/contextSha256").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?.to_owned();
        if expected.is_some_and(|s| !s.eq_ignore_ascii_case(&digest)) {
            return Err(EngineError::StaleAnalysis);
        }
        let resolve = |name: &str, frame, t| mission.mission_state(name, frame, t);
        let epoch = scene.epoch.parts()?;
        let eop = eop_source(scene);
        let from_id = scene.object(&run.request.from).ok_or(EngineError::StaleAnalysis)?.id();
        let to_id = scene.object(&run.request.to).ok_or(EngineError::StaleAnalysis)?.id();
        context["aer"] = json!({"algorithm":"aer-enu-v1","formula":"access.aer.localHorizontal","axes":"geodetic-enu",
            "epochTai":epoch,"sampleSeconds":step,"startMinutes":span.0,"stopMinutes":span.1,"grid":"window-start-plus-exact-end-min-three",
            "lightTime":false,"aberration":false,"refraction":false,"azimuth":"north-clockwise-null-at-vertical"});
        if rates {
            let info = &mut context["aer"];
            info["algorithm"] = json!("aer-rates-enu-v1");
            info["formula"] = json!("access.aer.localRates");
            info["series"] = json!("rates");
            info["units"] = json!(["deg/s", "deg/s", "km/s"]);
            info["rangeRatePositive"] = json!("receding");
            info["angularRatesAtVertical"] = json!("undefined");
        }
        let mut reply = json!({"kind":"aer","format":format,"title":"Geometric AER","from":run.request.from,"to":run.request.to,
            "count":run.windows.len(),"windowCount":run.windows.len(),"eopSource":eop,"sampleSeconds":step});
        if rates {
            reply["title"] = json!("Geometric AER rates");
            reply["series"] = json!("rates");
        }
        reply["stateContext"] = context;
        let mut content = String::new();
        if eop == "zero_default" {
            content.push_str(&format!("# {ZERO_EOP_REPORT_LINE}\n"));
        }
        content.push_str(&daily_eop_comment(&reply["stateContext"]));
        // Site::at evaluates both angles and rates for every sample,
        // including summary probes, independently of the displayed series.
        let sampled = |evaluations: u64| -> Result<Value, EngineError> {
            let used = evaluations > 0;
            let formulas =
                geometry_references(&[("access.aer.localHorizontal", used), ("access.aer.localRates", used), ("access.range.rate", used)])?;
            let mut geometry = json!({"scope":"reportGeometry","evaluations":evaluations,"algorithmStatus":if used {"unproved"} else {"notEvaluated"},"formulas":formulas});
            if used {
                geometry["localHorizontal"] = stkcraft_modules::horizontal::contract();
            }
            Ok(geometry)
        };
        let encode = |reply: &mut Value, report: stkcraft_report::Report, algorithm: &str, convention: &str| {
            content.push_str(&geometry_comments(&reply["stateContext"]));
            content.push_str(&format!("# {algorithm} geodetic-enu geometric unverified fromId={from_id} toId={to_id} epochTaiSeconds={} epochTaiNanoseconds={} startMinutes={} stopMinutes={} sampleSeconds={step} stepSeconds={} toleranceSeconds={} eopSource={eop} contextSha256={digest} {convention}\n",
                epoch.seconds,epoch.nanoseconds,span.0,span.1,run.request.step_s,run.request.tolerance_s));
            content.push_str(&if format == "csv" { to_csv(&report) } else { to_txt(&report) });
            reply["columns"] = json!(report.columns);
            reply["rows"] = json!(report.rows);
            let output = params.get("path").map(|_| content.as_bytes().to_vec());
            reply["content"] = Value::String(content);
            output
        };
        let bytes = if let Some(series) = series {
            reply["stateContext"]["aer"]["minimumSamplesPerWindow"] = json!(3);
            let table = sample(scene, &run.request, &run.windows, step, &resolve)?;
            let rows = table.rows();
            reply["stateContext"]["aer"]["geometry"] = sampled(rows.len() as u64)?;
            reply["count"] = json!(rows.len());
            if chart {
                let width = report_dimension(params, "width", 800)?;
                let height = report_dimension(params, "height", 500)?;
                let meta = ChartContext { epoch, zero_eop: eop == "zero_default", step_s: step, context_sha256: &digest, from_id, to_id };
                let daily = reply.pointer("/stateContext/dailyEop").map(|d| {
                    if d.get("used") == Some(&Value::Bool(false)) {
                        DailyQuality::Unused
                    } else if d["polarPredicted"] == true || d["ut1Predicted"] == true {
                        DailyQuality::Predicted
                    } else {
                        DailyQuality::Bulletin
                    }
                });
                let image = table.chart_series(width, height, format == "svg", &meta, series, daily)?;
                reply["width"] = json!(width);
                reply["height"] = json!(height);
                Some(image)
            } else {
                let report = if rates {
                    let values = table.rate_rows();
                    reply["samples"] = serde_json::to_value(values).map_err(|_| EngineError::AnalysisWorker)?;
                    stkcraft_report::Report {
                        title: "Geometric AER rates".into(),
                        columns: ["window", "minutesTAI", "azimuthRateDegS", "elevationRateDegS", "rangeRateKmS"]
                            .into_iter()
                            .map(String::from)
                            .collect(),
                        rows: values
                            .iter()
                            .map(|r| {
                                vec![
                                    r.window.to_string(),
                                    r.minutes.to_string(),
                                    r.azimuth_rate_deg_s.map(|v| v.to_string()).unwrap_or_default(),
                                    r.elevation_rate_deg_s.map(|v| v.to_string()).unwrap_or_default(),
                                    r.range_rate_km_s.to_string(),
                                ]
                            })
                            .collect(),
                    }
                } else {
                    reply["samples"] = serde_json::to_value(rows).map_err(|_| EngineError::AnalysisWorker)?;
                    stkcraft_report::Report {
                        title: "Geometric AER".into(),
                        columns: ["window", "minutesTAI", "azimuthDeg", "elevationDeg", "rangeKm"].into_iter().map(String::from).collect(),
                        rows: rows
                            .iter()
                            .map(|r| {
                                vec![
                                    r.window.to_string(),
                                    r.minutes.to_string(),
                                    r.azimuth_deg.map(|a| a.to_string()).unwrap_or_default(),
                                    r.elevation_deg.to_string(),
                                    r.range_km.to_string(),
                                ]
                            })
                            .collect(),
                    }
                };
                let (algorithm, convention) = if rates {
                    ("aer-rates-enu-v1", "angularRatesUndefined=blank rangeRatePositive=receding minimumSamplesPerWindow=3")
                } else {
                    ("aer-enu-v1", "azimuthUndefined=blank minimumSamplesPerWindow=3")
                };
                encode(&mut reply, report, algorithm, convention)
            }
        } else {
            let result = summarize(scene, &run.request, &run.windows, step, &resolve)?;
            let info = &mut reply["stateContext"]["aer"];
            let algorithm = "aer-summary-enu-v1";
            info["algorithm"] = json!(algorithm);
            info["series"] = json!("summary");
            info["grid"] = json!("adaptive-simpson-quarter-probes");
            info["rateFormula"] = json!("access.aer.localRates");
            info["maxPanelSeconds"] = json!(result.max_panel_seconds);
            info["refinementSeconds"] = json!(result.refinement_seconds);
            info["evaluations"] = json!(result.evaluations);
            info["geometry"] = sampled(result.evaluations)?;
            info["mean"] = json!("time-weighted-simpson");
            info["adaptive"] = json!(true);
            info["extrema"] = json!("endpoints-and-rate-reversals-first-tie");
            info["units"] = json!(["min", "deg", "km"]);
            reply["title"] = json!("Geometric AER pass summary");
            reply["series"] = json!("summary");
            reply["summaries"] = serde_json::to_value(&result.rows).map_err(|_| EngineError::AnalysisWorker)?;
            let report = stkcraft_report::Report {
                title: "Geometric AER pass summary".into(),
                columns: [
                    "window",
                    "startMinutes",
                    "stopMinutes",
                    "minElevationDeg",
                    "minElevationMinutes",
                    "maxElevationDeg",
                    "maxElevationMinutes",
                    "meanElevationDeg",
                    "minRangeKm",
                    "minRangeMinutes",
                    "maxRangeKm",
                    "maxRangeMinutes",
                    "meanRangeKm",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                rows: result
                    .rows
                    .iter()
                    .map(|r| {
                        vec![
                            r.window.to_string(),
                            r.start_minutes.to_string(),
                            r.stop_minutes.to_string(),
                            r.min_elevation_deg.to_string(),
                            r.min_elevation_minutes.to_string(),
                            r.max_elevation_deg.to_string(),
                            r.max_elevation_minutes.to_string(),
                            r.mean_elevation_deg.to_string(),
                            r.min_range_km.to_string(),
                            r.min_range_minutes.to_string(),
                            r.max_range_km.to_string(),
                            r.max_range_minutes.to_string(),
                            r.mean_range_km.to_string(),
                        ]
                    })
                    .collect(),
            };
            let convention = format!(
                "maxPanelSeconds={} refinementSeconds={} evaluations={} mean=time-weighted-simpson extrema=endpoints-and-rate-reversals-first-tie",
                result.max_panel_seconds, result.refinement_seconds, result.evaluations
            );
            encode(&mut reply, report, algorithm, &convention)
        };
        if let Some(data) = bytes {
            let path = report_path(params)?;
            engine.check_source_output(&path)?;
            let written = engine.analysis.write_output(&path, &data)?;
            reply["bytes"] = json!(written);
            reply["path"] = json!(path.display().to_string());
        }
        Ok(reply)
    })();
    function_result("engine::aer::generate", || {
        json!({
            "input":{"chart":chart,"summary":params.get("series").is_some_and(|v|v=="summary"),"rates":params.get("series").is_some_and(|v|v=="rates"),"export":params.get("path").is_some(),"expected_context":params.get("expectedContextSha256").is_some(),
                "sample_s":params.get("sampleSeconds").and_then(Value::as_f64),"frame":"ecef","time_scale":"TAI"},
            "output":result.as_ref().ok().map(|v|json!({"rows":v.get("count"),"sample_s":v.get("sampleSeconds"),"windows":v.get("windowCount"),"grid":v.pointer("/stateContext/aer/grid"),
                "direction_model":v.pointer("/stateContext/aer/geometry/localHorizontal/id"),"sample_evaluations":v.pointer("/stateContext/aer/geometry/evaluations"),"context_sha256":v.pointer("/stateContext/access/contextSha256"),"axes":"geodetic_enu","units":if v.get("series").is_some_and(|s|s=="rates"){["min","deg/s","deg/s","km/s"].as_slice()}else if v.get("series").is_some_and(|s|s=="summary"){["min","deg","km"].as_slice()}else{["min","deg","deg","km"].as_slice()}})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
