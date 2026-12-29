//! Classical osculating elements at explicit TAI epochs, with a single
//! mission snapshot and a verified GM independent of the propagation model.
use crate::*;
use modules::geometry::{self, CartesianState, osculating};

pub(crate) fn cmd_object_elements(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let scene = engine.require_scenario()?;
        let name = string_param(params, "name")?;
        let Some(ObjectRef::Satellite(sat)) = scene.object(name) else {
            return Err(invalid_params("object.elements requires a satellite"));
        };
        // Global ICRF states of other owners include the host translation.
        // Applying their own GM directly to those states would change the orbit.
        if sat.body != BodyId::Earth {
            return Err(invalid_params("Earth-relative satellite state required"));
        }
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
                .filter(|v| (1..=osculating::MAX_SAMPLES).contains(&v.len()))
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
        let mission = engine.mission_snapshot();
        let gm = engine.verified_host_gm_with(sat.body, &mission.gm).map_err(|_| invalid_params("verified Earth GM required"))?;
        let (binding, _) = mission.gm.get(&sat.body.naif_id()).ok_or(EngineError::StaleAnalysis)?;
        if binding.dynamical_convention != DynamicalConvention::GeocentricTtScaled || binding.validate()?.to_bits() != gm.to_bits() {
            return Err(invalid_params("matching geocentricTtScaled Earth GM required"));
        }
        let mut samples = Vec::with_capacity(epochs.len());
        for (minutes, tai) in epochs {
            let state = mission.mission_state(name, frame, minutes)?;
            state.identity.check(&scene.state_identity(name, minutes)?)?;
            if state.identity.epoch_tai != tai
                || state.parent_body != sat.body
                || state.frame != frame
                || state.identity.origin != stkcraft_scenario::StateOrigin::Global(Origin::Geocentric)
            {
                return Err(EngineError::StaleAnalysis);
            }
            let p = state.position;
            let v = state.velocity;
            let cart = CartesianState { position: [p.x, p.y, p.z], velocity: [v.x, v.y, v.z] };
            let elements = osculating::resolve(&cart, gm).map_err(invalid_params)?;
            let mut row = serde_json::to_value(elements).map_err(|_| EngineError::AnalysisWorker)?;
            row["minutes"] = json!(minutes);
            row["epochTai"] = json!(tai);
            row["positionKm"] = json!(cart.position);
            row["velocityKmS"] = json!(cart.velocity);
            row["stateContext"] = state_context(engine, frame, &state.identity, None, tai)?;
            samples.push(row);
        }
        Ok(json!({
            "objectId":ObjectRef::Satellite(sat).id(),"frame":frame.as_str(),"originNaifId":binding.naif_id,
            "timeScale":"TAI","velocityTimeScale":"TAI","kind":"osculating","samples":samples,
            "gmSource":{"variable":binding.variable,"gm":gm,"unit":"km**3/s**2","gmBits":binding.gm_bits,"sha256":binding.sha256,
                "sourceKind":binding.source_kind,"dynamicalConvention":binding.dynamical_convention,"integrity":"content-matched"},
            "profile":{"provider":"GeoCalc","math":geometry::orbit_math_profile(),"asin":geometry::orbit_asin_profile(),
                "nearCircularLimit":osculating::CIRCULAR_LIMIT},
            "proof":{"sourceSha256":modules::formal::OSCULATING_SHA256,"scope":"realConicIdentities","certified":false}
        }))
    })();
    stkcraft_trace::function_result("engine::cmd_object_elements", || {
        json!({
            "input":{"minutes":params.get("minutes").and_then(Value::as_f64),"count":params.get("timesMinutes").and_then(Value::as_array).map(Vec::len),
                "time_scale":"TAI","object_id":params.get("name").and_then(Value::as_str).and_then(|n|engine.scenario.as_ref()?.object(n)).map(ObjectRef::id),
                "frame":params.get("frame").and_then(Value::as_str).and_then(|f|Frame::parse(f).ok()).map(Frame::as_str)},
            "output":result.as_ref().ok().map(|v|json!({"samples":v["samples"].as_array().map(Vec::len),"frame":v["frame"],
              "start_tai":v.pointer("/samples/0/epochTai"),"gm_sha256":v.pointer("/gmSource/sha256"),"units":["km","km/s","rad","s"]})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
