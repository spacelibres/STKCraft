> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# Fonts and unified format (typography-and-style)

STKCraft's visuals and documents follow the ArtCraft/Craft unified rules: fonts come from `storytold/craft-fonts` as an optional build input, font files are not committed; icons are drawn in code; colours and type sizes come only from `theme::Tokens`; documents share a unified status line, heading hierarchy, tables, code fences and revision history; code uses unified rustfmt/clippy configuration. V0.1.0 font integration and format unification are in M16 (30–50 agent-hours), with L12 fonts 8–12 and L13 format checks 3–5; V0.1.0 remaining **1,260–1,950 agent-hours**, full parity remaining **3,840–5,890** ([gaps.md](gaps.md)). Font rendering, type sizes and contrast figures here are `target` or `estimated`, none measured.

Related: layers and UI shell in [architecture.md](architecture.md); document language and English mirror in [documentation.md](../documentation.md); versioning, release notes and naming in [versioning-and-changelog.md](../versioning-and-changelog.md); UI acceptance in [ui-parity.md](ui-parity.md); localization rules in [localization-parity.md](localization-parity.md); suite brand colours and icons in [suite-integration.md](suite-integration.md).

## Font source and licensing

- **The only source is `storytold/craft-fonts`.** Font files, `OFL.txt` and manifests live in that repository; the STKCraft repository **contains no font files**, and `cargo xtask assets` rejects stray `.ttf`/`.otf`/`.woff2`.
- **Licence is OFL-1.1.** Fonts may be embedded and redistributed, but each embedded font's licence text must ship with the artifact; Reserved Font Names may not be used for modified versions. Font licences are recorded in [ATTRIBUTION.md](../../ATTRIBUTION.md) and the release package's `licenses/`; the code itself remains MIT OR Apache-2.0.
- **Not a Cargo dependency.** Do not reference craft-fonts via `[dependencies]` or a git dependency (Cargo resolves dependencies for all builds, breaking offline/mirror builds); use only the build-time environment variable `CRAFT_FONTS_DIR`.
- **Optional input.** Without `CRAFT_FONTS_DIR` the app must build, test and run; when set, fonts listed in the manifest are embedded. Release builds check out a pinned craft-fonts commit and set `CRAFT_FONTS_REQUIRED=1` to avoid "quietly missing fonts".

### Manifest format (8 fields)

`fonts/manifest.txt` is the default font list; `fonts/latin-manifest.txt` is an optional Latin display-font catalogue (16 families / 51 faces, about 19.5 MiB; consumers may filter Adobe fonts); `fonts/simplified-chinese-manifest.txt` is a **native-only** optional Simplified Chinese supplement (must not enter the wasm allowlist). All three share one format, one font per line, fields separated by ` | `:

| # | Field | Meaning |
|---:|---|---|
| 1 | `family` | font family name, must match the spelling used at load time |
| 2 | `style` | `Regular` / `Bold` / `Italic` / `Variable`, etc. |
| 3 | `file` | path relative to the craft-fonts repository root |
| 4 | `scripts` | ISO 15924 script tags, comma-separated (e.g. `Hans,Latn`, `Jpan`) |
| 5 | `licence` | SPDX licence; fonts use `OFL-1.1` |
| 6 | `licenceFile` | licence file path relative to the repository root |
| 7 | `sha256` | font-file SHA-256, verified at build time |
| 8 | `source` | upstream source URL at the pinned commit |

The default manifest covers Japanese, Korean, Hebrew, Devanagari and UI-symbol fallbacks; Simplified Chinese entries are a **native-only** optional input (e.g. LXGW WenKai Lite), not in the default set, not in `FONTS`/`embed`, and not in any wasm allowlist. Font coverage falls back per character and does not promise unified Chinese typography, nor does it mean static UI labels become Chinese.

### Build integration and fallback

- `build.rs` reads `CRAFT_FONTS_DIR` (must be an **absolute path**) → parses the manifest → verifies SHA-256 → generates the embedding table; with `CRAFT_FONTS_REQUIRED=1`, missing directory/manifest/file or hash mismatch fails the build; otherwise it emits `cargo::warning` and continues.
- The embedding table always exists (empty when not enabled); calling code must run with an empty table; do not turn "no fonts" into a compile error via `cfg`.
- **System fallback.** When fonts are not embedded or lack glyphs, fall back to the system font stack; fallback failure must produce a readable hint (missing glyph/box), never silently blank. Chinese UI on native platforms prefers the craft-fonts Simplified Chinese optional rows, then system CJK fonts; WASM loads no system fonts and embeds no large CJK fonts, so Chinese on Web degrades to English or a missing-glyph hint (`target`, pending measurement).
- **The WASM allowlist must be explicit.** Do not embed the whole manifest or Noto CJK in Web builds; each consumer lists a family/style allowlist and the build script verifies required entries (missing entries fail with `CRAFT_FONTS_REQUIRED=1`).
- **Release.** The release workflow checks out the pinned craft-fonts commit, sets `CRAFT_FONTS_DIR` and `CRAFT_FONTS_REQUIRED=1`, copies each embedded font's `OFL.txt` into the release package's licence directory, and writes the manifest hash and commit into release notes.
- **CJK strategy.** Native: optional Simplified Chinese rows + system CJK fallback; missing fonts show "Chinese font not installed", not boxes as the default experience. Web: embedded fonts only, explicitly no Chinese typography promise; if support is added later, evaluate size/licence separately, not promised in V0.1.0.

## Type sizes, line heights and weights

Font families follow Craft: **Archivo** (620 weight, 118% width) for headings and display text; **Inter** for body text (400/500/600); **Geist Mono** for labels, buttons, numbers, hashes and monospaced data (400/500/700). Sizes and line heights live in `theme::Tokens`/`theme.rs`; never hard-code them in panels.

| Use | Family/weight | Size (target) | Line height | Notes |
|---|---|---:|---:|---|
| Page title | Archivo 620 / 118% | 32 | 1.15 | one per window/page |
| Sheet title | Archivo 620 | 26 | 1.2 | dialogs/large cards |
| Dialog title | Archivo 620 | 22 | 1.25 | not duplicated with window title |
| Section title | Inter 600 | 18 | 1.3 | panel grouping |
| Body | Inter 400 | 14 | 1.5 | table cells may drop to 13 |
| Secondary text | Inter 400 | 12 | 1.4 | hints, status, units |
| Label/HUD | Geist Mono 500, all caps | 11 | 1.2, tracking 0.15 em | group labels, badges |
| Button | Geist Mono 700, all caps | 11 | 1.2, tracking 0.12 em | control height 34 px |
| Monospaced data | Geist Mono 400/500 | 13 | 1.35 | hashes, commands, code |

- Control height (buttons, inputs, filter cells) is 34 px; spacing baseline 8 px (`item_spacing` 8×6), panel padding 24 px.
- Line heights are fixed by use: body 1.5, tables 1.35, headings 1.15–1.3; do not compress line height "to fit".
- Variable fonts set weights explicitly by axis (e.g. Inter 400/500/600, Archivo 620, Geist Mono 700), never relying on default instances.
- Chinese/English mixed text uses the same sizes and line heights; language switching must not change layout semantics, and buttons/headers reserve width for the longest language.

## Numbers, tables and charts

- **Tabular numerals.** All numeric, time and coordinate columns enable tabular figures (`tnum`); table and chart-axis numbers must align and not jump because `1` and `8` have different widths.
- **Right alignment.** Numeric columns and their headers are right-aligned; text columns left-aligned; units go in headers (`Height (km)`), not repeated per cell.
- **Fixed decimals.** Each column uses the scenario/report fixed decimal places; never mix 1-digit and 4-digit in one column; scientific notation is `1.234e-05`.
- **Signs and separators.** UI uses U+2212 minus; CSV/TXT export uses ASCII `-`; data tables have no thousands separators by default and exports carry none; angle, unit and time formats follow [localization-parity.md](localization-parity.md), independent of UI language.
- **Hashes and identifiers.** SHA-256, document numbers, formula ids, command ids, crate names and DOI/URLs use monospace and must not wrap mid-token; when showing the first 12 hash characters, say "first 12".
- **Chart annotation.** Axis labels 11–12 px, legends 11 px, data labels 11 px; units in axis titles; annotations must not cover data points, wrap/leader when out of canvas; never encode by colour alone (also line style/marker); status colours never carry meaning alone.
- **Export.** PNG needs real fonts; SVG prefers embedded font subsets or converting text to paths (licence must be confirmed); when fonts are missing, mark `fontFallback` in the export report, never deform silently.

## Icons and brand colours

- **All icons drawn in code.** In `crates/ui-egui/src/icons.rs`, on 16/20/24 px grids, 1.5 px strokes, using `currentColor`, adapting to light/dark themes; no icon fonts, third-party icon packs or SVG icon files.
- **Original and clean-room.** Do not copy vendor icons, textures, fonts or screenshots; Earth and star fields are procedural by default; app icons and wordmarks are original project marks, licences recorded in [ATTRIBUTION.md](../../ATTRIBUTION.md).
- **Brand colour.** STKCraft's suite brand colour initial value is `#0B6F88` (from the README badge primary colour, `target`, confirmed by the owner and contrast-checked before registration), used only for launcher cards, app icons and external identity; **not for status colours** and not replacing the UI accent token.
- **Theme tokens are the only source.** Colours come only from `theme::Tokens`, used by name; no literals in panels. Baseline (Craft series, target):

| token | Light | Dark | Use |
|---|---|---|---|
| `bg` | `#F2F1EE` | `#121316` | page/card background |
| `sunken` | `#E9E8E4` | `#060607` | wells, hover, badge background |
| `ink` | `#101014` | `#F2F1EE` | body text |
| `inkStrong` | `#000000` | `#FFFFFF` | headings |
| `muted` / `faint` | ink 62% / 42% | ink 60% / 38% | secondary/tertiary text |
| `line` / `lineStrong` | ink 16% / 40% | ink 15% / 40% | thin/strong separators |
| `accent` | `#2D81FF` | `#2D81FF` | primary buttons, selection |
| `accentInk` | `#1659C4` | `#74AAFF` | links, icons |
| `good` / `warn` / `bad` | `#0A7563` / `#8A5800` / `#B3261E` | `#3FD6B8` / `#FFC14D` / `#FF6259` | status (with icon/text) |

- Text/background contrast: body ≥ 4.5:1, large text ≥ 3:1; status colours must also have an icon or text; theme switching must not change data semantics. craft-extensions themes may only map to these named tokens and must re-check contrast (see [suite-integration.md](suite-integration.md)).

## Unified document format

All formal documents under `docs/` follow one shape:

1. **Status line.** The first line is `> **Last reviewed:** YYYY-MM-DD · **Last updated:** YYYY-MM-DD · **Change:** major|minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）`; ISO 8601 dates; `Target` is the document benchmark, not the STK version.
2. **Heading hierarchy.** One `#` title per document; `##` chapters, `###` sections; no level jumps (no `###` directly under `#`); headings are unnumbered and linked by anchors.
3. **Tables.** Must have a header and separator row; column widths fit content; no hard line breaks in cells; numeric columns right-aligned, text left-aligned; one table does not mix two unit systems.
4. **Code fences.** Specify a language (`text`, `json`, `bash`, `toml`); commands and paths in inline code; do not paste standard/help text or large implementation code.
5. **Links.** Relative links only, resolving to repository files; section anchors use heading text; no internal research reports, research directories or local absolute paths.
6. **Status labels.** Unmeasured capabilities are `target`, estimates `estimated`, measurements `measured`, unverifiable accuracy `unverified`; never write target as achieved.
7. **Naming.** Repository/binary/package names lowercase (`stkcraft`, `stkcraft-cli`); display name CamelCase (`STKCraft`); app/bundle id reverse-DNS (`io.stkcraft.app`); document filenames lowercase kebab-case; extension `.stkcraft`. Identifiers are not translated.
8. **Bilingual docs.** Root documents are Simplified Chinese (owner working language); `docs/en/` is the English formal mirror for submission and release; identifiers, status-line field names and command ids stay English; status lines and Revision history stay in sync; machine translation is a draft only and must be human-reviewed before publication (see [documentation.md](../documentation.md)).
9. **Revision history.** The final section is always `## Revision history`, table columns `Date | Change | Summary`; `major` for first versions/structural rewrites, `minor` for content updates; never delete history rows.
10. **No unfinished markers.** No unfinished markers, placeholder text or blank TODOs; undecided content becomes an explicit open-verification item or risk.

## Code format

- **rustfmt.** `rustfmt.toml`: `max_width = 150`, `use_small_heuristics = "Max"`; `cargo fmt --all --check` is CI's first step.
- **clippy.** `cargo clippy --all-targets -- -D warnings`; `clippy.toml` allows `unwrap`/`expect`/`panic`/indexing in tests (`allow-*-in-tests = true`), `cognitive-complexity-threshold = 30`; non-test code remains under production lints.
- **Never disable safety rules.** Every production crate root keeps `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]` and `unsafe_code = "forbid"`; never delete lints for format checks.
- **WASM.** `cargo xtask wasm` must pass; do not use clock APIs that trap on wasm (use the platform abstraction layer); file/process/OS code uses `cfg(not(target_arch = "wasm32"))`.
- **Naming and commands.** Command ids are dotted lowercase (`scenario.new`, `propagate.compute`); crate names lowercase-hyphenated; public APIs have doc comments; comments explain "why", not "what".
- **Generated artifacts.** The mathlib catalogue, skills, knowledge pack and font embedding table are generated; hand edits are rejected by gates; do not commit a hand-written CHANGELOG.md; release notes are generated from merged PRs plus parity delta (see [versioning-and-changelog.md](../versioning-and-changelog.md)).
- **CI.** `cargo xtask ci` runs fmt, clippy, tests, assets, layers, wasm, parity; documentation checks (`cargo xtask docs`) and format checks (`cargo xtask style --check`, `target`) are wired before V0.1.0.

## Checks and acceptance

| Check | Content | Failure handling |
|---|---|---|
| FMT-01 | `cargo fmt --all --check` | blocks merge |
| FMT-02 | clippy `-D warnings`, deny lints not removed | blocks merge |
| FMT-03 | status line present and correctly formatted; Revision history last | blocks merge |
| FMT-04 | no heading jumps, one H1 per page; tables have headers and alignment | blocks merge |
| FMT-05 | code fences have languages; relative links resolve; no internal research references | blocks merge |
| FMT-06 | naming rules (repository/binary/display name/app id/extension) | blocks merge |
| FMT-07 | Chinese/English docs paired, status lines and revision history synced (M15) | blocks merge |
| FMT-08 | no font binaries in the repository; manifest hash and `CRAFT_FONTS_DIR` validation pass | blocks merge/release gate |
| FMT-09 | contrast and theme-token checks (UI screenshots/automation) | manual review before release |
| FMT-10 | all icons code-drawn, no third-party icon assets | blocks merge |

**Acceptance (V0.1.0, target):** builds and runs without fonts, UI readable; with craft-fonts, Chinese/English render per manifest and missing glyphs produce hints; all colours/sizes come from tokens; documentation format checks have 0 failures; release build sets `CRAFT_FONTS_REQUIRED=1` and ships font licences; screenshots and exports have no font-induced layout errors (verified on Windows/macOS/Linux; Web records degradation).

## Relationships with other documents

- [ui-parity.md](ui-parity.md): UI structure, panels and interaction acceptance; this document defines fonts, colours, icons and text specifications only.
- [localization-parity.md](localization-parity.md): language matrix, glossary, date/number/unit rules; this document's fonts and typography are their display layer.
- [documentation.md](../documentation.md): bilingual docs, review and CI checks; this document defines document format rules.
- [versioning-and-changelog.md](../versioning-and-changelog.md): versioning, release notes and naming; code-format and generated-artifact rules here are consistent.
- [suite-integration.md](suite-integration.md): suite brand colours, icons and catalog display; token and brand-colour boundaries here are consistent.
- [ATTRIBUTION.md](../../ATTRIBUTION.md): licence records for fonts, icons and other assets.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: craft-fonts optional input and manifest/OFL/fallback/CJK strategy, type sizes and line heights, tabular numerals and table/chart annotation, code-drawn icons and brand colour, theme tokens, unified document format and bilingual docs, rustfmt/clippy and CI checks, acceptance criteria |
