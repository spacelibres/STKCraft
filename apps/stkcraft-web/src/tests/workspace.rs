use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::panel::workspace::Frame;
use stkcraft_render::universe::{CameraButton, CameraInput, EarthViewport, WheelUnit};

#[test]
fn chains_filter_the_actual_relays_in_path_order_and_never_become_points() {
    use crate::panel::workspace::Catalog;
    let mut rows = json!({"objects":[
        {"kind":"chain","objectId":5,"name":"<Chain>","definition":{"startId":4,"endId":2,"connections":[
            {"fromId":3,"toId":2,"filters":{"los":true}},{"fromId":4,"toId":3,"filters":{"los":true}}
        ]}},
        {"kind":"satellite","objectId":3,"name":"Relay"},
        {"kind":"facility","objectId":4,"name":"From"},
        {"kind":"target","objectId":2,"name":"To"},
        {"kind":"sensor","objectId":1,"name":"Excluded child"}
    ]});
    let mut view = View::default();
    Catalog::read(&rows).unwrap().install(&mut view);
    assert!(view.choose_object(5));
    assert_eq!(view.space.groups.get(&5).unwrap().1, [4, 3, 2]);
    assert!(!view.names.contains_key(&5));
    assert_ne!(view.space.aim, Some(5));
    let html = view.layout();
    assert!(html.contains("&lt;Chain&gt;") && html.contains("筛选链路节点") && !html.contains("Excluded child"));
    for invalid in [0, 5, 999] {
        rows["objects"][0]["definition"]["connections"][0]["toId"] = json!(invalid);
        rows["objects"][0]["definition"]["endId"] = json!(invalid);
        assert!(Catalog::read(&rows).is_none());
    }
}

#[test]
fn constellation_filters_only_physical_rows_and_keeps_the_camera_on_a_member() {
    use crate::panel::workspace::Catalog;
    let mut rows = json!({"objects":[
      {"kind":"constellation","objectId":1,"name":"<Network>","memberIds":[4,2]},
      {"kind":"satellite","objectId":2,"name":"Satellite"},
      {"kind":"sensor","objectId":3,"name":"Excluded child"},
      {"kind":"facility","objectId":4,"name":"Station"}
    ]});
    let mut view = View::default();
    Catalog::read(&rows).unwrap().install(&mut view);
    assert_eq!(view.space.selected, Some(2));
    assert!(view.choose_object(1));
    assert_eq!(view.space.aim, Some(2));
    assert!(!view.names.contains_key(&1));
    let html = view.layout();
    assert!(html.contains("&lt;Network&gt;") && !html.contains("Excluded child"));
    assert!(html.find(r#"data-object="4""#).unwrap() < html.find(r#"data-object="2""#).unwrap());
    assert!(view.choose_object(4));
    assert_eq!(view.space.aim, Some(4));
    assert!(view.choose_object(1));
    assert!(view.layout().contains("Excluded child"));
    for invalid in [json!([4, 4]), json!([1]), json!([999]), json!(null), json!([0]), json!(vec![2; 1025])] {
        rows["objects"][0]["memberIds"] = invalid;
        assert!(Catalog::read(&rows).is_none());
    }
}

#[test]
fn resizable_earth_uses_the_whole_stage_at_a_bounded_pixel_cost() {
    use crate::panel::workspace::raster_size;
    assert_eq!(raster_size(868., 674., 1.), Some((868, 674)));
    for (w, h, scale) in [(868., 674., 1.5), (360., 692., 3.), (3840., 1080., 2.), (320., 622., 1.)] {
        let (x, y) = raster_size(w, h, scale).unwrap();
        assert!(x * y <= 1024 * 1024 && x.max(y) <= 2048);
        assert!((f64::from(x) * h - f64::from(y) * w).abs() <= w.max(h));
        assert!(EarthViewport::with_size(&Default::default(), x, y).is_ok());
    }
    for input in [0., -1., f64::NAN, f64::INFINITY, f64::MAX] {
        assert_eq!(raster_size(input, 100., 1.), None);
        assert_eq!(raster_size(100., input, 1.), None);
        assert_eq!(raster_size(100., 100., input), None);
    }
    let mut v = View::default();
    let before = v.layout();
    assert!(before.contains("最大化三维视图"));
    v.space.windows.maximized = true;
    let large = v.layout();
    assert!(large.contains("还原工作区") && large.contains(" maximized") && large.contains(r#"class="dock""#));
    v.space.windows.maximized = false;
    assert_eq!(v.layout(), before);
}

#[test]
fn project_shell_is_shared_before_any_result_and_has_no_invented_geometry() {
    let mut v = View::default();
    let page = v.layout();
    for key in ["id=\"stage\"", "id=\"earth\"", "class=\"objects\"", "class=\"dock\""] {
        assert_eq!(page.matches(key).count(), 1);
    }
    // Floating panels must reserve space for the UTC cursor even when
    // the toolbar wraps onto a second row on a small display.
    let toolbar = page.split_once(r#"class="scene-tools""#).unwrap().1.split_once(r#"class="viewport""#).unwrap().0;
    for field in [r#"id="instant""#, r#"id="frame-status""#] {
        assert_eq!(page.matches(field).count(), 1);
        assert!(toolbar.contains(field));
    }
    for (id, ..) in stkcraft_render::workspace::CAMERA_TOOLS {
        assert_eq!(page.matches(&format!(r#"data-cmd="{id}""#)).count(), 1);
        assert!(v.camera_action(id));
    }
    assert!(v.moment().is_none() && v.scene_frame().is_none());
    assert!(!v.choose_object(0));
    let globe = EarthViewport::from_fixed(&v.space.camera, 512, 512).unwrap();
    assert_eq!(v.overlay(&globe), (String::new(), String::new(), 0));
    assert!(!v.navigate(CameraInput::Drag { button: CameraButton::Primary, dx_pt: f64::NAN, dy_pt: 1., width_pt: 1072, height_pt: 990 }));
    assert!(!v.camera_action("focus"));
    assert!(!v.camera_action("unknown"));
    assert!(v.navigate(CameraInput::Drag { button: CameraButton::Primary, dx_pt: 25., dy_pt: -5., width_pt: 1072, height_pt: 990 }));
    assert!(!v.navigate(CameraInput::Wheel { unit: WheelUnit::Point, up: 0. }));
    let far = v.space.camera.distance_km;
    assert!(v.navigate(CameraInput::Drag { button: CameraButton::Secondary, dx_pt: 0., dy_pt: 80., width_pt: 1072, height_pt: 990 }));
    let near = v.space.camera.distance_km;
    assert!(near < far);
    assert!(v.camera_action("ui.camera.home"));
    assert!(v.camera_action("ui.camera.closer"));
    assert_eq!(v.space.camera.distance_km, near);
    assert!(v.camera_action("ui.camera.home"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires pinned ISS project states in STKCRAFT_WEB_CHECK and original P2ay replies"]
fn iss_project_frame_and_timeline_share_object_identity_and_epoch() {
    let root = std::path::PathBuf::from(std::env::var_os("STKCRAFT_WEB_CHECK").unwrap());
    let mut cases = 0;
    for (tag, pin) in [
        ("clip", "f42c26a8111c8badb40e8f4b6effd99f276d89838697854c0c20e93cfced3476"),
        ("plain", "bcb0f5920630970fd73f39d73f85a9703dfad2fb6987ec0d140246bc0e23998a"),
        ("first", "5e1efe6946a1e134922f62648b5d2971755f33c1260c9713a348319323f0233a"),
        ("europe", "ba3d896b3516aafb0b7f76d6e1948a3c39a521b43ff1b6430da2b153379a7a60"),
        ("cio", "ff1c153ac36961eca687355cf7bdfd004abeade38b1b9b5fa0972364d3589e24"),
    ] {
        let raw = std::fs::read(root.join(format!("{tag}.json"))).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&raw)), pin);
        let source: Value = serde_json::from_slice(&raw).unwrap();
        let original = std::fs::read(std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2AY_DIR").unwrap()).join(format!("{tag}.json"))).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&original)), source["parent"]);
        let (data, original) = replay::solve(&original);
        let (mut v, req) = duration::setup(tag, &data);
        v.scene = source["scene"].clone();
        for o in source["objects"]["objects"].as_array().unwrap() {
            v.names.insert(o["objectId"].as_u64().unwrap(), o["name"].as_str().unwrap().into());
        }
        v.publish(&req, data.clone(), None, false).unwrap();
        let html = v.layout();
        assert_eq!(html.matches("id=\"position\"").count(), 1);
        assert!(html.contains("data-cmd=\"object\"") && html.contains("data-cmd=\"seek\""));
        for frame in source["frames"].as_array().unwrap() {
            let min = frame["minutes"].as_f64().unwrap();
            v.model.as_mut().unwrap().seek(min, 0);
            let moment = v.moment().unwrap();
            assert_eq!(moment.minutes, min);
            let mut points = std::collections::BTreeMap::new();
            for entry in frame["states"].as_array().unwrap() {
                let id = entry["objectId"].as_u64().unwrap();
                if !moment.ids.contains(&id) {
                    continue;
                }
                let name = &v.names[&id];
                let p = moment.point(id, name, entry).unwrap();
                assert_eq!(entry["unit"], "km");
                assert_eq!(p.x, entry["x"].as_f64().unwrap());
                assert!(moment.point(id, "", entry).is_none());
                for path in [
                    "/frame",
                    "/epochTai",
                    "/objectId",
                    "/unit",
                    "/stateContext/eopSha256",
                    "/stateContext/loadedKernelSetSha256",
                    "/stateContext/startTai",
                    "/stateContext/timeScale",
                    "/x",
                ] {
                    let mut invalid = entry.clone();
                    *invalid.pointer_mut(path).unwrap() = Value::Null;
                    assert!(moment.point(id, name, &invalid).is_none(), "{path}");
                }
                points.insert(id, p);
                cases += 1;
            }
            assert_eq!(points.len(), moment.ids.len());
            v.space.frame = Some(Frame { moment, points });
            let id = v.endpoints().unwrap()[0];
            assert!(v.choose_object(id));
            assert!(v.camera_action("focus"));
            let cam = EarthViewport::new(&v.space.camera, 512).unwrap();
            let (pins, info, n) = v.overlay(&cam);
            assert!(n > 0 && pins.contains(&format!("data-object=\"{id}\"")) && info.contains("ECEF"));
            assert!(v.navigate(CameraInput::Drag { button: CameraButton::Primary, dx_pt: 18., dy_pt: -21., width_pt: 1072, height_pt: 990 }));
            assert_eq!(v.model.as_ref().unwrap().cursor, min);
            assert_eq!(v.bytes, original);
            v.snapshot.as_mut().unwrap().revision += 1;
            assert!(v.scene_frame().is_none());
            v.snapshot = Some(req.expected.clone());
            let m = v.model.as_mut().unwrap();
            m.seek(if min == m.start { m.stop } else { m.start }, 0);
            assert!(v.scene_frame().is_none() && v.overlay(&cam).0.is_empty());
        }
        let old = v.model.as_ref().unwrap().cursor;
        v.publish(&req, data, None, false).unwrap();
        assert_eq!(v.model.as_ref().unwrap().cursor, old);
        if tag == "europe" {
            assert!(v.choose_object(4));
            let i = v.model.as_ref().unwrap().selected;
            assert!(v.choose_object(4));
            assert_ne!(i, v.model.as_ref().unwrap().selected);
            assert_eq!(v.endpoints(), Some([4, 1]));
        }
    }
    println!("checked {cases} project states against their exact TAI cursors");
}
