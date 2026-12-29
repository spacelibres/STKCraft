use super::*;
use serde_json::json;
use sha2::{Digest, Sha256};

fn call(id: u8, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}})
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
