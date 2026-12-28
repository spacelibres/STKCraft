// Auxiliary model generated for the offline Lean audit. Fold from the right
// so independence from the left-to-right Rust accumulator is explicit.
pub(super) const MODEL: &str = r#"
namespace Stkcraft

abbrev GapRow := ℕ × ℤ × ℤ
abbrev GapBlock := GapRow × List GapRow

def bridgeAllowed (keepLarge : Bool) (t : ℤ) (x y : GapRow) : Bool :=
  decide (x.1 + 1 = y.1) &&
    (if keepLarge then decide (y.2.1 - x.2.2 < t) else decide (t < y.2.1 - x.2.2))

def gapInsert (mode : Bool) (t : ℤ) (x : GapRow) : List GapBlock → List GapBlock
  | [] => [(x, [])]
  | (y,ys) :: rest =>
    if bridgeAllowed mode t x y then (x, y :: ys) :: rest
    else (x,[]) :: (y,ys) :: rest

def gapBlocks (mode : Bool) (t : ℤ) (xs : List GapRow) :=
  xs.foldr (gapInsert mode t) []

def expanded : List GapBlock → List GapRow
  | [] => []
  | (x,xs) :: bs => x :: (xs ++ expanded bs)

def gapLast (x : GapRow) : List GapRow → GapRow
  | [] => x
  | y :: ys => gapLast y ys

def gapWidths (x : GapRow) : List GapRow → List ℤ
  | [] => []
  | y :: ys => (y.2.1 - x.2.2) :: gapWidths y ys

def gapSelectedNs (xs : List GapRow) :=
  xs.foldr (fun r acc => r.2.2 - r.2.1 + acc) (0 : ℤ)

def bridged (x : GapRow) (xs : List GapRow) :=
  (gapWidths x xs).foldr (· + ·) (0 : ℤ)

def withinBlock (mode : Bool) (t : ℤ) (x : GapRow) : List GapRow → Prop
  | [] => True
  | y :: ys => bridgeAllowed mode t x y = true ∧ withinBlock mode t y ys

def cutAfter (mode : Bool) (t : ℤ) (x : GapRow) : List GapBlock → Prop
  | [] => True
  | (y,_) :: _ => bridgeAllowed mode t x y = false

def blockRules (mode : Bool) (t : ℤ) : List GapBlock → Prop
  | [] => True
  | (x,xs) :: rest =>
    withinBlock mode t x xs ∧ cutAfter mode t (gapLast x xs) rest ∧
    (gapLast x xs).2.2 - x.2.1 = gapSelectedNs (x :: xs) + bridged x xs ∧
    blockRules mode t rest

private theorem gap_span (x : GapRow) (xs : List GapRow) :
    (gapLast x xs).2.2 - x.2.1 = gapSelectedNs (x :: xs) + bridged x xs := by
  induction xs generalizing x with
  | nil => simp [gapSelectedNs, bridged, gapWidths, gapLast]
  | cons y ys ih =>
    have tail := ih y
    simp only [gapSelectedNs, bridged, gapWidths, gapLast, List.foldr_cons] at tail ⊢
    omega

private theorem gap_fold (mode : Bool) (t : ℤ) (xs : List GapRow) :
    expanded (gapBlocks mode t xs) = xs ∧ blockRules mode t (gapBlocks mode t xs) := by
  induction xs with
  | nil => exact ⟨rfl, True.intro⟩
  | cons x xs ih =>
    change expanded (gapInsert mode t x (gapBlocks mode t xs)) = x :: xs ∧
           blockRules mode t (gapInsert mode t x (gapBlocks mode t xs))
    cases h : gapBlocks mode t xs with
    | nil =>
      rw [h] at ih
      exact ⟨congrArg (List.cons x) ih.1, True.intro, True.intro, gap_span x [], True.intro⟩
    | cons g gs =>
      obtain ⟨y,ys⟩ := g
      rw [h] at ih
      by_cases merge : bridgeAllowed mode t x y = true
      · simp only [gapInsert, if_pos merge]
        exact ⟨congrArg (List.cons x) ih.1, ⟨merge,ih.2.1⟩, ih.2.2.1,
          gap_span x (y :: ys), ih.2.2.2.2⟩
      · simp only [gapInsert, if_neg merge]
        exact ⟨congrArg (List.cons x) ih.1, True.intro, Bool.eq_false_iff.mpr merge,
          gap_span x [], ih.2⟩

def beforeGap (x y : GapRow) := x.1 < y.1 ∧ x.2.2 ≤ y.2.1

theorem gap_groups (mode : Bool) (t : ℤ) (xs : List GapRow) (ordered : xs.Pairwise beforeGap) :
    let bs := gapBlocks mode t xs
    expanded bs = xs ∧ (expanded bs).map Prod.fst = xs.map Prod.fst ∧
    (expanded bs).Pairwise beforeGap ∧ blockRules mode t bs ∧
    (∀ x y : GapRow, (x.1 + 1 ≠ y.1 ∨ y.2.1 - x.2.2 = t) →
      bridgeAllowed mode t x y = false) := by
  intro bs
  obtain ⟨same,rules⟩ := gap_fold mode t xs
  refine ⟨same, congrArg (List.map Prod.fst) same, ?_, rules, ?_⟩
  · change (expanded (gapBlocks mode t xs)).Pairwise beforeGap
    rwa [same]
  · intro x y h
    rcases h with hole | eq
    · simp [bridgeAllowed, hole]
    · simp [bridgeAllowed, eq]

def gapEligible (lo hi : ℤ) (n : ℕ) : List (ℤ × ℤ) → List GapRow
  | [] => []
  | (a,b) :: rest =>
    let tail := gapEligible lo hi (n+1) rest
    if decide (lo ≤ b-a) && decide (b-a ≤ hi) then (n,a,b) :: tail else tail

def gapSummary (g : GapBlock) :=
  ((g.1 :: g.2).map Prod.fst, g.1.2.1, (gapLast g.1 g.2).2.2,
    gapWidths g.1 g.2, gapSelectedNs (g.1 :: g.2), bridged g.1 g.2)

def gapTrace (mode : Bool) (t lo hi : ℤ) (last : Bool) (k : ℕ) (rows : List (ℤ × ℤ)) :=
  let eligible := gapEligible lo hi 1 rows
  let kept := if last then eligible.drop (eligible.length - k) else eligible.take k
  let bs := gapBlocks mode t kept
  (rows.length, eligible.length, bs.map gapSummary, gapSelectedNs kept,
    bs.foldr (fun g acc => bridged g.1 g.2 + acc) (0 : ℤ))

end Stkcraft
"#;

use super::*;
use serde_json::{Value, json};
use stkcraft_compute_api::timeline::{
    GAP_GROUP_PROOF_SHA256, GAP_GROUP_RUST_SHA256, GAP_GROUP_THEOREM,
    durations::{DurationFilter, IntervalLimit, Series},
    groups::GapRule,
};

pub(super) fn check_binding(root: &Path) -> Result<()> {
    audited!("gaps::check_binding", json!({"theorem":GAP_GROUP_THEOREM,"time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, "crates/compute-api/src/timeline/groups.rs")?;
        ensure!(format!("{:x}", Sha256::digest(rust)) == GAP_GROUP_RUST_SHA256, "changed gap grouping source, review its binding");
        ensure!(source(root, "xtask/src/proofs/gaps.rs")? == include_str!("gaps.rs").replace("\r\n", "\n"), "stale grouping checker");
        ensure!(format!("{:x}", Sha256::digest(MODEL)) == GAP_GROUP_PROOF_SHA256, "changed gap grouping proposition");
        Ok(())
    })
}

pub(super) fn parse(mode: &str, text: &str) -> Result<GapRule> {
    audited!("gaps::parse", json!({"at_least":mode=="at-least","at_most":mode=="at-most","bytes":text.len(),"unit":"ns"}), {
        ensure!(
            (1..=39).contains(&text.len()) && (text == "0" || !text.starts_with('0')) && text.bytes().all(|b| b.is_ascii_digit()),
            "expected canonical unsigned decimal nanoseconds"
        );
        let n = text.parse::<u128>().context("gap threshold exceeds u128")?;
        match mode {
            "at-least" => Ok(GapRule::KeepAtLeast(n)),
            "at-most" => Ok(GapRule::KeepAtMost(n)),
            _ => anyhow::bail!("specify gaps to retain with at-least or at-most"),
        }
    })
}

/// The input index has already been reconstructed from a checked transition
/// sweep. Never infer rows from group endpoints or trust a self-signed subset.
pub(super) fn claim(rule: GapRule, report: &Value, series: &Series) -> Result<(String, Value)> {
    audited!("gaps::claim", json!({"rule":format!("{rule:?}"),"rows":series.spans.len(),"time_scale":"TAI","unit":"ns"}), {
        ensure!(series.spans.len() <= timeline::MAX_SPANS, "too many spans for a grouping proof");
        let bounds = report.get("durationSelection").unwrap_or(&Value::Null);
        let index = report.get("ordinalSelection").unwrap_or(&Value::Null);
        let filter = DurationFilter::from_params(bounds).map_err(anyhow::Error::msg)?;
        let limit = IntervalLimit::from_params(index).map_err(anyhow::Error::msg)?;
        ensure!(
            filter.is_some() == report.get("durationSelection").is_some() && limit.is_some() == report.get("ordinalSelection").is_some(),
            "invalid selection"
        );
        let ns = |key: &str| bounds.get(key).map(|v| v.as_str().context("invalid duration")?.parse::<u128>().context("invalid duration")).transpose();
        let lo = ns("minimumDurationNs")?.unwrap_or(0);
        let hi = ns("maximumDurationNs")?.unwrap_or(u128::MAX);
        let last = index.get("lastIntervals").is_some();
        let k = index.get("lastIntervals").or_else(|| index.get("firstIntervals")).and_then(Value::as_u64).unwrap_or(series.spans.len() as u64);
        let (mode, t) = match rule {
            GapRule::KeepAtLeast(n) => (true, n),
            GapRule::KeepAtMost(n) => (false, n),
        };
        let rows = series.spans.iter().map(|s| (s.start_ns, s.stop_ns)).collect::<Vec<_>>();
        let grouped = rule.group(rows.iter().copied(), filter, limit).context("invalid interval grouping")?;
        let mut tuples = Vec::new();
        let mut blocks = Vec::new();
        for g in grouped.groups {
            let (a, b, hit, gap) = (g.start_ns, g.stop_ns, g.selected_ns, g.bridged_ns);
            ensure!(a < b && hit.checked_add(gap) == Some(b.abs_diff(a)), "group span mismatch");
            tuples.push(format!("({:?}, {a}, {b}, {:?}, {hit}, {gap})", g.numbers, g.gaps_ns));
            blocks.push(json!({"numbers":g.numbers,"startOffsetNs":a.to_string(),"endOffsetNs":b.to_string(),
                "gapsNs":g.gaps_ns.iter().map(u128::to_string).collect::<Vec<_>>(),
                "selectedNs":hit.to_string(),"bridgedNs":gap.to_string()}));
        }
        let (n, eligible, hit, gap) = (grouped.original_count, grouped.eligible_count, grouped.selected_ns, grouped.bridged_ns);
        // Only bounded typed integers, pairs and booleans enter Lean. The
        // model recomputes filtering, the cut and every interval boundary.
        let tuples = tuples.join(", ");
        let lean = format!("(Stkcraft.gapTrace {mode} {t} {lo} {hi} {last} {k} {rows:?} = ({n}, {eligible}, [{tuples}], {hit}, {gap}))");
        Ok((lean, json!({"originalCount":n,"eligibleCount":eligible,"groups":blocks,"selectedNs":hit.to_string(),"bridgedNs":gap.to_string()})))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use GapRule::{KeepAtLeast, KeepAtMost};

    #[test]
    fn canonical_thresholds_and_binding_are_required() {
        check_binding(&crate::repo_root()).unwrap();
        assert!(check_binding(&crate::repo_root().join("xtask")).is_err());
        assert_eq!(parse("at-least", "0").unwrap(), KeepAtLeast(0));
        assert_eq!(parse("at-most", &u128::MAX.to_string()).unwrap(), KeepAtMost(u128::MAX));
        for text in ["", " 1", "00", "01", "-1", "+1", "1.0", "1e3", "1\n", "340282366920938463463374607431768211456"] {
            assert!(parse("at-most", text).is_err());
        }
        assert!(parse("unknown", "1").is_err());
    }

    #[test]
    fn empty_lane_stays_empty_and_damaged_selection_fails() {
        let lane = Series { label: "any", spans: Vec::new(), total_ns: 0 };
        let (term, entry) = claim(KeepAtMost(0), &json!({}), &lane).unwrap();
        assert!(term.contains("Stkcraft.gapTrace false 0"));
        assert_eq!(entry, json!({"originalCount":0,"eligibleCount":0,"groups":[],"selectedNs":"0","bridgedNs":"0"}));
        for bad in [
            json!({"durationSelection":null}),
            json!({"ordinalSelection":{}}),
            json!({"ordinalSelection":{"lastIntervals":0}}),
            json!({"durationSelection":{"minimumDurationNs":"1; sorry"}}),
        ] {
            assert!(claim(KeepAtLeast(1), &bad, &lane).is_err());
        }
    }

    #[test]
    #[ignore = "requires P2az projects, XML OEM, IERS A and the pinned P2ay Europe archive"]
    fn different_cut_propositions_have_different_theorem_names() {
        let replay = crate::proofs::archives::solve(crate::proofs::archives::Case::Europe).unwrap();
        let mut args = [replay.path.to_str().unwrap().to_owned(), replay.digest.into()];
        let t = 5_143_532_409_668;
        let mut names = std::collections::BTreeSet::new();
        for (rule, first) in [(KeepAtLeast(t), vec![1]), (KeepAtLeast(t + 1), (1..=7).collect()), (KeepAtMost(t), vec![1])] {
            let requests = timeline::requests(&args, timeline::Scope::Timeline, Some(rule)).unwrap();
            let proposal = &requests[0];
            assert!(names.insert(proposal.theorem.clone()));
            assert!(!proposal.lean.contains("Europe"));
            let series = proposal.output["series"].as_array().unwrap();
            let any = series.iter().find(|v| v["lane"] == "any").unwrap();
            assert_eq!(any["grouping"]["groups"][0]["numbers"], json!(first));
            assert_eq!(any["grouping"]["selectedNs"], any["totalNs"]);
        }
        assert!(timeline::requests(&args, timeline::Scope::Partition, Some(KeepAtMost(t))).is_err());
        args[1] = "0".repeat(64);
        assert!(timeline::requests(&args, timeline::Scope::Timeline, Some(KeepAtLeast(t))).is_err());
    }
}
