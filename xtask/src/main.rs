#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use stkcraft_ai::Message;

mod architecture;
mod local_build;
use local_build::{Job, managed};
mod module_assembly;
mod proofs;
mod versioning;

type Result<T> = std::result::Result<T, String>;

const CRATE_LEVELS: &[(&str, u32)] = &[
    ("crates/math", 0),
    ("crates/trace", 0),
    ("crates/modules", 0),
    ("crates/time", 0),
    ("crates/frames", 0),
    ("crates/ephem", 0),
    ("crates/astro", 0),
    ("crates/mathlib", 0),
    ("crates/scenario", 1),
    ("crates/access", 1),
    ("crates/render", 2),
    ("crates/report", 2),
    ("crates/knowledge", 2),
    ("crates/formats", 3),
    ("crates/standards", 3),
    ("crates/ai-api", 3),
    ("crates/compute-api", 3),
    ("crates/engine", 3),
    ("crates/ai", 4),
    ("crates/automation", 4),
    ("crates/mcp", 4),
    ("crates/compute-https", 4),
    ("crates/compute-web", 4),
    ("crates/ui-egui", 5),
    ("apps/stkcraft", 6),
    ("apps/stkcraft-cli", 6),
    ("apps/stkcraft-server", 6),
    ("apps/stkcraft-web", 6),
    ("xtask", 6),
];

fn main() {
    if let Err(err) = run() {
        eprintln!("xtask: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let command = std::env::args().nth(1).unwrap_or_else(|| "help".to_string());
    let args: Vec<String> = std::env::args().skip(2).collect();
    dispatch(&command, &args)
}

fn dispatch(command: &str, args: &[String]) -> Result<()> {
    let result = (|| {
        if ["ci", "fmt", "clippy", "test", "layers", "assets", "docs", "wasm"].contains(&command) && !args.is_empty() {
            return Err(format!("{command} does not accept arguments"));
        }
        match command {
            "build" => local_build::build(&repo_root(), args),
            "ci" => managed(&repo_root(), Job::Checks, |dir| {
                fmt_check()?;
                check_cargo(dir, CLIPPY)?;
                check_cargo(dir, TEST)?;
                mathlib(dir, &["--check".to_string()])?;
                knowledge(dir, &["--check".into()])?;
                check_cargo(dir, WASM)?;
                docs()?;
                layers()?;
                assets()?;
                versioning::check(&repo_root())?;
                println!("xtask ci: ok");
                Ok(())
            }),
            "fmt" => fmt(),
            "clippy" => managed(&repo_root(), Job::Checks, |dir| check_cargo(dir, CLIPPY)),
            "test" => managed(&repo_root(), Job::Checks, |dir| check_cargo(dir, TEST)),
            "layers" => layers(),
            "assembly" => {
                let root = match args {
                    [] => None,
                    [flag, dir] if flag == "--verify" && !dir.is_empty() => Some(Path::new(dir)),
                    _ => return Err("usage: cargo xtask assembly [--verify <directory>]".into()),
                };
                module_assembly::write_plan(module_assembly::PLAN, module_assembly::MIRROR, root, std::io::stdout().lock()).map_err(|e| e.to_string())
            }
            "assets" => assets(),
            "version" => versioning::run(&repo_root(), args),
            "changelog" => {
                if !args.is_empty() && args != ["--check"] {
                    return Err("usage: cargo xtask changelog [--check]".into());
                }
                versioning::check(&repo_root())
            }
            "knowledge" => managed(&repo_root(), Job::Checks, |dir| knowledge(dir, args)),
            "i18n" => i18n(args),
            "mathlib" => managed(&repo_root(), Job::Checks, |dir| mathlib(dir, args)),
            "docs" => docs(),
            "lean" => proofs::run(args),
            "wasm" => managed(&repo_root(), Job::Checks, |dir| check_cargo(dir, WASM)),
            "skills" => {
                if !args.is_empty() && args != ["--check"] {
                    return Err("usage: cargo xtask skills [--check]".into());
                }
                managed(&repo_root(), Job::Checks, |dir| knowledge(dir, &["--check".into()]))
            }
            "parity" => Err("parity oracle measurements are not available; native test success is not STK parity".into()),
            "help" | "--help" | "-h" => {
                println!(
                    "xtask build [--wasm]|ci|fmt|clippy|test|layers|assembly [--verify <directory>]|assets|docs|wasm|skills [--check]|version [bump patch|minor|major|set X.Y.Z[-rc.N]|remote-check [<ref>]]|changelog [--check]|mathlib [--check|--write-docs|--strict|--check-bundle <file> <sha256>]|lean [--provider <reviewed-root>] [--write-evidence | --export-bundle <new.json> | --kepler <e> <mean_rad> <digits> ... | --timeline <file> <sha256> ... | --partition <file> <sha256> ... | --groups <at-least|at-most> <ns> <file> <sha256> ...]|i18n [de es fr ja ko ru ...]"
                );
                Ok(())
            }
            _ => Err(format!("unknown or unavailable xtask command: {command}; use help")),
        }
    })();
    stkcraft_trace::function_result(
        "xtask::dispatch",
        || serde_json::json!({"input":{"is_lean":command=="lean","is_mathlib":command=="mathlib","is_assembly":command=="assembly","argc":args.len()},"output":{"ok":result.is_ok()},"error":result.is_err()}),
    );
    result
}

fn cargo(args: &[&str]) -> Result<()> {
    let status = Command::new("cargo").args(args).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("cargo {} failed", args.join(" "))) }
}

fn fmt() -> Result<()> {
    cargo(&["fmt", "--all"])
}
fn fmt_check() -> Result<()> {
    cargo(&["fmt", "--all", "--check"])
}
fn check_cargo(dir: &Path, args: &[&str]) -> Result<()> {
    let result = Command::new("cargo")
        .current_dir(repo_root())
        .args(args)
        .env("CARGO_TARGET_DIR", dir)
        .env("CARGO_BUILD_BUILD_DIR", dir)
        .env("CARGO_INCREMENTAL", "0")
        .status()
        .map_err(|_| "cannot launch Cargo".to_string())
        .and_then(|s| if s.success() { Ok(()) } else { Err("Cargo verification failed".into()) });
    stkcraft_trace::function_result("xtask::check_cargo", || {
        serde_json::json!({
            "input":{"argc":args.len(),"tests":args.first()==Some(&"test"),"clippy":args.first()==Some(&"clippy")},
            "output":{"ok":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

const CLIPPY: &[&str] = &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"];
const TEST: &[&str] = &["test", "--workspace"];
const WASM: &[&str] = &["check", "-p", "stkcraft-render", "-p", "stkcraft-ui-egui", "-p", "stkcraft-web", "--target", "wasm32-unknown-unknown"];

fn docs() -> Result<()> {
    let root = repo_root();
    let mut checked = 0usize;
    let mut missing = Vec::new();
    let root_pairs = [
        ("README.md", "docs/en/README.md"),
        ("ROADMAP.md", "docs/en/ROADMAP.md"),
        ("AGENTS.md", "docs/en/AGENTS.md"),
        ("SECURITY.md", "docs/en/SECURITY.md"),
        ("CHANGELOG.md", "docs/en/CHANGELOG.md"),
    ];
    for (source, english) in root_pairs {
        if root.join(source).is_file() {
            checked += 1;
            if !root.join(english).is_file() {
                missing.push(format!("{english} (for {source})"));
            }
        }
    }
    let docs_dir = root.join("docs");
    if let Ok(entries) = fs::read_dir(&docs_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let english = if name == "roadmap.md" { root.join("docs/en/docs-roadmap.md") } else { root.join("docs/en").join(name) };
            checked += 1;
            if !english.is_file() {
                missing.push(format!("docs/en/{name} (for docs/{name})"));
            }
        }
    }
    let adr = root.join("docs/adr");
    if let Ok(entries) = fs::read_dir(&adr) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            checked += 1;
            if !root.join("docs/en/adr").join(name).is_file() {
                missing.push(format!("docs/en/adr/{name} (for docs/adr/{name})"));
            }
        }
    }
    if !missing.is_empty() {
        return Err(format!("docs: missing English counterparts:\n  {}", missing.join("\n  ")));
    }
    println!("docs: ok ({checked} documents have English counterparts)");
    Ok(())
}

fn knowledge(dir: &Path, args: &[String]) -> Result<()> {
    let result = (|| {
        let action = if args.iter().any(|arg| arg == "--write") {
            "--write"
        } else if args.iter().any(|arg| arg == "--check") || args.is_empty() {
            "--check"
        } else {
            return Err("knowledge: use --write or --check".into());
        };
        check_cargo(dir, &["run", "-q", "-p", "stkcraft-cli", "--", "knowledge", action])
    })();
    stkcraft_trace::function_result("xtask::knowledge", || {
        serde_json::json!({
            "input":{"argc":args.len(),"write":args.iter().any(|a|a=="--write")},"output":{"ok":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new(".")).to_path_buf()
}

fn layers() -> Result<()> {
    architecture::check(&repo_root())
}

fn assets() -> Result<()> {
    let root = repo_root();
    for name in ["LICENSE-APACHE", "LICENSE-MIT", "NOTICE"] {
        if !root.join(name).exists() {
            return Err(format!("missing {name}"));
        }
    }
    let mut stack = vec![root.join("crates"), root.join("apps")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().map(|n| n != "target") == Some(true) {
                    stack.push(path);
                }
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
            if matches!(ext.as_str(), "ttf" | "otf" | "woff" | "woff2") {
                return Err(format!("font file must live in craft-fonts: {}", path.display()));
            }
        }
    }
    println!("assets: ok");
    Ok(())
}

fn mathlib(dir: &Path, args: &[String]) -> Result<()> {
    let result = (|| {
        let (mode, supplied) = match args {
            [] => ("--check", None),
            [mode] if matches!(mode.as_str(), "--check" | "--write-docs" | "--strict") => (mode.as_str(), None),
            [flag, file, pin] if flag == "--check-bundle" => ("--check", Some((Path::new(file), pin.as_str()))),
            _ => return Err("usage: cargo xtask mathlib [--check|--write-docs|--strict|--check-bundle <file> <sha256>]".to_string()),
        };
        let (count, pending) = proofs::check(mode == "--strict", supplied)?;
        println!(
            "mathlib: {count} scoped records and fixed-width interval model match source (offline drift check only), {pending} algorithms unproved"
        );
        check_cargo(dir, &["run", "--quiet", "-p", "stkcraft-mathlib", "--bin", "mathlib-gate", "--", mode])
    })();
    stkcraft_trace::function_result(
        "xtask::mathlib",
        || serde_json::json!({"input":{"strict":args==["--strict"],"bundle":args.first().is_some_and(|f| f=="--check-bundle")},"output":{"ok":result.is_ok()},"error":result.is_err()}),
    );
    result
}

/// Fill missing rows in the UI language catalogs using DeepSeek. English strings in en.tsv are the
/// lookup keys; every other catalog is a display-time TSV. No runtime translation happens here.
fn i18n(args: &[String]) -> Result<()> {
    use std::time::Duration;
    use stkcraft_ai::{AiConfig, HttpProvider, Provider};

    const LANGS: &[(&str, &str)] = &[("de", "German"), ("es", "Spanish"), ("fr", "French"), ("ja", "Japanese"), ("ko", "Korean"), ("ru", "Russian")];
    let root = repo_root();
    let dir = root.join("assets/i18n");
    let en_path = dir.join("en.tsv");
    let en_text = fs::read_to_string(&en_path).map_err(|e| format!("{}: {e}", en_path.display()))?;
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in en_text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        let Some([context, source, _translation]) = columns.get(..3) else { continue };
        if context.is_empty() && !source.is_empty() && seen.insert((*source).to_string()) {
            entries.push(((*context).to_string(), (*source).to_string()));
        }
    }
    if entries.is_empty() {
        return Err(format!("{} has no entries", en_path.display()));
    }
    let targets: Vec<(&str, &str)> =
        if args.is_empty() { LANGS.to_vec() } else { LANGS.iter().copied().filter(|(code, _)| args.iter().any(|arg| arg == code)).collect() };
    if targets.is_empty() {
        return Err(format!("no known language catalog in {:?}", args));
    }
    let api_key = std::env::var("DEEPSEEK_API_KEY").ok().filter(|key| !key.trim().is_empty());
    for (code, name) in targets {
        let path = dir.join(format!("{code}.tsv"));
        let mut existing = read_catalog(&path);
        let missing: Vec<String> = entries
            .iter()
            .filter(|(_, source)| existing.get(source).is_none_or(|value| value.trim().is_empty()))
            .map(|(_, source)| source.clone())
            .collect();
        if missing.is_empty() {
            println!("i18n: {code} is complete");
            continue;
        }
        let Some(key) = api_key.as_deref() else {
            return Err(format!(
                "DEEPSEEK_API_KEY is missing; cannot translate {} missing string(s) for {code}. Set it and rerun cargo xtask i18n.",
                missing.len()
            ));
        };
        let mut translated = 0usize;
        for chunk in missing.chunks(32) {
            let messages = translation_messages(name, code, chunk);
            let config = AiConfig { enabled: true, ..AiConfig::default() };
            let provider = HttpProvider::new(&config, key.to_string(), Duration::from_secs(90))
                .map_err(|error| format!("DeepSeek provider for {code}: {error}"))?;
            let reply = provider.chat(std::slice::from_ref(&messages)).map_err(|error| format!("DeepSeek request for {code}: {error}"))?;
            for (source, translation) in chunk.iter().zip(parse_translations(&reply, chunk.len())) {
                if let Some(translation) = translation {
                    existing.insert(source.clone(), translation);
                    translated += 1;
                }
            }
        }
        let mut written = 0usize;
        let mut out = format!(
            "# STKCraft {name} interface catalog — UTF-8, tab-separated.\n# Columns: context<TAB>English source<TAB>{name} translation. Missing rows fall back to English.\n# Generated/updated by cargo xtask i18n; review translations before release.\n"
        );
        for (_, source) in &entries {
            if let Some(value) = existing.get(source) {
                if !value.trim().is_empty() {
                    out.push_str(&format!("\t{source}\t{value}\n"));
                    written += 1;
                }
            }
        }
        fs::write(&path, out).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("i18n: {code} {written} translated rows; {translated} new responses");
    }
    Ok(())
}

fn read_catalog(path: &std::path::Path) -> std::collections::HashMap<String, String> {
    let mut entries = std::collections::HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return entries;
    };
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        if let [context, source, value] = columns.as_slice() {
            if context.is_empty() && !source.is_empty() && !value.is_empty() {
                entries.insert((*source).to_string(), (*value).to_string());
            }
        }
    }
    entries
}

fn translation_messages(language: &str, code: &str, sources: &[String]) -> Message {
    let mut prompt = format!(
        "Translate these STKCraft desktop user-interface strings into {language} ({code}).\n         Keep placeholders such as {{n}}, product names (STKCraft, SPICE, CCSDS, STK, TLE, HPOP) and command IDs unchanged.\n         Return exactly one line per input in the form <index>\\t<translation>, with no commentary.\n"
    );
    for (index, source) in sources.iter().enumerate() {
        prompt.push_str(&format!("{}\t{source}\n", index + 1));
    }
    Message { role: "user".to_string(), content: prompt }
}

/// Parse numbered model output into one translation slot per input index.
fn parse_translations(reply: &str, expected: usize) -> Vec<Option<String>> {
    let mut translations = vec![None; expected];
    for line in reply.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (index, translation) = match line.split_once('\t') {
            Some(parts) => parts,
            None => {
                let Some((head, tail)) = line.split_once(char::is_whitespace) else { continue };
                (head, tail)
            }
        };
        if let Ok(index) = index.trim().trim_matches('.').parse::<usize>() {
            if index >= 1 && index <= expected {
                let slot = &mut translations[index - 1];
                if slot.is_none() && !translation.trim().is_empty() {
                    *slot = Some(translation.trim().to_string());
                }
            }
        }
    }
    translations
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    #[test]
    fn missing_gates_and_unknown_commands_must_not_report_success() {
        assert!(dispatch("assembly", &["--verify".into()]).is_err());
        assert!(dispatch("assembly", &["--verify".into(), String::new()]).is_err());
        assert!(dispatch("assembly", &["--unknown".into(), ".".into()]).is_err());
        assert!(dispatch("progress", &[]).is_err());
        assert!(dispatch("release-notes", &[]).is_err());
        assert!(dispatch("not-a-command", &[]).is_err());
    }

    #[test]
    fn layer_registry_points_to_existing_workspace_manifests() {
        for (dir, _) in CRATE_LEVELS {
            assert!(repo_root().join(dir).join("Cargo.toml").is_file(), "unexamined crate path: {dir}");
        }
    }

    #[test]
    fn checked_cargo_and_knowledge_fail_closed() {
        let root = repo_root();
        assert!(check_cargo(&root, &["--version"]).is_ok());
        assert!(check_cargo(&root, &["--invalid-stkcraft-option"]).is_err());
        assert!(knowledge(&root, &["--unknown".to_string()]).is_err());
    }

    // Exercise the actual dispatcher without an integration-test binary target:
    // Cargo would relink the running xtask.exe on Windows during workspace tests.
    #[test]
    fn invalid_version_set_is_rejected_instead_of_silently_printing_the_version() {
        assert!(dispatch("version", &["set".into(), "not-a-version".into()]).is_err());
    }

    #[test]
    fn invalid_bump_level_is_rejected() {
        assert!(dispatch("version", &["bump".into(), "unexpected".into()]).is_err());
    }

    #[test]
    fn changelog_check_rejects_unknown_options() {
        assert!(dispatch("changelog", &["--invalid".into()]).is_err());
    }
}

#[cfg(test)]
mod readme_gallery;

#[cfg(test)]
mod i18n_tests {
    use super::*;

    #[test]
    fn numbered_reply_parses_into_translation_slots() {
        let slots = parse_translations("1\tHallo\n2. Tschüss\nnot a row\n3\t", 3);
        assert_eq!(slots[0].as_deref(), Some("Hallo"));
        assert_eq!(slots[1].as_deref(), Some("Tschüss"));
        assert!(slots[2].is_none());
    }

    #[test]
    fn english_catalog_is_present_and_deduplicated() {
        let path = repo_root().join("assets/i18n/en.tsv");
        let catalog = read_catalog(&path);
        assert!(catalog.len() > 100);
        assert!(catalog.contains_key("Play"));
        assert_eq!(catalog.get("Cancel").map(String::as_str), Some("Cancel"));
    }
}
