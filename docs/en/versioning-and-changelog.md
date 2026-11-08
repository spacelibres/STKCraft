# Versioning and changelog (Versioning & Changelog)

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This document is the rule source for STKCraft version numbers, release identifiers, change records and release notes, written to the ArtCraft suite's unified version rules. Three conclusions first: **version has one source**; **the repository commits no CHANGELOG.md**; **each release's notes are generated from merged PRs and parity changes**. The purpose is not convenience but keeping version, release notes and code on the same commit and tag, avoiding a cumulative record that drifts.

Current state (2026-11-08): the root [Cargo.toml](../../Cargo.toml) `[workspace.package] version` exists with value `0.1.0`, and `cargo xtask version` prints it; `cargo xtask version set`, `cargo xtask release-notes`, `cargo xtask docs`, `cargo xtask progress`, the `release` flow and the release workflow remain **target**, delivered with M15/M16. This document therefore states both "rules" and "current state"; unimplemented capabilities are not written as available. Release operations, signing and checklist are in [releasing.md](releasing.md); docs, fonts and code format in [typography-and-style.md](typography-and-style.md); suite registration and file associations in [suite-integration.md](suite-integration.md); bilingual doc rules in [documentation.md](../documentation.md).

## Current state and delivery scope

| Item | Current | Target | Milestone |
|---|---|---|---|
| Single version source | implemented: root `Cargo.toml` `[workspace.package] version = "0.1.0"` | all crates inherit; `cargo xtask version` prints; `version set` changes | M0 / M16 |
| Release trigger | no release workflow, no GitHub Release | push `release` → all-platform signed artifacts → draft GitHub Release | M16 |
| Pre-release | none | `X.Y.Z-rc.N` + `workflow_dispatch` | M16 |
| Release notes | no generator | merged PRs + parity delta generate a skeleton, human-verified | M16 |
| `CHANGELOG.md` | absent | **stays absent**, never created for any version | permanent |
| Docs check | no `cargo xtask docs` | bilingual sets complete, status lines/revision history synced | M15 |
| parity delta | none | `git diff v<prev> v<this> -- docs/parity-checklist.md` | M16 |

## Single version source

- The only source is the root [Cargo.toml](../../Cargo.toml) `[workspace.package] version`. All workspace crates inherit with `version.workspace = true`, write no version in their own manifests; `Cargo.lock` is synchronized by Cargo and must not be hand-edited.
- `cargo xtask version` reads and prints the current version; scripts, CI and release flows call it only, never parsing docs or packaging scripts. `cargo xtask version set X.Y.Z[-pre]` (target) changes the root manifest, refreshes the lockfile, checks for leftover version literals and prints old and new values in one reviewable commit.
- Readers: About window, GUI/CLI `--version`, installer metadata, tag and Release name, control-channel `server.info` `appVersion`, MCP `serverInfo.version`. None of these copies the version.
- Build information is separate: release builds embed `STKCRAFT_BUILD_SHA` and `STKCRAFT_BUILD_DATE`; About shows "version + commit + date", e.g. `0.1.0 (commit abcdef0, 2026-11-08)`; build metadata does not enter the SemVer field or a package version such as `0.1.0+sha`.
- Forbidden: writing the current version in packaging scripts, workflows, README badges or document body; giving an individual crate its own version (mathlib's public-library version is an explicit exception below); hand-editing the version outside `version set`; changing the version after a tag is published.
- A version bump must be its own PR; the description states the target version, change categories and release-gate readiness; do not bump versions inside feature PRs.

## Version semantics

SemVer 0.x:

| Segment | Rule |
|---|---|
| `MAJOR` | fixed at `0` until V1.0.0; means CLI, control channel, MCP and file formats are not frozen |
| `MINOR` | new capabilities or scope (0.1 → 0.2 → …); backward-incompatible interface changes allowed, with upgrade notes in release notes |
| `PATCH` | bug and security fixes; does not change project schema, CLI interface or protocol fields |
| `-rc.N` | pre-release, verification only; N starts at 1 and increments per rebuild; never reused; dropped for the final release |

- **V0.1.0 definition** follows [docs-roadmap.md](docs-roadmap.md#v010-core-system-acceptance-gates): core system, full CCSDS, NAIF/SPICE kernels, user standards library, DeepSeek, mathlib and knowledge pack, read-only STK `.sc` import, time policy, English formal docs, version/fonts/format, suite registration and formal layer; 9 acceptance gates must all pass to be a release candidate.
- **0.x does not promise stable interfaces**, only "new versions open old projects"; V1.0.0 follows SemVer strictly. The version ladder (V0.2.0–V1.0.0) and increments are in [docs-roadmap.md](docs-roadmap.md); this document does not repeat numbers.
- **Versions are never reused**: never delete or move a published tag; never re-release the same version to fix a build issue. Abandoned RCs increment `rc.N`; a withdrawn final release gets a new PATCH, with the original Release and withdrawal note retained.
- The `Target: Ansys STK 13.1.0 (2026 R1 baseline)` line is a **benchmark**, not an STK version, nor a STKCraft version; they evolve independently.

## Release flow: main → release → draft

1. Features and fixes merge to `main` through PRs only; a release candidate starts after `cargo xtask ci` is green.
2. The release manager creates a version-bump PR: `cargo xtask version set X.Y.Z` (RC: `X.Y.Z-rc.N`), with target version, release-note category summary, docs/fonts/suite check status; merge after review.
3. When `main` CI is green, **fast-forward** `main` to `release` and push. `release` is protected, fast-forward only, no direct commits or feature PRs.
4. The push triggers the release workflow: build all-platform artifacts, sign/notarize, generate `SHA256SUMS.txt`, create/update a **draft** GitHub Release (named `STKCraft v<version>`, tag `v<version>`, pointing at the commit), and generate the release-notes skeleton.
5. The release manager checks artifacts, checksums, signing status and release notes, edits the draft and **publishes manually**. Agents do not create tags, Releases or publish.
6. RC: dispatch the release workflow on `release` with `version` input `X.Y.Z-rc.N`; artifacts are built and signed as usual, the draft is marked pre-release; increment N to rebuild. RCs do not enter the stable update channel and do not replace a final release.
7. Dispatch on non-`release` branches is a dry run: build unsigned artifacts only, no draft, no tag; record the run id in the release discussion.
8. Build failures are fixed forward: code fixes go into a new RC or PATCH; published tags and assets are immutable, only a new version with a withdrawal note is allowed.
9. Release gate: 9 acceptance gates, bilingual docs, font manifest, suite registration, signing keys and release-notes generation all satisfied; detailed steps in [releasing.md](releasing.md).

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
- Artifact contents: program, runtime resources, licences and notices only; no CCSDS PDFs, SPICE kernel binaries, user data/index, model weights or API keys; the repository holds no font files, fonts are embedded at build time via `CRAFT_FONTS_DIR`, and licences are copied with the package.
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

## No CHANGELOG.md

**The repository never commits a cumulative change record**: `CHANGELOG.md`, `CHANGES.md`, `HISTORY.md`, `NEWS.md`, `RELEASE_NOTES.md` are not created. Release notes exist only in the GitHub Release body, generated per version and frozen per version.

Reason: cumulative files conflict with parallel PRs, go stale, confuse user-visible changes with internal refactors, and readers cannot tell whether an entry belongs to the current version. Generating per tag from merged PRs is traceable to commits and release scope.

Release-note material has only four classes:

1. **Merged PRs**: PRs merged between the previous and current tag, grouped by labels into template sections; internal refactors, dependency upgrades and test-only changes are omitted unless they affect users.
2. **parity delta**: `git diff v<prev> v<this> -- docs/parity-checklist.md`, recording breadth, readiness or row additions/removals; numbers must match [target-app-parity.md](target-app-parity.md) labels.
3. **Optional release-notes fragments**: below, only for user-visible changes a PR title cannot express.
4. **Verification evidence**: CI runs, benchmark data, signing/notarization results, `SHA256SUMS.txt` verification command. "Met" without evidence is not written.

The generator (target) is `cargo xtask release-notes --from v<prev> --to v<this>`: reads git history and PR metadata, computes the parity diff, folds fragments, outputs a Markdown skeleton; no network, no invented entries; unclassifiable PRs are listed separately for human handling. The generator only produces a draft and **does not publish**.

Human review is done by the release manager and a second maintainer: check each item against PR/commit, verify links and numbers, rewrite internal wording for users, add upgrade/migration notes, ensure Security and Signing sections are non-empty. The owner does final confirmation before publish. **Forbidden**:

- writing release notes without PR/commit/diff evidence;
- publishing machine-translated release notes; a Chinese version, if provided, must be human-reviewed per [documentation.md](../documentation.md);
- publishing AI text without line-by-line verification (AI is only a rewriting draft; the person is accountable);
- copying incomprehensible PR titles as user explanations;
- omitting known defects, security fixes or signing status and writing only highlights;
- writing "coming soon", "industry-leading" or unscheduled dates;
- including user data, kernels, standards library, API keys or personal information.

## Release-notes template (8 sections)

The GitHub Release body has this fixed structure; apart from title and version information, the eight section names stay fixed, empty sections say "None", and **Security and Signing are always present**.

| Section | Content | Rules |
|---|---|---|
| Features | new user-visible capabilities | group by domain; include command ids or doc links; no internal refactors |
| Fixes | fixed user-visible defects | include issue/PR numbers; crashes, data corruption and security fixes first; include regression tests |
| Performance | measured performance changes | before/after, hardware or CI environment, method; unmeasured says "not measured", never targets as results |
| Docs | document additions and updates | list `docs/` and `docs/en/` entries; state bilingual status; link docs at the tag |
| Parity delta | parity number changes | cite the parity-checklist diff; state direction and definition; "no change" when unchanged |
| Known gaps | known defects, limits and unimplemented items | STK import limits, AI degradation scenarios, platform differences, uncovered standard clauses |
| Security | security fixes and data boundaries | coordinated disclosure per [SECURITY.md](SECURITY.md); no exploit details before a fix; if none, say "no known security fixes" |
| Signing | signing, notarization and verification | per-platform signed/unsigned/notarized status; `SHA256SUMS.txt` verification command; unsigned platforms explicitly marked |

The header must also include: version, release date, tag, commit SHA, STK benchmark baseline, upgrade/migration notes (schema or interface changes). Body language is English (public release language); a Chinese version, if provided, follows the documentation review flow; machine translation must not be published.

## Progress fragments and optional release-notes fragments

### RFC-0017 progress fragments

The progress log follows RFC-0017; fragments live in [docs/progress.d/](../progress.d/), format in [README](../progress.d/README.md):

- Each PR changing the progress log adds exactly one fragment named `<issue>-<branch-slug>.md`, containing one table row;
- PRs do not edit the [ROADMAP.md](ROADMAP.md) Progress log directly, avoiding parallel conflicts;
- CI rejects duplicate ids, empty files and malformed fragments; maintainers join with `cargo xtask progress --write` (target) and delete fragments;
- Before release, join fragments; release notes are written from the joined log and PR titles; archive merged fragments after release.

### Optional release-notes fragments

- Path `docs/release-notes.d/`, English, one fragment per PR, filename `<issue>-<branch-slug>.md`; content is a category line plus 1–3 user-visible bullet points, category one of the eight sections above.
- Used only when a PR title cannot express user impact; it is not a second changelog, does not accumulate, and is not stored per version.
- CI validates category, non-empty and duplicate ids; the generator folds only fragments in the current tag range; the release manager deletes merged fragments after release.

## 0.x compatibility and migration

There is more than one version surface; each is independent, and release notes must record them separately, never merging them into one number:

| Surface | Location/name | Rules |
|---|---|---|
| App version | `[workspace.package] version` | the SemVer 0.x here; About/CLI/installer/Release all read it |
| Project format | `manifest.json` `schemaVersion` (currently integer 1) | increments only on format changes; migration chain ships in MINOR; PATCH must not change |
| Writer info | `manifest.json` `appVersion`, `savedBy` | records the writer, not a compatibility decision input |
| Standards/data | `eopVersion`, `leapSecondVersion`, `ccsdsProfileVersion`, `kernelSet` | written into project and reports; kernels record SHA-256 and licence |
| Formulas/knowledge | `mathlibVersion`, `knowledgeVersion`, skills versions | knowledge-pack version mismatch refuses answers and asks for an upgrade |
| Interfaces | `apiVersion`, MCP protocol version, tool schemas | negotiated in control channel and MCP `initialize`; breaking changes noted in MINOR |
| Fonts | craft-fonts manifest hash and commit | fixed by release build, recorded in release notes |

0.x compatibility promises:

- **New versions open old projects.** Read through the registered migration chain (1→2→…), each step with fixtures and tests; migrate and atomically write the latest schema, leaving no half file; preserve unknown fields where possible, never silently drop.
- **Old versions reject new files.** A `schemaVersion` higher than the app's produces a diagnosable "saved by a newer version" error; no guessing, truncation or downgrade conversion; the original file stays unchanged.
- **MINOR may break interfaces but must include upgrade notes**: list command ids, CLI parameters, control-channel methods, MCP tools and project-schema changes; keep aliases for at least one MINOR where possible and mark deprecations in release notes.
- **PATCH must not change schema or interfaces**; security fixes may change defective behaviour but must state impact and fixed version.
- **No downgrade support**: old versions do not promise to open new files; keep the previous Release assets for rollback, but never silently replace.
- **Docs and release notes stay in sync**: any schema/interface change updates Chinese docs, English docs and migration notes in the same PR; release notes must include upgrade and rollback notes. Documentation rules in [documentation.md](../documentation.md).
- **Tests**: migration fixtures, version-too-new/too-old, corrupt files, unknown fields and atomic-write failure are covered in CI; an untested migration is not done. Project-format details in [file-format-parity.md](file-format-parity.md).

## Suite, fonts and unified format

- **Suite registration is a release gate.** launcher catalog `id`, `name`, `tagline`, brand colour, `repo`, `bundle`, `formerIds`, `kind`, `publisher` must match this document's app id; STKCraft registers as `Community`, and whether upstream lists it is up to the launcher; do not claim it is listed. File associations and `Launch{app,args}` semantics in [suite-integration.md](suite-integration.md).
- **Fonts come from `storytold/craft-fonts`.** No font files in this repository; at build time read the manifest via absolute `CRAFT_FONTS_DIR` (family/style/file/scripts/licence/SHA-256/source, eight fields); release builds set `CRAFT_FONTS_REQUIRED=1`, verify SHA-256 and copy the OFL licence; without fonts fall back to system fonts. Release notes record manifest hash, craft-fonts commit and embedded font licences. Details in [typography-and-style.md](typography-and-style.md).
- **Unified format.** Document status lines, Revision history, quantified tables, relative links and honest labels are defined by [typography-and-style.md](typography-and-style.md); code uses `rustfmt max_width=150`, `use_small_heuristics=Max` and clippy `-D warnings`, allows `unwrap` in tests, and forbids clock APIs that trap on WASM. Document-format and code-format checks are both release gates.
- The pre-release checklist runs these three together with the 9 acceptance gates; if any fails, do not publish.

## Acceptance criteria

1. `cargo xtask version` matches About, GUI/CLI `--version`, installer, tag and Release name; no second version literal in the repository.
2. Version bumps merge to `main` only via PR; `release` is fast-forward only; pushing produces signed artifacts, `SHA256SUMS.txt` and a draft Release; publishing is human.
3. RCs use `X.Y.Z-rc.N` and `workflow_dispatch`; RCs do not enter the stable channel; final releases get a separate version bump.
4. Artifact names follow `<app>-<version>-<platform>-<arch>.<ext>`; `SHA256SUMS.txt` covers all artifacts; unsigned Windows/macOS packages are not released.
5. app id is fixed at `io.stkcraft.app`; WiX UpgradeCode is fixed and upgrade/uninstall verified; four-platform file associations and read-only `.sc` import verified.
6. No `CHANGELOG.md`; release notes generated from merged PRs + parity delta with all eight sections; no hand-written, machine-translated or unverified AI text.
7. `docs/progress.d/` fragments work per RFC-0017; optional release-notes fragments pass CI; no leftovers after merging.
8. 0.x migrations have fixtures and tests; schema changes appear in release notes and bilingual docs; PATCH does not change schema.
9. Suite catalog, font manifest and format checks all pass, and release notes record font hashes and signing status.

## FAQ

- **Why no CHANGELOG.md?** Cumulative files conflict, go stale and mix user changes with internal refactors; generating per tag from merged PRs is more auditable and consistent with the ArtCraft suite.
- **Can I edit release notes directly?** Not repository files; provide facts via PR labels, PR descriptions or optional release-notes fragments, and the release manager assembles the draft.
- **When are RCs used?** For real-installer verification, signing/notarization rehearsal or pre-release acceptance; RCs do not replace final releases or enter the stable update channel.
- **How is a hotfix done?** Branch from `release`, bump PATCH, run the full release checklist; hotfixes must not change schema.
- **Can the app id change later?** It should not. Migration must retain former ids and settings migration; changing it breaks settings directories, file associations and the upgrade chain.
- **Can Chinese release notes be published?** Yes, but only after human review per [documentation.md](../documentation.md); machine translation must not be published.
- **Can release notes mention agents?** No. Commits and notes are attributed to people (house rule 15); release notes carry no agent attribution.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Rewrite: single version source and current state, 0.x semantics, main→release→draft and RC flow, artifact naming/SHA256SUMS/signing, app id and WiX UpgradeCode/file types, no CHANGELOG.md and PR+parity-delta generation, 8-section template and human review/prohibitions, RFC-0017 and optional fragments, 0.x compatibility and migration, suite/fonts/format references, acceptance and FAQ |
