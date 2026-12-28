//! Pinned component comparison through a separate native server and Rust client.
//! Expected Earth/SSB values come only from JPL testpo.440 (DE 3 relative to 12).
#![cfg(not(target_arch = "wasm32"))]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use stkcraft_engine::{Engine, managed::load_focused_kernels};

fn client() -> Command {
    Command::new(env!("CARGO_BIN_EXE_stkcraft-cli"))
}

#[test]
fn managed_naif_cli_refuses_partial_configuration_and_invalid_manifest_before_serving() {
    for args in [
        vec!["mcp", "--read-only", "--kernel-focus", "earth"],
        vec!["mcp", "--read-only", "--kernels", "."],
        vec!["mcp", "--read-only", "--kernels", ".", "--kernel-focus", "not-a-body"],
        vec!["kernel", "--kernels", ".", "--kernel-focus", "earth", "--list"],
    ] {
        let out = client().args(args).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    let out = client()
        .args(["mcp", "--read-only", "--kernels", ".", "--kernel-focus", "earth"])
        .env("STKCRAFT_ASSETS_DIR", "absent-assets-for-test")
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("catalog_not_found"));
}

#[test]
#[ignore = "requires verified NAIF DE440s, naif0012.tls and STKCRAFT_DE440_TESTPO"]
fn managed_naif_rust_and_read_only_mcp_match_published_earth_components() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").canonicalize().unwrap();
    let path = PathBuf::from(std::env::var_os("STKCRAFT_DE440_TESTPO").expect("set STKCRAFT_DE440_TESTPO"));
    let mut bytes = Vec::new();
    std::fs::File::open(path).unwrap().take(858_239).read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes.len(), 858_238);
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "45084a7f406b8e41032e7d99dd8042d4df97a9f752a68c06d1a27af16693429f");
    let mut e = Engine::new();
    load_focused_kernels(&mut e, &root, "earth").unwrap();
    let list = json!({"summary":true});
    let manifest = e.execute("kernel.list", &list).unwrap();
    assert_eq!(manifest["count"], 2);
    assert_eq!(manifest["priorityOrder"], "low-to-high");
    assert_eq!(manifest["kernels"][0]["sha256"], "c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2");
    assert_eq!(manifest["kernels"][1]["sha256"], "678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b");
    let hash = manifest["loadedKernelSetSha256"].as_str().unwrap();
    let mut server = client()
        .args(["mcp", "--read-only", "--kernel-focus", "earth", "--kernels"])
        .arg(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut writer = server.stdin.take().unwrap();
    let mut reader = BufReader::new(server.stdout.take().unwrap());
    let mut calls = 0;
    let mut script = String::new();
    let mut expected_script = Vec::new();
    {
        let mut rpc = |method: &str, params: Value| {
            calls += 1;
            writeln!(writer, "{}", json!({"jsonrpc":"2.0","id":calls,"method":method,"params":params})).unwrap();
            writer.flush().unwrap();
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            let response: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(response["id"], calls);
            if method == "initialize" {
                writeln!(writer, "{}", json!({"jsonrpc":"2.0","method":"notifications/initialized"})).unwrap();
            }
            response["result"].clone()
        };
        let init = rpc("initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"naif-check","version":"1"}}));
        assert_eq!(init["protocolVersion"], "2025-11-25");
        let tools = rpc("tools/list", json!({}));
        assert!(!tools["tools"].as_array().unwrap().iter().any(|t| t["name"] == "kernel.load"));
        // Optional summary and pinning must not be required for MCP path privacy.
        for (name, args) in [("kernel.list", json!({})), ("kernel.state", json!({"target":399,"center":0,"et":0.0}))] {
            let native = e.execute(name, &args).unwrap();
            assert!(native["kernels"][0]["path"].is_string());
            let reply = rpc("tools/call", json!({"name":name,"arguments":args}));
            assert_eq!(reply["isError"], false);
            assert!(!reply.to_string().contains("path"), "MCP exposed kernel source path");
            assert_eq!(reply["structuredContent"]["kernels"][0]["sha256"], manifest["kernels"][0]["sha256"]);
        }
        let mut call = |id: &str, params: Value| {
            let reply = rpc("tools/call", json!({"name":id,"arguments":params}));
            assert!(!reply.to_string().contains("path"));
            assert_eq!(reply["isError"], false);
            let text: Value = serde_json::from_str(reply["content"][0]["text"].as_str().unwrap()).unwrap();
            assert_eq!(text, reply["structuredContent"]);
            script.push_str(&json!({"method":id,"params":params}).to_string());
            script.push('\n');
            expected_script.push(text.clone());
            text
        };
        assert_eq!(call("kernel.list", list), manifest);
        let mut counts = [0usize; 2];
        let mut worst = [0_f64; 2];
        for line in std::str::from_utf8(&bytes).unwrap().lines().filter(|s| s.starts_with("440 ")) {
            let fields = line.split_whitespace().collect::<Vec<_>>();
            assert_eq!(fields.len(), 7);
            if fields[3] != "3" || fields[4] != "12" {
                continue;
            }
            let et = (fields[2].parse::<f64>().unwrap() - 2_451_545.) * 86_400.;
            if !(-4_734_072_000.0..=4_735_368_000.0).contains(&et) {
                continue;
            }
            let args = json!({"target":399,"center":0,"et":et,"expectedKernelSetSha256":hash});
            let typed = e.execute("kernel.state", &args).unwrap();
            let reply = call("kernel.state", args);
            assert_eq!(typed, reply);
            assert_eq!(reply["loadedKernelSetSha256"], hash);
            assert_eq!(reply["velocityTimeScale"], "TDB");
            assert_eq!(reply["kernels"][0]["sha256"], manifest["kernels"][0]["sha256"]);
            let component = fields[5].parse::<usize>().unwrap() - 1;
            let key = ["x", "y", "z", "vx", "vy", "vz"][component];
            let kind = usize::from(component >= 3);
            let reference = fields[6].parse::<f64>().unwrap() * 149_597_870.7 / if kind == 0 { 1. } else { 86_400. };
            let delta = (reference - reply[key].as_f64().unwrap()).abs();
            assert!(delta.is_finite());
            counts[kind] += 1;
            worst[kind] = worst[kind].max(delta);
        }
        assert_eq!(counts, [11, 15]);
        println!("DE440 Earth/SSB count={counts:?} max_km={:e} max_km_per_TDB_second={:e} set={hash}", worst[0], worst[1]);
        assert!(worst[0] <= 1e-5 && worst[1] <= 1e-10);
        let stale = rpc("tools/call", json!({"name":"kernel.state","arguments":{"target":399,"et":0.,"expectedKernelSetSha256":"0".repeat(64)}}));
        assert_eq!(stale["isError"], true);
        assert_eq!(stale["structuredContent"]["class"], "stale_analysis");
    }
    drop(writer);
    assert!(server.wait().unwrap().success());
    let out = client().args(["run", "--kernels"]).arg(&root).args(["--kernel-focus", "earth", "--script", &script]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let rows: Vec<Value> = String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(rows, expected_script);
}
