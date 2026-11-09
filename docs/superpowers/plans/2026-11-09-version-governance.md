# Version and documentation governance implementation plan

> **For agentic workers:** Use executing-plans to implement these tasks in order. The owner approved foundation unification before feature expansion on 2026-11-09.

**Goal:** Make each verified internal iteration traceable to one product version and a committed changelog, and establish an evidence-based project plan.

**Architecture:** Keep the workspace package version authoritative. An isolated xtask module owns version parsing, controlled mutation and bilingual changelog validation. Business-domain refactoring follows the separate project plan after its prerequisites pass.

**Tech stack:** Rust, Cargo, semver, toml_edit, Markdown. Existing semver and toml_edit packages permit MIT OR Apache-2.0; no runtime or GUI dependency changes.

## Global constraints

- MAJOR = major product milestone; MINOR = intermediate acceptance milestone; PATCH = every verified internal iteration, including features, fixes, refactors and documentation.
- Preserve existing versions; continue with the next patch. Internal iteration is independent of publication.
- Maintain CHANGELOG.md and docs/en/CHANGELOG.md in the same commit as the version and changes.
- Keep scenario schema versions independent; retain backward-read migrations and numerical evidence.
- No remote, publishing, release, CI workflow, user asset or scenario changes.
- Preserve the existing native and WASM builds. Report actual checks and known architectural violations.

## Task 1: Version and changelog guard

**Files:** create xtask/src/versioning.rs; modify xtask/src/main.rs (including CLI dispatcher regressions), xtask/Cargo.toml and Cargo.toml.

**Interfaces:** `versioning::run(root: &Path, args: &[String]) -> Result<(), String>` and `versioning::check(root: &Path) -> Result<(), String>`. These are developer tools, not mission commands.

- [x] Write subprocess regressions for silently accepted invalid `version set`, `version bump` and changelog options.
- [x] Run the initial CLI integration tests; confirm three assertion failures before implementing. During native CI, Cargo relinking the running xtask binary caused a Windows sharing violation. Preserve these behavioral cases as direct tests of the extracted production dispatcher, avoiding the integration binary target.
- [x] Implement real TOML/SemVer parsing, patch/minor/major increments with checked arithmetic, monotonic set, and rejection of build metadata. Limit prereleases to `rc.N`.
- [x] Before mutation require both changelogs to have matching ordered version/date headings, with the target version first and nonempty Changes/Validation sections. Reject placeholders and empty records.
- [x] Preserve unrelated TOML content and restore manifest/lockfile if offline lock refresh fails. Do not create tags or publish.
- [x] Unit-test invalid versions, overflow, downgrade/reuse, malformed or duplicate histories, language drift, empty sections and failed refresh rollback using synthetic files.
- [x] Add `changelog --check` to the existing `xtask ci` command; leave workflow files unchanged.

CLI contract examples:

```text
cargo xtask version
cargo xtask version bump patch
cargo xtask version bump minor
cargo xtask version bump major
cargo xtask version set 0.2.0-rc.1
cargo xtask changelog --check
```

## Task 2: One documentation policy and project plan

**Files:** CHANGELOG.md; docs/en/CHANGELOG.md; docs/project-plan.md and its English mirror; docs/versioning-and-changelog.md and its mirror; repository instructions, README, architecture, roadmap, gaps, release, typography and progress process references.

- [x] Write the global module ownership, keep/migrate/retire decisions and dependency-ordered acceptance gates from inspected source definitions.
- [x] Distinguish implemented code, tested evidence, design targets and unsupported scope. Retain historical estimates as historical rather than treating them as current measurements.
- [x] Replace active prohibitions on changelogs and patch-only-for-bugfix rules. Preserve historical revision entries with a superseding revision.
- [x] Backfill only versions established by git history; label retrospective records and incomplete evidence. Do not invent earlier patch releases.
- [x] Document per-iteration procedure and separation of internal logs, progress fragments and human-reviewed publication notes.

## Task 3: Verify and commit

- [x] Prepare the next internal changelog entry, then run `cargo xtask version bump patch` to update manifest and Cargo.lock.
- [x] Run unit and CLI regressions, `cargo xtask changelog --check`, `cargo xtask docs`, `cargo xtask ci` and native/WASM checks appropriate to the change.
- [x] Search active policy text for contradictions; review the diff, preserve user data and commit the verified iteration.
- [x] Report the plan, version, commit, exact verification and remaining architectural work.

This plan delivers governance and an executable sequencing decision. It does not claim completion of all planned domain migrations.

## Execution record

Delivered as internal iteration 0.1.6. Full local CI: 543 passed, 7 ignored. Render/UI WASM checks, native GUI/CLI builds, actual CLI negative/positive smoke checks and key documentation link checks passed. The generated mathlib catalog checker now accepts CRLF while still rejecting content drift, with a regression observed failing before the fix. CLI regression cases moved to the actual production dispatcher to avoid relinking the running Windows executable during workspace tests.

Known architectural findings G03–G08 remain tracked in project-plan.md; this governance iteration does not claim to have completed those domain migrations. The final commit identity is available from git history and the delivery message.
