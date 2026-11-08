use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T> = std::result::Result<T, String>;

const CRATE_LEVELS: &[(&str, u32)] = &[
    ("math", 0),
    ("time", 0),
    ("frames", 0),
    ("astro", 0),
    ("scenario", 1),
    ("render", 2),
    ("engine", 3),
    ("automation", 4),
    ("ui-egui", 5),
    ("apps/stkcraft", 6),
    ("apps/stkcraft-cli", 6),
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
    match command.as_str() {
        "ci" => {
            fmt_check()?;
            clippy()?;
            test()?;
            mathlib(&["--check".to_string()])?;
            docs()?;
            layers()?;
            assets()?;
            println!("xtask ci: ok");
            Ok(())
        }
        "fmt" => fmt(),
        "clippy" => clippy(),
        "test" => test(),
        "layers" => layers(),
        "assets" => assets(),
        "version" => version(),
        "knowledge" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            knowledge(&args)
        }
        "mathlib" => mathlib(&args),
        "docs" => docs(),
        "lean" => lean(),
        "parity" | "wasm" | "skills" => Err(format!("{command} is not available yet (planned)")),
        _ => {
            println!("xtask ci|fmt|clippy|test|layers|assets|version|mathlib [--check|--write-docs]");
            Ok(())
        }
    }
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
fn clippy() -> Result<()> {
    cargo(&["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])
}
fn test() -> Result<()> {
    cargo(&["test", "--workspace"])
}

fn lean() -> Result<()> {
    let root = repo_root();
    let local = root.join("dist/lean-4.7.0/lean-4.7.0-windows/bin");
    let lake = if Command::new("lake").arg("--version").output().is_ok() {
        PathBuf::from("lake")
    } else if local.join("lake.exe").is_file() {
        local.join("lake.exe")
    } else {
        return Err(
            "Lean toolchain not installed: install elan and leanprover/lean4:v4.7.0, or place it in dist/lean-4.7.0/lean-4.7.0-windows".to_string()
        );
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
}

fn docs() -> Result<()> {
    let root = repo_root();
    let mut checked = 0usize;
    let mut missing = Vec::new();
    let root_pairs = [
        ("README.md", "docs/en/README.md"),
        ("ROADMAP.md", "docs/en/ROADMAP.md"),
        ("AGENTS.md", "docs/en/AGENTS.md"),
        ("SECURITY.md", "docs/en/SECURITY.md"),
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

fn knowledge(args: &[String]) -> Result<()> {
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
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new(".")).to_path_buf()
}

fn layers() -> Result<()> {
    let root = repo_root();
    for (dir, level) in CRATE_LEVELS {
        let manifest = root.join(dir).join("Cargo.toml");
        let Ok(text) = fs::read_to_string(&manifest) else {
            continue;
        };
        for line in text.lines() {
            if let Some(rest) = line.split("path = \"../").nth(1) {
                if let Some(dep) = rest.split('"').next() {
                    if let Some((_, dep_level)) = CRATE_LEVELS.iter().find(|(name, _)| *name == dep) {
                        if dep_level > level {
                            return Err(format!("layer violation: {dir} (L{level}) depends on {dep} (L{dep_level})"));
                        }
                    }
                }
            }
        }
        if *level < 5 && text.contains("egui") {
            return Err(format!("layer violation: {dir} below L5 depends on egui"));
        }
    }
    println!("layers: ok");
    Ok(())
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

fn mathlib(args: &[String]) -> Result<()> {
    let mode = args.first().map(String::as_str).unwrap_or("--check");
    if args.len() > 1 || !matches!(mode, "--check" | "--write-docs") {
        return Err("usage: cargo xtask mathlib [--check|--write-docs]".to_string());
    }
    let status = Command::new("cargo")
        .args(["run", "--quiet", "-p", "stkcraft-mathlib", "--bin", "mathlib-gate", "--", mode])
        .status()
        .map_err(|error| format!("cannot run mathlib gate: {error}"))?;
    if status.success() { Ok(()) } else { Err("mathlib gate failed".to_string()) }
}

fn version() -> Result<()> {
    let text = fs::read_to_string(repo_root().join("Cargo.toml")).map_err(|e| e.to_string())?;
    let mut in_package = false;
    for line in text.lines() {
        if line.trim() == "[workspace.package]" {
            in_package = true;
            continue;
        }
        if in_package && line.starts_with('[') {
            break;
        }
        if in_package {
            if let Some(value) = line.strip_prefix("version = ") {
                println!("{}", value.trim().trim_matches('"'));
                return Ok(());
            }
        }
    }
    Err("workspace version not found".to_string())
}
