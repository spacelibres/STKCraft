# Releasing STKCraft (releasing)

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This document describes STKCraft's version policy, release artifacts, signing and notarization, CI workflows, release notes, release checklist and rollback. CI calls `storytold/craft-common-actions` exclusively; this repository adds no jobs of its own (see [AGENTS.md](AGENTS.md)). The design phase has no GitHub Release, no `release` branch, no signing keys and no build artifacts; all flows are V0.1.0 targets, with keys and accounts provided by the owner. Licensing and distribution rules for the CCSDS library and SPICE kernels are in [ccsds-parity.md](ccsds-parity.md) and [ADR-0002](../adr/0002-ccsds-first-and-spice-kernels.md).

## Version policy

Use SemVer 0.x: `MAJOR.MINOR.PATCH`, pre-releases with `-rc.N`.

- `MAJOR` stays 0, meaning CLI, control channel, MCP tools and file formats are not frozen; V1.0.0 promises stable interfaces.
- `MINOR`: feature versions (0.1 → 0.2 → …), may include backward-incompatible interface changes; every MINOR must include upgrade notes.
- `PATCH`: bug and security fixes, no interface or file-format changes.
- Pre-release: `0.1.0-rc.1`, verification only, no file-format compatibility promise; marked pre-release when published.

**V0.1.0 definition**: core system C1–C14 delivered (including full CCSDS, NAIF/SPICE kernels, user standards library, DeepSeek, mathlib, knowledge/skills, read-only STK `.sc` import, time policy, English formal docs, version/fonts/format, suite registration and the formal layer); 9 acceptance-gate workflows pass on Windows, macOS and Linux; no panic/crash; SGP4 matches the reference implementation; startup < 2 s; 1,000 satellites × 7 days × 60 s SGP4 < 10 s (single 8-core machine); standards index and retrieval targets met, AI no-key/offline degradation reproducible, mathlib source/test/used_by complete, skills match CommandSpec, STK import reports per item and never writes back, leap-second policy boundary tests pass, English docs complete and human-reviewed, fonts and suite registration pass, formal layer `lake build` passes and 10–15 identities proved. Gate details in [roadmap.md](docs-roadmap.md#v010-core-system-acceptance-gates).

The version has one source: the root workspace package version. `cargo xtask version` prints it, `cargo xtask version set X.Y.Z[-pre]` changes it and syncs the lockfile; app/CLI `--version` and the About window read the same field, and release builds embed commit (`STKCRAFT_BUILD_SHA`) and build date (`STKCRAFT_BUILD_DATE`). Never write another version in packaging scripts.

File-format schema version is independent: `.stkcraft`'s `manifest.schemaVersion` is an integer, incremented only on format changes, with migration delivered in a MINOR. PATCH must not change schema; if it must, bump MINOR and provide migration/rollback notes.

0.x compatibility: scenario files guarantee "new versions open old files" (migration failures produce diagnosable errors and never damage originals); CLI/control-channel/MCP changes are listed in release notes; V1.0.0 follows SemVer strictly. The `Target: Ansys STK 13.1.0 (2026 R1 baseline)` line is the document benchmark, not an STK version; STKCraft versions evolve independently.

Changelog rules (ArtCraft, details in [versioning-and-changelog.md](../versioning-and-changelog.md)): **no committed CHANGELOG.md**. Release notes are generated from merged PRs plus the parity delta from `git diff v<prev> v<this> -- docs/parity-checklist.md`; the progress log uses RFC-0017 `docs/progress.d/` fragments. The changelog template is fixed as Features / Fixes / Performance / Docs / Parity delta / Known gaps / Security; hand-written or machine-translated release notes are forbidden, and unmeasured performance/accuracy must not be written as met.

## Release artifacts table

All filenames follow `stkcraft-<version>-<platform>-<arch>.<ext>` and go to `dist/release/`; each Release includes `SHA256SUMS.txt`. Application identity (planned): bundle/app id `io.stkcraft.app`, desktop executable `stkcraft`, CLI `stkcraft-cli`, Web app directory `apps/stkcraft-web`. Native project extension `.stkcraft` (own format); declare open-with support for `.tle`, `.oem`, `.sc` (open-with only, never hijack defaults).

| Platform | Architecture | Artifacts | Build environment | Signing |
|---|---|---|---|---|
| Windows 10/11 | x64 | `.msi` + portable `.zip` | windows-latest | Azure Trusted Signing (or owner-provided `.pfx`) |
| Windows 11 | arm64 | `.msi` + portable `.zip` | windows-latest cross-build; install/run verified on Windows 11 ARM | same as x64 |
| macOS 11+ | universal (Apple Silicon + Intel) | `.dmg` + CLI `.zip` | macos-15 | Developer ID signing + notarization + staple |
| Linux (glibc ≥ 2.35) | x86_64 | `.AppImage` (with `.zsync`), `.deb`, `.rpm`, `.tar.gz`, `.flatpak` | ubuntu-22.04 | unsigned; SHA256 + AppImage update info |
| Linux | aarch64 | `.AppImage`, `.deb`, `.rpm`, `.tar.gz` | ubuntu-22.04-arm | same as x86_64; V0.1.0 may ship tar.gz only |
| FreeBSD 14 | x86_64 | `.pkg` (tar structure, unpack to /usr/local) | FreeBSD 14.3 VM | unsigned; SHA256 |
| Web (WASM) | wasm32 | `stkcraft-web-<version>.zip` (static site) | ubuntu-latest | unsigned; HTTPS + SHA256 |
| All | — | `SHA256SUMS.txt` | release workflow aggregation | — |

Artifact conventions:

- Desktop packages contain both GUI and CLI executables; macOS CLI is a separate zip next to the dmg.
- Windows uses a static CRT, requiring no runtime installation; installer is dual-scope (current user default, admin all-users), Start Menu shortcut mandatory, desktop shortcut optional in the full installer UI.
- macOS dmg includes an `Applications` link; bundle id, minimum OS version and document types are unified in packaging metadata.
- Linux AppImage embeds zsync update info, published with `.zsync`; Flatpak repacks from the Linux tarball (no Rust recompilation) with a sandbox smoke test.
- FreeBSD builds in a VM and returns only `dist/release`; the `.pkg` manifest records dependencies (graphics driver loaded at runtime, falls back to 2D on failure).
- Web artifacts are pure static sites using relative URLs, openable under any subpath and in iframes; check for root-absolute paths on failure.
- Every artifact must run `--version`, print the version and exit without a window; packaging scripts smoke-test this.
- Do not commit large binaries to the main repository; test corpora go to the separate `stkcraft-corpus` repository.
- Release packages contain only program, runtime resources, licences and notices; no CCSDS PDFs, SPICE kernel binaries or test corpora. `SHA256SUMS.txt` covers release artifacts only.

### Local unsigned packaging scripts (`packaging/`)

`packaging/` provides two **local-build, unsigned, non-uploading** scripts for the release manager to inspect package contents or manually verify before triggering the shared release workflow. They create no tag/GitHub Release and touch no CI secrets; their packages are unsigned intermediates and must not be used as Release assets.

- **Windows portable zip**: `pwsh -File packaging/package-windows.ps1 -DryRun` only validates inputs and prints the plan; without `-DryRun` it builds `stkcraft`/`stkcraft-cli` into `dist/release/stkcraft-<version>-windows-<arch>.zip`.
- **Linux tar.gz**: `bash packaging/package-linux.sh --dry-run` only validates and prints; without `--dry-run` it produces `dist/release/stkcraft-<version>-linux-<arch>.tar.gz`.
- **Version and build info**: version is read only from root `Cargo.toml` `[workspace.package].version` (scripts write no version); build exports `STKCRAFT_BUILD_SHA`/`STKCRAFT_BUILD_DATE` (overridable by same-named env vars, otherwise `git rev-parse --short=12 HEAD` and UTC now) and writes commit/date into `BUILD-INFO.txt`.
- **Package content**: `stkcraft`, `stkcraft-cli`, `LICENSE-APACHE`, `LICENSE-MIT`, `NOTICE`, `README.md`, `BUILD-INFO.txt`; no CCSDS PDFs, SPICE kernels, fonts, user data, model weights or keys.
- **Failures**: any missing input or failed command exits non-zero with a reason; `-DryRun`/`--dry-run` builds and writes nothing; `-NoBuild`/`--no-build` reuses an already-built release binary. Requires the local Rust toolchain; Windows needs PowerShell 7+ (Windows PowerShell 5.1 also works), Linux needs bash, tar and sha256sum.

### Desktop, file-type and AppStream fragments (`packaging/linux`, `packaging/macos`, `packaging/windows`)

`packaging/` provides **desktop-entry, file-type and AppStream metadata fragments** for packaging wiring. They declare identity, associations and store metadata only, and **do not build, install, sign or create installers**, nor participate in current `cargo xtask ci`; cross-platform identity is app id `io.stkcraft.app`, display name `STKCraft`, desktop executable `stkcraft`.

| File | Platform/format | Content and limits |
|---|---|---|
| `packaging/linux/io.stkcraft.app.desktop` | Linux desktop entry (Desktop Entry 1.5) | `Exec=stkcraft %F`, `TryExec=stkcraft`, `StartupWMClass=io.stkcraft.app`, `Categories=Science;Engineering;Astronomy;`; `MimeType` below; icon references theme name `io.stkcraft.app`, no icon file committed |
| `packaging/linux/io.stkcraft.app.mime.xml` | Linux shared-mime-info | `application/x-stkcraft` (`*.stkcraft`, ZIP container), `text/x-tle`, `text/x-ccsds-oem`, `application/x-stk-sc` (directory); the latter three are open-with, `x-` names reviewed before release |
| `packaging/linux/io.stkcraft.app.metainfo.xml` | AppStream metainfo | `id=io.stkcraft.app`, `name=STKCraft`, summary, description, `launchable=io.stkcraft.app.desktop`, URLs (homepage/bugtracker/vcs), developer (STKCraft contributors), categories, provides (two binaries and four mediatypes), content_rating, releases (0.1.0); metadata licence CC0-1.0, project licence MIT OR Apache-2.0 |
| `packaging/macos/Info.plist` | macOS bundle fragment (`STKCraft.app`) | `CFBundleIdentifier=io.stkcraft.app`, `CFBundleName/DisplayName=STKCraft`, `CFBundleExecutable=stkcraft`; `.stkcraft` uses exported UTI `io.stkcraft.project` (`LSHandlerRank=Owner`), `.tle/.oem/.sc` use imported UTI `io.stkcraft.imported.*` (`Alternate`, no default hijack) |
| `packaging/windows/stkcraft.wxs` | WiX v4 fragment | fixed `UpgradeCode` (`791354AA-BCBE-4A40-B985-96B2C29C6F48`), Start Menu shortcut, `ProgId STKCraft.Project` for `.stkcraft`; `.tle/.oem/.sc` only in `OpenWithProgids`, never default handlers |

#### Conventions and limits

- **No duplicated versions.** macOS `$(STKCRAFT_VERSION)`/`$(STKCRAFT_BUILD_NUMBER)` and WiX `Product/Version` are injected at packaging time from `[workspace.package].version`; AppStream `<releases>` is release history appended by version and date (the 0.1.0 date is a placeholder, replaced at release); no "current version" variable in fragments.
- **No default hijacking.** `.stkcraft` is our own format and may be the default handler; `.tle`, `.oem`, `.sc` are open-with only, with default handlers decided by the user/system.
- **Icons and fonts.** Registration fragments reference icon theme names, MIME icon names and AppStream launchable, but the repository commits no icon, screenshot or font files; icons are drawn in code and installed by release builds, falling back to generic icons, and fonts fall back to system fonts (rules in [typography-and-style.md](../typography-and-style.md)). AppStream `screenshots` and brand assets stay empty until the owner provides compliant material.
- **Not wired, not complete.** Fragments are not yet wired into `packaging/package-*.sh`/`.ps1` or the shared release workflow; actual `.deb`/`.rpm`/`.dmg`/`.msi`/AppImage/Flatpak assembly, signing and notarization are unfinished. Until M16 wiring passes three-platform install verification, do not claim registration is effective.
- **Relationship with suite registration.** The launcher catalog row and read-only discovery follow [suite-integration.md](../suite-integration.md); these fragments provide only desktop entries, file types and store metadata, not the launcher protocol.

#### Install paths (wiring targets)

| Package/platform | Desktop entry | MIME | AppStream | Icons (build-generated, not committed) |
|---|---|---|---|---|
| Linux `.deb`/`.rpm`/`.tar.gz` | `/usr/share/applications/io.stkcraft.app.desktop` | `/usr/share/mime/packages/io.stkcraft.app.mime.xml`, `update-mime-database` after install | `/usr/share/metainfo/io.stkcraft.app.metainfo.xml` | `/usr/share/icons/hicolor/<size>/apps/io.stkcraft.app.png` and `.svg` |
| Linux AppImage | AppDir root `io.stkcraft.app.desktop` | AppDir `usr/share/mime/packages/` | AppDir `usr/share/metainfo/` | AppDir root `io.stkcraft.app.png` |
| Linux Flatpak | `/app/share/applications/` | `/app/share/mime/packages/` | `/app/share/metainfo/`, id must match Flatpak app id `io.stkcraft.app` | `/app/share/icons/hicolor/` |
| macOS `.app` | not applicable (Finder association declared by Info.plist) | not applicable | not applicable (platform store metadata outside V0.1.0) | `Contents/Resources/` |
| Windows MSI | Start Menu shortcut declared by WiX fragment | registry ProgId/OpenWithProgids (no MIME files) | not applicable | `ARPPRODUCTICON` referenced by product files |

#### Validation matrix

| Object | Command | Criterion |
|---|---|---|
| Linux desktop entry | `desktop-file-validate packaging/linux/io.stkcraft.app.desktop` | 0 errors; warnings recorded |
| Linux MIME | `xmllint --noout packaging/linux/io.stkcraft.app.mime.xml`; `update-mime-database` in a temporary XDG prefix then `xdg-mime query filetype sample.stkcraft` | valid XML; four extensions resolve to their types |
| AppStream | `appstreamcli validate --no-net packaging/linux/io.stkcraft.app.metainfo.xml` | 0 errors; warnings from missing screenshots/icons recorded in the checklist |
| macOS bundle | `plutil -lint packaging/macos/Info.plist`; after assembly spot-check `CFBundleIdentifier` and document types with `plutil -p` | valid syntax and keys |
| Windows MSI | `[xml]` parse; WiX v4 `wix build` preprocess/link; validate with ICE rules on Windows (`msival2` or WiX MSI validate, per release-environment tool version) | no ICE errors |
| Install smoke | after install `gtk-launch io.stkcraft.app` (or `gio launch ...`), desktop-menu launch, double-click four sample file types, re-run `appstreamcli validate` | launches, file types recognized, metadata still 0 errors |
| CI | packaging-lint (`storytold/craft-common-actions`) runs the Linux checks above | failure blocks merge |

#### Wiring steps (M16)

1. **Linux.** Packaging scripts (existing `package-linux.sh` and later deb/rpm/AppImage/Flatpak) stage the four files to fixed paths; deb/rpm postinst runs `update-mime-database` and `update-desktop-database`, failing loudly; AppImage uses AppDir layout; Flatpak manifest reuses files with app id fixed at `io.stkcraft.app`.
2. **macOS.** Replace version placeholders and assemble `Contents/Info.plist` at packaging time; document types and UTIs are declared in the plist, no extra registration.
3. **Windows.** `Product.wxs` imports `packaging/windows/stkcraft.wxs` with `ComponentRef`/`ComponentGroupRef`; fixed `UpgradeCode`; AppUserModelID set by the executable, not inferred by the MSI.
4. **CI.** packaging-lint adds `desktop-file-validate`, `xmllint`, `appstreamcli validate --no-net`; failure blocks; `wix`/plutil checks go to their platform jobs, never pretend to validate macOS files on Windows.
5. **Acceptance.** Release checklist step 11 expands to: AppStream id matches bundle id, `appstreamcli validate` 0 errors, desktop entry launches, four sample file types recognized; only after M16 wiring and three-platform install verification may release notes say "registration effective". Before wiring, fragment-level checks only.

#### Known gaps and open verification

- **Screenshots and brand assets.** AppStream `screenshots` (and optional `branding` colours/icons) are not provided: the repository commits no image assets; add owner-provided compliant material later. Until then AppStream validation warns about missing screenshots; record, never fabricate.
- **URLs and repository address.** `homepage`/`bugtracker`/`vcs-browser` use the tentative `stkcraft/stkcraft` repository (see open items in [suite-integration.md](../suite-integration.md)); replace all three URLs when the owner fixes the official repository.
- **MIME names.** `text/x-tle`, `text/x-ccsds-oem`, `application/x-stk-sc` are project declarations; review per freedesktop/IANA conventions before release.
- **AppStream spec version.** Fragments use new AppStream component syntax targeting appstreamcli; compatibility with older 0.16 readers is unmeasured.
- **releases dates.** The 0.1.0 `2026-11-08` is a design-date placeholder; replace with the real V0.1.0 release date and append later versions from release records.

## Specifications and kernel data

The CCSDS library and NAIF/SPICE kernels are **read-only reference data**, not distributed with installers or committed to the main repository:

- **Local standards library**: `docs/ccsds_standards/` has 496 PDFs, 524.9 MB, 244 document numbers, local read-only reference only; not in git, not in release packages. The repository commits only the index and statistics ([ccsds-standards.md](ccsds-standards.md)), SHA-256 manifest (`docs/ccsds-standards.sha256`) and adoption matrix ([ccsds-parity.md](ccsds-parity.md)).
- **Kernel data**: NAIF/SPICE kernels (SPK/BPC/PCK/FK/LSK/CK) are read-only data, not in release packages; users download from NAIF or use local/corpus copies. Kernel manifests record name, source, version/date, size, SHA-256, licence and attribution, provided with release notes; kernel binaries are not committed.
- **Licensing and attribution**: unmodified NAIF kernels may be redistributed with original attribution; modified kernels must be renamed with the modifier noted. This project does not distribute kernels, avoiding redistribution responsibility; CCSDS standard text is not copied or distributed, and documents cite only document numbers, titles and self-written summaries. Sources and licences are recorded in [ATTRIBUTION.md](../../ATTRIBUTION.md), [NOTICE](../../NOTICE) and [ADR-0002](../adr/0002-ccsds-first-and-spice-kernels.md).
- **Failure behaviour**: missing, corrupt, mismatched or checksum-failing kernels are refused with diagnosable errors, no crash; WASM loads no kernels by default (optional read-only small kernel ≤ 32 MiB, over-limit refused with desktop hint).
- **No downloads on the user's behalf**: installers and first start never silently download kernels or standards; features needing kernels explain how to obtain them.

## Standards library and AI data

The user standards library and AI assistant involve user data and networking; release flow must fix the boundaries:

- **Standards library not in packages**: default at user level (optionally project level), mounted read-only; the app records SHA-256, metadata, version and licence/redistribution flags, never modifying user files. The library, user documents and index never enter release packages, corpus repos or Release assets.
- **Licensing is the user's responsibility; the app records only**: import records licence and "redistributable/not redistributable"; not-redistributable material never enters export packages, report attachments, corpus or release artifacts. Citations give document id, version, hash and page only, never body text.
- **AI off by default, explicit consent**: first enable requires the user to confirm "what content will be sent to DeepSeek"; the API key lives in settings (owner-only 0600) or an environment variable, **never in scenario files, logs, release notes or installers**; one-click clear key and session. CI and release builds use a mock provider only, never the real DeepSeek API, and need no key.
- **No bundled model weights, no downloads**: no model weights in packages; no silent downloads of standards, kernels or models. Without a key/offline the AI panel clearly degrades; the standards library and validation still work.
- **AI never auto-executes**: AI only suggests commands (id + params); execution requires user confirmation on the normal command path; release verification covers "suggestions do not auto-execute" and "citations carry document id/version/hash".

## mathlib and knowledge/skills release

mathlib is a public library, knowledge/skills are system self-description data; both ship with versions and must be auditable:

- **mathlib public library**: pure Rust, MIT OR Apache-2.0; independent SemVer (0.x), version recorded in crate metadata and formula registry. Every public formula needs FormulaSpec (id, symbolic/LaTeX, algorithm source, assumptions/validity, I/O units, implementation path, public test vectors, used_by). Before release run `cargo xtask mathlib`: missing source/test/used_by fails; `docs/mathlib.md` must not drift. Publishing to crates.io or promoting to craft-libs is the owner's decision; once published, breaking changes bump MINOR with migration notes. Release notes record the mathlib version and formula-registry version.
- **knowledge pack and skills**: the pack has pack/schema versions; 12 object skills have ids/versions generated from CommandSpec and object schema; handwritten copies forbidden. Before release run `cargo xtask skills`, no drift allowed; MCP read-only resources carry versions. knowledge/skills are compiled into the binary, not distributed separately; separate distribution would need owner decision plus SHA-256, licence and install notes.
- **STK import limits and no write-back**: `.sc` is a scenario folder with no public schema; V0.1.0 only reads best-effort, grades fidelity and reports unknown/unsupported content item by item, **never writes back to STK files**, and promises no full fidelity. Release notes must state these limits and where the import report lives; `.sc` never enters save/export paths; tests/samples use synthetic scenario folders only, never real STK projects or products.
- **Licensing and provenance**: mathlib sources cite books/papers/standards without pasting text; knowledge/skills content comes from this repository's CommandSpecs/schemas/docs and copies no STK help text. Release notes and NOTICE record mathlib version and licence.

## English docs, fonts and suite registration

Release packages and gates must also cover documentation, fonts and suite identity:

- **English formal docs**: Chinese is the working language, English the release language; `docs/en/` mirrors formal docs, human-reviewed, terminology consistent. CI checks both sets complete, status lines/revision history synced, no missing pages/dead links; machine translation is draft only and must not be published. Release notes and in-package doc links point to English formal docs; Chinese docs ship with the repository.
- **Fonts from craft-fonts**: `storytold/craft-fonts` is an optional build input (`CRAFT_FONTS_DIR`), not a Cargo dependency; no font files in the repository. Release builds record the manifest (family/style/scripts/licence/SHA-256) and ship the OFL-1.1 licence; without fonts fall back to system fonts, never fail or crash. Fonts and licences are recorded in [ATTRIBUTION.md](../../ATTRIBUTION.md) and [NOTICE](../../NOTICE).
- **Suite registration**: STKCraft registers as an ArtCraft community member: launcher catalog entry (id/display name/tagline/brand colour/repo/bundle `io.stkcraft.app`), desktop entries, file types (`.stkcraft`, TLE, OEM, `.sc`; open-with only, no default hijack). V0.1.0 does read-only discovery and registration only; cross-app Launch{app,args}/interop is V0.2; only user-explicit launch, no auto-install/run, no data sent to other apps without consent. Desktop entries, MIME, AppStream metainfo, Info.plist and WiX fragments are in `packaging/` (not wired, unsigned); install paths, validation commands and M16 wiring are in [desktop, file types and AppStream fragments](#desktop-file-type-and-appstream-fragments-packaginglinux-packagingmacos-packagingwindows); verify with launcher catalog/registration checks before release.
- **Version compatibility**: launcher catalog and per-app compatibility declarations update with releases; bundle id fixed at `io.stkcraft.app`; WiX UpgradeCode and file-type registration stay stable.

## Formal-proof gate and Lean toolchain

- `stkcraft-formal` is the Lean 4 formal layer (pinned mathlib4 commit), development-time definitions and proofs only, **not in the product binary**; Lean sources are repository code but do not violate "native apps Rust only" because they do not enter the product; ADR-0007 records the exception.
- Before release, owner-run `cargo xtask lean`: `lake build` on pinned mathlib4, confirm 10–15 core identities proved and core FormulaSpecs' `lean`/`proofStatus` match the proof manifest; write results into the release checklist. Lean builds are not in shared CI (house rule 11); CI checks only `formal/` manifest and formula-reference consistency.
- **Do not bundle or link the Lean toolchain/runtime**: release and install packages contain no Lean, mathlib4, caches or proof artifacts; mathlib4 and Lean 4 are Apache-2.0, development-time proof tools only, pinned revision recorded in the `formal/` manifest and release notes.
- Honest boundary: prove only core identities (rotations/quaternions, coordinate transformations, Kepler-root uniqueness, ellipsoid, interval arithmetic, etc.), not the full SGP4/HPOP algorithms; unproved formulas are marked `unproved`, non-formalizable ones state why; release notes must not claim "all formulas formalized".

## Signing and notarization

Signing keys and certificates are **provided by the owner** and completed before V0.1.0. All keys live in the repository's `release` environment (deployable only from the `release` branch), not in organization/repository Actions secrets; missing keys do not fail the build but produce unsigned artifacts with a warning, yet **unsigned Windows/macOS packages must not be released**.

| Purpose | Key/account | Notes |
|---|---|---|
| macOS certificate | `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `KEYCHAIN_PASSWORD` | Developer ID Application certificate (base64 `.p12`), imported into a temporary keychain |
| macOS notarization | `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | `notarytool submit --wait`; notarize and staple app and dmg separately |
| Windows signing | `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_CERT_PROFILE` | prefer Azure Trusted Signing |
| Windows fallback | `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD` | signtool with owner-provided `.pfx`, SHA-256 + RFC 3161 timestamp |
| Static analysis | `SONAR_TOKEN` | sonarcloud workflow; skipped with warning if missing |

Process and verification:

- macOS signs inside-out (executable → app → dmg), hardened runtime and secure timestamps, no `--deep`. After notarization verify `codesign --verify --strict`, `stapler validate`, `spctl -a -vvv`. Notarization failure blocks release.
- Windows signs both exes, then builds the MSI with WiX and signs the MSI; verify `signtool verify /pa /v` and publisher name. arm64 uses the same signing logic as x64.
- Linux, FreeBSD and Web are not code-signed; use `SHA256SUMS.txt` and HTTPS; AppImage zsync allows incremental updates only from official Releases.
- Signing is "either complete or explicitly missing": each signing job states signed/unsigned in the summary; a `::warning::` about missing keys means that platform must not be released.
- Owner preparation: apply/renew Developer ID and Azure certificates; create the `release` environment and branch rules; add the repository to a runner group if using large runners; confirm the Apple notarization account works.

## CI workflows

All workflows call `storytold/craft-common-actions` (@main, using its inputs and secrets); this repository adds no jobs. If a shared workflow lacks a capability, open an issue in craft-common-actions, do not add a new job here. The local equivalent is `cargo xtask ci`.

| Shared workflow | Trigger | Purpose | STKCraft notes |
|---|---|---|---|
| ci | push main, PRs | fmt, clippy `-D warnings`, tests (numerical regression, leap-second boundaries, CCSDS conformance, mathlib sources/regression, skills drift, standards index and AI mock/degradation), bilingual doc mirror checks, formal reference consistency, layers, wasm, assets, parity, i18n-report | any failure blocks merge; PRs failing `cargo fmt` are fixed by the author |
| release | push release, manual dispatch | build all artifacts, refresh contributor stats (refresh-contributors), create/update **draft** GitHub Release | only `release` deploys the signing environment; dispatch on other branches is a dry run |
| freebsd | manual, release call | boot FreeBSD 14.3 VM, build and test, produce `.pkg` | no official FreeBSD runner; return `dist/release` only |
| nix | PRs, optional release | flake check and dev-environment build | reproducibility; no signing in nix |
| windows-arm64 | release call, manual | build arm64 and install/run/uninstall on Windows 11 ARM | cross-build then real-machine verification; failure blocks arm64 artifacts |
| packaging-lint | packaging/workflow changes | actionlint, shellcheck, PowerShell parse, desktop/AppStream/Flatpak checks | do not change CI; packaging scripts only |
| sonarcloud | push main, PRs | static analysis and coverage | needs `SONAR_TOKEN`; warning, not blocking (fix before V0.1.0) |

Branch and release model:

- `main` merges only through PRs; `release` is maintained by release-managers and org admins, with no direct development.
- Version bumps happen on a branch (`cargo xtask version set`), merge to `main`, and after CI is green fast-forward `main` to `release` and push to trigger the release workflow.
- Manual test builds: dispatch the release workflow on `release` with a `version` input (e.g. `0.1.0-rc.1`); dispatch on other branches builds unsigned artifacts only, no draft.
- Release gate: `cargo xtask ci` green, 9 acceptance-gate evidence complete, mathlib/formula source and skills validation pass, formal-proof gate passes, STK import fidelity report and no-write-back confirmed, standards/AI degradation verified, English docs and fonts/suite registration checks pass, signing keys complete, release notes reviewed. STK oracle measurements are not in CI and are recorded by the owner; real DeepSeek requests are not in CI either.

## Release notes and RFC-0017 fragments

Release notes serve users and maintainers and must be checkable:

- Title and one-sentence positioning; version and release date; STK baseline (Ansys STK 13.1.0, 2026 R1).
- New capabilities, fixes, known issues and gaps; file-format schema changes and migration; CLI/control-channel/MCP interface changes.
- Verification: three-platform 9-gate results, CCSDS conformance and kernel results, mathlib/skills validation, formal-proof results (proved count, pinned mathlib4 revision), standards index and AI degradation, leap-second boundary tests, English docs and fonts/suite registration, kernel manifest and SHA-256 (if applicable), signing/notarization status, `SHA256SUMS.txt` verification method.
- Data/privacy: AI off by default, send scope, key storage and clearing; standards read-only and not-redistributable flags; this release contains no user data, kernels or model weights.
- Audit info: mathlib and formula-registry versions, knowledge pack and skills versions, time-policy version (CGPM-2026 freeze), font manifest and suite registration versions, STK `.sc` import fidelity grades and limits.
- Proof info: formal-layer identity list, proved/unproved/not-formalizable counts, pinned mathlib4 revision, `cargo xtask lean` result; do not claim the full SGP4/HPOP algorithms are proved.
- Docs and fonts: English formal doc links and review status; font source (craft-fonts) and OFL licence; Chinese working docs are not release documentation.
- Parity delta: if [parity-checklist.md](parity-checklist.md) or [target-app-parity.md](target-app-parity.md) changes, give the delta with measured/target labels; unmeasured accuracy/performance is not "met".
- Contributors: point to the About window and [contributors.md](../contributors.md); do not list names here.

RFC-0017 progress fragments live in `docs/progress.d/` (format in [docs/progress.d/README.md](../progress.d/README.md)): one fragment per PR, filename `<issue>-<branch-slug>.md`, one progress-log line; PRs do not edit the [ROADMAP.md](ROADMAP.md) progress log directly. At release, maintainers run `cargo xtask progress --write` to join fragments and write release notes from the joined log and PR titles; delete merged fragments afterwards. CI rejects duplicate ids, empty files and malformed fragments.

Hard rules for release notes: no "generated by an agent" attribution (house rule 15); no exaggeration ("industry-leading", "coming soon" forbidden); no unplanned dates; known defects must be stated, not just highlights.

## Release checklist

The release manager executes in order; agents do not create `release` branches, tags or GitHub Releases — the release action is human.

1. Version bump: on a branch run `cargo xtask version set X.Y.Z` (pre-release adds `-rc.N`), open a PR, review, merge to `main`; wait for green CI.
2. Acceptance-gate evidence: check the 9 workflows' command output, screenshots, commits and dates on Windows/macOS/Linux; check startup < 2 s, SGP4 reference tests, 1,000 satellites × 7 days × 60 s < 10 s records.
3. CCSDS/NAIF conformance: run the CCSDS conformance suite and kernel regression (SPK/PCK/FK/LSK/CK/meta); record pass/skip/failure reasons; failure blocks release.
4. Numerical and mathlib regression: check SGP4, coordinates and access regression; run `cargo xtask mathlib`, confirm every public formula has source/test/used_by and `docs/mathlib.md` has no drift.
5. Formal-proof gate: owner runs `cargo xtask lean`, confirms `lake build` on pinned mathlib4, 10–15 identities proved, and FormulaSpec `lean`/`proofStatus` consistent with the manifest; confirm release packages contain no Lean toolchain/runtime; record results in the checklist.
6. Project format and knowledge/skills: check STK `.sc` import per-item fidelity report and no-write-back; confirm `.stkcraft` round trips; run `cargo xtask skills` to confirm 12 object skills have no drift; record knowledge pack and skills versions.
7. Time policy: run leap-second boundary tests (historical leap seconds, 2027-05-19/20, no 23:59:60 after freeze), confirm CCSDS time codes/ADM/TDM/NAIF LSK use the frozen table; a hard-coded algorithm blocks release.
8. Standards library and AI degradation: import sample standards, check hashes/index/version/licence flags; verify clear degradation, no outbound content, and no auto-execution of suggestions in no-key/offline/wrong-key scenarios.
9. English docs: run `cargo xtask docs`, confirm `docs/en/` matches Chinese one-to-one, status lines/revision history synced, no missing pages/dead links; confirm human review sign-off; machine-translated drafts must not be published.
10. Fonts and format: confirm no font files in the repository, release build records craft-fonts manifest and OFL licence; system fallback without fonts; status-line/table/naming checks pass.
11. Suite registration: confirm launcher catalog entry, desktop entries and file types (`.stkcraft`/TLE/OEM/`.sc`) are correct; run `appstreamcli validate --no-net packaging/linux/io.stkcraft.app.metainfo.xml` and confirm AppStream id matches bundle id with 0 errors; fragments are in `packaging/` (fragment-level checks until wired); read-only discovery works; cross-app calls disabled (V0.2).
12. Package-content check: confirm packages contain no CCSDS PDFs, SPICE kernel binaries, user data/index, model weights, font files or API keys; `SHA256SUMS.txt` covers release artifacts only.
13. Keys and permissions: confirm signing secrets, `release` environment and branch rules, sonarcloud token; confirm CI and packaging environments have no DeepSeek API key.
14. Release-notes draft: generated from merged PRs and `docs/progress.d/` fragments with parity delta; fixed template (Features/Fixes/Performance/Docs/Parity delta/Known gaps/Security); confirm no hand-written CHANGELOG.md and no machine translation.
15. Trigger build: fast-forward `main` to `release` and push, triggering the release workflow; record run id.
16. Wait for all green: all jobs pass; check every `::warning::`; any "unsigned" warning means that platform must not be released.
17. Verify macOS: download dmg, `spctl -a -vvv -t install` shows Notarized Developer ID; app opens without Gatekeeper; run acceptance-gate workflow 1 and verify standards import, AI no-key degradation, STK import sample, font fallback.
18. Verify Windows: `signtool verify /pa /v` passes; install, double-click `.stkcraft`, `stkcraft --version`, `stkcraft-cli --version`, uninstall; repeat on arm64 hardware.
19. Verify Linux/FreeBSD/Web: `sha256sum -c`; install AppImage and deb/rpm once; unpack FreeBSD `.pkg` and run the CLI; extract Web zip, serve locally, open in a WebGPU browser; confirm Web requests no kernels, standards read-only small library, no STK folder import, AI no network.
20. Check the draft Release: tag points to the release commit, artifacts complete, filenames follow rules, `SHA256SUMS.txt` covers all artifacts, package-content/degradation/import/docs/fonts/suite records in place.
21. Owner spot check (optional but recommended): compare numerical output with STK 13.1.0 on the same scenario, record differences; add to [target-app-parity.md](target-app-parity.md) within 7 days.
22. Publish: publish the draft on GitHub; mark rc as pre-release; never overwrite that version after publishing.
23. Post-release updates: ROADMAP progress log, [roadmap.md](docs-roadmap.md) revision history, [hardware-parity.md](hardware-parity.md) status columns, [target-app-parity.md](target-app-parity.md) measured numbers; sync English docs/revision history; archive fragments.
24. Announcement and observation: announce only published facts and upgrade notes; observe crash/install/data-corruption/privacy reports for 14 days and enter rollback judgement.

## Rollback and hotfix

Rollback triggers (any one): high install failure rate, startup crash, scenario data corruption, signing/notarization failure, systematic numerical errors in propagation/coordinates/access, wrong leap-second policy (23:59:60 after freeze or wrong offset), wrong formula source/test or skills inconsistent with commands, STK import writes back/corrupts user files, missing English docs or accidentally published machine translation, font licence/fallback errors, wrong suite registration, formal-proof status inconsistent with reality, licensing/compliance issues, AI key leakage or standards sent without consent, release package containing user data/kernels/standards library. After release, do not "patch over" the same version.

- **Withdrawal**: the owner decides whether to mark a Release withdrawn or delete assets; published tags are never overwritten. Release notes remain with a withdrawal note pointing to the last usable version. Packages containing standards library/kernels/user data, AI key leakage, wrong kernel-manifest checksums, mathlib source errors or STK import write-back are handled as withdrawals and fixed first.
- **Hotfix**: branch from `release`, bump PATCH (e.g. 0.1.1), run the full checklist (signing, notarization, install/uninstall verification equally mandatory), publish a new PATCH; a hotfix must not change file-format schema.
- **Roll back to previous version**: keep previous artifact links and SHA256; users download the older version from Releases; if the older version is also broken, follow hotfix flow; never "silently replace".
- **Serious security issue**: follow [SECURITY.md](SECURITY.md); if needed, withdraw artifacts, announce, then fix; never hide impact scope.
- **Rollback verification**: after withdrawal/hotfix, re-run affected acceptance workflows and performance baselines; write cause, affected versions and fix version into release notes and the stability group in [gaps.md](gaps.md).
- **Postmortem**: record trigger conditions, detection method, response time and improvements; improvements enter the next MINOR work list, not "pay attention later".

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | minor | Added AppStream metainfo fragment (`packaging/linux/io.stkcraft.app.metainfo.xml`: id/name/summary/description/categories/urls/developer/provides/releases 0.1.0); releasing adds install paths, desktop/MIME/AppStream/WiX validation matrix, M16 wiring steps and known gaps |
| 2026-11-08 | minor | Added desktop and file-type registration fragments (Linux desktop/MIME, macOS Info.plist, Windows WiX fragment; app id `io.stkcraft.app`, display name `STKCraft`, `.stkcraft`/`.tle`/`.oem`/`.sc`; no build, no signing) with validation and limits |
| 2026-11-08 | minor | Added local unsigned packaging scripts in packaging/ (Windows portable zip, Linux tar.gz; version and SHA/date injection, dry-run, error handling); release artifact table adds usage notes |
| 2026-11-08 | minor | Sixth-round design update: added "formal-proof gate and Lean toolchain" (stkcraft-formal/pinned mathlib4, owner-run cargo xtask lean, no bundled Lean runtime, no toolchain in packages, honest boundary); release gate 9 acceptance + formal-proof gate; checklist expanded to 24 steps; rollback adds proof-status mismatch |
| 2026-11-08 | minor | Fifth-round design update: version/changelog rules (no CHANGELOG.md, release notes from merged PRs + parity delta, fixed template); added "English docs, fonts and suite registration" (docs/en human review and CI gate, craft-fonts/OFL/no committed fonts, launcher catalog/desktop entries/file types, read-only discovery and no auto-launch); release gate 8 acceptance + docs/fonts/suite checks; checklist expanded to 23 steps |
| 2026-11-08 | minor | Fifth-round design update: added "mathlib and knowledge/skills release" (public library independent SemVer, FormulaSpec source gate, skills generation validation, knowledge-pack version, STK import limits and no write-back); release gate 7 acceptance + mathlib/skills/STK import verification; checklist expanded to 19 steps; rollback adds formula errors and STK write-back |
| 2026-11-08 | minor | Third-round design update: added "standards library and AI data" (library/user data not in packages, licence and not-redistributable flags, AI key/consent, no bundled models or downloads); release gate 6 acceptance + standards/AI degradation verification; checklist expanded to 18 steps; rollback adds privacy and accidental user-data inclusion |
| 2026-11-08 | minor | Second-round design update: added "specifications and kernel data" (local standards library and SPICE kernels not in release packages, kernel manifest/checksums/licence attribution, failure behaviour); CCSDS conformance and package-content checks added to the 17-step release checklist; CI test items and release notes add conformance results |
| 2026-11-08 | major | Review revision: STK baseline changed to 13.1.0 (2026 R1); bundle id changed to io.stkcraft.app; contributor stats refreshed by the refresh-contributors workflow |
| 2026-11-08 | major | Initial version: SemVer 0.x and V0.1.0 definition, release artifact table (Windows x64/arm64, macOS universal, Linux, FreeBSD pkg, Web WASM), signing/notarization (owner-provided keys), shared CI workflows (ci/release/freebsd/nix/windows-arm64/packaging-lint/sonarcloud), RFC-0017 fragments, 15-step release checklist, rollback and hotfix |