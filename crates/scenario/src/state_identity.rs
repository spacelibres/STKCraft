//! A resolver must identify what it actually sampled. Names, display settings and
//! object order are deliberately excluded. Numerical fields are compared directly
//! on the sampling path. The engine hashes them only at the output boundary.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateOrigin {
    Global(Origin),
    BodyFixed(BodyId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct StateIdentity {
    scene: ScenarioIdentity,
    state_sources: Option<ScenarioIdentity>,
    pub object_id: u32,
    pub position_source_id: u32,
    pub parent_body: BodyId,
    pub epoch_tai: Epoch,
    pub origin: StateOrigin,
    pub inputs: StateInputs,
    /// Resolver output for this evaluation. The request only knows its physical
    /// inputs, so this evidence does not participate in check() or inputSha256.
    pub oem_sample: Option<OemSample>,
    eop: Option<Eop>,
    daily: Option<(DailyEop, bool)>,
}

/// Only physical source inputs. No object names, paths, colors or view parameters.
/// The engine exports a digest of this value, never the serialized inputs.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StateInputs {
    Tle {
        line1: String,
        line2: String,
        // Public Rust callers can change parsed fields independently of the text.
        year: i32,
        values: [f64; 8],
        propagator: Propagator,
        hpop: Option<HpopOptions>,
    },
    Elements {
        elements: OrbitElements,
        gm: Option<(String, String, DynamicalConvention)>,
    },
    Oem {
        sha256: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        missing_interpolation: Option<OemPolicy>,
    },
    Spk {
        target: i32,
    },
    Surface {
        lat_deg: f64,
        lon_deg: f64,
        height_km: f64,
    },
}

impl Scenario {
    /// Refresh the resolver generation after a source becomes available or
    /// unavailable. A changed SPK may change a host even with identical OEM bytes.
    pub fn invalidate_state_sources(&mut self) {
        self.state_sources = Some(ScenarioIdentity(Arc::new(())));
        stkcraft_trace::function_result("scenario::Scenario::invalidate_state_sources", || {
            stkcraft_trace::json!({
                "input":{"satellites":self.satellites.len()},"output":{"invalidated":true}
            })
        });
    }

    /// Geocentric position source at a signed TAI minute offset. No file reads here.
    /// This identifies a query, without asserting availability of external data.
    pub fn state_identity(&self, name: &str, minutes: f64) -> Result<StateIdentity, ScenarioError> {
        let result: Result<StateIdentity, ScenarioError> = (|| {
            let epoch_tai = self.time_at(minutes)?;
            epoch_tai.parts()?;
            let object = self.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.into()))?;
            let source = match object {
                ObjectRef::Sensor(sensor) => self.bound_sensor_links(sensor)?.parent,
                terminal => terminal,
            };
            let inputs = match source {
                ObjectRef::Facility(f) => StateInputs::Surface { lat_deg: f.lat_deg, lon_deg: f.lon_deg, height_km: f.height_km },
                ObjectRef::Target(t) => StateInputs::Surface { lat_deg: t.lat_deg, lon_deg: t.lon_deg, height_km: t.height_km },
                ObjectRef::Sensor(_) => return Err(ScenarioError::InvalidParent(name.into())),
                ObjectRef::Constellation(_) | ObjectRef::Chain(_) => return Err(ScenarioError::NoState(name.into())),
                ObjectRef::Satellite(sat) => match &sat.orbit_source {
                    OrbitSource::Tle { tle, propagator, .. } => {
                        if tle.line1.len() > MAX_TLE_LINE_BYTES || tle.line2.len() > MAX_TLE_LINE_BYTES {
                            return Err(ScenarioError::InvalidValue("TLE line too long".into()));
                        }
                        StateInputs::Tle {
                            line1: tle.line1.clone(),
                            line2: tle.line2.clone(),
                            year: tle.epoch_year,
                            values: [
                                tle.epoch_day,
                                tle.inclination_deg,
                                tle.raan_deg,
                                tle.eccentricity,
                                tle.arg_perigee_deg,
                                tle.mean_anomaly_deg,
                                tle.mean_motion_rev_day,
                                tle.bstar,
                            ],
                            propagator: *propagator,
                            hpop: sat.orbit_source.resolved_tle_model().and_then(|(_, options)| options),
                        }
                    }
                    OrbitSource::Elements(elements) => {
                        let binding = self.gm_bindings.iter().find(|b| b.naif_id == sat.body.naif_id());
                        if let Some(b) = binding {
                            b.validate()?;
                        }
                        StateInputs::Elements {
                            elements: *elements,
                            gm: binding.map(|b| (b.sha256.clone(), b.gm_bits.clone(), b.dynamical_convention)),
                        }
                    }
                    OrbitSource::Oem(oem) => {
                        if oem.sha256.len() != 64 || !oem.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                            return Err(ScenarioError::InvalidValue("invalid OEM source digest".into()));
                        }
                        StateInputs::Oem { sha256: oem.sha256.clone(), missing_interpolation: oem.missing_interpolation }
                    }
                    OrbitSource::Spk(target) => StateInputs::Spk { target: *target },
                },
            };
            Ok(StateIdentity {
                scene: self.identity(),
                state_sources: self.state_sources.clone(),
                object_id: object.id(),
                position_source_id: source.id(),
                parent_body: self.object_parent_body(source)?,
                epoch_tai,
                origin: StateOrigin::Global(Origin::Geocentric),
                inputs,
                oem_sample: None,
                eop: self.eop.clone(),
                daily: self.daily.clone().map(|d| (d, self.daily_table.is_some())),
            })
        })();
        stkcraft_trace::function_result("scenario::Scenario::state_identity", || {
            stkcraft_trace::json!({
                "input":{"name_bytes":name.len(),"minutes":minutes,"time_scale":"TAI","eop_provided":self.eop.is_some()||self.daily.is_some()},
                "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"object_id":s.object_id,
                  "position_source_id":s.position_source_id,"epoch_tai":s.epoch_tai.parts().ok(),"origin":"geocentric"})),
                "error":result.is_err()
            })
        });
        result
    }
}

impl StateIdentity {
    pub fn check(&self, expected: &Self) -> Result<(), ScenarioError> {
        let mismatch = if self.scene != expected.scene {
            Some("scenario")
        } else if self.object_id != expected.object_id || self.position_source_id != expected.position_source_id {
            Some("object")
        } else if self.parent_body != expected.parent_body {
            Some("host")
        } else if self.epoch_tai != expected.epoch_tai {
            Some("epoch")
        } else if self.origin != expected.origin {
            Some("origin")
        } else if self.inputs != expected.inputs
            || self.eop != expected.eop
            || self.daily != expected.daily
            || self.state_sources != expected.state_sources
        {
            Some("source")
        } else {
            None
        };
        stkcraft_trace::function_result("scenario::StateIdentity::check", || {
            stkcraft_trace::json!({
                "input":{"object_id":self.object_id,"expected_object_id":expected.object_id,
                    "position_source_id":self.position_source_id,"epoch_tai":self.epoch_tai.parts().ok(),
                    "expected_epoch_tai":expected.epoch_tai.parts().ok()},
                "output":{"matched":mismatch.is_none()},"error_class":mismatch
            })
        });
        match mismatch {
            Some(field) => Err(ScenarioError::InvalidValue(format!("state resolver returned the wrong {field}"))),
            None => Ok(()),
        }
    }
}
