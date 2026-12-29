use super::*;
use crate::module_assembly::{MIRROR, PLAN, provider_pins, write_plan};
use std::fs;

#[test]
fn offline_provider_review_is_all_or_nothing() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let stamp = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("stkcraft-reviews-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir)?;
    let mut output = Vec::new();
    assert!(write_plan(PLAN, MIRROR, Some(&dir), &mut output).is_err());
    assert!(output.is_empty());

    // Synthetic documents isolate the protocol. No network or cached provider
    // checkout is needed. Public pins remain unchanged in production.
    let mut pins = provider_pins(PLAN, MIRROR, include_str!("../../../../Cargo.lock"))?;
    let mut paths = Vec::new();
    for (domain, _, _) in releases::PUBLIC {
        let pin = &mut pins[domain];
        let ver = pin[if domain == "safety" { "referenceVersion" } else { "version" }].as_str().context("missing version")?.to_owned();
        let log = if domain == "formal" { format!("## {ver} · test\n") } else { format!("## [{ver}] - test\n") };
        let path = dir.join(format!("{domain}.CHANGELOG.md"));
        fs::write(&path, &log)?;
        pin["changelogSha256"] = format!("{:x}", Sha256::digest(log.as_bytes())).into();
        paths.push(path);
        if let Some(name) = pin["package"].as_str() {
            let path = dir.join(format!("{name}-{ver}.crate"));
            fs::write(&path, domain)?;
            pin["packageSha256"] = format!("{:x}", Sha256::digest(domain.as_bytes())).into();
            paths.push(path);
        }
    }
    let bundle = dir.join("scoped-v1.json");
    fs::write(&bundle, stkcraft_mathlib4::SCOPED_V1_JSON)?;
    paths.push(bundle);
    let review = verify(&dir, &pins)?;
    let mut stale = pins.clone();
    stale["formal"]["ckLayoutSha256"] = formal::BUNDLE_SHA256.into();
    assert!(verify(&dir, &stale).is_err());
    let mut stale = pins.clone();
    stale["formal"]["ckHistorySha256"] = formal::CK_WINDOW_SHA256.into();
    assert!(verify(&dir, &stale).is_err());
    let mut stale = pins.clone();
    stale["formal"]["relativeSha256"] = formal::OSCULATING_SHA256.into();
    assert!(verify(&dir, &stale).is_err());
    stale["formal"].as_object_mut().context("formal pins")?.remove("relativeSha256");
    assert!(verify(&dir, &stale).is_err());
    let mut stale = pins.clone();
    stale["formal"]["osculatingSha256"] = formal::BINARY64_SHA256.into();
    assert!(verify(&dir, &stale).is_err());
    stale["formal"].as_object_mut().context("formal pins")?.remove("osculatingSha256");
    assert!(verify(&dir, &stale).is_err());
    let mut stale = pins.clone();
    stale["formal"]["decimal64Sha256"] = formal::BINARY64_SHA256.into();
    assert!(verify(&dir, &stale).is_err());
    stale["formal"].as_object_mut().context("formal pins")?.remove("decimal64Sha256");
    assert!(verify(&dir, &stale).is_err());
    let mut stale = pins.clone();
    stale["formal"]["binary64Sha256"] = formal::PCK_CONSTANTS_SHA256.into();
    assert!(verify(&dir, &stale).is_err());
    stale["formal"].as_object_mut().context("formal pins")?.remove("binary64Sha256");
    assert!(verify(&dir, &stale).is_err());
    let mut stale = pins.clone();
    stale["formal"]["pckConstantsSha256"] = formal::CK_HISTORY_SHA256.into();
    assert!(verify(&dir, &stale).is_err());
    stale["formal"].as_object_mut().context("formal pins")?.remove("pckConstantsSha256");
    assert!(verify(&dir, &stale).is_err());
    let mut swapped = pins.clone();
    swapped["formal"]["quaternionSha256"] = formal::CK_LAYOUT_SHA256.into();
    assert!(verify(&dir, &swapped).is_err());
    assert_eq!(review["verifiedFiles"].as_array().context("files")?.len(), 8);
    assert_eq!(review["onlineServicesChecked"], false);
    assert_eq!(review["leanExecuted"], false);
    assert_eq!(review["scopedRecords"], stkcraft_mathlib::evidence::records()?.len());
    assert!(!review.to_string().contains("stkcraft-reviews-"));
    for path in &paths {
        let body = fs::read(path)?;
        fs::remove_file(path)?;
        assert!(verify(&dir, &pins).is_err());
        let mut corrupt = body.clone();
        *corrupt.last_mut().context("expected a nonempty fixture")? ^= 1;
        fs::write(path, corrupt)?;
        assert!(verify(&dir, &pins).is_err());
        fs::write(path, body)?;
    }
    // Even matching hashes cannot approve a stale version or a candidate.
    for bad in ["## [0.2.10-rc.1]\n## [0.2.10]\n", "## 0.2.100\n", "## [0.2.10\n", "0.2.10"] {
        let digest = format!("{:x}", Sha256::digest(bad.as_bytes()));
        fs::write(dir.join("time.CHANGELOG.md"), bad)?;
        pins["time"]["changelogSha256"] = digest.into();
        assert!(verify(&dir, &pins).is_err());
    }
    let path = dir.join("time.CHANGELOG.md");
    fs::File::create(&path)?.set_len(LOG_LIMIT + 1)?;
    assert!(check_file(&path, "", Some("0.2.10")).is_err_and(|e| e.to_string().contains("bounded regular file")));
    assert!(check_file(&dir, "", None).is_err());
    #[cfg(unix)]
    {
        fs::remove_file(&path)?;
        let other = dir.join("geometry.CHANGELOG.md");
        std::os::unix::fs::symlink(&other, &path)?;
        let digest = format!("{:x}", Sha256::digest(fs::read(&other)?));
        assert!(check_file(&path, &digest, None).is_err());
    }
    for path in paths {
        fs::remove_file(path)?;
    }
    fs::remove_dir(&dir)?;
    Ok(())
}
