//! Simultaneous geometric relative states. No access filtering or signal corrections.
use crate::*;
use modules::geometry::{self, CartesianState};

/// One bounded, strictly ordered TAI grid shared by the inertial data providers.
pub(crate) fn inertial_grid(engine: &Engine, params: &Value) -> Result<(Frame, Vec<(f64, Epoch)>), EngineError> {
    let result: Result<_, EngineError> = (|| {
        let scene = engine.require_scenario()?;
        let frame = if params.get("frame").is_some() { frame_param(params)? } else { Frame::Icrf };
        if !matches!(frame, Frame::Icrf | Frame::Gcrf | Frame::J2000) {
            return Err(invalid_params("inertial axes icrf, gcrf or j2000 required"));
        }
        let mut epochs = Vec::new();
        if let Some(grid) = params.get("timesMinutes") {
            if params.get("minutes").is_some() {
                return Err(invalid_params("choose minutes or timesMinutes"));
            }
            let times = grid
                .as_array()
                .filter(|v| (1..=geometry::MAX_INERTIAL_SAMPLES).contains(&v.len()))
                .ok_or_else(|| invalid_params("timesMinutes requires 1 to 64 samples"))?;
            for t in times {
                let minutes = t.as_f64().ok_or_else(|| invalid_params("numeric TAI minutes required"))?;
                let tai = scene.time_at(minutes)?;
                // Different JSON values can map to one nanosecond epoch.
                if epochs.last().is_some_and(|&(_, previous)| tai <= previous) {
                    return Err(invalid_params("TAI sample times must strictly increase"));
                }
                epochs.push((minutes, tai));
            }
        } else {
            let minutes = f64_param(params, "minutes", engine.minutes)?;
            epochs.push((minutes, scene.time_at(minutes)?));
        }
        Ok((frame, epochs))
    })();
    stkcraft_trace::function_result("engine::inertial_grid", || {
        json!({
            "input":{"minutes":params.get("minutes").and_then(Value::as_f64),"cursor_minutes":engine.minutes,"time_scale":"TAI",
                     "count":params.get("timesMinutes").and_then(Value::as_array).map(Vec::len),
                     "frame":params.get("frame").and_then(Value::as_str).and_then(|s|Frame::parse(s).ok()).map(Frame::as_str)},
            "output":result.as_ref().ok().map(|(frame,t)|json!({"frame":frame.as_str(),"samples":t.len(),"first_tai":t.first().map(|x|x.1),"last_tai":t.last().map(|x|x.1)})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_object_relative(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let mut ids = None;
    let result: Result<Value, EngineError> = (|| {
        let scene = engine.require_scenario()?;
        let from = string_param(params, "from")?;
        let to = string_param(params, "to")?;
        let a = scene.object(from).ok_or_else(|| invalid_params("unknown observer"))?.id();
        let b = scene.object(to).ok_or_else(|| invalid_params("unknown target"))?.id();
        ids = Some([a, b]);
        if a == b {
            return Err(invalid_params("distinct objects required"));
        }
        let orbital = optional_bool(params, "orbitalFrames", false)?;
        if orbital && !matches!(scene.object(from),Some(ObjectRef::Satellite(s)) if s.body == BodyId::Earth) {
            return Err(invalid_params("orbitalFrames requires an Earth satellite as the primary"));
        }
        let (frame, epochs) = inertial_grid(engine, params)?;
        let mission = engine.mission_snapshot();
        let mut samples = Vec::with_capacity(epochs.len());
        let mut projections = Vec::new();
        for (minutes, tai) in epochs {
            let endpoint = |name: &str, id: u32| -> Result<_, EngineError> {
                let state = mission.mission_state(name, frame, minutes)?;
                state.identity.check(&scene.state_identity(name, minutes)?)?;
                // A globally translated orbit cannot supply a local host-relative vector.
                if state.parent_body != BodyId::Earth || state.identity.origin != stkcraft_scenario::StateOrigin::Global(Origin::Geocentric) {
                    return Err(invalid_params("geocentric Earth objects required"));
                }
                if state.frame != frame || state.identity.epoch_tai != tai || state.identity.object_id != id {
                    return Err(EngineError::StaleAnalysis);
                }
                let p = state.position;
                let v = state.velocity;
                Ok((CartesianState { position: [p.x, p.y, p.z], velocity: [v.x, v.y, v.z] }, state.identity))
            };
            let (observer, first) = endpoint(from, a)?;
            let (target, second) = endpoint(to, b)?;
            let context = state_context(engine, frame, &first, Some(&second), tai)?;
            let state = geometry::relative::resolve(observer, target, stkcraft_time::tdb_seconds_since_j2000(tai)).map_err(invalid_params)?;
            // Use the same signed projection as access constraints, including at the poles.
            let rate = stkcraft_mathlib::formulas::access::range_rate(state.position_km, state.velocity_km_s)
                .ok_or_else(|| invalid_params("invalid range rate"))?;
            if orbital {
                let projection = stkcraft_frames::orbital::Sample::project(
                    frame,
                    tai,
                    (observer.position, observer.velocity),
                    (state.position_km, state.velocity_km_s),
                    state.range_km,
                    rate,
                )
                .ok_or_else(|| invalid_params("undefined primary orbital frame"))?;
                projections.push(projection);
            }
            let mut row = serde_json::to_value(state).map_err(|_| EngineError::AnalysisWorker)?;
            row["rangeRateKmS"] = json!(rate);
            row["minutes"] = json!(minutes);
            row["epochTai"] = json!(tai);
            row["stateContext"] = context;
            samples.push(row);
        }
        // All epochs must resolve before emitting rates, including their
        // neighboring coordinates. Never sample outside the supplied grid.
        for (index, (row, p)) in samples.iter_mut().zip(&projections).enumerate() {
            let pair =
                |v: stkcraft_frames::orbital::Projection| json!({"positionKm":v.position_km,"inertialVelocityDiffKmS":v.inertial_velocity_diff_km_s});
            let rates = if projections.len() > 1 {
                let left = index.checked_sub(1).and_then(|j| projections.get(j));
                let right = projections.get(index + 1);
                let d = p.rates(left, right).ok_or_else(|| invalid_params("unrepresentable sampled orbital rates"))?;
                let method = if left.is_none() {
                    "forward"
                } else if right.is_none() {
                    "backward"
                } else {
                    "centered"
                };
                json!({"method":method,"previousStepS":d.previous_step_s,"nextStepS":d.next_step_s,
                    "ricKmS":d.ric_km_s,"ntcKmS":d.ntc_km_s,"speedRelativeToRicKmS":d.ric_speed_km_s,
                    "rangeRateKmS":d.range_km_s,"rangeRateDotKmS2":d.range_rate_km_s2})
            } else {
                Value::Null
            };
            row["orbital"] = json!({"ric":pair(p.ric),"ntc":pair(p.ntc),"primarySpeedKmS":p.primary_speed_km_s,
                "timeDifferenceS":p.time_difference_s,"sampledRates":rates});
        }
        let mut out = json!({"fromId":a,"toId":b,"frame":frame.as_str(),"originNaifId":399,"timeScale":"TAI","velocityTimeScale":"TAI",
            "kind":"geometricRelative","direction":"toMinusFrom","correction":"none","rateModel":"instantaneousVelocityProjection",
            "rangeRateFormula":"access.range.rate","positiveRangeRate":"receding","samples":samples,
            "proof":{"sourceSha256":modules::formal::RELATIVE_SHA256,"scope":"realRelativeIdentities","certified":false}});
        if orbital {
            out["orbitalFrames"] = json!({"primaryId":a,"ric":["radial","inTrack","crossTrack"],"ntc":["normal","tangential","crossTrack"],
                "projectionFormula":"frames.rotation.orbital","sampledRateFormula":"num.difference.sampled",
                "rateModel":"sampledRotatingCoordinates","interior":"nonuniformQuadratic","boundary":"secant",
                "rangeRateDotSource":"instantaneousVelocityProjection","bundleSha256":modules::formal::BUNDLE_SHA256,"certified":false});
        }
        Ok(out)
    })();
    stkcraft_trace::function_result("engine::cmd_object_relative", || {
        json!({
            "input":{"ids":ids,"orbital_frames":params.get("orbitalFrames").and_then(Value::as_bool),"minutes":params.get("minutes").and_then(Value::as_f64),"time_scale":"TAI",
                "count":params.get("timesMinutes").and_then(Value::as_array).map(Vec::len),
                "frame":params.get("frame").and_then(Value::as_str).and_then(|s|Frame::parse(s).ok()).map(Frame::as_str)},
            "output":result.as_ref().ok().map(|v|json!({"frame":v["frame"],"samples":v["samples"].as_array().map(Vec::len),
                "first_tai":v.pointer("/samples/0/epochTai"),"units":["km","km/s","rad","rad/s"]})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
