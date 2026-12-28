//! Authorized read-only SpaceEnv samples. The private host owns registration,
//! transport, consent and request IDs. No tool call is made by discovery,
//! opening a project, or running an ordinary simulation.

use crate::{Engine, SceneRevision};
use serde_json::{Value, json};
pub use stkcraft_modules::environment::{Dataset, EvaluatedFieldPoint, FieldEcho, ModelOutput, Product, RegisteredRequest, Selection, SpectrumKind};
use stkcraft_modules::environment::{Input, VERSION};
use stkcraft_scenario::{BodyId, StateIdentity, StateInputs};
use stkcraft_time::Epoch;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "unit_tests/environment.rs"]
mod tests;

/// Consume one grant. Bind to the reviewed tool and service session, enforce
/// revocation, size/time limits and the JSON-RPC id, return only the bounded
/// MCP CallToolResult. Never send the review itself. A replay host must match
/// the original request before returning the corresponding stored result.
pub trait SpaceEnvPermit<R = stkcraft_modules::atmosphere::DensityRequest> {
    fn call(self, request: &R) -> Option<Value>;
}

#[derive(Clone, Copy)]
pub enum Sample<'a> {
    /// The position and UTC label are resolved from this exact state.
    Magnetic { target: &'a StateIdentity, minutes: f64 },
    /// A historical statistical spectrum is a separate analysis. No epoch,
    /// object, geometric radius or modern magnetic field defines L or B/B0.
    Spectrum { source_sha256: [u8; 32], native_l: f64, native_b_over_b0: f64, energies_mev: &'a [f64], kind: SpectrumKind },
}

/// Only available locally. The magnetic evidence includes source, EOP policy,
/// prediction flags and exact TAI from the same source as object.subpoint.
#[derive(Debug, PartialEq)]
pub enum Evidence {
    Magnetic { object_id: u32, epoch_tai: Epoch, state_context: Value },
    Historical { source_sha256: [u8; 32] },
}

pub struct Review<'a> {
    pub revision: &'a SceneRevision,
    pub evidence: &'a Evidence,
    pub request: &'a RegisteredRequest,
}

/// Keep model inputs together with the validated quantity, provider and
/// registration. Keep local evidence out of outbound tool arguments.
#[derive(Debug, PartialEq)]
pub struct EnvironmentRun {
    pub evidence: Evidence,
    pub request: RegisteredRequest,
    pub result: ModelOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EnvironmentError {
    #[error("scene or object source changed")]
    Stale,
    #[error("Earth position, orientation or model time unavailable")]
    State,
    #[error("missing historical coordinate provenance")]
    Source,
    #[error("incompatible dataset or inputs outside the model domain")]
    Domain,
    #[error("environment disclosure denied")]
    Denied,
    #[error("environment service unavailable or invalid reply")]
    Unavailable,
}

impl Engine {
    /// Authorize one exact call. The host checks the active account, project,
    /// revision, dataset, intended service and argument scope. A local grant
    /// is consumed once. The library cannot authenticate a host on its own.
    pub fn sample_spaceenv<P: SpaceEnvPermit<RegisteredRequest>>(
        &self,
        revision: &SceneRevision,
        dataset: &Dataset,
        sample: Sample<'_>,
        authorize: impl FnOnce(Review<'_>) -> Option<P>,
    ) -> Result<EnvironmentRun, EnvironmentError> {
        use EnvironmentError as Error;
        let result = (|| {
            let scene = self.scenario.as_ref().ok_or(Error::Stale)?;
            if self.scene_revision().as_ref() != Some(revision) {
                return Err(Error::Stale);
            }
            let (input, evidence) = match sample {
                Sample::Magnetic { target, minutes } => {
                    let object_id = target.object_id;
                    let name = scene.object_by_id(object_id).ok_or(Error::Stale)?.name();
                    let actual = scene.state_identity(name, minutes).map_err(|_| Error::State)?;
                    actual.check(target).map_err(|_| Error::Stale)?;
                    let epoch_tai = actual.epoch_tai;
                    // No implicit zero EOP when transforming orbital inputs.
                    if actual.parent_body != BodyId::Earth
                        || epoch_tai < scene.start
                        || epoch_tai > scene.stop
                        || (revision.eop.is_none() && !matches!(actual.inputs, StateInputs::Surface { .. }))
                    {
                        return Err(Error::State);
                    }
                    let decimal_year = epoch_tai.model_utc().map_err(|_| Error::State)?.decimal_year.ok_or(Error::State)?;
                    let point = self.geodetic_point(name, minutes).map_err(|_| Error::State)?;
                    if point.identity.epoch_tai != epoch_tai || point.identity.object_id != object_id {
                        return Err(Error::Stale);
                    }
                    if !point.longitude_defined {
                        return Err(Error::State);
                    }
                    (
                        Input::Field { decimal_year, latitude_deg: point.lat_deg, longitude_deg: point.lon_deg, height_km: point.alt_km },
                        Evidence::Magnetic { object_id, epoch_tai, state_context: point.context },
                    )
                }
                Sample::Spectrum { source_sha256, native_l, native_b_over_b0, energies_mev, kind } => {
                    if source_sha256 == [0; 32] {
                        return Err(Error::Source);
                    }
                    (Input::Spectrum { native_l, native_b_over_b0, energies_mev, kind }, Evidence::Historical { source_sha256 })
                }
            };
            let request = dataset.request(input).ok_or(Error::Domain)?;
            let permit = authorize(Review { revision, evidence: &evidence, request: &request }).ok_or(Error::Denied)?;
            let reply = permit.call(&request).ok_or(Error::Unavailable)?;
            let result = request.model_output(&reply).ok_or(Error::Unavailable)?;
            Ok(EnvironmentRun { evidence, request, result })
        })();
        stkcraft_trace::function_result("engine::Engine::sample_spaceenv", || {
            json!({
                "input":{"tool":dataset.product().tool(),"version":VERSION,"provider_sha256":dataset.provider_sha256(),
                    "data_sha256":dataset.registration().get("sha256"),"sample":match sample{
                        Sample::Magnetic{target,minutes}=>json!({"minutes_tai":minutes,"epoch_tai":target.epoch_tai.parts().ok(),"frame":"WGS84"}),
                        Sample::Spectrum{energies_mev,kind,..}=>json!({"energy_count_mev":energies_mev.len(),"differential":kind==SpectrumKind::Differential})
                    }},
                "output":result.as_ref().ok().map(|run|match &run.result{
                    ModelOutput::InternalField{total_t,..}=>json!({"frame":"geodetic NED","total_t":total_t}),
                    ModelOutput::Spectrum{points,..}=>json!({"count":points.len(),"missing":points.iter().filter(|p|p.flux.is_none()).count()})
                }),"error":result.as_ref().err().map(ToString::to_string)
            })
        });
        result
    }
}
