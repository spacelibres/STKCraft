use super::*;
use serde_json::json;
use sha2::{Digest, Sha256};

#[test]
#[ignore = "requires the pinned ISS OEM and IERS daily data"]
fn orbital_oem_axes_and_rates_match_independent_inertial_states() {
    let (mut engine, _) = iss_saved_view();
    let file = std::env::var("STKCRAFT_IERS_A").unwrap();
    engine
        .execute("eop.load", &json!({"path":file,"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}))
        .unwrap();
    let project = temp_path("orbital-oem.stkcraft");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let before = std::fs::read(&project).unwrap();
    let args = ["--project", project.to_str().unwrap(), "--eop-file", &file, "--read-only"];
    let times: Vec<_> = (0..64).map(|i| f64::from(i) / 2.).collect();
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |[x, y, z]: [f64; 3], [u, v, w]: [f64; 3]| [y * w - z * v, z * u - x * w, x * v - y * u];
    let unit = |x: [f64; 3]| x.map(|q| q / dot(x, x).sqrt());
    let mut worst = [0.0_f64; 4];
    for site in ["YARL", "GODL", "GRZL"] {
        let calls = query(
            &args,
            &[
                call(1, "object.relative", json!({"from":"Cubic","to":site,"timesMinutes":times,"orbitalFrames":true})),
                call(2, "object.relative", json!({"from":site,"to":"Cubic","orbitalFrames":true})),
                call(3, "object.relative", json!({"from":"Nodes","to":site,"timesMinutes":[0.,1.25],"orbitalFrames":true})),
            ],
        );
        for rejected in &calls[2..] {
            assert!(rejected.get("error").is_some() || rejected["result"]["isError"] == true);
            assert!(rejected.pointer("/result/structuredContent/samples").is_none());
        }
        let output = &calls[1]["result"]["structuredContent"];
        let rows = output["samples"].as_array().unwrap();
        assert_eq!(rows.len(), times.len());
        let mut controls = Vec::new();
        for (row, t) in rows.iter().zip(&times) {
            let mut at = |name| {
                let state = engine.execute("object.state", &json!({"name":name,"minutes":t,"frame":"icrf"})).unwrap();
                assert_eq!(state["epochTai"], row["epochTai"]);
                let xyz = |keys: [&str; 3]| keys.map(|key| state[key].as_f64().unwrap());
                (xyz(["x", "y", "z"]), xyz(["vx", "vy", "vz"]))
            };
            let (r, v) = at("Cubic");
            let (p, w) = at(site);
            let dp = [0, 1, 2].map(|i| p[i] - r[i]);
            let dv = [0, 1, 2].map(|i| w[i] - v[i]);
            // Use the raw angular momentum and T cross C directly.
            let c = unit(cross(r, v));
            let axes = [[unit(r), unit(cross(c, r)), c], [unit(cross(v, c)), unit(v), c]];
            let coords = axes.map(|basis| basis.map(|axis| dot(axis, dp)));
            let orbital = &row["orbital"];
            for (j, key) in ["ric", "ntc"].into_iter().enumerate() {
                for k in 0..3 {
                    let cell = |field: &str| orbital[key][field][k].as_f64().unwrap();
                    worst[0] = worst[0].max((cell("positionKm") - coords[j][k]).abs());
                    worst[1] = worst[1].max((cell("inertialVelocityDiffKmS") - dot(axes[j][k], dv)).abs());
                }
            }
            let reference = coords[0][1] / dot(v, v).sqrt();
            worst[2] = worst[2].max((orbital["timeDifferenceS"].as_f64().unwrap() - reference).abs());
            controls.push((coords, dot(dp, dp).sqrt(), dot(dp, dv) / dot(dp, dp).sqrt()));
        }
        for (idx, row) in rows.iter().enumerate() {
            let rates = &row["orbital"]["sampledRates"];
            let (lo, hi) = (idx.saturating_sub(1), (idx + 1).min(rows.len() - 1));
            let dt = (times[hi] - times[lo]) * 60.;
            let expected_speed = [0, 1, 2].map(|k| (controls[hi].0[0][k] - controls[lo].0[0][k]) / dt);
            for (j, key) in ["ricKmS", "ntcKmS"].into_iter().enumerate() {
                for k in 0..3 {
                    let derivative = (controls[hi].0[j][k] - controls[lo].0[j][k]) / dt;
                    worst[3] = worst[3].max((rates[key][k].as_f64().unwrap() - derivative).abs());
                }
            }
            for (key, reference) in [
                ("rangeRateKmS", (controls[hi].1 - controls[lo].1) / dt),
                ("rangeRateDotKmS2", (controls[hi].2 - controls[lo].2) / dt),
                ("speedRelativeToRicKmS", dot(expected_speed, expected_speed).sqrt()),
            ] {
                assert!((rates[key].as_f64().unwrap() - reference).abs() < 2e-12, "{site} {idx} {key}");
            }
        }
    }
    eprintln!("ORBITAL_ISS samples=192 max_abs_km_km_s_s_km_s={worst:?}");
    for (actual, limit) in worst.into_iter().zip([2e-11, 2e-14, 4e-12, 2e-12]) {
        assert!(actual < limit, "{actual:e}");
    }
    assert_eq!(std::fs::read(&project).unwrap(), before);
    std::fs::remove_file(project).unwrap();
}

#[test]
#[ignore = "requires the pinned ISS OEM and IERS daily data"]
fn relative_oem_three_site_projection_and_saved_mcp_replay() {
    let (mut engine, _) = iss_saved_view();
    let file = std::env::var("STKCRAFT_IERS_A").unwrap();
    engine
        .execute("eop.load", &json!({"path":file,"sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}))
        .unwrap();
    let project = temp_path("relative-oem.stkcraft");
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let before = std::fs::read(&project).unwrap();
    let args = ["--project", project.to_str().unwrap(), "--eop-file", &file, "--read-only"];
    let times: Vec<_> = (0..64).map(|i| f64::from(i) * 22.5).collect();
    let mut worst = [0_f64; 3];
    for site in ["YARL", "GODL", "GRZL"] {
        let params = json!({"from":site,"to":"Cubic","timesMinutes":times});
        let result = engine.execute("object.relative", &params).unwrap();
        let replies = query(
            &args,
            &[call(1, "object.relative", params), call(2, "object.relative", json!({"from":site,"to":"Nodes","timesMinutes":[0,1.25]}))],
        );
        let rejected = &replies[2];
        assert!(rejected.get("error").is_some() || rejected["result"]["isError"] == true);
        assert!(rejected.pointer("/result/structuredContent/samples").is_none());
        let parsed = &replies[1]["result"]["structuredContent"];
        assert_eq!(parsed["fromId"], result["fromId"]);
        assert_eq!(parsed["toId"], result["toId"]);
        let actual = parsed["samples"].as_array().unwrap();
        assert_eq!(actual.len(), 64);
        for (i, row) in actual.iter().enumerate() {
            let expected = &result["samples"][i];
            assert_eq!(row["epochTai"], expected["epochTai"]);
            assert_eq!(row["stateContext"]["sources"], expected["stateContext"]["sources"]);
            assert!(row["stateContext"]["dailyEop"].is_object());
            let number = |k: &str| row[k].as_f64().unwrap();
            let xyz = |k: &str| [0, 1, 2].map(|j: usize| row[k][j].as_f64().unwrap());
            let [x, y, z] = xyz("positionKm");
            let [u, v, w] = xyz("velocityKmS");
            // Independent algebra, not the provider's inverse trigonometric Jacobian.
            let h = x.hypot(y);
            let r = h.hypot(z);
            let radial = (x * u + y * v + z * w) / r;
            let ra_dot = (x * v - y * u) / (h * h);
            let dec_dot = (w * h - z * (x * u + y * v) / h) / (r * r);
            for (j, (k, reference)) in
                [("rangeRateKmS", radial), ("rightAscensionRateRadS", ra_dot), ("declinationRateRadS", dec_dot)].into_iter().enumerate()
            {
                let delta = (number(k) - reference).abs();
                worst[j] = worst[j].max(delta);
                assert!(delta < 2e-13, "{site} {i} {k} {delta:e}");
                assert!((number(k) - expected[k].as_f64().unwrap()).abs() < 2e-14);
            }
            let (sa, ca) = number("rightAscensionRad").sin_cos();
            let (sd, cd) = number("declinationRad").sin_cos();
            let d = number("rangeKm");
            for (a, b) in [(x, d * ca * cd), (y, d * sa * cd), (z, d * sd)] {
                assert!((a - b).abs() < 5e-10);
            }
        }
    }
    eprintln!("RELATIVE_ISS samples=192 max_abs_km_s_rad_s_rad_s={worst:?}");
    assert_eq!(std::fs::read(&project).unwrap(), before);
    std::fs::remove_file(project).unwrap();
}

#[test]
fn relative_project_uses_common_states_without_kernel_or_write_access() {
    let project = temp_path("relative-sample.stkcraft");
    let mut engine = stkcraft_engine::Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let saved = std::fs::read(&project).unwrap();
    let rows = query(
        &["--project", project.to_str().unwrap(), "--read-only"],
        &[
            call(1, "object.relative", json!({"from":"ISS (ZARYA)","to":"GPS BIIR-5"})),
            call(2, "object.relative", json!({"from":"ISS (ZARYA)","to":"GPS BIIR-5","frame":"ecef"})),
            call(3, "object.relative", json!({"from":"ISS (ZARYA)","to":"GPS BIIR-5","timesMinutes":[0.,1.],"orbitalFrames":true})),
        ],
    );
    let out = &rows[1]["result"]["structuredContent"];
    assert_eq!(out["samples"].as_array().unwrap().len(), 1);
    assert_eq!(out["rangeRateFormula"], "access.range.rate");
    assert!(out["samples"][0].get("orbital").is_none());
    let result = &rows[3]["result"]["structuredContent"];
    assert_eq!(result["orbitalFrames"]["projectionFormula"], "frames.rotation.orbital");
    assert_eq!(result["samples"][0]["orbital"]["sampledRates"]["nextStepS"], 60.);
    assert_eq!(result["samples"][1]["orbital"]["sampledRates"]["method"], "backward");
    assert!(rows[2].get("result").is_none());
    assert_eq!(std::fs::read(&project).unwrap(), saved);
    std::fs::remove_file(project).unwrap();
}

fn call(id: u8, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}})
}

#[test]
fn osculating_local_mcp_uses_the_project_gm_and_refuses_changed_inputs() {
    let pck = temp_path("private-pck-osculating.tpc");
    let project = temp_path("osc-restore.stkcraft");
    // IERS Conventions 2010, chapter 1, TT-compatible GM in km³/s².
    let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM=398600.4415\n";
    std::fs::write(&pck, bytes).unwrap();
    let digest = format!("{:x}", Sha256::digest(bytes));
    let mut engine = stkcraft_engine::Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine.execute("kernel.bind_gm", &json!({"body":399,"path":pck,"sha256":digest,"dynamicalConvention":"geocentricTtScaled"})).unwrap();
    engine.execute("scenario.save", &json!({"path":project})).unwrap();
    let saved = std::fs::read(&project).unwrap();
    let args = ["--read-only", "--project", project.to_str().unwrap()];
    let input = json!({"name":"ISS (ZARYA)","frame":"j2000","timesMinutes":[0.,2.,7.]});
    let expected = engine.execute("object.elements", &input).unwrap();
    let request = call(1, "object.elements", input);
    let rows = query(&args, &[request.clone(), call(2, "object.elements", json!({"name":"ISS (ZARYA)","frame":"ecef"}))]);
    let answer = &rows[1]["result"]["structuredContent"];
    assert_eq!(answer["gmSource"]["sha256"], digest);
    assert_eq!(answer["samples"].as_array().unwrap().len(), 3);
    for (actual, reference) in answer["samples"].as_array().unwrap().iter().zip(expected["samples"].as_array().unwrap()) {
        assert_eq!(actual["epochTai"], reference["epochTai"]);
        assert_eq!(actual["stateContext"]["sources"], reference["stateContext"]["sources"]);
        for key in ["semiMajorAxisKm", "eccentricity", "inclinationRad", "raanRad", "trueAnomalyRad", "periodSeconds"] {
            assert_eq!(actual[key], reference[key], "{key}");
        }
    }
    assert_eq!(&tool_text(&rows[1]), answer);
    assert!(rows[2].get("error").is_some());
    std::fs::write(&pck, b"KPL/PCK\n\\begindata\nBODY399_GM=2\n").unwrap();
    let failed = query(&args, &[request]);
    assert!(failed[1].get("error").is_some() && failed[1].get("result").is_none());
    assert_eq!(std::fs::read(&project).unwrap(), saved);
    std::fs::remove_file(pck).unwrap();
    std::fs::remove_file(project).unwrap();
}

#[test]
#[ignore = "requires the pinned STKCRAFT_ISS_OEM_XML"]
fn osculating_iss_oem_series_reconstructs_each_state_at_its_own_epoch() {
    use stkcraft_scenario::{DynamicalConvention, ElementFrame, OrbitElements, orbital_elements_state};
    let (mut engine, _) = iss_saved_view();
    // IERS Conventions 2010 ch. 1, TT-compatible 3.986004415e14 m³/s².
    // Select the model for this diagnostic only. The OEM supplies the states.
    let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM=398600.4415\n";
    let pck = temp_path("private-pck-iss-osc.tpc");
    std::fs::write(&pck, bytes).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399,"path":pck,"sha256":format!("{:x}",Sha256::digest(bytes)),
        "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    let times: Vec<_> = (0..64).map(|i| f64::from(i) * 22.5).collect();
    let output = engine.execute("object.elements", &json!({"name":"Cubic","timesMinutes":times})).unwrap();
    let rows = output["samples"].as_array().unwrap();
    assert_eq!(rows.len(), 64);
    let mut worst = [0.0_f64; 2];
    for (row, &time) in rows.iter().zip(&times) {
        let epoch = engine.require_scenario().unwrap().time_at(time).unwrap();
        assert_eq!(row["epochTai"], json!(epoch));
        assert_eq!(row["stateContext"]["sources"][0]["kind"], "oem");
        let val = |k: &str| row[k].as_f64().unwrap();
        let elements = OrbitElements {
            dynamical_convention: DynamicalConvention::GeocentricTtScaled,
            epoch_tai: epoch,
            frame: ElementFrame::Icrf,
            semi_major_axis_km: val("semiMajorAxisKm"),
            eccentricity: val("eccentricity"),
            inclination_deg: val("inclinationRad").to_degrees(),
            raan_deg: val("raanRad").to_degrees(),
            arg_perigee_deg: val("argumentOfPeriapsisRad").to_degrees(),
            true_anomaly_deg: val("trueAnomalyRad").to_degrees(),
        };
        let (p, v) = orbital_elements_state(&elements, 398600.4415, 0.).unwrap();
        for (i, (key, vec)) in [("positionKm", p), ("velocityKmS", v)].into_iter().enumerate() {
            for (j, x) in [vec.x, vec.y, vec.z].into_iter().enumerate() {
                worst[i] = worst[i].max((x - row[key][j].as_f64().unwrap()).abs());
            }
        }
    }
    std::fs::remove_file(pck).unwrap();
    println!("OSC_ISS samples={} worst_component_km_km_s={worst:?}", rows.len());
    // Numerical replay limits, not a measurement of ephemeris accuracy.
    assert!(worst[0] < 1e-6 && worst[1] < 1e-9);
}

fn query(args: &[&str], requests: &[Value]) -> Vec<Value> {
    let mut input = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}).to_string();
    input.push('\n');
    for request in requests {
        input.push_str(&request.to_string());
        input.push('\n');
    }
    let out = cli_mcp_args(args, &input);
    assert!(out.status.success(), "{}", stderr(&out));
    let rows = mcp_responses(&out);
    assert_eq!(rows.len(), requests.len() + 1);
    assert!(!stdout(&out).contains("private-pck"));
    assert!(!stdout(&out).contains("\"path\":"));
    rows
}

#[test]
fn text_pck_resolves_per_variable_and_rechecks_the_ordered_set() {
    let low = temp_path("private-pck-low.tpc");
    let high = temp_path("private-pck-high.tpc");
    let a = b"KPL/PCK\nsee KPL/MK and KPL/LSK\n\\begindata\nBODY301_GM=2\nBODY301_RADII=(4 3 2)\n";
    let b = b"KPL/PCK\n\\begindata\nBODY301_GM=7D0\nLABELS=( 'x'\n'not+=an_assignment')\n";
    std::fs::write(&low, a).unwrap();
    std::fs::write(&high, b).unwrap();
    let (x, y) = (low.to_str().unwrap(), high.to_str().unwrap());
    let (ha, hb) = (format!("{:x}", Sha256::digest(a)), format!("{:x}", Sha256::digest(b)));
    let args = ["--read-only", "--text-pck", x, "--text-pck-sha256", &ha, "--text-pck", y, "--text-pck-sha256", &hb];
    let list = call(1, "kernel.list", json!({"summary":true}));
    let rows = query(&args, std::slice::from_ref(&list));
    let pin = rows[1]["result"]["structuredContent"]["loadedKernelSetSha256"].as_str().unwrap();
    let pinned = call(2, "kernel.constants", json!({"body":301,"expectedKernelSetSha256":pin}));
    let rows = query(
        &args,
        &[
            list.clone(),
            pinned.clone(),
            call(3, "kernel.constants", json!({"body":301})),
            call(4, "kernel.constants", json!({"body":399,"expectedKernelSetSha256":pin})),
            call(5, "kernel.constants", json!({"body":301,"expectedKernelSetSha256":"invalid"})),
            call(6, "kernel.constants", json!({"body":301,"path":"not-an-input"})),
            call(7, "kernel.load", json!({"expectedKind":"text-pck"})),
            call(8, "kernel.constants", json!({"body":301,"compareWith":[399],"expectedKernelSetSha256":pin})),
            call(9, "kernel.constants", json!({"body":301,"compareWith":[399],"expectedKernelSetSha256":pin,"requireComplete":true})),
        ],
    );
    let result = |i: usize| &rows[i]["result"]["structuredContent"];
    assert_eq!(result(2)["loadedKernelSetSha256"], pin);
    for i in [2, 3] {
        assert_eq!(result(i)["gm"], json!({"source":{"sha256":hb},"value":7.0,"unit":"km**3/s**2"}));
        assert_eq!(result(i)["radii"], json!({"source":{"sha256":ha},"value":[4.,3.,2.],"unit":"km"}));
        assert_eq!(&tool_text(&rows[i]), result(i));
    }
    assert!(result(4)["gm"].is_null() && result(4)["radii"].is_null());
    for i in [5, 6, 7] {
        assert!(rows[i].get("error").is_some() || rows[i]["result"]["isError"] == true);
    }
    assert_eq!(result(8)["comparison"]["rows"][0]["gm"], result(2)["gm"]);
    let components = &result(8)["comparison"]["rows"][0]["components"];
    assert_eq!(components[0]["fileSha256"], hb);
    assert_eq!(components[0]["tokenSha256"], format!("{:x}", Sha256::digest(b"7D0")));
    assert_eq!(components[1]["fileSha256"], ha);
    assert_eq!(components[1]["tokenSha256"], format!("{:x}", Sha256::digest(b"4")));
    assert!(!result(8).to_string().contains("7D0"));
    assert_eq!(result(8)["comparison"]["rows"][1]["missing"], json!(["gm", "radii"]));
    assert_eq!(result(8)["comparison"]["allFieldsPresent"], false);
    assert_eq!(&tool_text(&rows[8]), result(8));
    assert!(rows[9].get("error").is_some());
    let reverse = ["--read-only", "--text-pck", y, "--text-pck-sha256", &hb, "--text-pck", x, "--text-pck-sha256", &ha];
    let rows = query(&reverse, &[list, pinned, call(3, "kernel.constants", json!({"body":301}))]);
    assert_ne!(rows[1]["result"]["structuredContent"]["loadedKernelSetSha256"], pin);
    assert_eq!(rows[2]["result"]["structuredContent"]["class"], "stale_analysis");
    assert_eq!(rows[3]["result"]["structuredContent"]["gm"]["value"], 2.);
    for bad in [
        &args[..3],
        &args[..7],
        &["--read-only", "--text-pck", x, "--text-pck-sha256", &hb],
        &["--read-only", "--text-pck", x, "--text-pck-sha256", &ha, "--text-pck-sha256", &hb],
    ] {
        let out = cli_mcp_args(bad, "");
        assert!(!out.status.success() && stdout(&out).is_empty());
    }
    std::fs::remove_file(low).unwrap();
    std::fs::remove_file(high).unwrap();
}

#[test]
#[ignore = "requires original NAIF gm_de440.tpc and pck00011.tpc"]
fn text_pck_reads_verified_gm_and_axes_in_one_mcp_session() {
    let dir = PathBuf::from(std::env::var_os("STKCRAFT_TEST_NAIF_DIR").unwrap());
    let gm = dir.join("gm_de440.tpc");
    let shape = dir.join("pck00011.tpc");
    let gm_hash = "924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140";
    let shape_hash = "3dff7b1dbeceaa01f25467767d3fa25816051c85d162d1edf04acb310ee28bb1";
    let args = [
        "--read-only",
        "--text-pck",
        gm.to_str().unwrap(),
        "--text-pck-sha256",
        gm_hash,
        "--text-pck",
        shape.to_str().unwrap(),
        "--text-pck-sha256",
        shape_hash,
    ];
    let rows = query(
        &args,
        &[
            call(1, "kernel.constants", json!({"body":399})),
            call(2, "kernel.constants", json!({"body":499})),
            call(3, "kernel.constants", json!({"body":3})),
            call(4, "kernel.constants", json!({"body":5})),
            call(5, "kernel.constants", json!({"body":10})),
            call(6, "kernel.constants", json!({"body":905})),
            call(7, "kernel.list", json!({"summary":true})),
        ],
    );
    let earth = &rows[1]["result"]["structuredContent"];
    assert_eq!(earth["gm"]["source"]["sha256"], gm_hash);
    assert_eq!(earth["gm"]["value"].as_f64().unwrap().to_bits(), 398_600.435_507_022_66_f64.to_bits());
    let mars = &rows[2]["result"]["structuredContent"];
    assert_eq!(mars["radii"]["source"]["sha256"], shape_hash);
    assert_eq!(mars["radii"]["value"], json!([3396.19, 3396.19, 3376.2]));
    let pin = &rows[7]["result"]["structuredContent"]["loadedKernelSetSha256"];
    let batch = query(
        &args,
        &[
            call(1, "kernel.constants", json!({"body":399,"compareWith":[499,301],"requireComplete":true,"expectedKernelSetSha256":pin})),
            call(2, "kernel.constants", json!({"body":399,"compareWith":[905],"expectedKernelSetSha256":pin})),
        ],
    );
    let summary = &batch[1]["result"]["structuredContent"]["comparison"];
    assert_eq!(summary["allFieldsPresent"], true);
    assert_eq!(summary["rows"][0]["gm"], earth["gm"]);
    assert_eq!(summary["rows"][1]["radii"], mars["radii"]);
    assert_eq!(summary["rows"][2]["body"], 301);
    for row in summary["rows"].as_array().unwrap() {
        let fields = row["components"].as_array().unwrap();
        assert_eq!(fields.len(), 4);
        for (idx, field) in fields.iter().enumerate() {
            let value = if idx == 0 { &row["gm"]["value"] } else { &row["radii"]["value"][idx - 1] };
            assert_eq!(field["binary64"], format!("{:016x}", value.as_f64().unwrap().to_bits()));
            assert_eq!(field["fileSha256"], if idx == 0 { gm_hash } else { shape_hash });
        }
    }
    assert_eq!(batch[2]["error"]["data"]["class"], "invalid_params");
    assert!(batch[2].get("result").is_none());
    // Ratios from the pinned GM file, in km³/s². Check integer distances
    // independently of decimal parsing. All three lie within their binade.
    for (index, numerator, denominator) in
        [(3, 40_350_323_562_548_019_u128, 100_000_000_000_u128), (4, 12_671_276_409_999_998, 100_000_000), (5, 13_271_244_004_127_942, 100_000)]
    {
        let body = &rows[index]["result"]["structuredContent"];
        assert_eq!(&tool_text(&rows[index]), body);
        let value = body["gm"]["value"].as_f64().unwrap();
        assert!(value.is_normal() && value > 0.);
        let distance = |bits: u64| {
            let shift = 1075 - (bits >> 52);
            let scaled = (1_u128 << 52) + u128::from(bits & ((1 << 52) - 1));
            (numerator << shift).abs_diff(denominator * scaled)
        };
        let b = value.to_bits();
        assert!(distance(b) < distance(b - 1) && distance(b) < distance(b + 1));
    }
    // Zero is present in the file. It cannot be consumed as a positive GM.
    assert_eq!(rows[6]["error"]["data"]["class"], "invalid_params");
    assert!(rows[6]["error"]["message"].as_str().unwrap().contains("BODY905_GM"));
}
