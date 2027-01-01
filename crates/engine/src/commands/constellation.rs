//! A directed constellation query expands to ordinary, individually auditable access tracks.
use crate::*;
use serde::Deserialize;
use stkcraft_scenario::{
    constellation::MAX_MEMBERS,
    timeline::{MAX_TRACKS, TimelineTrack, TimelineView, TrackFilters},
};
use stkcraft_trace::function_result;

pub(crate) fn cmd_create_constellation(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    edit(engine, params, true)
}
pub(crate) fn cmd_set_constellation(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    edit(engine, params, false)
}

// Shared transaction and trace boundary for the two registry entry points.
fn edit(engine: &mut Engine, params: &Value, create: bool) -> Result<Value, EngineError> {
    let ids = params.get("memberIds").and_then(Value::as_array);
    let result = (|| {
        let name = string_param(params, "name")?;
        let members = ids
            .filter(|v| v.len() <= MAX_MEMBERS)
            .ok_or_else(|| invalid_params("memberIds must be a bounded array"))?
            .iter()
            .map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| invalid_params("expected integer member ID")))
            .collect::<Result<Vec<_>, _>>()?;
        let scene = engine.require_scenario_mut()?;
        let unit = scene.display.length_unit;
        let group = scene.set_constellation(name, members, create)?;
        Ok(object_json(ObjectRef::Constellation(group), unit))
    })();
    function_result(if create { "engine::cmd_create_constellation" } else { "engine::cmd_set_constellation" }, || {
        json!({
            "input":{"member_count":ids.map(Vec::len),"create":create},"output":{"object_id":result.as_ref().ok().and_then(|v|v.get("objectId"))},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_constellation_access(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let anchor = params.get("anchorId").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let mut group_id = None;
    let result = (|| {
        let scene = engine.require_scenario()?;
        let name = string_param(params, "name")?;
        let Some(ObjectRef::Constellation(group)) = scene.object(name) else { return Err(invalid_params("expected constellation")) };
        let id = group.object_id;
        group_id = Some(id);
        let members = &group.member_ids;
        if !(1..=MAX_TRACKS).contains(&members.len()) {
            return Err(invalid_params("constellation access requires 1 to 8 members"));
        }
        let anchor = anchor.ok_or_else(|| invalid_params("expected integer anchorId"))?;
        let role = string_param(params, "role")?;
        let from = match role {
            "from" => true,
            "to" => false,
            _ => return Err(invalid_params("expected role from or to")),
        };
        let rule = string_param(params, "restriction")?;
        let minimum = match (rule, params.get("minimumObjects")) {
            ("any", None) => 1,
            ("all", None) => members.len(),
            ("atLeast", Some(n)) => n.as_u64().and_then(|v| usize::try_from(v).ok()).ok_or_else(|| invalid_params("expected minimumObjects"))?,
            _ => return Err(invalid_params("expected any, all or atLeast with minimumObjects")),
        };
        let filters = match params.get("filters") {
            None => TrackFilters::default(),
            Some(row) if row.is_object() => TrackFilters::deserialize(row).map_err(|_| invalid_params("invalid track filters"))?,
            _ => return Err(invalid_params("expected filters object")),
        };
        let transitions = optional_bool(params, "includeTransitions", false)?;
        let tracks = members
            .iter()
            .enumerate()
            .map(|(swatch, &member)| {
                let (from_id, to_id) = if from { (member, anchor) } else { (anchor, member) };
                TimelineTrack { from_id, to_id, filters: filters.clone(), visible: true, swatch }
            })
            .collect();
        let view = TimelineView { name: name.into(), tracks, left: 0., selected: 0, compact: false, zoom_power: 0 };
        let query = json!({"name":name,"anchorId":anchor,"minimumObjects":minimum,"includeTransitions":transitions});
        let context = json!({"objectId":id,"memberIds":members,"role":role,"restriction":rule,"minimumObjects":minimum,"anchorId":anchor});
        let mut out = super::timeline::compute_timeline(engine, &query, Some(view))?;
        out["constellation"] = context;
        stkcraft_compute_api::remote::encode(&out, stkcraft_compute_api::MAX_RESPONSE_BYTES)
            .map_err(|_| invalid_params("constellation result exceeds response budget"))?;
        Ok(out)
    })();
    function_result("engine::cmd_constellation_access", || {
        json!({
            "input":{"object_id":group_id,"anchor_id":anchor,"frame":"ECEF","time_scale":"TAI","source":"timeline.compute"},
            "output":{"members":result.as_ref().ok().and_then(|v|v.get("count")),"context_sha256":result.as_ref().ok().and_then(|v|v.pointer("/intervalReport/coincidence/contextSha256"))},
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
