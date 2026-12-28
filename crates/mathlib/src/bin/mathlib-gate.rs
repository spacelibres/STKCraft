//! Stable command-line entry point for the mathlib audit gate.
//!
//! Invoked by xtask so the workspace does not need a second copy of the formula catalog.

use std::fs;
use std::path::{Path, PathBuf};

use stkcraft_mathlib::formulas::registry;
use stkcraft_mathlib::gate::{CATALOG_DOCUMENTS, catalog_block, check_catalog_document, check_registry, replace_generated_block};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).unwrap_or(Path::new(".")).to_path_buf()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("--check");
    if args.len() > 1 || !matches!(mode, "--check" | "--write-docs") {
        eprintln!("mathlib: usage: cargo xtask mathlib [--check|--write-docs]");
        std::process::exit(2);
    }
    match run(mode) {
        Ok(()) => {}
        Err(error) => {
            eprintln!("mathlib: {error}");
            std::process::exit(1);
        }
    }
}

fn run(mode: &str) -> Result<(), String> {
    let writing = mode == "--write-docs";
    let result = (|| {
        let registry = registry().map_err(|error| format!("catalog is invalid: {error}"))?;
        let report = check_registry(&registry);
        if !report.is_ok() {
            for issue in &report.issues {
                match &issue.id {
                    Some(id) => eprintln!("mathlib: {id}: {}", issue.message),
                    None => eprintln!("mathlib: {}", issue.message),
                }
            }
            return Err("formula registry failed validation".to_string());
        }
        let mut updates = Vec::new();
        // Validate every marker pair before changing either language.
        for (file, language) in CATALOG_DOCUMENTS {
            let path = workspace_root().join(file);
            let document = fs::read_to_string(&path).map_err(|_| format!("cannot read {file}"))?;
            if writing {
                let updated = replace_generated_block(&document, &catalog_block(&registry, language)).map_err(|e| format!("{file} {e}"))?;
                updates.push((file, path, updated));
            } else {
                check_catalog_document(&registry, &document, language).map_err(|e| format!("{file} {e}"))?;
            }
        }
        for (file, path, updated) in updates {
            fs::write(path, updated).map_err(|_| format!("cannot write {file}"))?;
        }
        println!(
            "mathlib: {} ({} formulas: {} planned, {} public, {} deprecated; bilingual catalog)",
            if writing { "updated" } else { "ok" },
            report.total,
            report.planned,
            report.public,
            report.deprecated
        );
        Ok(())
    })();
    stkcraft_trace::function_result(
        "mathlib_gate::run",
        || stkcraft_trace::json!({"input":{"write":writing,"documents":CATALOG_DOCUMENTS.len()},"output":{"ok":result.is_ok()},"error":result.is_err()}),
    );
    result
}
