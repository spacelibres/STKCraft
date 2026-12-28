// A run contains its lane (true for any, false for gaps) and signed TAI
// offsets. Multiplicity counts rows, so duplicate rows cannot hide in a set.
pub(super) const MODEL: &str = r#"
namespace Stkcraft
abbrev Run := Bool × ℤ × ℤ

def joined (lo hi : ℤ) : List Run → Bool
  | [] => decide (lo = hi)
  | (_, a, b) :: xs => decide (a = lo ∧ a < b) && joined b hi xs

def elapsed (lane : Bool) : List Run → ℤ
  | [] => 0
  | (tag, a, b) :: xs => (if tag = lane then b - a else 0) + elapsed lane xs

def hits (lane : Bool) (t : ℤ) : List Run → ℕ
  | [] => 0
  | (tag, a, b) :: xs =>
      (if tag = lane ∧ a ≤ t ∧ t < b then 1 else 0) + hits lane t xs

theorem timeline_partition (lo hi : ℤ) (rows : List Run)
    (h : joined lo hi rows = true) :
    lo ≤ hi ∧ elapsed true rows + elapsed false rows = hi - lo ∧
    ∀ t : ℤ, hits true t rows + hits false t rows =
      if lo ≤ t ∧ t < hi then 1 else 0 := by
  induction rows generalizing lo with
  | nil =>
    simp only [joined, decide_eq_true_eq] at h
    subst lo
    refine ⟨le_rfl, by simp [elapsed], ?_⟩
    intro t
    simp only [hits, Nat.add_zero]
    rw [if_neg (by omega)]
  | cons x xs ih =>
    rcases x with ⟨tag, a, b⟩
    simp only [joined, Bool.and_eq_true, decide_eq_true_eq] at h
    obtain ⟨⟨rfl, hab⟩, tail⟩ := h
    obtain ⟨bound, sum, count⟩ := ih b tail
    refine ⟨by omega, ?_, ?_⟩
    · cases tag <;> simp [elapsed] <;> omega
    · intro t
      specialize count t
      cases tag <;> simp [hits] <;> split_ifs at * <;> omega

end Stkcraft
"#;

use super::*;
use serde_json::json;
use stkcraft_compute_api::timeline::durations::{DurationAudit, Span};
use stkcraft_mathlib::{PARTITION_PROOF_SHA256, PARTITION_RUST_SHA256, partition::checked_partition};

pub(super) const THEOREM: &str = "Stkcraft.timeline_partition";
pub(super) const MAX_RUNS: usize = 128;

pub(super) fn check_binding(root: &Path) -> Result<()> {
    audited!("partition::check_binding", json!({"theorem":THEOREM,"time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, "crates/mathlib/src/partition.rs")?;
        ensure!(format!("{:x}", Sha256::digest(rust)) == PARTITION_RUST_SHA256, "partition checker changed, review and replay Lean");
        ensure!(source(root, "xtask/src/proofs/partition.rs")? == include_str!("partition.rs").replace("\r\n", "\n"), "stale partition verifier");
        ensure!(format!("{:x}", Sha256::digest(MODEL)) == PARTITION_PROOF_SHA256, "changed interval partition model");
        Ok(())
    })
}

// No arbitrary labels, JSON, filenames or paths enter a proposition. The
// declaration name uses the lowercase hexadecimal digest of the actual bytes.
pub(super) fn proposal(audit: DurationAudit) -> Result<timeline::Proposal> {
    audited!("partition::proposal", json!({"time_scale":"TAI","unit":"ns","series":audit.series.len()}), {
        let pin = &audit.result_sha256;
        ensure!(pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "invalid partition digest");
        let (lo, hi) = (audit.domain.start_ns, audit.domain.stop_ns);
        let any = audit.series.iter().find(|s| s.label == "any").context("missing any lane")?;
        let gaps = audit.series.iter().find(|s| s.label == "gaps").context("missing gap lane")?;
        ensure!(any.spans.len().saturating_add(gaps.spans.len()) <= MAX_RUNS, "partition exceeds 128 merged rows");
        let row = |s: &Span| (s.start_ns, s.stop_ns, s.width_ns);
        let p = checked_partition(lo, hi, any.spans.iter().map(row), gaps.spans.iter().map(row)).context("invalid timeline partition")?;
        let (covered, uncovered) = (p.covered_ns, p.gap_ns);
        let span = audit.domain.width_ns;
        ensure!(covered == any.total_ns && uncovered == gaps.total_ns && covered.checked_add(uncovered) == Some(span), "partition total mismatch");
        let mut rows = Vec::with_capacity(p.rows);
        let mut coverage = any.spans.iter();
        let mut holes = gaps.spans.iter();
        let mut tag = p.first_covered;
        for _ in 0..p.rows {
            let v = if tag { coverage.next() } else { holes.next() }.context("incomplete partition")?;
            rows.push(format!("({tag}, {}, {})", v.start_ns, v.stop_ns));
            tag = !tag;
        }
        let items = rows.join(",\n    ");
        let table = format!("partitionRows_{pin}");
        let theorem = format!("Stkcraft.partition_{pin}");
        let lean = format!(
            r#"
namespace Stkcraft
def {table} : List Run := [
    {items}]

set_option maxRecDepth 4096 in
theorem partition_{pin} :
    joined ({lo}) ({hi}) {table} = true ∧
    elapsed true {table} = {covered} ∧
    elapsed false {table} = {uncovered} ∧
    elapsed true {table} + elapsed false {table} = {span} ∧
    ∀ t : ℤ, hits true t {table} + hits false t {table} =
      if ({lo} : ℤ) ≤ t ∧ t < ({hi} : ℤ) then 1 else 0 := by
  have h : joined ({lo}) ({hi}) {table} = true := by decide
  have result := timeline_partition ({lo}) ({hi}) {table} h
  exact ⟨h, by decide, by decide, result.2.1.trans (by decide), result.2.2⟩
end Stkcraft
"#
        );
        let output = json!({"resultSha256":pin,"sourceSetSha256":audit.source_set_sha256,"formulaInputsSha256":audit.formula_inputs_sha256,
            "startNs":lo.to_string(),"stopNs":hi.to_string(),"spanNs":span.to_string(),"rows":p.rows,"firstCovered":p.first_covered,
            "coverageNs":covered.to_string(),"gapNs":uncovered.to_string(),"theorem":theorem,
            "sourceSha256":format!("{:x}",Sha256::digest(lean.as_bytes())),"leanSource":lean});
        Ok(timeline::Proposal { theorem, lean, axioms: Vec::new(), output })
    })
}

#[cfg(test)]
mod tests;
