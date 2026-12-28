// Pure list selection on the proven duration predicate. The full sweep
// remains the input to coverage and gap accounting, never the selection.
pub(super) const MODEL: &str = r#"
namespace Stkcraft

def ordinalCut (last : Bool) (k : ℕ) (rows : List (ℕ × ℤ)) :=
  if last then rows.drop (rows.length - k) else rows.take k

theorem ordinal_selection (lo hi : ℤ) (ws : List ℤ) (last : Bool) (k : ℕ) :
    let rows := durationRows lo hi 1 ws
    let kept := ordinalCut last k rows
    kept.length = min k rows.length ∧
    kept.Pairwise (fun a b => a.1 < b.1) ∧
    (∀ p ∈ kept, p ∈ ws.enumFrom 1 ∧ lo ≤ p.2 ∧ p.2 ≤ hi) ∧
    ∃ left right, rows = left ++ kept ++ right ∧
      (if last then right = [] else left = []) ∧
      (left.map Prod.snd).sum + (kept.map Prod.snd).sum + (right.map Prod.snd).sum =
        durationTotal lo hi ws := by
  intro rows kept
  obtain ⟨ordered, _, bound, total⟩ := duration_selection lo hi 1 ws
  have sub : kept.Sublist rows := by
    cases last
    · exact List.take_sublist k rows
    · exact List.drop_sublist (rows.length - k) rows
  refine ⟨?_, List.Pairwise.sublist sub ordered, ?_, ?_⟩
  · cases last
    · exact List.length_take k rows
    · change (rows.drop (rows.length - k)).length = _
      rw [List.length_drop]
      omega
  · intro p hp
    exact (bound p).mp (sub.subset hp)
  · have split : ∃ l r, rows = l ++ kept ++ r ∧
        (if last then r = [] else l = []) := by
      cases last
      · exact ⟨[], rows.drop k, (List.take_append_drop k rows).symm, rfl⟩
      · refine ⟨rows.take (rows.length - k), [], ?_, rfl⟩
        rw [List.append_nil]
        exact (List.take_append_drop (rows.length - k) rows).symm
    obtain ⟨l,r,h,side⟩ := split
    refine ⟨l,r,h,side,?_⟩
    change (rows.map Prod.snd).sum = _ at total
    rw [h, List.map_append, List.map_append, List.sum_append, List.sum_append] at total
    exact total

def laneWidths (lane : Bool) : List Run → List ℤ
  | [] => []
  | (tag,a,b) :: xs =>
    if tag = lane then (b-a) :: laneWidths lane xs else laneWidths lane xs

def keptNs (lo hi : ℤ) (last : Bool) (k : ℕ) (lane : Bool) (runs : List Run) :=
  ((ordinalCut last k (durationRows lo hi 1 (laneWidths lane runs))).map Prod.snd).sum

private theorem nonnegative_widths (l : List (ℕ × ℤ)) (h : ∀ p ∈ l, 0 ≤ p.2) :
    0 ≤ (l.map Prod.snd).sum := by
  induction l with
  | nil => simp
  | cons p ps ih =>
    simp only [List.map_cons, List.sum_cons]
    exact add_nonneg (h p (by simp)) (ih (fun q hq => h q (List.mem_cons_of_mem p hq)))

private theorem lane_budget (a b lo hi : ℤ) (last : Bool) (k : ℕ) (lane : Bool)
    (runs : List Run) (h : joined a b runs = true) (hn : 0 ≤ lo) :
    0 ≤ keptNs lo hi last k lane runs ∧ keptNs lo hi last k lane runs ≤ elapsed lane runs := by
  have budget : durationTotal lo hi (laneWidths lane runs) ≤ elapsed lane runs := by
    induction runs generalizing a with
    | nil => simp [laneWidths, durationTotal, elapsed]
    | cons x xs ih =>
      rcases x with ⟨tag,u,v⟩
      simp only [joined, Bool.and_eq_true, decide_eq_true_eq] at h
      specialize ih v h.2
      by_cases same : tag = lane
      · simp only [elapsed, laneWidths, if_pos same, durationTotal]
        split_ifs <;> omega
      · simpa only [elapsed, laneWidths, if_neg same, zero_add] using ih
  let ws := laneWidths lane runs
  obtain ⟨_,_,_,l,r,split,_,s⟩ := ordinal_selection lo hi ws last k
  have pos : ∀ p ∈ durationRows lo hi 1 ws, 0 ≤ p.2 :=
    fun p hp => le_trans hn (((duration_selection lo hi 1 ws).2.2.1 p).mp hp).2.1
  rw [split] at pos
  simp only [List.mem_append] at pos
  have hl := nonnegative_widths l (fun p hp => pos p (Or.inl (Or.inl hp)))
  have hr := nonnegative_widths r (fun p hp => pos p (Or.inr hp))
  refine ⟨nonnegative_widths _ (fun p hp => pos p (Or.inl (Or.inr hp))), ?_⟩
  apply le_trans _ budget
  rw [← s]
  exact le_trans (le_add_of_nonneg_left hl) (le_add_of_nonneg_right hr)

theorem ordinal_partition (a b lo hi : ℤ) (last : Bool) (k : ℕ) (runs : List Run)
    (h : joined a b runs = true) (hn : 0 ≤ lo) :
    let covered := keptNs lo hi last k true runs
    let gaps := keptNs lo hi last k false runs
    0 ≤ covered ∧ 0 ≤ gaps ∧
    0 ≤ elapsed true runs - covered ∧ 0 ≤ elapsed false runs - gaps ∧
    covered + gaps + (elapsed true runs - covered) + (elapsed false runs - gaps) = b - a ∧
    ∀ t, hits true t runs + hits false t runs = if a ≤ t ∧ t < b then 1 else 0 := by
  obtain ⟨_,total,counts⟩ := timeline_partition a b runs h
  obtain ⟨ca,cb⟩ := lane_budget a b lo hi last k true runs h hn
  obtain ⟨ga,gb⟩ := lane_budget a b lo hi last k false runs h hn
  exact ⟨ca,ga,sub_nonneg.mpr cb,sub_nonneg.mpr gb,by omega,counts⟩

end Stkcraft
"#;

use super::*;
use stkcraft_compute_api::timeline::{ORDINAL_PROOF_SHA256, ORDINAL_RUST_SHA256, ORDINAL_THEOREM};

pub(super) fn check_binding(root: &Path) -> Result<()> {
    audited!("ordinal::check_binding", serde_json::json!({"theorem":ORDINAL_THEOREM,"time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, "crates/compute-api/src/timeline/transitions/ordinal.rs")?;
        ensure!(format!("{:x}", Sha256::digest(rust)) == ORDINAL_RUST_SHA256, "changed ordinal selection source, review the binding");
        ensure!(source(root, "xtask/src/proofs/ordinal.rs")? == include_str!("ordinal.rs").replace("\r\n", "\n"), "stale ordinal checker");
        ensure!(format!("{:x}", Sha256::digest(MODEL)) == ORDINAL_PROOF_SHA256, "changed selection proposition");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinal_pins_require_the_reviewed_inputs() {
        let root = crate::repo_root();
        check_binding(&root).unwrap();
        assert!(check_binding(&root.join("crates")).is_err());
    }
}
