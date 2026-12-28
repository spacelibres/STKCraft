//! The auxiliary Lean model enumerates all adjacent pairs before choosing
//! either optimum. Only bounded integers from checked archives reach Lean.
pub(super) const MODEL: &str = r#"
namespace Stkcraft

abbrev IndexedGap := ℕ × ListWindow

-- Direct lookup in the unfiltered tail. Position zero follows prev.
def neighborGap (prev : ℤ) : List ListWindow → ℕ → Option ListWindow
  | [], _ => none
  | y :: _, 0 => some (prev, y.1)
  | y :: ys, i+1 => neighborGap y.2 ys i

def positiveGaps (n : ℕ) (prev : ℤ) : List ListWindow → List IndexedGap
  | [] => []
  | y :: ys =>
    let tail := positiveGaps (n+1) y.2 ys
    if prev < y.1 then (n,prev,y.1) :: tail else tail

theorem gap_membership (n : ℕ) (prev : ℤ) (xs : List ListWindow) (g : IndexedGap) :
    g ∈ positiveGaps n prev xs ↔
    ∃ i, g.1 = n+i ∧ neighborGap prev xs i = some g.2 ∧ g.2.1 < g.2.2 := by
  induction xs generalizing n prev with
  | nil => simp [positiveGaps, neighborGap]
  | cons y ys ih =>
    have step : g ∈ positiveGaps n prev (y :: ys) ↔
        (prev < y.1 ∧ g = (n,prev,y.1)) ∨ g ∈ positiveGaps (n+1) y.2 ys := by
      by_cases h : prev < y.1 <;> simp [positiveGaps,h]
    rw [step, ih]
    constructor
    · rintro (⟨lt,rfl⟩ | ⟨i,a,b,c⟩)
      · exact ⟨0,rfl,rfl,lt⟩
      · exact ⟨i+1,by omega,b,c⟩
    · rintro ⟨i,a,b,c⟩
      cases i with
      | zero =>
        have e : (prev,y.1) = g.2 := Option.some.inj b
        rw [← e] at c
        exact Or.inl ⟨c,Prod.ext a e.symm⟩
      | succ i => exact Or.inr ⟨i,by omega,b,c⟩

def gapSum (gs : List IndexedGap) :=
  gs.foldr (fun g acc => listWidth g.2 + acc) (0 : ℤ)

theorem gap_sum_correct (n : ℕ) (prev : ℤ) (xs : List ListWindow) (h : orderedTail prev xs) :
    gapSum (positiveGaps n prev xs) = (spanTail prev xs).2.2 := by
  induction xs generalizing n prev with
  | nil => rfl
  | cons y ys ih =>
    simp only [orderedTail] at h
    have a := ih (n+1) y.2 h.2.2
    by_cases lt : prev < y.1
    · simp only [positiveGaps,if_pos lt,spanTail]
      change listWidth (prev,y.1) + gapSum (positiveGaps (n+1) y.2 ys) = _
      rw [a]
      rfl
    · simp only [positiveGaps,if_neg lt,spanTail]
      rw [a]
      omega

def gapOptima : List ListWindow → Prop
  | [] => True
  | x :: xs =>
    firstOptimum listWidth (x :: xs) (earliestBest listWidth x xs) ∧
    firstOptimum (fun w => -listWidth w) (x :: xs) (earliestBest (fun w => -listWidth w) x xs)

theorem gap_extrema (prev : ℤ) (xs : List ListWindow) (h : orderedTail prev xs) :
    let gs := positiveGaps 1 prev xs
    (∀ g, g ∈ gs ↔ ∃ i, g.1 = 1+i ∧ neighborGap prev xs i = some g.2 ∧ g.2.1 < g.2.2) ∧
    gapSum gs = (spanTail prev xs).2.2 ∧ gapOptima (gs.map Prod.snd) := by
  refine ⟨gap_membership 1 prev xs, gap_sum_correct 1 prev xs h, ?_⟩
  dsimp only
  cases (positiveGaps 1 prev xs).map Prod.snd with
  | nil => exact True.intro
  | cons x tail => exact ⟨earliestBest_correct _ _ _,earliestBest_correct _ _ _⟩

def gapPick (score : ListWindow → ℤ) (gs : List IndexedGap) :=
  match gs.map Prod.snd with
  | [] => none
  | x :: xs =>
    let p := earliestBest score x xs
    (gs.get? p.1).map (fun (g : IndexedGap) => (g.1,g.1+1,g.2.1,g.2.2,listWidth g.2))

def internalGapSummary (rows : List ListWindow) :=
  let gs := match rows with
    | [] => []
    | x :: xs => positiveGaps 1 x.2 xs
  (rows.length, gs.length, gapSum gs, gapPick listWidth gs, gapPick (fun w => -listWidth w) gs)

end Stkcraft
"#;

use super::*;
use serde_json::{Value, json};
use stkcraft_compute_api::timeline::{
    GAP_EXTREMA_PROOF_SHA256, GAP_EXTREMA_RUST_SHA256, GAP_EXTREMA_THEOREM,
    durations::Series,
    transitions::gap_extrema::{AdjacentGap, GapSummary},
};

pub(super) fn check_binding(root: &Path) -> Result<()> {
    audited!("gap_extrema::check_binding", json!({"theorem":GAP_EXTREMA_THEOREM,"time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, "crates/compute-api/src/timeline/transitions/gap_extrema.rs")?;
        ensure!(format!("{:x}", Sha256::digest(rust)) == GAP_EXTREMA_RUST_SHA256, "changed gap extrema source, review its binding");
        ensure!(
            source(root, "xtask/src/proofs/gap_extrema.rs")? == include_str!("gap_extrema.rs").replace("\r\n", "\n"),
            "stale gap extrema checker"
        );
        ensure!(format!("{:x}", Sha256::digest(MODEL)) == GAP_EXTREMA_PROOF_SHA256, "changed gap extrema proposition");
        Ok(())
    })
}

pub(super) fn claim(series: &Series, intervals: &Value) -> Result<(String, Value)> {
    audited!("gap_extrema::claim", json!({"rows":series.spans.len(),"time_scale":"TAI","unit":"ns"}), {
        ensure!(series.spans.len() <= timeline::MAX_SPANS, "too many gap extrema rows");
        let rows: Vec<_> = series.spans.iter().map(|s| (s.start_ns, s.stop_ns)).collect();
        let s = GapSummary::from_intervals(rows.iter().copied()).context("invalid adjacent intervals")?;
        let interior = (!rows.is_empty()).then(|| s.total_ns.to_string());
        ensure!(intervals.get("interiorGapNs") == Some(&json!(interior)), "gap sum disagrees with envelope");
        let pick = |g: Option<AdjacentGap>| {
            g.map_or_else(
                || String::from("none"),
                |v| format!("some ({},{},{},{},{})", v.before, v.after, v.span.start_ns, v.span.stop_ns, v.span.width_ns),
            )
        };
        let longest = pick(s.extrema.map(|e| e.longest));
        let shortest = pick(s.extrema.map(|e| e.shortest));
        let claim = format!("(Stkcraft.internalGapSummary {rows:?} = ({},{},{},{longest},{shortest}))", s.interval_count, s.count, s.total_ns);
        Ok((claim, s.as_json()))
    })
}
