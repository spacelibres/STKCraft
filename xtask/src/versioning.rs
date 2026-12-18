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
    let version = manifest_version(&read_text(&root.join("Cargo.toml"))?)?;
    check_logs(root, &version)?;
    println!("changelog: ok (bilingual history matches workspace version {version})");
    Ok(())
}

/// Compare the working tree's version line with a fetched git reference (default `origin/main`):
/// the local version must equal the reference's or be exactly its next version, and the local
/// changelog must keep every record the reference has. Owner-run before commit and merge; it
/// reads git objects only and is deliberately not part of `xtask ci` (CI stays shared).
pub fn remote_check(root: &Path, args: &[String]) -> Result<()> {
    let reference = match args {
        [] => DEFAULT_REMOTE_REF,
        [reference] => reference.as_str(),
        _ => return Err(REMOTE_CHECK_USAGE.into()),
    };
    validate_reference(reference)?;
    let remote_version = manifest_version(&git_show(root, reference, "Cargo.toml")?).map_err(|e| format!("{reference}: {e}"))?;
    let remote_log = history(&git_show(root, reference, LOGS[0])?.replace("\r\n", "\n")).map_err(|e| format!("{reference}:{}: {e}", LOGS[0]))?;
    let local_version = manifest_version(&read_text(&root.join("Cargo.toml"))?)?;
    let local_log = history(&read_text(&root.join(LOGS[0]))?.replace("\r\n", "\n")).map_err(|e| format!("{}: {e}", LOGS[0]))?;
    let relation = compare_with_remote(&local_version, &local_log, &remote_version, &remote_log)?;
    println!("version remote-check: ok (local {local_version}, {reference} {remote_version}: {relation})");
    Ok(())
}

/// A reference is passed to `git show <ref>:<path>`; refuse anything that could be read as an
/// option or change which object is addressed.
fn validate_reference(reference: &str) -> Result<()> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-');
    if reference.is_empty() || reference.len() > 200 || reference.starts_with('-') || reference.contains("..") || !reference.chars().all(allowed) {
        return Err(format!("invalid git reference for remote-check; {REMOTE_CHECK_USAGE}"));
    }
    Ok(())
}

fn git_show(root: &Path, reference: &str, path: &str) -> Result<String> {
    let output = Command::new("git")
        .args(["show", &format!("{reference}:{path}")])
        .current_dir(root)
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !output.status.success() {
        return Err(format!("git show {reference}:{path} failed; run git fetch origin first"));
    }
    if output.stdout.len() as u64 > MAX_TEXT {
        return Err(format!("{reference}:{path} exceeds the 8 MiB text limit"));
    }
    String::from_utf8(output.stdout).map_err(|_| format!("{reference}:{path} is not UTF-8"))
}

/// The local line is the remote line or exactly one step ahead of it, and keeps its history.
fn compare_with_remote(
    local: &Version,
    local_log: &[(Version, NaiveDate)],
    remote: &Version,
    remote_log: &[(Version, NaiveDate)],
) -> Result<&'static str> {
    if remote_log.first().map(|(version, _)| version) != Some(remote) {
        return Err(format!("remote changelog does not start with its manifest version {remote}"));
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
    if let Some((missing, date)) = remote_log.iter().find(|entry| !local_log.contains(entry)) {
        return Err(format!("local changelog lacks the remote record {missing} ({date}); rebase on the remote first"));
    }
    Ok(relation)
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

fn history(text: &str) -> Result<Vec<(Version, NaiveDate)>> {
    let mut entries = Vec::new();
    for section in text.split("\n## ").skip(1) {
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
    if entries.is_empty() {
        return Err("changelog has no version records".into());
    }
    Ok(entries)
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
