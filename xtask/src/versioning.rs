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

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::run", || stkcraft_trace::json!({"root":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let original = read_text(&root.join("Cargo.toml"))?;
        let current = manifest_version(&original)?;
        if args.is_empty() {
            println!("{current}");
            return Ok(());
        }
        let next = match args {
            [action, level] if action == "bump" => bump(&current, level)?,
            [action, version] if action == "set" => parse_version(version)?,
            _ => return Err("usage: cargo xtask version [bump patch|minor|major|set X.Y.Z[-rc.N]]".into()),
        };
        update(root, &next, refresh_lock)?;
        println!("{current} -> {next} (internal version; no tag or release created)");
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

pub fn check(root: &Path) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::check", || stkcraft_trace::json!({"root":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let version = manifest_version(&read_text(&root.join("Cargo.toml"))?)?;
        check_logs(root, &version)?;
        println!("changelog: ok (bilingual history matches workspace version {version})");
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn read_text(path: &Path) -> Result<String> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::read_text", || stkcraft_trace::json!({"path":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn parse_version(text: &str) -> Result<Version> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::parse_version", || stkcraft_trace::json!({"text":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn manifest_version(text: &str) -> Result<Version> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::manifest_version", || stkcraft_trace::json!({"text":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let doc = text.parse::<DocumentMut>().map_err(|e| format!("invalid workspace manifest: {e}"))?;
        let text = doc
            .get("workspace")
            .and_then(|item| item.get("package"))
            .and_then(|item| item.get("version"))
            .and_then(toml_edit::Item::as_str)
            .ok_or("workspace.package.version is missing or not a string")?;
        parse_version(text)
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn bump(current: &Version, level: &str) -> Result<Version> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::bump", || stkcraft_trace::json!({"level":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn history(text: &str) -> Result<Vec<(Version, NaiveDate)>> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::history", || stkcraft_trace::json!({"text":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn check_logs(root: &Path, version: &Version) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::check_logs", || stkcraft_trace::json!({"root":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn update(root: &Path, next: &Version, refresh: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::update", || stkcraft_trace::json!({"root":"redacted", "refresh":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn refresh_lock(root: &Path) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::versioning::refresh_lock", || stkcraft_trace::json!({"root":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let status = Command::new("cargo")
            .args(["metadata", "--offline", "--no-deps", "--format-version", "1"])
            .current_dir(root)
            .stdout(Stdio::null())
            .status()
            .map_err(|e| format!("cannot refresh Cargo.lock: {e}"))?;
        if status.success() { Ok(()) } else { Err("offline Cargo.lock refresh failed".into()) }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const MANIFEST: &str = "# keep this comment\n[workspace.package]\nversion = \"0.1.5\" # version comment\nedition = \"2024\"\n";
    fn record(version: &str) -> String {
        let __trace = stkcraft_trace::begin("xtask::src::versioning::record", || stkcraft_trace::json!({"version":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result =
            (move || format!("\n## [{version}] - 2026-11-09\n\n### Changes\n\n- Changed behaviour.\n\n### Validation\n\n- Test evidence.\n"))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let __trace = stkcraft_trace::begin("xtask::src::versioning::Fixture::new", || stkcraft_trace::json!({}));
            #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
            let __result = (move || {
                static SEQUENCE: AtomicU64 = AtomicU64::new(0);
                let root = std::env::temp_dir().join(format!("stkcraft-version-{}-{}", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)));
                fs::create_dir_all(root.join("docs/en")).unwrap();
                fs::write(root.join("Cargo.toml"), MANIFEST).unwrap();
                fs::write(root.join("Cargo.lock"), "original lock").unwrap();
                for log in LOGS {
                    fs::write(root.join(log), record("0.1.6")).unwrap();
                }
                Self(root)
            })();
            stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
            __result
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let __trace = stkcraft_trace::begin("xtask::src::versioning::Fixture::drop", || stkcraft_trace::json!({}));
            #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
            let __result = (move || {
                for name in ["Cargo.toml", "Cargo.lock", LOGS[0], LOGS[1]] {
                    let _ = fs::remove_file(self.0.join(name));
                }
                for name in ["docs/en", "docs", ""] {
                    let _ = fs::remove_dir(self.0.join(name));
                }
            })();
            stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
            __result
        }
    }

    #[test]
    fn increments_follow_internal_intermediate_and_major_rules() {
        let __trace =
            stkcraft_trace::begin("xtask::src::versioning::increments_follow_internal_intermediate_and_major_rules", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn refuses_reuse_downgrade_missing_evidence_and_language_drift_before_writing() {
        let __trace =
            stkcraft_trace::begin("xtask::src::versioning::refuses_reuse_downgrade_missing_evidence_and_language_drift_before_writing", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_empty_duplicate_out_of_order_and_malformed_changelog_records() {
        let __trace = stkcraft_trace::begin("xtask::src::versioning::rejects_empty_duplicate_out_of_order_and_malformed_changelog_records", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn failed_lock_refresh_restores_both_files() {
        let __trace = stkcraft_trace::begin("xtask::src::versioning::failed_lock_refresh_restores_both_files", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let fixture = Fixture::new();
            let error = update(&fixture.0, &parse_version("0.1.6").unwrap(), |root| {
                fs::write(root.join("Cargo.lock"), "partially updated lock").unwrap();
                Err("synthetic refresh failure".into())
            })
            .unwrap_err();
            assert!(error.contains("restored"));
            assert_eq!(read_text(&fixture.0.join("Cargo.toml")).unwrap(), MANIFEST);
            assert_eq!(read_text(&fixture.0.join("Cargo.lock")).unwrap(), "original lock");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn successful_update_preserves_unrelated_manifest_content() {
        let __trace =
            stkcraft_trace::begin("xtask::src::versioning::successful_update_preserves_unrelated_manifest_content", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let fixture = Fixture::new();
            update(&fixture.0, &parse_version("0.1.6").unwrap(), |root| fs::write(root.join("Cargo.lock"), "new lock").map_err(|e| e.to_string()))
                .unwrap();
            let text = read_text(&fixture.0.join("Cargo.toml")).unwrap();
            assert_eq!(manifest_version(&text).unwrap().to_string(), "0.1.6");
            assert!(text.contains("# keep this comment") && text.contains("# version comment") && text.contains("edition = \"2024\""));
            assert_eq!(read_text(&fixture.0.join("Cargo.lock")).unwrap(), "new lock");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
