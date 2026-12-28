// Use only modular arithmetic, ordering and a carry comparison. The
// mathematical specification below uses exact differences and unbounded
// addition instead. This is an auxiliary proof, independent of archive pins.
pub(super) const MODEL: &str = r#"
namespace Stkcraft

def intervalAbsDiff (stop start : ℤ) : ℤ :=
  let m : ℤ := 2^128
  if start < stop then (stop % m - start % m) % m
  else (start % m - stop % m) % m

def intervalCheckedAdd (total width : ℤ) : Option ℤ :=
  let low := (total + width) % (2^128)
  if low < total then none else some low

def intervalMachine (total start stop : ℤ) : Option (ℤ × ℤ) :=
  let width := intervalAbsDiff stop start
  if start < stop then (intervalCheckedAdd total width).map (fun sum => (width, sum))
  else none

theorem interval_u128 (total start stop : ℤ)
    (ht : 0 ≤ total ∧ total < 2^128)
    (ha : -(2^127) ≤ start ∧ start < 2^127)
    (hb : -(2^127) ≤ stop ∧ stop < 2^127) :
    intervalAbsDiff stop start = |stop - start| ∧
    (0 ≤ intervalAbsDiff stop start ∧ intervalAbsDiff stop start < 2^128) ∧
    (intervalMachine total start stop =
      if start < stop ∧ total + (stop - start) < 2^128
      then some (stop - start, total + (stop - start)) else none) ∧
    (intervalMachine total start stop = none ↔
      stop ≤ start ∨ 2^128 ≤ total + (stop - start)) ∧
    (start < stop → total + (stop - start) = 2^128 - 1 →
      intervalMachine total start stop = some (stop - start, 2^128 - 1)) := by

  have hw : intervalAbsDiff stop start = |stop - start| ∧
      (0 ≤ intervalAbsDiff stop start ∧ intervalAbsDiff stop start < 2^128) := by
    unfold intervalAbsDiff
    dsimp only
    split
    · rw [← Int.sub_emod, Int.emod_eq_of_lt (by omega) (by omega), abs_of_pos (by omega)]
      exact ⟨rfl, by omega, by omega⟩
    · rw [← Int.sub_emod, Int.emod_eq_of_lt (by omega) (by omega), abs_of_nonpos (by omega)]
      exact ⟨by omega, by omega, by omega⟩
  have add (w : ℤ) (bounds : 0 ≤ w ∧ w < 2^128) :
      intervalCheckedAdd total w =
        if total + w < 2^128 then some (total + w) else none := by
    unfold intervalCheckedAdd
    dsimp only
    by_cases fits : total + w < 2^128
    · rw [Int.emod_eq_of_lt (by omega) fits, if_pos fits, if_neg (by omega)]
    · have low : (total + w) % (2^128) = total + w - 2^128 := by
        calc
          _ = (total + w - 2^128 + 2^128) % (2^128) := by rw [sub_add_cancel]
          _ = _ := by rw [Int.add_emod_self, Int.emod_eq_of_lt (by omega) (by omega)]
      rw [low, if_neg fits, if_pos (by omega)]
  have out : intervalMachine total start stop =
      if start < stop ∧ total + (stop - start) < 2^128
      then some (stop - start, total + (stop - start)) else none := by
    unfold intervalMachine
    dsimp only
    by_cases ordered : start < stop
    · rw [if_pos ordered, add _ hw.2, hw.1, abs_of_pos (sub_pos.mpr ordered)]
      by_cases fits : total + (stop - start) < 2^128
      · rw [if_pos fits, if_pos (And.intro ordered fits)]
        rfl
      · rw [if_neg fits, if_neg (fun h => fits h.2)]
        rfl
    · rw [if_neg ordered, if_neg (fun h => ordered h.1)]
  refine ⟨hw.1, hw.2, out, ?_, ?_⟩
  · rw [out]
    split
    · constructor
      · intro h
        cases h
      · intro h
        exfalso
        omega
    · exact ⟨fun _ => by omega, fun _ => rfl⟩
  · intro ordered exactMax
    rw [out, if_pos ⟨ordered, by omega⟩, exactMax]

end Stkcraft
"#;

use super::*;
use serde_json::json;

pub(super) const THEOREM: &str = "Stkcraft.interval_u128";
pub(super) const FILE: &str = "crates/mathlib/interval-machine.json";
const RUST: &str = "crates/mathlib/src/formulas/access.rs";
const CHECKER: &str = "xtask/src/proofs/interval.rs";

// A deliberately small syntax check. No source code is executed or inserted
// into Lean. In particular it does not establish method resolution, effects
// of diagnostics or the compiled semantics of Rust's primitive operations.
fn check_expression(text: &str) -> Result<()> {
    audited!("interval::check_expression", json!({"source_bytes":text.len(),"kernel":"accumulate_interval_ns"}), {
        ensure!(text.len() < 4_194_304, "oversized access module");
        let file = syn::parse_file(text)?;
        let mut found = file.items.iter().filter_map(|v| match v {
            syn::Item::Fn(f) if f.sig.ident == "accumulate_interval_ns" => Some(f),
            _ => None,
        });
        let kernel = found.next().context("missing interval kernel")?;
        ensure!(
            found.next().is_none() && matches!(kernel.vis, syn::Visibility::Public(_)) && kernel.attrs.iter().all(|a| a.path().is_ident("doc")),
            "ambiguous interval kernel"
        );
        let expected = syn::parse_str::<syn::Signature>("fn accumulate_interval_ns(total: u128, start: i128, stop: i128) -> Option<(u128, u128)>")?;
        ensure!(kernel.sig == expected, "changed interval kernel signature");
        let [width, result, trace, tail] = kernel.block.stmts.as_slice() else { anyhow::bail!("changed interval kernel shape") };
        ensure!(
            *width == syn::parse_str::<syn::Stmt>("let width = stop.abs_diff(start);")?
                && *result
                    == syn::parse_str::<syn::Stmt>(
                        "let result = if start < stop { total.checked_add(width).map(|sum| (width, sum)) } else { None };"
                    )?
                && matches!(tail,syn::Stmt::Expr(syn::Expr::Path(p),None) if p.attrs.is_empty() && p.qself.is_none() && p.path.is_ident("result")),
            "interval calculation diverged from the fixed-width model"
        );
        // The entire module, including the diagnostic closure, is also hashed.
        let syn::Stmt::Expr(syn::Expr::Call(call), Some(_)) = trace else { anyhow::bail!("missing interval trace") };
        ensure!(
            call.attrs.is_empty()
                && *call.func == syn::parse_str::<syn::Expr>("stkcraft_trace::function_result")?
                && call.args.len() == 2
                && call.args.first() == Some(&syn::parse_str::<syn::Expr>(r#""mathlib::access::accumulate_interval_ns""#)?)
                && matches!(call.args.last(),Some(syn::Expr::Closure(c)) if c.inputs.is_empty()),
            "changed interval trace boundary"
        );
        Ok(())
    })
}

pub(super) fn inputs(root: &Path) -> Result<(String, String)> {
    audited!("interval::inputs", json!({"formula":"access.interval.accumulate","time_scale":"TAI","unit":"ns"}), {
        let rust = source(root, RUST)?;
        check_expression(&rust)?;
        let checker = source(root, CHECKER)?;
        ensure!(checker == include_str!("interval.rs").replace("\r\n", "\n"), "fixed-width audit executable is stale");
        Ok((format!("{:x}", Sha256::digest(rust.as_bytes())), format!("{:x}", Sha256::digest(checker.as_bytes()))))
    })
}

pub(super) fn record(binding: &(String, String), proofs: &[ScopedProof], axioms: &[String]) -> Result<String> {
    audited!("interval::record", json!({"axiom_count":axioms.len(),"theorem":THEOREM,"formulas":proofs.len()}), {
        let p = proofs.iter().find(|p| p.formula_id == "access.interval.accumulate").context("missing interval accumulation proposition")?;
        ensure!(axioms == ALLOWED_AXIOMS && p.theorem == "Stkcraft.interval_accumulation", "unexpected interval proof audit");
        let (definitions, rest) = MODEL.split_once("theorem interval_u128").context("missing machine theorem")?;
        let (statement, _) = rest.split_once(" := by").context("incomplete machine theorem")?;
        let evidence = json!({
            "formulaId":p.formula_id,"formulaInputsSha256":p.inputs_sha256,"theorem":THEOREM,
            "statement":format!("theorem interval_u128{statement}"),"definitions":definitions.trim(),
            "rustSource":RUST,"rustSourceSha256":binding.0,"checkerSource":CHECKER,"checkerSha256":binding.1,
            "proofSha256":format!("{:x}",Sha256::digest(MODEL.as_bytes())),
            "mathlibRev":MATHLIB_REV,"leanVersion":LEAN_VERSION,"axioms":axioms,
            "timeScale":"TAI","unit":"ns","endpointType":"i128","totalType":"u128",
            "modelStatus":"proved","algorithmStatus":"unproved","rustCorrespondence":"unverified",
            "binding":"checkedSourceSyntax","scope":"singleIntervalArithmetic",
            "remaining":["rustPrimitiveSemantics","diagnosticEffects","compilerCorrespondence","endpointQuantization","disjointness","eventCompleteness"]
        });
        Ok(serde_json::to_string_pretty(&evidence)? + "\n")
    })
}

pub(super) fn check_record(expected: &str, actual: &str) -> Result<()> {
    audited!("interval::check_record", json!({"bytes":actual.len(),"theorem":THEOREM}), {
        ensure!(expected == actual, "stale fixed-width evidence, rerun cargo xtask lean --write-evidence after review");
        Ok(())
    })
}

#[cfg(test)]
mod tests;
