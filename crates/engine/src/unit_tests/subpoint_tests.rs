//! `object.subpoint` uses the body-fixed mission state for satellites and labels every result
//! with its owner body and datum.
use super::*;
use stkcraft_math::Vec3;

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn subpoint(engine: &mut Engine, name: &str, minutes: f64) -> Value {
    engine.execute("object.subpoint", &json!({"name": name, "minutes": minutes})).unwrap()
}

fn number(value: &Value, key: &str) -> f64 {
    value[key].as_f64().unwrap_or_else(|| panic!("missing {key} in {value}"))
}

/// Geodetic latitude, longitude (degrees) and height (km) of the body-fixed `object.state`.
fn geodetic_of_body_fixed(engine: &mut Engine, name: &str, minutes: f64) -> (f64, f64, f64) {
    let state = engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed", "minutes": minutes})).unwrap();
    let position = Vec3::new(number(&state, "x"), number(&state, "y"), number(&state, "z"));
    let (lat, lon, alt) = stkcraft_frames::ecef_to_geodetic(position);
    (lat.to_degrees(), lon.to_degrees(), alt)
}

fn assert_geodetic(value: &Value, expected: (f64, f64, f64), what: &str) {
    let (lat, lon, alt) = expected;
    assert!((number(value, "latDeg") - lat).abs() < 1e-9, "{what} latitude: {value} vs {expected:?}");
    assert!((number(value, "lonDeg") - lon).abs() < 1e-9, "{what} longitude: {value} vs {expected:?}");
    assert!((number(value, "altKm") - alt).abs() < 1e-9, "{what} altitude: {value} vs {expected:?}");
}

#[test]
fn earth_satellite_subpoint_matches_the_body_fixed_state_and_the_replaced_route() {
    let mut engine = sample();
    engine.execute("eop.set", &json!({"ut1MinusUtcS": 0.3, "xp": 0.2, "yp": 0.35})).unwrap();
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    for minutes in [0.0, 37.5] {
        let value = subpoint(&mut engine, &name, minutes);
        assert_eq!(value["body"], "earth");
        assert_eq!(value["datum"], "WGS84");
        let expected = geodetic_of_body_fixed(&mut engine, &name, minutes);
        assert_geodetic(&value, expected, "body-fixed state");
        let legacy = engine.require_scenario().unwrap().object_subpoint(&name, minutes).unwrap();
        assert_geodetic(&value, legacy, "replaced scenario route");
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
#[ignore = "requires STKCRAFT_ISS_PROJECT, STKCRAFT_IERS_A and STKCRAFT_CIO_DIR"]
fn zonal_potential_gradient_on_iss_itrf_grid() {
    use std::{env, path::Path};
    let mut e = Engine::new();
    e.bind_cio_directory(Path::new(&env::var_os("STKCRAFT_CIO_DIR").unwrap())).unwrap();
    e.execute("scenario.load", &json!({"path":env::var("STKCRAFT_ISS_PROJECT").unwrap()})).unwrap();
    e.execute(
        "eop.load",
        &json!({"path":env::var("STKCRAFT_IERS_A").unwrap(),
        "sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","rotationModel":stkcraft_frames::CIO_MODEL,"replace":true}),
    )
    .unwrap();
    let result = e.execute("report.preview", &json!({"kind":"lla","format":"csv","target":"ISS","sampleSeconds":240.})).unwrap();
    assert_eq!(result["stateContext"]["sources"][0]["contentSha256"], "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad");
    assert_eq!(result["samples"].as_array().unwrap().len(), 361);
    // WGS-72 as in Vallado et al. AIAA 2006-6753. The OEM supplies evaluation positions only.
    // Independent scalar potential via the Legendre recurrence and symmetric differences.
    let (gm, r0, j2, j3, j4) = (398_600.8_f64, 6378.135_f64, 1.082_616e-3, -2.53881e-6, -1.65597e-6);
    let potential = |[x, y, z]: [f64; 3]| {
        let r = x.hypot(y).hypot(z);
        let u = z / r;
        let w = r0 / r;
        let mut p = [1., u, 0., 0., 0.];
        for n in 2..=4 {
            p[n] = ((2 * n - 1) as f64 * u * p[n - 1] - (n - 1) as f64 * p[n - 2]) / (n as f64);
        }
        gm / r * (1. - j2 * w.powi(2) * p[2] - j3 * w.powi(3) * p[3] - j4 * w.powi(4) * p[4])
    };
    let mut worst = 0.0_f64;
    for i in 0..=360 {
        let state = e.execute("object.state", &json!({"name":"ISS","frame":"itrf","minutes":i*4})).unwrap();
        let pos = ["x", "y", "z"].map(|k| state[k].as_f64().unwrap());
        let vel = ["vx", "vy", "vz"].map(|k| state[k].as_f64().unwrap());
        let a = stkcraft_mathlib::formulas::orbit::j2j4_acceleration(pos, vel, gm, j2, j3, j4, r0).unwrap();
        for (n, component) in a.iter().enumerate() {
            let along = |delta| {
                let mut q = pos;
                q[n] += delta;
                potential(q)
            };
            for h in [0.5, 1.0] {
                let d = (along(-2. * h) - 8. * along(-h) + 8. * along(h) - along(2. * h)) / (12. * h);
                assert!(d.is_finite());
                worst = worst.max((d - component).abs());
            }
        }
    }
    println!("361 positions ITRF, WGS72, 5-point gradient h=0.5 and 1 km, maximum absolute component difference = {worst:e} km/s^2");
    assert!(worst < 1e-12);
}

#[test]
fn lla_fixed_station_units_pins_and_undefined_heading() {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"YARL"})).unwrap();
    // ILRS YARL approximate site coordinates, as in the ISS mission.
    e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
    e.execute("units.set", &json!({"lengthUnit":"nmi"})).unwrap();
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    let q = json!({"kind":"lla","target":"YARL","fromMinutes":-1.,"toMinutes":1.,"sampleSeconds":45.,"format":"csv"});
    let p = e.execute("object.subpoint", &json!({"name":"YARL","kinematics":true,"minutes":-1.})).unwrap();
    assert_geodetic(&p, (-29.0464, 115.3467, 0.244), "fixed station");
    let report = e.execute("report.preview", &q).unwrap();
    let model = stkcraft_modules::horizontal::contract();
    assert_eq!(p["stateContext"]["lla"]["localHorizontal"], model);
    assert_eq!(report["stateContext"]["lla"]["localHorizontal"], model);
    assert!(report["content"].as_str().unwrap().contains(&format!(
        "# localHorizontal={} packageSha256={}",
        stkcraft_modules::horizontal::MODEL,
        stkcraft_modules::releases::GEOMETRY_SHA256
    )));
    assert_eq!(report["count"], 4);
    let rows = report["samples"].as_array().unwrap();
    assert_eq!(rows.last().unwrap()["minutes"], 1.);
    assert_eq!(rows[0]["epochTai"], p["epochTai"]);
    for r in rows {
        for field in ["latRateDegS", "lonRateDegS", "altRateKmS", "horizontalSpeedKmS", "speedKmS", "subpointSpeedKmS"] {
            assert_eq!(r[field], 0., "{field}");
        }
        assert!(r.get("azimuthDeg").unwrap().is_null() && r.get("elevationDeg").unwrap().is_null());
    }
    assert_eq!(report["rows"][0][9], "");
    assert_eq!(report["rows"][0][10], "");
    assert!(report["content"].as_str().unwrap().contains("zero_default"));
    let mut pinned = q.clone();
    pinned["expectedContextSha256"] = report["stateContext"]["lla"]["contextSha256"].clone();
    assert_eq!(e.execute("report.preview", &pinned).unwrap(), report);
    pinned["sampleSeconds"] = json!(60.);
    assert!(e.execute("report.preview", &pinned).is_err());
    for (key, v) in [
        ("sampleSeconds", Value::Null),
        ("sampleSeconds", json!(0.)),
        ("sampleSeconds", json!(1e-9)),
        ("from", json!("YARL")),
        ("series", json!("rates")),
        ("expectedContextSha256", Value::Null),
        ("toMinutes", json!(-1.)),
        ("format", json!("png")),
        ("path", json!("not-written")),
    ] {
        let mut bad = q.clone();
        bad[key] = v;
        assert!(e.execute("report.preview", &bad).is_err(), "{key}");
    }
    assert!(e.execute("object.subpoint", &json!({"name":"YARL","kinematics":"true"})).is_err());
    assert!(e.execute("object.subpoint", &json!({"name":"missing","kinematics":true})).is_err());
    drop(trace);
    let logs = sink.0.lock().unwrap();
    for name in ["engine::lla::generate", "engine::lla::subpoint", "engine::MissionSnapshot::lla_state", "engine::MissionSnapshot::lla_track"] {
        let records = logs.iter().filter(|v| v["function"] == name).collect::<Vec<_>>();
        assert!(records.iter().any(|v| v["output"].is_object()), "{name}");
        assert!(records.iter().any(|v| v["error"].is_string()), "{name}");
        assert!(!records.iter().any(|v| v.to_string().contains("YARL")));
    }
}

/// Independent normal foot on the ellipsoid via a Lagrange multiplier.
/// The position is above the ellipsoid throughout the actual ISS archive.
#[cfg(not(target_arch = "wasm32"))]
fn exterior_normal(p: Vec3) -> (f64, f64, f64, Vec3) {
    let a = 6378.137_f64;
    let b = a * (1. - 1. / 298.257223563);
    let mut lo = 0.;
    let mut hi = a * p.norm();
    for _ in 0..64 {
        let k = (lo + hi) / 2.;
        let r = a * p.x.hypot(p.y) / (a * a + k);
        let z = b * p.z / (b * b + k);
        if r * r + z * z > 1. {
            lo = k;
        } else {
            hi = k;
        }
    }
    let foot = Vec3::new(p.x * a * a / (a * a + hi), p.y * a * a / (a * a + hi), p.z * b * b / (b * b + hi));
    let outward = p - foot;
    (outward.z.atan2(outward.x.hypot(outward.y)), outward.y.atan2(outward.x), outward.norm(), foot)
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
#[ignore = "requires STKCRAFT_ISS_PROJECT, STKCRAFT_IERS_A and STKCRAFT_CIO_DIR"]
fn lla_iss_cio_normal_foot_heading_and_exact_report_grid() {
    let mut e = Engine::new();
    e.bind_cio_directory(std::path::Path::new(&std::env::var_os("STKCRAFT_CIO_DIR").unwrap())).unwrap();
    e.execute("scenario.load", &json!({"path":std::env::var("STKCRAFT_ISS_PROJECT").unwrap()})).unwrap();
    let args = json!({"kind":"lla","format":"csv","target":"ISS","sampleSeconds":240.});
    assert!(e.execute("report.preview", &args).is_err());
    e.execute(
        "eop.load",
        &json!({"path":std::env::var("STKCRAFT_IERS_A").unwrap(),
        "sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","rotationModel":stkcraft_frames::CIO_MODEL,"replace":true}),
    )
    .unwrap();
    let out = e.execute("report.preview", &args).unwrap();
    let ctx = &out["stateContext"];
    assert_eq!(ctx["frame"], "itrf");
    assert_eq!(ctx["dailyEop"]["rotationModel"], stkcraft_frames::CIO_MODEL);
    assert_eq!(ctx["dailyEop"]["ut1Predicted"], true);
    assert_eq!(ctx["sources"][0]["contentSha256"], "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad");
    let samples = out["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 361);
    let fixed = e.mission_snapshot().cartesian_track("ISS", Frame::Itrf, None, 240.).unwrap();
    assert_eq!(fixed.points.len(), samples.len());
    let mut max = [0.0_f64; 7];
    let mut centric = [0.0_f64; 2];
    let mut wraps = 0;
    let mut prev = None::<f64>;
    let wrap = |v: f64| v.sin().atan2(v.cos());
    for (r, s) in samples.iter().zip(&fixed.points) {
        assert_eq!(r["epochTai"], json!(s.epoch_tai));
        assert_eq!(r["oemSample"], json!(s.oem_sample));
        let [x, y, z] = s.position_km;
        let [vx, vy, vz] = s.velocity_km_s;
        let p = Vec3::new(x, y, z);
        let v = Vec3::new(vx, vy, vz);
        let (phi, lambda, h, foot) = exterior_normal(p);
        if prev.is_some_and(|a| (a - lambda).abs() > std::f64::consts::PI) {
            wraps += 1;
        }
        prev = Some(lambda);
        // A directional derivative of the normal foot along the measured
        // Cartesian tangent, not a propagated state at a different epoch.
        let dt = 0.01;
        let a = exterior_normal(p - v * dt);
        let b = exterior_normal(p + v * dt);
        let n = (p - foot) * (1. / h);
        let east = Vec3::new(-y, x, 0.) * (1. / x.hypot(y));
        let north = n.cross(east);
        let az = v.dot(east).atan2(v.dot(north));
        let el = (v.dot(n) / v.norm()).asin();
        let rad = |k| number(r, k).to_radians();
        let foot_angles =
            (foot.z.atan2(foot.x.hypot(foot.y)) - rad("centricLatDeg")).abs().max(wrap(foot.y.atan2(foot.x) - rad("centricLonDeg")).abs());
        let foot_length = (foot.norm() - number(r, "subpointRadiusKm")).abs();
        assert!(foot_angles.is_finite() && foot_length.is_finite());
        centric[0] = centric[0].max(foot_angles);
        centric[1] = centric[1].max(foot_length);
        let errors = [
            (phi - rad("latDeg")).abs().max(wrap(lambda - rad("lonDeg")).abs()),
            (h - number(r, "altKm")).abs(),
            ((b.0 - a.0) / (2. * dt) - rad("latRateDegS")).abs().max((wrap(b.1 - a.1) / (2. * dt) - rad("lonRateDegS")).abs()),
            ((b.2 - a.2) / (2. * dt) - number(r, "altRateKmS")).abs(),
            wrap(az - rad("azimuthDeg")).abs().max((el - rad("elevationDeg")).abs()),
            ((b.3 - a.3).norm() / (2. * dt) - number(r, "subpointSpeedKmS")).abs(),
            (v.norm() - number(r, "speedKmS")).abs().max((v.cross(n).norm() - number(r, "horizontalSpeedKmS")).abs()),
        ];
        for (m, d) in max.iter_mut().zip(errors) {
            assert!(d.is_finite());
            *m = m.max(d);
        }
    }
    eprintln!("ISS CIO 361 nodes, {wraps} wraps, max differences [rad,km,rad/s,km/s,rad,km/s,km/s] {max:?}");
    eprintln!("ISS CIO subpoint centric angles and radius [rad,km] {centric:?}");
    assert!(centric[0] < 1e-12 && centric[1] < 1e-8);
    assert!(wraps > 0);
    for (m, limit) in max.into_iter().zip([1e-12, 1e-8, 1e-10, 1e-8, 1e-12, 1e-8, 1e-10]) {
        assert!(m < limit, "{m}");
    }
    // Also differentiate positions at actual adjacent epochs. Average
    // forward and backward fourth-order slopes to allow C1 OEM joins.
    let measurement = e.mission_snapshot();
    let mut rates = [0_f64; 3];
    for r in samples.iter().skip(1).take(samples.len() - 2) {
        let t = number(r, "minutes");
        let sample = |j: f64| exterior_normal(measurement.mission_state("ISS", Frame::Itrf, t + j / 60.).unwrap().position);
        let lambda = sample(0.).1;
        let at = |j: f64| {
            let (phi, lon, h, p) = sample(j);
            [phi, wrap(lon - lambda), h, p.x, p.y, p.z]
        };
        let mut d = [0.; 6];
        for (seconds, weight) in [(1., 48.), (2., -36.), (3., 16.), (4., -3.)] {
            for ((s, a), b) in d.iter_mut().zip(at(seconds)).zip(at(-seconds)) {
                *s += weight * (a - b) / 24.;
            }
        }
        let err = [
            (d[0] - number(r, "latRateDegS").to_radians()).abs().max((d[1] - number(r, "lonRateDegS").to_radians()).abs()),
            (d[2] - number(r, "altRateKmS")).abs(),
            (Vec3::new(d[3], d[4], d[5]).norm() - number(r, "subpointSpeedKmS")).abs(),
        ];
        for (m, v) in rates.iter_mut().zip(err) {
            assert!(v.is_finite());
            *m = m.max(v);
        }
    }
    eprintln!("ISS CIO interior epochs, 1 s differencing [rad/s,km/s,km/s] {rates:?}");
    for (m, limit) in rates.into_iter().zip([1e-9, 1e-7, 1e-7]) {
        assert!(m < limit, "{m}");
    }
    check_projection(ctx, "kinematic", &["frames.geodetic.inverse", "frames.geodetic.motion"], true);
    for i in [0, 180, 360] {
        let basic = subpoint(&mut e, "ISS", number(&samples[i], "minutes"));
        let basic_ctx = &basic["stateContext"];
        check_projection(basic_ctx, "inverse", &["frames.geodetic.inverse"], true);
        assert_eq!(basic_ctx["dailyEop"]["rotationModel"], stkcraft_frames::CIO_MODEL);
        assert_eq!(basic_ctx["dailyEop"]["ut1Predicted"], true);
        assert_eq!(basic_ctx["sources"][0]["oemSample"], samples[i]["oemSample"]);
        for field in ["latDeg", "lonDeg", "altKm", "epochTai"] {
            assert_eq!(basic[field], samples[i][field]);
        }
        let p = e.execute("object.subpoint", &json!({"name":"ISS","minutes":samples[i]["minutes"],"kinematics":true})).unwrap();
        for (key, v) in samples[i].as_object().unwrap() {
            assert_eq!(p[key], *v, "{key}");
        }
    }
}

#[test]
fn earth_elements_get_a_subpoint_from_the_verified_gm() {
    let mut engine = sample();
    let dir = std::env::temp_dir().join(format!("stkcraft-subpoint-gm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pck = dir.join("earth-gm.tpc");
    let pck_bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
    std::fs::write(&pck, pck_bytes).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399, "path":pck, "sha256":format!("{:x}", Sha256::digest(pck_bytes)), "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
        "semiMajorAxisKm":7000.0, "eccentricity":0.001, "inclinationDeg":51.6, "raanDeg":10.0, "argPerigeeDeg":20.0, "trueAnomalyDeg":30.0});
    engine.execute("object.create.satellite", &json!({"name":"ELEMENTS", "body":"earth", "orbit": orbit})).unwrap();
    let value = subpoint(&mut engine, "ELEMENTS", 3.0);
    let expected = geodetic_of_body_fixed(&mut engine, "ELEMENTS", 3.0);
    assert_geodetic(&value, expected, "element satellite");
    // Height above WGS84 for a 7000 km orbit with e = 0.001.
    assert!((590.0..650.0).contains(&number(&value, "altKm")), "{value}");
    assert!(engine.require_scenario().unwrap().object_subpoint("ELEMENTS", 3.0).is_err(), "the replaced route had no verified GM");
    std::fs::remove_dir_all(dir).unwrap();
}

fn check_projection(context: &Value, method: &str, ids: &[&str], rotation: bool) {
    let g = &context["geodetic"];
    assert_eq!(g["method"], method);
    assert_eq!(g["earthRotationRequired"], rotation);
    assert_eq!(g["algorithmStatus"], if ids.is_empty() { "notApplicable" } else { "unproved" });
    let formulas = g["formulas"].as_array().unwrap();
    assert_eq!(formulas.len(), ids.len());
    let proofs = stkcraft_mathlib::evidence::records().unwrap();
    for (id, row) in ids.iter().zip(formulas) {
        assert_eq!(row["id"], *id);
        let proof = proofs.iter().find(|p| p.formula_id == *id).unwrap();
        assert_eq!(row["inputsSha256"], proof.inputs_sha256);
    }
}

#[test]
fn subpoint_contract_axis_and_site_do_not_invent_a_satellite_projection() {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"axis"})).unwrap();
    e.execute("object.create.facility", &json!({"body":"earth","name":"Pole","lat":90.,"lon":90.,"height":0.})).unwrap();
    e.execute("object.create.sensor", &json!({"name":"Mounted","parent":"Pole","halfAngleDeg":10.,"azDeg":0.,"elDeg":0.})).unwrap();
    assert!(e.execute("object.subpoint", &json!({"name":"Pole","minutes":f64::MAX})).is_err());
    let sink = Arc::new(TraceCapture::default());
    let trace = stkcraft_trace::install(sink.clone());
    let basic = subpoint(&mut e, "Pole", 0.);
    assert_eq!(basic["lonDeg"], 90.);
    assert_eq!(basic["longitudeDefined"], false);
    assert_eq!(basic["stateContext"]["geodetic"]["axisLongitude"], "stored");
    check_projection(&basic["stateContext"], "stored", &[], false);
    let mounted = e.execute("object.subpoint", &json!({"name":"Mounted","kinematics":true})).unwrap();
    assert_eq!(mounted["longitudeDefined"], false);
    assert!(mounted["lonDeg"].is_null() && mounted["lonRateDegS"].is_null());
    assert!(mounted["azimuthDeg"].is_null() && mounted["latRateDegS"].is_null());
    for (path, invalid) in
        [("/frame", json!("icrf")), ("/sources", json!([])), ("/sources/0/ownerNaifId", json!(499)), ("/sources/0/kind", json!("tle"))]
    {
        let mut ctx = basic["stateContext"].clone();
        ctx.as_object_mut().unwrap().remove("geodetic");
        *ctx.pointer_mut(path).unwrap() = invalid;
        assert!(geodetic_evidence(&mut ctx, GeodeticMethod::Stored).is_err());
        assert!(ctx.get("geodetic").is_none());
    }
    drop(trace);
    let logs = sink.0.lock().unwrap();
    let rows = logs.iter().filter(|v| v["function"] == "engine::geodetic_evidence").collect::<Vec<_>>();
    assert!(rows.iter().any(|v| v["output"]["method"] == "kinematic"));
    assert!(rows.iter().any(|v| v["error"].is_string()));
    assert!(rows.iter().all(|v| !v.to_string().contains("Mounted")));
    assert!(logs.iter().any(|v| v["function"] == "engine::formula_reference" && v["output"]["inputs_sha256"].is_string()));
    drop(logs);
    let id = &basic["stateContext"]["sources"][0];
    let mount = &mounted["stateContext"]["sources"][0];
    assert_eq!(mount["positionSourceId"], id["objectId"]);
    assert_ne!(mount["objectId"], id["objectId"]);
    assert_eq!(mount["inputSha256"], id["inputSha256"]);
    let ids = ["frames.geodetic.wgs84", "frames.geodetic.inverse", "frames.geodetic.motion"];
    check_projection(&mounted["stateContext"], "kinematic", &ids, false);
    let q = json!({"kind":"lla","target":"Pole","fromMinutes":0.,"toMinutes":1.,"sampleSeconds":60.,"format":"csv"});
    let report = e.execute("report.preview", &q).unwrap();
    check_projection(&report["stateContext"], "kinematic", &ids, false);
    for f in report["stateContext"]["geodetic"]["formulas"].as_array().unwrap() {
        let text = report["content"].as_str().unwrap();
        assert!(text.contains(f["id"].as_str().unwrap()) && text.contains(f["inputsSha256"].as_str().unwrap()));
    }
    assert_eq!(report["rows"][0][4], "");
    let mut old = report["stateContext"].clone();
    old.as_object_mut().unwrap().remove("geodetic");
    let original = old["lla"].as_object_mut().unwrap().remove("contextSha256").unwrap();
    let mut digest = Sha256::new();
    digest.update(serde_json::to_vec(&old).unwrap());
    for row in report["samples"].as_array().unwrap() {
        digest.update(serde_json::to_vec(&(&row["epochTai"], Value::Null)).unwrap());
    }
    let stale = format!("{:x}", digest.finalize());
    assert_ne!(original, stale);
    let mut stale_request = q;
    stale_request["expectedContextSha256"] = json!(stale);
    assert!(matches!(e.execute("report.preview", &stale_request), Err(EngineError::StaleAnalysis)));
}

#[test]
fn surface_sites_return_their_stored_coordinates_with_owner_and_datum() {
    let mut engine = sample();
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"EARTH-BASE", "lat":35.0, "lon":-116.0, "height":1.0})).unwrap();
    engine.execute("object.create.target", &json!({"name":"MARS-SITE", "body":"mars", "lat":10.0, "lon":20.0, "height":0.5})).unwrap();
    let earth = subpoint(&mut engine, "EARTH-BASE", 0.0);
    assert_eq!((number(&earth, "latDeg"), number(&earth, "lonDeg"), number(&earth, "altKm")), (35.0, -116.0, 1.0));
    assert_eq!(earth["body"], "earth");
    assert_eq!(earth["datum"], "WGS84");
    assert!(engine.execute("object.subpoint", &json!({"name":"MARS-SITE","kinematics":true})).is_err());
    assert!(engine.execute("report.preview", &json!({"target":"MARS-SITE","kind":"lla"})).is_err());
    let mars = subpoint(&mut engine, "MARS-SITE", 0.0);
    assert_eq!((number(&mars, "latDeg"), number(&mars, "lonDeg"), number(&mars, "altKm")), (10.0, 20.0, 0.5));
    assert_eq!(mars["body"], "mars");
    assert_eq!(mars["datum"], "reference ellipsoid");
    check_projection(&mars["stateContext"], "stored", &[], false);
    assert_eq!(mars["stateContext"]["originNaifId"], 499);
    assert_eq!(mars["stateContext"]["geodetic"]["datum"], mars["datum"]);
}

#[derive(Default)]
struct TraceCapture(std::sync::Mutex<Vec<Value>>);

impl stkcraft_trace::Sink for TraceCapture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

#[test]
fn unsupported_subpoints_are_refused_and_traced_without_names() {
    let mut engine = sample();
    let name = engine.require_scenario().unwrap().satellites[0].name.clone();
    engine
        .execute(
            "object.create.satellite",
            &json!({"name": "MARS-ORBITER", "body": "mars", "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0,
            "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf",
            "dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 10.0}}),
        )
        .unwrap();
    engine.execute("object.create.satellite", &json!({"name":"EARTH-PROBE", "body":"earth", "spkTarget":-42})).unwrap();
    engine.execute("object.create.facility", &json!({"body": "earth", "name":"STATION", "lat":10.0, "lon":20.0, "height":0.5})).unwrap();
    engine.execute("object.create.sensor", &json!({"name":"SENSOR", "parent":"STATION", "halfAngleDeg":10.0, "azDeg":0.0, "elDeg":0.0})).unwrap();
    let sink = std::sync::Arc::new(TraceCapture::default());
    let guard = stkcraft_trace::install(sink.clone());
    subpoint(&mut engine, &name, 0.0);
    let mars = engine.execute("object.subpoint", &json!({"name":"MARS-ORBITER"})).unwrap_err().to_string();
    let spk = engine.execute("object.subpoint", &json!({"name":"EARTH-PROBE"})).unwrap_err().to_string();
    assert!(engine.execute("object.subpoint", &json!({"name":"SENSOR"})).is_err());
    let sensor = engine.execute("object.subpoint", &json!({"name":"SENSOR","kinematics":true})).unwrap();
    let station = engine.execute("object.subpoint", &json!({"name":"STATION","kinematics":true})).unwrap();
    assert_eq!(sensor["latDeg"], station["latDeg"]);
    assert_eq!(sensor["stateContext"]["sources"][0]["positionSourceId"], station["stateContext"]["sources"][0]["objectId"]);
    assert!(engine.execute("object.subpoint", &json!({"name":"NOPE"})).is_err());
    drop(guard);
    assert!(mars.contains("only for Earth-owned satellites"), "{mars}");
    assert!(spk.contains("SPK"), "{spk}");
    let records = sink.0.lock().unwrap();
    let traced: Vec<_> = records.iter().filter(|record| record["function"] == "engine::cmd_object_subpoint").collect();
    assert!(traced.iter().any(|record| record["output"]["body"] == "earth" && record["input"]["object_kind"] == "satellite"));
    assert!(traced.iter().any(|record| record["error_class"].is_string() && record["input"]["object_kind"] == "sensor"));
    assert!(traced.iter().any(|record| record["error_class"].is_string() && record["input"]["object_kind"].is_null()));
    for record in &traced {
        let text = record.to_string();
        for secret in [name.as_str(), "MARS-ORBITER", "EARTH-PROBE", "SENSOR", "NOPE"] {
            assert!(!text.contains(secret), "object name in trace: {text}");
        }
    }
}
