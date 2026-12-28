//! Integer translation on the reported half-open source intervals. The
//! instance uses source ticks recovered independently of the schedule.
pub(super) const MODEL: &str = r#"
namespace Stkcraft

-- Integer nanoseconds from one TAI epoch. A translated schedule is
-- restricted to the analysis domain, without extending the access solve.
abbrev OffsetSpan := ℤ × ℤ

def offsetRaw (d : ℤ) (x : OffsetSpan) : OffsetSpan := (x.1 + d, x.2 + d)

def offsetClip (lo hi : ℤ) (p : OffsetSpan) : Option OffsetSpan :=
  let a := max lo p.1
  let b := min hi p.2
  if a < b then some (a,b) else none

def offsetWidth : Option OffsetSpan → ℤ
  | none => 0
  | some p => p.2 - p.1

def offsetHit (t : ℤ) : Option OffsetSpan → Prop
  | none => False
  | some p => p.1 ≤ t ∧ t < p.2

theorem fixed_time_offset (lo hi d t : ℤ) (x y : OffsetSpan)
    (h : lo < hi) (hx : lo ≤ x.1 ∧ x.1 < x.2 ∧ x.2 ≤ hi) :
    let p := offsetRaw d x
    let w := offsetClip lo hi p
    p.2 - p.1 = x.2 - x.1 ∧
    (x.2 ≤ y.1 → p.2 ≤ (offsetRaw d y).1) ∧
    (offsetHit t w ↔ lo ≤ t ∧ t < hi ∧ x.1 ≤ t - d ∧ t - d < x.2) ∧
    (w = none ↔ p.2 ≤ lo ∨ hi ≤ p.1) ∧
    (0 ≤ offsetWidth w ∧ offsetWidth w ≤ x.2 - x.1) ∧
    (d = 0 → w = some x) ∧
    (x.2 ≤ y.1 → ∀ a b, w = some a →
        offsetClip lo hi (offsetRaw d y) = some b → a.2 ≤ b.1) := by
  dsimp only
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · simp [offsetRaw]
  · unfold offsetRaw
    dsimp
    omega
  · simp only [offsetHit, offsetClip, offsetRaw, max_def, min_def]
    split_ifs <;> simp [offsetHit] <;> omega
  · simp only [offsetClip, offsetRaw, max_def, min_def]
    split_ifs <;> simp <;> omega
  · simp only [offsetClip, offsetRaw, max_def, min_def]
    split_ifs <;> simp only [offsetWidth] <;> omega
  · intro hd
    simp [offsetClip, offsetRaw, hd, max_eq_right hx.1, min_eq_right hx.2.2, hx.2.1]
  · intro hxy a b ha hb
    simp only [offsetClip, offsetRaw] at ha hb
    split at ha <;> simp at ha
    split at hb <;> simp at hb
    subst a
    subst b
    exact le_trans (min_le_right _ _) (le_trans (add_le_add_right hxy d) (le_max_right _ _))

def offsetSummary (lo hi d : ℤ) (xs : List OffsetSpan) :=
  let rows := xs.enum.map fun entry =>
    let raw := offsetRaw d entry.2
    (entry.1 + 1, raw, offsetClip lo hi raw)
  let kept := rows.filterMap fun r => r.2.2
  (rows, kept.length, kept.foldr (fun x sum => (x.2 - x.1) + sum) (0 : ℤ))

end Stkcraft
"#;

use super::*;
use serde_json::{Value, json};
use stkcraft_compute_api::timeline::{OFFSET_PROOF_SHA256, OFFSET_RUST_SHA256, OFFSET_THEOREM, durations::DurationAudit};

pub(super) fn check_binding(root: &Path) -> Result<()> {
    audited!("offset::check_binding", json!({"theorem":OFFSET_THEOREM,"time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, "crates/compute-api/src/timeline/transitions/offset.rs")?;
        ensure!(format!("{:x}", Sha256::digest(rust)) == OFFSET_RUST_SHA256, "changed fixed offset source, review its binding");
        ensure!(source(root, "xtask/src/proofs/offset.rs")? == include_str!("offset.rs").replace("\r\n", "\n"), "stale offset checker");
        ensure!(format!("{:x}", Sha256::digest(MODEL)) == OFFSET_PROOF_SHA256, "changed fixed time offset proposition");
        Ok(())
    })
}

/// Only parsed numbers and closed constructors enter the generated Lean
/// statement. Replay has already verified source hashes and change numbers.
pub(super) fn claim(audit: &DurationAudit, index: &Value) -> Result<(String, Value)> {
    audited!(
        "offset::claim",
        json!({"result_sha256":audit.result_sha256,"source":index.get("offsetSource").and_then(Value::as_u64),"time_scale":"TAI","unit":"ns"}),
        {
            let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).context("invalid schedule index");
            let ns =
                |v: &Value, k: &str| v.get(k).and_then(Value::as_str).and_then(|s| s.parse::<i128>().ok()).context("invalid schedule nanoseconds");
            let n = num(index, "offsetSource")?;
            let d = ns(index, "timeOffsetNs")?;
            let lane =
                n.checked_sub(1).and_then(|i| audit.series.get(i)).filter(|s| s.label == "source").context("expected complete offset source")?;
            let rows = index.get("rows").and_then(Value::as_array).context("missing schedule rows")?;
            ensure!(
                rows.len() == lane.spans.len() && index.get("sourceSetSha256").and_then(Value::as_str) == Some(&audit.source_set_sha256),
                "invalid schedule binding"
            );
            let xs = lane.spans.iter().map(|s| (s.start_ns, s.stop_ns)).collect::<Vec<_>>();
            let mut translated = Vec::new();
            for row in rows {
                let i = num(row, "number")?;
                let a = ns(row, "shiftedStartNs")?;
                let b = ns(row, "shiftedStopNs")?;
                let window = row.get("window").context("missing clipped schedule row")?;
                let clip = if window.is_null() {
                    String::from("none")
                } else {
                    let (l, r) = (ns(window, "startOffsetNs")?, ns(window, "stopOffsetNs")?);
                    format!("some ({l},{r})")
                };
                translated.push(format!("({i},({a},{b}),{clip})"));
            }
            let total = index.get("totalNs").and_then(Value::as_str).and_then(|s| s.parse::<u128>().ok()).context("invalid schedule total")?;
            let count = num(index, "count")?;
            let (lo, hi) = (audit.domain.start_ns, audit.domain.stop_ns);
            let claim = format!("(Stkcraft.offsetSummary ({lo}) ({hi}) ({d}) {xs:?} = ([{}],{count},{total}))", translated.join(","));
            let evidence = json!({"theorem":OFFSET_THEOREM,"proofSha256":OFFSET_PROOF_SHA256,"rustSourceSha256":OFFSET_RUST_SHA256,
            "contextSha256":index.get("contextSha256"),"offsetSource":n,"timeOffsetNs":d.to_string(),"source":index.get("source"),
            "algorithm":index.get("algorithm"),"scope":"scheduleOnly","sourceCount":xs.len(),"count":count,"totalNs":total.to_string(),
            "checks":["originalOrdinals","translatedBounds","clippedBoundsOrExclusion","retainedCount","totalNs"]});
            Ok((claim, evidence))
        }
    )
}
