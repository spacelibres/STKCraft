//! Private host boundary for a single spacesafety handoff. No wire format, listener,
//! network client, session policy or collision model is part of the public engine.
//! A trusted host already holding project read access must authorize disclosure
//! separately. Neither discovery nor ordinary command access invokes this boundary.

use crate::{Engine, Frame, SceneRevision};
use serde_json::json;
use stkcraft_formats::ccsds::{MAX_VALUE, checked_covariance_entries};
use stkcraft_mathlib::formulas::stats::covariance_psd;
use stkcraft_modules::{SAFETY_COVARIANCE_FORMULA, SAFETY_RECIPIENT};
use stkcraft_scenario::{BodyId, ObjectRef, Origin, StateIdentity, StateOrigin};
use stkcraft_time::EpochParts;

/// Local input. Bind the covariance to the exact scenario sample that produced it.
/// Rows are X, Y, Z in km, then their TAI derivatives in km/s. Each entry has
/// the product of its row and column units. Missing entries must remain None.
pub struct CovarianceInput<'a> {
    pub state: &'a StateIdentity,
    pub frame: Frame,
    pub matrix: [[Option<f64>; 6]; 6],
}

/// The complete outward contract. Both objects are geocentric ICRF at one TAI
/// instant measured from 2000-01-01 00:00:00 UTC. Order is the reviewed pair order.
pub struct EarthIcrfPair {
    pub epoch_tai: EpochParts,
    pub objects: [EarthIcrfObject; 2],
}

pub struct EarthIcrfObject {
    pub position_km: [f64; 3],
    pub velocity_km_per_tai_s: [f64; 3],
    /// CCSDS ODM lower triangle, row by row. Units as in CovarianceInput.
    pub covariance_lower: [f64; 21],
}

/// Local recipient and scope. Only the numeric pair is passed to delivery.
pub struct Review<'a> {
    pub recipient: &'static str,
    pub revision: &'a SceneRevision,
    pub object_ids: [u32; 2],
    pub pair: &'a EarthIcrfPair,
}

/// Implement inside the private host. Check the authenticated project, current
/// revision, recipient, both objects and both fields against live consent.
/// Refuse partial, expired or revoked grants. Never accept a client boolean.
pub trait SpaceSafetyHost {
    type Permit: SpaceSafetyPermit;
    fn authorize_pair(&mut self, review: Review<'_>) -> Option<Self::Permit>;
}

/// Consume one authorization. A private implementation must enforce the recipient
/// and consent at actual transmission time. No retry or alternate destination.
pub trait SpaceSafetyPermit {
    fn deliver(self, pair: EarthIcrfPair) -> Result<(), Unavailable>;
}

#[derive(Debug, thiserror::Error)]
#[error("space safety service unavailable")]
pub struct Unavailable;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HandoffError {
    #[error("scene revision expired")]
    Stale,
    #[error("two distinct Earth satellites at the same ICRF epoch are required")]
    Mismatch,
    #[error("missing or inconsistent covariance")]
    Covariance,
    #[error("mission state unavailable")]
    State,
    #[error("pair disclosure denied")]
    Denied,
    #[error("space safety handoff unavailable")]
    Unavailable,
}

impl Engine {
    /// Use the same resolved states as mission analysis. No propagation model or
    /// file parser is selected here. A positive semidefinite matrix is necessary
    /// but cannot establish that an uncertainty model is calibrated.
    pub fn handoff_spacesafety(
        &self,
        expected: &SceneRevision,
        minutes: f64,
        inputs: [CovarianceInput<'_>; 2],
        host: &mut impl SpaceSafetyHost,
    ) -> Result<(), HandoffError> {
        let result = (|| {
            let scenario = self.scenario.as_ref().ok_or(HandoffError::Stale)?;
            if self.scene_revision().as_ref() != Some(expected) {
                return Err(HandoffError::Stale);
            }
            let [first, second] = inputs;
            let object_ids = [first.state.object_id, second.state.object_id];
            let epoch = scenario.time_at(minutes).map_err(|_| HandoffError::Mismatch)?;
            if epoch < scenario.start || epoch > scenario.stop || first.state.object_id == second.state.object_id {
                return Err(HandoffError::Mismatch);
            }
            let epoch_tai = epoch.parts().map_err(|_| HandoffError::Mismatch)?;
            let mission = self.mission_snapshot();
            let resolve = |input: CovarianceInput<'_>| {
                let Some(ObjectRef::Satellite(satellite)) = scenario.object_by_id(input.state.object_id) else {
                    return Err(HandoffError::Mismatch);
                };
                if satellite.body != BodyId::Earth
                    || input.frame != Frame::Icrf
                    || input.state.epoch_tai != epoch
                    || input.state.origin != StateOrigin::Global(Origin::Geocentric)
                {
                    return Err(HandoffError::Mismatch);
                }
                let covariance_lower = checked_covariance_entries(&input.matrix)
                    .filter(|values| covariance_psd(values) == Some(true))
                    .ok_or(HandoffError::Covariance)?;
                let state = mission.mission_state(&satellite.name, Frame::Icrf, minutes).map_err(|_| HandoffError::State)?;
                state.identity.check(input.state).map_err(|_| HandoffError::Mismatch)?;
                let position_km = [state.position.x, state.position.y, state.position.z];
                let velocity_km_per_tai_s = [state.velocity.x, state.velocity.y, state.velocity.z];
                if state.frame != Frame::Icrf
                    || state.parent_body != BodyId::Earth
                    || position_km.into_iter().chain(velocity_km_per_tai_s).any(|x| !x.is_finite() || x.abs() > MAX_VALUE)
                {
                    return Err(HandoffError::State);
                }
                Ok(EarthIcrfObject { position_km, velocity_km_per_tai_s, covariance_lower })
            };
            let pair = EarthIcrfPair { epoch_tai, objects: [resolve(first)?, resolve(second)?] };
            let review = Review { recipient: SAFETY_RECIPIENT, revision: expected, object_ids, pair: &pair };
            let permit = host.authorize_pair(review).ok_or(HandoffError::Denied)?;
            permit.deliver(pair).map_err(|_| HandoffError::Unavailable)
        })();
        stkcraft_trace::function_result("engine::Engine::handoff_spacesafety", || {
            json!({"input":{"recipient":SAFETY_RECIPIENT,"source":"mission_snapshot","count":2,"frame":"ICRF",
                "origin":"geocentric","time_scale":"TAI","units":["km","km/s"],"covariance_entries_per_object":21,
                "covariance_check":SAFETY_COVARIANCE_FORMULA},
                "output":{"delivered":result.is_ok()},"error":result.as_ref().err().map(|e| format!("{e:?}"))})
        });
        result
    }
}

#[cfg(test)]
#[path = "unit_tests/safety.rs"]
mod tests;
