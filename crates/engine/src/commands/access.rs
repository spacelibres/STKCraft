//! Access constraint parsing, settings and computation commands.

use crate::*;

pub(crate) fn access_constraint(value: &Value) -> Result<AccessConstraint, EngineError> {
    let result = (|| {
        if let Some(text) = value.as_str() {
            return match text.to_ascii_lowercase().as_str() {
                "los" => Ok(AccessConstraint::LineOfSight),
                "tracking" => Ok(AccessConstraint::Tracking),
                _ => Err(invalid_params(format!("constraint: unknown type {text}"))),
            };
        }
        let kind = value
            .get("type")
            .or_else(|| value.get("kind"))
            .and_then(Value::as_str)
            .ok_or_else(|| invalid_params("constraint: expected an object with type"))?;
        if matches!(kind, "intervals" | "duration") {
            return stkcraft_access::TemporalFilter::parse(value).map(AccessConstraint::Temporal).ok_or_else(|| {
                invalid_params("temporal filters require endpoint and either include/exclude windowsMinutes or ordered minSeconds and/or maxSeconds")
            });
        }
        if matches!(kind, "azimuth" | "sunGroundElevation") {
            return stkcraft_access::AngleFilter::parse(value).map(AccessConstraint::Angle).ok_or_else(|| {
                invalid_params("angles require endpoint and minDeg or maxDeg. Azimuth uses 0..360 and Sun ground elevation uses -90..90")
            });
        }
        // A second discriminator must not silently drop angular bounds or illumination.
        if value.get("type").is_some() && value.get("kind").is_some()
            || ["windowsMinutes", "action", "minSeconds", "maxSeconds"].iter().any(|k| value.get(k).is_some())
            || value.get("minDeg").is_some()
            || value.get("maxDeg").is_some()
            || (kind != "lighting" && ["sunSource", "endpoint", "condition"].iter().any(|key| value.get(key).is_some()))
        {
            return Err(invalid_params(
                "use a single constraint type and keep temporal, angular and lighting fields on their respective constraints",
            ));
        }
        match kind.to_ascii_lowercase().as_str() {
            "minelevation" | "min_elevation" | "elevation" => {
                Ok(AccessConstraint::MinElevationDeg(required_number(value, &["minElevationDeg", "minElevation", "value"])?))
            }
            "lighting" => <stkcraft_access::LightingFilter as serde::Deserialize>::deserialize(value)
                .map(AccessConstraint::Lighting)
                .map_err(|_| invalid_params("lighting requires type, endpoint (from or to), condition and optional sunSource")),
            "rangerate" => {
                let fields = value.as_object().ok_or_else(|| invalid_params("rangeRate: expected an object"))?;
                if fields.contains_key("kind") && fields.contains_key("type")
                    || fields.keys().any(|k| !matches!(k.as_str(), "type" | "kind" | "minKmS" | "maxKmS"))
                {
                    return Err(invalid_params("rangeRate: use minKmS and/or maxKmS with one type"));
                }
                let limit = |key: &str| value.get(key).map(|_| required_number(value, &[key])).transpose();
                let (min, max) = (limit("minKmS")?, limit("maxKmS")?);
                if min.is_none() && max.is_none() || min.zip(max).is_some_and(|(a, b)| a > b) {
                    return Err(invalid_params("rangeRate: expected an inclusive lower and/or upper limit in km/s"));
                }
                Ok(AccessConstraint::RangeRateKmS { min, max })
            }
            "range" => Ok(AccessConstraint::RangeKm {
                min: required_number(value, &["minKm", "min", "minimumKm"])?,
                max: required_number(value, &["maxKm", "max", "maximumKm"])?,
            }),
            "los" => Ok(AccessConstraint::LineOfSight),
            "cone" => Ok(AccessConstraint::ConeHalfAngleDeg(required_number(value, &["halfAngleDeg", "halfAngle", "value"])?)),
            "rect" | "rectangular" => Ok(AccessConstraint::RectangularFov {
                half_width_deg: required_number(value, &["halfWidthDeg", "halfWidth"])?,
                half_height_deg: required_number(value, &["halfHeightDeg", "halfHeight"])?,
            }),
            "tracking" => Ok(AccessConstraint::Tracking),
            _ => Err(invalid_params(format!("constraint: unknown type {kind}"))),
        }
    })();
    stkcraft_trace::function_result("engine::access_constraint", || {
        json!({
            "input":{"object":value.is_object(),"min_km_s":value.get("minKmS").and_then(Value::as_f64),"max_km_s":value.get("maxKmS").and_then(Value::as_f64)},
            "output":{"parsed":result.is_ok(),"range_rate":matches!(&result,Ok(AccessConstraint::RangeRateKmS{..}))},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Parsing is bounded before allocating or sampling. The trace contains counts only.
pub(crate) fn access_constraints(params: &Value) -> Result<Vec<AccessConstraint>, EngineError> {
    let result = match params.get("constraints") {
        None => Ok(Vec::new()),
        Some(Value::Array(values)) if values.len() <= 64 => values.iter().map(access_constraint).collect(),
        Some(Value::Array(_)) => Err(invalid_params("constraints: at most 64 constraints")),
        Some(_) => Err(invalid_params("constraints: expected an array")),
    };
    stkcraft_trace::function_result("engine::access_constraints", || {
        json!({
            "input":{"constraints":params.get("constraints").and_then(Value::as_array).map(Vec::len)},
            "output":{"parsed":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_access_settings(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let current = engine.require_scenario()?.access;
    let step_seconds = optional_number(params, &["stepSeconds", "step"], current.step_seconds)?;
    let tolerance_seconds = optional_number(params, &["toleranceSeconds", "tolerance"], current.tolerance_seconds)?;
    let settings = AccessSettings { step_seconds, tolerance_seconds };
    let settings = engine.require_scenario_mut()?.set_access_settings(settings)?;
    Ok(json!({"stepSeconds": settings.step_seconds, "toleranceSeconds": settings.tolerance_seconds}))
}

/// Common source of request options for access, reports and charts. Their public
/// interval keys differ, but all three pass signed TAI offsets in minutes.
pub(crate) fn access_request(scenario: &Scenario, params: &Value, start_minutes: f64, stop_minutes: f64) -> Result<AccessRequest, EngineError> {
    let result: Result<AccessRequest, EngineError> = (|| {
        Ok(AccessRequest {
            from: string_param(params, "from")?.to_owned(),
            to: string_param(params, "to")?.to_owned(),
            start_minutes,
            stop_minutes,
            step_s: optional_number(params, &["stepSeconds", "step"], scenario.access.step_seconds)?,
            tolerance_s: optional_number(params, &["toleranceSeconds", "tolerance"], scenario.access.tolerance_seconds)?,
            constraints: access_constraints(params)?,
        })
    })();
    stkcraft_trace::function_result("engine::access_request", || {
        json!({
            "input":{"start_minutes":start_minutes,"stop_minutes":stop_minutes,"time_scale":"TAI",
                "scenario_step_s":scenario.access.step_seconds,"scenario_tolerance_s":scenario.access.tolerance_seconds},
            "output":result.as_ref().ok().map(|r|json!({"step_s":r.step_s,"tolerance_s":r.tolerance_s,"constraints":r.constraints.len()})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(super) struct AccessRun {
    pub request: AccessRequest,
    pub windows: Vec<AccessWindow>,
    pub context: Value,
}

/// All three commands parse and solve once against the same mission snapshot.
/// DEBUG records signed TAI minutes, the validated mode, source IDs and
/// evaluation count or the error class. Never echo raw mode text or names.
pub(super) fn access_run(mission: &MissionSnapshot<'_>, params: &Value, start_minutes: f64, stop_minutes: f64) -> Result<AccessRun, EngineError> {
    let mode = match params.get("searchMode").map(Value::as_str) {
        None | Some(Some("adaptive")) => Some(SearchMode::Adaptive),
        Some(Some("fixed")) => Some(SearchMode::Fixed),
        _ => None,
    };
    let result: Result<AccessRun, EngineError> = (|| {
        let mode = mode.ok_or_else(|| invalid_params("searchMode: expected adaptive or fixed"))?;
        let scenario = mission.engine.require_scenario()?;
        let request = access_request(scenario, params, start_minutes, stop_minutes)?;
        for name in [&request.from, &request.to] {
            mission.engine.check_oem_interval(name, start_minutes, stop_minutes)?;
            // The boresight of a tracking sensor can depend on a third ephemeris.
            if let Some(ObjectRef::Sensor(sensor)) = scenario.object(name) {
                if let Some(target) = scenario.bound_sensor_links(sensor)?.tracking {
                    mission.engine.check_oem_interval(target.name(), start_minutes, stop_minutes)?;
                }
            }
        }

        // Validate the full orientation support before sampling, including
        // intermediate knots skipped by the search grid and any tracking target.
        let from = scenario.state_identity(&request.from, start_minutes)?;
        let to = scenario.state_identity(&request.to, start_minutes)?;
        let initial = state_context(mission.engine, Frame::Ecef, &from, Some(&to), scenario.time_at(stop_minutes)?)?;
        let resolve = |name: &str, frame, minutes| mission.mission_state(name, frame, minutes);
        let solution = match stkcraft_access::lighting_source(&request)? {
            Some(SunSource::De440s) => {
                stkcraft_access::solve_access_with_sun(scenario, &request, &resolve, mode, Some(mission.engine.verified_solar_source()?))?
            }
            _ => solve_access_with_resolver(scenario, &request, &resolve, mode)?,
        };
        let context = access_context(mission.engine, &request, &solution, initial)?;
        Ok(AccessRun { request, windows: solution.windows, context })
    })();
    stkcraft_trace::function_result("engine::access_run", || {
        json!({
            "input":{"start_minutes":start_minutes,"stop_minutes":stop_minutes,"time_scale":"TAI","frame":"ecef",
                "adaptive":mode.map(|m|m==SearchMode::Adaptive)},
            "output":result.as_ref().ok().map(|run|json!({"windows":run.windows.len(),"evaluations":run.context.pointer("/access/search/evaluations"),
                "from_id":run.context.pointer("/sources/0/objectId"),"to_id":run.context.pointer("/sources/1/objectId")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_access_compute(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let scenario = engine.require_scenario()?;
        let (start, stop) = scenario.analysis_minutes()?;
        let AccessRun { request, windows, context } = access_run(
            &engine.mission_snapshot(),
            params,
            optional_number(params, &["startMinutes", "start"], start)?,
            optional_number(params, &["stopMinutes", "stop"], stop)?,
        )?;
        let mut response = json!({
            "from": request.from, "to": request.to,
            "startMinutes": request.start_minutes, "stopMinutes": request.stop_minutes,
            "stepSeconds": request.step_s, "toleranceSeconds": request.tolerance_s,
            "count": windows.len(), "eopSource": eop_source(scenario)
        });
        response["windows"] = Value::Array(windows.iter().map(|w| json!({"startMinutes":w.start_minutes,"endMinutes":w.stop_minutes})).collect());
        response["stateContext"] = context;
        Ok(response)
    })();
    stkcraft_trace::function_result("engine::cmd_access_compute", || {
        json!({
            "input":{"time_scale":"TAI","frame":"ECEF","constraints":params.get("constraints").and_then(Value::as_array).map(Vec::len),
                "custom_search":params.get("searchMode").is_some()},
            "output":result.as_ref().ok().map(|v|json!({"windows":v.get("count"),"start_minutes":v.get("startMinutes"),
                "mode":v.pointer("/stateContext/access/search/mode"),
                "stop_minutes":v.get("stopMinutes"),"step_s":v.get("stepSeconds"),"tolerance_s":v.get("toleranceSeconds"),"eop_source":v.get("eopSource")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
