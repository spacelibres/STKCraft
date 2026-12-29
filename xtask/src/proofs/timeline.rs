//! Offline, per-result integer claims. Only decimal integers obtained by
//! replaying a pinned archive enter the proposition. Never interpolate JSON,
//! labels, filenames or caller-supplied Lean syntax.
use super::*;
use serde_json::{Value, json};
use std::{fs::File, io::Read};
use stkcraft_compute_api::{
    MAX_RESPONSE_BYTES,
    timeline::durations::{DurationAudit, checked_durations},
    timeline::groups::GapRule,
};

pub(super) struct Proposal {
    pub theorem: String,
    pub lean: String,
    pub axioms: Vec<String>,
    pub output: Value,
}

// Keep the kernel and the generated declarations bounded independently of
// the 32 MiB transport limit. Reject the entire input instead of sampling it.
pub(super) const MAX_SPANS: usize = 128;
const MAX_FILES: usize = 8;

// Only typed integers and a Boolean enter Lean. The caller has already
// checked the wire index, including its relation to the complete partition.
fn ordinal_claim(index: &Value, lane: usize, series: &stkcraft_compute_api::timeline::durations::Series) -> Result<String> {
    audited!("timeline::ordinal_claim", json!({"lane":lane,"rows":series.spans.len(),"time_scale":"TAI","unit":"ns"}), {
        ensure!(series.spans.len() <= MAX_SPANS, "ordinal proof exceeds the row budget");
        let (last, count) = match (index.get("firstIntervals"), index.get("lastIntervals")) {
            (Some(n), None) => (false, n.as_u64()),
            (None, Some(n)) => (true, n.as_u64()),
            _ => anyhow::bail!("expected a unique interval limit"),
        };
        let k = count.filter(|n| (1..=20001).contains(n)).context("invalid interval limit")?;
        let number = |v: &Value| v.as_str().and_then(|s| s.parse::<u128>().ok()).context("invalid nanoseconds");
        let lo = index.get("minimumDurationNs").map(number).transpose()?.unwrap_or(0);
        let hi = index.get("maximumDurationNs").map(number).transpose()?.unwrap_or(u128::MAX);
        let entry = if series.label == "source" { index.get("sources").and_then(|s| s.get(lane)) } else { index.get(series.label) }
            .context("missing ordinal lane")?;
        let total = number(entry.get("totalNs").context("missing selected total")?)?;
        let eligible = entry.get("eligibleCount").and_then(Value::as_u64).context("missing duration count")?;
        let ordinals = entry.get("numbers").and_then(Value::as_array).context("missing original ordinals")?;
        ensure!(ordinals.len() <= series.spans.len(), "too many selected rows");
        let numbers = ordinals.iter().map(|n| n.as_u64().context("invalid ordinal")).collect::<Result<Vec<_>>>()?;
        let widths = series.spans.iter().map(|s| s.width_ns).collect::<Vec<_>>();
        Ok(format!(
            "(let matched := Stkcraft.durationRows {lo} {hi} 1 {widths:?}\n     let kept := Stkcraft.ordinalCut {last} {k} matched\n     matched.length = {eligible} ∧ kept.map Prod.fst = ({numbers:?} : List ℕ) ∧ (kept.map Prod.snd).foldr (· + ·) (0 : ℤ) = {total})"
        ))
    })
}

fn proposal(
    audit: DurationAudit,
    cut: Option<&Value>,
    grouping: Option<(GapRule, &Value)>,
    difference: Option<&Value>,
    offset: Option<&Value>,
    extrema: bool,
    gap_extrema: bool,
) -> Result<Proposal> {
    audited!(
        "timeline::proposal",
        json!({"series":audit.series.len(),"extrema":extrema,"gap_extrema":gap_extrema,"has_offset":offset.is_some(),"has_difference":difference.is_some(),"ordinal_selection":cut.is_some(),"grouping":grouping.is_some(),"time_scale":"TAI","unit":"ns","result_sha256":audit.result_sha256}),
        {
            let domain = &audit.domain;
            let (first, last, span) = (domain.start_ns, domain.stop_ns, domain.width_ns);
            let mut remaining = MAX_SPANS;
            let mut claims = vec![format!("(({first} : ℤ) < {last} ∧ ({last} : ℤ) - ({first}) = {span})")];
            let mut summary = Vec::new();
            // One decision per row avoids constructing a Decidable instance for
            // the entire conjunction and still proves every conjunct in the kernel.
            let mut proofs = vec![String::from("by decide")];
            let mut covered = None;
            for (lane, series) in audit.series.iter().enumerate() {
                remaining =
                    remaining.checked_sub(series.spans.len()).context("timeline exceeds the per-file limit of 128 source and derived spans")?;
                let mut previous = first;
                let mut sum = String::from("(0 : ℤ)");
                let mut steps = Vec::new();
                for row in &series.spans {
                    let (a, b, w) = (row.start_ns, row.stop_ns, row.width_ns);
                    steps.push(format!("(({previous} : ℤ) ≤ {a} ∧ ({a} : ℤ) < {b} ∧ ({b} : ℤ) - ({a}) = {w})"));
                    sum.push_str(&format!(" + {w}"));
                    previous = b;
                }
                let total = series.total_ns;
                steps.push(format!("(({previous} : ℤ) ≤ {last} ∧ {sum} = {total})"));
                claims.push(format!("({})", steps.join(" ∧\n    ")));
                proofs.push(if steps.len() == 1 {
                    String::from("by decide")
                } else {
                    format!("⟨{}⟩", vec!["by decide"; steps.len()].join(", "))
                });
                if series.label == "any" {
                    covered = Some(total);
                } else if series.label == "gaps" {
                    let any = covered.context("missing coverage total")?;
                    claims.push(format!("(({any} : ℤ) + {total} = {span})"));
                    proofs.push(String::from("by decide"));
                }
                if let Some(index) = cut {
                    claims.push(ordinal_claim(index, lane, series)?);
                    // Use kernel reduction and an explicit integer fold. The
                    // generic List.sum instance imports algebraic axioms even
                    // for numeral-only claims, which must remain axiom-free.
                    proofs.push(String::from("⟨rfl, rfl, rfl⟩"));
                }
                let mut entry = json!({"lane":series.label,"count":series.spans.len(),"totalNs":total.to_string()});
                if let Some((rule, report)) = grouping {
                    let (claim, evidence) = gaps::claim(rule, report, series)?;
                    claims.push(claim);
                    proofs.push(String::from("rfl"));
                    if let Some(index) = report.get("gapGrouping") {
                        let encoded = if series.label == "source" { index.get("sources").and_then(|s| s.get(lane)) } else { index.get(series.label) }
                            .context("missing grouped lane")?;
                        // The sweep already checked source identities and the complete
                        // index. Link each integer claim to the exact exported groups.
                        for key in ["groups", "originalCount", "eligibleCount", "selectedNs", "bridgedNs"] {
                            ensure!(encoded.get(key) == evidence.get(key), "grouped archive does not match proof values");
                        }
                    }
                    entry["grouping"] = evidence;
                    if series.label == "source" {
                        entry["source"] = json!(lane + 1);
                        entry["contextSha256"] = report
                            .get("sources")
                            .and_then(|s| s.get(lane))
                            .and_then(|s| s.get("contextSha256"))
                            .context("missing source binding")?
                            .clone();
                    }
                }
                if extrema || gap_extrema {
                    let (claim, evidence) = extrema::claim(series)?;
                    if gap_extrema {
                        let (gap_claim, gaps) = gap_extrema::claim(series, &evidence)?;
                        claims.push(gap_claim);
                        proofs.push(String::from("rfl"));
                        entry["gapExtrema"] = gaps;
                    }
                    claims.push(claim);
                    proofs.push(String::from("rfl"));
                    if series.label == "source" {
                        entry["source"] = json!(lane + 1);
                    }
                    entry["extrema"] = evidence;
                }
                summary.push(entry);
            }
            let pair = if let Some(index) = difference {
                let (claim, proof) = difference::claim(&audit, index)?;
                claims.push(claim);
                proofs.push(String::from("⟨rfl, by decide⟩"));
                Some(proof)
            } else {
                None
            };
            let schedule = if let Some(index) = offset {
                let (claim, proof) = offset::claim(&audit, index)?;
                claims.push(claim);
                proofs.push(String::from("rfl"));
                Some(proof)
            } else {
                None
            };
            let theorem = if grouping.is_some() {
                // Replaying the same capture at different thresholds must not
                // produce different propositions with the same declaration name.
                format!("Stkcraft.groups_{:x}", Sha256::digest(format!("{}:{}", audit.result_sha256, claims.join("\n"))))
            } else {
                let kind = if gap_extrema {
                    "gap_extrema"
                } else if extrema {
                    "extrema"
                } else {
                    "timeline"
                };
                format!("Stkcraft.{kind}_{}", audit.result_sha256)
            };
            let statement = claims.join(" ∧\n    ");
            let proof = proofs.join(",\n    ");
            // Reducing the nested first-optimum comparisons on the CIO lanes
            // exceeds Lean's default depth. Scope the finite limit to this
            // declaration. The file, row and heartbeat budgets still apply.
            let depth = if extrema || gap_extrema { "set_option maxRecDepth 4096 in\n" } else { "" };
            let lean = format!("\n{depth}theorem {theorem} :\n    {statement} :=\n    ⟨{proof}⟩\n");
            let mut output = json!({"resultSha256":audit.result_sha256,"sourceSetSha256":audit.source_set_sha256,
            "formulaInputsSha256":audit.formula_inputs_sha256,"spanNs":span.to_string(),"series":summary,
            "theorem":theorem,"leanSource":lean,"sourceSha256":format!("{:x}",Sha256::digest(lean.as_bytes()))});
            if let Some(index) = cut {
                output["ordinalSelection"] = json!({"contextSha256":index.get("contextSha256"),
                "proofSha256":stkcraft_compute_api::timeline::ORDINAL_PROOF_SHA256,
                "checks":["eligibleCount","originalOrdinals","selectedTotalNs"]});
            }
            if let Some((_, report)) = grouping
                && let Some(index) = report.get("gapGrouping")
            {
                output["gapGrouping"] = json!({"contextSha256":index.get("contextSha256"),"algorithm":index.get("algorithm"),
                    "checks":["members","endpoints","internalGaps","selectedNs","bridgedNs"]});
            }
            if let Some(v) = schedule {
                output["fixedTimeOffset"] = v;
            }
            if gap_extrema {
                use stkcraft_compute_api::timeline::{GAP_EXTREMA_PROOF_SHA256, GAP_EXTREMA_RUST_SHA256, GAP_EXTREMA_THEOREM};
                output["gapExtrema"] = json!({"theorem":GAP_EXTREMA_THEOREM,"proofSha256":GAP_EXTREMA_PROOF_SHA256,
                    "rustSourceSha256":GAP_EXTREMA_RUST_SHA256,"scope":"positiveInternalGaps","tieBreak":"first",
                    "checks":["adjacentNumbers","gapEndpoints","longest","shortest","count","totalNs"]});
            }
            if extrema || gap_extrema {
                use stkcraft_compute_api::timeline::{EXTREMA_PROOF_SHA256, EXTREMA_RUST_SHA256, EXTREMA_THEOREM};
                output["intervalExtrema"] = json!({"theorem":EXTREMA_THEOREM, "proofSha256":EXTREMA_PROOF_SHA256,
                    "rustSourceSha256":EXTREMA_RUST_SHA256,"scope":"completeLists","tieBreak":"first",
                    "checks":["span","longest","shortest","totalNs","interiorGapNs"]});
            }
            if let Some(pair) = pair {
                output["difference"] = pair;
            }
            Ok(Proposal { theorem, lean, axioms: Vec::new(), output })
        }
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Timeline,
    Partition,
    Extrema,
    GapExtrema,
}

pub(super) fn requests(args: &[String], scope: Scope, grouping: Option<GapRule>) -> Result<Vec<Proposal>> {
    let partition_only = scope == Scope::Partition;
    audited!(
        "timeline::requests",
        json!({"argc":args.len(),"time_scale":"TAI","extrema":scope==Scope::Extrema,"gap_extrema":scope==Scope::GapExtrema,"max_files":MAX_FILES,"partition":partition_only,"grouping":grouping.is_some(),"check_ordinal_when_present":!partition_only}),
        {
            ensure!(
                (2..=MAX_FILES * 2).contains(&args.len()) && args.chunks_exact(2).remainder().is_empty(),
                "expected 1 to 8 pairs of compact timeline file and SHA-256"
            );
            ensure!(!partition_only || grouping.is_none(), "grouping requires all lanes");
            let mut requests = Vec::new();
            let mut seen = BTreeSet::new();
            for pair in args.chunks_exact(2) {
                let [path, digest] = pair else { anyhow::bail!("incomplete timeline input") };
                ensure!(
                    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) && seen.insert(digest),
                    "invalid or repeated timeline digest"
                );
                ensure!(fs::metadata(path)?.is_file(), "expected a regular timeline file");
                let file = File::open(path).context("cannot open timeline archive")?;
                let metadata = file.metadata()?;
                ensure!(
                    metadata.is_file() && (1..=MAX_RESPONSE_BYTES as u64).contains(&metadata.len()),
                    "expected a regular timeline file up to 32 MiB"
                );
                let mut bytes = Vec::new();
                file.take(MAX_RESPONSE_BYTES as u64 + 1).read_to_end(&mut bytes)?;
                let data = checked_durations(&bytes, digest).context("invalid timeline evidence or SHA-256 mismatch")?;
                requests.push(if partition_only {
                    partition::proposal(data)?
                } else {
                    let wire: Value = serde_json::from_slice(&bytes)?;
                    let report = wire.get("intervalReport").context("missing interval report")?;
                    if let Some(index) = report.get("gapGrouping") {
                        let declared = GapRule::from_params(index).map_err(anyhow::Error::msg)?;
                        ensure!(
                            grouping.is_some() && grouping == declared,
                            "grouped archive requires --groups with its exact direction and threshold"
                        );
                    }
                    proposal(
                        data,
                        report.get("ordinalSelection"),
                        grouping.map(|rule| (rule, report)),
                        report.get("difference"),
                        report.get("fixedTimeOffset"),
                        scope == Scope::Extrema || report.get("intervalExtrema").is_some(),
                        scope == Scope::GapExtrema || report.get("gapExtrema").is_some(),
                    )?
                });
            }
            Ok(requests)
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires P2az projects, XML OEM, IERS A and the pinned P2bs clipped ISS response"]
    fn fixed_offset_claim_reconstructs_the_translated_and_clipped_ticks() {
        let replay = crate::proofs::archives::solve(crate::proofs::archives::Case::Offset).unwrap();
        let path = &replay.path;
        let digest = replay.digest;
        let results = requests(&[path.to_str().unwrap().into(), digest.into()], Scope::Timeline, None).unwrap();
        let p = &results[0];
        assert!(p.lean.contains("Stkcraft.offsetSummary"));
        assert!(!p.lean.contains("ISS"));
        assert_eq!(p.output["fixedTimeOffset"]["timeOffsetNs"], "-1");
        assert_eq!(p.output["fixedTimeOffset"]["totalNs"], "59999999999");
        let bytes = fs::read(path).unwrap();
        let audit = checked_durations(&bytes, digest).unwrap();
        let mut wire: Value = serde_json::from_slice(&bytes).unwrap();
        let index = &mut wire["intervalReport"]["fixedTimeOffset"];
        for (key, value) in [("offsetSource", json!(0)), ("rows", json!([])), ("timeOffsetNs", json!("foo")), ("sourceSetSha256", json!(digest))] {
            let mut invalid = index.clone();
            invalid[key] = value;
            assert!(offset::claim(&audit, &invalid).is_err());
        }
        index["rows"][0]["window"]["stopOffsetNs"] = json!("untrusted");
        assert!(offset::claim(&audit, index).is_err());
    }

    #[test]
    #[ignore = "requires P2az projects, XML OEM, IERS A and both P2bp difference replies"]
    fn differences_from_distinct_project_ranges_cannot_share_a_pin() {
        use crate::proofs::archives::{Case, solve};
        let clip = solve(Case::ClipDifference).unwrap();
        let full = solve(Case::Difference).unwrap();
        let input = [clip.path.to_str().unwrap().to_owned(), clip.digest.to_owned()];
        let results = requests(&input, Scope::Timeline, None).unwrap();
        let pair = &results[0].output["difference"];
        assert_eq!((pair["leftSource"].as_u64(), pair["rightSource"].as_u64()), (Some(1), Some(2)));
        assert!(results[0].lean.contains("Stkcraft.pairSummary"));
        assert!(requests(&[input[0].clone(), full.digest.to_owned()], Scope::Timeline, None).is_err());
    }

    #[test]
    #[ignore = "requires P2az projects, XML OEM, IERS A and the pinned P2bp Europe Rust/MCP reply"]
    fn difference_claim_uses_original_ticks_and_distinct_operands() {
        let replay = crate::proofs::archives::solve(crate::proofs::archives::Case::Difference).unwrap();
        let path = &replay.path;
        let digest = replay.digest;
        let results = requests(&[path.to_str().unwrap().into(), digest.into()], Scope::Timeline, None).unwrap();
        let p = &results[0];
        assert!(p.lean.contains("Stkcraft.pairSummary"));
        assert!(!p.lean.contains("Europe"));
        assert!(p.lean.contains("(564651489258 : ℤ) + 757211608887 = 1321863098145"));
        assert_eq!(p.output["difference"]["contextSha256"], "01d1cfa42b0d1b26a92b1ae40d0771e93f96dc9f50858e74f56c1c0e8e9110f4");
        let bytes = fs::read(path).unwrap();
        let audit = checked_durations(&bytes, digest).unwrap();
        let mut wire: Value = serde_json::from_slice(&bytes).unwrap();
        let index = &mut wire["intervalReport"]["difference"];
        for (key, value) in [("leftSource", json!(2)), ("rightSource", json!(5)), ("leftSource", json!(0)), ("sourceSetSha256", json!(digest))] {
            let mut invalid = index.clone();
            invalid[key] = value;
            assert!(difference::claim(&audit, &invalid).is_err());
        }
        index["xor"]["windows"][0]["stopOffsetNs"] = json!("untrusted");
        assert!(difference::claim(&audit, index).is_err());
    }

    #[test]
    #[ignore = "requires P2az projects, XML OEM, IERS A and the pinned P2bi Europe Rust/MCP reply"]
    fn actual_tail_binds_match_count_ordinals_and_sum() {
        let replay = crate::proofs::archives::solve(crate::proofs::archives::Case::Tail).unwrap();
        let path = &replay.path;
        let digest = replay.digest;
        let result = requests(&[path.to_str().unwrap().to_owned(), digest.to_owned()], Scope::Timeline, None).unwrap();
        let claim = &result[0];
        assert_eq!(claim.output["ordinalSelection"]["contextSha256"], "71d76e55058ed0982d20ac51a47bdc64c6b9d4f6a0defd70442a38eb74179bd3");
        assert_eq!(claim.lean.matches("Stkcraft.ordinalCut true 2 matched").count(), 8);
        assert!(claim.lean.contains("matched.length = 7 ∧ kept.map Prod.fst = ([6, 7] : List ℕ)"));
        assert_eq!(claim.lean.matches(".foldr (· + ·) (0 : ℤ)").count(), 8);
        assert_eq!(claim.lean.matches("⟨rfl, rfl, rfl⟩").count(), 8);
        assert!(!claim.lean.contains("Europe"));
        let bytes = fs::read(path).unwrap();
        let audit = checked_durations(&bytes, digest).unwrap();
        let data: Value = serde_json::from_slice(&bytes).unwrap();
        let mut bad = data["intervalReport"]["ordinalSelection"].clone();
        bad["sources"][0]["numbers"] = json!(["not an integer"]);
        assert!(ordinal_claim(&bad, 0, &audit.series[0]).is_err());
        assert!(proposal(audit, Some(&bad), None, None, None, false, false).is_err());
    }

    #[test]
    #[ignore = "requires P2az projects, XML OEM, IERS A and the independently pinned P2bm Europe reply"]
    fn grouped_reply_requires_the_exact_retention_rule() {
        let replay = crate::proofs::archives::solve(crate::proofs::archives::Case::Groups).unwrap();
        let path = &replay.path;
        let args = [path.to_str().unwrap().to_owned(), replay.digest.to_owned()];
        let t = 5_143_532_409_668;
        let result = requests(&args, Scope::Timeline, Some(GapRule::KeepAtLeast(t))).unwrap();
        assert_eq!(result[0].output["gapGrouping"]["contextSha256"], "e7b9f83ed81d8c9fc2412be12e5e4ea12abfc442378efa2ee01053caa51cbb1c");
        assert!(result[0].lean.contains("Stkcraft.gapTrace true 5143532409668 1"));
        for mode in [None, Some(GapRule::KeepAtMost(t)), Some(GapRule::KeepAtLeast(t + 1))] {
            assert!(requests(&args, Scope::Timeline, mode).is_err());
        }
    }

    #[test]
    fn rejects_missing_or_malformed_pins_before_opening_an_archive() {
        for args in [vec![], vec!["file".into()], vec!["file".into(), "Z".repeat(64)], vec!["x".into(); 18]] {
            assert!(requests(&args, Scope::Timeline, None).is_err());
            assert!(requests(&args, Scope::Partition, None).is_err());
        }
    }

    #[test]
    #[ignore = "requires P2az projects, XML OEM, IERS A and the P2ay clip file and independent SHA-256"]
    fn only_numeric_claims_reach_lean_and_no_partial_batches_are_allowed() {
        let replay = crate::proofs::archives::solve(crate::proofs::archives::Case::Clip).unwrap();
        let path = &replay.path;
        let pin = replay.digest;
        let input = [path.to_str().unwrap().to_owned(), pin.to_owned()];
        let built = requests(&input, Scope::Timeline, None).unwrap();
        let p = built.first().unwrap();
        assert_eq!(p.theorem, format!("Stkcraft.timeline_{pin}"));
        assert!(p.lean.contains("(49140000000000 : ℤ) - (49098742218018) = 41257781982"));
        assert!(p.lean.contains("(60000000000 : ℤ) + 0 = 60000000000"));
        assert!(!p.lean.contains("Europe"));
        let gap = requests(&input, Scope::GapExtrema, None).unwrap();
        assert_eq!(gap[0].theorem, format!("Stkcraft.gap_extrema_{pin}"));
        assert!(gap[0].lean.contains("Stkcraft.internalGapSummary"));
        assert_eq!(gap[0].output["series"][1]["gapExtrema"]["count"], 0);
        let bound = requests(&input, Scope::Extrema, None).unwrap();
        assert_eq!(bound[0].theorem, format!("Stkcraft.extrema_{pin}"));
        assert!(bound[0].lean.contains("Stkcraft.listExtrema"));
        assert!(!bound[0].lean.contains("Europe"));
        assert_eq!(bound[0].output["series"][1]["extrema"]["shortest"]["durationNs"], "41257781982");
        assert!(requests(&[input.clone(), input.clone()].concat(), Scope::Extrema, None).is_err());
        assert!(requests(&[input.clone(), input].concat(), Scope::Timeline, None).is_err());
        let mut data = checked_durations(&fs::read(path).unwrap(), pin).unwrap();
        let first = data.series.first_mut().unwrap();
        let span = first.spans.first().unwrap();
        assert!(gap_extrema::claim(first, &Value::Null).is_err());
        first.total_ns += 1;
        assert!(extrema::claim(first).is_err());
        first.total_ns -= 1;
        // This malformed oversized sequence must never be truncated into a valid proof.
        first.spans = (0..=MAX_SPANS)
            .map(|_| stkcraft_compute_api::timeline::durations::Span { start_ns: span.start_ns, stop_ns: span.stop_ns, width_ns: span.width_ns })
            .collect();
        assert!(proposal(data, None, None, None, None, false, false).is_err());
    }
}
