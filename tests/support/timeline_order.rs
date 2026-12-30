//! Comparison-only indexing of two independently authenticated timeline reports.
//! The comparison copies never leave this module. Proofs, downloads and the
//! request checker must see the exact response bytes in their original order.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use stkcraft_scenario::{is_canonical_source_digest, timeline::MAX_TRACKS};

#[derive(Clone, Copy, PartialEq)]
enum At {
    Root,
    Tracks,
    State,
    Access,
    Geometry,
    Surface,
    Other,
}

impl At {
    fn child(self, key: &str) -> Self {
        match (self, key) {
            (Self::Root, "tracks") => Self::Tracks,
            (Self::Tracks, "stateContext") => Self::State,
            (Self::State, "access") => Self::Access,
            (Self::Access, "geometry") => Self::Geometry,
            (Self::State, "sources") => Self::Surface,
            _ => Self::Other,
        }
    }
}

// Only allow the reviewed GeoCalc addition at the historical access geometry
// path. Array elements retain the same object path. A mismatch cannot regain
// permission further down the tree.
fn compare_at(old: &Value, current: &Value, path: At) -> bool {
    match (old, current) {
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| compare_at(a, b, path)),
        (Value::Object(a), Value::Object(b)) => {
            b.keys().all(|key| {
                a.contains_key(key)
                    || (path == At::Geometry && key == "localHorizontal" && b[key] == stkcraft_modules::horizontal::contract())
                    || (path == At::Surface
                        && key == "surfaceReference"
                        && a.get("kind").and_then(Value::as_str) == Some("surface")
                        && b[key]["model"] == "WGS84"
                        && b[key]["algorithmStatus"] == "unproved"
                        && b[key]["forwardFormula"]["id"] == "frames.geodetic.wgs84"
                        && b[key]["forwardFormula"]["inputsSha256"].as_str().is_some_and(stkcraft_scenario::is_canonical_source_digest))
            }) && a.iter().all(|(key, left)| {
                b.get(key).is_some_and(|right| match key.as_str() {
                    "contextSha256" | "inputsSha256" | "sourceSetSha256" | "ordinalSelectionSha256" | "durationSelectionSha256" => {
                        [left, right].iter().all(|v| v.as_str().is_some_and(stkcraft_scenario::is_canonical_source_digest))
                    }
                    _ => compare_at(left, right, path.child(key)),
                })
            })
        }
        _ => old == current,
    }
}

pub(super) fn same_results(old: &Value, current: &Value) -> bool {
    if old.get("intervalReport").is_none() && current.get("intervalReport").is_none() {
        return compare_at(old, current, At::Root);
    }
    // A track's position is meaningful only in an unchanged view. This also
    // checks the full filter, including two tracks with identical endpoints.
    if old.get("view") != current.get("view") {
        return false;
    }
    match (in_track_order(old), in_track_order(current)) {
        (Some(a), Some(b)) => compare_at(&a, &b, At::Root),
        _ => false,
    }
}

fn track_ids(doc: &Value) -> Option<BTreeMap<&str, (usize, u64, u64)>> {
    let view = doc.pointer("/view/tracks")?.as_array()?;
    let tracks = doc.get("tracks")?.as_array()?;
    if view.len() != tracks.len() || !(1..=MAX_TRACKS).contains(&view.len()) {
        return None;
    }
    let mut ids = BTreeMap::new();
    for (i, (spec, track)) in view.iter().zip(tracks).enumerate() {
        let digest = track.pointer("/stateContext/access/contextSha256")?.as_str()?;
        let endpoints = (i + 1, spec.get("fromId")?.as_u64()?, spec.get("toId")?.as_u64()?);
        if !is_canonical_source_digest(digest) || ids.insert(digest, endpoints).is_some() {
            return None;
        }
    }
    Some(ids)
}

pub(super) fn source_order(doc: &Value) -> Option<Vec<usize>> {
    let ids = track_ids(doc)?;
    let original = doc.pointer("/intervalReport/sources")?.as_array()?;
    if original.len() != ids.len() {
        return None;
    }
    let mut order = Vec::with_capacity(ids.len());
    for source in original {
        let digest = source.get("contextSha256")?.as_str()?;
        let &(id, from, to) = ids.get(digest)?;
        if order.contains(&id) || source.get("fromId")?.as_u64()? != from || source.get("toId")?.as_u64()? != to {
            return None;
        }
        order.push(id);
    }
    Some(order)
}

fn in_track_order(doc: &Value) -> Option<Value> {
    let order = source_order(doc)?;
    let original = doc.pointer("/intervalReport/sources")?.as_array()?;
    let mut copy = doc.clone();
    let report = copy.get_mut("intervalReport")?;
    for path in [
        "/sources",
        "/transitions/sources",
        "/durationSelection/sources",
        "/ordinalSelection/sources",
        "/gapGrouping/sources",
        "/intervalExtrema/sources",
        "/gapExtrema/sources",
    ] {
        let Some(array) = report.pointer_mut(path) else { continue };
        let rows = array.as_array_mut()?;
        if rows.len() != order.len() {
            return None;
        }
        let mut sorted = vec![Value::Null; rows.len()];
        for (i, ((row, reference), &id)) in rows.drain(..).zip(original).zip(&order).enumerate() {
            if ["contextSha256", "fromId", "toId"].iter().any(|key| row.get(*key) != reference.get(*key)) {
                return None;
            }
            let mut row = row;
            if let Some(n) = row.get_mut("source") {
                if n.as_u64()? != (i + 1) as u64 {
                    return None;
                }
                *n = json!(id);
            }
            *sorted.get_mut(id.checked_sub(1)?)? = row;
        }
        *rows = sorted;
    }
    if let Some(changes) = report.pointer_mut("/transitions/changes") {
        for change in changes.as_array_mut()? {
            let edges = change.get_mut("edges")?.as_array_mut()?;
            for edge in &mut *edges {
                let source = edge.get_mut("source")?;
                let index = usize::try_from(source.as_u64()?).ok()?.checked_sub(1)?;
                *source = json!(order.get(index)?);
            }
            edges.sort_by_key(|e| e.get("source").and_then(Value::as_u64));
        }
    }
    for (selector, evidence) in [
        ("/difference/leftSource", "/difference/operands/0"),
        ("/difference/rightSource", "/difference/operands/1"),
        ("/fixedTimeOffset/offsetSource", "/fixedTimeOffset/source"),
    ] {
        if let Some(source) = report.pointer_mut(selector) {
            let index = usize::try_from(source.as_u64()?).ok()?.checked_sub(1)?;
            *source = json!(order.get(index)?);
            let operand = report.pointer(evidence)?;
            let reference = original.get(index)?;
            if ["contextSha256", "fromId", "toId"].iter().any(|key| operand.get(*key) != reference.get(*key)) {
                return None;
            }
        }
    }
    Some(copy)
}
