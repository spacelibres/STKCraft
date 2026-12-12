//! Stable command-line entry point for the mathlib audit gate.
//!
//! Invoked by xtask so the workspace does not need a second copy of the formula catalog.

use std::fs;
use std::path::{Path, PathBuf};

use stkcraft_mathlib::formulas::registry;
use stkcraft_mathlib::gate::{DOCS_PATH, check_docs, check_registry, generated_catalog_block, replace_generated_block};

fn workspace_root() -> PathBuf {
    stkcraft_trace::function(
        "mathlib_gate::workspace_root",
        || stkcraft_trace::json!({}),
        || Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).unwrap_or(Path::new(".")).to_path_buf(),
        |_| stkcraft_trace::json!({"path_redacted":true}),
    )
}

fn main() {
    let trace = stkcraft_trace::begin("mathlib_gate::main", || stkcraft_trace::json!({"arguments_redacted":true}));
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
    stkcraft_trace::finish(trace, || stkcraft_trace::json!({"status":"ok"}));
}

fn run(mode: &str) -> Result<(), String> {
    let trace = stkcraft_trace::begin(
        "mathlib_gate::run",
        || stkcraft_trace::json!({"mode":if matches!(mode,"--check"|"--write-docs"){Some(mode)}else{None}}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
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
        let docs_path = workspace_root().join(DOCS_PATH);
        match mode {
            "--write-docs" => {
                let document = fs::read_to_string(&docs_path).map_err(|error| format!("cannot read {DOCS_PATH}: {error}"))?;
                let block = generated_catalog_block(&registry);
                let updated = replace_generated_block(&document, &block)?;
                fs::write(&docs_path, updated).map_err(|error| format!("cannot write {DOCS_PATH}: {error}"))?;
                println!(
                    "mathlib: wrote {DOCS_PATH} ({} formulas: {} planned, {} public, {} deprecated)",
                    report.total, report.planned, report.public, report.deprecated
                );
                Ok(())
            }
            _ => {
                let document = fs::read_to_string(&docs_path).map_err(|error| format!("cannot read {DOCS_PATH}: {error}"))?;
                check_docs(&registry, &document)?;
                println!(
                    "mathlib: ok ({} formulas: {} planned, {} public, {} deprecated; docs in sync)",
                    report.total, report.planned, report.public, report.deprecated
                );
                Ok(())
            }
        }
    })();
    stkcraft_trace::finish(trace, || stkcraft_trace::json!({"status":if result.is_ok(){"ok"}else{"error"},"details_redacted":true}));
    result
}
