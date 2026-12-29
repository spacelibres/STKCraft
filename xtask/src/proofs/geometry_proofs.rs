//! Independently pinned geometry mathematics. None of these inputs belongs to the
//! 48 formula claims. The CLI never discovers Lean files from user paths.
use super::{ALLOWED_AXIOMS, Context, Digest, Result, Sha256, ensure};
use stkcraft_modules::formal;

pub(super) struct Input {
    pub(super) file: &'static str,
    pub(super) bytes: &'static [u8],
    digest: &'static str,
    declared: &'static str,
    pub(super) theorems: &'static [&'static str],
}

pub(super) const INPUTS: [Input; 9] = [
    Input {
        file: "Relative.lean",
        bytes: stkcraft_mathlib4::RELATIVE_LEAN,
        digest: formal::RELATIVE_SHA256,
        declared: stkcraft_mathlib4::RELATIVE_SHA256,
        theorems: &formal::RELATIVE_THEOREMS,
    },
    Input {
        file: "Osculating.lean",
        bytes: stkcraft_mathlib4::OSCULATING_LEAN,
        digest: formal::OSCULATING_SHA256,
        declared: stkcraft_mathlib4::OSCULATING_SHA256,
        theorems: &formal::OSCULATING_THEOREMS,
    },
    Input {
        file: "CkLayout.lean",
        bytes: stkcraft_mathlib4::CK_LAYOUT_LEAN,
        digest: formal::CK_LAYOUT_SHA256,
        declared: stkcraft_mathlib4::CK_LAYOUT_SHA256,
        theorems: &formal::CK_LAYOUT_THEOREMS,
    },
    Input {
        file: "Quaternion.lean",
        bytes: stkcraft_mathlib4::QUATERNION_LEAN,
        digest: formal::QUATERNION_SHA256,
        declared: stkcraft_mathlib4::QUATERNION_SHA256,
        theorems: &formal::QUATERNION_THEOREMS,
    },
    Input {
        file: "CkWindow.lean",
        bytes: stkcraft_mathlib4::CK_WINDOW_LEAN,
        digest: formal::CK_WINDOW_SHA256,
        declared: stkcraft_mathlib4::CK_WINDOW_SHA256,
        theorems: &formal::CK_WINDOW_THEOREMS,
    },
    Input {
        file: "CkHistory.lean",
        bytes: stkcraft_mathlib4::CK_HISTORY_LEAN,
        digest: formal::CK_HISTORY_SHA256,
        declared: stkcraft_mathlib4::CK_HISTORY_SHA256,
        theorems: &formal::CK_HISTORY_THEOREMS,
    },
    Input {
        file: "PckConstants.lean",
        bytes: stkcraft_mathlib4::PCK_CONSTANTS_LEAN,
        digest: formal::PCK_CONSTANTS_SHA256,
        declared: stkcraft_mathlib4::PCK_CONSTANTS_SHA256,
        theorems: &formal::PCK_CONSTANTS_THEOREMS,
    },
    Input {
        file: "Binary64.lean",
        bytes: stkcraft_mathlib4::BINARY64_LEAN,
        digest: formal::BINARY64_SHA256,
        declared: stkcraft_mathlib4::BINARY64_SHA256,
        theorems: &formal::BINARY64_THEOREMS,
    },
    Input {
        file: "Decimal64.lean",
        bytes: stkcraft_mathlib4::DECIMAL64_LEAN,
        digest: formal::DECIMAL64_SHA256,
        declared: stkcraft_mathlib4::DECIMAL64_SHA256,
        theorems: &formal::DECIMAL64_THEOREMS,
    },
];

impl Input {
    pub(super) fn check(&self, bytes: &[u8]) -> Result<()> {
        audited!("geometry_proofs::Input::check", serde_json::json!({"provider":formal::REVISION,"bytes":bytes.len(),"sha256":self.digest}), {
            ensure!(self.declared == self.digest, "unreviewed geometry proof pin");
            ensure!(
                bytes.len() == self.bytes.len() && format!("{:x}", Sha256::digest(bytes)) == self.digest,
                "geometry proof source digest mismatch"
            );
            Ok(())
        })
    }

    pub(super) fn audit(&self, output: &str) -> Result<()> {
        audited!("geometry_proofs::Input::audit", serde_json::json!({"source":self.digest,"bytes":output.len(),"theorems":self.theorems.len()}), {
            // Order varies. Match each exact audited set, including the
            // smaller sets for search and reset, without allowing additions.
            ensure!(output.len() <= 4096, "oversized geometry proof audit");
            let mut lines = output.lines();
            for name in self.theorems {
                let report = lines.next().context("missing geometry proof audit")?;
                let list = report
                    .strip_prefix(&format!("'{name}' depends on axioms: ["))
                    .and_then(|s| s.strip_suffix(']'))
                    .context("unexpected geometry proof declaration")?;
                let required: &[&str] = match *name {
                    "Stkcraft.GeoCalc.ck_scan_miss" | "Stkcraft.GeoCalc.decimal_append" => &["propext", "Quot.sound"],
                    "Stkcraft.GeoCalc.decimal_fold"
                    | "Stkcraft.GeoCalc.ck_scan_priority"
                    | "Stkcraft.GeoCalc.ck_batch_reset"
                    | "Stkcraft.GeoCalc.ck_batch_reverse" => &["propext"],
                    _ => &ALLOWED_AXIOMS,
                };
                ensure!(
                    list.split(", ").count() == required.len() && required.iter().all(|expected| list.split(", ").any(|a| a == *expected)),
                    "unexpected geometry proof axioms for {name}"
                );
            }
            ensure!(lines.next().is_none(), "extra geometry proof audit output");
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_proof_uses_the_reviewed_binary64_model() {
        let input = INPUTS.iter().find(|p| p.file == "Decimal64.lean").expect("missing decimal audit");
        assert_eq!(input.theorems.len(), 6);
        assert_eq!(input.digest, "08e1433f1f92c9f0b9923fc3cf3a1375e0797a70a3ab208e57d09d23885b1f43");
        let source = std::str::from_utf8(input.bytes).unwrap();
        assert!(source.starts_with("import GeoCalc.Binary64\n"));
        assert!(source.lines().filter_map(|line| line.strip_prefix("#print axioms ")).eq(input.theorems.iter().copied()));
    }

    #[test]
    fn binary64_proof_imports_reviewed_science_and_audits_all_declarations() {
        let input = INPUTS.iter().find(|p| p.file == "Binary64.lean").expect("missing binary64 audit");
        assert_eq!(input.theorems.len(), 8);
        assert_eq!(input.digest, "5f5a44504c8f793f9eebdd87dc8239468179b939b78e9504532288e783949882");
        let source = std::str::from_utf8(input.bytes).unwrap();
        assert!(source.starts_with("import Stkcraft.Scientific\n"));
        assert!(source.lines().filter_map(|line| line.strip_prefix("#print axioms ")).eq(input.theorems.iter().copied()));
        assert!(input.theorems.contains(&"Stkcraft.GeoCalc.binary64_certificate"));
    }

    #[test]
    fn pck_reports_require_seven_scoped_declarations() {
        let input = INPUTS.iter().find(|p| p.file == "PckConstants.lean").expect("missing constants audit");
        assert_eq!(input.theorems.len(), 7);
        assert_eq!(input.digest, "fe64b8c5e76ed4dd32ce612017b2432c4b7f128dbca912d23038c289d871386a");
        let source = std::str::from_utf8(input.bytes).unwrap();
        assert!(source.lines().filter_map(|line| line.strip_prefix("#print axioms ")).eq(input.theorems.iter().copied()));
    }

    #[test]
    fn every_provider_exports_the_exact_qualified_lean_declarations() {
        for input in &INPUTS {
            let source = std::str::from_utf8(input.bytes).unwrap();
            let declarations = source.lines().filter_map(|s| s.strip_prefix("#print axioms ")).collect::<Vec<_>>();
            assert_eq!(declarations, input.theorems, "{}", input.file);
        }
    }

    #[test]
    fn proof_sources_are_not_interchangeable() {
        for input in &INPUTS {
            assert!(input.check(input.bytes).is_ok());
            let mut corrupt = input.bytes.to_vec();
            corrupt[0] ^= 1;
            assert!(input.check(&corrupt).is_err());
            assert!(input.check(&[]).is_err());
            let bad_pin = Input { declared: formal::BUNDLE_SHA256, ..*input };
            assert!(bad_pin.check(input.bytes).is_err());
            for other in &INPUTS {
                assert_eq!(input.check(other.bytes).is_ok(), input.file == other.file);
            }
        }
    }

    #[test]
    fn only_complete_ordered_geometry_reports_with_reviewed_axioms_pass() {
        for input in &INPUTS {
            let mut lines: Vec<_> = input
                .theorems
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    let axioms = match (input.file, i) {
                        ("CkHistory.lean", 0) | ("Decimal64.lean", 1) => "propext, Quot.sound",
                        ("CkHistory.lean", 1..=3) | ("Decimal64.lean", 0) => "propext",
                        _ => "propext, Classical.choice, Quot.sound",
                    };
                    format!("'{name}' depends on axioms: [{axioms}]")
                })
                .collect();
            let valid = lines.join("\n");
            assert!(input.audit(&valid).is_ok(), "{}", input.file);
            assert!(input.audit(&valid.replacen("propext", "propext, Classical.choice", 1)).is_err());
            if input.file == "CkHistory.lean" {
                assert!(input.audit(&valid.replacen("[propext]", "[propext, Classical.choice, Quot.sound]", 1)).is_err());
            }
            for other in &INPUTS {
                assert_eq!(other.audit(&valid).is_ok(), input.file == other.file);
            }
            assert!(input.audit(&valid.replace("propext, Classical.choice", "Classical.choice, propext").replace('\n', "\r\n")).is_ok());
            for bad in ["sorryAx", "propext", "Quot.sound, sorryAx", ""] {
                assert!(input.audit(&valid.replacen("Quot.sound", bad, 1)).is_err());
            }
            assert!(input.audit(&lines[1..].join("\n")).is_err());
            assert!(input.audit(&format!("{valid}\n{}", lines[0])).is_err());
            assert!(input.audit(&"x".repeat(4097)).is_err());
            lines.swap(0, 1);
            assert!(input.audit(&lines.join("\n")).is_err());
            lines[0] = lines[1].clone();
            assert!(input.audit(&lines.join("\n")).is_err());
        }
    }
}
