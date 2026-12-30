//! Object creation, editing, state, subpoint and propagation commands.

use crate::*;

pub(crate) fn cmd_object_visible(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let object = engine.require_scenario()?.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_owned())))?;
        if matches!(object, ObjectRef::Constellation(_) | ObjectRef::Chain(_)) {
            return Err(invalid_params("a group has no independent graphics"));
        }
        let id = object.id();
        if let Some(value) = params.get("visible") {
            let visible = value.as_bool().ok_or_else(|| invalid_params("visible: expected a boolean"))?;
            if visible {
                engine.hidden_objects.remove(&id);
            } else {
                engine.hidden_objects.insert(id);
            }
        }
        Ok(json!({"name": name, "objectId":id, "visible": !engine.hidden_objects.contains(&id)}))
    })();
    stkcraft_trace::function_result("engine::cmd_object_visible", || {
        json!({
            "input":{"name_bytes":params.get("name").and_then(Value::as_str).map(str::len),"visible":params.get("visible").and_then(Value::as_bool)},
            "output":{"object_id":result.as_ref().ok().and_then(|v|v.get("objectId"))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_object_list(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let scenario = engine.require_scenario()?;
        let unit = scenario.display.length_unit;
        let objects = scenario
            .objects()
            .into_iter()
            .map(|object| {
                let mut value = object_json(object, unit);
                if !matches!(object, ObjectRef::Constellation(_) | ObjectRef::Chain(_)) {
                    value["visible"] = json!(!engine.hidden_objects.contains(&object.id()));
                }
                value
            })
            .collect::<Vec<_>>();
        Ok(json!({
            "objects": objects,
            "count": objects.len(),
            "centralBody": scenario.central_body.as_str(),
            "displayFrame": frame_name(scenario.display_frame),
            "eop": eop_json(scenario),
            "policyId": scenario.policy_id.clone(),
            "policyVersion": scenario.policy_version,
            "lengthUnit": unit.symbol(),
            "timeFormat": scenario.display.time_format.as_str(),
        }))
    })();
    stkcraft_trace::function_result("engine::cmd_object_list", || {
        json!({
            "input":{"objects":engine.scenario.as_ref().map(Scenario::total_objects)},
            "output":{"count":result.as_ref().ok().and_then(|v|v.get("count"))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_object_create_satellite(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let body = object_body_param(params)?;
    let elements = optional_orbit_elements(params)?;
    let spk_target = optional_spk_target(params)?;
    let tle_supplied = params.get("tle").is_some()
        || params.get("line1").is_some()
        || params.get("line2").is_some()
        || params.get("tle1").is_some()
        || params.get("tle2").is_some();
    if tle_supplied && (elements.is_some() || spk_target.is_some()) {
        return Err(invalid_params("orbit sources are mutually exclusive"));
    }
    if elements.is_some() || spk_target.is_some() {
        if params.get("propagator").is_some() {
            return Err(invalid_params("propagator is unavailable for this orbit source"));
        }
        engine.require_scenario_mut()?.add_satellite_orbit(name, body, elements, spk_target, None)?;
    } else {
        if body != BodyId::Earth {
            return Err(invalid_params("TLE requires Earth host"));
        }
        let (line1, line2) = tle_lines(params)?;
        let propagator = if params.get("propagator").is_some() { propagator_param(params)? } else { Propagator::Sgp4 };
        let hpop = if propagator == Propagator::Hpop { Some(hpop_options(params)?) } else { None };
        let scenario = engine.require_scenario_mut()?;
        scenario.add_satellite(name, line1, line2, None)?;
        let satellite = scenario.satellites.last_mut().ok_or_else(|| ScenarioError::Corrupt("satellite disappeared".into()))?;
        if let OrbitSource::Tle { propagator: model, hpop: options, .. } = &mut satellite.orbit_source {
            *model = propagator;
            *options = hpop;
        }
    }
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

pub(crate) fn cmd_object_create_facility(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let lat = required_number(params, &["lat", "latDeg"])?;
    let lon = required_number(params, &["lon", "lonDeg"])?;
    let height = required_number(params, &["height", "heightKm"])?;
    let body = object_body_param(params)?;
    engine.require_scenario_mut()?.add_facility_on_body(name, body, lat, lon, height, None)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

pub(crate) fn cmd_object_create_target(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let lat = required_number(params, &["lat", "latDeg"])?;
    let lon = required_number(params, &["lon", "lonDeg"])?;
    let height = required_number(params, &["height", "heightKm"])?;
    let body = object_body_param(params)?;
    engine.require_scenario_mut()?.add_target_on_body(name, body, lat, lon, height, None)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

pub(crate) fn cmd_object_create_sensor(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let parent = string_param(params, "parent")?;
    if params.get("fovType").is_some() || params.get("boresight").is_some() {
        let fov = fov_param(params)?;
        let boresight = boresight_param(params)?;
        engine.require_scenario_mut()?.add_sensor_with_fov(name, parent, fov, boresight, None)?;
    } else {
        // M0-M3 compatibility: cone half-angle and fixed az/el.
        let half = required_number(params, &["halfAngleDeg", "halfAngle"])?;
        let az = required_number(params, &["azDeg", "az"])?;
        let el = required_number(params, &["elDeg", "el"])?;
        engine.require_scenario_mut()?.add_sensor(name, parent, half, az, el, None)?;
    }
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

pub(crate) fn cmd_object_rename(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let new_name = string_param(params, "newName")?;
        let renamed = engine.require_scenario_mut()?.rename_object(name, new_name)?;
        Ok(json!({"renamed": renamed, "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects())}))
    })();
    stkcraft_trace::function_result("engine::cmd_object_rename", || {
        json!({
            "input":{"name_bytes":params.get("name").and_then(Value::as_str).map(str::len)},
            "output":{"object_id":result.as_ref().ok().and_then(|v|v.get("renamed")?.get("objectId"))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_object_remove(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let removed = engine.require_scenario_mut()?.remove_object(name)?;
        let names = removed.iter().map(|object| object.name.clone()).collect::<Vec<_>>();
        Ok(json!({
            "removed": names,
            "removedIds":removed.iter().map(|v|v.object_id).collect::<Vec<_>>(),
            "deleted": names.first(),
            "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()),
        }))
    })();
    stkcraft_trace::function_result("engine::cmd_object_remove", || {
        json!({
            "input":{"name_bytes":params.get("name").and_then(Value::as_str).map(str::len)},
            "output":{"object_id":result.as_ref().ok().and_then(|v|v.get("removedIds")?.as_array()?.first())},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_object_delete(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let removed = engine.require_scenario_mut()?.remove_object(name)?;
        let deleted = removed.first().map(|object| object.name.clone()).unwrap_or_default();
        Ok(
            json!({"deleted": deleted, "deletedId":removed.first().map(|v|v.object_id), "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects())}),
        )
    })();
    stkcraft_trace::function_result("engine::cmd_object_delete", || {
        json!({
            "input":{"name_bytes":params.get("name").and_then(Value::as_str).map(str::len)},
            "output":{"object_id":result.as_ref().ok().and_then(|v|v.get("deletedId"))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_propagate_track(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let mut trace_frame = params.get("frame").is_none().then_some(Frame::Icrf);
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        if element_satellite(engine.require_scenario()?, name).is_some() {
            return Err(invalid_params("element track export unavailable: per-sample source provenance is not yet provided"));
        }
        if ["sampleSeconds", "frame", "fromMinutes", "toMinutes"].iter().any(|key| params.get(*key).is_some()) {
            if params.get("minutes").is_some() || params.get("step").is_some() {
                return Err(invalid_params("minutes and step cannot be combined with Cartesian track options"));
            }
            let seconds = required_number(params, &["sampleSeconds"])?;
            let span = if params.get("fromMinutes").is_some() || params.get("toMinutes").is_some() {
                Some((required_number(params, &["fromMinutes"])?, required_number(params, &["toMinutes"])?))
            } else {
                None
            };
            let frame = if params.get("frame").is_some() {
                // Frame parsing normalizes case and may echo an unknown name in its error.
                if string_param(params, "frame")?.len() > 32 {
                    return Err(invalid_params("frame: expected a short global frame name"));
                }
                frame_param(params)?
            } else {
                Frame::Icrf
            };
            trace_frame = Some(frame);
            let track = engine.mission_snapshot().cartesian_track(name, frame, span, seconds)?;
            let points = serde_json::to_value(track.points).map_err(|_| EngineError::AnalysisWorker)?;
            let mut response = json!({"eopSource":track.state_context.get("eopSource")});
            response["points"] = points;
            response["stateContext"] = track.state_context;
            return Ok(response);
        }
        let minutes = f64_param(params, "minutes", DEFAULT_TRACK_MINUTES)?;
        let step = f64_param(params, "step", DEFAULT_TRACK_STEP_MINUTES)?;
        if !minutes.is_finite() || !(0.0..=MAX_TRACK_MINUTES).contains(&minutes) {
            return Err(invalid_params(format!("minutes: expected a finite value in [0, {MAX_TRACK_MINUTES}]")));
        }
        if !step.is_finite() || !(f64::MIN_POSITIVE..=MAX_TRACK_STEP_MINUTES).contains(&step) {
            return Err(invalid_params(format!("step: expected a finite value in (0, {MAX_TRACK_STEP_MINUTES}]")));
        }
        let raw_samples = minutes / step + 1.0;
        if !raw_samples.is_finite() || raw_samples > MAX_TRACK_SAMPLES as f64 {
            return Err(invalid_params(format!("minutes/step: more than {MAX_TRACK_SAMPLES} samples")));
        }
        engine.check_oem_interval(name, 0.0, minutes)?;
        let sample_count = raw_samples.floor() as usize;
        let scenario = engine.require_scenario()?;
        let unit = scenario.display.length_unit;
        let mission = engine.mission_snapshot();
        let mut points = Vec::with_capacity(sample_count);
        let mut last_minutes = 0.;
        let mut last_tai = None;
        for index in 0..sample_count {
            let track_minutes = index as f64 * step;
            if track_minutes > minutes + 1e-9 {
                break;
            }
            let state = mission.mission_state(name, Frame::Icrf, track_minutes)?;
            if last_tai.is_some_and(|prior| prior >= state.identity.epoch_tai) {
                return Err(invalid_params("step: track cannot advance at TAI resolution"));
            }
            last_tai = Some(state.identity.epoch_tai);
            last_minutes = track_minutes;
            let position = state.position;
            points.push(json!({
                "minutes": track_minutes,
                "x": unit.from_km(position.x),
                "y": unit.from_km(position.y),
                "z": unit.from_km(position.z),
                "unit": unit.symbol(),
            }));
        }
        // The regular grid may end before the requested stop. Identify
        // just the sampled span and retain the requested bound separately.
        let first = scenario.state_identity(name, 0.)?;
        let mut context = state_context(engine, Frame::Icrf, &first, None, last_tai.ok_or(EngineError::AnalysisWorker)?)?;
        context["track"] = json!({"stepMinutes":step,"requestedStopMinutes":minutes,
            "lastSampleMinutes":last_minutes,"positionUnit":unit.symbol()});
        Ok(json!({"points": points, "eopSource": eop_source(scenario),"stateContext":context}))
    })();
    stkcraft_trace::function_result("engine::cmd_propagate_track", || {
        let output = result.as_ref().ok();
        json!({"input":{"minutes":params.get("minutes").and_then(Value::as_f64),"step_minutes":params.get("step").and_then(Value::as_f64),
                "from_minutes":params.get("fromMinutes").and_then(Value::as_f64),"to_minutes":params.get("toMinutes").and_then(Value::as_f64),
                "sample_s":params.get("sampleSeconds").and_then(Value::as_f64),"time_scale":"TAI",
                "frame":trace_frame.map(Frame::as_str)},
            "output":output.map(|v|json!({"object_id":v.pointer("/stateContext/sources/0/objectId"),
                "position_source_id":v.pointer("/stateContext/sources/0/positionSourceId"),"points":v.get("points").and_then(Value::as_array).map(Vec::len),
                "unit":v.pointer("/stateContext/track/positionUnit"),"velocity_unit":v.pointer("/stateContext/track/velocityUnit"),
                "last_minutes":v.pointer("/stateContext/track/lastSampleMinutes")})),
            "error":result.as_ref().err().map(error_class)})
    });
    result
}

pub(crate) fn cmd_satellite_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?.to_string();
    let has_array = params.get("tle").is_some();
    let has_named = ["tle1", "tle2", "line1", "line2"].iter().any(|key| params.get(*key).is_some());
    if has_array && has_named {
        return Err(invalid_params("TLE representations are mutually exclusive"));
    }
    let tle = if has_array {
        let (line1, line2) = tle_lines(params)?;
        Some(stkcraft_astro::Tle::parse(&name, line1, line2).map_err(|error| invalid_params(format!("tle: {error}")))?)
    } else if has_named {
        let line1 =
            params.get("tle1").or_else(|| params.get("line1")).and_then(Value::as_str).ok_or_else(|| invalid_params("tle1: expected a string"))?;
        let line2 =
            params.get("tle2").or_else(|| params.get("line2")).and_then(Value::as_str).ok_or_else(|| invalid_params("tle2: expected a string"))?;
        Some(stkcraft_astro::Tle::parse(&name, line1, line2).map_err(|error| invalid_params(format!("tle: {error}")))?)
    } else {
        None
    };
    let propagator = if params.get("propagator").is_some() { Some(propagator_param(params)?) } else { None };
    let color = color_param(params)?;
    let body = if params.get("body").is_some() || params.get("parentBody").is_some() { Some(object_body_param(params)?) } else { None };
    let elements = optional_orbit_elements(params)?;
    let spk_target = optional_spk_target(params)?;
    if tle.is_none() && propagator.is_none() && color.is_none() && body.is_none() && elements.is_none() && spk_target.is_none() {
        return Err(invalid_params("satellite.set: expected tle1/tle2, propagator, color, body or orbit"));
    }
    let scenario = engine.require_scenario()?;
    let satellite = scenario.satellite(&name).map_err(|_| EngineError::Scenario(ScenarioError::UnknownObject(name.clone())))?;
    let source_count = usize::from(tle.is_some()) + usize::from(elements.is_some()) + usize::from(spk_target.is_some());
    if source_count > 1 {
        return Err(invalid_params("orbit sources are mutually exclusive"));
    }
    let target_body = body.unwrap_or(satellite.body);
    let source = if let Some(tle) = tle {
        let (propagator, hpop) = satellite.orbit_source.tle_model().unwrap_or((Propagator::Sgp4, None));
        OrbitSource::Tle { tle, propagator, hpop }
    } else if let Some(elements) = elements {
        OrbitSource::Elements(elements)
    } else if let Some(target) = spk_target {
        OrbitSource::Spk(target)
    } else {
        satellite.orbit_source.clone()
    };
    if target_body != satellite.body && source_count == 0 {
        return Err(invalid_params("changing host requires an explicit orbit source"));
    }
    if matches!(source, OrbitSource::Tle { .. }) && target_body != BodyId::Earth {
        return Err(invalid_params("TLE requires Earth host"));
    }
    if !matches!(source, OrbitSource::Tle { .. }) && propagator.is_some() {
        return Err(invalid_params("propagator is unavailable for this orbit source"));
    }
    let scenario = engine.require_scenario_mut()?;
    let satellite = scenario
        .satellites
        .iter_mut()
        .find(|satellite| satellite.name == name)
        .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.clone())))?;
    satellite.body = target_body;
    satellite.orbit_source = source;
    if let (Some(new_model), OrbitSource::Tle { propagator, hpop, .. }) = (propagator, &mut satellite.orbit_source) {
        *propagator = new_model;
        *hpop = if new_model == Propagator::Hpop { Some(hpop.unwrap_or_default()) } else { None };
    }
    if let Some(color) = color {
        satellite.color = color;
    }
    cmd_object_info(engine, &json!({"name": name}))
}

pub(crate) fn cmd_satellite_state(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let minutes = f64_param(params, "minutes", engine.minutes)?;
        if !minutes.is_finite() {
            return Err(invalid_params("minutes: expected a finite number"));
        }
        cmd_object_state(engine, &json!({"name":name,"minutes":minutes,"frame":"icrf"}))
    })();
    stkcraft_trace::function_result("engine::cmd_satellite_state", || {
        json!({
            "input":{"minutes":params.get("minutes").and_then(Value::as_f64).unwrap_or(engine.minutes),"time_scale":"TAI","frame":"icrf"},
            "output":result.as_ref().ok().map(|v|json!({"object_id":v.get("objectId"),"epoch_tai":v.get("epochTai"),"position_unit":v.get("unit"),"velocity_unit":v.get("velocityUnit")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_body_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let body = body_param(params)?;
        engine.require_scenario_mut()?.central_body = body;
        let scenario = engine.require_scenario()?;
        Ok(json!({"centralBody": body.as_str(), "displayFrame": frame_name(scenario.display_frame), "eop": eop_json(scenario)}))
    })();
    stkcraft_trace::function_result(
        "engine::cmd_body_set",
        || stkcraft_trace::json!({"input":{"scenario":engine.scenario.is_some()},"output":result.as_ref().ok().map(|v|json!({"body":v.get("centralBody"),"frame":v.get("displayFrame"),"daily_sha256":v.pointer("/eop/sha256")})),"error":result.is_err()}),
    );
    result
}

pub(crate) fn cmd_frame_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let frame = frame_param(params)?;
        engine.require_scenario_mut()?.display_frame = frame;
        let scenario = engine.require_scenario()?;
        Ok(json!({"displayFrame": frame_name(frame), "centralBody": scenario.central_body.as_str(), "eop": eop_json(scenario)}))
    })();
    stkcraft_trace::function_result(
        "engine::cmd_frame_set",
        || stkcraft_trace::json!({"input":{"scenario":engine.scenario.is_some()},"output":result.as_ref().ok().map(|v|json!({"body":v.get("centralBody"),"frame":v.get("displayFrame"),"daily_sha256":v.pointer("/eop/sha256")})),"error":result.is_err()}),
    );
    result
}

/// An SPK satellite, or a sensor on one: objects every state entry refuses until
/// coordinate-scale-aware SPK mission states exist.
fn spk_object(scenario: &Scenario, name: &str) -> bool {
    let satellite = match scenario.object(name) {
        Some(ObjectRef::Satellite(satellite)) => Some(satellite),
        Some(ObjectRef::Sensor(sensor)) => scenario.satellite(&sensor.parent).ok(),
        _ => None,
    };
    satellite.is_some_and(|satellite| satellite.orbit_source.spk_target().is_some())
}

pub(crate) fn element_satellite<'a>(scenario: &'a Scenario, name: &str) -> Option<&'a Satellite> {
    let satellite = match scenario.object(name)? {
        ObjectRef::Satellite(satellite) => satellite,
        ObjectRef::Sensor(sensor) => scenario.satellite(&sensor.parent).ok()?,
        _ => return None,
    };
    matches!(satellite.orbit_source, OrbitSource::Elements(_)).then_some(satellite)
}

/// `object.state`: `body` and `parentBody` are always the object's dynamical owner; the scenario's
/// display central body is reported separately as `centralBody` and never changes the state.
pub(crate) fn cmd_object_state(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let spk_object =
        params.get("name").and_then(Value::as_str).is_some_and(|name| engine.scenario.as_ref().is_some_and(|scenario| spk_object(scenario, name)));
    let result = cmd_object_state_untraced(engine, params);
    // Object names are user data and are not traced, nor is error text, which can carry them;
    // only the identity and frame fields and the outcome class are.
    let outcome = match (&result, spk_object) {
        (Ok(_), _) => "state",
        (Err(_), true) => "refused_spk",
        (Err(_), false) => "error",
    };
    stkcraft_trace::function_result("engine::cmd_object_state", || {
        let input = json!({
            // Malformed frame or origin strings may contain arbitrary user data.
            "frame": result.as_ref().ok().and_then(|v|v.get("frame")),
            "origin": origin_param(params).ok().map(|o|o.name()),
            "minutes": params.get("minutes").and_then(Value::as_f64),
        });
        match &result {
            Ok(value) => json!({
                "input": input,
                "output": {
                    "frame": value.get("frame"), "origin": value.get("origin"), "body": value.get("body"),
                    "parentBody": value.get("parentBody"), "centralBody": value.get("centralBody"),
                    "unit": value.get("unit"), "time_scale": "TAI", "outcome": outcome,
                },
            }),
            Err(error) => json!({"input": input, "outcome": outcome, "error_class": crate::error_class(error)}),
        }
    });
    result
}

fn cmd_object_state_untraced(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let scenario = engine.require_scenario()?;
        let element_owner = element_satellite(scenario, name);
        let mission = engine.mission_snapshot();
        let frame_text =
            params.get("frame").or_else(|| params.get("displayFrame")).and_then(Value::as_str).map(|text| text.trim().to_ascii_lowercase());
        let body_fixed = matches!(frame_text.as_deref(), Some("bodyfixed" | "body_fixed" | "body-fixed"));
        let frame = if body_fixed {
            Frame::Icrf
        } else if params.get("frame").is_some() || params.get("displayFrame").is_some() {
            frame_param(params)?
        } else {
            scenario.display_frame
        };
        let origin = origin_param(params)?;
        // Only SPK satellites had a global (SSB or heliocentric) state; they are refused like every
        // entry until coordinate-scale-aware SPK mission states exist, so no object has one.
        if origin != Origin::Geocentric {
            return Err(invalid_params("global origin conversion unavailable: geocentric to barycentric coordinates are not implemented"));
        }
        let minutes = f64_param(params, "minutes", engine.minutes)?;
        if !minutes.is_finite() {
            return Err(invalid_params("minutes: expected a finite number"));
        }
        let unit = scenario.display.length_unit;
        let state = if body_fixed { mission.mission_state_body_fixed(name, minutes)? } else { mission.mission_state(name, frame, minutes)? };
        let tai = state.identity.epoch_tai;
        let mut expected = scenario.state_identity(name, minutes)?;
        if body_fixed {
            expected.origin = stkcraft_scenario::StateOrigin::BodyFixed(expected.parent_body);
        }
        state.identity.check(&expected)?;
        let label = if body_fixed { "bodyfixed" } else { frame_name(state.frame) };
        let context = state_context(engine, state.frame, &state.identity, None, tai)?;
        let mut result = json!({
            "name":name,"objectId":state.identity.object_id,"epochTai":tai,"frame":label,
            "body":body_slug(state.parent_body),"parentBody":body_slug(state.parent_body),"centralBody":scenario.central_body.as_str(),
            "origin":context.get("origin"),"originNaifId":context.get("originNaifId"),
            "global":!body_fixed && state.parent_body!=BodyId::Earth,
            "stateContext":context,
            "minutes": minutes,
            "x": unit.from_km(state.position.x),
            "y": unit.from_km(state.position.y),
            "z": unit.from_km(state.position.z),
            "vx": unit.from_km(state.velocity.x),
            "vy": unit.from_km(state.velocity.y),
            "vz": unit.from_km(state.velocity.z),
            "unit": unit.symbol(),
            "velocityUnit": format!("{}/s", unit.symbol()),
            "velocityTimeScale": "TAI",
            "eopSource": eop_source(scenario),
        });
        if body_fixed && matches!(state.identity.inputs, stkcraft_scenario::StateInputs::Surface { .. }) {
            result["positionModel"] = json!("stored surface coordinates");
        } else {
            state_provenance(engine, &mission, element_owner, state.parent_body, tai, &mut result)?;
        }
        Ok(result)
    })();
    stkcraft_trace::function_result("engine::cmd_object_state_untraced", || {
        json!({
            "input":{"minutes":params.get("minutes").and_then(Value::as_f64).unwrap_or(engine.minutes),"time_scale":"TAI"},
            "output":result.as_ref().ok().map(|v|json!({"object_id":v.get("objectId"),"epoch_tai":v.get("epochTai"),"frame":v.get("frame"),"position_unit":v.get("unit"),"velocity_unit":v.get("velocityUnit"),"input_sha256":v.pointer("/stateContext/sources/0/inputSha256")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Source labels shared by the ICRF and body-fixed `object.state` branches.
fn state_provenance(
    engine: &Engine,
    mission: &crate::MissionSnapshot<'_>,
    element_owner: Option<&Satellite>,
    parent_body: BodyId,
    tai: Epoch,
    result: &mut Value,
) -> Result<(), EngineError> {
    let response: Result<(), EngineError> = (|| {
        if let Some(satellite) = element_owner
            && let Some(binding) = mission.orbit_gm_bindings().get(&satellite.name)
        {
            result["gmSource"] = json!({"body":binding.naif_id,"sha256":binding.sha256,"variable":binding.variable,"gmBits":binding.gm_bits,"gm":binding.validate()?,"unit":"km**3/s**2","sourceKind":"user-supplied","dynamicalConvention":binding.dynamical_convention,"integrity":"content-matched"});
            let (_, host_source) = engine.element_host_state(satellite.body, tai)?;
            result["orbitModel"] = json!({"type":"two-body","perturbations":"none","elementEpochTai":satellite.orbit_source.elements().and_then(|v| v.epoch_tai.parts().ok()),"dynamicalConvention":binding.dynamical_convention,"timeConversionModel":if binding.dynamical_convention == DynamicalConvention::BarycentricTdbScaled { "TDB-scaled elements unavailable" } else { "TT-TAI fixed offset" },"hostStateSource":host_source});
        } else {
            let (_, source) = engine.resolved_host_state(parent_body, tai, 0)?;
            result["parentSource"] = json!(source);
            if source == "analytic" {
                result["parentAccuracy"] = json!("unverified");
            }
        }
        Ok(())
    })();
    stkcraft_trace::function_result("engine::state_provenance", || {
        json!({
             "input":{"owner_naif_id":parent_body.naif_id(),"epoch_tai":tai.parts().ok(),"element_id":element_owner.map(|s|ObjectRef::Satellite(s).id())},"output":response.as_ref().ok().map(|_|json!({"bound_gm":result.get("gmSource").is_some(),"frame":result.get("frame")})),"error_class":response.as_ref().err().map(error_class)
        })
    });
    response
}

/// `object.subpoint`: satellites through the body-fixed mission state (the same GM snapshot and
/// refusals as `object.state`); surface objects from their stored coordinates, labelled with the
/// owner body and datum. DEBUG contract `engine::cmd_object_subpoint`: object kind and minutes in;
/// owner, datum and lat/lon/alt out, or an error class. Object names are never recorded.
pub(crate) fn cmd_object_subpoint(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = match params.get("kinematics") {
        None | Some(Value::Bool(false)) => (|| {
            let name = string_param(params, "name")?;
            let minutes = f64_param(params, "minutes", engine.minutes)?;
            let crate::lla::GeodeticPoint { identity, lat_deg, lon_deg, alt_km, longitude_defined, context } =
                engine.geodetic_point(name, minutes)?;
            Ok(json!({"name": name, "minutes": minutes, "epochTai":identity.epoch_tai,"body": body_slug(identity.parent_body),
                "datum":context["geodetic"]["datum"],"latDeg":lat_deg,"lonDeg":lon_deg,"altKm":alt_km,"longitudeDefined":longitude_defined,
                "eopSource":context["eopSource"],"stateContext":context}))
        })(),
        Some(Value::Bool(true)) => crate::lla::subpoint(engine, params),
        _ => Err(invalid_params("kinematics must be a boolean")),
    };
    stkcraft_trace::function_result("engine::cmd_object_subpoint", || {
        let kind =
            params.get("name").and_then(Value::as_str).and_then(|name| engine.scenario.as_ref().and_then(|scenario| scenario.object(name))).map(
                |object| match object {
                    ObjectRef::Satellite(_) => "satellite",
                    ObjectRef::Facility(_) => "facility",
                    ObjectRef::Target(_) => "target",
                    ObjectRef::Sensor(_) => "sensor",
                    ObjectRef::Constellation(_) => "constellation",
                    ObjectRef::Chain(_) => "chain",
                },
            );
        let input = json!({"object_kind": kind, "kinematics":params.get("kinematics").and_then(Value::as_bool),"minutes": params.get("minutes").and_then(Value::as_f64), "time_scale": "TAI"});
        match &result {
            Ok(value) => json!({"input": input, "output": {"body": value.get("body"), "datum": value.get("datum"),
                "lat_deg": value.get("latDeg"), "lon_deg": value.get("lonDeg"), "alt_km": value.get("altKm"),
                "epoch_tai":value.get("epochTai"),"method":value.pointer("/stateContext/geodetic/method"),"longitude_defined":value.get("longitudeDefined")}}),
            Err(error) => json!({"input": input, "error_class": crate::error_class(error)}),
        }
    });
    result
}

pub(crate) fn cmd_propagator_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let propagator = propagator_param(params)?;
        let hpop = if propagator == Propagator::Hpop { Some(hpop_options(params)?) } else { None };
        {
            let scenario = engine.require_scenario_mut()?;
            let satellite = scenario
                .satellites
                .iter_mut()
                .find(|satellite| satellite.name == name)
                .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
            let OrbitSource::Tle { propagator: model, hpop: options, .. } = &mut satellite.orbit_source else {
                return Err(invalid_params("propagator is unavailable for this orbit source"));
            };
            *model = propagator;
            *options = hpop;
        }
        Ok(json!({"name": name, "propagator": propagator.as_str(), "hpop": hpop}))
    })();
    stkcraft_trace::function_result("engine::cmd_propagator_set", || {
        json!({"input":{"model_bytes":params.get("propagator").and_then(Value::as_str).map(str::len)},
            "output":result.as_ref().ok().map(|v|json!({"model":v.get("propagator"),"hpop":v.get("hpop")})),
            "error":result.as_ref().err().map(error_class)})
    });
    result
}

pub(crate) fn cmd_object_info(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let scenario = engine.require_scenario()?;
        let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
        let mut value = object_json(object, scenario.display.length_unit);
        if !matches!(object, ObjectRef::Constellation(_) | ObjectRef::Chain(_)) {
            value["visible"] = json!(!engine.hidden_objects.contains(&object.id()));
        }
        Ok(value)
    })();
    stkcraft_trace::function_result("engine::cmd_object_info", || {
        json!({
            "input":{"name_bytes":params.get("name").and_then(Value::as_str).map(str::len)},
            "output":{"object_id":result.as_ref().ok().and_then(|v|v.get("objectId"))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_sensor_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let scenario = engine.require_scenario()?;
        let sensor = scenario
            .sensors
            .iter()
            .find(|sensor| sensor.name == name)
            .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
        let fov = if params.get("fovType").is_some() { fov_param(params)? } else { sensor.fov.clone() };
        let boresight = if params.get("boresight").is_some() {
            boresight_param(params)?
        } else {
            if sensor.boresight.velocity_frame().is_some() {
                validate_nadir_fields(params)?;
            }
            sensor.boresight.clone()
        };
        if params.get("fovType").is_none() && params.get("boresight").is_none() {
            return Err(invalid_params("sensor.set: expected fovType and/or boresight"));
        }
        engine.require_scenario_mut()?.set_sensor(name, fov, boresight)?;
        let scenario = engine.require_scenario()?;
        let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
        Ok(object_json(object, scenario.display.length_unit))
    })();
    stkcraft_trace::function_result("engine::cmd_sensor_set", || {
        json!({
            "input":{"changes_fov":params.get("fovType").is_some(),"changes_law":params.get("boresight").is_some()},
            "output":result.as_ref().ok().map(|v|json!({"object_id":v.get("objectId"),"mode":v.pointer("/boresight/mode"),"parent_id":v.get("parentId")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_facility_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let facility = scenario
        .facilities
        .iter()
        .find(|facility| facility.name == name)
        .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let lat = optional_number(params, &["lat", "latDeg"], facility.lat_deg)?;
    let lon = optional_number(params, &["lon", "lonDeg"], facility.lon_deg)?;
    let height = optional_number(params, &["height", "heightKm"], facility.height_km)?;
    let elevation_mask = optional_number(params, &["elevationMaskDeg", "elevationMask"], facility.elevation_mask_deg)?;
    let color = color_param(params)?;
    engine.require_scenario_mut()?.set_facility(name, lat, lon, height, elevation_mask, color)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

pub(crate) fn cmd_target_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let target = scenario
        .targets
        .iter()
        .find(|target| target.name == name)
        .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let lat = optional_number(params, &["lat", "latDeg"], target.lat_deg)?;
    let lon = optional_number(params, &["lon", "lonDeg"], target.lon_deg)?;
    let height = optional_number(params, &["height", "heightKm"], target.height_km)?;
    let elevation_mask = optional_number(params, &["elevationMaskDeg", "elevationMask"], target.elevation_mask_deg)?;
    let color = color_param(params)?;
    engine.require_scenario_mut()?.set_target(name, lat, lon, height, elevation_mask, color)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}
