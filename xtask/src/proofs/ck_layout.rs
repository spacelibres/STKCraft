//! The CK input is a separate, immutable Lean file. It does not belong to
//! the formula record count or certify the host's binary decoder.
use super::{ALLOWED_AXIOMS, Context, Digest, Result, Sha256, ensure};
use stkcraft_modules::formal::{CK_LAYOUT_SHA256, CK_LAYOUT_THEOREMS, REVISION};

pub(super) fn check(bytes: &[u8]) -> Result<()> {
    audited!("ck_layout::check", serde_json::json!({"provider":REVISION,"bytes":bytes.len(),"sha256":CK_LAYOUT_SHA256}), {
        ensure!(stkcraft_mathlib4::CK_LAYOUT_SHA256 == CK_LAYOUT_SHA256, "unreviewed CK layout pin");
        ensure!(
            bytes.len() == stkcraft_mathlib4::CK_LAYOUT_LEAN.len() && format!("{:x}", Sha256::digest(bytes)) == CK_LAYOUT_SHA256,
            "CK layout source digest mismatch"
        );
        Ok(())
    })
}

pub(super) fn audit(output: &str) -> Result<()> {
    audited!("ck_layout::audit", serde_json::json!({"source":CK_LAYOUT_SHA256,"bytes":output.len(),"theorems":CK_LAYOUT_THEOREMS.len()}), {
        // The pinned compiler prints the same three axioms in two orders.
        // Require the entire set once per theorem and no other declarations.
        ensure!(output.len() <= 4096, "oversized CK layout audit");
        let mut lines = output.lines();
        for name in CK_LAYOUT_THEOREMS {
            let report = lines.next().context("missing CK layout audit")?;
            let list = report
                .strip_prefix(&format!("'{name}' depends on axioms: ["))
                .and_then(|s| s.strip_suffix(']'))
                .context("unexpected CK layout declaration")?;
            ensure!(
                list.split(", ").count() == ALLOWED_AXIOMS.len() && ALLOWED_AXIOMS.iter().all(|expected| list.split(", ").any(|a| a == *expected)),
                "unexpected CK layout axioms for {name}"
            );
        }
        ensure!(lines.next().is_none(), "extra CK layout audit output");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_ck_input_including_line_endings_is_required() {
        let mut source = stkcraft_mathlib4::CK_LAYOUT_LEAN.to_vec();
        assert!(check(&source).is_ok());
        source[0] ^= 1;
        assert!(check(&source).is_err());
        assert!(check(&[]).is_err());
    }

    #[test]
    fn only_complete_ordered_ck_reports_with_reviewed_axioms_pass() {
        let mut lines = CK_LAYOUT_THEOREMS.map(|name| format!("'{name}' depends on axioms: [propext, Classical.choice, Quot.sound]"));
        let valid = lines.join("\n");
        assert!(audit(&valid).is_ok());
        assert!(audit(&valid.replace("propext, Classical.choice", "Classical.choice, propext").replace('\n', "\r\n")).is_ok());
        for bad in ["sorryAx", "propext", "Quot.sound, sorryAx", ""] {
            assert!(audit(&valid.replacen("Quot.sound", bad, 1)).is_err());
        }
        assert!(audit(&lines[1..].join("\n")).is_err());
        assert!(audit(&format!("{valid}\n{}", lines[0])).is_err());
        assert!(audit(&"x".repeat(4097)).is_err());
        lines.swap(0, 1);
        assert!(audit(&lines.join("\n")).is_err());
        lines[0] = lines[1].clone();
        assert!(audit(&lines.join("\n")).is_err());
    }
}
