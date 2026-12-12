#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use stkcraft_ai::Message;

mod architecture;
mod versioning;

type Result<T> = std::result::Result<T, String>;

const CRATE_LEVELS: &[(&str, u32)] = &[
    ("crates/trace", 0),
    ("crates/math", 0),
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
    ("crates/engine", 3),
    ("crates/ai", 4),
    ("crates/automation", 4),
    ("crates/ui-egui", 5),
    ("apps/stkcraft", 6),
    ("apps/stkcraft-cli", 6),
    ("xtask", 6),
];

fn main() {
    let __trace = stkcraft_trace::begin("xtask::src::main::main", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        if let Err(err) = run() {
            eprintln!("xtask: {err}");
            std::process::exit(1);
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn run() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::run", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let command = std::env::args().nth(1).unwrap_or_else(|| "help".to_string());
        let args: Vec<String> = std::env::args().skip(2).collect();
        dispatch(&command, &args)
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn dispatch(command: &str, args: &[String]) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::dispatch", || stkcraft_trace::json!({"command":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        if ["ci", "fmt", "clippy", "test", "layers", "assets", "docs", "lean", "wasm"].contains(&command) && !args.is_empty() {
            return Err(format!("{command} does not accept arguments"));
        }
        match command {
            "ci" => {
                fmt_check()?;
                clippy()?;
                test()?;
                mathlib(&["--check".to_string()])?;
                knowledge(&["--check".into()])?;
                wasm()?;
                docs()?;
                layers()?;
                assets()?;
                versioning::check(&repo_root())?;
                println!("xtask ci: ok");
                Ok(())
            }
            "fmt" => fmt(),
            "clippy" => clippy(),
            "test" => test(),
            "layers" => layers(),
            "assets" => assets(),
            "version" => versioning::run(&repo_root(), args),
            "changelog" => {
                if !args.is_empty() && args != ["--check"] {
                    return Err("usage: cargo xtask changelog [--check]".into());
                }
                versioning::check(&repo_root())
            }
            "knowledge" => knowledge(args),
            "i18n" => i18n(args),
            "mathlib" => mathlib(args),
            "docs" => docs(),
            "lean" => lean(),
            "wasm" => wasm(),
            "skills" => {
                if !args.is_empty() && args != ["--check"] {
                    return Err("usage: cargo xtask skills [--check]".into());
                }
                knowledge(&["--check".into()])
            }
            "parity" => Err("parity oracle measurements are not available; native test success is not STK parity".into()),
            "help" | "--help" | "-h" => {
                println!(
                    "xtask ci|fmt|clippy|test|layers|assets|docs|wasm|skills [--check]|version [bump patch|minor|major|set X.Y.Z[-rc.N]]|changelog [--check]|mathlib [--check|--write-docs]|i18n [de es fr ja ko ru ...]"
                );
                Ok(())
            }
            _ => Err(format!("unknown or unavailable xtask command: {command}; use help")),
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn cargo(args: &[&str]) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::cargo", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let status = Command::new("cargo").args(args).status().map_err(|e| e.to_string())?;
        if status.success() { Ok(()) } else { Err(format!("cargo {} failed", args.join(" "))) }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn fmt() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::fmt", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || cargo(&["fmt", "--all"]))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}
fn fmt_check() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::fmt_check", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || cargo(&["fmt", "--all", "--check"]))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}
fn clippy() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::clippy", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || cargo(&["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}
fn test() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::test", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || cargo(&["test", "--workspace"]))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn wasm() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::wasm", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || cargo(&["check", "-p", "stkcraft-render", "-p", "stkcraft-ui-egui", "--target", "wasm32-unknown-unknown"]))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn lean() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::lean", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let root = repo_root();
        let local = root.join("dist/lean-4.7.0/lean-4.7.0-windows/bin");
        let lake = if Command::new("lake").arg("--version").output().is_ok() {
            PathBuf::from("lake")
        } else if local.join("lake.exe").is_file() {
            local.join("lake.exe")
        } else {
            return Err("Lean toolchain not installed: install elan and leanprover/lean4:v4.7.0, or place it in dist/lean-4.7.0/lean-4.7.0-windows"
                .to_string());
        };
        let mut path = local.to_string_lossy().to_string();
        if let Ok(existing) = std::env::var("PATH") {
            path = format!("{path};{existing}");
        }
        let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        let status = Command::new(lake)
            .arg("build")
            .current_dir(root.join("formal"))
            .env("PATH", &path)
            .env(home, root.join("dist/home"))
            .env("XDG_CACHE_HOME", root.join("dist/home/.cache"))
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            println!("lean: ok (mathlib4 formal layer built)");
            Ok(())
        } else {
            Err("lake build failed".to_string())
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn docs() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::docs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn knowledge(args: &[String]) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::knowledge", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let action = if args.iter().any(|arg| arg == "--write") {
            "--write"
        } else if args.iter().any(|arg| arg == "--check") || args.is_empty() {
            "--check"
        } else {
            return Err(format!("knowledge: unknown arguments {:?}; use --write or --check", args));
        };
        let status = Command::new("cargo")
            .args(["run", "-q", "-p", "stkcraft-cli", "--", "knowledge", action])
            .current_dir(repo_root())
            .status()
            .map_err(|error| format!("cannot run stkcraft-cli: {error}"))?;
        if status.success() { Ok(()) } else { Err(format!("knowledge {action} failed")) }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn repo_root() -> PathBuf {
    let __trace = stkcraft_trace::begin("xtask::src::main::repo_root", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new(".")).to_path_buf())();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn layers() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::layers", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || architecture::check(&repo_root()))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn assets() -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::assets", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn mathlib(args: &[String]) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::mathlib", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mode = args.first().map(String::as_str).unwrap_or("--check");
        if args.len() > 1 || !matches!(mode, "--check" | "--write-docs") {
            return Err("usage: cargo xtask mathlib [--check|--write-docs]".to_string());
        }
        let status = Command::new("cargo")
            .args(["run", "--quiet", "-p", "stkcraft-mathlib", "--bin", "mathlib-gate", "--", mode])
            .status()
            .map_err(|error| format!("cannot run mathlib gate: {error}"))?;
        if status.success() { Ok(()) } else { Err("mathlib gate failed".to_string()) }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

/// Fill missing rows in the UI language catalogs using DeepSeek. English strings in en.tsv are the
/// lookup keys; every other catalog is a display-time TSV. No runtime translation happens here.
fn i18n(args: &[String]) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::main::i18n", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        use std::time::Duration;
        use stkcraft_ai::{AiConfig, HttpProvider, Provider};

        const LANGS: &[(&str, &str)] =
            &[("de", "German"), ("es", "Spanish"), ("fr", "French"), ("ja", "Japanese"), ("ko", "Korean"), ("ru", "Russian")];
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
                if let Some(value) = existing.get(source)
                    && !value.trim().is_empty()
                {
                    out.push_str(&format!("\t{source}\t{value}\n"));
                    written += 1;
                }
            }
            fs::write(&path, out).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("i18n: {code} {written} translated rows; {translated} new responses");
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn read_catalog(path: &std::path::Path) -> std::collections::HashMap<String, String> {
    let __trace = stkcraft_trace::begin("xtask::src::main::read_catalog", || stkcraft_trace::json!({"path":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
            if let [context, source, value] = columns.as_slice()
                && context.is_empty()
                && !source.is_empty()
                && !value.is_empty()
            {
                entries.insert((*source).to_string(), (*value).to_string());
            }
        }
        entries
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

fn translation_messages(language: &str, code: &str, sources: &[String]) -> Message {
    let __trace =
        stkcraft_trace::begin("xtask::src::main::translation_messages", || stkcraft_trace::json!({"language":"redacted", "code":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mut prompt = format!(
            "Translate these STKCraft desktop user-interface strings into {language} ({code}).\n         Keep placeholders such as {{n}}, product names (STKCraft, SPICE, CCSDS, STK, TLE, HPOP) and command IDs unchanged.\n         Return exactly one line per input in the form <index>\\t<translation>, with no commentary.\n"
        );
        for (index, source) in sources.iter().enumerate() {
            prompt.push_str(&format!("{}\t{source}\n", index + 1));
        }
        Message { role: "user".to_string(), content: prompt }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

/// Parse numbered model output into one translation slot per input index.
fn parse_translations(reply: &str, expected: usize) -> Vec<Option<String>> {
    let __trace = stkcraft_trace::begin("xtask::src::main::parse_translations", || stkcraft_trace::json!({"reply":"redacted", "expected":expected}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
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
            if let Ok(index) = index.trim().trim_matches('.').parse::<usize>()
                && index >= 1
                && index <= expected
            {
                let slot = &mut translations[index - 1];
                if slot.is_none() && !translation.trim().is_empty() {
                    *slot = Some(translation.trim().to_string());
                }
            }
        }
        translations
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    #[test]
    fn missing_gates_and_unknown_commands_must_not_report_success() {
        let __trace =
            stkcraft_trace::begin("xtask::src::main::missing_gates_and_unknown_commands_must_not_report_success", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(dispatch("progress", &[]).is_err());
            assert!(dispatch("release-notes", &[]).is_err());
            assert!(dispatch("not-a-command", &[]).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn layer_registry_points_to_existing_workspace_manifests() {
        let __trace = stkcraft_trace::begin("xtask::src::main::layer_registry_points_to_existing_workspace_manifests", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for (dir, _) in CRATE_LEVELS {
                assert!(repo_root().join(dir).join("Cargo.toml").is_file(), "unexamined crate path: {dir}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    // Exercise the actual dispatcher without an integration-test binary target:
    // Cargo would relink the running xtask.exe on Windows during workspace tests.
    #[test]
    fn invalid_version_set_is_rejected_instead_of_silently_printing_the_version() {
        let __trace = stkcraft_trace::begin("xtask::src::main::invalid_version_set_is_rejected_instead_of_silently_printing_the_version", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(dispatch("version", &["set".into(), "not-a-version".into()]).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn invalid_bump_level_is_rejected() {
        let __trace = stkcraft_trace::begin("xtask::src::main::invalid_bump_level_is_rejected", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(dispatch("version", &["bump".into(), "unexpected".into()]).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn changelog_check_rejects_unknown_options() {
        let __trace = stkcraft_trace::begin("xtask::src::main::changelog_check_rejects_unknown_options", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(dispatch("changelog", &["--invalid".into()]).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}

#[cfg(test)]
mod i18n_tests {
    use super::*;

    #[test]
    fn numbered_reply_parses_into_translation_slots() {
        let __trace = stkcraft_trace::begin("xtask::src::main::numbered_reply_parses_into_translation_slots", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let slots = parse_translations("1\tHallo\n2. Tschüss\nnot a row\n3\t", 3);
            assert_eq!(slots[0].as_deref(), Some("Hallo"));
            assert_eq!(slots[1].as_deref(), Some("Tschüss"));
            assert!(slots[2].is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn english_catalog_is_present_and_deduplicated() {
        let __trace = stkcraft_trace::begin("xtask::src::main::english_catalog_is_present_and_deduplicated", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let path = repo_root().join("assets/i18n/en.tsv");
            let catalog = read_catalog(&path);
            assert!(catalog.len() > 100);
            assert!(catalog.contains_key("Play"));
            assert_eq!(catalog.get("Cancel").map(String::as_str), Some("Cancel"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
