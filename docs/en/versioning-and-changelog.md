# Versioning and changelog

> **Last reviewed:** 2026-12-28 · **Last updated:** 2026-12-28 · **Change:** minor · **Status:** active owner policy

On 2026-11-09 the owner required the smallest component for every internal iteration, the middle for intermediate milestones and the first for major versions, with a changelog every time. This supersedes prohibitions on committed changelogs, bugfix-only PATCH and separate version-only PRs. See the [project plan](project-plan.md).

## Single version source

Root `Cargo.toml` workspace.package.version is the product version source. Workspace crates inherit it; the application, CLI, control channel and MCP use build versions. Changelog versions index history rather than configure builds. Commit/date, schemaVersion, knowledge versions and kernel hashes are independent metadata.

## Three-component semantics

| Component | Trigger | Example and reset |
|---|---|---|
| PATCH, third | Every completed and verified internal iteration: features, fixes, refactors, docs, tests or tooling; not each save or tool call | `0.1.5 → 0.1.6` |
| MINOR, middle | An intermediate delivery passes phase acceptance and an explicit increment decision | `0.1.9 → 0.2.0`; reset PATCH |
| MAJOR, first | Major scope, architecture or compatibility commitments establish an accepted baseline | `0.9.12 → 1.0.0`; reset MINOR/PATCH |

File counts never determine MINOR/MAJOR automatically. Do not downgrade, renumber or reuse recorded/published versions. Continue the existing sequence rather than reset to `0.0.0`. Internal PATCH may contain new capabilities or migrated format changes; incompatibilities require explicit changelog/interface documentation and migration tests. A small version cannot hide them. Product 0.x remains under development without an external stable-interface promise.

Use `X.Y.Z-rc.N` only for explicit release candidates, with positive N. Advance/finalize RCs with version set; ordinary bump requires a stable-form version. Internal increments and publication are separate.

## Per-iteration procedure

1. Run `git fetch origin`, branch from the latest `origin/main` and run `cargo xtask version remote-check`; define delivery and acceptance; read the current version without declaring checks passed early.
2. Reproduce regressions, implement and perform focused validation.
3. Prepend the next version to CHANGELOG.md and docs/en/CHANGELOG.md with changes, actual validation, limits and migration effects; no empty shells or placeholders.
4. Run `cargo xtask version bump patch`. Use minor/major after an explicit milestone decision; use set for a specific candidate. Tooling checks bilingual records first, edits the manifest and refreshes Cargo.lock offline, restoring both files on failure.
5. Run `cargo xtask changelog --check`, `cargo xtask ci` and relevant real WASM/GPU/numerical/file checks. Report only executed results; CI now includes real WASM compilation and generated knowledge/skills drift checks; unavailable STK oracle measurements remain separate.
6. Review code/docs/version/changelog together and commit after validation. Main still changes through PRs. Internal increments create no tags, Releases or uploads automatically.

```text
cargo xtask version
cargo xtask version bump patch
cargo xtask version bump minor
cargo xtask version bump major
cargo xtask version set 0.2.0-rc.1
cargo xtask changelog --check
cargo xtask version remote-check
```

Version/log commands, wasm compilation and skills checking are implemented. Knowledge outputs must be regenerated before checks when source documents change. Progress/release-notes aggregation and STK parity oracle measurement remain unavailable; consult actual execution and the project plan.

## Changelog contract

Use `## [X.Y.Z] - YYYY-MM-DD`, newest first. Both languages must have the same ordered versions/dates; each version appears once, with nonempty Changes and Validation bullets. Section headings are shared, while prose is Chinese/English respectively.

```markdown
## [0.1.6] - 2026-11-09

### Changes

- Concrete behavior and user impact.

### Validation

- Commands actually run and results; state checks not run.

### Limitations

- Known limits, unfinished scope and compatibility/migration effects.
```

The guard checks record presence, versions/dates, order, duplicates, required sections and placeholders. It does not replace semantic review or prove claims true. Every iteration must actually increment its version and update records; static CI matching does not prove historical per-commit compliance. Retrospective entries identify source commits, recording date and missing evidence; never invent tests or releases.

Progress fragments are parallel work inputs, not substitutes for version changelogs. Unimplemented joining/validation remains target scope. Preserve existing fragments.

## Publication and compatibility

Publication remains human-approved. Main uses PRs; release branches, signing/notarization, checksums and artifacts follow [releasing.md](releasing.md). Unimplemented shared release automation remains a target. External release notes summarize verified changelogs, merged PRs and measured parity deltas with human review; never publish unreviewed translation or unverified prose.

Project schemaVersion is independent: increment only for format changes; as requested by the owner, reject old and too-new schemas, preserve originals on failure, and test these cases. PATCH does not inherently establish compatibility; record interface/file/unit/numerical changes explicitly. Formula/knowledge/skill versions retain their provenance and drift requirements; product increments do not replace checks.

## Retained release and identity contracts

The following are long-term packaging contracts, not evidence of completed platform acceptance.

## Artifacts, checksums and signing

Artifact naming is `<app>-<version>-<platform>-<arch>.<ext>`, written to `dist/release/`; app/platform/arch use lowercase identifiers, and `-rc.N` is kept in the filename.

| Platform | Architecture | Example artifacts |
|---|---|---|
| Windows | x64 / arm64 | `stkcraft-0.1.0-windows-x64.msi`, `stkcraft-0.1.0-windows-arm64.zip` |
| macOS | universal | `stkcraft-0.1.0-macos-universal.dmg`; CLI also `stkcraft-cli-0.1.0-macos-universal.zip` |
| Linux | x86_64 / aarch64 | `stkcraft-0.1.0-linux-x86_64.AppImage`, `.deb`, `.rpm`, `.tar.gz`, `.flatpak` |
| FreeBSD | x86_64 | `stkcraft-0.1.0-freebsd-x86_64.pkg` |
| Web | wasm32 | `stkcraft-web-0.1.0.zip` (Web is a separate static site; filename omits platform/arch segments) |

- Each Release has one `SHA256SUMS.txt` covering release artifacts only, not source, test corpora, standards library or kernels. Verify with `sha256sum -c SHA256SUMS.txt` on Linux/macOS, `Get-FileHash` or `certutil -hashfile` on Windows; put the command in the release notes' Signing section.
- `SHA256SUMS.txt` is a Release asset, not placed inside installers (that would create checksum self-reference).
- Signing status is stated per platform: macOS Developer ID signing, notarization and staple; Windows Azure Trusted Signing or owner-provided certificate; Linux/FreeBSD/Web are not code-signed and rely on SHA256 + HTTPS. **Unsigned Windows/macOS packages must not be released**; builds with missing signatures are clearly marked in release notes.
- Artifact contents: program, runtime resources, licences and notices only; no CCSDS PDFs, SPICE kernel binaries, user data/index, model weights or API keys; the repository holds no font files, fonts are read externally at runtime via `CRAFT_FONTS_DIR`, and licences are copied with the package.
- Reproducibility record: tag commit, Rust toolchain version, `Cargo.lock` hash, font manifest hash and craft-fonts commit go into release notes; the binary can print the same commit at startup.

## App identity, WiX UpgradeCode and file-type registration

### app id / bundle id

- **STKCraft's final app id is `io.stkcraft.app`.** ArtCraft official apps use `ai.storyteller.<app>`; STKCraft is currently a **community app** using its own reverse-domain namespace and not occupying the Storyteller namespace. If accepted as official later, migration is the owner's decision with former ids retained; not pre-judged here.
- Community apps may bring their own bundle id but must satisfy: reverse domain, domain owned by the app party, globally unique, never changed after release, never reused for another app. On rename/migration, record old ids in launcher catalog `formerIds`/`formerNames`/`formerBundles`; install detection and settings migration use them.
- All platforms use the same id: macOS `CFBundleIdentifier`, Windows AppUserModelID, Linux desktop file `io.stkcraft.app.desktop` and AppStream `io.stkcraft.app.metainfo.xml`, Flatpak app id, launcher catalog `bundle`. The id contains no version.
- Fixed naming: display name `STKCraft`; repository and GUI binary `stkcraft`; CLI `stkcraft-cli`; native extension `.stkcraft`; UTI `io.stkcraft.project`; MIME `application/x-stkcraft`; Windows ProgId `STKCraft.Project`. Identifier case/spelling never changes with language or version.

### WiX UpgradeCode

- Windows installers use a **fixed UpgradeCode**: one GUID per architecture family (x64, arm64), generated once in M16, stored as a packaging constant and test-verified, **never regenerated for any version**. Regeneration breaks the upgrade chain and creates side-by-side installs.
- `ProductCode` is regenerated per version; `MajorUpgrade` blocks downgrades, with same-version repair policy stated in packaging config. Component GUIDs are stable per component and do not reorder across versions; uninstall must remove files, shortcuts, registry entries and file associations written by this product.
- Install scope: current user by default, admin can install all users; Start Menu shortcut mandatory, desktop shortcut optional. RC MSI `ProductVersion` can express only three numeric parts, so RCs are not stable upgrade baselines; final releases use a new ProductCode while upgrade decisions still use UpgradeCode and version comparison.
- Acceptance: upgrade from previous final, same-version repair, uninstall+reinstall, once each for x64/arm64; after install `stkcraft --version` and `stkcraft-cli --version` exit normally without a window.

### File-type registration

| Extension | Association | Platform registration | Rules |
|---|---|---|---|
| `.stkcraft` | default (own format) | macOS `UTExportedTypeDeclarations` + `CFBundleDocumentTypes`; Windows ProgId + Extension; Linux MIME XML + desktop | open triggers `scenario.open`; ZIP container; corrupt files fail cleanly |
| `.tle` | open-with (not default) | platform OpenWith / `LSHandlerRank=Alternate` | read-only import, do not hijack other tools' defaults |
| `.oem` | open-with (not default) | same | CCSDS OEM; no copied standard text |
| `.sc` | open-with (not default) | same | STK scenario-folder entry; V0.1.0 read-only import with per-item report, never write back |

- Register only this product's own types; do not register generic `.txt`, `.csv`, `.json`; do not change other apps' default associations.
- Package icons (code-drawn or original assets); file-type icons never copy Ansys/AGI material; uninstall removes registration.
- Suite consistency: launcher catalog and desktop entries use the same app id and extension set; launcher `Launch{app,args}` passes file paths to argv unchanged, with STKCraft as the launched side.
- Acceptance: install on four platforms, double-click `.stkcraft` opens the correct document; `.sc` goes through import with a per-item fidelity report; deliberately corrupt files produce diagnosable errors without crashing; uninstall removes associations.

## Parallel lines and duplicate versions

- Only one main line advances the product version at a time. A parallel line does not advance the main-line version itself; parallel work takes the next PATCH version when it is merged into the main line.
- Versions already used twice are not rewritten or renumbered: the main-line changelog gains a record that names the parallel line, its date range and the duplicated version range.
- From 2026-12-12 to 2026-12-13 the parallel line `codex/solar-system-overview` recorded 0.1.56–0.1.90, whose content and dates differ from the main-line records with the same numbers. That line is kept as the branch `archive/solar-system-overview`, explained in changelog 0.1.111; its features are merged into main later one by one through pull requests, each with a new PATCH version.
- Archive lines are named `archive/<name>`, are read-only and never advance the version.

## Public repository and authorship

- The public repository is `spacelibres/STKCraft`. main is a protected branch: changes arrive only through pull requests, and force pushes and deletion are refused.
- Public commits use a GitHub noreply address, never a personal address. Before the first publication on 2026-12-18 the author addresses were rewritten, which changed every commit id; commit ids in earlier changelog records (for example "source commit") refer to the commits before the rewrite and cannot be found in the public repository. SHA-256 file hashes are unaffected.
- Internal PATCH versions create no tag or Release; formal releases still need separate human approval as described above.
- The required check on main is the shared CI's `gate / gate (ubuntu-24.04)`; a pull request whose check fails cannot be merged.

## GitHub is the single version line

- `main` in GitHub `spacelibres/STKCraft` is the only product version line. Local `main` only tracks `origin/main` and is fast-forwarded after each merge; it never advances on its own.
- Each iteration branches from a freshly fetched `origin/main`; its version is GitHub `main`'s next PATCH (or a decided MINOR/MAJOR); one version per pull request; numbers already used on GitHub or in an open pull request are never reused.
- Run `cargo xtask version remote-check [<ref>]` before committing and merging. It reads the manifest and both changelogs from one fetched Git tree, defaulting to `origin/main`. Keep the same version or advance one step. Only an advance adds one version record. Preserve the full historical text and dates in both languages, allowing LF and CRLF. Preambles can evolve. Record corrections in a new version. Shared CI stays unchanged.
- `cargo xtask changelog --check` and `cargo xtask assembly` share the plan review check. Mark each section with one `- P… · text` entry for the current revision. Use `- P… · YYYY-MM-DD · text` in Changes. All four entries must belong to the same product version in both languages. See the [assembly standard](module-assembly.md) for review and replay requirements.
- On 2026-12-18 the local repository was aligned with this rule: local `main` points at GitHub `main` (0.1.112), local branches equal to GitHub or already merged were deleted, and the local solar-system line points at GitHub `archive/solar-system-overview`; every old reference is kept as a local backup reference, and no public history was rewritten.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-28 | minor | Preserve both historical logs and bind the plan revision to four review sections |
| 2026-12-18 | minor | GitHub `main` as the single version line, `version remote-check` and local alignment, the required check on main; parallel lines and duplicate versions (the 0.1.56–0.1.90 parallel line archived and explained in 0.1.111); public repository, protected main, noreply authorship and rewritten commit ids |
| 2026-11-09 | major | Owner-defined iteration/intermediate/major semantics; per-iteration bilingual changelogs, real version tooling with rollback and separate publication |
| 2026-11-08 | major | Rewrite: single version source and current state, 0.x semantics, main→release→draft and RC flow, artifact naming/SHA256SUMS/signing, app id and WiX UpgradeCode/file types, no CHANGELOG.md and PR+parity-delta generation, 8-section template and human review/prohibitions, RFC-0017 and optional fragments, 0.x compatibility and migration, suite/fonts/format references, acceptance and FAQ |
