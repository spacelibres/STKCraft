//! Check the shared work breakdown against the directory exposed to MCP.
//! No second copy of the dependency graph or the progress reports lives here.
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const PLAN: &str = include_str!("../../docs/module-assembly.md");
pub(super) const MIRROR: &str = include_str!("../../docs/en/module-assembly.md");

#[derive(Debug, PartialEq)]
struct Item<'a> {
    id: &'a str,
    owner: &'a str,
    requires: BTreeSet<&'a str>,
    exit: &'a str,
    state: &'a str,
}

fn items(input: &str) -> Result<Vec<Item<'_>>> {
    let result = (|| -> Result<Vec<Item<'_>>> {
        let catalog = stkcraft_modules::catalog();
        let domains = catalog.as_object().context("missing module directory")?;
        ensure!(domains.len() == 6, "review the work breakdown when adding a domain");
        let mut owners = BTreeMap::new();
        for name in domains.keys().map(String::as_str).chain(["host"]) {
            let prefix = name.chars().next().context("empty owner")?.to_ascii_uppercase();
            let count = if name == "host" { 6 } else { 2 };
            for ordinal in 1..=count {
                ensure!(owners.insert(format!("{prefix}{ordinal}"), name).is_none(), "ambiguous owner prefix {prefix}");
            }
        }
        let mut tables = input.lines().enumerate().filter(|(_, line)| line.starts_with("| 编号 |") || line.starts_with("| ID |"));
        let (header, _) = tables.next().context("missing work breakdown")?;
        ensure!(tables.next().is_none(), "multiple work breakdowns");
        let mut seen = BTreeSet::new();
        let mut work = Vec::new();
        let mut required = BTreeSet::new();
        for row in input.lines().skip(header + 2).take_while(|line| line.starts_with('|')) {
            let cells = row.trim().strip_prefix('|').and_then(|s| s.strip_suffix('|')).context("incomplete work item")?;
            let fields = cells.splitn(6, '|').map(str::trim).collect::<Vec<_>>();
            let [id, owner, dependencies, exit, state] = fields.as_slice() else {
                anyhow::bail!("each work item needs an ID, owner, prerequisites, exit test and status");
            };
            ensure!(owners.get(*id) == Some(owner), "unknown or incorrect owner for {id}");
            ensure!(!exit.is_empty() && !state.is_empty(), "missing exit test or status for {id}");
            let mut requires = BTreeSet::new();
            if !matches!(*dependencies, "None" | "无") {
                for dep in dependencies.split([',', '、']).map(str::trim) {
                    ensure!(seen.contains(dep) && requires.insert(dep), "invalid, repeated or out-of-order prerequisite {dep} for {id}");
                }
            }
            ensure!(requires.is_empty() == (*id == "H1"), "H1 must be the only root");
            ensure!(seen.insert(*id), "duplicate work item {id}");
            required.extend(requires.iter().copied());
            work.push(Item { id, owner, requires, exit, state });
        }
        ensure!(seen.len() == owners.len(), "missing work items");
        // Every edge points to an earlier row. A single sink therefore gives
        // every deliverable a path to final acceptance, without copying the graph.
        for id in seen {
            ensure!(required.contains(id) == (id != "H6"), "only H6 may end a dependency chain, check {id}");
        }
        Ok(work)
    })();
    stkcraft_trace::function_result(
        "xtask::module_assembly::items",
        || json!({"input":{"bytes":input.len()},"output":{"count":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
    );
    result
}

/// Export only after validating both sources. A stale translation must not
/// produce a usable but incomplete dependency graph for another repository.
pub(super) fn write_plan(zh: &str, en: &str, mut out: impl std::io::Write) -> Result<()> {
    let result = (|| -> Result<()> {
        // Several plan iterations can share a workspace version on an integration branch.
        let header = zh.lines().find_map(|line| line.strip_prefix("更新于 ")).context("missing plan revision")?;
        ensure!(Some(header) == en.lines().find_map(|line| line.strip_prefix("Updated ")), "plan revision differs across languages");
        let (date, revision) = header.split_once(" · ").context("incomplete plan revision")?;
        ensure!(!date.is_empty() && !revision.is_empty(), "empty plan date or revision");
        let primary = items(zh)?;
        let mirror = items(en)?;
        ensure!(primary.len() == mirror.len(), "work item count differs across languages");
        let mut counts = BTreeMap::<&str, usize>::new();
        let mut rows = Vec::with_capacity(primary.len());
        for (a, b) in primary.iter().zip(&mirror) {
            ensure!((a.id, a.owner, &a.requires) == (b.id, b.owner, &b.requires), "work breakdown differs at {}", a.id);
            *counts.entry(a.owner).or_default() += 1;
            rows.push(json!({
                "id":a.id, "owner":a.owner, "requires":a.requires,
                "deliverable":{"zh":a.exit,"en":b.exit}, "status":{"zh":a.state,"en":b.state}
            }));
        }
        let plan = json!({
            "schema":"stkcraft.assembly.v1", "workspaceVersion":env!("CARGO_PKG_VERSION"), "planRevision":revision, "updated":date,
            "itemCount":rows.len(), "countsByOwner":counts, "items":rows
        });
        serde_json::to_writer(&mut out, &plan)?;
        out.write_all(b"\n")?;
        out.flush()?;
        Ok(())
    })();
    stkcraft_trace::function_result(
        "xtask::module_assembly::write_plan",
        || json!({"input":{"zh_bytes":zh.len(),"en_bytes":en.len()},"output":{"written":result.is_ok()},"error":result.is_err()}),
    );
    result
}

#[test]
fn orphaned_independent_validation_cannot_bypass_final_acceptance() {
    let missing_replay = MIRROR.replacen("| H4 | host | H3, T2, G2, I1 |", "| H4 | host | T2, G2, I1 |", 1);
    assert!(items(&missing_replay).is_err(), "H3 is disconnected from H6");
    let missing_proof = MIRROR.replacen("| H6 | host | H5, F2 |", "| H6 | host | H5 |", 1);
    assert!(items(&missing_proof).is_err(), "F2 is disconnected from H6");
}

#[test]
fn single_plan_matches_module_catalog_and_english_mirror() -> Result<()> {
    let mut bytes = Vec::new();
    write_plan(PLAN, MIRROR, &mut bytes)?;
    let data: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert_eq!(data["schema"], "stkcraft.assembly.v1");
    assert_eq!(data["itemCount"], 18);
    assert_eq!(data["countsByOwner"]["host"], 6);
    assert_eq!(data["countsByOwner"]["geometry"], 2);
    let rows = data["items"].as_array().context("missing export")?;
    assert_eq!(rows.len(), 18);
    let last = rows.last().context("empty export")?;
    assert_eq!(last["id"], "H6");
    assert_eq!(last["requires"], json!(["F2", "H5"]));
    let primary = items(PLAN)?;
    let mirror = items(MIRROR)?;
    for ((a, b), row) in primary.iter().zip(&mirror).zip(rows) {
        assert_eq!(row["deliverable"], json!({"zh":a.exit,"en":b.exit}));
        assert_eq!(row["status"], json!({"zh":a.state,"en":b.state}));
    }
    let mut crlf = Vec::new();
    write_plan(&PLAN.replace('\n', "\r\n"), MIRROR, &mut crlf)?;
    assert_eq!(bytes, crlf);
    Ok(())
}

#[test]
fn export_rejects_stale_mirrors_and_reports_failed_writes_without_logging_text() -> Result<()> {
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Capture(Mutex<Vec<serde_json::Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: serde_json::Value) {
            if let Ok(mut entries) = self.0.lock() {
                entries.push(fields);
            }
        }
    }

    let capture = Arc::new(Capture::default());
    let _scope = stkcraft_trace::install(capture.clone());
    let mut bytes = Vec::new();
    let stale = MIRROR.replacen(" · P", " · private-marker-P", 1);
    for bad in [&stale, &MIRROR.replace("| H1 | host | None |", "| H1 | host | private-marker |")] {
        assert!(write_plan(PLAN, bad, &mut bytes).is_err());
        assert!(bytes.is_empty());
    }
    assert!(write_plan(PLAN, MIRROR, &mut [0u8; 1][..]).is_err());
    write_plan(PLAN, MIRROR, &mut bytes)?;
    assert!(super::dispatch("assembly", &["--write".into()]).is_err());
    let logs = capture.0.lock().map_err(|_| anyhow::anyhow!("trace unavailable"))?;
    for function in ["xtask::module_assembly::items", "xtask::module_assembly::write_plan"] {
        for error in [false, true] {
            assert!(logs.iter().any(|row| row["function"] == function && row["error"] == error));
        }
    }
    assert!(!serde_json::to_string(&*logs)?.contains("private-marker"));
    Ok(())
}

#[test]
fn ownership_and_dependency_drift_are_detected() -> Result<()> {
    let original = items(MIRROR)?;
    for invalid in [
        "| E2 | host | E1, G2 |",
        "| E2 | environment | E1, E1 |",
        "| E2 | environment | E1, E2 |",
        "| E2 | environment | H6 |",
        "| E2 | environment | None |",
        "| E2 | environment | Z9 |",
        "| E1 | environment | H1 |",
    ] {
        let edited = MIRROR.replacen("| E2 | environment | E1, G2 |", invalid, 1);
        assert!(items(&edited).is_err(), "{invalid}");
    }
    let edited = MIRROR.replacen("| E2 | environment | E1, G2 |", "| E2 | environment | E1 |", 1);
    assert_ne!(items(&edited)?, original);
    let mut bytes = Vec::new();
    assert!(write_plan(PLAN, &edited, &mut bytes).is_err());
    assert!(bytes.is_empty());
    Ok(())
}

#[test]
fn missing_final_item_or_safety_before_authorization_is_rejected() -> Result<()> {
    let mut rows = PLAN.lines().collect::<Vec<_>>();
    let safety = rows.iter().position(|line| line.starts_with("| S2 |")).context("missing S2")?;
    let identity = rows.iter().position(|line| line.starts_with("| I1 |")).context("missing I1")?;
    rows.swap(safety, identity);
    let reordered = rows.join("\n");
    assert!(items(&reordered).is_err());
    let (without_last, _) = PLAN.split_once("| H6 |").context("missing H6")?;
    assert!(items(without_last).is_err());
    Ok(())
}
