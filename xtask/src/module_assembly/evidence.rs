//! Owner-run offline review. Paths and document contents never enter the
//! report. Only the fixed filenames and release pins from this build apply.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use stkcraft_modules::{formal, releases};
use stkcraft_trace::function_result;

#[cfg(test)]
mod tests;

const LOG_LIMIT: u64 = 2 * 1024 * 1024;
const PACKAGE_LIMIT: u64 = 32 * 1024 * 1024;

/// The input names are compiled into the catalog. Refuse links, nonfiles,
/// and growth past the limit even when the initial metadata looked normal.
fn check_file(path: &Path, pin: &str, heading: Option<&str>) -> Result<()> {
    let limit = if heading.is_some() { LOG_LIMIT } else { PACKAGE_LIMIT };
    let result = (|| {
        let meta = std::fs::symlink_metadata(path)?;
        ensure!(meta.is_file() && (1..=limit).contains(&meta.len()), "expected a bounded regular file");
        let mut reader = std::fs::File::open(path)?.take(limit + 1);
        let mut hasher = Sha256::new();
        if let Some(version) = heading {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes)?;
            ensure!(bytes.len() as u64 == meta.len(), "changelog size changed");
            hasher.update(&bytes);
            // A simultaneous update to the stored digest and a wrong version
            // must not accept an older entry or a release candidate as current.
            let text = std::str::from_utf8(&bytes)?;
            let token = text
                .lines()
                .find_map(|line| line.strip_prefix("## "))
                .and_then(|h| h.split_ascii_whitespace().next())
                .context("missing version heading")?;
            ensure!(token == version || token == format!("[{version}]"), "first version heading mismatch");
        } else {
            // Stream even the largest approved archives without parsing their contents.
            let size = std::io::copy(&mut reader, &mut hasher)?;
            ensure!(size == meta.len(), "archive size changed");
        }
        ensure!(format!("{:x}", hasher.finalize()) == pin, "SHA-256 mismatch");
        Ok(())
    })();
    function_result("xtask::module_assembly::evidence::check_file", || {
        json!({
            "input":{"changelog":heading.is_some(),"limit_bytes":limit,"expected_sha256":pin},
            "output":{"matched":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

/// Called only with the plan constructed from pinned sources, never an
/// imported manifest. A report is returned only after checking every input.
pub(super) fn verify(dir: &Path, pins: &Value) -> Result<Value> {
    let result = (|| {
        let mut files = Vec::new();
        for (domain, _, _) in releases::PUBLIC {
            let pin = pins.get(domain).context("missing public provider")?;
            let version = pin[if domain == "safety" { "referenceVersion" } else { "version" }].as_str().context("missing version")?;
            let name = format!("{domain}.CHANGELOG.md");
            let digest = pin["changelogSha256"].as_str().context("missing changelog pin")?;
            check_file(&dir.join(&name), digest, Some(version)).map_err(|e| anyhow::anyhow!("cannot verify {domain} changelog ({e})"))?;
            files.push(name);
            if matches!(domain, "time" | "geometry") {
                let package = pin["package"].as_str().context("missing Cargo package")?;
                let digest = pin["packageSha256"].as_str().context("missing Cargo pin")?;
                let name = format!("{package}-{version}.crate");
                check_file(&dir.join(&name), digest, None).map_err(|e| anyhow::anyhow!("cannot verify {domain} Cargo archive ({e})"))?;
                files.push(name);
            }
        }
        // Reuse the proof gate, including current statements, scope, axioms and
        // interval model. Matching bytes alone cannot establish those bindings.
        ensure!(pins["formal"]["bundleSha256"] == formal::BUNDLE_SHA256, "unexpected formal pin");
        ensure!(pins["formal"]["ckLayoutSha256"] == formal::CK_LAYOUT_SHA256, "unexpected CK layout pin");
        ensure!(pins["formal"]["quaternionSha256"] == formal::QUATERNION_SHA256, "unexpected quaternion pin");
        ensure!(pins["formal"]["ckWindowSha256"] == formal::CK_WINDOW_SHA256, "unexpected CK clock window pin");
        ensure!(pins["formal"]["ckHistorySha256"] == formal::CK_HISTORY_SHA256, "unexpected CK history pin");
        ensure!(pins["formal"]["pckConstantsSha256"] == formal::PCK_CONSTANTS_SHA256, "unexpected PCK constants pin");
        ensure!(pins["formal"]["binary64Sha256"] == formal::BINARY64_SHA256, "unexpected binary64 pin");
        ensure!(pins["formal"]["decimal64Sha256"] == formal::DECIMAL64_SHA256, "unexpected decimal64 pin");
        ensure!(pins["formal"]["relativeSha256"] == formal::RELATIVE_SHA256, "unexpected relative-state pin");
        ensure!(pins["formal"]["osculatingSha256"] == formal::OSCULATING_SHA256, "unexpected osculating pin");
        let name = "scoped-v1.json";
        let (scoped, pending) = crate::proofs::check(false, Some((&dir.join(name), formal::BUNDLE_SHA256)))
            .map_err(|_| anyhow::anyhow!("cannot verify formal bundle against this host"))?;
        files.push(name.into());
        Ok(json!({"verifiedFiles":files,"scopedRecords":scoped,"algorithmsWithoutProof":pending,
            "onlineServicesChecked":false,"leanExecuted":false}))
    })();
    function_result("xtask::module_assembly::evidence::verify", || {
        json!({
            "input":{"public_providers":releases::PUBLIC.len(),"proof_revision":formal::REVISION},
            "output":{"reviewed":result.is_ok()},"error":result.is_err()
        })
    });
    result
}
