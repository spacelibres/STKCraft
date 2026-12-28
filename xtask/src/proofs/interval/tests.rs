use super::*;

#[test]
fn only_the_reviewed_interval_expression_is_accepted() {
    let root = crate::repo_root();
    let text = source(&root, RUST).unwrap();
    check_expression(&text).unwrap();
    for (old, new) in [
        ("fn accumulate_interval_ns(total: u128", "fn accumulate_interval_ns(total: i128"),
        ("let width = stop.abs_diff(start);", "let width = stop.abs_diff(0);"),
        ("if start < stop { total.checked_add", "if start <= stop { total.checked_add"),
        ("total.checked_add(width)", "total.wrapping_add(width)"),
        ("|sum| (width, sum)", "|sum| (sum, width)"),
        ("let width = stop.abs_diff(start);", "if total == 0 { return None; } let width = stop.abs_diff(start);"),
        ("mathlib::access::accumulate_interval_ns", "other::trace"),
    ] {
        let changed = text.replace(old, new);
        assert_ne!(changed, text);
        assert!(check_expression(&changed).is_err(), "{old}");
    }
    assert!(check_expression("").is_err());
    assert!(inputs(&root.join("crates")).is_err());
}

#[test]
fn fixed_width_binding_tracks_the_checked_file_and_registered_inputs() {
    let root = crate::repo_root();
    let binding = inputs(&root).unwrap();
    let proofs = stkcraft_mathlib::evidence::records().unwrap();
    let axioms = ALLOWED_AXIOMS.map(String::from);
    let original = record(&binding, &proofs, &axioms).unwrap();
    check_record(&original, &source(&root, FILE).unwrap()).unwrap();
    for altered in [(&binding.1, &binding.1), (&binding.0, &binding.0)] {
        let text = record(&(altered.0.clone(), altered.1.clone()), &proofs, &axioms).unwrap();
        assert!(check_record(&original, &text).is_err());
    }
    let mut changed = proofs.clone();
    changed.iter_mut().find(|r| r.formula_id == "access.interval.accumulate").unwrap().inputs_sha256.clear();
    assert!(check_record(&original, &record(&binding, &changed, &axioms).unwrap()).is_err());
    assert!(record(&binding, &[], &axioms).is_err());
    assert!(record(&binding, &proofs, &["sorryAx".into()]).is_err());
}

// Arithmetic boundaries only. No orbit or clock observation is inferred.
// The reference uses arbitrary precision signed subtraction and addition,
// independent of both the Rust primitive pair and the modular Lean model.
#[test]
fn boundary_grid_agrees_with_unbounded_integers() {
    use num_bigint::BigInt;
    use stkcraft_mathlib::formulas::access::accumulate_interval_ns;

    let anchors = [i128::MIN, i128::MIN + 1, -1, 0, 1, i128::MAX - 1, i128::MAX];
    let mut points = BTreeSet::from(anchors);
    for shift in 0..127 {
        let power = 1i128 << shift;
        for delta in [-1, 0, 1] {
            points.extend([power + delta, -power + delta]);
        }
    }
    let mut pairs = BTreeSet::new();
    for &a in &points {
        for b in anchors.into_iter().chain([a, -a.saturating_abs(), a.saturating_abs(), a.saturating_add(1), a.saturating_sub(1)]) {
            pairs.extend([(a, b), (b, a)]);
        }
    }
    let max = BigInt::from(u128::MAX);
    let mut accepted = 0;
    let mut rejected_order = 0;
    let mut rejected_overflow = 0;
    let mut exact_max = 0;
    let mut one_over = 0;
    for &(a, b) in &pairs {
        let width = BigInt::from(b) - BigInt::from(a);
        let mut totals = BTreeSet::from([0, 1, 1u128 << 127, u128::MAX - 1, u128::MAX]);
        let boundary = &max - &width;
        for delta in [-1i32, 0, 1] {
            if let Ok(t) = u128::try_from(&boundary + delta) {
                totals.insert(t);
            }
        }
        for t in totals {
            let sum = BigInt::from(t) + &width;
            let expected = if width <= BigInt::from(0) {
                rejected_order += 1;
                None
            } else if sum > max {
                rejected_overflow += 1;
                one_over += usize::from(sum == &max + 1);
                None
            } else {
                accepted += 1;
                exact_max += usize::from(sum == max);
                Some((u128::try_from(&width).unwrap(), u128::try_from(sum).unwrap()))
            };
            assert_eq!(accumulate_interval_ns(t, a, b), expected, "total={t}, start={a}, stop={b}");
        }
    }
    assert!(exact_max > 0 && one_over > 0 && rejected_order > 0 && accepted > exact_max);
    println!(
        "GRID points={} pairs={} accepted={accepted} order={rejected_order} overflow={rejected_overflow} exact_max={exact_max} one_over={one_over}",
        points.len(),
        pairs.len()
    );
}
