//! A constellation is a set of existing identities, never a propagated body.
use serde_json::{Value, json};
use stkcraft_engine::Engine;

#[cfg(test)]
fn sites() -> (Engine, Vec<u32>) {
    let mut e = Engine::new();
    e.execute("scenario.sample", &Value::Null).unwrap();
    let mut ids = vec![];
    for (name, lon) in [("A", 10.), ("B", 20.), ("C", 30.)] {
        e.execute("object.create.facility", &json!({"body":"earth","name":name,"lat":30.0,"lon":lon,"height":0.0})).unwrap();
        ids.push(e.require_scenario().unwrap().object(name).unwrap().id());
    }
    let group = e.execute("object.create.constellation", &json!({"name":"Sites","memberIds":ids})).unwrap();
    assert_eq!(group["kind"], "constellation");
    assert_eq!(group["memberIds"], json!(ids));
    (e, ids)
}

#[test]
fn membership_survives_rename_undo_removal_and_storage_without_rebinding() {
    let (mut e, ids) = sites();
    let info = |e: &mut Engine| e.execute("object.info", &json!({"name":"Sites"})).unwrap();
    let original = info(&mut e);
    assert!(e.execute("object.state", &json!({"name":"Sites","minutes":0})).is_err());
    assert!(e.execute("object.create.target", &json!({"name":"Sites","body":"earth","lat":0.,"lon":0.,"height":0.})).is_err());
    e.execute("object.rename", &json!({"name":"A","newName":"Alpha"})).unwrap();
    assert_eq!(info(&mut e), original);
    for bad in [json!([0]), json!([ids[1], ids[1]]), json!([original["objectId"]]), json!([99999]), json!([1.5]), Value::Null] {
        assert!(e.execute("constellation.set", &json!({"name":"Sites","memberIds":bad})).is_err());
        assert_eq!(info(&mut e), original);
    }
    e.execute("constellation.set", &json!({"name":"Sites","memberIds":[ids[1]]})).unwrap();
    assert_eq!(info(&mut e)["memberIds"], json!([ids[1]]));
    e.execute("edit.undo", &Value::Null).unwrap();
    assert_eq!(info(&mut e), original);
    e.execute("object.remove", &json!({"name":"B"})).unwrap();
    e.execute("object.create.facility", &json!({"body":"earth","name":"B","lat":0.,"lon":0.,"height":0.})).unwrap();
    let saved = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let mut reloaded = Engine::new();
    reloaded.scenario = Some(stkcraft_scenario::Scenario::from_json_bytes(&saved).unwrap());
    assert_eq!(info(&mut reloaded)["memberIds"], json!([ids[0], ids[2]]));
    assert_eq!(info(&mut reloaded)["objectId"], original["objectId"]);
    reloaded.execute("object.remove", &json!({"name":"Sites"})).unwrap();
    assert!(reloaded.require_scenario().unwrap().object("Alpha").is_some());
}

#[test]
fn constellation_tracks_match_saved_view_without_overwriting_it() {
    let (mut e, ids) = sites();
    let anchor = e.require_scenario().unwrap().object("ISS (ZARYA)").unwrap().id();
    let view = json!({"name":"Sites","tracks":ids.iter().enumerate().map(|(i,id)|json!({
        "fromId":id,"toId":anchor,"filters":{"minElevationDeg":5.0,"los":true},"visible":true,"swatch":i
    })).collect::<Vec<_>>(),"compact":false,"selected":0,"left":0.0,"zoomPower":0});
    e.execute("timeline.set", &json!({"view":view})).unwrap();
    let before = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let revision = e.scene_revision();
    let request = json!({"name":"Sites","role":"from","anchorId":anchor,"restriction":"atLeast","minimumObjects":2,"filters":{"minElevationDeg":5.0,"los":true},"includeTransitions":true});
    let out = e.execute("constellation.access", &request).unwrap();
    let saved = e.execute("timeline.compute", &json!({"name":"Sites","anchorId":anchor,"minimumObjects":2,"includeTransitions":true})).unwrap();
    assert_eq!(out["intervalReport"], saved["intervalReport"]);
    assert_eq!(out["tracks"], saved["tracks"]);
    assert_eq!(out["constellation"]["memberIds"], json!(ids));
    let report = &out["intervalReport"];
    assert_eq!(report["coincidence"]["anchorRole"], "to");
    assert_eq!(report["coincidence"]["minimumObjects"], 2);
    assert!(!report["coincidence"]["windows"].as_array().unwrap().is_empty());
    for mode in ["any", "all"] {
        let v = e
            .execute("constellation.access", &json!({"name":"Sites","role":"to","anchorId":anchor,"restriction":mode,"filters":{"los":true}}))
            .unwrap();
        assert_eq!(v["intervalReport"]["coincidence"]["anchorRole"], "from");
        assert_eq!(v["intervalReport"]["coincidence"]["windows"], v["intervalReport"][mode]["windows"]);
        assert_eq!(v["view"]["tracks"][0]["fromId"], anchor);
        assert_eq!(v["view"]["tracks"][0]["toId"], ids[0]);
    }
    for (key, val) in [
        ("role", json!("other")),
        ("anchorId", json!(ids[0])),
        ("anchorId", json!(99999)),
        ("minimumObjects", json!(4)),
        ("minimumObjects", json!(0)),
        ("restriction", json!("any")),
        ("filters", json!({"minElevationDeg":91})),
        ("filters", json!([])),
        ("includeTransitions", Value::Null),
    ] {
        let mut bad = request.clone();
        bad[key] = val;
        assert!(e.execute("constellation.access", &bad).is_err(), "{key}");
    }
    assert_eq!(before, e.require_scenario().unwrap().to_json_bytes().unwrap());
    assert_eq!(revision, e.scene_revision());
}

#[test]
fn malformed_storage_and_cascaded_sensors_cannot_acquire_membership() {
    let (mut e, ids) = sites();
    e.execute("object.create.sensor", &json!({"name":"Attached","parent":"A","halfAngleDeg":20.0,"azDeg":0.0,"elDeg":90.0})).unwrap();
    let sensor = e.require_scenario().unwrap().object("Attached").unwrap().id();
    let info = |e: &mut Engine| e.execute("object.info", &json!({"name":"Sites"})).unwrap();
    assert_eq!(info(&mut e)["memberIds"], json!(ids));
    e.execute("constellation.set", &json!({"name":"Sites","memberIds":[sensor,ids[0],ids[2]]})).unwrap();
    let bytes = e.require_scenario().unwrap().to_json_bytes().unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    let g = &v["constellations"][0];
    for (field, val) in [
        ("name", json!("A")),
        ("objectId", json!(ids[0])),
        ("objectId", json!(0)),
        ("objectId", json!(u32::MAX)),
        ("memberIds", json!([g["objectId"]])),
        ("memberIds", json!([sensor, sensor])),
        ("memberIds", json!([99999])),
        ("memberIds", json!(vec![1; 1025])),
        ("extra", json!(true)),
    ] {
        let mut bad = v.clone();
        bad["constellations"][0][field] = val;
        assert!(stkcraft_scenario::Scenario::from_json_bytes(&serde_json::to_vec(&bad).unwrap()).is_err(), "{field}");
    }
    let mut duplicate = v;
    let row = duplicate["constellations"][0].clone();
    duplicate["constellations"].as_array_mut().unwrap().push(row);
    assert!(stkcraft_scenario::Scenario::from_json_bytes(&serde_json::to_vec(&duplicate).unwrap()).is_err());
    e.execute("object.remove", &json!({"name":"A"})).unwrap();
    assert_eq!(info(&mut e)["memberIds"], json!([ids[2]]));
    e.execute("constellation.set", &json!({"name":"Sites","memberIds":[]})).unwrap();
    assert!(e.execute("constellation.access", &json!({"name":"Sites","anchorId":ids[2],"role":"to","restriction":"any"})).is_err());
}
