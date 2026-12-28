use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-scene-revision-{}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    engine
}

fn kernel(origin: KernelLoadOrigin, content: &str) -> LoadedKernel {
    LoadedKernel {
        origin,
        path: PathBuf::from("sentinel-private-kernel-path"),
        bytes: 1,
        text_sha256: None,
        content_sha256: content.to_string(),
        data: KernelData::Lsk(Lsk::default()),
    }
}

fn eop(ut1: f64, source: &str, version: &str) -> Eop {
    Eop { ut1_minus_utc_s: ut1, xp_arcsec: 0.1, yp_arcsec: -0.1, source: source.to_string(), version: version.to_string() }
}

fn kernel_set(engine: &Engine) -> String {
    engine.scene_revision().unwrap().kernel_set_sha256()
}

#[path = "../../../../tests/support/binary_pck.rs"]
mod pck_fixture;
use pck_fixture::binary_pck;

#[test]
fn same_kernel_count_with_different_content_has_a_different_kernel_set_identity() {
    let mut first = sample();
    let mut second = sample();
    let empty = kernel_set(&first);
    assert_eq!(empty.len(), 64);
    first.kernels.push(kernel(KernelLoadOrigin::Manual, "aa").into());
    second.kernels.push(kernel(KernelLoadOrigin::Manual, "bb").into());
    assert_eq!(first.kernel_generation(), second.kernel_generation(), "the count alone cannot tell them apart");
    assert_ne!(kernel_set(&first), kernel_set(&second));
    assert_ne!(kernel_set(&first), empty);

    let mut same = sample();
    same.kernels.push(kernel(KernelLoadOrigin::Manual, "aa").into());
    assert_eq!(kernel_set(&same), kernel_set(&first), "equal content in another engine has an equal identity");

    let mut managed = sample();
    managed.kernels.push(kernel(KernelLoadOrigin::Managed, "aa").into());
    assert_ne!(kernel_set(&managed), kernel_set(&first), "provenance is part of the identity");
}

#[test]
fn kernel_priority_order_is_part_of_the_identity() {
    let mut forward = sample();
    forward.kernels.push(kernel(KernelLoadOrigin::Manual, "aa").into());
    forward.kernels.push(kernel(KernelLoadOrigin::Manual, "bb").into());
    let mut reverse = sample();
    reverse.kernels.push(kernel(KernelLoadOrigin::Manual, "bb").into());
    reverse.kernels.push(kernel(KernelLoadOrigin::Manual, "aa").into());
    assert_ne!(kernel_set(&forward), kernel_set(&reverse));
}

#[test]
fn explicit_binary_pck_load_keeps_legacy_digest_policy_and_rechecks_blocks() {
    let dir = temp_dir();
    let path = dir.join("selected.bpc");
    let bytes = binary_pck(0.5);
    let pin = format!("{:x}", Sha256::digest(&bytes));
    std::fs::write(&path, &bytes).unwrap();
    let mut engine = sample();
    let before = kernel_set(&engine);
    for args in [
        json!({"path":path,"expectedKind":"binary-pck"}),
        json!({"path":path,"expectedKind":"binary-pck","sha256":"0".repeat(64)}),
        json!({"path":path,"expectedKind":"non-spk","sha256":pin}),
    ] {
        assert!(engine.execute("kernel.load", &args).is_err());
        assert_eq!(kernel_set(&engine), before);
    }
    engine.execute("kernel.load", &json!({"path":path,"expectedKind":"binary-pck","sha256":pin})).unwrap();
    for summary in [false, true] {
        let list = engine.execute("kernel.list", &json!({"summary":summary})).unwrap();
        assert_eq!(list["kernels"][0]["sha256"], pin);
    }
    let request = json!({"body":31008,"frame":1,"et":0.,"expectedKernelSetSha256":kernel_set(&engine)});
    assert_eq!(engine.execute("kernel.orientation", &request).unwrap()["kernelSha256"], pin);
    std::fs::write(&path, binary_pck(0.75)).unwrap();
    assert!(matches!(engine.execute("kernel.orientation", &request), Err(EngineError::Spice(SpiceError::Integrity(_)))));
    drop(engine);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ordered_orientation_pins_reject_replacements_and_hide_paths() {
    let dir = temp_dir();
    let mut engine = sample();
    let first = dir.join("first.bpc");
    let second = dir.join("second.bpc");
    let replacement = binary_pck(0.75);
    let expected = format!("{:x}", Sha256::digest(&replacement));
    std::fs::write(&first, binary_pck(0.25)).unwrap();
    std::fs::write(&second, &replacement).unwrap();
    engine.execute("kernel.load", &json!({"path":first})).unwrap();
    let old = kernel_set(&engine);
    let mut request = json!({"body":31008,"frame":1,"et":0.,"expectedKernelSetSha256":old});
    let state = engine.execute("kernel.orientation", &request).unwrap();
    assert_eq!(state["eulerAnglesRad"][0], 0.25);
    assert!(state.get("kernel").is_none());
    engine.execute("kernel.load", &json!({"path":second})).unwrap();
    assert!(matches!(engine.execute("kernel.orientation", &request), Err(EngineError::StaleAnalysis)));
    request["expectedKernelSetSha256"] = json!("z".repeat(64));
    assert!(engine.execute("kernel.orientation", &request).is_err());
    let current = kernel_set(&engine);
    request["expectedKernelSetSha256"] = json!(current);
    let pinned = engine.execute("kernel.orientation", &request).unwrap();
    assert_eq!(pinned["loadedKernelSetSha256"], current);
    assert_eq!(pinned["kernelSha256"], expected);
    assert_eq!(pinned["mapping"], "classToBase");
    assert_eq!(pinned["classId"], 31008);
    assert_eq!(pinned["eulerAnglesRad"][0], 0.75);
    assert_eq!(pinned["rateTimeScale"], "TDB");
    assert!(pinned.get("kernel").is_none());
    request.as_object_mut().unwrap().remove("expectedKernelSetSha256");
    let mut public = engine.execute("kernel.orientation", &request).unwrap();
    assert!(public.get("kernel").is_some());
    crate::compute::project_sources(&mut public);
    assert!(public.get("kernel").is_none());
    assert_eq!(public["kernelSha256"], expected);

    let bad = dir.join("bad.bpc");
    let mut broken = binary_pck(0.5);
    let raw = broken.get_mut(3 * 1024 + 8..3 * 1024 + 16).unwrap();
    raw.copy_from_slice(&0.0_f64.to_le_bytes());
    std::fs::write(&bad, broken).unwrap();
    engine.execute("kernel.load", &json!({"path":bad})).unwrap();
    assert!(engine.execute("kernel.orientation", &request).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn binary_kernels_get_a_content_hash_without_relaxing_expected_sha_rules() {
    let dir = temp_dir();
    let first_path = dir.join("first.bpc");
    let second_path = dir.join("second.bpc");
    let first_bytes = binary_pck(10.0);
    std::fs::write(&first_path, &first_bytes).unwrap();
    std::fs::write(&second_path, binary_pck(11.0)).unwrap();

    let loaded = read_kernel_file(&first_path, KernelExpectation::Any, None).unwrap();
    assert_eq!(loaded.kind(), "pck");
    assert!(loaded.text_sha256.is_none(), "binary kernels keep no text hash");
    assert_eq!(loaded.content_sha256, format!("{:x}", Sha256::digest(&first_bytes)));
    assert!(
        read_kernel_file(&first_path, KernelExpectation::Any, Some(&loaded.content_sha256)).is_err(),
        "an expected SHA for a binary kernel is still rejected as before"
    );

    let mut first = sample();
    first.execute("kernel.load", &json!({"path": first_path})).unwrap();
    let mut second = sample();
    second.execute("kernel.load", &json!({"path": second_path})).unwrap();
    assert_eq!(first.kernel_generation(), second.kernel_generation());
    assert_ne!(kernel_set(&first), kernel_set(&second), "different binary PCK bytes give different identities");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn eop_identity_follows_values_source_and_version_with_canonical_zero_and_nan() {
    let base = eop_identity(Some(&eop(0.0, "user", "1")));
    assert!(base.is_some());
    assert_eq!(eop_identity(None), None);
    assert_eq!(base, eop_identity(Some(&eop(-0.0, "user", "1"))), "-0.0 and +0.0 are the same orientation");
    assert_eq!(eop_identity(Some(&eop(f64::NAN, "user", "1"))), eop_identity(Some(&eop(-f64::NAN, "user", "1"))));
    assert_ne!(base, eop_identity(Some(&eop(0.2, "user", "1"))));
    assert_ne!(base, eop_identity(Some(&eop(0.0, "iers", "1"))), "source is part of the identity");
    assert_ne!(base, eop_identity(Some(&eop(0.0, "user", "2"))), "version is part of the identity");
    assert_ne!(eop_identity(Some(&eop(0.0, "ab", "c"))), eop_identity(Some(&eop(0.0, "a", "bc"))), "length prefixes keep adjacent fields apart");
}

#[test]
fn eop_set_and_undo_restore_the_exact_eop_identity_while_the_revision_moves_on() {
    let mut engine = sample();
    engine.require_scenario_mut().unwrap().eop = None;
    let before = engine.scene_revision().unwrap();
    assert_eq!(before.eop_sha256(), None);

    let params = json!({"ut1MinusUtcS": 0.2, "xp": 0.1, "yp": -0.1});
    engine.execute("eop.set", &params).unwrap();
    let set = engine.scene_revision().unwrap();
    assert!(set.eop_sha256().is_some());

    engine.execute("edit.undo", &Value::Null).unwrap();
    let undone = engine.scene_revision().unwrap();
    assert_eq!(undone.eop_sha256(), before.eop_sha256(), "undo restores the EOP data");
    assert_ne!(undone, before, "the revision itself still invalidates caches");

    engine.execute("eop.set", &params).unwrap();
    assert_eq!(engine.scene_revision().unwrap().eop_sha256(), set.eop_sha256(), "the same values give the same identity");

    // Computed on demand: a direct scenario change is reflected without going through a command.
    engine.require_scenario_mut().unwrap().eop = Some(eop(0.4, "user", "1"));
    assert_ne!(engine.scene_revision().unwrap().eop_sha256(), set.eop_sha256());
}
