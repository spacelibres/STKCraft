//! Check the shared work breakdown against the directory exposed to MCP.
//! No second copy of the dependency graph or the progress reports lives here.
mod evidence;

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

/// Keep the documented public revisions and resolved packages consistent.
/// A service reference alone is never proof of an installed or authorized service.
fn provider_pins(zh: &str, en: &str, lock: &str) -> Result<serde_json::Value> {
    use stkcraft_modules::formal;
    let result = (|| -> Result<_> {
        let directory = stkcraft_modules::catalog();
        let parsed = lock.parse::<toml_edit::DocumentMut>()?;
        let packages = parsed.get("package").and_then(|p| p.as_array_of_tables()).context("missing package list")?;
        let mut pins = json!({"identity":{"binding":"privateService"}});
        for (domain, repo, digest) in stkcraft_modules::releases::PUBLIC {
            let prefix = format!("| [{repo}](https://github.com/spacelibres/{repo}/tree/");
            let route = directory.get(domain).context("missing module")?;
            // The same typo in both translations must not silently change a
            // dependency or the source of its review record.
            let revision = route["revision"].as_str().context("missing reviewed revision")?;
            let version = route.get("version").and_then(|s| s.as_str());
            let reference = domain == "safety";
            let reviewed = if reference {
                ensure!(version.is_none() && route["referenceOnly"] == true, "service reference cannot select a version");
                route["referenceVersion"].as_str()
            } else {
                version
            }
            .context("missing reviewed version")?;
            for plan in [zh, en] {
                let mut entries = plan.lines().filter_map(|line| line.strip_prefix(&prefix));
                let row = entries.next().context("missing provider revision")?;
                ensure!(entries.next().is_none(), "duplicate provider {domain}");
                let (sha, rest) = row.split_once(") | ").context("invalid provider link")?;
                ensure!(sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()), "invalid revision for {domain}");
                ensure!(sha == revision, "unreviewed revision for {domain}");
                let note = rest.split_once(" | ").context("missing provider note")?.1;
                let version_note = note.strip_prefix("MIT ").unwrap_or(note);
                let tail = version_note.strip_prefix(reviewed).context("missing expected version")?;
                ensure!(tail.starts_with(' ') || tail.starts_with(". ") || tail.starts_with('。'), "inconsistent version for {domain}");
            }
            let mut pin = json!({"binding":route.get("binding"),"repository":repo,"revision":revision,"version":version});
            ensure!(
                route["changelog"] == format!("https://github.com/spacelibres/{repo}/blob/{revision}/CHANGELOG.md")
                    && route["changelogSha256"] == digest
                    && digest.len() == 64
                    && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "missing or stale changelog identity for {domain}"
            );
            pin["changelog"] = route["changelog"].clone();
            pin["changelogSha256"] = digest.into();
            if reference {
                pin["referenceOnly"] = true.into();
                pin["referenceVersion"] = reviewed.into();
            } else if domain != "environment" {
                let package = if domain == "formal" {
                    "stkcraft-mathlib4"
                } else {
                    route.get("package").and_then(|p| p.as_str()).context("missing package name")?
                };
                let mut locked = packages.iter().filter(|p| p.get("name").and_then(|f| f.as_str()) == Some(package) && p.get("source").is_some());
                let entry = locked.next().context("missing locked provider")?;
                ensure!(locked.next().is_none() && entry.get("version").and_then(|f| f.as_str()) == version, "ambiguous or stale lock for {package}");
                let source = entry.get("source").and_then(|v| v.as_str()).context("missing source")?;
                if domain == "formal" {
                    ensure!(
                        revision == formal::REVISION && source == format!("git+{}?rev={}#{}", formal::REPOSITORY, formal::REVISION, formal::REVISION),
                        "unreviewed proof revision"
                    );
                    pin["bundleSha256"] = formal::BUNDLE_SHA256.into();
                    pin["ckLayoutSha256"] = formal::CK_LAYOUT_SHA256.into();
                    pin["quaternionSha256"] = formal::QUATERNION_SHA256.into();
                    pin["ckWindowSha256"] = formal::CK_WINDOW_SHA256.into();
                    pin["ckHistorySha256"] = formal::CK_HISTORY_SHA256.into();
                    pin["pckConstantsSha256"] = formal::PCK_CONSTANTS_SHA256.into();
                    pin["binary64Sha256"] = formal::BINARY64_SHA256.into();
                    pin["decimal64Sha256"] = formal::DECIMAL64_SHA256.into();
                    pin["relativeSha256"] = formal::RELATIVE_SHA256.into();
                    pin["osculatingSha256"] = formal::OSCULATING_SHA256.into();
                } else {
                    let digest = entry.get("checksum").and_then(|v| v.as_str()).context("missing package digest")?;
                    ensure!(
                        source == "registry+https://github.com/rust-lang/crates.io-index"
                            && route["packageSha256"] == digest
                            && digest.len() == 64
                            && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                        "unrecognized registry entry for {package}"
                    );
                    pin["package"] = package.into();
                    pin["packageSha256"] = digest.into();
                }
            }
            pins[domain] = pin;
        }
        Ok(pins)
    })();
    stkcraft_trace::function_result(
        "xtask::module_assembly::provider_pins",
        || json!({"input":{"planBytes":[zh.len(),en.len()],"lockBytes":lock.len()},"output":{"count":result.as_ref().ok().and_then(|p|p.as_object()).map(|p|p.len())},"error":result.is_err()}),
    );
    result
}

/// Export only after validating both sources. A stale translation must not
/// produce a usable but incomplete dependency graph for another repository.
pub(super) fn write_plan(zh: &str, en: &str, review: Option<&std::path::Path>, mut out: impl std::io::Write) -> Result<()> {
    let result = (|| -> Result<()> {
        // Several plan iterations can share a workspace version on an integration branch.
        let mut plan = stkcraft_modules::assembly_identity();
        let date = plan["updated"].as_str().context("missing plan date")?;
        let revision = plan["planRevision"].as_str().context("missing plan revision")?;
        let header = format!("{date} · {revision}");
        for (input, prefix) in [(zh, "更新于 "), (en, "Updated ")] {
            let mut headers = input.lines().filter_map(|line| line.strip_prefix(prefix));
            ensure!(headers.next() == Some(header.as_str()) && headers.next().is_none(), "missing, ambiguous or stale plan revision");
        }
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
        // Refuse stale scientific inputs even if the package version did
        // not change during parallel integration.
        let catalog = stkcraft_modules::catalog();
        let field = catalog.pointer("/geometry/tlePropagation/hpop/egm96").context("missing EGM96 model")?;
        use stkcraft_modules::propagation::egm96::{MODEL_ID, SOURCE_SHA256, SUBSET_SHA256};
        let pin = format!("- EGM96 `{MODEL_ID}` · GFC SHA-256 `{SOURCE_SHA256}` · 8×8 SHA-256 `{SUBSET_SHA256}`");
        for doc in [zh, en] {
            let mut rows = doc.lines().filter(|l| l.starts_with("- EGM96 `"));
            ensure!(rows.next() == Some(pin.as_str()) && rows.next().is_none(), "missing, ambiguous or stale EGM96 pin");
        }
        use stkcraft_modules::propagation::lunisolar;
        let forces = catalog.pointer("/geometry/tlePropagation/hpop/lunisolar").context("missing lunisolar model")?;
        let [id, spk, lsk, gm] = lunisolar::PINS;
        let pin = format!("- DE440s `{id}` · SPK SHA-256 `{spk}` · LSK SHA-256 `{lsk}` · GM SHA-256 `{gm}`");
        for doc in [zh, en] {
            let mut lines = doc.lines().filter(|line| line.starts_with("- DE440s `"));
            ensure!(lines.next() == Some(pin.as_str()) && lines.next().is_none(), "missing, ambiguous or stale lunisolar pin");
        }
        // A host fetching the managed inputs must get the same content as
        // a caller following the assembly manifest.
        for (name, hash) in [("de440s.bsp", spk), ("naif0012.tls", lsk)] {
            let mut entries = include_str!("../../assets/naif/kernels.tsv").lines().filter_map(|line| {
                let mut columns = line.split('\t');
                if columns.nth(1)? == name { columns.next() } else { None }
            });
            ensure!(entries.next() == Some(hash) && entries.next().is_none(), "ambiguous or stale managed kernel {name}");
        }
        plan["itemCount"] = rows.len().into();
        plan["countsByOwner"] = json!(counts);
        plan["items"] = rows.into();
        let activity = catalog.pointer("/environment/drag/gfz").context("missing GFZ input policy")?;
        let policy = format!("- GFZ `{}` · Fobs / Ap / ap", stkcraft_modules::atmosphere::gfz::ID);
        for doc in [zh, en] {
            let mut rows = doc.lines().filter(|line| line.starts_with("- GFZ `"));
            ensure!(rows.next() == Some(policy.as_str()) && rows.next().is_none(), "missing, ambiguous or stale GFZ policy");
        }
        plan["modelPins"] = json!({"egm96":field,"lunisolar":forces,"gfz":activity});
        plan["providerPins"] = provider_pins(zh, en, include_str!("../../Cargo.lock"))?;
        plan["planChangelog"] = super::versioning::plan_changelog([include_str!("../../CHANGELOG.md"), include_str!("../../docs/en/CHANGELOG.md")])
            .map_err(anyhow::Error::msg)?;
        if let Some(dir) = review {
            plan["providerReview"] = evidence::verify(dir, &plan["providerPins"])?;
        }
        serde_json::to_writer(&mut out, &plan)?;
        out.write_all(b"\n")?;
        out.flush()?;
        Ok(())
    })();
    stkcraft_trace::function_result(
        "xtask::module_assembly::write_plan",
        || json!({"input":{"zh_bytes":zh.len(),"en_bytes":en.len(),"review":review.is_some()},"output":{"written":result.is_ok()},"error":result.is_err()}),
    );
    result
}

#[test]
fn assembly_rejects_unrecorded_revision_in_both_plans() -> Result<()> {
    let header = PLAN.lines().find_map(|line| line.strip_prefix("更新于 ")).context("missing header")?;
    for invalid in ["2026-12-28 · P99zz", "2026-02-30 · P99zz"] {
        let mut bytes = Vec::new();
        assert!(write_plan(&PLAN.replace(header, invalid), &MIRROR.replace(header, invalid), None, &mut bytes).is_err());
        assert!(bytes.is_empty());
    }
    Ok(())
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
    write_plan(PLAN, MIRROR, None, &mut bytes)?;
    let data: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert_eq!(data["schema"], "stkcraft.assembly.v1");
    assert_eq!(data["itemCount"], 18);
    assert_eq!(data["countsByOwner"]["host"], 6);
    assert_eq!(data["countsByOwner"]["geometry"], 2);
    let model = &data["modelPins"]["egm96"];
    assert_eq!(model, &stkcraft_modules::catalog()["geometry"]["tlePropagation"]["hpop"]["egm96"]);
    assert_eq!(model["id"], stkcraft_modules::propagation::egm96::MODEL_ID);
    assert_eq!(model["sourceSha256"], stkcraft_modules::propagation::egm96::SOURCE_SHA256);
    assert_eq!(model["subsetSha256"], stkcraft_modules::propagation::egm96::SUBSET_SHA256);
    assert_eq!(data["modelPins"]["lunisolar"], stkcraft_modules::catalog()["geometry"]["tlePropagation"]["hpop"]["lunisolar"]);
    assert_eq!(data["modelPins"]["gfz"], stkcraft_modules::catalog()["environment"]["drag"]["gfz"]);
    assert!(data.get("providerReview").is_none(), "ordinary export has no external evidence");
    let pins = &data["providerPins"];
    assert_eq!(pins["identity"], json!({"binding":"privateService"}));
    assert_eq!(pins["safety"]["referenceOnly"], true);
    assert!(pins["safety"]["version"].is_null());
    assert_eq!(pins["safety"]["referenceVersion"], stkcraft_modules::releases::SAFETY_REFERENCE_VERSION);
    for key in ["time", "geometry", "environment", "formal", "safety"] {
        let pin = &pins[key];
        let digest = pin["changelogSha256"].as_str().context("missing changelog SHA-256")?;
        assert_eq!(digest.len(), 64);
        let catalog = stkcraft_modules::catalog();
        assert_eq!(catalog[key]["changelogSha256"], digest);
        assert_eq!(catalog[key]["changelog"], pin["changelog"]);
        let repo = pin["repository"].as_str().context("missing repository")?;
        let rev = pin["revision"].as_str().context("missing revision")?;
        assert_eq!(pin["changelog"], format!("https://github.com/spacelibres/{repo}/blob/{rev}/CHANGELOG.md"));
    }
    assert_eq!(pins["formal"]["bundleSha256"], stkcraft_mathlib4::SCOPED_V1_SHA256);
    assert_eq!(pins["formal"]["ckLayoutSha256"], stkcraft_mathlib4::CK_LAYOUT_SHA256);
    assert_eq!(pins["formal"]["quaternionSha256"], stkcraft_mathlib4::QUATERNION_SHA256);
    assert_eq!(pins["formal"]["ckWindowSha256"], stkcraft_mathlib4::CK_WINDOW_SHA256);
    assert_eq!(pins["formal"]["ckHistorySha256"], stkcraft_mathlib4::CK_HISTORY_SHA256);
    assert_eq!(pins["formal"]["pckConstantsSha256"], stkcraft_mathlib4::PCK_CONSTANTS_SHA256);
    assert_eq!(pins["formal"]["binary64Sha256"], stkcraft_mathlib4::BINARY64_SHA256);
    assert_eq!(pins["formal"]["decimal64Sha256"], stkcraft_mathlib4::DECIMAL64_SHA256);
    assert_eq!(pins["formal"]["relativeSha256"], stkcraft_mathlib4::RELATIVE_SHA256);
    assert_eq!(pins["formal"]["osculatingSha256"], stkcraft_mathlib4::OSCULATING_SHA256);
    assert_eq!(pins["time"]["version"], "0.2.10");
    assert_eq!(pins["geometry"]["version"], "0.2.23");
    assert_eq!(pins["environment"]["version"], stkcraft_modules::environment::VERSION);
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
    // Git may already have checked out either document with CRLF. Adding
    // another CR to that input would manufacture a stale header.
    let zh = PLAN.replace("\r\n", "\n");
    let en = MIRROR.replace("\r\n", "\n");
    for primary in [&zh, &zh.replace('\n', "\r\n")] {
        for mirror in [&en, &en.replace('\n', "\r\n")] {
            let mut exported = Vec::new();
            write_plan(primary, mirror, None, &mut exported)?;
            assert_eq!(bytes, exported);
        }
    }
    Ok(())
}

#[test]
fn assembly_rejects_joint_revision_and_checksum_drift() -> Result<()> {
    let lock = include_str!("../../Cargo.lock");
    let pins = provider_pins(PLAN, MIRROR, lock)?;
    let stale = |doc: &str| doc.replace(stkcraft_modules::atmosphere::gfz::ID, "stale");
    let mut invalid = Vec::new();
    assert!(write_plan(&stale(PLAN), &stale(MIRROR), None, &mut invalid).is_err());
    assert!(invalid.is_empty());
    for name in ["time", "geometry", "environment", "formal", "safety"] {
        let revision = pins[name]["revision"].as_str().context("missing revision")?;
        let field = if name == "safety" { "referenceVersion" } else { "version" };
        let version = pins[name][field].as_str().context("missing release version")?;
        let pre = format!("{version}-rc.1");
        assert!(
            provider_pins(&PLAN.replacen(version, &pre, 1), &MIRROR.replacen(version, &pre, 1), lock).is_err(),
            "unreviewed prerelease in {name}"
        );
        let fake = "0".repeat(40);
        let mut bytes = Vec::new();
        let zh = PLAN.replace(revision, &fake);
        let en = MIRROR.replace(revision, &fake);
        assert_ne!(zh, PLAN);
        assert_ne!(en, MIRROR);
        assert!(write_plan(&zh, &en, None, &mut bytes).is_err(), "joint revision drift in {name}");
        assert!(bytes.is_empty());
        if matches!(name, "time" | "geometry") {
            let sum = pins[name]["packageSha256"].as_str().context("missing package checksum")?;
            let wrong = lock.replace(sum, &"0".repeat(64));
            assert_ne!(wrong, lock);
            assert!(provider_pins(PLAN, MIRROR, &wrong).is_err(), "changed package for {name}");
        }
    }
    Ok(())
}

#[test]
fn export_rejects_changes_to_either_force_record() {
    let mut bytes = Vec::new();
    for key in [
        stkcraft_modules::propagation::egm96::MODEL_ID,
        stkcraft_modules::propagation::egm96::SOURCE_SHA256,
        stkcraft_modules::propagation::egm96::SUBSET_SHA256,
    ]
    .into_iter()
    .chain(stkcraft_modules::propagation::lunisolar::PINS)
    {
        assert!(write_plan(&PLAN.replacen(key, "stale", 1), MIRROR, None, &mut bytes).is_err());
        assert!(write_plan(PLAN, &MIRROR.replacen(key, "stale", 1), None, &mut bytes).is_err());
        assert!(bytes.is_empty());
    }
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
    for drift in [MIRROR.replacen("0.2.23", "0.2.230", 1), MIRROR.replacen(stkcraft_modules::formal::REVISION, &"0".repeat(40), 1)] {
        assert!(write_plan(PLAN, &drift, None, &mut bytes).is_err());
        assert!(bytes.is_empty());
    }
    let wrong_lock = include_str!("../../Cargo.lock").replace(stkcraft_modules::formal::REVISION, &"0".repeat(40));
    assert!(provider_pins(PLAN, MIRROR, &wrong_lock).is_err());
    for bad in [&stale, &MIRROR.replace("| H1 | host | None |", "| H1 | host | private-marker |")] {
        assert!(write_plan(PLAN, bad, None, &mut bytes).is_err());
        assert!(bytes.is_empty());
    }
    assert!(write_plan(PLAN, MIRROR, None, &mut [0u8; 1][..]).is_err());
    write_plan(PLAN, MIRROR, None, &mut bytes)?;
    assert!(super::dispatch("assembly", &["--write".into()]).is_err());
    let logs = capture.0.lock().map_err(|_| anyhow::anyhow!("trace unavailable"))?;
    for function in ["xtask::module_assembly::items", "xtask::module_assembly::provider_pins", "xtask::module_assembly::write_plan"] {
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
    assert!(write_plan(PLAN, &edited, None, &mut bytes).is_err());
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
