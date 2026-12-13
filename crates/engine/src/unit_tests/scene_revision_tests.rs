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

/// Synthetic binary PCK (DAF, one type 2 segment for frame 31008 relative to frame 1).
fn binary_pck(angle: f64) -> Vec<u8> {
    const RECORD: usize = 1024;
    fn i32_at(bytes: &mut [u8], offset: usize, value: i32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn f64_at(bytes: &mut [u8], offset: usize, value: f64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    let data = [0.0, 1000.0, angle, 20.0, 30.0, 0.0, 2000.0, 5.0, 1.0];
    let data_offset = 3 * RECORD;
    let begin = (data_offset / 8 + 1) as i32;
    let end = begin + data.len() as i32 - 1;
    let length = (data_offset + data.len() * 8).div_ceil(RECORD) * RECORD;
    let mut bytes = vec![0u8; length];
    bytes[..8].copy_from_slice(b"DAF/PCK ");
    i32_at(&mut bytes, 8, 2);
    i32_at(&mut bytes, 12, 5);
    i32_at(&mut bytes, 76, 2);
    i32_at(&mut bytes, 80, 2);
    let summary = RECORD;
    f64_at(&mut bytes, summary, 0.0);
    f64_at(&mut bytes, summary + 8, 0.0);
    f64_at(&mut bytes, summary + 16, 1.0);
    f64_at(&mut bytes, summary + 24, -2000.0);
    f64_at(&mut bytes, summary + 32, 2000.0);
    for (index, value) in [31008, 1, 2].into_iter().enumerate() {
        i32_at(&mut bytes, summary + 40 + index * 4, value);
    }
    i32_at(&mut bytes, summary + 52, begin);
    i32_at(&mut bytes, summary + 56, end);
    for (index, value) in data.into_iter().enumerate() {
        f64_at(&mut bytes, data_offset + index * 8, value);
    }
    bytes
}

#[test]
fn same_kernel_count_with_different_content_has_a_different_kernel_set_identity() {
    let mut first = sample();
    let mut second = sample();
    let empty = kernel_set(&first);
    assert_eq!(empty.len(), 64);
    first.kernels.push(kernel(KernelLoadOrigin::Manual, "aa"));
    second.kernels.push(kernel(KernelLoadOrigin::Manual, "bb"));
    assert_eq!(first.kernel_generation(), second.kernel_generation(), "the count alone cannot tell them apart");
    assert_ne!(kernel_set(&first), kernel_set(&second));
    assert_ne!(kernel_set(&first), empty);

    let mut same = sample();
    same.kernels.push(kernel(KernelLoadOrigin::Manual, "aa"));
    assert_eq!(kernel_set(&same), kernel_set(&first), "equal content in another engine has an equal identity");

    let mut managed = sample();
    managed.kernels.push(kernel(KernelLoadOrigin::Managed, "aa"));
    assert_ne!(kernel_set(&managed), kernel_set(&first), "provenance is part of the identity");
}

#[test]
fn kernel_priority_order_is_part_of_the_identity() {
    let mut forward = sample();
    forward.kernels.push(kernel(KernelLoadOrigin::Manual, "aa"));
    forward.kernels.push(kernel(KernelLoadOrigin::Manual, "bb"));
    let mut reverse = sample();
    reverse.kernels.push(kernel(KernelLoadOrigin::Manual, "bb"));
    reverse.kernels.push(kernel(KernelLoadOrigin::Manual, "aa"));
    assert_ne!(kernel_set(&forward), kernel_set(&reverse));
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
