//! State provenance for the command boundary. Hash physical inputs once per
//! reply, never in the sampling loop. No paths, object names or TLE text leave here.
use crate::modules::propagation::{HpopConfig, egm96, lunisolar};
use crate::*;
use stkcraft_compute_api::timeline::evidence;
use stkcraft_scenario::{StateIdentity, StateInputs, StateOrigin};

/// Only immutable built-in evidence can be cited at a command boundary.
/// A digest identifies the checked inputs, not a proof of a numerical result.
pub(crate) fn formula_reference(id: &'static str) -> Value {
    let row = evidence::formula_reference(id);
    stkcraft_trace::function_result("engine::formula_reference", || {
        json!({"input":{"id":row.as_ref().map(|_|id),"id_bytes":id.len()},
            "output":row.as_ref().map(|r|json!({"inputs_sha256":r.get("inputsSha256")})),"error":row.is_none()})
    });
    row.unwrap_or_else(|| json!({"id":id,"inputsSha256":null}))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GeodeticMethod {
    Stored,
    Inverse,
    Kinematic,
}

/// Describe a projection once per completed state or track. This distinguishes
/// a satellite from a surface site even when queried through a mounted sensor.
pub(crate) fn geodetic_evidence(context: &mut Value, method: GeodeticMethod) -> Result<(), EngineError> {
    let owner = context.get("originNaifId").and_then(Value::as_i64);
    let stored = method == GeodeticMethod::Stored;
    let (label, axis) = match method {
        GeodeticMethod::Stored => ("stored", "stored"),
        GeodeticMethod::Inverse => ("inverse", "zeroByConvention"),
        GeodeticMethod::Kinematic => ("kinematic", "null"),
    };
    let result = (|| {
        // A paired or mismatched state cannot justify a single projection.
        let Some([source]) = context.get("sources").and_then(Value::as_array).map(Vec::as_slice) else {
            return Err(EngineError::AnalysisWorker);
        };
        let expected_frame = if method == GeodeticMethod::Kinematic { "itrf" } else { "bodyfixed" };
        if context.get("frame").and_then(Value::as_str) != Some(expected_frame) || source.get("ownerNaifId").and_then(Value::as_i64) != owner {
            return Err(EngineError::AnalysisWorker);
        }
        let surface = match source.get("kind").and_then(Value::as_str) {
            Some("surface") => true,
            Some("tle" | "oem" | "elements") => false,
            _ => return Err(EngineError::AnalysisWorker),
        };
        let earth = owner == Some(i64::from(BodyId::Earth.naif_id()));
        if owner.is_none() || (!stored && !earth) || (stored && !surface) || (surface && method == GeodeticMethod::Inverse) {
            return Err(EngineError::AnalysisWorker);
        }
        let mut formulas = Vec::new();
        if !stored {
            if surface {
                formulas.push(formula_reference("frames.geodetic.wgs84"));
            }
            formulas.push(formula_reference("frames.geodetic.inverse"));
            if method == GeodeticMethod::Kinematic {
                formulas.push(formula_reference("frames.geodetic.motion"));
            }
            if formulas.iter().any(|r| !r["inputsSha256"].is_string()) {
                return Err(EngineError::AnalysisWorker);
            }
        }
        let datum = if earth {
            "WGS84"
        } else if source.pointer("/surfaceReference/model").and_then(Value::as_str) == Some("catalogSphere") {
            "catalog sphere"
        } else {
            "reference ellipsoid"
        };
        context["geodetic"] = json!({
            "method":label,"datum":datum,
            "input":if stored{"storedCoordinates"}else{"itrf"},"earthRotationRequired":!surface,
            "angleUnit":"deg","heightUnit":"km","height":"ellipsoidal","axisLongitude":axis,
            "algorithmStatus":if stored{"notApplicable"}else{"unproved"},"formulas":formulas
        });
        Ok(())
    })();
    stkcraft_trace::function_result("engine::geodetic_evidence", || {
        json!({"input":{"method":label,"owner_naif_id":owner,"object_id":context.pointer("/sources/0/objectId"),
                    "position_source_id":context.pointer("/sources/0/positionSourceId"),"frame":context.get("frame")},
            "output":result.as_ref().ok().and_then(|_|context.get("geodetic")),"error":result.as_ref().err().map(error_class)})
    });
    result
}

/// Describe the selected numerical path, not all formulas associated with a satellite.
/// The committed proof pack is immutable for the life of the process.
fn elliptic_kernel(inputs: &StateInputs) -> Option<Value> {
    use stkcraft_scenario::Propagator;
    let scope = match inputs {
        StateInputs::Elements { .. } => Some("classicalState"),
        StateInputs::Tle { propagator: Propagator::TwoBody, .. } => Some("twoBodyState"),
        StateInputs::Tle { propagator: Propagator::J2 | Propagator::J4, .. } => Some("secularPosition"),
        StateInputs::Tle { propagator: Propagator::Hpop, .. } => Some("initialStateOnly"),
        _ => None,
    };
    let value = scope.map(|usage| {
        let formulas = matches!(inputs, StateInputs::Elements { .. })
            .then_some("orbit.twobody.mean")
            .into_iter()
            .chain(crate::modules::ELLIPTIC_STATE_FORMULAS)
            .map(formula_reference)
            .collect::<Vec<_>>();
        json!({"scope":usage,"algorithmStatus":"unproved","formulas":formulas})
    });
    stkcraft_trace::function_result("engine::elliptic_kernel", || {
        json!({
            "input":{"scope":scope},"output":{"references":value.as_ref().and_then(|v|v["formulas"].as_array()).map(Vec::len)},
            "error":value.as_ref().and_then(|v|v["formulas"].as_array()).is_some_and(|rows|rows.iter().any(|r|r["inputsSha256"].is_null()))
        })
    });
    value
}

fn state_source(id: &StateIdentity) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        // A corrected gravity model must never alias a previous trajectory
        // with identical TLE bytes and integrator settings.
        let harmonic = match &id.inputs {
            StateInputs::Tle { propagator: Propagator::Hpop, hpop: Some(options), .. }
                if HpopConfig::EGM96_DEGREES.contains(&options.gravity_degree) =>
            {
                Some(options.gravity_degree)
            }
            _ => None,
        };
        let forces = match &id.inputs {
            StateInputs::Tle { propagator: Propagator::Hpop, hpop: Some(options), .. } if options.srp || options.third_body => Some(options),
            _ => None,
        };
        let drag = matches!(&id.inputs,StateInputs::Tle {propagator:Propagator::Hpop,hpop:Some(options),..} if options.drag)
            .then_some((HpopConfig::DRAG_FRAME_MODEL, crate::modules::atmosphere::LEGACY_ID));
        let gravity = harmonic.map(|_| (egm96::MODEL_ID, egm96::SUBSET_SHA256));
        let bytes = if forces.is_some() {
            serde_json::to_vec(&(&id.inputs, gravity, lunisolar::PINS, drag))
        } else if let Some(models) = drag {
            // The orientation and density profile both affect drag, even
            // when high-degree gravity already requires the same EOP.
            serde_json::to_vec(&(&id.inputs, gravity, models))
        } else if harmonic.is_some() {
            serde_json::to_vec(&(&id.inputs, egm96::MODEL_ID, egm96::SUBSET_SHA256))
        } else {
            serde_json::to_vec(&id.inputs)
        }
        .map_err(|_| invalid_params("cannot encode state source"))?;
        let mut value = match &id.inputs {
            StateInputs::Tle { line1, line2, propagator, .. } => {
                let mut hash = Sha256::new();
                for line in [line1, line2] {
                    hash.update(line.as_bytes());
                    hash.update(b"\n");
                }
                json!({"kind":"tle","model":propagator.as_str(),"contentSha256":format!("{:x}",hash.finalize())})
            }
            StateInputs::Elements { gm, .. } => json!({"kind":"elements","model":"twobody","gmSha256":gm.as_ref().map(|v| &v.0)}),
            StateInputs::Oem { sha256, missing_interpolation } => {
                json!({"kind":"oem","contentSha256":sha256,"missingInterpolation":missing_interpolation})
            }
            StateInputs::Surface { .. } => {
                let body = id.parent_body;
                let (a, b) = body.surface_axes_km();
                let earth = body == BodyId::Earth;
                let model = if earth {
                    "WGS84"
                } else if body.reference_ellipsoid_km().is_some() {
                    "referenceEllipsoid"
                } else {
                    "catalogSphere"
                };
                let formula = formula_reference(if earth { "frames.geodetic.wgs84" } else { "frames.geodetic.spheroid" });
                if !formula["inputsSha256"].is_string() {
                    return Err(EngineError::AnalysisWorker);
                }
                // This describes the stored coordinate system. A stored subpoint need not evaluate the forward formula.
                json!({"kind":"surface","model":"bodyfixed","surfaceReference":{
                    "model":model,"equatorialRadiusKm":a,"polarRadiusKm":b,"longitudePositive":"xToY",
                    "height":"normal","forwardFormula":formula,"algorithmStatus":"unproved"}})
            }
            StateInputs::Spk { .. } => return Err(invalid_params("SPK mission state unavailable")),
        };
        use stkcraft_scenario::Propagator;
        if matches!(&id.inputs, StateInputs::Tle { propagator: Propagator::Sgp4, .. }) {
            // The proof only concerns a denominator in INITL. The shared
            // two-body Kepler solver is not used by either SGP4 branch.
            let formula = formula_reference(crate::modules::SGP4_INITL_FORMULA);
            if !formula["inputsSha256"].is_string() {
                return Err(EngineError::AnalysisWorker);
            }
            value["sgp4Initialization"] = json!({"scope":"initl","gravity":"WGS72","formula":formula,"algorithmStatus":"unproved"});
        }
        if let Some(kernel) = elliptic_kernel(&id.inputs) {
            value["ellipticKernel"] = kernel;
        }
        // Bind only the configured term. Neither the truncated J4 correction
        // nor a higher-degree EGM96 field is covered by these references.
        let zonal = match &id.inputs {
            StateInputs::Tle { propagator: Propagator::J2, .. } => Some(("secularJ2", crate::modules::J2_SECULAR_FORMULA)),
            StateInputs::Tle { propagator: Propagator::J4, .. } => Some(("j2PartOfTruncatedJ4", crate::modules::J2_SECULAR_FORMULA)),
            StateInputs::Tle { propagator: Propagator::Hpop, hpop: Some(options), .. } if options.gravity_degree == 2 => {
                Some(("centralAndJ2", crate::modules::ZONAL_FORCE_FORMULA))
            }
            _ => None,
        };
        if let Some((scope, id)) = zonal {
            let formula = formula_reference(id);
            if !formula["inputsSha256"].is_string() {
                return Err(EngineError::AnalysisWorker);
            }
            value["zonalGravity"] = json!({"scope":scope,"formula":formula,"algorithmStatus":"unproved"});
        }
        if let Some(degree) = harmonic {
            value["harmonicGravity"] = json!({"id":egm96::MODEL_ID,"degree":degree,"order":degree,
                "subsetSha256":egm96::SUBSET_SHA256,"frame":"ITRF","algorithmStatus":"unproved"});
        }
        if let Some((model, _)) = drag {
            value["dragFrameModel"] = json!(model);
            value["dragDensityModel"] = crate::modules::atmosphere::legacy_profile();
        }
        if let Some(options) = forces {
            value["lunisolar"] = json!({"id":lunisolar::ID,"ephemeris":"de440s.bsp","spkSha256":lunisolar::SPK_SHA256,
                "lskSha256":lunisolar::LSK_SHA256,"gmSha256":lunisolar::GM_SHA256,"srp":options.srp,
                "thirdBody":options.third_body,"algorithmStatus":"unproved"});
        }
        if let Some(sample) = id.oem_sample {
            value["oemSample"] = json!(sample);
        }
        value["objectId"] = json!(id.object_id);
        value["positionSourceId"] = json!(id.position_source_id);
        value["ownerNaifId"] = json!(id.parent_body.naif_id());
        value["inputSha256"] = json!(format!("{:x}", Sha256::digest(bytes)));
        Ok(value)
    })();
    stkcraft_trace::function_result("engine::state_source", || {
        json!({
            "input":{"object_id":id.object_id,"position_source_id":id.position_source_id,"owner_naif_id":id.parent_body.naif_id()},
            "output":result.as_ref().ok().map(|v|json!({"kind":v.get("kind"),"input_sha256":v.get("inputSha256"),
                "surface_reference":v.get("surfaceReference"),"elliptic_scope":v.get("ellipticKernel").and_then(|k|k.get("scope")),
                "sgp4_initl":v.get("sgp4Initialization").is_some(),
                "harmonic":v.get("harmonicGravity"),"zonal_scope":v.get("zonalGravity").and_then(|k|k.get("scope")),"missing_interpolation":v.get("missingInterpolation"),"oem_sample":id.oem_sample})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

#[cfg(test)]
#[test]
fn subpoint_contract_refuses_unknown_formula_references() {
    let missing = formula_reference("missing");
    assert_eq!(missing.get("inputsSha256"), Some(&Value::Null));
    assert!(formula_reference("frames.geodetic.inverse").get("inputsSha256").is_some_and(Value::is_string));
}

/// Match state evaluation, including a sensor's third (tracked) source in
/// access geometry. Pointing does not participate in a plain position query.
fn daily_for_states(
    scene: &Scenario,
    axes: Frame,
    first: &StateIdentity,
    second: Option<&StateIdentity>,
    stop: Epoch,
) -> Result<Option<Value>, EngineError> {
    let mut required = false;
    let result: Result<Option<Value>, EngineError> = (|| {
        let Some((policy, table)) = scene.daily_eop() else { return Ok(None) };
        let mut daily = eop_json(scene);
        let half = stkcraft_frames::ROTATION_HALF_STEP;
        let mut lo = first.epoch_tai;
        let mut hi = stop;
        for id in std::iter::once(first).chain(second) {
            if id.parent_body != BodyId::Earth {
                continue;
            }
            let source = match id.inputs {
                StateInputs::Surface { .. } => Frame::Ecef,
                StateInputs::Tle { .. } => Frame::Teme,
                StateInputs::Elements { .. } | StateInputs::Oem { .. } => Frame::Icrf,
                StateInputs::Spk { .. } => return Err(invalid_params("SPK mission state unavailable")),
            };
            // An access sensor may follow a third orbit even when both
            // endpoint positions are stationary in Earth-fixed axes.
            let tracking = if second.is_some()
                && let Some(ObjectRef::Sensor(sensor)) = scene.object_by_id(id.object_id)
            {
                scene.bound_sensor_links(sensor)?.tracking
            } else {
                None
            };
            let stencil = source.requires_eop(axes) || matches!(tracking, Some(ObjectRef::Satellite(_)));
            // Even a TEME result can require EOP throughout the force arc.
            let position = if matches!(id.inputs, StateInputs::Tle { .. }) {
                let Some(ObjectRef::Satellite(sat)) = scene.object_by_id(id.position_source_id) else {
                    return Err(invalid_params("TLE position source unavailable"));
                };
                Some(ObjectRef::Satellite(sat))
            } else {
                None
            };
            for object in [position, tracking] {
                let Some(ObjectRef::Satellite(sat)) = object else { continue };
                let Some((Propagator::Hpop, Some(options))) = sat.orbit_source.resolved_tle_model() else { continue };
                if !options.drag && !HpopConfig::EGM96_DEGREES.contains(&options.gravity_degree) {
                    continue;
                }
                let tle = sat.orbit_source.tle().ok_or_else(|| invalid_params("HPOP TLE unavailable"))?;
                let epoch = stkcraft_astro::tle_epoch_tai(tle).map_err(|_| invalid_params("HPOP epoch unavailable"))?;
                if epoch != first.epoch_tai || epoch != stop {
                    let begin = epoch.min(first.epoch_tai);
                    let end = epoch.max(stop);
                    lo = lo.min(if options.drag { begin.checked_sub(half)? } else { begin });
                    hi = hi.max(if options.drag { end.checked_add(half)? } else { end });
                    required = true;
                }
            }
            if stencil {
                required = true;
                lo = lo.min(first.epoch_tai.checked_sub(half)?);
                hi = hi.max(stop.checked_add(half)?);
            }
        }
        daily["used"] = json!(required);
        if required {
            let table = table.ok_or_else(|| invalid_params("rebind the pinned daily EOP file with eop.load"))?;
            if stop < first.epoch_tai {
                return Err(invalid_params("reversed EOP interval"));
            }
            let (pm, ut) = table.prediction_flags(lo, hi).map_err(ScenarioError::from)?;
            if !policy.allow_predicted && (pm || ut) {
                return Err(invalid_params("state support spans predicted EOP values; explicit allowPredicted required"));
            }
            daily["supportStartTai"] = json!(lo);
            daily["supportStopTai"] = json!(hi);
            daily["polarPredicted"] = json!(pm);
            daily["ut1Predicted"] = json!(ut);
        }
        Ok(Some(daily))
    })();
    stkcraft_trace::function_result("engine::daily_for_states", || {
        let output = result.as_ref().ok().and_then(Option::as_ref);
        json!({"input":{"start_tai":first.epoch_tai.parts().ok(),"stop_tai":stop.parts().ok(),"frame":axes.as_str(),
            "object_id":first.object_id,"second_id":second.map(|id|id.object_id),"daily_sha256":scene.daily_eop().map(|(p,_)|&p.sha256)},
            "output":{"required":required,"support_start_tai":output.and_then(|v|v.get("supportStartTai")),
                "support_stop_tai":output.and_then(|v|v.get("supportStopTai")),"polar_predicted":output.and_then(|v|v.get("polarPredicted")),
                "ut1_predicted":output.and_then(|v|v.get("ut1Predicted"))},"error":result.as_ref().err().map(error_class)})
    });
    result
}

/// Context shared by a single sample, an orbit grid or the two access endpoints.
pub(crate) fn state_context(
    engine: &Engine,
    axes: Frame,
    first: &StateIdentity,
    second: Option<&StateIdentity>,
    stop: Epoch,
) -> Result<Value, EngineError> {
    let frame = if matches!(first.origin, StateOrigin::BodyFixed(_)) { "bodyfixed" } else { axes.as_str() };
    let result: Result<Value, EngineError> = (|| {
        let scenario = engine.require_scenario()?;
        let revision = engine.scene_revision().ok_or(EngineError::NoScenario)?;
        let owner = match first.origin {
            StateOrigin::Global(Origin::Geocentric) => BodyId::Earth,
            StateOrigin::BodyFixed(owner) => owner,
            _ => return Err(invalid_params("global origin unavailable")),
        };
        let mut sources = vec![state_source(first)?];
        if let Some(id) = second {
            if id.origin != first.origin || id.epoch_tai != first.epoch_tai {
                return Err(invalid_params("inconsistent access sample origins or epochs"));
            }
            sources.push(state_source(id)?);
        }
        first.epoch_tai.parts()?;
        stop.parts()?;
        let mut context = json!({"frame":frame,"origin":if owner==BodyId::Earth {"geocentric"} else {"parent"},
            "originNaifId":owner.naif_id(),"timeScale":"TAI","startTai":first.epoch_tai,"stopTai":stop,
            "eopSource":eop_source(scenario),"eopSha256":revision.eop_sha256(),
            "loadedKernelSetSha256":revision.kernel_set_sha256(),"sources":sources,"accuracy":"unverified"});
        if let Some(daily) = daily_for_states(scenario, axes, first, second, stop)? {
            context["dailyEop"] = daily;
        }
        Ok(context)
    })();
    stkcraft_trace::function_result("engine::state_context", || {
        json!({
            "input":{"frame":frame,"start_tai":first.epoch_tai.parts().ok(),"stop_tai":stop.parts().ok(),"object_id":first.object_id,"second_id":second.map(|i|i.object_id)},
            "output":result.as_ref().ok().map(|v|json!({"origin_naif_id":v.get("originNaifId"),"eop_source":v.get("eopSource")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Return the same axes used in the sensor aperture test. Keep the two
/// resolved sample identities so an interpolated tracking target carries its
/// actual segment and interpolation evidence without another propagation.
pub(crate) fn cmd_sensor_pointing(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    use std::cell::OnceCell;
    let mut id = None;
    let result: Result<Value, EngineError> = (|| {
        let name = string_param(params, "name")?;
        let minutes = f64_param(params, "minutes", engine.minutes)?;
        if !minutes.is_finite() {
            return Err(invalid_params("minutes: expected a finite number"));
        }
        let scene = engine.require_scenario()?;
        let object = scene.object(name);
        id = object.map(ObjectRef::id);
        let Some(ObjectRef::Sensor(sensor)) = object else {
            return Err(invalid_params("name: expected a sensor"));
        };
        let mission = engine.mission_snapshot();
        let first = OnceCell::new();
        let second = OnceCell::new();
        let axes = stkcraft_access::sensor_pointing_with_resolver(scene, name, minutes, &|n, frame, t| {
            let state = mission.mission_state(n, frame, t)?;
            let sample = if n == name { &first } else { &second };
            sample.get_or_init(|| state.identity.clone());
            Ok(state)
        })?;
        let source = first.get().ok_or_else(|| invalid_params("missing sensor state"))?;
        if second.get().map(|s| s.object_id) != sensor.target_id() {
            return Err(invalid_params("inconsistent tracking source"));
        }
        let mut context = state_context(engine, Frame::Ecef, source, second.get(), source.epoch_tai)?;
        context["pointing"] = endpoint_geometry(scene, name, minutes)?;
        let vector = |v: stkcraft_math::Vec3| [v.x, v.y, v.z];
        Ok(json!({"name":name,"objectId":source.object_id,"minutes":minutes,"epochTai":source.epoch_tai,
            "frame":"ecef","unit":"1","axesModel":context.pointer("/pointing/axesModel"),
            "boresight":vector(axes.boresight),"width":axes.transverse.map(|p|vector(p.0)),"height":axes.transverse.map(|p|vector(p.1)),
            "rollDefined":axes.transverse.is_some(),"stateContext":context}))
    })();
    stkcraft_trace::function_result("engine::cmd_sensor_pointing", || {
        json!({
            "input":{"object_id":id,"minutes":params.get("minutes").and_then(Value::as_f64).unwrap_or(engine.minutes),"time_scale":"TAI","frame":"ecef"},
            "output":result.as_ref().ok().map(|v|json!({"boresight_unit":v.get("boresight"),"roll_defined":v.get("rollDefined"),
                "position_source_id":v.pointer("/stateContext/sources/0/positionSourceId"),"tracking_id":v.pointer("/stateContext/sources/1/objectId")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Keep geometry separate from position identity. A tracking sensor may need
/// a third state even when its mount and the other endpoint are unchanged.
fn endpoint_geometry(scene: &Scenario, name: &str, minutes: f64) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let mut geometry = json!({});
        let object = scene.object(name).ok_or_else(|| invalid_params("missing access endpoint"))?;
        let terminal = if let ObjectRef::Sensor(sensor) = object {
            let links = scene.bound_sensor_links(sensor)?;
            geometry["fov"] = fov_json(&sensor.fov);
            geometry["axesModel"] = json!(sensor.boresight.axes_model());
            geometry["boresight"] = if let Some(target) = links.tracking {
                json!({"mode":"tracking","trackingSource":state_source(&scene.state_identity(target.name(),minutes)?)?})
            } else {
                boresight_json(&sensor.boresight)
            };
            links.parent
        } else {
            object
        };
        geometry["elevationMaskDeg"] = match terminal {
            ObjectRef::Facility(f) => json!(f.elevation_mask_deg),
            ObjectRef::Target(t) => json!(t.elevation_mask_deg),
            _ => Value::Null,
        };
        Ok(geometry)
    })();
    stkcraft_trace::function_result("engine::endpoint_geometry", || {
        json!({
            "input":{"object_id":scene.object(name).map(|o|o.id()),"minutes":minutes,"time_scale":"TAI","frame":"ecef"},
            "output":result.as_ref().ok().map(|v|json!({"mask_deg":v.get("elevationMaskDeg"),"sensor":v.get("fov").is_some(),"axes_model":v.get("axesModel"),"tracking_id":v.pointer("/boresight/trackingSource/objectId")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// The invisible side may fail several conditions at once. Indices preserve
/// the original constraint order even for repeated constraints.
/// DEBUG records the TAI bracket, its width, cause and failure counts only.
fn event_boundary(edge: EventBoundary, is_start: bool, time: stkcraft_access::BoundaryTiming) -> Value {
    let cause = match (edge.rejected, is_start) {
        (None, true) => "analysisStart",
        (None, false) => "analysisStop",
        (Some(r), _) if r.scheduled => "timeInterval",
        (Some(_), _) => "constraints",
    };
    let failed = edge.rejected.unwrap_or_default();
    let conditions: Vec<_> = [
        (failed.degenerate, "degenerate"),
        (failed.from_mask, "fromMask"),
        (failed.to_mask, "toMask"),
        (failed.from_fov, "fromFov"),
        (failed.to_fov, "toFov"),
    ]
    .into_iter()
    .filter_map(|(rejected, label)| rejected.then_some(label))
    .collect();
    let indices: Vec<_> = (0..u64::BITS).filter(|i| failed.explicit & (1u64 << i) != 0).collect();
    let width_s = (edge.upper_minutes - edge.lower_minutes) * 60.0;
    stkcraft_trace::function_result("engine::event_boundary", || {
        json!({
            "input":{"start":is_start,"lower_minutes":edge.lower_minutes,"upper_minutes":edge.upper_minutes,"time_scale":"TAI","frame":"ecef"},
            "output":{"cause":cause,"width_s":width_s,"width_ns":time.width_ns.to_string(),"radius_ns":time.radius_ns.map(|v|v.to_string()),"failed_conditions":conditions.len(),"failed_constraints":indices.len()}
        })
    });
    json!({"cause":cause,"lowerMinutes":edge.lower_minutes,"upperMinutes":edge.upper_minutes,"widthSeconds":width_s,
        "failedConditions":conditions,"constraintIndices":indices,
        "tai":{"lower":time.lower,"estimate":time.estimate,"upper":time.upper,"widthNs":time.width_ns.to_string(),"radiusNs":time.radius_ns.map(|v|v.to_string())}})
}

/// Match proven inputs only to the geometry that actually ran. The local
/// rate formula also evaluates local AER and the range derivative internally.
pub(crate) fn geometry_references(active: &[(&'static str, bool)]) -> Result<Value, EngineError> {
    let rows: Vec<_> = active.iter().filter(|(_, used)| *used).map(|(id, _)| formula_reference(id)).collect();
    let missing = rows.iter().any(|r| !r["inputsSha256"].is_string());
    stkcraft_trace::function_result(
        "engine::geometry_references",
        || json!({"input":{"candidates":active.len()},"output":{"formulas":rows},"error":missing.then_some("missing_proof_inputs")}),
    );
    if missing {
        return Err(EngineError::AnalysisWorker);
    }
    Ok(Value::Array(rows))
}

/// External windows have no solve evidence. Never promote a supplied
/// interval to a computed one by attaching the current registry.
pub(crate) fn geometry_comments(context: &Value) -> String {
    let mut text = String::new();
    for phase in ["access", "aer"] {
        let Some(rows) = context.get(phase).and_then(|v| v.pointer("/geometry/formulas")).and_then(Value::as_array) else { continue };
        if context.get(phase).and_then(|x| x.pointer("/geometry/coneModel")).is_some_and(|v| *v == stkcraft_modules::cone_contract()) {
            text.push_str(&format!(
                "# coneModel={} packageSha256={} phase={phase}\n",
                stkcraft_modules::CONE_MODEL,
                stkcraft_modules::releases::GEOMETRY_SHA256
            ));
        }
        if context.get(phase).and_then(|x| x.pointer("/geometry/localHorizontal")).is_some_and(|v| *v == stkcraft_modules::horizontal::contract()) {
            text.push_str(&format!(
                "# localHorizontal={} packageSha256={} phase={phase}\n",
                stkcraft_modules::horizontal::MODEL,
                stkcraft_modules::releases::GEOMETRY_SHA256
            ));
        }
        for row in rows {
            if let (Some(id), Some(sha)) = (row["id"].as_str(), row["inputsSha256"].as_str()) {
                text.push_str(&format!("# formula={id} inputsSha256={sha} phase={phase} algorithmStatus=unproved\n"));
            }
        }
    }
    let timing = context.pointer("/access/timing");
    if let (Some(timing), Some(events)) = (timing, context.pointer("/access/events").and_then(Value::as_array)) {
        text.push_str(&format!(
            "# {BRACKET_MODEL} timeScale=TAI unit=ns scope=conditionalOnCrossingInBracket clip=analysisLimit crossings={} clips={}\n",
            timing["crossings"], timing["clips"]
        ));
        for row in timing.get("formulas").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(id), Some(sha)) = (row["id"].as_str(), row["inputsSha256"].as_str()) {
                text.push_str(&format!("# formula={id} inputsSha256={sha} phase=timing algorithmStatus=unproved\n"));
            }
        }
        for (i, event) in events.iter().enumerate() {
            let value = |path: &str| event.pointer(path).and_then(Value::as_str).unwrap_or("clip");
            text.push_str(&format!(
                "# window={} startWidthNs={} startRadiusNs={} stopWidthNs={} stopRadiusNs={} estimateNs={} minNs={} maxNs={}\n",
                i + 1,
                value("/start/tai/widthNs"),
                value("/start/tai/radiusNs"),
                value("/stop/tai/widthNs"),
                value("/stop/tai/radiusNs"),
                value("/duration/estimateNs"),
                value("/duration/minNs"),
                value("/duration/maxNs")
            ));
        }
    }
    stkcraft_trace::function_result("engine::geometry_comments", || {
        json!({"input":{"access":context.get("access").is_some(),"aer":context.get("aer").is_some()},
            "output":{"bytes":text.len(),"cone_model":context.pointer("/access/geometry/coneModel/id").is_some(),"formulas":text.lines().filter(|line|line.starts_with("# formula=")).count(),"timing":timing.is_some()}})
    });
    text
}

pub(crate) use stkcraft_compute_api::timeline::{BRACKET_MODEL, access_digest};

pub(crate) fn access_context(engine: &Engine, request: &AccessRequest, solution: &AccessSolution, mut context: Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        // Never index a scalar as a map or build a proof from a missing preflight.
        if !context.is_object() {
            return Err(invalid_params("missing access state context"));
        }
        // A mismatched list could assign an event to the wrong reported window.
        if solution.events.len() != solution.windows.len() {
            return Err(invalid_params("access events do not match the window count"));
        }
        // The midpoint and bracket must describe the same event. A clip
        // has no invisible-side witness and can occur only at its domain edge.
        for (pair, window) in solution.events.iter().zip(&solution.windows) {
            for (edge, time, limit) in
                [(pair.start, window.start_minutes, request.start_minutes), (pair.stop, window.stop_minutes, request.stop_minutes)]
            {
                let (lo, hi) = (edge.lower_minutes, edge.upper_minutes);
                let valid = match edge.rejected {
                    None => lo == limit && hi == limit,
                    Some(reasons) if reasons.scheduled => lo == hi && reasons.explicit != 0,
                    Some(reasons) => lo < hi && reasons != Default::default() && (hi - lo) * 60. <= request.tolerance_s,
                };
                if !valid || lo < request.start_minutes || hi > request.stop_minutes || lo.midpoint(hi) != time {
                    return Err(invalid_params("access boundary is inconsistent with its window or tolerance"));
                }
            }
        }
        let scene = engine.require_scenario()?;
        let start = request.start_minutes;
        let from = endpoint_geometry(scene, &request.from, start)?;
        let axes_model = from.get("axesModel").and_then(Value::as_str).unwrap_or(stkcraft_frames::SENSOR_AXES_MODEL);
        let constraints: Vec<_> = request
            .constraints
            .iter()
            .map(|c| match c {
                AccessConstraint::Temporal(filter) => json!(filter),
                AccessConstraint::Lighting(filter) => json!(filter),
                AccessConstraint::Angle(filter) => json!(filter),
                AccessConstraint::LineOfSight => json!("los"),
                AccessConstraint::Tracking => json!("tracking"),
                AccessConstraint::SensorFov => json!("sensorFov"),
                AccessConstraint::MinElevationDeg(min) => json!({"type":"minElevation","minElevationDeg":min}),
                AccessConstraint::RangeRateKmS { min, max } => stkcraft_scenario::timeline::range_rate_filter(*min, *max),
                AccessConstraint::RangeKm { min, max } => json!({"type":"range","minKm":min,"maxKm":max}),
                AccessConstraint::ConeHalfAngleDeg(half) => json!({"type":"cone","halfAngleDeg":half}),
                AccessConstraint::RectangularFov { half_width_deg, half_height_deg } => {
                    json!({"type":"rect","halfWidthDeg":half_width_deg,"halfHeightDeg":half_height_deg,"axesModel":axes_model})
                }
            })
            .collect();
        let (mode, algorithm) = solution.mode.identity();
        let g = solution.geometry;
        let mut geometry = serde_json::to_value(g).map_err(|_| EngineError::AnalysisWorker)?;
        geometry["scope"] = json!("probeGeometry");
        if request.constraints.iter().any(|c| matches!(c, AccessConstraint::Angle(_))) {
            geometry["angles"] = stkcraft_modules::access::angle_contract();
        }
        if let Some(source) = stkcraft_access::lighting_source(request)? {
            geometry["lighting"] = stkcraft_modules::access::lighting_contract(source);
        }
        geometry["algorithmStatus"] = json!("unproved");
        geometry["formulas"] = evidence::probe_formulas(&geometry).ok_or(EngineError::AnalysisWorker)?;
        if g.local_elevations > 0 || g.sun_ground_elevation_tests > 0 {
            geometry["localHorizontal"] = stkcraft_modules::horizontal::contract();
        }
        if g.conic > 0 {
            geometry["coneModel"] = stkcraft_modules::cone_contract();
        }
        if g.line_of_sight > 0 {
            geometry["lineOfSight"] = stkcraft_modules::access::line_of_sight_contract();
        }
        context["access"] = json!({
            "geometry":geometry,
            "constraints":constraints,"stepSeconds":request.step_s,"toleranceSeconds":request.tolerance_s,
            "from":from,"to":endpoint_geometry(scene,&request.to,start)?,
            "search":{"mode":mode,"algorithm":algorithm,"completeness":"unverified","toleranceScope":"detectedBrackets","evaluationLimit":stkcraft_access::MAX_SAMPLES,
                "maxProbeGapSeconds":solution.max_probe_gap_s,"evaluations":solution.evaluations,
                "refinements":solution.refinements,"subdivisions":solution.subdivisions}
        });
        if let Some(temporal) = request.temporal_plan()?.metadata() {
            context["access"]["temporal"] = temporal;
        }
        if request.constraints.iter().any(|c| matches!(c, AccessConstraint::RangeRateKmS { .. })) {
            context["access"]["rangeRatePositive"] = json!("receding");
        }
        // Fixed mode uses no slope-driven subdivision.
        if solution.mode == SearchMode::Adaptive {
            context["access"]["search"]["elevationSubdivisions"] = json!(solution.elevation_subdivisions);
        }
        // Catch drift at the producer before clients receive an unusable digest.
        evidence::checked_probe_usage(&context, (request.start_minutes, request.stop_minutes)).ok_or(EngineError::AnalysisWorker)?;
        let mut events = Vec::with_capacity(solution.events.len());
        let mut crossings = 0usize;
        let mut maximum: Option<u128> = None;
        for event in &solution.events {
            let time = event.timing(scene)?;
            for t in [time.start, time.stop] {
                if t.width_ns as f64 / 1e9 > request.tolerance_s {
                    return Err(invalid_params("access boundary exceeds tolerance on the TAI grid"));
                }
                if let Some(radius) = t.radius_ns {
                    crossings += 1;
                    maximum = Some(maximum.unwrap_or_default().max(radius));
                }
            }
            events.push(json!({"start":event_boundary(event.start,true,time.start),"stop":event_boundary(event.stop,false,time.stop),
                "duration":{"estimateNs":time.estimate_ns.to_string(),"minNs":time.minimum_ns.to_string(),"maxNs":time.maximum_ns.to_string()}}));
        }
        context["access"]["timing"] = evidence::timing_metadata(events.len(), crossings, maximum).ok_or(EngineError::AnalysisWorker)?;
        context["access"]["events"] = Value::Array(events);
        let digest = access_digest(&context).ok_or(EngineError::AnalysisWorker)?;
        context["access"]["contextSha256"] = json!(digest);
        Ok(context)
    })();
    stkcraft_trace::function_result("engine::access_context", || {
        json!({
            "input":{"start_minutes":request.start_minutes,"stop_minutes":request.stop_minutes,"time_scale":"TAI","frame":"ecef",
                "constraints":request.constraints.len(),"from_axes_model":result.as_ref().ok().and_then(|v|v.pointer("/access/from/axesModel")),"events":solution.events.len(),"windows":solution.windows.len()},
            "output":result.as_ref().ok().map(|v|json!({"from_id":v.pointer("/sources/0/objectId"),"to_id":v.pointer("/sources/1/objectId"),
                "cone_model":v.pointer("/access/geometry/coneModel/id"),"direction_model":v.pointer("/access/geometry/localHorizontal/id"),"mode":v.pointer("/access/search/mode"),"algorithm":v.pointer("/access/search/algorithm"),"crossings":v.pointer("/access/timing/crossings"),"max_radius_ns":v.pointer("/access/timing/maxRadiusNs"),"formulas":v.pointer("/access/geometry/formulas").and_then(Value::as_array).map(Vec::len),"elevation_subdivisions":solution.elevation_subdivisions,"max_probe_gap_s":solution.max_probe_gap_s,"evaluations":solution.evaluations})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn report_context(
    engine: &Engine,
    computed: Option<Value>,
    request: &ReportRequest,
    rows: usize,
    orbit: Option<&stkcraft_report::orbit::Table>,
) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let scene = engine.require_scenario()?;
        match request.kind {
            ReportKind::Object => Ok(Value::Null),
            ReportKind::Access => Ok(computed.unwrap_or_else(|| json!({"kind":"suppliedWindows","provenance":"unverified"}))),
            ReportKind::Orbit => {
                let table = orbit.ok_or_else(|| invalid_params("orbit samples required"))?;
                let samples = table.rows();
                if samples.len() != rows
                    || samples.first().map(|s| s.minutes) != Some(request.from_minutes)
                    || samples.last().map(|s| s.minutes) != Some(request.to_minutes)
                {
                    return Err(invalid_params("orbit report sample mismatch"));
                }
                let first = scene.state_identity(&request.target, request.from_minutes)?;
                let mut context = state_context(engine, Frame::Icrf, &first, None, scene.time_at(request.to_minutes)?)?;
                let epochs = samples
                    .iter()
                    .map(|s| {
                        let tai = scene.time_at(s.minutes)?;
                        tai.parts()?;
                        Ok(tai)
                    })
                    .collect::<Result<Vec<_>, EngineError>>()?;
                context["sampleTai"] = json!(epochs);
                context["orbit"] = json!({"algorithm":"orbit-icrf-v1","epochTai":scene.epoch.parts()?,
                    "fromMinutes":request.from_minutes,"toMinutes":request.to_minutes,
                    "grid":if table.step_s.is_some(){"start-plus-exact-end"}else{"equal-intervals"},
                    "sampleSeconds":table.step_s,"positionUnit":"km","velocityUnit":"km/s","timeUnit":"min"});
                // Hash the snapshot identity and the exact grid before adding the digest itself.
                let canonical = serde_json::to_vec(&context).map_err(|_| EngineError::AnalysisWorker)?;
                context["orbit"]["contextSha256"] = json!(format!("{:x}", Sha256::digest(canonical)));
                Ok(context)
            }
        }
    })();
    stkcraft_trace::function_result("engine::report_context", || {
        json!({
            "input":{"kind":report_kind_name(request.kind),"from_minutes":request.from_minutes,"to_minutes":request.to_minutes,"time_scale":"TAI","rows":rows},
            "output":result.as_ref().ok().map(|v|json!({"frame":v.get("frame"),"samples":v.get("sampleTai").and_then(Value::as_array).map(Vec::len),
                "mode":v.pointer("/access/search/mode"),"orbit_sha256":v.pointer("/orbit/contextSha256"),"provenance":v.get("provenance")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
