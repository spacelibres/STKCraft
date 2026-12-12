//! Test-only LSK fixture; no kernel bytes are included in product executables.
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TIME_FIXTURE: AtomicU64 = AtomicU64::new(0);

pub fn load(engine: &mut super::Engine) {
    let __trace = stkcraft_trace::begin("crates::engine::tests::support::time_fixture::load", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let id = NEXT_TIME_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("stkcraft-test-lsk-{}-{id}.tls", std::process::id()));
        let bytes = include_bytes!("time-fixture.tls");
        std::fs::write(&path, bytes).unwrap();
        let sha256 = format!("{:x}", Sha256::digest(bytes));
        engine.execute("kernel.load", &serde_json::json!({"path":path,"expectedKind":"non-spk", "sha256":sha256})).unwrap();
        std::fs::remove_file(path).unwrap();
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
