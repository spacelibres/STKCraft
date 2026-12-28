//! Private host boundary for a single spacesafety handoff. No wire format, listener,
//! network client, session policy or collision model is part of the public engine.
//! A trusted host already holding project read access must authorize disclosure
//! separately. Neither discovery nor ordinary command access invokes this boundary.

use crate::{Engine, Frame, SceneRevision};
use serde_json::json;
use stkcraft_formats::ccsds::{Covariance, MAX_TEXT, MAX_VALUE, StateVector, checked_covariance_entries};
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

/// Original, unmodified bytes of one OPM. The trusted host chooses the decoder.
#[derive(Clone, Copy)]
pub enum OpmMessage<'a> {
    Kvn(&'a str),
    Xml(&'a str),
}

/// The expected digest and external object ID come from the host's independent
/// source record for this state. Neither is an authorization or a value to
/// infer from the message under review. No path or user credential belongs here.
pub struct OpmInput<'a> {
    pub state: &'a StateIdentity,
    pub expected_object_id: &'a str,
    pub expected_sha256: [u8; 32],
    pub message: OpmMessage<'a>,
}

/// One origin per pair. Message and matrix inputs share the same state
/// resolver, exact PSD test and single-use authorization.
#[derive(Clone, Copy)]
pub enum PairInput<'a> {
    Matrices(&'a [CovarianceInput<'a>; 2]),
    Opm(&'a [OpmInput<'a>; 2]),
}

impl OpmInput<'_> {
    // Profile for exact sample replay, not general orbit determination. No
    // tolerance, rotating frame or time-dependent derivative is inferred.
    fn read_pinned(&self, name: &str) -> Result<(StateVector, Covariance), HandoffError> {
        use sha2::{Digest, Sha256};
        use stkcraft_formats::{
            ccsds, ndm_xml,
            timecode::{TimeSystem, parse_ascii_time},
        };
        let (text, limit, encoding) = match self.message {
            OpmMessage::Kvn(text) => (text, ccsds::MAX_MESSAGE_BYTES, "KVN"),
            OpmMessage::Xml(text) => (text, ndm_xml::MAX_XML_BYTES, "XML"),
        };
        let result = (|| {
            if text.len() > limit || self.expected_object_id.is_empty() || <[u8; 32]>::from(Sha256::digest(text.as_bytes())) != self.expected_sha256 {
                return Err(HandoffError::Mismatch);
            }
            let opm = match self.message {
                OpmMessage::Kvn(text) => ccsds::parse_opm(text),
                OpmMessage::Xml(text) => ndm_xml::parse_opm_xml(text),
            }
            .map_err(|_| HandoffError::Mismatch)?;
            if opm.version != "3.0"
                || opm.object_name != name
                || opm.object_id.as_deref() != Some(self.expected_object_id)
                || opm.center_name != "EARTH"
                || opm.ref_frame != "ICRF"
                || opm.extra.iter().any(|e| e.key != "COV_REF_FRAME")
            {
                return Err(HandoffError::Mismatch);
            }
            let scale = TimeSystem::parse(&opm.time_system).map_err(|_| HandoffError::Mismatch)?;
            // TDB would require a verified derivative for both state and covariance.
            if !matches!(scale, TimeSystem::Utc | TimeSystem::Tai | TimeSystem::Tt | TimeSystem::Gps)
                || parse_ascii_time(&opm.state.epoch, scale).map_err(|_| HandoffError::Mismatch)? != self.state.epoch_tai
            {
                return Err(HandoffError::Mismatch);
            }
            if opm.covariance_frame() != Some("ICRF") {
                return Err(HandoffError::Covariance);
            }
            let covariance = opm.covariance.ok_or(HandoffError::Covariance)?;
            Ok((opm.state, covariance))
        })();
        stkcraft_trace::function_result("engine::safety::OpmInput::read_pinned", || {
            json!({
                "input":{"source":"CCSDS OPM","encoding":encoding,"bytes":text.len(),"pin":"SHA-256","frame":"ICRF","time_scale":"TAI","units":["km","km/s"]},
                "output":{"parsed":result.is_ok()},"error":result.as_ref().err().map(|e|format!("{e:?}"))
            })
        });
        result
    }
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
        let result = self.handoff_spacesafety_pair(expected, minutes, PairInput::Matrices(&inputs), host);
        stkcraft_trace::function_result("engine::Engine::handoff_spacesafety", || {
            json!({"input":{"recipient":SAFETY_RECIPIENT,"source":"mission_snapshot","count":2,"frame":"ICRF",
                "origin":"geocentric","time_scale":"TAI","units":["km","km/s"],"covariance_entries_per_object":21,
                "covariance_check":SAFETY_COVARIANCE_FORMULA},
                "output":{"delivered":result.is_ok()},"error":result.as_ref().err().map(|e| format!("{e:?}"))})
        });
        result
    }

    /// Bind both inputs to the current mission snapshot before invoking the
    /// trusted host. The host still decides each request independently.
    pub fn handoff_spacesafety_pair(
        &self,
        expected: &SceneRevision,
        minutes: f64,
        inputs: PairInput<'_>,
        host: &mut impl SpaceSafetyHost,
    ) -> Result<(), HandoffError> {
        let result = (|| {
            let scenario = self.scenario.as_ref().ok_or(HandoffError::Stale)?;
            if self.scene_revision().as_ref() != Some(expected) {
                return Err(HandoffError::Stale);
            }
            let states = match inputs {
                PairInput::Matrices(items) => items.each_ref().map(|i| i.state),
                PairInput::Opm(items) => {
                    let [a, b] = items;
                    if items.iter().any(|item| item.expected_object_id.len() > MAX_TEXT) || a.expected_object_id == b.expected_object_id {
                        return Err(HandoffError::Mismatch);
                    }
                    items.each_ref().map(|i| i.state)
                }
            };
            let object_ids = states.map(|s| s.object_id);
            let [first, second] = object_ids;
            let epoch = scenario.time_at(minutes).map_err(|_| HandoffError::Mismatch)?;
            if epoch < scenario.start || epoch > scenario.stop || first == second {
                return Err(HandoffError::Mismatch);
            }
            let epoch_tai = epoch.parts().map_err(|_| HandoffError::Mismatch)?;
            let mission = self.mission_snapshot();
            let resolve = |index: usize| {
                let input = *states.get(index).ok_or(HandoffError::Mismatch)?;
                let Some(ObjectRef::Satellite(satellite)) = scenario.object_by_id(input.object_id) else {
                    return Err(HandoffError::Mismatch);
                };
                if satellite.body != BodyId::Earth || input.epoch_tai != epoch || input.origin != StateOrigin::Global(Origin::Geocentric) {
                    return Err(HandoffError::Mismatch);
                }
                let original;
                let (matrix, submitted) = match inputs {
                    PairInput::Matrices(items) => {
                        let item = items.get(index).ok_or(HandoffError::Mismatch)?;
                        if item.frame != Frame::Icrf {
                            return Err(HandoffError::Mismatch);
                        }
                        (&item.matrix, None)
                    }
                    PairInput::Opm(items) => {
                        let (vector, covariance) = items.get(index).ok_or(HandoffError::Mismatch)?.read_pinned(&satellite.name)?;
                        original = covariance.matrix.map(|row| row.map(Some));
                        (&original, Some(vector))
                    }
                };
                let covariance_lower =
                    checked_covariance_entries(matrix).filter(|values| covariance_psd(values) == Some(true)).ok_or(HandoffError::Covariance)?;
                let state = mission.mission_state(&satellite.name, Frame::Icrf, minutes).map_err(|_| HandoffError::State)?;
                state.identity.check(input).map_err(|_| HandoffError::Mismatch)?;
                let position_km = [state.position.x, state.position.y, state.position.z];
                let velocity_km_per_tai_s = [state.velocity.x, state.velocity.y, state.velocity.z];
                if state.frame != Frame::Icrf
                    || state.parent_body != BodyId::Earth
                    || position_km.into_iter().chain(velocity_km_per_tai_s).any(|x| !x.is_finite() || x.abs() > MAX_VALUE)
                {
                    return Err(HandoffError::State);
                }
                if submitted.is_some_and(|s| s.position != position_km || s.velocity != velocity_km_per_tai_s) {
                    return Err(HandoffError::Mismatch);
                }
                Ok(EarthIcrfObject { position_km, velocity_km_per_tai_s, covariance_lower })
            };
            let pair = EarthIcrfPair { epoch_tai, objects: [resolve(0)?, resolve(1)?] };
            let review = Review { recipient: SAFETY_RECIPIENT, revision: expected, object_ids, pair: &pair };
            let permit = host.authorize_pair(review).ok_or(HandoffError::Denied)?;
            permit.deliver(pair).map_err(|_| HandoffError::Unavailable)
        })();
        stkcraft_trace::function_result("engine::Engine::handoff_spacesafety_pair", || {
            json!({"input":{"recipient":SAFETY_RECIPIENT,"source":if matches!(inputs,PairInput::Opm(_)){"opm"}else{"mission_snapshot"},"count":2,"frame":"ICRF",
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
