//! Product versions and internal iteration records; no release or publication side effects.
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use chrono::NaiveDate;
use semver::Version;
use toml_edit::DocumentMut;

use super::Result;

const LOGS: [&str; 2] = ["CHANGELOG.md", "docs/en/CHANGELOG.md"];
const MAX_TEXT: u64 = 8 * 1024 * 1024;
/// GitHub `main` is the single product version line; every iteration starts from it.
const DEFAULT_REMOTE_REF: &str = "origin/main";
const REMOTE_CHECK_USAGE: &str = "usage: cargo xtask version remote-check [<git ref, default origin/main>]";

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    if args.first().is_some_and(|action| action == "remote-check") {
        return remote_check(root, args.get(1..).unwrap_or_default());
    }
    let original = read_text(&root.join("Cargo.toml"))?;
    let current = manifest_version(&original)?;
    if args.is_empty() {
        println!("{current}");
        return Ok(());
    }
    let next = match args {
        [action, level] if action == "bump" => bump(&current, level)?,
        [action, version] if action == "set" => parse_version(version)?,
        _ => return Err("usage: cargo xtask version [bump patch|minor|major|set X.Y.Z[-rc.N]|remote-check [<ref>]]".into()),
    };
    update(root, &next, refresh_lock)?;
    println!("{current} -> {next} (internal version; no tag or release created)");
    Ok(())
}

pub fn check(root: &Path) -> Result<()> {
    let result = (|| -> Result<_> {
        let version = manifest_version(&read_text(&root.join("Cargo.toml"))?)?;
        let pins = plan_changelog([&read_text(&root.join(LOGS[0]))?, &read_text(&root.join(LOGS[1]))?])?;
        if version.to_string() != env!("CARGO_PKG_VERSION") {
            return Err("rebuild xtask for the current workspace version".into());
        }
        println!("changelog: ok (bilingual history matches workspace version {version}, plan recorded in {})", pins["version"]);
        Ok(version)
    })();
    stkcraft_trace::function_result("xtask::versioning::check", || {
        serde_json::json!({
            "input":{"logs":LOGS.len()},"output":{"version":result.as_ref().ok().map(ToString::to_string)},"error":result.is_err()
        })
    });
    result.map(|_| ())
}

/// Bind the newest structured plan note to one product version in both logs.
/// Unrelated product versions need not repeat an unchanged plan.
pub(super) fn plan_changelog(logs: [&str; 2]) -> Result<serde_json::Value> {
    use sha2::{Digest, Sha256};
    let identity = stkcraft_modules::assembly_identity();
    let result = (|| -> Result<_> {
        let revision = identity["planRevision"].as_str().ok_or("missing plan revision")?;
        let date = identity["updated"].as_str().ok_or("missing plan date")?;
        if NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() || date.len() != 10 {
            return Err("invalid plan date".into());
        }
        let mut pins = serde_json::json!({});
        let mut baseline = None;
        for ((name, log), lang) in LOGS.into_iter().zip(logs).zip(["zh", "en"]) {
            if log.len() as u64 > MAX_TEXT {
                return Err(format!("{name} exceeds the 8 MiB text limit"));
            }
            let text = log.replace("\r\n", "\n");
            let entries = history(&text).map_err(|e| format!("{name}: {e}"))?;
            if entries.first().is_none_or(|(v, _)| v.to_string() != env!("CARGO_PKG_VERSION")) {
                return Err(format!("{name}: workspace version mismatch"));
            }
            let mut current = None;
            let mut seen = [false; 4];
            let mut slot = None;
            let mut owner = None;
            let mut versions = entries.iter();
            for line in text.lines() {
                if line.starts_with("## ") {
                    current = versions.next();
                    slot = None;
                } else if let Some(title) = line.strip_prefix("### ") {
                    slot = ["Changes", "Migration", "Validation", "Limitations"].iter().position(|&n| n == title);
                } else if let Some((id, note)) = line.strip_prefix("- P").and_then(|s| s.split_once(" · ")) {
                    if !id.starts_with(|c: char| c.is_ascii_digit()) || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                        continue;
                    }
                    // A stale pair of plans cannot claim an older review once a newer one exists.
                    if owner.is_none() && revision.strip_prefix('P') != Some(id) {
                        return Err(format!("{name}: newest plan revision differs from {revision}"));
                    }
                    if revision.strip_prefix('P') == Some(id) {
                        let entry = current.ok_or("plan entry outside version history")?;
                        let index = slot.ok_or("unrecognized plan review section")?;
                        let flag = seen.get_mut(index).ok_or("missing plan review section")?;
                        let content = if index == 0 {
                            note.strip_prefix(date).and_then(|s| s.strip_prefix(" · ")).ok_or("plan review date mismatch")?
                        } else {
                            note
                        };
                        if *flag || content.trim().is_empty() || owner.is_some_and(|prior| prior != entry) {
                            return Err(format!("{name}: duplicate, empty or split review for {revision}"));
                        }
                        *flag = true;
                        owner = Some(entry);
                    }
                }
            }
            if !seen.into_iter().all(|present| present) {
                return Err(format!("{name}: incomplete review for {revision}"));
            }
            let version = owner.ok_or("missing plan review")?.0.to_string();
            if baseline.as_ref().is_some_and(|prior| *prior != entries || pins["version"] != version) {
                return Err("bilingual history or plan version differs".into());
            }
            baseline = Some(entries);
            pins["version"] = version.into();
            pins[lang] = serde_json::json!({"path":name, "sha256":format!("{:x}", Sha256::digest(text.as_bytes()))});
        }
        Ok(pins)
    })();
    stkcraft_trace::function_result("xtask::versioning::plan_changelog", || {
        serde_json::json!({
            "input":{"assembly":identity,"bytes":logs.map(str::len)},"output":result.as_ref().ok(),"error":result.is_err()
        })
    });
    result
}

/// Compare the working tree's version line with a fetched git reference (default `origin/main`):
/// the local version must equal the reference's or be exactly its next version, and the local
/// changelog must keep every record the reference has. Owner-run before commit and merge; it
/// reads git objects only and is deliberately not part of `xtask ci` (CI stays shared).
pub fn remote_check(root: &Path, args: &[String]) -> Result<()> {
    let result = (|| -> Result<_> {
        let reference = match args {
            [] => DEFAULT_REMOTE_REF,
            [reference] => reference.as_str(),
            _ => return Err(REMOTE_CHECK_USAGE.into()),
        };
        validate_reference(reference)?;
        // A fetch can move a tracking ref between reads. Resolve the tree once.
        let tree = Command::new("git")
            .args(["rev-parse", "--verify", &format!("{reference}^{{tree}}")])
            .current_dir(root)
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("cannot run git: {e}"))?;
        let id = std::str::from_utf8(&tree.stdout).map_err(|_| "invalid git tree")?.trim();
        if !tree.status.success() || !matches!(id.len(), 40 | 64) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("cannot resolve {reference} to a git tree; run git fetch origin first"));
        }
        let remote = manifest_version(&git_show(root, id, "Cargo.toml")?).map_err(|e| format!("{reference}: {e}"))?;
        let local = manifest_version(&read_text(&root.join("Cargo.toml"))?)?;
        let mut baseline = None;
        let mut relation = None;
        for name in LOGS {
            let prior = git_show(root, id, name)?.replace("\r\n", "\n");
            let current = read_text(&root.join(name))?.replace("\r\n", "\n");
            let before = history(&prior).map_err(|e| format!("{reference}:{name}: {e}"))?;
            let after = history(&current).map_err(|e| format!("{name}: {e}"))?;
            relation = Some(compare_with_remote(&local, &after, &remote, &before).map_err(|e| format!("{name}: {e}"))?);
            if baseline.as_ref().is_some_and(|entries| *entries != after) {
                return Err("Chinese and English changelog versions/dates differ".into());
            }
            // Compare the full versioned suffix, including verification and
            // limitations. A translated preamble can evolve independently.
            let old = versioned_text(&prior)?;
            let new = versioned_text(&current)?;
            let kept = if local == remote { new } else { new.split_once("\n## ").ok_or("missing retained history")?.1 };
            if kept != old {
                return Err(format!("{name}: published history differs from {reference}; record corrections in the next version"));
            }
            baseline = Some(after);
        }
        let relation = relation.ok_or("no changelogs")?;
        println!("version remote-check: ok (local {local}, {reference} {remote}: {relation}, bilingual history preserved, tree {id})");
        Ok(relation)
    })();
    stkcraft_trace::function_result("xtask::versioning::remote_check", || {
        serde_json::json!({
            "input":{"arguments":args.len()},"output":{"relation":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result.map(|_| ())
}

/// A reference is passed to Git. Refuse anything that could be read as an
/// option or change which object is addressed.
fn validate_reference(reference: &str) -> Result<()> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-');
    if reference.is_empty() || reference.len() > 200 || reference.starts_with('-') || reference.contains("..") || !reference.chars().all(allowed) {
        return Err(format!("invalid git reference for remote-check; {REMOTE_CHECK_USAGE}"));
    }
    Ok(())
}

fn git_show(root: &Path, reference: &str, path: &str) -> Result<String> {
    let result = (|| -> Result<_> {
        // Never buffer the whole object before enforcing MAX_TEXT.
        let mut child = Command::new("git")
            .args(["cat-file", "blob", &format!("{reference}:{path}")])
            .current_dir(root)
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot run git: {e}"))?;
        let mut text = String::new();
        let read = child.stdout.take().ok_or("missing git output")?.take(MAX_TEXT + 1).read_to_string(&mut text);
        let status = child.wait().map_err(|e| format!("cannot wait for git: {e}"))?;
        if text.len() as u64 > MAX_TEXT {
            return Err(format!("{path} exceeds the 8 MiB text limit"));
        }
        if !status.success() {
            return Err(format!("missing or unreadable {path} in reference tree"));
        }
        read.map_err(|_| format!("cannot read {path} as UTF-8"))?;
        Ok(text)
    })();
    stkcraft_trace::function_result("xtask::versioning::git_show", || {
        serde_json::json!({
            "input":{"manifest":path=="Cargo.toml","english":path==LOGS[1]},"output":{"bytes":result.as_ref().ok().map(String::len)},"error":result.is_err()
        })
    });
    result
}

/// The local line is the remote line or exactly one step ahead of it, and keeps its history.
fn compare_with_remote(
    local: &Version,
    local_log: &[(Version, NaiveDate)],
    remote: &Version,
    remote_log: &[(Version, NaiveDate)],
) -> Result<&'static str> {
    let result = (|| -> Result<_> {
        if remote_log.first().map(|(version, _)| version) != Some(remote) {
            return Err(format!("remote changelog does not start with its manifest version {remote}"));
        }
        if local_log.first().map(|(version, _)| version) != Some(local) {
            return Err(format!("local changelog does not start with its manifest version {local}"));
        }
        let local_base = Version::new(local.major, local.minor, local.patch);
        // A new line of candidates starts at rc.1; after rc.N only rc.N+1 or the final release follows.
        let first_step = local.pre.is_empty() || rc_number(local) == Some(1);
        let next_candidate = rc_number(remote).and_then(|number| number.checked_add(1));
        let relation = if local == remote {
            "same version"
        } else if local < remote {
            return Err(format!("local version {local} is behind the remote {remote}; branch from the fetched remote first"));
        } else if first_step && ["patch", "minor", "major"].iter().any(|level| bump(remote, level).is_ok_and(|next| next == local_base)) {
            "next version"
        } else if !remote.pre.is_empty()
            && local_base == Version::new(remote.major, remote.minor, remote.patch)
            && (local.pre.is_empty() || (next_candidate.is_some() && rc_number(local) == next_candidate))
        {
            "next release candidate or final"
        } else {
            return Err(format!("local version {local} skips ahead of the remote {remote}; use its next patch, minor or major version"));
        };
        let prior = local_log.get(usize::from(local != remote)..).ok_or("missing local history")?;
        for (index, entry) in remote_log.iter().enumerate() {
            if prior.get(index) != Some(entry) {
                return Err(format!("local changelog lacks the remote record {} ({}) in order", entry.0, entry.1));
            }
        }
        if prior.len() != remote_log.len() {
            return Err("extra historical changelog version".into());
        }
        Ok(relation)
    })();
    stkcraft_trace::function_result("xtask::versioning::compare_with_remote", || {
        serde_json::json!({
            "input":{"local":local.to_string(),"remote":remote.to_string(),"entries":[local_log.len(),remote_log.len()]},
            "output":{"relation":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result
}

/// The N of a `-rc.N` prerelease (validated by `parse_version`).
fn rc_number(version: &Version) -> Option<u64> {
    version.pre.as_str().strip_prefix("rc.").and_then(|number| number.parse::<u64>().ok())
}

fn read_text(path: &Path) -> Result<String> {
    let mut text = String::new();
    fs::File::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .take(MAX_TEXT + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if text.len() as u64 > MAX_TEXT {
        return Err(format!("{} exceeds the 8 MiB text limit", path.display()));
    }
    Ok(text)
}

fn parse_version(text: &str) -> Result<Version> {
    let version = Version::parse(text).map_err(|e| format!("invalid product version: {e}"))?;
    if !version.build.is_empty() {
        return Err("build metadata belongs in build information, not the product version".into());
    }
    if !version.pre.is_empty() {
        let number = version.pre.as_str().strip_prefix("rc.").and_then(|n| n.parse::<u64>().ok());
        if number.is_none_or(|n| n == 0) {
            return Err("only prereleases -rc.N with positive N are supported".into());
        }
    }
    Ok(version)
}

fn manifest_version(text: &str) -> Result<Version> {
    let doc = text.parse::<DocumentMut>().map_err(|e| format!("invalid workspace manifest: {e}"))?;
    let text = doc
        .get("workspace")
        .and_then(|item| item.get("package"))
        .and_then(|item| item.get("version"))
        .and_then(toml_edit::Item::as_str)
        .ok_or("workspace.package.version is missing or not a string")?;
    parse_version(text)
}

fn bump(current: &Version, level: &str) -> Result<Version> {
    if !current.pre.is_empty() {
        return Err("use version set to advance or finalize an RC".into());
    }
    let next = |value: u64| value.checked_add(1).ok_or_else(|| "version component overflow".to_string());
    match level {
        "patch" => Ok(Version::new(current.major, current.minor, next(current.patch)?)),
        "minor" => Ok(Version::new(current.major, next(current.minor)?, 0)),
        "major" => Ok(Version::new(next(current.major)?, 0, 0)),
        _ => Err("bump level must be patch, minor or major".into()),
    }
}

/// A file may begin with the first record, without a translated preamble.
fn versioned_text(text: &str) -> Result<&str> {
    let result = text
        .strip_prefix("## ")
        .or_else(|| text.split_once("\n## ").map(|(_, records)| records))
        .ok_or_else(|| "changelog has no version records".to_owned());
    stkcraft_trace::function_result("xtask::versioning::versioned_text", || {
        serde_json::json!({
            "input":{"bytes":text.len()},"output":{"bytes":result.as_ref().ok().map(|s|s.len())},"error":result.is_err()
        })
    });
    result
}

fn history(text: &str) -> Result<Vec<(Version, NaiveDate)>> {
    let result = (|| -> Result<_> {
        let mut entries = Vec::new();
        for section in versioned_text(text)?.split("\n## ") {
            let (heading, body) = section.split_once('\n').ok_or("empty changelog record")?;
            let (version, date_text) = heading.trim().split_once("] - ").ok_or("expected ## [X.Y.Z] - YYYY-MM-DD")?;
            let version = parse_version(version.strip_prefix('[').ok_or("expected bracketed version")?)?;
            let date = NaiveDate::parse_from_str(date_text, "%Y-%m-%d").map_err(|e| format!("invalid changelog date: {e}"))?;
            if date_text.len() != 10 || date.format("%Y-%m-%d").to_string() != date_text {
                return Err("changelog date must use YYYY-MM-DD".into());
            }
            if entries.last().is_some_and(|(previous, _)| *previous <= version) {
                return Err("changelog versions must be unique and newest first".into());
            }
            for required in ["Changes", "Validation"] {
                let marker = format!("### {required}\n");
                let content = body.split_once(&marker).map(|(_, rest)| rest.split("\n### ").next().unwrap_or(rest)).unwrap_or("");
                if !content.lines().any(|line| line.trim().strip_prefix("- ").is_some_and(|text| !text.trim().is_empty())) {
                    return Err(format!("{version}: nonempty {required} bullets required"));
                }
            }
            if body.lines().any(|line| ["TODO", "TBD", "待填写"].iter().any(|placeholder| line.contains(placeholder))) {
                return Err(format!("{version}: changelog contains a placeholder"));
            }
            entries.push((version, date));
        }
        Ok(entries)
    })();
    stkcraft_trace::function_result("xtask::versioning::history", || {
        serde_json::json!({
            "input":{"bytes":text.len()},"output":{"records":result.as_ref().ok().map(Vec::len)},"error":result.is_err()
        })
    });
    result
}

fn check_logs(root: &Path, version: &Version) -> Result<()> {
    let mut baseline = None;
    for name in LOGS {
        let text = read_text(&root.join(name))?.replace("\r\n", "\n");
        let entries = history(&text).map_err(|e| format!("{name}: {e}"))?;
        if entries.first().map(|(entry, _)| entry) != Some(version) {
            return Err(format!("{name}: first entry must document target version {version} before changing the manifest"));
        }
        if baseline.as_ref().is_some_and(|previous| *previous != entries) {
            return Err("Chinese and English changelog versions/dates differ".into());
        }
        baseline = Some(entries);
    }
    Ok(())
}

fn update(root: &Path, next: &Version, refresh: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let manifest_path = root.join("Cargo.toml");
    let lock_path = root.join("Cargo.lock");
    let original = read_text(&manifest_path)?;
    let current = manifest_version(&original)?;
    if *next <= current {
        return Err("version must increase; reuse and downgrade are forbidden".into());
    }
    check_logs(root, next)?;
    let lock = read_text(&lock_path)?;
    let mut document = original.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    let item = document
        .get_mut("workspace")
        .and_then(|item| item.get_mut("package"))
        .and_then(|item| item.get_mut("version"))
        .ok_or("workspace version disappeared")?;
    let decoration = item.as_value().map(|value| value.decor().clone());
    let mut replacement = toml_edit::value(next.to_string());
    if let (Some(decoration), Some(value)) = (decoration, replacement.as_value_mut()) {
        *value.decor_mut() = decoration;
    }
    *item = replacement;
    fs::write(&manifest_path, document.to_string()).map_err(|e| e.to_string())?;
    if let Err(error) = refresh(root) {
        // A failed Cargo operation must not leave half of the version change applied.
        let restored_manifest = fs::write(&manifest_path, &original);
        let restored_lock = fs::write(&lock_path, lock);
        if restored_manifest.is_err() || restored_lock.is_err() {
            return Err(format!("{error}; rollback incomplete: inspect Cargo.toml and Cargo.lock before continuing"));
        }
        return Err(format!("{error}; manifest and lockfile restored"));
    }
    Ok(())
}

fn refresh_lock(root: &Path) -> Result<()> {
    let status = Command::new("cargo")
        .args(["metadata", "--offline", "--no-deps", "--format-version", "1"])
        .current_dir(root)
        .stdout(Stdio::null())
        .status()
        .map_err(|e| format!("cannot refresh Cargo.lock: {e}"))?;
    if status.success() { Ok(()) } else { Err("offline Cargo.lock refresh failed".into()) }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const MANIFEST: &str = "# keep this comment\n[workspace.package]\nversion = \"0.1.5\" # version comment\nedition = \"2024\"\n";
    fn record(version: &str) -> String {
        format!("\n## [{version}] - 2026-11-09\n\n### Changes\n\n- Changed behaviour.\n\n### Validation\n\n- Test evidence.\n")
    }
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            static SEQUENCE: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!("stkcraft-version-{}-{}", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&root).unwrap();
            fs::create_dir_all(root.join("docs/en")).unwrap();
            fs::write(root.join("Cargo.toml"), MANIFEST).unwrap();
            fs::write(root.join("Cargo.lock"), "original lock").unwrap();
            for log in LOGS {
                fs::write(root.join(log), record("0.1.6")).unwrap();
            }
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.join(".git"));
            for name in ["Cargo.toml", "Cargo.lock", LOGS[0], LOGS[1]] {
                let _ = fs::remove_file(self.0.join(name));
            }
            for name in ["docs/en", "docs", ""] {
                let _ = fs::remove_dir(self.0.join(name));
            }
        }
    }

    #[test]
    fn increments_follow_internal_intermediate_and_major_rules() {
        let current = parse_version("0.1.5").unwrap();
        assert_eq!(bump(&current, "patch").unwrap().to_string(), "0.1.6");
        assert_eq!(bump(&current, "minor").unwrap().to_string(), "0.2.0");
        assert_eq!(bump(&current, "major").unwrap().to_string(), "1.0.0");
        assert!(bump(&Version::new(0, 0, u64::MAX), "patch").is_err());
        assert!(bump(&Version::new(0, u64::MAX, 0), "minor").is_err());
        assert!(bump(&Version::new(u64::MAX, 0, 0), "major").is_err());
        for invalid in ["01.2.3", "0.1", "0.1.6+sha", "0.1.6-beta.1", "0.1.6-rc.0", "0.1.6-rc.1.2"] {
            assert!(parse_version(invalid).is_err(), "{invalid}");
        }
        assert!(parse_version("0.2.0-rc.1").is_ok());
    }

    #[test]
    fn refuses_reuse_downgrade_missing_evidence_and_language_drift_before_writing() {
        let fixture = Fixture::new();
        for next in ["0.1.5", "0.1.4"] {
            assert!(update(&fixture.0, &parse_version(next).unwrap(), |_| Ok(())).is_err());
        }
        fs::write(fixture.0.join(LOGS[1]), record("0.1.7")).unwrap();
        assert!(update(&fixture.0, &parse_version("0.1.6").unwrap(), |_| Ok(())).is_err());
        fs::remove_file(fixture.0.join(LOGS[1])).unwrap();
        assert!(update(&fixture.0, &parse_version("0.1.6").unwrap(), |_| Ok(())).is_err());
        assert_eq!(read_text(&fixture.0.join("Cargo.toml")).unwrap(), MANIFEST);
        assert_eq!(read_text(&fixture.0.join("Cargo.lock")).unwrap(), "original lock");
    }

    #[test]
    fn rejects_empty_duplicate_out_of_order_and_malformed_changelog_records() {
        let valid = record("0.1.6");
        for invalid in [
            String::new(),
            format!("{valid}{valid}"),
            format!("{}{}", record("0.1.5"), valid),
            valid.replace("2026-11-09", "2026-02-30"),
            valid.replace("2026-11-09", "2026-11-9"),
            valid.replace("- Test evidence.", ""),
            valid.replace("Test evidence.", "TODO"),
        ] {
            assert!(history(&invalid).is_err());
        }
        let fixture = Fixture::new();
        fs::write(fixture.0.join(LOGS[0]), format!("{}{}", record("0.1.6"), record("0.1.5"))).unwrap();
        assert!(check_logs(&fixture.0, &parse_version("0.1.6").unwrap()).is_err());
    }

    #[test]
    fn failed_lock_refresh_restores_both_files() {
        let fixture = Fixture::new();
        let error = update(&fixture.0, &parse_version("0.1.6").unwrap(), |root| {
            fs::write(root.join("Cargo.lock"), "partially updated lock").unwrap();
            Err("synthetic refresh failure".into())
        })
        .unwrap_err();
        assert!(error.contains("restored"));
        assert_eq!(read_text(&fixture.0.join("Cargo.toml")).unwrap(), MANIFEST);
        assert_eq!(read_text(&fixture.0.join("Cargo.lock")).unwrap(), "original lock");
    }

    fn entries(versions: &[&str]) -> Vec<(Version, NaiveDate)> {
        versions.iter().map(|version| (parse_version(version).unwrap(), NaiveDate::from_ymd_opt(2026, 12, 18).unwrap())).collect()
    }

    #[test]
    fn remote_check_accepts_the_remote_version_or_its_next_step_with_full_history() {
        let remote = parse_version("0.1.112").unwrap();
        let remote_log = entries(&["0.1.112", "0.1.111"]);
        assert_eq!(compare_with_remote(&remote, &remote_log, &remote, &remote_log).unwrap(), "same version");
        for next in ["0.1.113", "0.2.0", "1.0.0", "0.2.0-rc.1"] {
            let local_log = entries(&[next, "0.1.112", "0.1.111"]);
            assert_eq!(compare_with_remote(&parse_version(next).unwrap(), &local_log, &remote, &remote_log).unwrap(), "next version", "{next}");
        }
        let candidate = parse_version("0.2.0-rc.1").unwrap();
        let candidate_log = entries(&["0.2.0-rc.1", "0.1.112"]);
        let final_log = entries(&["0.2.0", "0.2.0-rc.1", "0.1.112"]);
        assert!(compare_with_remote(&parse_version("0.2.0").unwrap(), &final_log, &candidate, &candidate_log).is_ok());
    }

    #[test]
    fn remote_check_refuses_behind_skipped_and_rewritten_history() {
        let remote = parse_version("0.1.112").unwrap();
        let remote_log = entries(&["0.1.112", "0.1.111"]);
        let behind = compare_with_remote(&parse_version("0.1.111").unwrap(), &entries(&["0.1.111"]), &remote, &remote_log).unwrap_err();
        assert!(behind.contains("behind"), "{behind}");
        let skipped =
            compare_with_remote(&parse_version("0.1.114").unwrap(), &entries(&["0.1.114", "0.1.112", "0.1.111"]), &remote, &remote_log).unwrap_err();
        assert!(skipped.contains("skips"), "{skipped}");
        let next = parse_version("0.1.113").unwrap();
        let missing = compare_with_remote(&next, &entries(&["0.1.113", "0.1.112"]), &remote, &remote_log).unwrap_err();
        assert!(missing.contains("0.1.111"), "{missing}");
        let mut redated = entries(&["0.1.113", "0.1.112", "0.1.111"]);
        redated[1].1 = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        assert!(compare_with_remote(&next, &redated, &remote, &remote_log).is_err());
        assert!(compare_with_remote(&remote, &remote_log, &remote, &entries(&["0.1.111"])).is_err());
    }

    #[test]
    fn remote_check_refuses_skipped_release_candidate_numbers() {
        let candidate = parse_version("0.2.0-rc.1").unwrap();
        let candidate_log = entries(&["0.2.0-rc.1", "0.1.112"]);
        let next = parse_version("0.2.0-rc.2").unwrap();
        assert_eq!(
            compare_with_remote(&next, &entries(&["0.2.0-rc.2", "0.2.0-rc.1", "0.1.112"]), &candidate, &candidate_log).unwrap(),
            "next release candidate or final"
        );
        let skipped = parse_version("0.2.0-rc.100").unwrap();
        let error = compare_with_remote(&skipped, &entries(&["0.2.0-rc.100", "0.2.0-rc.1", "0.1.112"]), &candidate, &candidate_log).unwrap_err();
        assert!(error.contains("skips"), "{error}");
        let remote = parse_version("0.1.112").unwrap();
        let remote_log = entries(&["0.1.112"]);
        let late_start = parse_version("0.2.0-rc.3").unwrap();
        assert!(compare_with_remote(&late_start, &entries(&["0.2.0-rc.3", "0.1.112"]), &remote, &remote_log).unwrap_err().contains("skips"));
        assert_eq!(rc_number(&candidate), Some(1));
        assert_eq!(rc_number(&remote), None);
    }

    #[test]
    fn remote_check_refuses_option_like_or_malformed_references_before_running_git() {
        for reference in ["", "--upload-pack=x", "-n", "main:Cargo.toml", "main..HEAD", "main ref", "main;ls"] {
            assert!(validate_reference(reference).is_err(), "{reference:?}");
        }
        for reference in ["origin/main", "main", "refs/remotes/origin/main", "68661bb", "origin/release-0.1"] {
            assert!(validate_reference(reference).is_ok(), "{reference}");
        }
        let fixture = Fixture::new();
        assert!(remote_check(&fixture.0, &["a".into(), "b".into()]).unwrap_err().starts_with("usage"));
        assert!(remote_check(&fixture.0, &["-n".into()]).unwrap_err().contains("invalid git reference"));
    }

    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<serde_json::Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: serde_json::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    impl Capture {
        fn verify(&self, names: &[&str]) {
            let logs = self.0.lock().unwrap();
            for name in names {
                let function = format!("xtask::versioning::{name}");
                for failed in [true, false] {
                    assert!(logs.iter().any(|row| row["function"] == function && row["error"] == failed), "{function}, failed={failed}");
                }
            }
            assert!(!serde_json::to_string(&*logs).unwrap().contains("private-marker"));
        }
    }

    #[test]
    fn assembly_reviews_need_all_four_sections_in_one_bilingual_version() {
        let identity = stkcraft_modules::assembly_identity();
        let rev = identity["planRevision"].as_str().unwrap();
        let date = identity["updated"].as_str().unwrap();
        let version = env!("CARGO_PKG_VERSION");
        let review = format!(
            "## [{version}] - 2026-12-21\n\n### Changes\n- {rev} · {date} · private-marker\n\n### Migration\n- {rev} · compatibility\n\n### Validation\n- {rev} · test\n\n### Limitations\n- {rev} · limits\n"
        );
        let trace = std::sync::Arc::new(Capture::default());
        let _scope = stkcraft_trace::install(trace.clone());
        let fixture = Fixture::new();
        assert!(check(&fixture.0).is_err());
        fs::write(fixture.0.join("Cargo.toml"), MANIFEST.replace("0.1.5", version)).unwrap();
        for log in LOGS {
            fs::write(fixture.0.join(log), &review).unwrap();
        }
        check(&fixture.0).unwrap();
        assert!(history("private-marker").is_err());
        let pins = plan_changelog([&review, &review.replace('\n', "\r\n")]).unwrap();
        assert_eq!(pins["version"], version);
        assert_eq!(pins["zh"]["sha256"].as_str().unwrap().len(), 64);
        assert_eq!(pins["zh"]["sha256"], pins["en"]["sha256"]);
        let translated = review.replace("limits", "范围");
        let translated_pins = plan_changelog([&review, &translated]).unwrap();
        assert_ne!(pins["en"]["sha256"], translated_pins["en"]["sha256"]);
        for invalid in [
            review.replace(date, "1999-12-31"),
            review.replace(" · limits", " ·  "),
            review.replace("### Migration", "### Other"),
            review.replace("### Validation", "### Changes"),
            review.replace(rev, "P99zz"),
            review.replace("### Changes", "### Changes\n- P99zz · newer"),
            format!("{review}- {rev} · duplicate"),
            review.replace("### Limitations", &format!("{}\n### Limitations", record("0.0.1"))),
        ] {
            for pair in [[&*review, &*invalid], [&*invalid, &*review], [&*invalid, &*invalid]] {
                assert!(plan_changelog(pair).is_err(), "{invalid}");
            }
        }
        let future = format!("{}\n{}", record(version), review.replace(version, "0.0.1"));
        assert_eq!(plan_changelog([&future, &future]).unwrap()["version"], "0.0.1");
        trace.verify(&["check", "plan_changelog", "versioned_text", "history"]);
    }

    #[test]
    fn remote_check_preserves_both_histories_and_permits_only_one_new_record() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .args(args)
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .current_dir(root)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        let old = record("0.1.5");
        let english = old.replace("Test evidence.", "English evidence.");
        fs::write(root.join(LOGS[0]), &old).unwrap();
        fs::write(root.join(LOGS[1]), &english).unwrap();
        git(&["init", "--quiet"]);
        git(&["add", "--", "Cargo.toml", LOGS[0], LOGS[1]]);
        let trace = std::sync::Arc::new(Capture::default());
        let _scope = stkcraft_trace::install(trace.clone());
        let reference = [git(&["write-tree"])];
        assert!(git_show(root, &reference[0], "missing").is_err());
        remote_check(root, &reference).unwrap();
        fs::write(root.join("Cargo.toml"), MANIFEST.replace("0.1.5", "0.1.6")).unwrap();
        let next = record("0.1.6");
        for (name, original) in LOGS.into_iter().zip([&old, &english]) {
            fs::write(root.join(name), format!("{next}{original}").replace('\n', "\r\n")).unwrap();
        }
        remote_check(root, &reference).unwrap();
        for name in [LOGS[1], LOGS[0]] {
            let path = root.join(name);
            let full = read_text(&path).unwrap();
            for bad in
                [full.replace("evidence.", "private-marker."), full.replace("0.1.6", "0.1.7"), format!("{full}{}", record("0.1.2")), next.clone()]
            {
                fs::write(&path, bad).unwrap();
                assert!(remote_check(root, &reference).is_err(), "accepted altered {name}");
            }
            fs::remove_file(&path).unwrap();
            assert!(remote_check(root, &reference).is_err());
            fs::write(path, full).unwrap();
        }
        trace.verify(&["git_show", "compare_with_remote", "remote_check"]);
    }

    #[test]
    fn successful_update_preserves_unrelated_manifest_content() {
        let fixture = Fixture::new();
        update(&fixture.0, &parse_version("0.1.6").unwrap(), |root| fs::write(root.join("Cargo.lock"), "new lock").map_err(|e| e.to_string()))
            .unwrap();
        let text = read_text(&fixture.0.join("Cargo.toml")).unwrap();
        assert_eq!(manifest_version(&text).unwrap().to_string(), "0.1.6");
        assert!(text.contains("# keep this comment") && text.contains("# version comment") && text.contains("edition = \"2024\""));
        assert_eq!(read_text(&fixture.0.join("Cargo.lock")).unwrap(), "new lock");
    }
}
