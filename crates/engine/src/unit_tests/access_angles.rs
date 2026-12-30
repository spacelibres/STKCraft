use super::*;

fn sample() -> Engine {
    let mut e = Engine::new();
    e.execute("scenario.sample", &Value::Null).unwrap();
    e.execute("object.create.facility", &json!({"name":"Site","body":"earth","lat":47.,"lon":15.,"height":0.})).unwrap();
    e
}

#[test]
fn access_angles_preserve_order_and_source() {
    let mut e = sample();
    let args = json!({"from":"Site","to":"ISS (ZARYA)","startMinutes":0.,"stopMinutes":30.,
        "constraints":[{"type":"azimuth","endpoint":"to","minDeg":0.,"maxDeg":360.},
        {"type":"sunGroundElevation","endpoint":"from","minDeg":-90.,"maxDeg":90.,"sunSource":"analyticPreview"}]});
    let result = e.execute("access.compute", &args).unwrap();
    let a = &result["stateContext"]["access"];
    assert_eq!(a["constraints"], args["constraints"]);
    assert_eq!(a["geometry"]["azimuthTests"], a["search"]["evaluations"]);
    assert_eq!(a["geometry"]["sunGroundElevationTests"], a["search"]["evaluations"]);
    assert_eq!(a["geometry"]["lighting"]["sunSource"], "analyticPreview");
    assert!(result["count"].as_u64().unwrap() > 0);
}

// Independent Cartesian reference. Never use the AER or sensor-axis adapters here.
fn site_az(e: &Engine, minutes: f64) -> f64 {
    let d = e.mission_state("ISS (ZARYA)", Frame::Ecef, minutes).unwrap().position - e.mission_state("Site", Frame::Ecef, minutes).unwrap().position;
    let (s, c) = 47f64.to_radians().sin_cos();
    let (a, b) = 15f64.to_radians().sin_cos();
    (d.y * b - d.x * a).atan2(c * d.z - s * (d.x * b + d.y * a)).to_degrees().rem_euclid(360.)
}

fn orbital_az(e: &Engine, minutes: f64) -> f64 {
    let state = e.mission_state("ISS (ZARYA)", Frame::Icrf, minutes).unwrap();
    let d = e.mission_state("Site", Frame::Icrf, minutes).unwrap().position - state.position;
    let p = state.position.normalized().unwrap();
    let v = state.velocity - p * p.dot(state.velocity);
    d.dot(v.cross(p)).atan2(d.dot(v)).to_degrees().rem_euclid(360.)
}

fn span(e: &mut Engine) -> (f64, f64) {
    let data = e.execute("access.compute", &json!({"from":"Site","to":"ISS (ZARYA)","startMinutes":0.,"stopMinutes":30.,"constraints":[]})).unwrap();
    let w = &data["windows"][0];
    let t = (w["startMinutes"].as_f64().unwrap() + w["endMinutes"].as_f64().unwrap()) / 2.;
    assert!(t - w["startMinutes"].as_f64().unwrap() > 0.25);
    (t - 0.25, t + 0.25)
}

#[test]
fn access_angles_resolve_hidden_sector_and_gap_from_both_ends() {
    let mut e = sample();
    let (a, b) = span(&mut e);
    let mid = (a + b) / 2.;
    for (endpoint, measure) in [("from", site_az as fn(&Engine, f64) -> f64), ("to", orbital_az)] {
        let center = measure(&e, mid);
        let delta = (measure(&e, a) - center).abs().min((measure(&e, b) - center).abs()) / 4.;
        assert!(delta > 1e-6 && center > delta && center + delta < 360.);
        let (lo, hi) = (center - delta, center + delta);
        let mut p = json!({"from":"Site","to":"ISS (ZARYA)","startMinutes":a,"stopMinutes":b,"stepSeconds":30.,"toleranceSeconds":0.001,"searchMode":"fixed",
        "constraints":[{"type":"azimuth","endpoint":endpoint,"minDeg":lo,"maxDeg":hi}]});
        let data = e.execute("access.compute", &p).unwrap();
        assert_eq!(data["count"], 1, "{endpoint} {lo}..{hi} {:?}", data["windows"]);
        let w = &data["windows"][0];
        let (start, stop) = (w["startMinutes"].as_f64().unwrap(), w["endMinutes"].as_f64().unwrap());
        assert!(a < start && start < mid && mid < stop && stop < b);
        for t in [start, stop] {
            // Probe on both sides of the returned crossing, two tolerances away.
            let inside = |m| (lo..=hi).contains(&measure(&e, m));
            assert_ne!(inside(t - 0.002 / 60.), inside(t + 0.002 / 60.), "{endpoint}");
        }
        p["from"] = json!("ISS (ZARYA)");
        p["to"] = json!("Site");
        p["constraints"][0]["endpoint"] = json!(if endpoint == "from" { "to" } else { "from" });
        let reverse = e.execute("access.compute", &p).unwrap();
        for key in ["startMinutes", "endMinutes"] {
            assert_eq!(reverse["windows"][0][key], w[key]);
        }
        p["constraints"][0]["minDeg"] = json!(hi);
        p["constraints"][0]["maxDeg"] = json!(lo);
        let gap = e.execute("access.compute", &p).unwrap();
        assert_eq!(gap["count"], 2);
        assert!((gap["windows"][0]["endMinutes"].as_f64().unwrap() - start).abs() * 60. <= 0.002);
        assert!((gap["windows"][1]["startMinutes"].as_f64().unwrap() - stop).abs() * 60. <= 0.002);
    }
}

#[test]
#[ignore = "requires independently pinned DE440s and LSK"]
fn access_angles_ground_sun_matches_dot_product_and_requires_both_pins() {
    use crate::modules::propagation::lunisolar as model;
    let mut e = sample();
    let (a, b) = span(&mut e);
    let mut p = json!({"from":"ISS (ZARYA)","to":"Site","startMinutes":a,"stopMinutes":b,"stepSeconds":30.,"toleranceSeconds":0.001,"searchMode":"fixed",
        "constraints":[{"type":"sunGroundElevation","endpoint":"to","minDeg":-90.}]});
    assert!(e.execute("access.compute", &p).is_err());
    load_naif_kernel(&mut e, "de440s.bsp");
    assert!(e.execute("access.compute", &p).is_err());
    load_naif_kernel(&mut e, "naif0012.tls");
    let scene = e.require_scenario().unwrap();
    let solar = e.verified_solar_source().unwrap();
    let altitude = |m| {
        let t = scene.time_at(m).unwrap();
        let sun = solar.positions(t, false).unwrap().0;
        let fixed = scene.earth_rotation().transform_at(Frame::Icrf, Frame::Ecef, sun, t, |t| scene.eop_at(t)).unwrap();
        let ray = (fixed - e.mission_state("Site", Frame::Ecef, m).unwrap().position).normalized().unwrap();
        let (s, c) = 47f64.to_radians().sin_cos();
        let (u, v) = 15f64.to_radians().sin_cos();
        (c * (v * ray.x + u * ray.y) + s * ray.z).asin().to_degrees()
    };
    let (lo, hi) = (altitude(a + 0.15), altitude(b - 0.15));
    p["constraints"][0]["minDeg"] = json!(lo.min(hi));
    p["constraints"][0]["maxDeg"] = json!(lo.max(hi));
    let result = e.execute("access.compute", &p).unwrap();
    let g = &result["stateContext"]["access"]["geometry"];
    assert_eq!(g["lighting"]["spkSha256"], model::SPK_SHA256);
    assert_eq!(g["lighting"]["lskSha256"], model::LSK_SHA256);
    assert_eq!(result["count"], 1);
    for (key, expected) in [("startMinutes", a + 0.15), ("endMinutes", b - 0.15)] {
        assert!((result["windows"][0][key].as_f64().unwrap() - expected).abs() * 60. <= 0.001);
    }
}

#[test]
fn access_angles_check_evidence_sensor_mount_source_and_diagnostics() {
    use stkcraft_compute_api::timeline::evidence::checked_probe_usage;
    let mut e = sample();
    e.execute(
        "object.create.sensor",
        &json!({"name":"HiddenGround","parent":"Site","boresight":"tracking","target":"ISS (ZARYA)","fovType":"cone","halfAngleDeg":30.}),
    )
    .unwrap();
    let az = json!({"type":"azimuth","endpoint":"from","minDeg":350.,"maxDeg":10.});
    let sun = json!({"type":"sunGroundElevation","endpoint":"from","minDeg":-90.,"sunSource":"analyticPreview"});
    let mut p = json!({"from":"HiddenGround","to":"ISS (ZARYA)","startMinutes":0.,"stopMinutes":1.,"constraints":[az,az,sun,sun,{"type":"azimuth","endpoint":"to","maxDeg":360.}]});
    let result = e.execute("access.compute", &p).unwrap();
    let context = &result["stateContext"];
    let usage = checked_probe_usage(context, (0., 1.)).unwrap();
    let n = context["access"]["search"]["evaluations"].as_u64().unwrap();
    assert_eq!((usage.azimuth_tests, usage.orbital_azimuth_tests, usage.sun_ground_elevation_tests), (2 * n, n, n));
    assert_eq!(usage.lighting_tests, 0);
    for path in [
        "/access/geometry/angles/lemma",
        "/access/geometry/angles/site",
        "/access/geometry/lighting/sunSource",
        "/access/geometry/azimuthTests",
        "/access/geometry/orbitalAzimuthTests",
        "/access/geometry/sunGroundElevationTests",
        "/access/constraints/0/minDeg",
        "/access/constraints/2/sunSource",
    ] {
        let mut bad = context.clone();
        *bad.pointer_mut(path).unwrap() = Value::Null;
        assert!(checked_probe_usage(&bad, (0., 1.)).is_none(), "{path}");
    }
    let records = propagation_trace::capture(|| {
        e.execute("access.compute", &p).unwrap();
        for invalid in [
            json!({"type":"azimuth","endpoint":"from","minDeg":-1.}),
            json!({"type":"los","maxDeg":7.}),
            json!({"type":"sunGroundElevation","endpoint":"to","minDeg":1.,"sunSource":"analyticPreview"}),
            json!({"type":"lighting","endpoint":"to","condition":"directSun","sunSource":"de440s"}),
        ] {
            p["constraints"] = json!([sun, invalid]);
            assert!(e.execute("access.compute", &p).is_err());
        }
    });
    for name in [
        "modules::AngleFilter::parse",
        "access::angles::orbital",
        "access::Angles::value",
        "modules::AngleFilter::accepts",
        "modules::access::angle_contract",
    ] {
        let rec = records.iter().find(|r| r["function"] == name).unwrap_or_else(|| panic!("{name}"));
        assert!(!rec.to_string().contains("HiddenGround"));
    }
    for failed in [true, false] {
        assert!(records.iter().any(|r| r["function"] == "modules::AngleFilter::parse" && r["error"] == failed));
    }
}

#[test]
fn access_angles_track_round_trip_rejects_invalid_pairs() {
    let mut engine = sample();
    engine.execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":20.})).unwrap();
    let id = |name| engine.require_scenario().unwrap().object(name).unwrap().id();
    let track = json!({"fromId":id("Site"),"toId":id("ISS (ZARYA)"),"swatch":1,"visible":true,"filters":{"fromAzimuthDeg":[330.,30.],"toAzimuthDeg":[0.,360.],"lighting":{"fromGroundElevationDeg":[-18.,90.],"sunSource":"analyticPreview"}}});
    let mut p = json!({"view":{"name":"Angles","tracks":[track],"compact":false,"selected":0,"left":0.,"zoomPower":0}});
    engine.execute("timeline.set", &p).unwrap();
    let run = json!({"name":"Angles","includeTransitions":true});
    let data = engine.execute("timeline.compute", &run).unwrap();
    let c = &data["tracks"][0]["stateContext"]["access"]["constraints"];
    assert_eq!(c[0]["minDeg"], 330.);
    assert_eq!(c[1]["endpoint"], "to");
    assert_eq!(c[2]["type"], "sunGroundElevation");
    for bad in [json!({"fromAzimuthDeg":[30.]}), json!({"toAzimuthDeg":[361.,90.]}), json!({"lighting":{"fromGroundElevationDeg":[1.,-2.]}})] {
        p["view"]["tracks"][0]["filters"] = bad;
        assert!(engine.execute("timeline.set", &p).is_err());
    }
    let dir = temp_dir();
    let file = json!({"path":dir.join("angles.stkcraft")});
    engine.execute("scenario.save", &file).unwrap();
    let mut reopened = Engine::new();
    reopened.execute("scenario.load", &file).unwrap();
    assert_eq!(reopened.execute("timeline.compute", &run).unwrap(), data);
    std::fs::remove_dir_all(dir).unwrap();
}
