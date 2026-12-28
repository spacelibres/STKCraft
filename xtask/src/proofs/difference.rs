//! The formal model cuts intervals directly, independently of the Rust
//! event sweep. The proposition is checked in Lean with the pinned mathlib.
pub(super) const MODEL: &str = r#"
namespace Stkcraft

abbrev PairRow := ℤ × ℤ

def inRow (t : ℤ) (x : PairRow) : Prop := x.1 ≤ t ∧ t < x.2
def inRows (t : ℤ) (xs : List PairRow) : Prop := ∃ x ∈ xs, inRow t x

-- Cut one half-open row at both ends of the excluded interval.
def pairCut (x y : PairRow) : List PairRow :=
  if x.2 ≤ y.1 ∨ y.2 ≤ x.1 ∨ y.2 ≤ y.1 then [x] else
  (if x.1 < y.1 then [(x.1,y.1)] else []) ++
  (if y.2 < x.2 then [(y.2,x.2)] else [])

def pairRemove : List PairRow → List PairRow → List PairRow
  | xs, [] => xs
  | xs, y :: ys => pairRemove (xs.bind fun x => pairCut x y) ys

def pairPut (x : PairRow) : List PairRow → List PairRow
  | [] => [x]
  | y :: ys => if x.1 ≤ y.1 then x :: y :: ys else y :: pairPut x ys

def pairSort (xs : List PairRow) := xs.foldr pairPut []

def pairJoin (x : PairRow) : List PairRow → List PairRow
  | [] => [x]
  | y :: ys =>
    if x.2 = y.1 ∧ x.1 < x.2 ∧ y.1 < y.2 then (x.1,y.2) :: ys else x :: y :: ys

def pairRuns (xs : List PairRow) := xs.foldr pairJoin []
def pairMinus (a b : List PairRow) := pairRuns (pairRemove a b)
def pairXor (a b : List PairRow) :=
  pairRuns (pairSort (pairMinus a b ++ pairMinus b a))

private theorem pair_cons (t : ℤ) (x : PairRow) (xs : List PairRow) :
    inRows t (x :: xs) ↔ inRow t x ∨ inRows t xs := by
  simp [inRows, or_and_right, exists_or]

private theorem pair_append (t : ℤ) (xs ys : List PairRow) :
    inRows t (xs ++ ys) ↔ inRows t xs ∨ inRows t ys := by
  simp [inRows, or_and_right, exists_or]

private theorem pair_cut (t : ℤ) (x y : PairRow) :
    inRows t (pairCut x y) ↔ inRow t x ∧ ¬ inRow t y := by
  unfold pairCut
  split_ifs <;> simp [inRows, inRow, or_and_right, exists_or] <;> omega

private theorem pair_remove (t : ℤ) (a b : List PairRow) :
    inRows t (pairRemove a b) ↔ inRows t a ∧ ¬ inRows t b := by
  induction b generalizing a with
  | nil => simp [pairRemove, inRows]
  | cons y ys ih =>
    have cut : inRows t (a.bind fun x => pairCut x y) ↔ inRows t a ∧ ¬ inRow t y := by
      constructor
      · rintro ⟨r,hr,ht⟩
        obtain ⟨x,hx,hrx⟩ := List.mem_bind.mp hr
        obtain ⟨a',b'⟩ := (pair_cut t x y).mp ⟨r,hrx,ht⟩
        exact ⟨⟨x,hx,a'⟩,b'⟩
      · rintro ⟨⟨x,hx,ht⟩,hy⟩
        obtain ⟨r,hr,tr⟩ := (pair_cut t x y).mpr ⟨ht,hy⟩
        exact ⟨r,List.mem_bind.mpr ⟨x,hx,hr⟩,tr⟩
    rw [pairRemove, ih, cut, pair_cons, not_or, and_assoc]

private theorem pair_sort (t : ℤ) (xs : List PairRow) :
    inRows t (pairSort xs) ↔ inRows t xs := by
  have put (x : PairRow) (ys : List PairRow) :
      inRows t (pairPut x ys) ↔ inRow t x ∨ inRows t ys := by
    induction ys with
    | nil => exact pair_cons t x []
    | cons y ys ih =>
      rw [pairPut]
      split
      · exact pair_cons t x _
      · rw [pair_cons, ih, pair_cons, or_left_comm]
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    change inRows t (pairPut x (pairSort xs)) ↔ _
    exact (put x _).trans ((or_congr Iff.rfl ih).trans (pair_cons t x xs).symm)

private theorem pair_runs (t : ℤ) (xs : List PairRow) :
    inRows t (pairRuns xs) ↔ inRows t xs := by
  have ins (x : PairRow) (ys : List PairRow) :
      inRows t (pairJoin x ys) ↔ inRow t x ∨ inRows t ys := by
    cases ys with
    | nil => exact pair_cons t x []
    | cons y rest =>
      simp only [pairJoin]
      split_ifs
      · rw [pair_cons, pair_cons, ← or_assoc]
        apply or_congr_left'
        simp only [inRow]
        omega
      · exact pair_cons t x _
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    change inRows t (pairJoin x (pairRuns xs)) ↔ _
    exact (ins x _).trans ((or_congr Iff.rfl ih).trans (pair_cons t x xs).symm)

theorem pair_difference (a b : List PairRow) (t : ℤ) :
    (inRows t (pairMinus a b) ↔ inRows t a ∧ ¬ inRows t b) ∧
    (inRows t (pairMinus b a) ↔ inRows t b ∧ ¬ inRows t a) ∧
    (inRows t (pairXor a b) ↔
        (inRows t a ∧ ¬ inRows t b) ∨ (inRows t b ∧ ¬ inRows t a)) ∧
    (inRows t (pairXor a b) ↔ inRows t (pairXor b a)) ∧
    ¬ (inRows t (pairMinus a b) ∧ inRows t (pairMinus b a)) := by
  simp only [pairXor, pairMinus, pair_runs, pair_sort, pair_append, pair_remove]
  exact ⟨True.intro, True.intro, True.intro, or_comm, fun h => h.1.2 h.2.1⟩

def pairTotal (xs : List PairRow) :=
  xs.foldr (fun r s => r.2 - r.1 + s) (0 : ℤ)

def pairSummary (a b : List PairRow) :=
  let f := pairMinus a b
  let g := pairMinus b a
  let x := pairXor a b
  (f,g,x,pairTotal f,pairTotal g,pairTotal x)

end Stkcraft
"#;

use super::*;
use serde_json::{Value, json};
use stkcraft_compute_api::timeline::{PAIR_PROOF_SHA256, PAIR_RUST_SHA256, PAIR_THEOREM, durations::DurationAudit};

pub(super) fn check_binding(root: &Path) -> Result<()> {
    audited!("difference::check_binding", json!({"theorem":PAIR_THEOREM,"time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, "crates/compute-api/src/timeline/transitions/difference.rs")?;
        ensure!(format!("{:x}", Sha256::digest(rust)) == PAIR_RUST_SHA256, "changed pair difference source, review its binding");
        ensure!(source(root, "xtask/src/proofs/difference.rs")? == include_str!("difference.rs").replace("\r\n", "\n"), "stale difference checker");
        ensure!(format!("{:x}", Sha256::digest(MODEL)) == PAIR_PROOF_SHA256, "changed pair difference proposition");
        Ok(())
    })
}

/// Only parsed integer values enter Lean, never wire strings. The caller
/// has already checked the source digests and every transition reference.
pub(super) fn claim(audit: &DurationAudit, index: &Value) -> Result<(String, Value)> {
    audited!("difference::claim", json!({"result_sha256":audit.result_sha256,"unit":"ns","time_scale":"TAI"}), {
        let source = |key: &str| -> Result<(usize, Vec<(i128, i128)>)> {
            let n = index.get(key).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).context("invalid operand")?;
            let lane = n.checked_sub(1).and_then(|i| audit.series.get(i)).filter(|s| s.label == "source").context("not a source lane")?;
            Ok((n, lane.spans.iter().map(|s| (s.start_ns, s.stop_ns)).collect()))
        };
        let (left, a) = source("leftSource")?;
        let (right, b) = source("rightSource")?;
        ensure!(left != right && index.get("sourceSetSha256").and_then(Value::as_str) == Some(&audit.source_set_sha256), "invalid source binding");
        let mut result = Vec::new();
        let mut totals = Vec::new();
        for key in ["minus", "reverseMinus", "xor"] {
            let item = index.get(key).context("missing difference lane")?;
            let rows = item.get("windows").and_then(Value::as_array).context("missing difference rows")?;
            ensure!(rows.len() <= a.len() + b.len(), "too many difference rows");
            let mut windows = Vec::new();
            for row in rows {
                let ns = |k: &str| row.get(k).and_then(Value::as_str).and_then(|s| s.parse::<i128>().ok()).context("invalid tick");
                windows.push((ns("startOffsetNs")?, ns("stopOffsetNs")?));
            }
            result.push(windows);
            totals.push(item.get("totalNs").and_then(Value::as_str).and_then(|s| s.parse::<u128>().ok()).context("invalid difference width")?);
        }
        let ([f, g, x], [u, v, w]) = (result.as_slice(), totals.as_slice()) else { anyhow::bail!("incomplete difference") };
        let claim = format!("(Stkcraft.pairSummary {a:?} {b:?} = ({f:?},{g:?},{x:?},{u},{v},{w}) ∧ ({u} : ℤ) + {v} = {w})");
        let proof = json!({"contextSha256":index.get("contextSha256"),"leftSource":left,"rightSource":right,"operands":index.get("operands"),
            "algorithm":index.get("algorithm"),"theorem":PAIR_THEOREM,"proofSha256":PAIR_PROOF_SHA256,"rustSourceSha256":PAIR_RUST_SHA256,
            "minus":f.iter().map(|(a,b)|[a.to_string(),b.to_string()]).collect::<Vec<_>>(),
            "reverseMinus":g.iter().map(|(a,b)|[a.to_string(),b.to_string()]).collect::<Vec<_>>(),
            "xor":x.iter().map(|(a,b)|[a.to_string(),b.to_string()]).collect::<Vec<_>>(),
            "totalNs":{"minus":u.to_string(),"reverseMinus":v.to_string(),"xor":w.to_string()},
            "checks":["sourceIntervalSubtraction","reverseSubtraction","symmetricDifference","endpoints","totalNs","disjointSum"]});
        Ok((claim, proof))
    })
}
