//! Near-peak access stress test on a pinned NASA ISS OEM. The reference uses
//! the same Earth-fixed positions, but no production AER or event logic.
use serde_json::{Value, json};
use stkcraft_engine::Engine;
use stkcraft_frames::Frame;

const SITES: [(&str, f64, f64, f64); 3] =
    [("YARL", -29.0464, 115.3467, 0.244), ("GRZL", 47.0671, 15.4933, 0.5394), ("GODL", 39.0206, -76.82770, 0.019184)];

type Check<T> = Result<T, Box<dyn std::error::Error>>;

fn mission() -> Check<Engine> {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"ISS"}))?;
    e.execute("scenario.set", &json!({"epoch":"2026-12-18T12:00:00Z","startMinutes":0.,"stopMinutes":1440.}))?;
    e.execute(
        "object.import.oem",
        &json!({"name":"ISS","path":std::env::var("STKCRAFT_ISS_OEM_XML")?,
        "sha256":"d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad",
        "missingInterpolation":{"method":"HERMITE","degree":3}}),
    )?;
    e.execute(
        "eop.load",
        &json!({"path":std::env::var("STKCRAFT_IERS_A")?,
        "sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}),
    )?;
    for (name, lat, lon, height) in SITES {
        e.execute("object.create.facility", &json!({"name":name,"lat":lat,"lon":lon,"height":height,"body":"earth"}))?;
    }
    Ok(e)
}

struct Peak {
    center: f64,
    threshold: f64,
    rise: f64,
    set: f64,
}

fn reference(e: &Engine, site: &str, lat: f64, lon: f64, target: &str, common_deg: Option<f64>) -> Check<Vec<Peak>> {
    let snapshot = e.mission_snapshot();
    let fixed = snapshot.mission_state(site, Frame::Ecef, 0.)?.position;
    let (s, c) = lat.to_radians().sin_cos();
    let (sl, cl) = lon.to_radians().sin_cos();
    let elevation = |m: f64| -> Check<f64> {
        let p = snapshot.mission_state(target, Frame::Ecef, m)?.position - fixed;
        // Ellipsoid normal in ECEF. No velocities, ENU matrix or rate estimates.
        let up = c * cl * p.x + c * sl * p.y + s * p.z;
        Ok((up / p.x.hypot(p.y).hypot(p.z)).asin().to_degrees())
    };
    let grid: Vec<_> = (0..=1440).map(|i| elevation(f64::from(i))).collect::<Check<_>>()?;
    let mut result = Vec::new();
    for (i, row) in grid.windows(3).enumerate() {
        let [left, middle, right] = row else { continue };
        if *middle <= 0. || middle <= left || middle <= right {
            continue;
        }
        let (mut a, mut b) = (i as f64, i as f64 + 2.);
        for _ in 0..56 {
            let x = a + (b - a) / 3.;
            let y = b - (b - a) / 3.;
            if elevation(x)? > elevation(y)? {
                b = y;
            } else {
                a = x;
            }
        }
        let peak = a.midpoint(b);
        let maximum = elevation(peak)?;
        let threshold = common_deg.unwrap_or((maximum * 100_000.).floor() / 100_000.);
        if maximum <= threshold {
            continue;
        }
        let radius = if common_deg.is_some() { 10. } else { 5. };
        // Do not put the peak on the solver's grid by centering on it.
        let center = peak.floor();
        let root = |mut outside: f64| -> Check<f64> {
            let mut inside = peak;
            assert!(elevation(outside)? < threshold && elevation(inside)? > threshold);
            for _ in 0..32 {
                let t = inside.midpoint(outside);
                if elevation(t)? > threshold {
                    inside = t;
                } else {
                    outside = t;
                }
            }
            assert!((outside - inside).abs() * 60. < 1e-6);
            Ok(outside.midpoint(inside))
        };
        result.push(Peak { center, threshold, rise: root(center - radius)?, set: root(center + radius)? });
    }
    Ok(result)
}

fn query(from: &str, to: &str, p: &Peak, step: f64) -> Value {
    json!({"from":from,"to":to,"startMinutes":p.center-5.,"stopMinutes":p.center+5.,
        "constraints":[{"type":"minElevation","minElevationDeg":p.threshold}],"stepSeconds":step,"toleranceSeconds":0.001})
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn near_peak_events_match_position_only_roots() {
    let mut e = mission().unwrap();
    let mut cases = Vec::new();
    for (site, lat, lon, _) in SITES {
        let peaks = reference(&e, site, lat, lon, "ISS", None).unwrap();
        assert_eq!(peaks.len(), 6);
        for p in peaks {
            println!("P2T_PEAK {site} {} {} {} {}", p.center, p.threshold, p.rise, p.set);
            cases.push((site, p));
        }
    }
    let mut ok = true;
    for step in [300., 60., 30., 5., 1.] {
        let (mut missed, mut extra, mut split, mut matched, mut worst_s) = (0, 0, 0, 0, 0_f64);
        let mut evaluations = 0;
        for (site, p) in &cases {
            let row = e.execute("access.compute", &query(site, "ISS", p, step)).unwrap();
            evaluations += row["stateContext"]["access"]["search"]["evaluations"].as_u64().unwrap();
            let mut hits = 0;
            for window in row["windows"].as_array().unwrap() {
                let a = window["startMinutes"].as_f64().unwrap();
                let b = window["endMinutes"].as_f64().unwrap();
                if a < p.set && b > p.rise {
                    hits += 1;
                    worst_s = worst_s.max(60. * (a - p.rise).abs().max((b - p.set).abs()));
                } else {
                    extra += 1;
                }
            }
            match hits {
                0 => missed += 1,
                1 => matched += 1,
                _ => split += 1,
            }
        }
        // One independent reference interval per query precludes a merge.
        println!("P2T_SEARCH {step} matched={matched} missed={missed} extra={extra} split={split} worst_s={worst_s} evaluations={evaluations}");
        ok &= matched == cases.len() && extra == 0 && worst_s <= 0.001;
    }
    assert!(ok, "near-peak access discrepancy");
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_nadir_cone_edges_match_independent_ellipsoid_normals() {
    let mut e = mission().unwrap();
    // Test aperture only. No physical instrument is assumed for this OEM.
    e.execute("object.create.sensor", &json!({"name":"Nadir","parent":"ISS","halfAngleDeg":60.,"azDeg":0.,"elDeg":-90.})).unwrap();
    let (site, lat, lon, _) = SITES[0];
    let access=e.execute("access.compute",&json!({"from":"Nadir","to":site,"constraints":["los"],"startMinutes":233.,"stopMinutes":251.,"stepSeconds":60.,"toleranceSeconds":0.001})).unwrap();
    assert_eq!(access["count"], 1);
    let a = &access["stateContext"]["access"];
    let g = &a["geometry"];
    assert_eq!(g["conicTests"], a["search"]["evaluations"]);
    assert_eq!(g["lineOfSightTests"], a["search"]["evaluations"]);
    // The name is not a pointing model. This instrument has a fixed elevation.
    assert_eq!(g["nadirEvaluations"], 0);
    let rows = g["formulas"].as_array().unwrap();
    assert!(rows.iter().any(|r| r["id"] == "sensor.fov.conic"));
    assert!(!rows.iter().any(|r| r["id"] == "sensor.pointing.nadir"));
    let mission = e.mission_snapshot();
    let ground = mission.mission_state(site, Frame::Ecef, 242.).unwrap().position;
    let (sl, cl) = lat.to_radians().sin_cos();
    let (sn, cn) = lon.to_radians().sin_cos();
    let inside = |m| {
        let p = mission.mission_state("ISS", Frame::Ecef, m).unwrap().position;
        let r = p.x.hypot(p.y);
        let d = p - ground;
        let above = cl * cn * d.x + cl * sn * d.y + sl * d.z > 0.;
        // Independently project the spacecraft onto the WGS84 ellipsoid
        // by solving the closest-point Lagrange multiplier in km².
        let a2 = stkcraft_math::WGS84_A_KM.powi(2);
        let b2 = a2 * (1. - stkcraft_math::WGS84_F).powi(2);
        let (mut lo, mut hi) = (0_f64, r.hypot(p.z) * a2.sqrt());
        for _ in 0..60 {
            let t = lo.midpoint(hi);
            if a2 * (r / (t + a2)).powi(2) + b2 * (p.z / (t + b2)).powi(2) > 1. {
                lo = t;
            } else {
                hi = t;
            }
        }
        let t = lo.midpoint(hi);
        let normal = stkcraft_math::Vec3::new(p.x / (t + a2), p.y / (t + a2), p.z / (t + b2));
        // Both vectors are reversed. The aperture boundary is cos(60°).
        above && d.dot(normal) >= 0.5 * d.norm() * normal.norm()
    };
    for (edge, field, mut outside) in [("start", "startMinutes", 233.), ("stop", "endMinutes", 251.)] {
        let mut center = 242.0_f64;
        assert!(inside(center) && !inside(outside));
        for _ in 0..32 {
            let t = center.midpoint(outside);
            if inside(t) {
                center = t;
            } else {
                outside = t;
            }
        }
        assert!((center - outside).abs() * 60. < 1e-6);
        let root = center.midpoint(outside);
        let actual = access["windows"][0][field].as_f64().unwrap();
        let error_s = (actual - root).abs() * 60.;
        println!("P2U_EDGE {edge} {actual} {root} {error_s}");
        assert!(error_s <= 0.001);
        assert_eq!(access["stateContext"]["access"]["events"][0][edge]["failedConditions"], json!(["fromFov"]));
    }
}

#[test]
fn vallado_ground_masks_apply_at_either_endpoint_and_sensor_mount() {
    // Vallado et al., AIAA 2006-6753 Rev 3, Appendix D, case 00005.
    // Zero-default Earth orientation for the geometry regression only.
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"Vallado"})).unwrap();
    e.execute("scenario.set", &json!({"epoch":"2000-06-27T18:50:19.733568Z"})).unwrap();
    e.execute(
        "object.create.satellite",
        &json!({
            "name":"Vanguard","body":"earth",
            "line1":"1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753",
            "line2":"2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667"
        }),
    )
    .unwrap();
    let (site, lat, lon, height) = SITES[0];
    e.execute("object.create.facility", &json!({"name":site,"body":"earth","lat":lat,"lon":lon,"height":height})).unwrap();
    // Zenith hemisphere is a test constraint on the real orbit, not a claim about a station's hardware.
    e.execute("object.create.sensor", &json!({"name":"Zenith","parent":site,"halfAngleDeg":90.,"azDeg":0.,"elDeg":90.})).unwrap();
    let peaks = reference(&e, site, lat, lon, "Vanguard", None).unwrap();
    assert!(!peaks.is_empty());
    for p in peaks {
        e.execute("facility.set", &json!({"name":site,"elevationMaskDeg":p.threshold})).unwrap();
        for (from, to, mask) in
            [(site, "Vanguard", "fromMask"), ("Vanguard", site, "toMask"), ("Zenith", "Vanguard", "fromMask"), ("Vanguard", "Zenith", "toMask")]
        {
            let mut req = query(from, to, &p, 60.);
            req["constraints"] = json!([]);
            let row = e.execute("access.compute", &req).unwrap();
            assert_eq!(row["count"], 1, "{from} -> {to} at {} min", p.center);
            for (field, event, root) in [("startMinutes", "start", p.rise), ("endMinutes", "stop", p.set)] {
                assert!((row["windows"][0][field].as_f64().unwrap() - root).abs() * 60. <= 0.001);
                assert_eq!(row["stateContext"]["access"]["events"][0][event]["failedConditions"], json!([mask]));
            }
        }
    }
}

/// ILRS approximate station coordinates. Source URLs and height assumption in P2ab.
#[test]
#[ignore = "requires pinned NASA ISS OEM XML and IERS finals2000A"]
fn iss_coincidence_counts_members_once_and_matches_pairwise_intersections() -> Check<()> {
    let mut e = mission()?;
    for (name, lat, lon, height) in [("ZIML", 46.8772, 7.4652, 0.9512), ("MATM", 40.6486, 16.7046, 0.5369)] {
        e.execute("object.create.facility", &json!({"name":name,"lat":lat,"lon":lon,"height":height,"body":"earth"}))?;
    }
    e.execute("access.settings", &json!({"stepSeconds":60.,"toleranceSeconds":0.001}))?;
    let scene = e.require_scenario()?;
    let [iss, g, z, m] = ["ISS", "GRZL", "ZIML", "MATM"].map(|n| scene.object(n).unwrap().id());
    let mut tracks = vec![];
    for (i, from) in [g, z, m, m].into_iter().enumerate() {
        let filters = if i == 3 { json!({"los":true,"minElevationDeg":5.}) } else { json!({"los":true}) };
        tracks.push(json!({"fromId":from,"toId":iss,"filters":filters,"visible":i!=1,"swatch":i}));
    }
    let save = |t: &[Value]| json!({"view":{"name":"Europe","tracks":t,"compact":true,"selected":0,"left":0.,"zoomPower":0}});
    e.execute("timeline.set", &save(&tracks))?;
    let query = |n| json!({"name":"Europe","anchorId":iss,"minimumObjects":n});
    let plain = e.execute("timeline.compute", &json!({"name":"Europe"}))?;
    let baseline = &plain["intervalReport"];
    assert!(baseline.get("coincidence").is_none());
    let result = e.execute("timeline.compute", &query(2))?;
    let mut report = result["intervalReport"].clone();
    let c = report.as_object_mut().unwrap().remove("coincidence").unwrap();
    assert_eq!(&report, baseline);
    assert_eq!(c["anchorRole"], "to");
    assert_eq!(c["anchorId"], iss);
    assert_eq!(c["memberIds"], json!([g, z, m]));
    assert_eq!(c["minimumObjects"], 2);
    let pairs = |row: &Value| {
        row["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["startMinutes"].as_f64().unwrap(), r["endMinutes"].as_f64().unwrap()))
            .collect::<Vec<_>>()
    };
    // Direct Cartesian intersections and interval union, independent of the edge sweep.
    let rows: Vec<_> = plain["tracks"].as_array().unwrap().iter().map(pairs).collect();
    // Re-solve each horizon crossing by bisection of the ellipsoid-normal
    // elevation. This shares the ECEF source, not access event logic.
    let mut max_error_s = 0_f64;
    let mut edges = 0;
    for (spans, (site, lat, lon, mask)) in rows.iter().zip([
        ("GRZL", 47.0671, 15.4933, 0.),
        ("ZIML", 46.8772, 7.4652, 0.),
        ("MATM", 40.6486, 16.7046, 0.),
        ("MATM", 40.6486, 16.7046, 5.),
    ]) {
        let roots = reference(&e, site, lat, lon, "ISS", Some(mask))?;
        assert_eq!(spans.len(), roots.len(), "{site} mask {mask}");
        for (&(a, b), root) in spans.iter().zip(roots) {
            for delta in [a - root.rise, b - root.set] {
                max_error_s = max_error_s.max(delta.abs() * 60.);
                edges += 1;
            }
        }
    }
    println!("ISS_SOURCE_BOUNDARIES {edges} max_difference_seconds={max_error_s}");
    assert!(max_error_s <= 0.001);
    let union = |distinct: bool| {
        let mut spans = vec![];
        for (i, a) in rows.iter().enumerate() {
            for (j, b) in rows.iter().enumerate().skip(i + 1) {
                if distinct && tracks[i]["fromId"] == tracks[j]["fromId"] {
                    continue;
                }
                for &(x, y) in a {
                    for &(p, q) in b {
                        if x.max(p) < y.min(q) {
                            spans.push((x.max(p), y.min(q)));
                        }
                    }
                }
            }
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = vec![];
        for (a, b) in spans {
            if let Some(last) = merged.last_mut().filter(|w| a <= w.1) {
                last.1 = last.1.max(b);
            } else {
                merged.push((a, b));
            }
        }
        merged
    };
    let expected = union(true);
    assert!(!expected.is_empty());
    let naive = union(false);
    assert_ne!(expected, naive);
    println!("ISS_COUNTING_TRACKS {}", naive.iter().map(|(a, b)| (b - a) * 60.).sum::<f64>());
    assert_eq!(pairs(&c), expected);
    let clock = e.require_scenario()?;
    let tick = |t: f64| clock.time_at(t).unwrap().tai_nanoseconds();
    let total: i128 = expected.iter().map(|&(a, b)| tick(b) - tick(a)).sum();
    let naive_ns: i128 = naive.iter().map(|&(a, b)| tick(b) - tick(a)).sum();
    assert!(naive_ns > total);
    assert_eq!(c["totalNs"], total.to_string());
    assert_eq!(c["totalSeconds"], total as f64 / 1e9);
    println!("ISS_OVERLAP ns={total} excess_ns={}", naive_ns - total);
    println!("ISS_CONCURRENT {c}");
    let one = e.execute("timeline.compute", &query(1))?;
    assert_eq!(one["intervalReport"]["coincidence"]["windows"], baseline["any"]["windows"]);
    assert_ne!(one["intervalReport"]["coincidence"]["contextSha256"], c["contextSha256"]);
    tracks.reverse();
    for t in &mut tracks {
        t["visible"] = json!(true);
    }
    e.execute("timeline.set", &save(&tracks))?;
    assert_eq!(e.execute("timeline.compute", &query(2))?["intervalReport"], result["intervalReport"]);
    for params in [
        query(0),
        query(4),
        json!({"name":"Europe","minimumObjects":2}),
        json!({"name":"Europe","anchorId":iss}),
        json!({"name":"Europe","anchorId":g,"minimumObjects":1}),
        json!({"name":"Europe","anchorId":iss,"minimumObjects":1.5}),
        json!({"name":"Europe","anchorId":u64::MAX,"minimumObjects":1}),
    ] {
        assert!(e.execute("timeline.compute", &params).is_err());
    }
    tracks[0]["fromId"] = json!(iss);
    tracks[0]["toId"] = json!(m);
    e.execute("timeline.set", &save(&tracks))?;
    assert!(e.execute("timeline.compute", &query(2)).is_err());
    Ok(())
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn cartesian_track_j2000_oem_nodes_and_fixed_velocity_differences() -> Check<()> {
    use std::io::Read;
    let e = mission()?;
    let mut raw = String::new();
    std::fs::File::open(std::env::var("STKCRAFT_ISS_OEM_XML")?)?.take(2_902_379).read_to_string(&mut raw)?;
    assert_eq!(raw.len(), 2_902_378);
    let oem = stkcraft_formats::ccsds::parse_oem_xml(&raw)?;
    let segment = &oem.segments[0];
    assert_eq!(segment.ref_frame, "EME2000");
    let mission = e.mission_snapshot();
    let orbit = mission.cartesian_track("ISS", Frame::J2000, Some((0., 1440.)), 240.)?;
    assert_eq!(orbit.points.len(), 361);
    let mut peak = [0_f64; 2];
    for (i, p) in orbit.points.iter().enumerate() {
        let w = p.oem_sample.ok_or("missing sample evidence")?;
        assert_eq!((w.segment_index, w.window_start, w.window_size), (0, i, 1));
        let original = &segment.states[i];
        for k in 0..3 {
            peak[0] = peak[0].max((p.position_km[k] - original.position[k]).abs());
            peak[1] = peak[1].max((p.velocity_km_s[k] - original.velocity[k]).abs());
        }
    }
    println!("EME2000 361 nodes, max component |delta| km and km/s {peak:?}");
    // Round trip through the constant bias matrix. Test floating point
    // consistency only, not the external accuracy of either set of axes.
    assert!(peak[0] < 1e-9 && peak[1] < 1e-12);
    let track = mission.cartesian_track("ISS", Frame::Ecef, Some((233., 251.)), 37.)?;
    let mut worst = 0.0_f64;
    for p in &track.points {
        // Differentiate positions without using the reported velocity.
        let h = 0.25;
        let at = |n: f64| mission.mission_state("ISS", Frame::Ecef, p.minutes + n * h / 60.).map(|s| s.position);
        let diff = (at(-2.)? - at(2.)? + (at(1.)? - at(-1.)?) * 8.) * (1. / (12. * h));
        for (estimated, reported) in [diff.x, diff.y, diff.z].into_iter().zip(p.velocity_km_s) {
            worst = worst.max((estimated - reported).abs());
        }
    }
    println!("ECEF {} epochs, max component |delta| {worst:e} km/s", track.points.len());
    assert!(worst < 1e-6);
    Ok(())
}

#[test]
#[ignore = "requires the pinned STKCRAFT_IERS_A and STKCRAFT_ISS_OEM_XML"]
fn cartesian_track_iss_analysis_period_matches_orbit_and_fixed_states() -> Check<()> {
    let mut e = mission()?;
    e.execute("scenario.set", &json!({"startMinutes":233.,"stopMinutes":251.}))?;
    let track = e.execute("propagate.track", &json!({"name":"ISS","sampleSeconds":37.}))?;
    let report = e.execute("report.preview", &json!({"kind":"orbit","target":"ISS","sampleSeconds":37.}))?;
    let points = track["points"].as_array().ok_or("missing points")?;
    assert_eq!(points.len(), 31);
    assert_eq!(points.len(), report["samples"].as_array().ok_or("missing rows")?.len());
    assert_eq!(points[0]["minutes"], 233.);
    assert_eq!(points[30]["minutes"], 251.);
    assert_eq!(points[30]["epochTai"]["seconds"], 850925465);
    let ctx = &track["stateContext"];
    assert_eq!(ctx["frame"], "icrf");
    assert_eq!(ctx["dailyEop"]["used"], false);
    assert_eq!(ctx["startTai"], points[0]["epochTai"]);
    assert_eq!(ctx["stopTai"], points[30]["epochTai"]);
    assert_eq!(ctx["track"]["velocityUnit"], "km/s");
    assert_eq!(ctx["track"]["positionUnit"], "km");
    assert_eq!(ctx["track"]["sampleSeconds"], 37.);
    for (i, p) in points.iter().enumerate() {
        for k in ["minutes", "positionKm", "velocityKmS"] {
            assert_eq!(p[k], report["samples"][i][k]);
        }
        assert_eq!(p["oemSample"]["windowSize"], 2);
        assert_eq!(p["oemSample"]["userSelected"], true);
    }
    let fixed = e.execute("propagate.track", &json!({"name":"ISS","frame":"ecef","sampleSeconds":37.,"fromMinutes":233.,"toMinutes":251.}))?;
    assert_eq!(fixed["stateContext"]["dailyEop"]["used"], true);
    assert_eq!(fixed["stateContext"]["dailyEop"]["polarPredicted"], true);
    for p in fixed["points"].as_array().ok_or("missing fixed samples")? {
        let s = e.execute("object.state", &json!({"name":"ISS","minutes":p["minutes"],"frame":"ecef"}))?;
        assert_eq!(p["epochTai"], s["epochTai"]);
        assert_eq!(p["oemSample"], s["stateContext"]["sources"][0]["oemSample"]);
        assert_eq!(p["positionKm"], json!([s["x"], s["y"], s["z"]]));
        assert_eq!(p["velocityKmS"], json!([s["vx"], s["vy"], s["vz"]]));
    }
    Ok(())
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn range_rate_bands_follow_position_only_crossings_and_replay_layers() {
    let reference = mission().unwrap();
    let snapshot = reference.mission_snapshot();
    let ground = snapshot.mission_state("YARL", Frame::Ecef, 242.).unwrap().position;
    // Differentiate distances from positions alone. No velocity, production
    // rate function or access solver participates in reference discovery.
    let distance = |t| {
        let p = snapshot.mission_state("ISS", Frame::Ecef, t).unwrap().position - ground;
        p.x.hypot(p.y).hypot(p.z)
    };
    let crossing = |limit: f64, half_s: f64| {
        let rate = |t: f64| (distance(t + half_s / 60.) - distance(t - half_s / 60.)) / (2. * half_s);
        let (mut a, mut b) = (238_f64, 246_f64);
        assert!(rate(a) < limit && rate(b) > limit);
        for _ in 0..36 {
            let mid = a.midpoint(b);
            if rate(mid) < limit { a = mid } else { b = mid }
        }
        a.midpoint(b)
    };
    let [early, zero, late, tail] = [-2., 0., 2., 2.001].map(|limit| {
        let root = crossing(limit, 0.1);
        let half = crossing(limit, 0.05);
        let drift = (half - root).abs() * 60.;
        println!("P2X_REF limit_km_s={limit} t_min={root:.12} halved_delta_s={drift:.9}");
        assert!(drift < 0.0001);
        root
    });
    let mut engine = mission().unwrap();
    let period = engine.execute("scenario.set", &json!({"startUtc":"2026-12-18T15:53:00Z","stopUtc":"2026-12-18T16:11:00Z"})).unwrap();
    assert_eq!(period["startMinutes"], 233.);
    assert_eq!(period["stopMinutes"], 251.);
    assert_eq!(period["minutes"], 233.);
    let scene = engine.require_scenario().unwrap();
    let site = scene.object("YARL").unwrap().id();
    let vehicle = scene.object("ISS").unwrap().id();
    let filters = [
        json!({"los":true,"maxRangeRateKmS":0.}),
        json!({"los":true,"minRangeRateKmS":0.}),
        json!({"los":true,"minRangeRateKmS":-2.,"maxRangeRateKmS":2.}),
        json!({"los":true,"minRangeRateKmS":2.,"maxRangeRateKmS":2.001}),
    ];
    let tracks: Vec<_> =
        filters.iter().enumerate().map(|(i, f)| json!({"fromId":site,"toId":vehicle,"filters":f,"visible":true,"swatch":i})).collect();
    engine.execute("timeline.set", &json!({"view":{"name":"Rates","tracks":tracks,"selected":2,"compact":false,"left":0.,"zoomPower":0}})).unwrap();
    let mut digests = std::collections::HashSet::new();
    for step in [60., 15., 1.] {
        engine.execute("access.settings", &json!({"stepSeconds":step,"toleranceSeconds":0.001})).unwrap();
        let view = engine.execute("timeline.compute", &json!({"name":"Rates"})).unwrap();
        let rows = view["tracks"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        for (i, (row, edges)) in
            rows.iter().zip([[None, Some(zero)], [Some(zero), None], [Some(early), Some(late)], [Some(late), Some(tail)]]).enumerate()
        {
            println!("P2X_BAND {step} {i} {}", row["windows"]);
            assert_eq!(row["count"], 1);
            let ctx = &row["stateContext"]["access"];
            assert_eq!(ctx["rangeRatePositive"], "receding");
            assert_eq!(ctx["geometry"]["rangeRateFilterTests"], ctx["search"]["evaluations"]);
            assert!(ctx["geometry"]["formulas"].as_array().unwrap().iter().any(|r| r["id"] == "access.range.rate"));
            assert!(digests.insert(ctx["contextSha256"].as_str().unwrap().to_owned()));
            for ((field, edge), expected) in [("startMinutes", "start"), ("endMinutes", "stop")].into_iter().zip(edges) {
                if let Some(t) = expected {
                    let err = (row["windows"][0][field].as_f64().unwrap() - t).abs() * 60.;
                    println!("P2X_EDGE {step} {i} {field} diff_s={err:.9}");
                    assert!(err <= 0.001);
                    assert_eq!(ctx["events"][0][edge]["constraintIndices"], json!([0]));
                }
            }
            let mut q = json!({"from":"ISS","to":"YARL","constraints":ctx["constraints"]});
            assert_eq!(engine.execute("access.compute", &q).unwrap()["windows"], row["windows"]);
            if i == 3 && step == 60. {
                q["searchMode"] = json!("fixed");
                assert_eq!(engine.execute("access.compute", &q).unwrap()["count"], 0);
            }
            q = json!({"from":"YARL","to":"ISS","kind":"aer","series":"rates","sampleSeconds":15.,
                "constraints":ctx["constraints"],"expectedContextSha256":ctx["contextSha256"]});
            let aer = engine.execute("report.preview", &q).unwrap();
            let samples = aer["samples"].as_array().unwrap();
            assert!(samples.len() >= 3);
            let rate = samples[samples.len() / 2]["rangeRateKmS"].as_f64().unwrap();
            match i {
                0 => assert!(rate < 0.),
                1 => assert!(rate > 0.),
                2 => assert!(rate.abs() <= 2.),
                _ => assert!((2.0..=2.001).contains(&rate)),
            }
            q["constraints"] = json!([{"type":"rangeRate","minKmS":-1.}]);
            assert!(matches!(engine.execute("report.preview", &q), Err(stkcraft_engine::EngineError::StaleAnalysis)));
        }
        assert_eq!(rows[0]["windows"][0]["endMinutes"], rows[1]["windows"][0]["startMinutes"]);
    }
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_velocity_nadir_matches_position_differences_and_four_planes() {
    use stkcraft_math::Vec3;
    let mut e = mission().unwrap();
    let reference = mission().unwrap();
    let snapshot = reference.mission_snapshot();
    let scene = reference.require_scenario().unwrap();
    let ground = snapshot.mission_state("YARL", Frame::Ecef, 242.).unwrap().position;
    let mut windows = Vec::new();
    for (name, frame) in [("nadirEci", Frame::Icrf), ("nadirEcf", Frame::Ecef)] {
        e.execute(
            "object.create.sensor",
            &json!({"name":name,"parent":"ISS","fovType":"rect","halfWidthDeg":62.,"halfHeightDeg":38.,"boresight":name}),
        )
        .unwrap();
        let basis = |minutes: f64, differenced: bool| {
            let state = snapshot.mission_state("ISS", frame, minutes).unwrap();
            let t = scene.time_at(minutes).unwrap();
            let eop = scene.eop_at(t).unwrap();
            let rotate = |v| stkcraft_frames::transform(frame, Frame::Ecef, v, t, &eop).unwrap();
            let pos = |t| snapshot.mission_state("ISS", frame, t).unwrap().position;
            // Independent centered differences across a 0.2 second span,
            // then Gram-Schmidt projection against the geocentric vertical.
            let v = if differenced { pos(minutes + 0.1 / 60.) - pos(minutes - 0.1 / 60.) } else { state.velocity };
            let p = rotate(state.position);
            let up = p.normalized().unwrap();
            let d = rotate(v);
            let h = (d - up * up.dot(d)).normalized().unwrap();
            (p, up, h.cross(up), h)
        };
        let pointing = e.execute("sensor.pointing", &json!({"name":name,"minutes":242.})).unwrap();
        assert_eq!(pointing["axesModel"], "geocentric-nadir-velocity-v1");
        let (_, up, w, h) = basis(242., true);
        for (k, expected) in [("boresight", up * (-1.)), ("width", w), ("height", h)] {
            let axis = Vec3::new(pointing[k][0].as_f64().unwrap(), pointing[k][1].as_f64().unwrap(), pointing[k][2].as_f64().unwrap());
            let error = (axis - expected).norm();
            println!("P2W_DIRECTION {name} {k} norm={error}");
            assert!(error < 1e-6);
        }
        let inside = |minutes| {
            let (p, up, w, h) = basis(minutes, false);
            let line = ground - p;
            // The two signs test both side planes. Check the site horizon separately.
            let (sl, cl) = SITES[0].1.to_radians().sin_cos();
            let (sn, cn) = SITES[0].2.to_radians().sin_cos();
            let horizon = Vec3::new(cl * cn, cl * sn, sl).dot(line) < 0.;
            horizon
                && [(w, 62_f64), (h, 38_f64)].into_iter().all(|(axis, angle)| {
                    let (s, c) = angle.to_radians().sin_cos();
                    [-1., 1.].into_iter().all(|sign| (axis * (c * sign) + up * s).dot(line) <= 0.)
                })
        };
        let mut edges = Vec::new();
        let mut prior = inside(233.);
        assert!(!prior);
        for step in 1..=1080 {
            let mut hi = 233. + f64::from(step) / 60.;
            let next = inside(hi);
            if next != prior {
                let mut lo = hi - 1. / 60.;
                for _ in 0..28 {
                    let m = lo.midpoint(hi);
                    if inside(m) == prior { lo = m } else { hi = m }
                }
                edges.push(lo.midpoint(hi));
            }
            prior = next;
        }
        let mut q =
            json!({"from":name,"to":"YARL","constraints":["los"],"startMinutes":233.,"stopMinutes":251.,"stepSeconds":15.,"toleranceSeconds":0.001});
        let access = e.execute("access.compute", &q).unwrap();
        println!("P2W_RECT {name} reference={edges:?} windows={}", access["windows"]);
        assert_eq!(edges.len(), 2);

        assert_eq!(access["count"], 1);
        assert_eq!(access["stateContext"]["access"]["from"]["boresight"]["mode"], name);
        let ctx = &access["stateContext"]["access"];
        let g = &ctx["geometry"];
        assert_eq!(g["nadirEvaluations"], ctx["search"]["evaluations"]);
        assert_eq!(g["rectangularTests"], ctx["search"]["evaluations"]);
        assert_eq!(g["conicTests"], 0);
        for id in ["sensor.fov.rectangular", "sensor.pointing.nadir"] {
            assert!(g["formulas"].as_array().unwrap().iter().any(|r| r["id"] == id));
        }
        for (field, t) in ["startMinutes", "endMinutes"].into_iter().zip(edges) {
            let delta_s = (access["windows"][0][field].as_f64().unwrap() - t).abs() * 60.;
            println!("P2W_WINDOW {name} {field} error_s={delta_s}");
            assert!(delta_s <= 0.001);
        }
        q["from"] = json!("YARL");
        q["to"] = json!(name);
        assert_eq!(e.execute("access.compute", &q).unwrap()["windows"], access["windows"]);
        windows.push(access["windows"].clone());
    }
    assert_ne!(windows[0], windows[1]);
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_rectangles_match_four_planes_and_preserve_azimuth_at_nadir() {
    use stkcraft_math::{Vec3, WGS84_A_KM, WGS84_F};
    let mut e = mission().unwrap();
    let reference = mission().unwrap();
    let snapshot = reference.mission_snapshot();
    let ground = snapshot.mission_state("YARL", Frame::Ecef, 242.).unwrap().position;
    let limits = json!({"type":"rect","halfWidthDeg":62.0,"halfHeightDeg":38.0});
    let mut records = Vec::new();
    for (name, az) in [("EastWidth", 0.), ("NorthWidth", 90.)] {
        e.execute(
            "object.create.sensor",
            &json!({"name":name,"parent":"ISS","fovType":"rect","halfWidthDeg":62.,
        "halfHeightDeg":38.,"boresight":"fixed","azDeg":az,"elDeg":-90.}),
        )
        .unwrap();
        let inside = |minutes| {
            let p = snapshot.mission_state("ISS", Frame::Ecef, minutes).unwrap().position;
            // Solve the nearest point equation on the oblate WGS84 surface.
            let a2 = WGS84_A_KM.powi(2);
            let b2 = a2 * (1. - WGS84_F).powi(2);
            let (mut lo, mut hi) = (0_f64, p.norm() * WGS84_A_KM);
            for _ in 0..60 {
                let l = lo.midpoint(hi);
                if a2 * (p.x * p.x + p.y * p.y) / (a2 + l).powi(2) + b2 * (p.z / (b2 + l)).powi(2) > 1. { lo = l } else { hi = l }
            }
            let l = lo.midpoint(hi);
            let up = Vec3::new(p.x / (a2 + l), p.y / (a2 + l), p.z / (b2 + l)).normalized().unwrap();
            let east = Vec3::new(-p.y, p.x, 0.).normalized().unwrap();
            let north = up.cross(east);
            let (w, h) = if az == 0. { (east, north) } else { (north, east) };
            let line = ground - p;
            // The two signs test both side planes. Check the site horizon separately.
            let (sl, cl) = SITES[0].1.to_radians().sin_cos();
            let (sn, cn) = SITES[0].2.to_radians().sin_cos();
            let horizon = Vec3::new(cl * cn, cl * sn, sl).dot(line) < 0.;
            horizon
                && [(w, 62_f64), (h, 38_f64)].into_iter().all(|(axis, angle)| {
                    let (s, c) = angle.to_radians().sin_cos();
                    [-1., 1.].into_iter().all(|sign| (axis * (c * sign) + up * s).dot(line) <= 0.)
                })
        };
        let mut edges = Vec::new();
        let mut prior = inside(233.);
        assert!(!prior);
        for step in 1..=1080 {
            let mut hi = 233. + f64::from(step) / 60.;
            let next = inside(hi);
            if next != prior {
                let mut lo = hi - 1. / 60.;
                for _ in 0..28 {
                    let m = lo.midpoint(hi);
                    if inside(m) == prior { lo = m } else { hi = m }
                }
                edges.push(lo.midpoint(hi));
            }
            prior = next;
        }
        let mut q =
            json!({"from":name,"to":"YARL","constraints":["los"],"startMinutes":233.,"stopMinutes":251.,"stepSeconds":15.,"toleranceSeconds":0.001});
        let access = e.execute("access.compute", &q).unwrap();
        println!("P2V_RECT {name} reference={edges:?} windows={}", access["windows"]);
        assert_eq!(edges.len(), 2);
        q["from"] = json!("YARL");
        q["to"] = json!(name);
        let rev = e.execute("access.compute", &q).unwrap();
        assert_eq!(rev["windows"], access["windows"]);
        q["from"] = json!(name);
        q["to"] = json!("YARL");
        q["constraints"] = json!(["los", limits]);
        let explicit = e.execute("access.compute", &q).unwrap();
        assert_eq!(explicit["windows"], access["windows"]);
        records.push((edges, access));
    }
    assert_ne!(records[0].1["windows"], records[1].1["windows"]);
    for (index, (edges, access)) in records.into_iter().enumerate() {
        assert_eq!(access["stateContext"]["access"]["from"]["axesModel"], "local-az-el-v1");
        let name = if index == 0 { "EastWidth" } else { "NorthWidth" };
        let pointing = e.execute("sensor.pointing", &json!({"name":name,"minutes":242.})).unwrap();
        assert!(pointing["stateContext"]["sources"][0]["oemSample"].is_object());
        assert_eq!(pointing["axesModel"], "local-az-el-v1");
        let p = snapshot.mission_state("ISS", Frame::Ecef, 242.).unwrap().position;
        let east = Vec3::new(-p.y, p.x, 0.).normalized().unwrap();
        let axis = |k: &str| Vec3::new(pointing[k][0].as_f64().unwrap(), pointing[k][1].as_f64().unwrap(), pointing[k][2].as_f64().unwrap());
        assert!((axis(if index == 0 { "width" } else { "height" }) - east).norm() < 1e-12);
        assert!((axis("height").cross(axis("width")) - axis("boresight")).norm() < 1e-12);
        assert_eq!(access["count"], 1);
        for (field, t) in ["startMinutes", "endMinutes"].into_iter().zip(edges) {
            let error = (access["windows"][0][field].as_f64().unwrap() - t).abs() * 60.;
            println!("P2V_ERROR {field} {error}");
            assert!(error <= 0.001);
        }
    }
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_sensor_follows_iss_without_losing_its_identity() {
    let mut e = mission().unwrap();
    e.execute(
        "object.create.sensor",
        &json!({"name":"Look","parent":"ISS","fovType":"cone","halfAngleDeg":1.,
        "boresight":"tracking","target":"YARL"}),
    )
    .unwrap();
    let scene = e.require_scenario().unwrap();
    let id = |n| scene.object(n).unwrap().id();
    let (mount, sensor, station) = (id("ISS"), id("Look"), id("YARL"));
    assert_ne!(sensor, mount);
    // Every advertised global frame preserves both source evidence and the sensor ID.
    for axes in ["icrf", "j2000", "gcrf", "ecef", "itrf", "fixed", "tod", "mod", "teme"] {
        let mut args = json!({"name":"ISS","frame":axes,"fromMinutes":236.,"toMinutes":240.,"sampleSeconds":120.});
        let sat = e.execute("propagate.track", &args).unwrap();
        args["name"] = json!("Look");
        let cam = e.execute("propagate.track", &args).unwrap();
        let ctx = &cam["stateContext"];
        assert_eq!(ctx["frame"], axes);
        assert_eq!(ctx["sources"][0]["objectId"], sensor);
        assert_eq!(ctx["sources"][0]["positionSourceId"], mount);
        assert_eq!(cam["points"], sat["points"]);
        assert_eq!(cam["points"][0]["oemSample"]["windowSize"], 1);
        assert_eq!(cam["points"][1]["oemSample"]["windowSize"], 2);
        assert_eq!(cam["points"][2]["oemSample"]["windowSize"], 1);
    }
    // Center mount is exact, including at a non-node near the first YARL pass.
    for t in [0., 4., 145.0469207763672, 1440.] {
        for frame in ["icrf", "ecef", "bodyfixed"] {
            let mut q = json!({"name":"ISS","frame":frame,"minutes":t});
            let sat = e.execute("object.state", &q).unwrap();
            q["name"] = json!("Look");
            let cam = e.execute("object.state", &q).unwrap();
            for key in ["x", "y", "z", "vx", "vy", "vz", "epochTai", "frame", "parentBody", "origin", "unit", "velocityUnit"] {
                assert_eq!(cam[key], sat[key], "{key} at {t} in {frame}");
            }
            assert_eq!(cam["objectId"], sensor);
            let mut source = sat["stateContext"]["sources"][0].clone();
            assert_eq!(source["positionSourceId"], mount);
            assert!(source["oemSample"].is_object());
            source["objectId"] = json!(sensor);
            assert_eq!(cam["stateContext"]["sources"][0], source);
            assert_eq!(cam["stateContext"]["dailyEop"], sat["stateContext"]["dailyEop"]);
        }
    }
    let mut request = json!({"from":"ISS","to":"YARL","startMinutes":0.,"stopMinutes":1440.,
        "stepSeconds":60,"toleranceSeconds":0.001,"constraints":["los"]});
    let direct = e.execute("access.compute", &request).unwrap();
    assert_eq!(direct["count"], 6);
    request["from"] = json!("Look");
    request["constraints"] = json!(["los", "tracking"]);
    let through = e.execute("access.compute", &request).unwrap();
    assert_eq!(through["windows"], direct["windows"]);
    let ctx = &through["stateContext"];
    assert_eq!(ctx["sources"][0]["objectId"], sensor);
    assert_eq!(ctx["sources"][0]["positionSourceId"], mount);
    assert_eq!(ctx["access"]["from"]["boresight"]["trackingSource"]["objectId"], station);
    assert_ne!(ctx["access"]["contextSha256"], direct["stateContext"]["access"]["contextSha256"]);
    let mut report = json!({"kind":"orbit","target":"ISS","fromMinutes":140.,"toMinutes":150.,"sampleSeconds":30});
    let parent = e.execute("report.preview", &report).unwrap();
    report["target"] = json!("Look");
    let orbit = e.execute("report.preview", &report).unwrap();
    assert_eq!(orbit["samples"], parent["samples"]);
    assert_eq!(orbit["count"], 21);
    assert_eq!(orbit["stateContext"]["sources"][0]["objectId"], sensor);
    assert_eq!(orbit["stateContext"]["sources"][0]["positionSourceId"], mount);
    assert_ne!(orbit["stateContext"]["orbit"]["contextSha256"], parent["stateContext"]["orbit"]["contextSha256"]);
    let track = |e: &mut Engine, name| e.execute("propagate.track", &json!({"name":name,"minutes":150,"step":1})).unwrap();
    let cam_track = track(&mut e, "Look");
    assert_eq!(track(&mut e, "ISS")["points"], cam_track["points"]);
    assert_eq!(cam_track["stateContext"]["sources"][0]["objectId"], sensor);
    assert_eq!(cam_track["stateContext"]["sources"][0]["positionSourceId"], mount);
    assert_eq!(cam_track["stateContext"]["frame"], "icrf");
    let partial = e.execute("propagate.track", &json!({"name":"Look","minutes":5.,"step":2.})).unwrap();
    assert_eq!(partial["stateContext"]["track"]["lastSampleMinutes"], 4.);
    assert_eq!(partial["stateContext"]["track"]["requestedStopMinutes"], 5.);
    assert_eq!(
        partial["stateContext"]["stopTai"],
        e.execute("object.state", &json!({"name":"Look","frame":"icrf","minutes":4.})).unwrap()["epochTai"]
    );
    assert!(e.execute("propagate.track", &json!({"name":"Look","minutes":1e-12,"step":1e-12})).unwrap_err().to_string().contains("TAI resolution"));
    println!("P2U_MOUNT samples={} windows={} digest={}", orbit["count"], through["count"], ctx["access"]["contextSha256"]);
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn mounted_samples_only_iss_rejects_a_grid_of_valid_nodes() {
    let mut e = mission().unwrap();
    e.execute(
        "object.import.oem",
        &json!({"name":"Nodes","path":std::env::var("STKCRAFT_ISS_OEM_XML").unwrap(),
        "sha256":"d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad"}),
    )
    .unwrap();
    for (name, parent, target) in [("Camera", "Nodes", "YARL"), ("Tracker", "YARL", "Nodes")] {
        e.execute(
            "object.create.sensor",
            &json!({"name":name,"parent":parent,"target":target,
            "fovType":"cone","halfAngleDeg":1.,"boresight":"tracking"}),
        )
        .unwrap();
    }
    for time in [0., 4., 8.] {
        let state = e.mission_state("Camera", Frame::Icrf, time).unwrap();
        assert_eq!(state.position, e.mission_state("Nodes", Frame::Icrf, time).unwrap().position);
    }
    assert!(e.mission_state("Camera", Frame::Icrf, 2.).is_err());
    // Pointing does not affect the location of the ground mount.
    assert!(e.mission_state("Tracker", Frame::Icrf, 2.).is_ok());
    for (from, to) in [("Camera", "YARL"), ("YARL", "Camera"), ("Tracker", "ISS")] {
        let q = json!({"from":from,"to":to,"startMinutes":0.,"stopMinutes":8.,"stepSeconds":240.,"searchMode":"fixed"});
        let error = e.execute("access.compute", &q).unwrap_err().to_string();
        assert!(error.contains("missing_interpolation"), "{error}");
    }
    for (cmd, params) in [
        ("propagate.track", json!({"name":"Camera","minutes":8.,"step":4.})),
        ("report.preview", json!({"kind":"orbit","target":"Camera","fromMinutes":0.,"toMinutes":8.,"sampleSeconds":240.})),
        ("report.preview", json!({"kind":"aer","from":"YARL","to":"Camera","fromMinutes":0.,"toMinutes":8.,"stepSeconds":240.,"searchMode":"fixed"})),
    ] {
        let error = e.execute(cmd, &params).unwrap_err().to_string();
        assert!(error.contains("missing_interpolation"), "{cmd} {error}");
    }
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn short_window_replays_in_timeline_report_and_stale_guards() {
    let mut e = mission().unwrap();
    let scene = e.require_scenario_mut().unwrap();
    scene.start = scene.time_at(140.).unwrap();
    scene.stop = scene.time_at(150.).unwrap();
    let id = |name: &str| scene.object(name).unwrap().id();
    let track = json!({"fromId":id("YARL"),"toId":id("ISS"),"filters":{"minElevationDeg":10.69433},"visible":true,"swatch":0});
    e.execute("access.settings", &json!({"stepSeconds":60,"toleranceSeconds":0.001})).unwrap();
    e.execute("timeline.set", &json!({"view":{"name":"Peak","tracks":[track],"compact":false,"selected":0,"left":0.,"zoomPower":0}})).unwrap();
    let view = e.execute("timeline.compute", &json!({"name":"Peak"})).unwrap();
    let row = &view["tracks"][0];
    let revision = e.scene_revision().unwrap();
    let mut req = json!({"from":"YARL","to":"ISS","constraints":[{"type":"minElevation","minElevationDeg":10.69433}]});
    let direct = e.execute("access.compute", &req).unwrap();
    assert_eq!(row["count"], 1);
    assert_eq!(row["windows"], direct["windows"]);
    let proof = &row["stateContext"]["access"];
    assert_eq!(proof, &direct["stateContext"]["access"]);
    assert_eq!(proof["search"]["algorithm"], "access-v2");
    assert!(proof["search"]["elevationSubdivisions"].as_u64().unwrap() > 0);
    assert!(stkcraft_engine::intervals::evidence(row, &revision).is_some());
    for (field, bad) in [("algorithm", json!("access-v1")), ("elevationSubdivisions", json!(u64::MAX))] {
        let mut stale = row.clone();
        stale["stateContext"]["access"]["search"][field] = bad;
        assert!(stkcraft_engine::intervals::evidence(&stale, &revision).is_none());
    }
    req["searchMode"] = json!("fixed");
    let fixed = e.execute("access.compute", &req).unwrap();
    assert_eq!(fixed["count"], 0);
    assert_eq!(fixed["stateContext"]["access"]["search"]["algorithm"], "access-v1");
    assert!(fixed["stateContext"]["access"]["search"].get("elevationSubdivisions").is_none());
    req["searchMode"] = json!("adaptive");
    req["kind"] = json!("aer");
    req["sampleSeconds"] = json!(60);
    req["expectedContextSha256"] = fixed["stateContext"]["access"]["contextSha256"].clone();
    assert!(matches!(e.execute("report.preview", &req), Err(stkcraft_engine::EngineError::StaleAnalysis)));
    req["expectedContextSha256"] = proof["contextSha256"].clone();
    let a = row["windows"][0]["startMinutes"].as_f64().unwrap();
    let b = row["windows"][0]["endMinutes"].as_f64().unwrap();
    for series in ["geometry", "rates"] {
        req["series"] = json!(series);
        let reply = e.execute("report.preview", &req).unwrap();
        let samples = reply["samples"].as_array().unwrap();
        assert_eq!(samples.len(), 3);
        assert_eq!(reply["stateContext"]["aer"]["minimumSamplesPerWindow"], 3);
        for (sample, t) in samples.iter().zip([a, a.midpoint(b), b]) {
            assert_eq!(sample["minutes"], t);
        }
        if series == "geometry" {
            assert!(samples[1]["elevationDeg"].as_f64().unwrap() > 10.69433);
        }
    }
    req["series"] = json!("summary");
    let summary = e.execute("report.preview", &req).unwrap();
    assert_eq!(summary["count"], 1);
    assert!(summary["stateContext"]["aer"].get("minimumSamplesPerWindow").is_none());
}

#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn full_day_windows_are_one_to_one_at_a_common_elevation() {
    let mut e = mission().unwrap();
    for (site, lat, lon, _) in SITES {
        let peaks = reference(&e, site, lat, lon, "ISS", Some(2.)).unwrap();
        assert_eq!(peaks.len(), 6);
        for step in [300., 60., 5.] {
            let req = json!({"from":site,"to":"ISS","startMinutes":0.,"stopMinutes":1440.,
            "constraints":[{"type":"minElevation","minElevationDeg":2.}],"stepSeconds":step,"toleranceSeconds":0.001});
            let row = e.execute("access.compute", &req).unwrap();
            let mut hits = vec![0; peaks.len()];
            let (mut extra, mut merged, mut worst_s) = (0, 0, 0_f64);
            for window in row["windows"].as_array().unwrap() {
                let mut overlaps = 0;
                let a = window["startMinutes"].as_f64().unwrap();
                let b = window["endMinutes"].as_f64().unwrap();
                for (p, n) in peaks.iter().zip(&mut hits) {
                    if a < p.set && b > p.rise {
                        *n += 1;
                        overlaps += 1;
                        worst_s = worst_s.max(60. * (a - p.rise).abs().max((b - p.set).abs()));
                    }
                }
                match overlaps {
                    0 => extra += 1,
                    1 => (),
                    _ => merged += 1,
                }
            }
            let missed = hits.iter().filter(|&&n| n == 0).count();
            let split = hits.iter().filter(|&&n| n > 1).count();
            println!("P2T_DAY {site} {step} windows={} missed={missed} extra={extra} split={split} merged={merged} worst_s={worst_s}", row["count"]);
            assert_eq!((missed, extra, split, merged), (0, 0, 0, 0));
            assert!(worst_s <= 0.001);
        }
    }
}

/// Separate computation from the original OEM rows. Shares file decoding,
/// TAI and the published frame bias. Does not call the orbit interpolator,
/// daily lookup, mission rotation or access solver to obtain the reference.
#[test]
#[ignore = "requires pinned STKCRAFT_ISS_OEM_XML, STKCRAFT_IERS_A and STKCRAFT_CIO_DIR"]
fn iss_cio_day_against_mission() -> Check<()> {
    use std::{env, fs, io::Read};
    use stkcraft_frames::{CIO_TABLES, Eop, IersCio, frame_bias_j2000_to_icrf};
    use stkcraft_math::Vec3;
    use stkcraft_time::{Epoch, TimeSpan};
    let mut engine = mission()?;
    let dir = std::path::PathBuf::from(env::var("STKCRAFT_CIO_DIR")?);
    let files = CIO_TABLES.map(|(f, _)| fs::read(dir.join(f)).unwrap());
    let series = IersCio::parse(files.each_ref().map(Vec::as_slice))?;
    let t0 = Epoch::from_iso_utc("2026-12-18T12:00:00Z")?;
    let mut raw = String::new();
    fs::File::open(env::var("STKCRAFT_ISS_OEM_XML")?)?.take(2_902_379).read_to_string(&mut raw)?;
    let oem = stkcraft_formats::ccsds::parse_oem_xml(&raw)?;
    let segment = &oem.segments[0];
    assert_eq!(segment.ref_frame, "EME2000");
    assert_eq!(segment.time_system, "UTC");
    let nodes = &segment.states[..361];
    for (i, node) in nodes.iter().enumerate() {
        let utc = chrono::NaiveDateTime::parse_from_str(&node.epoch, "%Y-%jT%H:%M:%S%.fZ")?.and_utc();
        assert_eq!(Epoch::from_utc(utc)?, t0.checked_add(TimeSpan::from_seconds_f64(i as f64 * 240.)?)?);
    }
    // Three UTC midnights surrounding the span. This day has no leap.
    let mut bulletin = String::new();
    fs::File::open(env::var("STKCRAFT_IERS_A")?)?.take(8 * 1024 * 1024 + 1).read_to_string(&mut bulletin)?;
    let rows = ["261218 61392.00", "261219 61393.00", "261220 61394.00"].map(|prefix| {
        let r = bulletin.lines().find(|line| line.starts_with(prefix)).unwrap();
        assert_eq!((&r[16..17], &r[57..58]), ("P", "P"));
        [&r[18..27], &r[37..46], &r[58..68]].map(|s| s.trim().parse::<f64>().unwrap())
    });
    let position = |seconds: f64| -> Check<Vec3> {
        assert!((0.0..=86400.).contains(&seconds));
        let i = (0..360).find(|i| seconds <= 240. * (i + 1) as f64).ok_or("outside segment")?;
        let u = (seconds - 240. * i as f64) / 240.;
        let (left, right) = (&nodes[i], &nodes[i + 1]);
        let v = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
        let p = v(left.position) * ((1. + 2. * u) * (1. - u).powi(2))
            + v(right.position) * (u * u * (3. - 2. * u))
            + v(left.velocity) * (240. * u * (1. - u).powi(2))
            + v(right.velocity) * (240. * u * u * (u - 1.));
        let d = usize::from(seconds >= 43200.);
        let w = (seconds + 43200.) / 86400. - d as f64;
        let lerp = |j: usize| rows[d][j] * (1. - w) + rows[d + 1][j] * w;
        let daily = Eop { xp_arcsec: lerp(0), yp_arcsec: lerp(1), ut1_minus_utc_s: lerp(2), source: "IERS A".into(), version: "finals2000A".into() };
        let t = t0.checked_add(TimeSpan::from_seconds_f64(seconds)?)?;
        let rot = series.orientation(t, &daily, None)?;
        Ok(rot.attitude.icrf_to_fixed.mul_vec(frame_bias_j2000_to_icrf().mul_vec(p)))
    };
    let scene = engine.require_scenario()?;
    let iss = scene.object("ISS").unwrap().id();
    let tracks: Vec<_> = SITES
        .iter()
        .enumerate()
        .map(|(i, (name, ..))| json!({"fromId":scene.object(name).unwrap().id(),"toId":iss,"filters":{"los":true},"visible":true,"swatch":i}))
        .collect();
    engine.execute("timeline.set", &json!({"view":{"name":"ISS · ILRS","tracks":tracks,"compact":false,"selected":2,"left":0.,"zoomPower":0}}))?;
    engine.execute("access.settings", &json!({"stepSeconds":5.,"toleranceSeconds":0.1}))?;
    let query = json!({"name":"ISS · ILRS","anchorId":iss,"minimumObjects":2});
    let baseline = engine.execute("timeline.compute", &query)?;
    let rev = engine.scene_revision();
    engine.bind_cio_tables(files.each_ref().map(Vec::as_slice))?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        engine.bind_cio_directory(&dir)?;
        assert!(engine.bind_cio_directory(&dir.join("tab5.2a.txt")).is_err());
    }
    assert!(engine.bind_cio_tables([b""; 3]).is_err());
    assert_eq!(rev, engine.scene_revision());
    assert_eq!(engine.execute("timeline.compute", &query)?, baseline);
    let orbit = engine.mission_snapshot().cartesian_track("ISS", Frame::Ecef, Some((0., 1440.)), 240.)?;
    assert_eq!(orbit.points.len(), 361);
    let mut max_m = 0_f64;
    let mut min_m = f64::INFINITY;
    let mut max_angle = 0_f64;
    for (i, p) in orbit.points.iter().enumerate() {
        let seconds = i as f64 * 240.;
        let actual = position(seconds)?;
        let delta = (actual - Vec3::new(p.position_km[0], p.position_km[1], p.position_km[2])).norm() * 1000.;
        let r = engine.execute("eop.at", &json!({"minutes":seconds/60.,"rotation":"compare"}))?;
        let comp = &r["earthFixed"]["comparison"];
        assert_eq!(comp["cipOffsetApplied"], false);
        assert_eq!(r["quality"]["polarPredicted"], true);
        assert_eq!(r["quality"]["ut1Predicted"], true);
        let rot = stkcraft_math::Mat3 { m: serde_json::from_value(comp["icrfToFixed"].clone())? };
        let [x, y, z] = nodes[i].position;
        assert!((rot.mul_vec(frame_bias_j2000_to_icrf().mul_vec(Vec3::new(x, y, z))) - actual).norm() < 1e-8);
        let angle = r["earthFixed"]["separationRad"].as_f64().unwrap();
        max_angle = max_angle.max(angle);
        assert!(angle.is_finite() && delta.is_finite());
        min_m = min_m.min(delta);
        max_m = max_m.max(delta);
        println!("CIO_NODE {seconds} {delta} {angle}");
    }
    println!("CIO_ORBIT min_m={min_m} max_m={max_m} max_angle_rad={max_angle}");
    // Repeatability bounds around measured extrema. If the mission
    // model is upgraded, remeasure and document the change.
    assert!((min_m - 2.395586).abs() < 0.0001 && (max_m - 3.182610).abs() < 0.0001);
    assert!((max_angle - 4.67920885e-7).abs() < 1e-10);
    // WGS 84 support distance along the geodetic normal. Compare strict
    // signs from two different time grids, not samples around known events.
    let sites = SITES.map(|(_, lat, lon, h)| {
        let (s, c) = lat.to_radians().sin_cos();
        let (sl, cl) = lon.to_radians().sin_cos();
        (Vec3::new(c * cl, c * sl, s), (6378.137 * c).hypot(6378.137 * (1. - 1. / 298.257223563) * s) + h)
    });
    let signs = |sec: f64| -> Check<[bool; 3]> {
        let p = position(sec)?;
        Ok(sites.map(|(n, support)| p.dot(n) > support))
    };
    let scan = |step: u32| -> Check<[Vec<(bool, f64)>; 3]> {
        let mut out: [Vec<_>; 3] = Default::default();
        let mut previous = signs(0.)?;
        assert_eq!(previous, [false; 3]);
        let mut last = 0.;
        for j in 1..=86400u32.div_ceil(step) {
            let now = f64::from((j * step).min(86400));
            let next = signs(now)?;
            for k in 0..3 {
                if previous[k] == next[k] {
                    continue;
                }
                let (mut lo, mut hi) = (last, now);
                for _ in 0..27 {
                    let mid = hi.midpoint(lo);
                    if signs(mid)?[k] == next[k] { hi = mid } else { lo = mid }
                }
                out[k].push((next[k], lo.midpoint(hi)));
            }
            previous = next;
            last = now;
        }
        assert_eq!(previous, [false; 3]);
        Ok(out)
    };
    let coarse = scan(17)?;
    let fine = scan(3)?;
    engine.execute("access.settings", &json!({"stepSeconds":5.,"toleranceSeconds":0.001}))?;
    let tight = engine.execute("timeline.compute", &query)?;
    let load = json!({"path":env::var("STKCRAFT_IERS_A")?,"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961",
        "rotationModel":"iers2010-5.2abd-v1","replace":true});
    let prior = engine.scene_revision().unwrap().eop_sha256();
    let mut conflict = load.clone();
    conflict["replace"] = json!(false);
    assert!(engine.execute("eop.load", &conflict).is_err());
    assert_eq!(prior, engine.scene_revision().unwrap().eop_sha256());
    engine.execute("eop.load", &load)?;
    let policy = engine.scene_revision().unwrap().eop_sha256();
    assert_ne!(prior, policy);
    let angle = engine.execute("eop.at", &json!({"minutes":0,"rotation":"compare"}))?;
    assert_eq!(angle["earthFixed"]["mission"]["model"], load["rotationModel"]);
    assert_eq!(angle["earthFixed"]["comparison"]["model"], "p03-meeus4-gast-v1");
    assert_eq!(angle["dailyEop"]["rotationModel"], load["rotationModel"]);
    let selected = engine.mission_snapshot().cartesian_track("ISS", Frame::Ecef, Some((0., 1440.)), 240.)?;
    assert_eq!(selected.points.len(), 361);
    assert_eq!(selected.state_context["dailyEop"]["rotationModel"], load["rotationModel"]);
    let mut max_position_m = 0.0_f64;
    let mut max_velocity_m_s = 0.0_f64;
    for (i, p) in selected.points.iter().enumerate() {
        let sec = i as f64 * 240.;
        let [x, y, z] = p.position_km;
        let dp = (Vec3::new(x, y, z) - position(sec)?).norm() * 1000.;
        max_position_m = max_position_m.max(dp);
        // Cubic Hermite is C1 at knots. Extrapolate on each side separately
        // with five-point one-sided derivatives, then average. This also
        // averages the two slopes at the UTC midnight EOP knot.
        if i > 0 && i < 360 {
            let d = |h: f64| -> Check<Vec3> { Ok(position(sec + h)? - position(sec - h)?) };
            let v = (d(1.)? * 48. - d(2.)? * 36. + d(3.)? * 16. - d(4.)? * 3.) * (1. / 24.);
            let [x, y, z] = p.velocity_km_s;
            let dv = (Vec3::new(x, y, z) - v).norm() * 1000.;
            println!("SELECTED_NODE {sec} {dp:e} {dv:e}");
            assert!(dv.is_finite());
            max_velocity_m_s = max_velocity_m_s.max(dv);
        } else {
            println!("SELECTED_NODE {sec} {dp:e} NA");
        }
        assert!(dp.is_finite());
    }
    println!("SELECTED_ORBIT max_position_m={max_position_m:e} max_velocity_m_s={max_velocity_m_s:e}");
    assert!(max_position_m < 1e-5 && max_velocity_m_s < 1e-5);
    let projected = engine.execute("timeline.compute", &query)?;
    let mut peak = [0_f64; 3];
    let mut max_selected = 0.0_f64;
    for (k, (site, ..)) in SITES.iter().enumerate() {
        let a = &baseline["tracks"][k];
        let b = &tight["tracks"][k];
        let c = &projected["tracks"][k];
        assert_eq!(c["count"], 6);
        assert_eq!(c["from"], *site);
        assert_eq!(c["stateContext"]["dailyEop"]["rotationModel"], load["rotationModel"]);
        assert_ne!(a["stateContext"]["eopSha256"], c["stateContext"]["eopSha256"]);
        assert_eq!(a["from"], *site);
        assert_eq!(b["from"], *site);
        assert_eq!(fine[k].len(), coarse[k].len());
        assert_eq!(fine[k].len(), a["windows"].as_array().unwrap().len() * 2);
        assert_eq!(a["count"], b["count"]);
        assert_eq!(a["count"], 6);
        for (j, &(enter, sec)) in fine[k].iter().enumerate() {
            assert_eq!(enter, j % 2 == 0);
            assert_eq!(enter, coarse[k][j].0);
            let key = if enter { "startMinutes" } else { "endMinutes" };
            let edge = |track: &Value| track["windows"][j / 2][key].as_f64().unwrap() * 60.;
            let errors = [coarse[k][j].1 - sec, edge(a) - sec, edge(b) - sec];
            let difference = edge(c) - sec;
            max_selected = max_selected.max(difference.abs());
            let bracket = &c["stateContext"]["access"]["events"][j / 2][if enter { "start" } else { "stop" }];
            let lo = bracket["lowerMinutes"].as_f64().unwrap() * 60.;
            let hi = bracket["upperMinutes"].as_f64().unwrap() * 60.;
            let tai = &bracket["tai"];
            let [lower, mid, upper] = [lo, edge(c), hi].map(|s| t0.checked_add(TimeSpan::from_seconds_f64(s).unwrap()).unwrap());
            let [l, m, h] = [lower, mid, upper].map(|t| t.tai_nanoseconds());
            let radius = (m - l).max(h - m);
            assert_eq!(*tai, json!({"lower":lower,"estimate":mid,"upper":upper,"widthNs":(h-l).to_string(),"radiusNs":radius.to_string()}));
            // 27 halvings on the independent 3 s grid, plus a half-tick for the reported estimate.
            let reference_bound = 3.0 / 2f64.powi(28);
            let mid_s = (m - t0.tai_nanoseconds()) as f64 / 1e9;
            assert!((mid_s - sec).abs() <= radius as f64 / 1e9 + reference_bound + 0.5e-9);
            println!("SELECTED_EDGE {site} {key} {sec} {lo} {hi} {difference}");
            assert!((lo - 1e-7..=hi + 1e-7).contains(&sec));
            for (p, error) in peak.iter_mut().zip(errors) {
                *p = p.max(error.abs())
            }
            println!("CIO_EDGE {site} {key} {sec} {} {} {}", errors[0], errors[1], errors[2]);
        }
    }
    println!("CIO_DAY max_grid_s={} max_default_s={} max_tight_s={}", peak[0], peak[1], peak[2]);
    assert!(peak[0] < 1e-6);
    assert!(peak[1] < 0.1 && peak[2] < 0.001);
    println!("SELECTED_DAY max_midpoint_s={max_selected:e}");
    assert!(max_selected < 0.000501);
    engine.execute("edit.undo", &json!({}))?;
    assert_eq!(prior, engine.scene_revision().unwrap().eop_sha256());
    engine.execute("edit.redo", &json!({}))?;
    assert_eq!(policy, engine.scene_revision().unwrap().eop_sha256());
    Ok(())
}
