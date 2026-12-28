//! Integer interval list envelope and first extrema. Only checked numeric
//! pairs are emitted into Lean. No command text or labels enter a claim.
pub(super) const MODEL: &str = r#"
namespace Stkcraft

-- Select the earliest maximum of a score. Negating the width selects a
-- minimum. The proof quantifies over all positions, including equal scores.
abbrev ListWindow := ℤ × ℤ

def earliestBest (score : ListWindow → ℤ) (x : ListWindow) : List ListWindow → ℕ × ListWindow
  | [] => (0, x)
  | y :: ys =>
    let p := earliestBest score y ys
    if score x ≥ score p.2 then (0, x) else (p.1 + 1, p.2)

def firstOptimum (score : ListWindow → ℤ) (xs : List ListWindow) (p : ℕ × ListWindow) : Prop :=
  xs.get? p.1 = some p.2 ∧
  ∀ i y, xs.get? i = some y →
    score y ≤ score p.2 ∧ (score y = score p.2 → p.1 ≤ i)

theorem earliestBest_correct (score : ListWindow → ℤ) (x : ListWindow) (xs : List ListWindow) :
    firstOptimum score (x :: xs) (earliestBest score x xs) := by
  induction xs generalizing x with
  | nil =>
    refine ⟨rfl, ?_⟩
    intro i z hz
    cases i with
    | zero =>
      have h : x = z := Option.some.inj hz
      subst z
      exact ⟨le_rfl, fun _ => le_rfl⟩
    | succ => cases hz
  | cons y ys ih =>
    let p := earliestBest score y ys
    have h : firstOptimum score (y :: ys) p := ih y
    rw [earliestBest]
    change firstOptimum score _ (if score x ≥ score p.2 then (0,x) else (p.1+1,p.2))
    split
    · rename_i better
      refine ⟨rfl, ?_⟩
      intro i z hz
      refine ⟨?_, fun _ => Nat.zero_le _⟩
      cases i with
      | zero =>
        have eq : x = z := Option.some.inj hz
        subst z
        exact le_rfl
      | succ j => exact le_trans (h.2 j z hz).1 better
    · rename_i worse
      refine ⟨h.1, ?_⟩
      intro i z hz
      cases i with
      | zero =>
        have eq : x = z := Option.some.inj hz
        subst z
        have lt : score x < score p.2 := lt_of_not_ge worse
        exact ⟨le_of_lt lt, fun e => (ne_of_lt lt e).elim⟩
      | succ j =>
        have a := h.2 j z hz
        exact ⟨a.1, fun e => Nat.succ_le_succ (a.2 e)⟩

def spanTail (prev : ℤ) : List ListWindow → ℤ × ℤ × ℤ
  | [] => (prev, 0, 0)
  | y :: ys =>
    let p := spanTail y.2 ys
    (p.1, (y.2 - y.1) + p.2.1, (y.1 - prev) + p.2.2)

def orderedTail (prev : ℤ) : List ListWindow → Prop
  | [] => True
  | y :: ys => prev ≤ y.1 ∧ y.1 < y.2 ∧ orderedTail y.2 ys

theorem spanTail_correct (prev : ℤ) (xs : List ListWindow) (h : orderedTail prev xs) :
    let p := spanTail prev xs
    0 ≤ p.2.1 ∧ 0 ≤ p.2.2 ∧ p.2.1 + p.2.2 = p.1 - prev := by
  induction xs generalizing prev with
  | nil => simp [spanTail]
  | cons y ys ih =>
    simp only [orderedTail] at h
    have a := ih y.2 h.2.2
    simp only [spanTail] at *
    omega

def listWidth (x : ListWindow) := x.2 - x.1

theorem interval_extrema (x : ListWindow) (xs : List ListWindow)
    (h : x.1 < x.2) (ordered : orderedTail x.2 xs) :
    let t := spanTail x.2 xs
    let total := listWidth x + t.2.1
    firstOptimum listWidth (x :: xs) (earliestBest listWidth x xs) ∧
    firstOptimum (fun w => -listWidth w) (x :: xs) (earliestBest (fun w => -listWidth w) x xs) ∧
    0 < total ∧ 0 ≤ t.2.2 ∧ total + t.2.2 = t.1 - x.1 ∧ total ≤ t.1 - x.1 := by
  refine ⟨earliestBest_correct _ _ _, earliestBest_correct _ _ _, ?_⟩
  have a := spanTail_correct x.2 xs ordered
  simp only [listWidth] at *
  omega

def listPick (p : ℕ × ListWindow) := (p.1+1, p.2.1, p.2.2, listWidth p.2)

def listExtrema : List ListWindow → Option ((ℤ × ℤ × ℤ) × ℤ × ℤ × (ℕ × ℤ × ℤ × ℤ) × (ℕ × ℤ × ℤ × ℤ))
  | [] => none
  | x :: xs =>
    let t := spanTail x.2 xs
    some ((x.1,t.1,t.1-x.1), listWidth x+t.2.1, t.2.2,
      listPick (earliestBest listWidth x xs), listPick (earliestBest (fun w => -listWidth w) x xs))

end Stkcraft
"#;

use super::*;
use serde_json::{Value, json};
use stkcraft_compute_api::timeline::{
    EXTREMA_PROOF_SHA256, EXTREMA_RUST_SHA256, EXTREMA_THEOREM,
    durations::Series,
    transitions::extrema::{IntervalSummary, NumberedInterval},
};

pub(super) fn check_binding(root: &Path) -> Result<()> {
    audited!("extrema::check_binding", json!({"theorem":EXTREMA_THEOREM,"time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, "crates/compute-api/src/timeline/transitions/extrema.rs")?;
        ensure!(format!("{:x}", Sha256::digest(rust)) == EXTREMA_RUST_SHA256, "changed interval extrema source, review its binding");
        ensure!(source(root, "xtask/src/proofs/extrema.rs")? == include_str!("extrema.rs").replace("\r\n", "\n"), "stale extrema checker");
        ensure!(format!("{:x}", Sha256::digest(MODEL)) == EXTREMA_PROOF_SHA256, "changed extrema proposition");
        Ok(())
    })
}

pub(super) fn claim(series: &Series) -> Result<(String, Value)> {
    audited!("extrema::claim", json!({"rows":series.spans.len(),"time_scale":"TAI","unit":"ns","total_ns":series.total_ns.to_string()}), {
        ensure!(series.spans.len() <= timeline::MAX_SPANS, "too many extrema rows");
        let xs: Vec<_> = series.spans.iter().map(|s| (s.start_ns, s.stop_ns)).collect();
        let s = IntervalSummary::from_intervals(xs.iter().copied()).context("invalid extrema intervals")?;
        ensure!(s.total_ns == series.total_ns, "extrema total mismatch");
        let expected = match s.extrema {
            None => String::from("none"),
            Some(e) => {
                let pick = |p: NumberedInterval| (p.number, p.span.start_ns, p.span.stop_ns, p.span.width_ns);
                let span = (e.span.start_ns, e.span.stop_ns, e.span.width_ns);
                format!("some ({span:?},{},{},{:?},{:?})", s.total_ns, e.interior_gap_ns, pick(e.longest), pick(e.shortest))
            }
        };
        Ok((format!("(Stkcraft.listExtrema {xs:?} = {expected})"), s.as_json()))
    })
}
