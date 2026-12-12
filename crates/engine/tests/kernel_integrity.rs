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
        let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::TestDir::new", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let path =
                std::env::temp_dir().join(format!("stkcraft-kernel-integrity-{}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn path(&self, name: &str) -> PathBuf {
        let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::TestDir::path", || stkcraft_trace::json!({"name":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || self.0.join(name))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::TestDir::drop", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let _ = fs::remove_dir_all(&self.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}

// Synthetic SPK type 9: one segment, target 42 relative to SSB, ET -60..60.
fn spk() -> Vec<u8> {
    let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::spk", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        fn i32_at(bytes: &mut [u8], offset: usize, value: i32) {
            let __trace =
                stkcraft_trace::begin("crates::engine::tests::kernel_integrity::i32_at", || stkcraft_trace::json!({"offset":offset, "value":value}));
            #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
            let __result = (move || {
                bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            })();
            stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
            __result
        }
        fn f64_at(bytes: &mut [u8], offset: usize, value: f64) {
            let __trace = stkcraft_trace::begin(
                "crates::engine::tests::kernel_integrity::f64_at",
                || stkcraft_trace::json!({"offset":offset, "value":stkcraft_trace::number(value)}),
            );
            #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
            let __result = (move || {
                bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            })();
            stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
            __result
        }
        let mut bytes = vec![0; 9 * 1024];
        bytes[..8].copy_from_slice(b"DAF/SPK ");
        i32_at(&mut bytes, 8, 2);
        i32_at(&mut bytes, 12, 6);
        i32_at(&mut bytes, 76, 2);
        f64_at(&mut bytes, 1040, 1.0);
        f64_at(&mut bytes, 1048, -60.0);
        f64_at(&mut bytes, 1056, 60.0);
        for (offset, value) in [(1064, 42), (1068, 0), (1072, 1), (1076, 9), (1080, 1025), (1084, 1041)] {
            i32_at(&mut bytes, offset, value);
        }
        for (index, value) in [0.0, 1.0, 2.0, -60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0, 60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0].into_iter().enumerate() {
            f64_at(&mut bytes, 8192 + 8 * index, value);
        }
        bytes
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

fn write_spk(path: &Path) -> String {
    let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::write_spk", || stkcraft_trace::json!({"path":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let bytes = spk();
        fs::write(path, &bytes).unwrap();
        format!("{:x}", Sha256::digest(&bytes))
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn kernel_list(engine: &mut Engine) -> Value {
    let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::kernel_list", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || engine.execute("kernel.list", &Value::Null).unwrap())();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn manual_spk_requires_expected_sha_without_changing_loaded_kernels() {
    let __trace =
        stkcraft_trace::begin("crates::engine::tests::kernel_integrity::manual_spk_requires_expected_sha_without_changing_loaded_kernels", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let dir = TestDir::new();
        let path = dir.path("source.bsp");
        write_spk(&path);
        let mut engine = Engine::new();
        let before = kernel_list(&mut engine);
        assert!(engine.execute("kernel.load", &json!({"path": path})).is_err(), "missing expected SHA must be rejected");
        assert_eq!(kernel_list(&mut engine), before);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn manual_spk_rejects_wrong_sha_without_changing_loaded_kernels() {
    let __trace =
        stkcraft_trace::begin("crates::engine::tests::kernel_integrity::manual_spk_rejects_wrong_sha_without_changing_loaded_kernels", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let dir = TestDir::new();
        let path = dir.path("source.bsp");
        write_spk(&path);
        let mut engine = Engine::new();
        let before = kernel_list(&mut engine);
        assert!(engine.execute("kernel.load", &json!({"path": path, "sha256": "0".repeat(64)})).is_err(), "wrong expected SHA must be rejected");
        assert_eq!(kernel_list(&mut engine), before);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn explicitly_verified_spk_rejects_in_place_data_changes() {
    let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::explicitly_verified_spk_rejects_in_place_data_changes", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
        file.seek(SeekFrom::Start(8192 + 4 * 8)).unwrap();
        file.write_all(&7100.0_f64.to_le_bytes()).unwrap();
        file.flush().unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), original_size);
        assert!(engine.execute("kernel.state", &query).is_err(), "modified SPK state must fail integrity check");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn meta_kernel_does_not_implicitly_load_child_kernels() {
    let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::meta_kernel_does_not_implicitly_load_child_kernels", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn oversized_non_spk_daf_is_rejected_before_loading() {
    let __trace = stkcraft_trace::begin("crates::engine::tests::kernel_integrity::oversized_non_spk_daf_is_rejected_before_loading", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
