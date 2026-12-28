//! Scenario lifecycle, settings, save/load and STK `.sc` import commands.

use crate::*;

/// Keep the exact previous scene identity until even the display-time conversion
/// and the summary have succeeded. A refused open must not discard history or OEM state.
fn install_scenario(engine: &mut Engine, scenario: Scenario) -> Result<Value, EngineError> {
    let count = scenario.total_objects();
    let result: Result<Value, EngineError> = (|| {
        let minutes = scenario.analysis_minutes()?.0;
        let prior = engine.scenario.replace(scenario);
        let prior_minutes = std::mem::replace(&mut engine.minutes, minutes);
        let mut summary = match cmd_scenario_info(engine, &Value::Null) {
            Ok(value) => value,
            Err(err) => {
                engine.scenario = prior;
                engine.minutes = prior_minutes;
                return Err(err);
            }
        };
        engine.reset_history();
        // Missing OEM data disables the affected orbit, not the rest of the project.
        engine.verify_oem_sources();
        summary["canUndo"] = json!(engine.can_undo());
        summary["canRedo"] = json!(engine.can_redo());
        Ok(summary)
    })();
    stkcraft_trace::function_result("engine::install_scenario", || {
        json!({
            "input":{"objects":count},"output":{"installed":result.is_ok(),"minutes":engine.minutes,"time_scale":"TAI"},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_scenario_new(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        let name = params.get("name").and_then(Value::as_str).unwrap_or("Scenario");
        stkcraft_scenario::validate_object_name(name)?;
        install_scenario(engine, Scenario::empty(name))
    })();
    stkcraft_trace::function_result("engine::cmd_scenario_new", || {
        json!({
            "input":{"source":"new"},"output":{"objects":result.as_ref().ok().and_then(|v|v.get("objectCount"))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_scenario_demo(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        let mut scenario = Scenario::sample();
        scenario.name = "Demo Scenario (historical TLE: 2026-11-08)".to_string();
        let satellite = scenario
            .satellites
            .first()
            .map(|satellite| satellite.name.clone())
            .ok_or_else(|| invalid_params("scenario.demo: sample scenario has no satellite"))?;
        scenario.add_facility("Goldstone", 35.426, -116.890, 1.0, None)?;
        scenario.add_facility("Madrid", 40.537, -4.249, 0.85, None)?;
        scenario.add_target("Target-A", 35.0, -117.0, 0.0, None)?;
        scenario.add_sensor_with_fov(
            "Goldstone Sensor",
            "Goldstone",
            SensorFov::Cone { half_angle_deg: 45.0 },
            Boresight::Tracking { target: satellite },
            None,
        )?;
        scenario.set_access_settings(AccessSettings { step_seconds: 30.0, tolerance_seconds: 0.5 })?;
        install_scenario(engine, scenario)
    })();
    stkcraft_trace::function_result("engine::cmd_scenario_demo", || {
        json!({
            "input":{"source":"demo"},"output":{"objects":result.as_ref().ok().and_then(|v|v.get("objectCount"))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}
pub(crate) fn cmd_scenario_sample(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let result = install_scenario(engine, Scenario::sample());
    stkcraft_trace::function_result("engine::cmd_scenario_sample", || {
        json!({
            "input":{"source":"sample"},"output":{"objects":result.as_ref().ok().and_then(|v|v.get("objectCount"))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn parse_scenario_epoch(value: &Value) -> Result<Epoch, EngineError> {
    match value {
        Value::Object(_) => serde_json::from_value(value.clone()).map_err(|_| invalid_params("epoch: invalid TAI seconds and nanoseconds")),
        Value::String(text) => {
            if let Ok(epoch) = Epoch::from_tai_seconds_decimal(text) {
                return Ok(epoch);
            }
            if let Ok(parsed) = DateTime::parse_from_rfc3339(text) {
                return Ok(Epoch::from_utc(parsed.with_timezone(&Utc))?);
            }
            for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
                if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
                    return Ok(Epoch::from_utc(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))?);
                }
            }
            for format in ["%Y-%m-%dT%H:%M:%SZ", "%Y-%m-%dT%H:%M:%S%.fZ", "%Y-%m-%d"] {
                if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
                    return Ok(Epoch::from_utc(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))?);
                }
            }
            if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
                if let Some(naive) = date.and_hms_opt(0, 0, 0) {
                    return Ok(Epoch::from_utc(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))?);
                }
            }
            Err(invalid_params("epoch: expected ISO 8601 UTC, decimal TAI seconds, or seconds/nanoseconds object"))
        }
        _ => Err(invalid_params("epoch: expected ISO 8601 UTC, decimal TAI seconds, or seconds/nanoseconds object")),
    }
}

pub(crate) fn scenario_display_value<'a>(params: &'a Value, key: &str) -> Option<&'a Value> {
    params.get("display").and_then(|display| display.get(key)).or_else(|| params.get(key))
}

pub(crate) fn parse_length_unit(value: &Value) -> Result<LengthUnit, EngineError> {
    let text = value.as_str().ok_or_else(|| invalid_params("lengthUnit: expected km, mi or nmi"))?;
    match text.to_ascii_lowercase().as_str() {
        "km" => Ok(LengthUnit::Km),
        "mi" => Ok(LengthUnit::Mi),
        "nmi" => Ok(LengthUnit::Nmi),
        _ => Err(invalid_params("lengthUnit: expected km, mi or nmi")),
    }
}

pub(crate) fn parse_time_format(value: &Value) -> Result<TimeFormat, EngineError> {
    let text = value.as_str().ok_or_else(|| invalid_params("timeFormat: expected iso, utcg, jd or mjd"))?;
    match text.to_ascii_lowercase().as_str() {
        "iso" => Ok(TimeFormat::Iso),
        "utcg" => Ok(TimeFormat::UtcG),
        "jd" => Ok(TimeFormat::Jd),
        "mjd" => Ok(TimeFormat::Mjd),
        _ => Err(invalid_params("timeFormat: expected iso, utcg, jd or mjd")),
    }
}

/// Resolve a complete period against the staged reference epoch. Bounds
/// must survive the same minute interface consumed by access and playback.
fn analysis_period(scene: &Scenario, params: &Value, duration: Option<f64>) -> Result<Option<(Epoch, Epoch, f64)>, EngineError> {
    let keys = [("startUtc", "stopUtc"), ("startTai", "stopTai"), ("startMinutes", "stopMinutes")];
    let mut kinds = keys.into_iter().filter(|(a, b)| params.get(a).is_some() || params.get(b).is_some());
    let kind = kinds.next();
    let result: Result<_, EngineError> = (|| {
        let Some((a, b)) = kind else { return Ok(None) };
        if kinds.next().is_some()
            || params.get("duration").is_some() && params.get("durationMinutes").is_some()
            || params.get("epoch").is_some() && params.get("epochTai").is_some()
        {
            return Err(invalid_params("analysis period: use one time representation and no duplicate aliases"));
        }
        let parse = |key: &str| -> Result<Epoch, EngineError> {
            let value = params.get(key).ok_or_else(|| invalid_params("analysis period: supply start and matching stop or duration"))?;
            match a {
                "startUtc" => value
                    .as_str()
                    .and_then(|s| Epoch::from_iso_utc(s).ok())
                    .ok_or_else(|| invalid_params("analysis period: expected a valid UTC instant YYYY-MM-DDTHH:MM:SS[.fffffffff]Z")),
                "startTai" => <stkcraft_time::EpochParts as serde::Deserialize>::deserialize(value)
                    .ok()
                    .filter(|_| value.is_object())
                    .and_then(|parts| Epoch::from_parts(parts).ok())
                    .ok_or_else(|| invalid_params("analysis period: expected TAI seconds and nanoseconds")),
                _ => scene
                    .time_at(value.as_f64().ok_or_else(|| invalid_params("analysis period: expected signed TAI minutes"))?)
                    .map_err(|_| invalid_params("analysis period: minute offset out of range")),
            }
        };
        let start = parse(a)?;
        let stop = match duration {
            Some(_) if params.get(b).is_some() => return Err(invalid_params("analysis period: supply stop or duration, not both")),
            Some(minutes) => start.checked_add(TimeSpan::from_seconds_f64(minutes * 60.)?)?,
            None => parse(b)?,
        };
        if start >= stop {
            return Err(invalid_params("analysis period: stop must be later than start"));
        }
        let offset = |at: Epoch| -> Result<f64, EngineError> {
            let m = at.duration_since(scene.epoch)?.seconds_f64() / 60.;
            if scene.time_at(m).ok() != Some(at) {
                return Err(invalid_params("analysis period: choose an epoch closer to the bounds to preserve nanoseconds"));
            }
            Ok(m)
        };
        let first = offset(start)?;
        offset(stop)?;
        Ok(Some((start, stop, first)))
    })();
    stkcraft_trace::function_result("engine::analysis_period", || {
        json!({
            "input":{"epoch_tai":scene.epoch.parts().ok(),"start_kind":kind.map(|p|p.0),"duration_min":duration,
            "start_min":params.get("startMinutes").and_then(Value::as_f64),"stop_min":params.get("stopMinutes").and_then(Value::as_f64),"time_scale":"TAI"},
            "output":result.as_ref().ok().and_then(|v|*v).map(|(a,b,m)|json!({"start_tai":a.parts().ok(),"stop_tai":b.parts().ok(),"minutes":m})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_scenario_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let name = params.get("name").map(|v| v.as_str().ok_or_else(|| invalid_params("name: expected a string"))).transpose()?;
        if let Some(name) = name {
            stkcraft_scenario::validate_object_name(name)?;
        }
        let epoch = match params.get("epoch").or_else(|| params.get("epochTai")) {
            Some(Value::String(text))
                if text.split_once('.').is_some_and(|(_, fraction)| fraction.bytes().take(10).take_while(u8::is_ascii_digit).count() > 9) =>
            {
                return Err(invalid_params("epoch: maximum precision is one nanosecond"));
            }
            Some(value) => Some(parse_scenario_epoch(value)?),
            None => None,
        };
        let duration = match params.get("duration").or_else(|| params.get("durationMinutes")) {
            Some(value) => {
                let minutes = value.as_f64().ok_or_else(|| invalid_params("duration: expected a non-negative number of minutes"))?;
                if !minutes.is_finite() || minutes < 0.0 {
                    return Err(invalid_params("duration: expected a non-negative number of minutes"));
                }
                Some(minutes)
            }
            None => None,
        };
        let central_body = match params.get("centralBody").or_else(|| params.get("body")) {
            Some(_) => Some(body_param(params)?),
            None => None,
        };
        let length_unit = match scenario_display_value(params, "lengthUnit") {
            Some(value) => Some(parse_length_unit(value)?),
            None => None,
        };
        let time_format = match scenario_display_value(params, "timeFormat").or_else(|| scenario_display_value(params, "format")) {
            Some(value) => Some(parse_time_format(value)?),
            None => None,
        };
        let epoch_changed = epoch.is_some();
        let scenario = engine.require_scenario_mut()?;
        if let Some(epoch) = epoch {
            scenario.epoch = epoch;
        }
        let period = analysis_period(scenario, params, duration)?;
        if period.is_none()
            && name.is_none()
            && epoch.is_none()
            && duration.is_none()
            && central_body.is_none()
            && length_unit.is_none()
            && time_format.is_none()
        {
            return Err(invalid_params("scenario.set: expected name, epoch, analysis period, duration, centralBody, lengthUnit or timeFormat"));
        }
        if let Some(name) = name {
            scenario.name = name.to_owned();
        }
        if let Some((start, stop, _)) = period {
            scenario.start = start;
            scenario.stop = stop;
        } else if let Some(minutes) = duration {
            scenario.stop = scenario.start.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
        }
        if let Some(body) = central_body {
            scenario.central_body = body;
        }
        if let Some(unit) = length_unit {
            scenario.display.length_unit = unit;
        }
        if let Some(format) = time_format {
            scenario.display.time_format = format;
        }
        if scenario.start > scenario.stop {
            return Err(EngineError::Scenario(stkcraft_scenario::ScenarioError::Corrupt("scenario time range is invalid".to_string())));
        }
        if let Some((_, _, minutes)) = period {
            engine.minutes = minutes;
        } else if epoch_changed {
            engine.minutes = 0.0;
        }
        cmd_scenario_info(engine, &Value::Null)
    })();
    stkcraft_trace::function_result("engine::cmd_scenario_set", || {
        json!({
            "input":{"epoch":params.get("epoch").or_else(||params.get("epochTai")).is_some(),"name":params.get("name").is_some(),
            "duration_min":params.get("duration").or_else(||params.get("durationMinutes")).and_then(Value::as_f64),"time_scale":"TAI"},
            "output":result.as_ref().ok().map(|r|json!({"epoch_tai":r.get("epochTai"),"start_tai":r.get("startTai"),"stop_tai":r.get("stopTai"),"minutes":r.get("minutes")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_scenario_info(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let scenario = engine.require_scenario()?;
        let epoch = format_time(scenario, scenario.epoch)?;
        let (start, stop) = scenario.analysis_minutes()?;
        let utc = |at| stkcraft_time::format_epoch(at, stkcraft_time::TimeFormat::Iso8601).ok();
        // Read shared PCKs once so one response cannot mix revisions of a file.
        let gm = (!scenario.gm_bindings.is_empty()).then(|| engine.current_gm().0);
        Ok(json!({
            "name": scenario.name,
            "epoch": epoch,
            "epochTai": scenario.epoch.parts()?,
            "startUtc":utc(scenario.start),"stopUtc":utc(scenario.stop),
            "startMinutes":start,"stopMinutes":stop,
            "startTai": scenario.start.parts()?,
            "stopTai": scenario.stop.parts()?,
            "durationMinutes": scenario.stop.duration_since(scenario.start)?.seconds_f64() / 60.0,
            "objects": scenario.object_names(),
            "objectCount": scenario.total_objects(),
            "minutes": engine.minutes,
            "propagators": scenario.satellites.iter().filter_map(|satellite| satellite.orbit_source.resolved_tle_model().map(|(propagator, hpop)| json!({
                "name": satellite.name,
                "propagator": propagator.as_str(),
                "hpop": hpop,
            }))).collect::<Vec<_>>(),
            "centralBody": scenario.central_body.as_str(),
            "displayFrame": frame_name(scenario.display_frame),
            "eop": eop_json(scenario),
            "policyId": scenario.policy_id.clone(),
            "policyVersion": scenario.policy_version,
            "lengthUnit": scenario.display.length_unit.symbol(),
            "timeFormat": scenario.display.time_format.as_str(),
            "gmBindings": scenario.gm_bindings.iter().map(|binding| {
                let status = gm.as_ref().and_then(|snapshot| snapshot.get(&binding.naif_id))
                    .filter(|(verified, _)| verified == binding)
                    .map(|(_, result)| match result { Ok(_) => "content matched; user-supplied source; revalidated before use".to_string(), Err(error) => format!("unverified: {error}") })
                    .unwrap_or_else(|| "unverified".to_string());
                json!({"body":binding.naif_id,"path":binding.path,"sha256":binding.sha256,"variable":binding.variable,"gmBits":binding.gm_bits,"sourceKind":"user-supplied","dynamicalConvention":binding.dynamical_convention,"status":status})
            }).collect::<Vec<_>>(),
            "canUndo": engine.can_undo(),
            "canRedo": engine.can_redo(),
        }))
    })();
    stkcraft_trace::function_result("engine::cmd_scenario_info", || {
        stkcraft_trace::json!({"input":{"scenario":engine.scenario.is_some(),"gm_bindings":engine.scenario.as_ref().map(|s|s.gm_bindings.len())},
            "output":result.as_ref().ok().map(|v|json!({"body":v.get("centralBody"),"frame":v.get("displayFrame"),"daily_sha256":v.pointer("/eop/sha256"),
                "propagators":v["propagators"].as_array().map(Vec::len),"gm_statuses":v["gmBindings"].as_array().map(Vec::len),"start_tai":v.get("startTai"),"stop_tai":v.get("stopTai"),"epoch_tai":v.get("epochTai"),"time_scale":"TAI"})),"error":result.is_err()})
    });
    result
}

pub(crate) fn cmd_scenario_save(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let path = PathBuf::from(string_param(params, "path")?);
        let scenario = engine.require_scenario()?;
        stkcraft_scenario::validate_scenario_path(&path)?;
        engine.check_session_output(&path)?;
        engine.check_kernel_output(&path)?;
        let bytes = scenario.save_to_path(&path)?;
        Ok(json!({
            "path": path.display().to_string(),
            "bytes": bytes,
            "schemaVersion": SCENARIO_SCHEMA_VERSION,
            "centralBody": scenario.central_body.as_str(),
            "displayFrame": frame_name(scenario.display_frame),
            "eop": eop_json(scenario),
            "policyId": scenario.policy_id.clone(),
            "policyVersion": scenario.policy_version,
        }))
    })();
    stkcraft_trace::function_result("engine::cmd_scenario_save", || {
        json!({
            "input":{"revision":engine.scenario_revision,"kernels":engine.kernels.len()},
            "output":{"bytes":result.as_ref().ok().and_then(|v|v.get("bytes"))},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_scenario_load(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let path = PathBuf::from(string_param(params, "path")?);
        let scenario = Scenario::load_from_path(&path)?;
        install_scenario(engine, scenario)
    })();
    stkcraft_trace::function_result("engine::cmd_scenario_load", || {
        json!({
            "input":{"source":"native","path_supplied":params.get("path").is_some()},
            "output":result.as_ref().ok().map(|_|json!({"loaded":engine.scenario.is_some(),"minutes":engine.minutes,"time_scale":"TAI"})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn imported_time_json(time: Option<&stkcraft_formats::stk_sc::ImportedTime>) -> Value {
    match time {
        Some(time) => json!({"raw": time.raw, "taiSeconds": time.epoch.map(|epoch| epoch.tai_seconds_f64())}),
        None => Value::Null,
    }
}

pub(crate) fn imported_object_json(object: &ImportedObject) -> Value {
    let properties =
        object.properties.iter().map(|(key, value)| (key.clone(), Value::String(value.clone()))).collect::<serde_json::Map<String, Value>>();
    let orbit = match &object.orbit {
        Some(orbit) => json!({
            "semiMajorAxisKm": orbit.semi_major_axis_km,
            "eccentricity": orbit.eccentricity,
            "inclinationDeg": orbit.inclination_deg,
            "raanDeg": orbit.raan_deg,
            "argPerigeeDeg": orbit.arg_perigee_deg,
            "meanAnomalyDeg": orbit.mean_anomaly_deg,
            "epoch": orbit.epoch,
        }),
        None => Value::Null,
    };
    let ground = match &object.ground {
        Some(ground) => json!({"latDeg": ground.lat_deg, "lonDeg": ground.lon_deg, "heightKm": ground.height_km}),
        None => Value::Null,
    };
    let sensor = match &object.sensor {
        Some(sensor) => json!({
            "parent": sensor.parent,
            "halfAngleDeg": sensor.half_angle_deg,
            "azDeg": sensor.az_deg,
            "elDeg": sensor.el_deg,
        }),
        None => Value::Null,
    };
    json!({
        "name": object.name,
        "kind": object.kind.as_str(),
        "source": object.source,
        "fileVersion": object.file_version,
        "parent": object.parent,
        "properties": properties,
        "tle": object.tle,
        "orbit": orbit,
        "ground": ground,
        "sensor": sensor,
        "importable": object.importable,
        "notes": object.notes,
    })
}

pub(crate) fn import_report_json(report: &ImportReport) -> Value {
    let scenario = match &report.scenario {
        Some(scenario) => json!({
            "name": scenario.name,
            "mainFile": scenario.main_file,
            "version": scenario.version,
            "epoch": imported_time_json(scenario.epoch.as_ref()),
            "start": imported_time_json(scenario.start.as_ref()),
            "stop": imported_time_json(scenario.stop.as_ref()),
        }),
        None => Value::Null,
    };
    let objects = report.objects.iter().map(imported_object_json).collect::<Vec<_>>();
    let unknown_items =
        report.unknown_items.iter().map(|item| json!({"path": item.path, "kind": item.kind, "reason": item.reason})).collect::<Vec<_>>();
    let importable = report.objects.iter().filter(|object| object.importable).count();
    json!({
        "root": report.root,
        "mainFile": report.main_file,
        "fidelity": report.fidelity.as_str(),
        "entriesScanned": report.entries_scanned,
        "bytesRead": report.bytes_read,
        "scenario": scenario,
        "objects": objects,
        "unknownItems": unknown_items,
        "counts": {
            "objects": report.objects.len(),
            "importableObjects": importable,
            "unknownItems": report.unknown_items.len(),
        },
    })
}

pub(crate) fn add_imported_object(scenario: &mut Scenario, object: &ImportedObject) -> Result<(), String> {
    match object.kind {
        ImportedKind::Satellite => {
            let tle = object.tle.as_ref().ok_or_else(|| "satellite has no derivable TLE".to_string())?;
            scenario.add_satellite(&object.name, &tle[0], &tle[1], None).map_err(|error| error.to_string())?;
        }
        ImportedKind::Facility => {
            let ground = object.ground.as_ref().ok_or_else(|| "facility has no latitude/longitude".to_string())?;
            scenario.add_facility(&object.name, ground.lat_deg, ground.lon_deg, ground.height_km, None).map_err(|error| error.to_string())?;
        }
        ImportedKind::Target => {
            let ground = object.ground.as_ref().ok_or_else(|| "target has no latitude/longitude".to_string())?;
            scenario.add_target(&object.name, ground.lat_deg, ground.lon_deg, ground.height_km, None).map_err(|error| error.to_string())?;
        }
        ImportedKind::Sensor => {
            let sensor = object.sensor.as_ref().ok_or_else(|| "sensor has no parent/FOV".to_string())?;
            scenario
                .add_sensor(&object.name, &sensor.parent, sensor.half_angle_deg, sensor.az_deg, sensor.el_deg, None)
                .map_err(|error| error.to_string())?;
        }
        ImportedKind::Unknown => return Err("unknown object kind".to_string()),
    }
    Ok(())
}

/// Exact (epoch, start, stop) of an imported STK scenario; the epoch never falls after the start.
pub(crate) fn imported_scenario_times(imported: &stkcraft_formats::stk_sc::ImportedScenario) -> Result<(Epoch, Epoch, Epoch), EngineError> {
    let resolve = || -> Result<(Epoch, Epoch, Epoch), EngineError> {
        let start =
            imported.start.as_ref().and_then(|time| time.epoch).ok_or_else(|| invalid_params("import: scenario start time is not understood"))?;
        let stop =
            imported.stop.as_ref().and_then(|time| time.epoch).ok_or_else(|| invalid_params("import: scenario stop time is not understood"))?;
        if stop <= start {
            return Err(invalid_params("import: scenario stop time must be after start time"));
        }
        let epoch = imported.epoch.as_ref().and_then(|time| time.epoch).unwrap_or(start).min(start);
        Ok((epoch, start, stop))
    };
    let result = resolve();
    stkcraft_trace::function_result("engine::imported_scenario_times", || match &result {
        Ok((epoch, start, stop)) => json!({
            "input": {"time_scale": "UTC", "has_epoch": imported.epoch.is_some()},
            "output": {"time_scale": "TAI", "epoch_tai": epoch.parts().ok(), "start_tai": start.parts().ok(), "stop_tai": stop.parts().ok()},
        }),
        Err(error) => json!({"input": {"time_scale": "UTC", "has_epoch": imported.epoch.is_some()}, "error": error.to_string()}),
    });
    result
}

pub(crate) fn scenario_from_import(report: &ImportReport) -> Result<(Scenario, usize, Vec<String>), EngineError> {
    let imported = report.scenario.as_ref().ok_or_else(|| invalid_params("import: no scenario metadata found"))?;
    let (epoch, start, stop) = imported_scenario_times(imported)?;
    let name = if stkcraft_scenario::validate_object_name(&imported.name).is_ok() { imported.name.clone() } else { "Imported Scenario".to_string() };
    let mut scenario = Scenario::empty(&name);
    scenario.epoch = epoch;
    scenario.start = start;
    scenario.stop = stop;
    let mut issues = Vec::new();
    for object in &report.objects {
        if !object.importable {
            issues.push(format!("{}: object metadata is incomplete", object.name));
            continue;
        }
        if object.kind == ImportedKind::Unknown {
            issues.push(format!("{}: unknown object kind", object.name));
            continue;
        }
        if object.kind != ImportedKind::Satellite && object.kind != ImportedKind::Facility && object.kind != ImportedKind::Target {
            continue;
        }
        if let Err(reason) = add_imported_object(&mut scenario, object) {
            issues.push(format!("{}: {reason}", object.name));
        }
    }
    for object in &report.objects {
        if object.kind != ImportedKind::Sensor || !object.importable {
            continue;
        }
        if let Err(reason) = add_imported_object(&mut scenario, object) {
            issues.push(format!("{}: {reason}", object.name));
        }
    }
    let imported_count = scenario.total_objects();
    Ok((scenario, imported_count, issues))
}

pub(crate) fn cmd_scenario_import_sc(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let path = string_param(params, "path")?;
        let import = optional_bool(params, "import", optional_bool(params, "importScenario", false)?)?;
        let report = stk_sc::scan_sc_dir(Path::new(path))?;
        let mut value = import_report_json(&report);
        if import {
            let (scenario, imported_count, issues) = scenario_from_import(&report)?;
            if imported_count == 0 {
                return Err(invalid_params("import: scenario has no importable objects"));
            }
            let info = install_scenario(engine, scenario)?;
            value["imported"] = json!(true);
            value["importedObjects"] = json!(imported_count);
            value["importIssues"] = json!(issues);
            value["scenarioInfo"] = info;
        } else {
            value["imported"] = json!(false);
            value["importedObjects"] = json!(0);
            value["importIssues"] = json!([]);
        }
        Ok(value)
    })();
    stkcraft_trace::function_result("engine::cmd_scenario_import_sc", || {
        json!({
            "input":{"source":"sc","import":params.get("import").or_else(||params.get("importScenario")).and_then(Value::as_bool)},
            "output":result.as_ref().ok().map(|v|json!({"imported":v.get("imported"),"minutes":engine.minutes,"time_scale":"TAI"})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
