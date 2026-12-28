// Widths are exact elapsed TAI nanoseconds. Start the index at one for
// the public result. The predicate never compares rounded display seconds.
pub(super) const MODEL: &str = r#"
namespace Stkcraft

def durationRows (lo hi : ℤ) (n : ℕ) : List ℤ → List (ℕ × ℤ)
  | [] => []
  | w :: ws =>
    let tail := durationRows lo hi (n + 1) ws
    if decide (lo ≤ w) && decide (w ≤ hi) then (n,w) :: tail else tail

def durationTotal (lo hi : ℤ) : List ℤ → ℤ
  | [] => 0
  | w :: ws => if w < lo ∨ hi < w then durationTotal lo hi ws
               else w + durationTotal lo hi ws

theorem duration_selection (lo hi : ℤ) (n : ℕ) (ws : List ℤ) :
    (durationRows lo hi n ws).Pairwise (fun a b => a.1 < b.1) ∧
    (∀ p ∈ durationRows lo hi n ws, n ≤ p.1) ∧
    (∀ p, p ∈ durationRows lo hi n ws ↔
      p ∈ ws.enumFrom n ∧ lo ≤ p.2 ∧ p.2 ≤ hi) ∧
    ((durationRows lo hi n ws).map Prod.snd).sum = durationTotal lo hi ws := by
  induction ws generalizing n with
  | nil => simp [durationRows, durationTotal, List.enumFrom]
  | cons w ws ih =>
    obtain ⟨ordered, lower, exactRows, total⟩ := ih (n+1)
    simp only [durationRows, Bool.and_eq_true, decide_eq_true_eq, durationTotal, List.enumFrom]
    by_cases fits : lo ≤ w ∧ w ≤ hi
    · rw [if_pos fits, if_neg (by omega)]
      refine ⟨?_, ?_, ?_, ?_⟩
      · rw [List.pairwise_cons]
        exact ⟨fun p hp => lower p hp, ordered⟩
      · intro p hp
        rcases List.mem_cons.mp hp with h|h
        · subst p
          exact le_rfl
        · exact le_trans (by omega : n ≤ n+1) (lower p h)
      · intro p
        rw [List.mem_cons, List.mem_cons, exactRows]
        constructor
        · rintro (rfl|⟨h,hw⟩)
          · exact ⟨Or.inl rfl, fits⟩
          · exact ⟨Or.inr h,hw⟩
        · rintro ⟨h|h,hw⟩
          · exact Or.inl h
          · exact Or.inr ⟨h,hw⟩
      · simp only [List.map_cons, List.sum_cons, total]
    · rw [if_neg fits, if_pos (by omega)]
      refine ⟨ordered, fun p hp => le_trans (by omega : n ≤ n+1) (lower p hp), ?_, total⟩
      intro p
      rw [List.mem_cons, exactRows]
      constructor
      · exact fun ⟨h, hw⟩ => ⟨Or.inr h, hw⟩
      · rintro ⟨h|h,hw⟩
        · subst p
          exact (fits hw).elim
        · exact ⟨h,hw⟩

end Stkcraft
"#;

use super::*;
use stkcraft_compute_api::timeline::{DURATION_PROOF_SHA256, DURATION_RUST_SHA256, DURATION_THEOREM};

pub(super) fn check_binding(root: &Path) -> Result<()> {
    audited!("duration::check_binding", serde_json::json!({"theorem":DURATION_THEOREM,"time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, "crates/compute-api/src/timeline/transitions/filter.rs")?;
        ensure!(format!("{:x}", Sha256::digest(rust)) == DURATION_RUST_SHA256, "changed duration selection source, review the binding");
        ensure!(source(root, "xtask/src/proofs/duration.rs")? == include_str!("duration.rs").replace("\r\n", "\n"), "stale duration checker");
        ensure!(format!("{:x}", Sha256::digest(MODEL)) == DURATION_PROOF_SHA256, "changed selection proposition");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_pins_require_the_reviewed_inputs() {
        let root = crate::repo_root();
        check_binding(&root).unwrap();
        assert!(check_binding(&root.join("crates")).is_err());
    }
}
