//! Explicit, non-owning groups. No child expansion, state vector, frame or implicit parent.
use super::{ObjectRef, Scenario, ScenarioError, timeline, validate_object_name};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use stkcraft_trace::{function_result, json};

/// Independent project storage limits. The solver's smaller per-query track budget
/// does not restrict editing or archiving a larger constellation.
pub const MAX_GROUPS: usize = 256;
pub const MAX_MEMBERS: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Constellation {
    pub object_id: u32,
    pub name: String,
    pub color: [u8; 3],
    #[serde(deserialize_with = "timeline::bounded_items::<_,_,MAX_MEMBERS>")]
    pub member_ids: Vec<u32>,
}

fn validate_members(ids: &[u32], physical: &HashSet<u32>) -> Result<(), ScenarioError> {
    let mut seen = HashSet::new();
    let valid = ids.len() <= MAX_MEMBERS && ids.iter().all(|id| *id != 0 && physical.contains(id) && seen.insert(*id));
    function_result(
        "scenario::constellation::validate_members",
        || json!({"input":{"count":ids.len(),"candidates":physical.len()},"output":{"valid":valid},"error":!valid}),
    );
    if valid { Ok(()) } else { Err(ScenarioError::InvalidValue("expected distinct physical member IDs within the constellation limit".into())) }
}

impl Scenario {
    /// Add a group or atomically replace a group's explicit members. Never upsert:
    /// a stale edit after deletion must not allocate a new identity.
    pub fn set_constellation(&mut self, name: &str, member_ids: Vec<u32>, create: bool) -> Result<&Constellation, ScenarioError> {
        let count = member_ids.len();
        let result = (|| {
            validate_object_name(name)?;
            let physical =
                self.objects().into_iter().filter(|o| !matches!(o, ObjectRef::Constellation(_) | ObjectRef::Chain(_))).map(ObjectRef::id).collect();
            validate_members(&member_ids, &physical)?;
            if create {
                self.ensure_new_name(name)?;
                self.ensure_capacity()?;
                if self.constellations.len() >= MAX_GROUPS {
                    return Err(ScenarioError::InvalidValue("too many constellations".into()));
                }
                let object_id = self.allocate_object_id()?;
                self.constellations.push(Constellation { object_id, name: name.into(), color: self.next_color(), member_ids });
            } else {
                let group = self
                    .constellations
                    .iter_mut()
                    .find(|c| c.name == name)
                    .ok_or_else(|| ScenarioError::InvalidValue("unknown constellation".into()))?;
                group.member_ids = member_ids;
            }
            Ok(())
        })();
        let result = result
            .and_then(|()| self.constellations.iter().find(|g| g.name == name).ok_or_else(|| ScenarioError::Corrupt("missing constellation".into())));
        function_result(
            "scenario::Scenario::set_constellation",
            || json!({"input":{"create":create,"members":count,"name_bytes":name.len()},"output":{"object_id":result.as_ref().ok().map(|c|c.object_id)},"error":result.is_err()}),
        );
        result
    }

    /// Resolve the file in two phases. A forward reference cannot point at another group.
    pub(super) fn restore_constellations(&mut self, groups: Vec<Constellation>) -> Result<(), ScenarioError> {
        let count = groups.len();
        let result = (|| {
            if count == 0 {
                return Ok(());
            }
            if count > MAX_GROUPS || self.total_objects().saturating_add(count) > super::MAX_OBJECTS {
                return Err(ScenarioError::InvalidValue("constellations exceed project limits".into()));
            }
            let objects = self.objects();
            let physical: HashSet<_> = objects.iter().map(|o| o.id()).collect();
            let mut names: HashSet<_> = objects.iter().map(|o| o.name()).collect();
            let mut ids = HashSet::new();
            for g in &groups {
                validate_object_name(&g.name)?;
                if g.object_id == 0
                    || g.object_id > self.last_object_id
                    || physical.contains(&g.object_id)
                    || !ids.insert(g.object_id)
                    || !names.insert(&g.name)
                {
                    return Err(ScenarioError::Corrupt("invalid or duplicate constellation identity".into()));
                }
                validate_members(&g.member_ids, &physical)?;
            }
            self.constellations = groups;
            Ok(())
        })();
        function_result(
            "scenario::Scenario::restore_constellations",
            || json!({"input":{"count":count,"last_object_id":self.last_object_id},"output":{"groups":self.constellations.len()},"error":result.is_err()}),
        );
        result
    }
}
