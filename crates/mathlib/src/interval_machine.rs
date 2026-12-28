//! Query the auxiliary fixed-width theorem by a retained formula input digest.
//! Only the offline xtask audit checks source files and replays Lean.
use crate::{SpecError, evidence};
use serde::{Deserialize, Serialize};

/// The proved proposition concerns one modeled operation. The compiler and
/// event computations are outside its scope.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IntervalMachineProof {
    pub formula_id: String,
    pub formula_inputs_sha256: String,
    pub theorem: String,
    pub statement: String,
    pub definitions: String,
    pub rust_source: String,
    pub rust_source_sha256: String,
    pub checker_source: String,
    pub checker_sha256: String,
    pub proof_sha256: String,
    pub mathlib_rev: String,
    pub lean_version: String,
    pub axioms: Vec<String>,
    pub time_scale: String,
    pub unit: String,
    pub endpoint_type: String,
    pub total_type: String,
    pub model_status: String,
    pub algorithm_status: String,
    pub rust_correspondence: String,
    pub binding: String,
    pub scope: String,
    pub remaining: Vec<String>,
}

const FORMULA: &str = "access.interval.accumulate";
const THEOREM: &str = "Stkcraft.interval_u128";

/// Return the embedded audit only for the exact registered formula inputs.
/// A match identifies a proposition. It does not authenticate a supplied
/// timeline or certify any executable result.
pub fn checked_for(formula_inputs_sha256: &str) -> Result<IntervalMachineProof, SpecError> {
    let result = (|| {
        let model: IntervalMachineProof = serde_json::from_str(include_str!("../interval-machine.json")).map_err(|_| SpecError::InvalidEvidence)?;
        let registered = evidence::records()?;
        if model.formula_inputs_sha256 != formula_inputs_sha256
            || !registered.iter().any(|p| {
                p.formula_id == FORMULA
                    && p.theorem == "Stkcraft.interval_accumulation"
                    && p.inputs_sha256 == formula_inputs_sha256
                    && p.mathlib_rev == model.mathlib_rev
                    && p.lean_version == model.lean_version
            })
        {
            return Err(SpecError::InvalidEvidence);
        }
        validate(&model)?;
        Ok(model)
    })();
    stkcraft_trace::function_result("mathlib::interval_machine::checked_for", || {
        stkcraft_trace::json!({
            "input":{"formula":FORMULA,"digest_bytes":formula_inputs_sha256.len(),"time_scale":"TAI","unit":"ns"},
            "output":{"proof_sha256":result.as_ref().ok().map(|m|&m.proof_sha256)},"error":result.is_err()
        })
    });
    result
}

fn validate(m: &IntervalMachineProof) -> Result<(), SpecError> {
    let ok = m.formula_id == FORMULA
        && m.theorem == THEOREM
        && m.axioms == evidence::ALLOWED_AXIOMS
        && m.mathlib_rev == evidence::MATHLIB_REV
        && m.lean_version == evidence::LEAN_VERSION
        && m.scope == "singleIntervalArithmetic"
        && m.binding == "checkedSourceSyntax"
        && m.model_status == "proved"
        && m.algorithm_status == "unproved"
        && m.rust_correspondence == "unverified"
        && m.time_scale == "TAI"
        && m.unit == "ns"
        && m.endpoint_type == "i128"
        && m.total_type == "u128"
        && !m.remaining.is_empty()
        && !m.statement.is_empty()
        && !m.definitions.is_empty()
        && [&m.rust_source_sha256, &m.checker_sha256, &m.proof_sha256, &m.formula_inputs_sha256]
            .into_iter()
            .all(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    stkcraft_trace::function_result("mathlib::interval_machine::validate", || {
        stkcraft_trace::json!({
            "input":{"expected_theorem":THEOREM,"expected_mathlib":evidence::MATHLIB_REV,"axioms":m.axioms.len()},
            "output":{"valid":ok},"error":!ok
        })
    });
    if ok { Ok(()) } else { Err(SpecError::InvalidEvidence) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<serde_json::Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, event: &'static str, fields: serde_json::Value) {
            if event == "function.result" {
                self.0.lock().unwrap().push(fields);
            }
        }
    }

    #[test]
    fn query_requires_an_exact_registry_match_and_the_scoped_contract() {
        let registered = evidence::records().unwrap().into_iter().find(|p| p.formula_id == FORMULA).unwrap();
        let sink = std::sync::Arc::new(Capture::default());
        let _trace = stkcraft_trace::install(sink.clone());
        let m = checked_for(&registered.inputs_sha256).unwrap();
        assert_eq!(m.formula_inputs_sha256, registered.inputs_sha256);
        assert_eq!(checked_for(&"0".repeat(64)), Err(SpecError::InvalidEvidence));
        assert_eq!(checked_for(""), Err(SpecError::InvalidEvidence));
        for (field, replacement) in [
            ("theorem", "Stkcraft.timeline_group"),
            ("mathlibRev", ""),
            ("proofSha256", "0"),
            ("scope", "allIntervals"),
            ("algorithmStatus", "proved"),
            ("rustCorrespondence", "proved"),
            ("endpointType", "u128"),
            ("unit", "s"),
            ("timeScale", "UTC"),
        ] {
            let mut value = serde_json::to_value(&m).unwrap();
            value[field] = replacement.into();
            assert_eq!(validate(&serde_json::from_value(value).unwrap()), Err(SpecError::InvalidEvidence));
        }
        let mut altered = m;
        altered.axioms.push("sorryAx".into());
        assert_eq!(validate(&altered), Err(SpecError::InvalidEvidence));
        assert_eq!(checked_for("untrusted query text"), Err(SpecError::InvalidEvidence));
        let log = sink.0.lock().unwrap();
        for name in ["mathlib::interval_machine::validate", "mathlib::interval_machine::checked_for"] {
            for error in [false, true] {
                assert!(log.iter().any(|r| r["function"] == name && r["error"] == error));
            }
        }
        assert!(!serde_json::to_string(&*log).unwrap().contains("untrusted query text"));
    }
}
