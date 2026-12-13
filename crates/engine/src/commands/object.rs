//! Object creation, editing, state, subpoint and propagation commands.

use crate::*;

pub(crate) fn cmd_object_visible(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?.to_string();
    if engine.require_scenario()?.object(&name).is_none() {
        return Err(EngineError::Scenario(stkcraft_scenario::ScenarioError::UnknownObject(name)));
    }
    if let Some(value) = params.get("visible") {
        let visible = value.as_bool().ok_or_else(|| invalid_params("visible: expected a boolean"))?;
        if visible {
            engine.hidden_objects.remove(&name);
        } else {
            engine.hidden_objects.insert(name.clone());
        }
    }
    Ok(json!({"name": name, "visible": !engine.hidden_objects.contains(&name)}))
}

pub(crate) fn cmd_object_list(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let scenario = engine.require_scenario()?;
    let unit = scenario.display.length_unit;
    let mut objects = scenario.objects().iter().map(|object| object_json(*object, unit)).collect::<Vec<_>>();
    for object in &mut objects {
        if let Some(name) = object.get("name").and_then(Value::as_str) {
            object["visible"] = json!(!engine.hidden_objects.contains(name));
        }
    }
    Ok(json!({
        "objects": objects,
        "count": objects.len(),
        "centralBody": scenario.central_body.as_str(),
        "displayFrame": frame_name(scenario.display_frame),
        "eop": eop_json(scenario.eop.clone()),
        "policyId": scenario.policy_id.clone(),
        "policyVersion": scenario.policy_version,
        "lengthUnit": unit.symbol(),
        "timeFormat": scenario.display.time_format.as_str(),
    }))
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
        if params.get("body").is_none() && params.get("parentBody").is_none() {
            return Err(invalid_params("body: explicit host required for elements or SPK"));
        }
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
    let name = string_param(params, "name")?;
    let new_name = string_param(params, "newName")?;
    let renamed = engine.require_scenario_mut()?.rename_object(name, new_name)?;
    if engine.hidden_objects.remove(name) {
        engine.hidden_objects.insert(new_name.to_string());
    }
    Ok(json!({"renamed": renamed, "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects())}))
}

pub(crate) fn cmd_object_remove(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let removed = engine.require_scenario_mut()?.remove_object(name)?;
    let names = removed.iter().map(|object| object.name.clone()).collect::<Vec<_>>();
    let existing: BTreeSet<String> = engine.scenario.as_ref().map(|scenario| scenario.object_names().into_iter().collect()).unwrap_or_default();
    engine.hidden_objects.retain(|hidden| existing.contains(hidden));
    Ok(json!({
        "removed": names,
        "deleted": names.first(),
        "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()),
    }))
}

pub(crate) fn cmd_object_delete(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let removed = engine.require_scenario_mut()?.remove_object(name)?;
    let deleted = removed.first().map(|object| object.name.clone()).unwrap_or_default();
    let existing: BTreeSet<String> = engine.scenario.as_ref().map(|scenario| scenario.object_names().into_iter().collect()).unwrap_or_default();
    engine.hidden_objects.retain(|hidden| existing.contains(hidden));
    Ok(json!({"deleted": deleted, "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects())}))
}

pub(crate) fn cmd_propagate_track(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    if element_satellite(engine.require_scenario()?, name).is_some() {
        return Err(invalid_params("element track export unavailable: per-sample source provenance is not yet provided"));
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
    let sample_count = raw_samples.floor() as usize;
    let scenario = engine.require_scenario()?;
    let unit = scenario.display.length_unit;
    let mission = engine.mission_snapshot();
    let mut points = Vec::with_capacity(sample_count);
    for index in 0..sample_count {
        let track_minutes = index as f64 * step;
        if track_minutes > minutes + 1e-9 {
            break;
        }
        let position = mission.mission_state(name, Frame::Icrf, track_minutes)?.position;
        points.push(json!({
            "minutes": track_minutes,
            "x": unit.from_km(position.x),
            "y": unit.from_km(position.y),
            "z": unit.from_km(position.z),
            "unit": unit.symbol(),
        }));
    }
    Ok(Value::Array(points))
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
    let name = string_param(params, "name")?;
    let minutes = f64_param(params, "minutes", engine.minutes)?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    let scenario = engine.require_scenario()?;
    if element_satellite(scenario, name).is_some() {
        return cmd_object_state(engine, &json!({"name": name, "minutes": minutes, "frame":"icrf"}));
    }
    let unit = scenario.display.length_unit;
    let state = engine.mission_state(name, Frame::Icrf, minutes)?;
    Ok(json!({
        "name": name,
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
    }))
}

pub(crate) fn cmd_body_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let body = body_param(params)?;
    engine.require_scenario_mut()?.central_body = body;
    let scenario = engine.require_scenario()?;
    Ok(json!({"centralBody": body.as_str(), "displayFrame": frame_name(scenario.display_frame), "eop": eop_json(scenario.eop.clone())}))
}

pub(crate) fn cmd_frame_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let frame = frame_param(params)?;
    engine.require_scenario_mut()?.display_frame = frame;
    let scenario = engine.require_scenario()?;
    Ok(json!({"displayFrame": frame_name(frame), "centralBody": scenario.central_body.as_str(), "eop": eop_json(scenario.eop.clone())}))
}

pub(crate) fn cmd_eop_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let current = engine.require_scenario()?.eop.clone().unwrap_or_default();
    let ut1_minus_utc_s = optional_number(params, &["ut1MinusUtcS", "ut1"], current.ut1_minus_utc_s)?;
    let xp_arcsec = optional_number(params, &["xpArcsec", "xp"], current.xp_arcsec)?;
    let yp_arcsec = optional_number(params, &["ypArcsec", "yp"], current.yp_arcsec)?;
    let eop = Eop { ut1_minus_utc_s, xp_arcsec, yp_arcsec, source: "user".to_string(), version: "1".to_string() };
    eop.validate().map_err(|err| invalid_params(format!("eop: {err}")))?;
    let payload = eop_json(Some(eop.clone()));
    engine.require_scenario_mut()?.eop = Some(eop);
    Ok(json!({"eop": payload}))
}

/// Resolve the explicitly selected spacecraft kernel through the same graph and epoch.
pub(crate) fn spk_state_wrt_tai(engine: &Engine, mut state: SpkState, tai: Epoch) -> Result<SpkState, EngineError> {
    let rate = engine.kernel_time_model()?.model.rate_from_epoch(tai)?;
    state.velocity_km_s = state.velocity_km_s.scale(rate);
    Ok(state)
}

pub(crate) fn kernel_state(
    engine: &Engine,
    satellite: &Satellite,
    target: i32,
    origin: Origin,
    tai: Epoch,
) -> Result<(SpkState, SpkState, Vec<Value>), EngineError> {
    let loaded: Vec<_> = engine
        .kernels
        .iter()
        .filter_map(|kernel| match &kernel.data {
            KernelData::Spk(spk) => Some((kernel, spk)),
            _ => None,
        })
        .collect();
    let spks: Vec<&Spk> = loaded.iter().map(|(_, spk)| *spk).collect();
    if spks.is_empty() {
        return Err(invalid_params("no SPK kernel loaded"));
    }
    let set = SpkSet::new(&spks);
    let et = engine.spice_et(tai)?;
    let (relative, mut sources) = set.state_between_with_sources(target, satellite.body.naif_id(), et)?;
    let relative = spk_state_wrt_tai(engine, relative, tai)?;
    let center = match origin {
        Origin::Geocentric => 399,
        Origin::Heliocentric => 10,
        Origin::Ssb => 0,
    };
    // A missing SPK path cannot be replaced by an analytically positioned host:
    // its coordinate scaling has not been established as BCRS-compatible.
    let (global, global_sources) = set.state_between_with_sources(target, center, et)?;
    let global = spk_state_wrt_tai(engine, global, tai)?;
    sources.extend(global_sources);
    sources.sort_unstable();
    sources.dedup();
    let sources = spk_source_metadata(&loaded, &sources)?;
    if [global.position_km, global.velocity_km_s, relative.position_km, relative.velocity_km_s]
        .into_iter()
        .any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite())
    {
        return Err(invalid_params("non-finite composed SPK spacecraft state"));
    }
    Ok((global, relative, sources))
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
    let result = cmd_object_state_untraced(engine, params);
    // Object names are user data and are not traced; only the identity and frame fields are.
    stkcraft_trace::function_result("engine::cmd_object_state", || {
        let input = json!({
            "frame": params.get("frame").or_else(|| params.get("displayFrame")).and_then(Value::as_str),
            "origin": params.get("origin").and_then(Value::as_str),
            "minutes": params.get("minutes").and_then(Value::as_f64),
        });
        match &result {
            Ok(value) => json!({
                "input": input,
                "output": {
                    "frame": value.get("frame"), "origin": value.get("origin"), "body": value.get("body"),
                    "parentBody": value.get("parentBody"), "centralBody": value.get("centralBody"),
                    "unit": value.get("unit"), "time_scale": "TAI",
                },
            }),
            Err(error) => json!({"input": input, "error": error.to_string()}),
        }
    });
    result
}

fn cmd_object_state_untraced(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let element_owner = element_satellite(scenario, name);
    let mission = engine.mission_snapshot();
    let frame_text = params.get("frame").or_else(|| params.get("displayFrame")).and_then(Value::as_str).map(|text| text.trim().to_ascii_lowercase());
    let body_fixed = matches!(frame_text.as_deref(), Some("bodyfixed" | "body_fixed" | "body-fixed"));
    let frame = if body_fixed {
        Frame::Icrf
    } else if params.get("frame").is_some() || params.get("displayFrame").is_some() {
        frame_param(params)?
    } else {
        scenario.display_frame
    };
    let origin = origin_param(params)?;
    if origin != Origin::Geocentric
        && !matches!(scenario.object(name), Some(ObjectRef::Satellite(satellite)) if matches!(satellite.orbit_source, OrbitSource::Spk(_)))
    {
        return Err(invalid_params("global origin conversion unavailable: geocentric to barycentric coordinates are not implemented"));
    }
    if body_fixed && origin != Origin::Geocentric {
        return Err(invalid_params("origin: bodyfixed states support only the geocentric origin"));
    }
    if origin != Origin::Geocentric && frame != Frame::Icrf {
        return Err(invalid_params("origin: heliocentric states support only the ICRF frame"));
    }
    let minutes = f64_param(params, "minutes", engine.minutes)?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    let unit = scenario.display.length_unit;
    if body_fixed {
        // Body-fixed kernel spacecraft states are not implemented; never replace
        // an explicitly selected SPK source with the object's orbit elements.
        let satellite = match scenario.object(name) {
            Some(ObjectRef::Satellite(satellite)) => Some(satellite),
            Some(ObjectRef::Sensor(sensor)) => scenario.satellite(&sensor.parent).ok(),
            _ => None,
        };
        if satellite.is_some_and(|satellite| satellite.orbit_source.spk_target().is_some()) {
            return Err(invalid_params("SPK satellites support only the ICRF frame"));
        }
        let state = mission.mission_state_body_fixed(name, minutes)?;
        let mut result = json!({
            "name": name,
            "frame": "bodyfixed",
            "body": body_slug(state.parent_body),
            "parentBody": body_slug(state.parent_body),
            "centralBody": scenario.central_body.as_str(),
            "origin": "geocentric",
            "global": false,
            "minutes": minutes,
            "x": unit.from_km(state.position.x),
            "y": unit.from_km(state.position.y),
            "z": unit.from_km(state.position.z),
            "vx": unit.from_km(state.velocity.x),
            "vy": unit.from_km(state.velocity.y),
            "vz": unit.from_km(state.velocity.z),
            "unit": unit.symbol(),
            "velocityUnit": format!("{}/s", unit.symbol()),
        });
        let surface = match scenario.object(name) {
            Some(ObjectRef::Facility(_) | ObjectRef::Target(_)) => true,
            Some(ObjectRef::Sensor(sensor)) => matches!(scenario.object(&sensor.parent), Some(ObjectRef::Facility(_))),
            _ => false,
        };
        if surface {
            result["positionModel"] = json!("stored surface coordinates");
        } else {
            let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
            state_provenance(engine, &mission, element_owner, state.parent_body, tai, &mut result)?;
        }
        return Ok(result);
    }
    let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;

    if let Some(ObjectRef::Satellite(satellite)) = scenario.object(name)
        && let Some(target) = satellite.orbit_source.spk_target()
    {
        let (global, relative, sources) = kernel_state(engine, satellite, target, origin, tai)?;
        let time_source = engine.kernel_time_model()?;
        let (position, velocity) = if frame == Frame::Icrf {
            (global.position_km, global.velocity_km_s)
        } else {
            let state = mission.mission_state(name, frame, minutes)?;
            (state.position, state.velocity)
        };
        return Ok(json!({
            "name":name, "frame":frame_name(frame), "body":body_slug(satellite.body),
            "parentBody":body_slug(satellite.body), "centralBody":scenario.central_body.as_str(), "origin":origin.name(), "global":true,
            "minutes":minutes, "x":unit.from_km(position.x), "y":unit.from_km(position.y), "z":unit.from_km(position.z),
            "vx":unit.from_km(velocity.x), "vy":unit.from_km(velocity.y), "vz":unit.from_km(velocity.z),
            "relativeXKm":relative.position_km.x, "relativeYKm":relative.position_km.y, "relativeZKm":relative.position_km.z,
            "relativeVxKmS":relative.velocity_km_s.x, "relativeVyKmS":relative.velocity_km_s.y, "relativeVzKmS":relative.velocity_km_s.z,
            "relativeFrame":"icrf",
            "parentSource":"kernel", "source":"kernel", "kernels":sources,
            "unit":unit.symbol(), "velocityUnit":format!("{}/s",unit.symbol()), "velocityTimeScale":"TAI",
            "coordinateConvention":"unverified",
            "timeConversionModel":"NAIF LSK ET/TDB approximation; physical accuracy unverified",
            "timeKernel":{"sha256":time_source.sha256,"loadOrigin":time_source.load_origin}
        }));
    }
    let state = mission.mission_state(name, frame, minutes)?;
    let mut result = json!({
        "name": name,
        "frame": frame_name(state.frame),
        "body": body_slug(state.parent_body),
        "parentBody": body_slug(state.parent_body),
        "centralBody": scenario.central_body.as_str(),
        "origin": origin.name(),
        "global": state.parent_body != BodyId::Earth || origin != Origin::Geocentric,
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
    });
    state_provenance(engine, &mission, element_owner, state.parent_body, tai, &mut result)?;
    Ok(result)
}

/// Source labels shared by the ICRF and body-fixed `object.state` branches; traced at the
/// `engine::cmd_object_state` boundary.
fn state_provenance(
    engine: &Engine,
    mission: &crate::MissionSnapshot<'_>,
    element_owner: Option<&Satellite>,
    parent_body: BodyId,
    tai: Epoch,
    result: &mut Value,
) -> Result<(), EngineError> {
    if let Some(satellite) = element_owner
        && let Some(binding) = mission.orbit_gm_bindings().get(&satellite.name)
    {
        result["gmSource"] = json!({"body":binding.naif_id,"path":binding.path,"sha256":binding.sha256,"variable":binding.variable,"gmBits":binding.gm_bits,"gm":binding.validate()?,"unit":"km**3/s**2","sourceKind":"user-supplied","dynamicalConvention":binding.dynamical_convention,"integrity":"content-matched"});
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
}

/// `object.subpoint`: satellites through the body-fixed mission state (the same GM snapshot and
/// refusals as `object.state`); surface objects from their stored coordinates, labelled with the
/// owner body and datum. DEBUG contract `engine::cmd_object_subpoint`: object kind and minutes in;
/// owner, datum and lat/lon/alt out, or an error class. Object names are never recorded.
pub(crate) fn cmd_object_subpoint(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = cmd_object_subpoint_untraced(engine, params);
    stkcraft_trace::function_result("engine::cmd_object_subpoint", || {
        let kind =
            params.get("name").and_then(Value::as_str).and_then(|name| engine.scenario.as_ref().and_then(|scenario| scenario.object(name))).map(
                |object| match object {
                    ObjectRef::Satellite(_) => "satellite",
                    ObjectRef::Facility(_) => "facility",
                    ObjectRef::Target(_) => "target",
                    ObjectRef::Sensor(_) => "sensor",
                },
            );
        let input = json!({"object_kind": kind, "minutes": params.get("minutes").and_then(Value::as_f64), "time_scale": "TAI"});
        match &result {
            Ok(value) => json!({"input": input, "output": {"body": value.get("body"), "datum": value.get("datum"),
                "lat_deg": value.get("latDeg"), "lon_deg": value.get("lonDeg"), "alt_km": value.get("altKm")}}),
            Err(error) => json!({"input": input, "error_class": crate::error_class(error)}),
        }
    });
    result
}

fn cmd_object_subpoint_untraced(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let minutes = f64_param(params, "minutes", engine.minutes)?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let (owner, lat_deg, lon_deg, alt_km) = match object {
        // Stored coordinates define a surface site; they are returned as given.
        ObjectRef::Facility(facility) => (facility.body, facility.lat_deg, facility.lon_deg, facility.height_km),
        ObjectRef::Target(target) => (target.body, target.lat_deg, target.lon_deg, target.height_km),
        ObjectRef::Sensor(_) => return Err(EngineError::Scenario(ScenarioError::NoState(name.to_string()))),
        ObjectRef::Satellite(satellite) => {
            if satellite.body != BodyId::Earth {
                return Err(invalid_params("geodetic subpoint is available only for Earth-owned satellites"));
            }
            let state = engine.mission_snapshot().mission_state_body_fixed(name, minutes)?;
            let (lat, lon, alt) = stkcraft_frames::ecef_to_geodetic(state.position);
            (BodyId::Earth, lat.to_degrees(), lon.to_degrees(), alt)
        }
    };
    let datum = if owner == BodyId::Earth { "WGS84" } else { "reference ellipsoid" };
    Ok(json!({"name": name, "minutes": minutes, "body": body_slug(owner), "datum": datum, "latDeg": lat_deg, "lonDeg": lon_deg, "altKm": alt_km}))
}

pub(crate) fn cmd_propagator_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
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
    Ok(json!({"name": name, "propagator": propagator.as_str(), "hpop": match hpop { Some(options) => hpop_json(options), None => Value::Null }}))
}

pub(crate) fn cmd_object_info(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let mut value = object_json(object, scenario.display.length_unit);
    value["visible"] = json!(!engine.hidden_objects.contains(name));
    Ok(value)
}

pub(crate) fn cmd_sensor_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let sensor = scenario
        .sensors
        .iter()
        .find(|sensor| sensor.name == name)
        .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let fov = if params.get("fovType").is_some() { fov_param(params)? } else { sensor.fov.clone() };
    let boresight = if params.get("boresight").is_some() { boresight_param(params)? } else { sensor.boresight.clone() };
    if params.get("fovType").is_none() && params.get("boresight").is_none() {
        return Err(invalid_params("sensor.set: expected fovType and/or boresight"));
    }
    engine.require_scenario_mut()?.set_sensor(name, fov, boresight)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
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
