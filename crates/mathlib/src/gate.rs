//! Audit gate and generated catalog for the mathlib registry (M13).
//!
//! This module is the runtime side of the xtask mathlib command: it validates every FormulaSpec
//! beyond the registry's storage checks, reports missing source/tests/used_by/Lean conflicts and
//! renders the deterministic catalog block embedded in docs/mathlib.md.

use crate::formulas::registry;
use crate::registry::{Domain, FormulaSpec, ProofStatus, Registry, Status, validate_spec};

pub const CATALOG_START: &str = "<!-- generated:mathlib-catalog:start -->";
pub const CATALOG_END: &str = "<!-- generated:mathlib-catalog:end -->";
pub const DOCS_PATH: &str = "docs/mathlib.md";

/// One gate failure. The id is optional because a registry-wide failure has no single formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateIssue {
    pub id: Option<String>,
    pub message: String,
}

impl GateIssue {
    fn formula(id: &str, message: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("mathlib::gate::formula", || stkcraft_trace::json!({"id_redacted":true,"message_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { id: Some(id.to_string()), message: message.into() })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"id_present":value.id.is_some()})
        });
        __result
    }

    fn global(message: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("mathlib::gate::global", || stkcraft_trace::json!({"message_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { id: None, message: message.into() })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"id_present":value.id.is_some()})
        });
        __result
    }
}

/// Stable summary of a gate run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateReport {
    pub total: usize,
    pub planned: usize,
    pub public: usize,
    pub deprecated: usize,
    pub issues: Vec<GateIssue>,
}

impl GateReport {
    pub fn is_ok(&self) -> bool {
        let __trace = stkcraft_trace::begin("mathlib::gate::is_ok", || stkcraft_trace::json!({"issues":self.issues.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.issues.is_empty())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"ok":value})
        });
        __result
    }
}

fn count_status(registry: &Registry, status: Status) -> usize {
    let __trace =
        stkcraft_trace::begin("mathlib::gate::count_status", || stkcraft_trace::json!({"specs":registry.len(),"status":format!("{:?}",status)}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| registry.iter().filter(|spec| spec.status == status).count())();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"count":value})
    });
    __result
}

/// Validate one formula beyond the registry's structural checks.
pub fn check_spec(spec: &FormulaSpec) -> Vec<GateIssue> {
    let __trace = stkcraft_trace::begin(
        "mathlib::gate::check_spec",
        || stkcraft_trace::json!({"domain":format!("{:?}",spec.domain),"tests":spec.tests.len(),"used_by":spec.used_by.len(),"id_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut issues = Vec::new();
        if let Err(error) = validate_spec(spec) {
            issues.push(GateIssue::formula(&spec.id, error.to_string()));
        }
        let mut test_ids = std::collections::BTreeSet::new();
        for test in &spec.tests {
            if !test_ids.insert(test.id.as_str()) {
                issues.push(GateIssue::formula(&spec.id, format!("duplicate test id {:?}", test.id)));
            }
        }
        if let Some(lean) = &spec.lean {
            for (field, value) in [
                ("project", lean.project.as_str()),
                ("module", lean.module.as_str()),
                ("theorem", lean.theorem.as_str()),
                ("mathlibRev", lean.mathlib_rev.as_str()),
            ] {
                if value.trim().is_empty() {
                    issues.push(GateIssue::formula(&spec.id, format!("Lean reference field {field} is empty")));
                }
            }
            if spec.proof_status == ProofStatus::NotFormalizable {
                issues.push(GateIssue::formula(&spec.id, "Lean reference conflicts with proofStatus not-formalizable"));
            }
        } else if spec.proof_status == ProofStatus::Proved {
            issues.push(GateIssue::formula(&spec.id, "proofStatus proved requires a Lean reference"));
        }
        for user in &spec.used_by {
            if user.trim().is_empty() {
                issues.push(GateIssue::formula(&spec.id, "empty used_by entry"));
            }
        }
        issues
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"issues":value.len(),"details_redacted":true})
    });
    __result
}

/// Validate a whole registry. The registry is expected to already pass Registry::validate.
pub fn check_registry(registry: &Registry) -> GateReport {
    let __trace = stkcraft_trace::begin("mathlib::gate::check_registry", || stkcraft_trace::json!({"specs":registry.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut issues = Vec::new();
        if let Err(error) = registry.validate() {
            issues.push(GateIssue::global(error.to_string()));
        }
        for spec in registry.iter() {
            issues.extend(check_spec(spec));
        }
        GateReport {
            total: registry.len(),
            planned: count_status(registry, Status::Planned),
            public: count_status(registry, Status::Public),
            deprecated: count_status(registry, Status::Deprecated),
            issues,
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"total":value.total,"planned":value.planned,"public":value.public,"deprecated":value.deprecated,"issues":value.issues.len()})
    });
    __result
}

/// Load the built-in catalog and validate it. This is the entry point used by the gate binary.
pub fn check_catalog() -> Result<GateReport, String> {
    let __trace = stkcraft_trace::begin("mathlib::gate::check_catalog", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let registry = registry().map_err(|error| error.to_string())?;
        Ok(check_registry(&registry))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","total":v.total,"issues":v.issues.len()}),
            Err(_) => stkcraft_trace::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn domain_heading(domain: Domain) -> &'static str {
    let __trace = stkcraft_trace::begin("mathlib::gate::domain_heading", || stkcraft_trace::json!({"domain":format!("{:?}",domain)}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match domain {
        Domain::Num => "数值方法",
        Domain::Time => "时间",
        Domain::Frames => "坐标与参考系",
        Domain::Orbit => "轨道力学",
        Domain::Access => "访问几何",
        Domain::Sensor => "传感器几何",
        Domain::Coverage => "覆盖 FOM",
        Domain::Stats => "统计与误差传播",
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"heading":value})
    });
    __result
}

fn status_text(status: Status) -> &'static str {
    let __trace = stkcraft_trace::begin("mathlib::gate::status_text", || stkcraft_trace::json!({"status":format!("{:?}",status)}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match status {
        Status::Public => "public",
        Status::Planned => "planned",
        Status::Deprecated => "deprecated",
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"status":value})
    });
    __result
}

fn proof_text(spec: &FormulaSpec) -> String {
    let __trace = stkcraft_trace::begin(
        "mathlib::gate::proof_text",
        || stkcraft_trace::json!({"proof_status":format!("{:?}",spec.proof_status),"content_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match &spec.lean {
        Some(lean) => format!("lean:{}", lean.theorem),
        None => match spec.proof_status {
            ProofStatus::Proved => "proved".to_string(),
            ProofStatus::Unproved => "unproved".to_string(),
            ProofStatus::NotFormalizable => "not-formalizable".to_string(),
        },
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"content_redacted":true})
    });
    __result
}

fn markdown_cell(value: &str) -> String {
    let __trace = stkcraft_trace::begin("mathlib::gate::markdown_cell", || stkcraft_trace::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| value.replace('|', "\\|").replace('\n', " ").trim().to_string())();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"content_redacted":true})
    });
    __result
}

fn source_text(spec: &FormulaSpec) -> String {
    let __trace = stkcraft_trace::begin("mathlib::gate::source_text", || stkcraft_trace::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut text = spec.source.citation.trim().to_string();
        if let Some(doi) = spec.source.doi.as_ref().filter(|doi| !doi.trim().is_empty()) {
            if !text.contains(doi) {
                text.push_str(" DOI ");
                text.push_str(doi);
            }
        } else if let Some(url) = spec.source.url.as_ref().filter(|url| !url.trim().is_empty())
            && !text.contains(url)
        {
            text.push(' ');
            text.push_str(url);
        }
        markdown_cell(&text)
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"content_redacted":true})
    });
    __result
}

/// Render the deterministic generated block. No timestamp, environment or locale data is included.
pub fn generated_catalog_block(registry: &Registry) -> String {
    let __trace = stkcraft_trace::begin("mathlib::gate::generated_catalog_block", || stkcraft_trace::json!({"specs":registry.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut out = String::new();
        out.push_str(CATALOG_START);
        out.push('\n');
        for domain in Domain::ALL {
            let specs = registry.by_domain(domain).collect::<Vec<_>>();
            if specs.is_empty() {
                continue;
            }
            out.push('\n');
            out.push_str("### ");
            out.push_str(domain_heading(domain));
            out.push('\n');
            out.push('\n');
            out.push_str("| id | 名称 | 出处 | used_by | 状态 | 证明 |\n");
            out.push_str("|---|---|---|---|---|---|\n");
            for spec in specs {
                let used = spec.used_by.join(", ");
                out.push_str("| ");
                out.push_str(&markdown_cell(&spec.id));
                out.push_str(" | ");
                out.push_str(&markdown_cell(&spec.name));
                out.push_str(" | ");
                out.push_str(&source_text(spec));
                out.push_str(" | ");
                out.push_str(&markdown_cell(&used));
                out.push_str(" | ");
                out.push_str(status_text(spec.status));
                out.push_str(" | ");
                out.push_str(&proof_text(spec));
                out.push_str(" |\n");
            }
        }
        out.push('\n');
        out.push_str(CATALOG_END);
        out
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"output_bytes":value.len(),"content_redacted":true})
    });
    __result
}

fn find_marker(document: &str, marker: &str) -> Result<(usize, usize), String> {
    let __trace =
        stkcraft_trace::begin("mathlib::gate::find_marker", || stkcraft_trace::json!({"document_bytes":document.len(),"marker_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut found = None;
        let mut offset = 0;
        for line in document.split_inclusive('\n') {
            let content = line.trim_end_matches(['\r', '\n']);
            if content == marker {
                if found.is_some() {
                    return Err(format!("duplicate marker {marker}"));
                }
                found = Some((offset, offset + content.len()));
            }
            offset += line.len();
        }
        found.ok_or_else(|| format!("missing marker {marker}"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","range":v}),
            Err(_) => stkcraft_trace::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

/// Extract the current generated block (including markers).
pub fn extract_catalog_block(document: &str) -> Result<&str, String> {
    let __trace = stkcraft_trace::begin("mathlib::gate::extract_catalog_block", || stkcraft_trace::json!({"document_bytes":document.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let (start, _) = find_marker(document, CATALOG_START)?;
        let (end_start, end) = find_marker(document, CATALOG_END)?;
        if end_start < start {
            return Err("catalog end marker appears before start marker".to_string());
        }
        document.get(start..end).ok_or_else(|| "catalog block is not valid UTF-8".to_string())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","block_bytes":v.len(),"content_redacted":true}),
            Err(_) => stkcraft_trace::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

/// Replace only the generated block, preserving handwritten text before and after it.
pub fn replace_generated_block(document: &str, block: &str) -> Result<String, String> {
    let __trace = stkcraft_trace::begin(
        "mathlib::gate::replace_generated_block",
        || stkcraft_trace::json!({"document_bytes":document.len(),"block_bytes":block.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let (start, _) = find_marker(document, CATALOG_START)?;
        let (end_start, end) = find_marker(document, CATALOG_END)?;
        if end_start < start {
            return Err("catalog end marker appears before start marker".to_string());
        }
        let prefix = document.get(..start).ok_or_else(|| "catalog prefix is not valid UTF-8".to_string())?;
        let suffix = document.get(end..).ok_or_else(|| "catalog suffix is not valid UTF-8".to_string())?;
        Ok(format!("{prefix}{block}{suffix}"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","output_bytes":v.len(),"content_redacted":true}),
            Err(_) => stkcraft_trace::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

/// Check that the catalog block in a document matches the registry exactly.
pub fn check_docs(registry: &Registry, document: &str) -> Result<(), String> {
    let __trace =
        stkcraft_trace::begin("mathlib::gate::check_docs", || stkcraft_trace::json!({"specs":registry.len(),"document_bytes":document.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let existing = extract_catalog_block(document)?;
        let expected = generated_catalog_block(registry);
        // Git may check Markdown out with CRLF on Windows. Compare catalog content,
        // preserving drift detection without mistaking platform newlines for changes.
        if existing.replace("\r\n", "\n") == expected {
            return Ok(());
        }
        let actual_lines = existing.lines().count();
        let expected_lines = expected.lines().count();
        Err(format!(
            "docs catalog block is out of date; run cargo xtask mathlib --write-docs (actual {actual_lines} lines, expected {expected_lines} lines)"
        ))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(_) => stkcraft_trace::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_registry() -> Registry {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::gate::valid_registry", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || registry().expect("catalog must build"))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn catalog_gate_is_clean_and_deterministic() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::gate::catalog_gate_is_clean_and_deterministic", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let registry = valid_registry();
            let report = check_registry(&registry);
            assert!(report.is_ok(), "{:?}", report.issues);
            assert_eq!(report.total, 18);
            assert_eq!(report.public, 18);
            assert_eq!(report.planned, 0);
            let first = generated_catalog_block(&registry);
            assert_eq!(first, generated_catalog_block(&registry));
            assert!(first.contains(CATALOG_START));
            assert!(first.contains(CATALOG_END));
            for id in registry.ids() {
                assert!(first.contains(id), "generated block missing {id}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn generated_catalog_accepts_windows_line_endings_without_allowing_content_drift() {
        let __trace = stkcraft_trace::begin(
            "crates::mathlib::src::gate::generated_catalog_accepts_windows_line_endings_without_allowing_content_drift",
            || stkcraft_trace::json!({}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let registry = valid_registry();
            let block = generated_catalog_block(&registry).replace('\n', "\r\n");
            assert!(check_docs(&registry, &block).is_ok());
            assert!(check_docs(&registry, &block.replace("public", "planned")).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn missing_fields_and_lean_conflicts_fail_the_gate() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::gate::missing_fields_and_lean_conflicts_fail_the_gate", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut base = valid_registry().iter().next().expect("catalog has entries").clone();
            base.source.citation = "   ".to_string();
            assert!(!check_spec(&base).is_empty());

            let mut without_tests = valid_registry().iter().next().expect("catalog has entries").clone();
            without_tests.tests.clear();
            assert!(!check_spec(&without_tests).is_empty());

            let mut without_users = valid_registry().iter().next().expect("catalog has entries").clone();
            without_users.used_by.clear();
            assert!(!check_spec(&without_users).is_empty());

            let mut lean_conflict = valid_registry().iter().next().expect("catalog has entries").clone();
            lean_conflict.lean = Some(crate::registry::LeanRef::new("stkcraft-formal", "Stkcraft.Frames", "chain_assoc", "deadbeef"));
            lean_conflict.proof_status = ProofStatus::NotFormalizable;
            assert!(!check_spec(&lean_conflict).is_empty());

            let mut proved_without_lean = valid_registry().iter().next().expect("catalog has entries").clone();
            proved_without_lean.proof_status = ProofStatus::Proved;
            assert!(!check_spec(&proved_without_lean).is_empty());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn docs_block_round_trips_and_detects_tampering() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::gate::docs_block_round_trips_and_detects_tampering", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let registry = valid_registry();
            let block = generated_catalog_block(&registry);
            let document = format!("# Test\n\n{block}\n\nAfter text.\n");
            check_docs(&registry, &document).expect("fresh block must check");
            let tampered = document.replace("数值方法", "tampered");
            assert!(check_docs(&registry, &tampered).is_err());
            let replaced = replace_generated_block(&document, &block).expect("replace block");
            assert_eq!(replaced, document);
            assert!(replace_generated_block("# no markers", &block).is_err());
            let duplicate = format!("{CATALOG_START}{CATALOG_END}{CATALOG_START}{CATALOG_END}");
            assert!(replace_generated_block(&duplicate, &block).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
