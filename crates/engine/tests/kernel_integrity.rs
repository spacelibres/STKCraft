#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use stkcraft_engine::Engine;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("stkcraft-kernel-integrity-{}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// Synthetic SPK type 9: one segment, target 42 relative to SSB, ET -60..60.
fn spk() -> Vec<u8> {
    fn i32_at(bytes: &mut [u8], offset: usize, value: i32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn f64_at(bytes: &mut [u8], offset: usize, value: f64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    let mut bytes = vec![0; 9 * 1024];
    bytes[..8].copy_from_slice(b"DAF/SPK ");
    i32_at(&mut bytes, 8, 2);
    i32_at(&mut bytes, 12, 6);
    i32_at(&mut bytes, 76, 2);
    f64_at(&mut bytes, 1040, 1.0);
    f64_at(&mut bytes, 1048, -60.0);
    f64_at(&mut bytes, 1056, 60.0);
    for (offset, value) in [(1064, 42), (1068, 0), (1072, 1), (1076, 9), (1080, 1025), (1084, 1040)] {
        i32_at(&mut bytes, offset, value);
    }
    for (index, value) in [7000.0, 0.0, 0.0, 0.0, 7.5, 0.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0, -60.0, 60.0, 1.0, 2.0].into_iter().enumerate() {
        f64_at(&mut bytes, 8192 + 8 * index, value);
    }
    bytes
}

fn write_spk(path: &Path) -> String {
    let bytes = spk();
    fs::write(path, &bytes).unwrap();
    format!("{:x}", Sha256::digest(&bytes))
}

fn kernel_list(engine: &mut Engine) -> Value {
    engine.execute("kernel.list", &Value::Null).unwrap()
}

#[test]
fn active_kernels_and_gm_bindings_cannot_be_overwritten_by_analysis_or_save() {
    let dir = TestDir::new();
    let path = dir.path("source.bsp");
    let hash = write_spk(&path);
    let pck = dir.path("gravity.tpc");
    let contents = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
    fs::write(&pck, contents).unwrap();
    let mut engine = Engine::new();
    engine.execute("scenario.demo", &Value::Null).unwrap();
    engine.execute("kernel.load", &json!({"path":path,"sha256":hash})).unwrap();
    engine
        .execute(
            "kernel.bind_gm",
            &json!({"body":399,"path":pck,"sha256":format!("{:x}",Sha256::digest(contents)),
        "dynamicalConvention":"geocentricTtScaled"}),
        )
        .unwrap();
    for (i, source) in [&path, &pck].into_iter().enumerate() {
        let before = fs::read(source).unwrap();
        let alias = dir.path(&format!("alias-{i}.csv"));
        fs::hard_link(source, &alias).unwrap();
        for output in [source, &alias] {
            for (id, format) in [("report.generate", "csv"), ("report.chart", "svg")] {
                let params = json!({"kind":"orbit","target":"ISS (ZARYA)","format":format,"fromMinutes":0,"toMinutes":5,"path":output});
                assert!(engine.prepare_analysis(id, params.clone()).unwrap().run().publish(&engine).unwrap_err().to_string().contains("overwrite"));
                assert!(engine.execute(id, &params).unwrap_err().to_string().contains("overwrite"));
            }
            assert!(engine.execute("scenario.save", &json!({"path":output})).unwrap_err().to_string().contains("overwrite"));
            assert_eq!(fs::read(output).unwrap(), before);
        }
        assert_eq!(fs::read(source).unwrap(), before);
    }
    engine.execute("scenario.save", &json!({"path":dir.path("ok.stkcraft")})).unwrap();
}

#[test]
fn manual_spk_requires_expected_sha_without_changing_loaded_kernels() {
    let dir = TestDir::new();
    let path = dir.path("source.bsp");
    write_spk(&path);
    let mut engine = Engine::new();
    let before = kernel_list(&mut engine);
    assert!(engine.execute("kernel.load", &json!({"path": path})).is_err(), "missing expected SHA must be rejected");
    assert_eq!(kernel_list(&mut engine), before);
}

#[test]
fn manual_spk_rejects_wrong_sha_without_changing_loaded_kernels() {
    let dir = TestDir::new();
    let path = dir.path("source.bsp");
    write_spk(&path);
    let mut engine = Engine::new();
    let before = kernel_list(&mut engine);
    assert!(engine.execute("kernel.load", &json!({"path": path, "sha256": "0".repeat(64)})).is_err(), "wrong expected SHA must be rejected");
    assert_eq!(kernel_list(&mut engine), before);
}

#[test]
fn explicitly_verified_spk_rejects_in_place_data_changes() {
    let dir = TestDir::new();
    let path = dir.path("source.bsp");
    let hash = write_spk(&path);
    let mut engine = Engine::new();
    engine.execute("kernel.load", &json!({"path": path, "sha256": hash})).unwrap();
    let query = json!({"target": 42, "center": 0, "et": 0.0});
    let state = engine.execute("kernel.state", &query).unwrap();
    assert!((state["x"].as_f64().unwrap() - 6950.0).abs() < 1.0);
    let original_size = fs::metadata(&path).unwrap().len();
    let mut file = OpenOptions::new().write(true).open(&path).unwrap();
    file.seek(SeekFrom::Start(8192)).unwrap();
    file.write_all(&7100.0_f64.to_le_bytes()).unwrap();
    file.flush().unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), original_size);
    assert!(engine.execute("kernel.state", &query).is_err(), "modified SPK state must fail integrity check");
}

#[test]
fn meta_kernel_does_not_implicitly_load_child_kernels() {
    let dir = TestDir::new();
    let child = dir.path("child.bsp");
    write_spk(&child);
    let meta = dir.path("source.tm");
    fs::write(&meta, "KPL/MK\n\\begindata\nKERNELS_TO_LOAD = ( 'child.bsp' )\n").unwrap();
    let mut engine = Engine::new();
    let loaded = engine.execute("kernel.load", &json!({"path": meta})).expect("meta-kernel metadata must load");
    assert_eq!(loaded["kind"], "meta");
    let list = kernel_list(&mut engine);
    assert_eq!(list["count"], 1, "only the meta-kernel metadata should be loaded");
    assert_eq!(list["kernels"][0]["kind"], "meta");
    assert_eq!(list["kernels"][0]["kernelPaths"][0], "child.bsp");
    assert!(list["kernels"].as_array().unwrap().iter().all(|entry| entry["kind"] != "spk"), "meta-kernel must not load its child");
    assert!(engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 0.0})).is_err());
}

#[test]
fn oversized_non_spk_daf_is_rejected_before_loading() {
    let dir = TestDir::new();
    let path = dir.path("large.bpc");
    let mut file = File::create(&path).unwrap();
    file.write_all(b"DAF/PCK ").unwrap();
    file.set_len(64 * 1024 * 1024 + 1).unwrap();
    drop(file);
    let mut engine = Engine::new();
    let before = kernel_list(&mut engine);
    let error = engine.execute("kernel.load", &json!({"path": path})).unwrap_err().to_string();
    assert!(error.contains("limit") || error.contains("too large"), "expected a size-limit error, got: {error}");
    assert_eq!(kernel_list(&mut engine), before);
}
