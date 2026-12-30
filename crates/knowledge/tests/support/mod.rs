//! Use the registry checked by xtask so object skills never depend on a second formula list.
use stkcraft_knowledge::FormulaInfo;

#[allow(clippy::expect_used)] // A malformed checked-in registry must fail these integration tests.
pub(super) fn formulas() -> Vec<FormulaInfo> {
    serde_json::from_str(include_str!("../../../../knowledge/mathlib/registry.json")).expect("generated formula registry")
}
