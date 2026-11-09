# Localization parity (localization-parity)

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This document records STKCraft's UI language matrix, i18n mechanism, glossary, date/number/unit rules and localization effort. Localization is one of ten assessment dimensions (weight 2%, V0.1.0 target 3%, see [target-app-parity.md](target-app-parity.md)). The 3% is **target depth**, not string coverage; V0.1.0 commits only to English as source language and a first Simplified Chinese batch, so language count and format-localization depth are limited and the dimension score is low. Scoring details are in [target-app-parity.md](target-app-parity.md); this file gives the matrix, mechanism and acceptance definitions only, and does not recompute the dimension score.

The design phase has no string catalog and no language switching; all ratios are `estimated`, all capabilities `target`. V0.1.0 also requires Chinese working documents and English formal documents, craft-fonts and unified typography; details in [documentation.md](../documentation.md) and [typography-and-style.md](../typography-and-style.md).

## STK 13.1.0 UI languages

Public material (Ansys/AGI release notes, STK help portal, installation guides, product pages) shows the STK desktop UI is **mainly English**; this round's research found no official 13.1.0 UI language-pack list, multilingual UI declaration or language-switch instructions. The default assumption is therefore "STK 13.1.0 UI is mainly English".

Uncertainties that must be labelled:

- **Unverified.** After installing STK 13.1.0 on the owner machine, check black-box: whether Edit › Preferences has a UI-language item; whether the installation directory has `languages`/`lang` resource directories (directories and filenames only, never contents); whether the Help menu offers language switching; whether shortcuts carry language parameters.
- Ansys product-line installation guides mention some products installing language packs through a `languagesettings` mechanism; that does not mean the STK desktop app has a localized UI and is not evidence of STK multilingual support.
- The STK help documentation has a multilingual portal; help-document language ≠ application UI language and is not evidence of UI multilingual support.
- If black-box checks find N UI languages in STK 13.1.0, this file's matrix and the "localization 3%" target must be re-estimated, and the planner must notify the Lead to update the dimension table in [target-app-parity.md](target-app-parity.md). Before verification, do not claim "STK is English only" or "STK supports multiple languages".

Parity meaning: if STK is indeed mainly English, STKCraft's English source language already covers "UI language"; Simplified Chinese is an **addition beyond STK**, not a catch-up item. Hence the low localization weight (2%) and the conservative V0.1.0 target of 3%; this judgement changes with verification.

## STKCraft language matrix

The first batch has only two languages: English (source) and Simplified Chinese. Others are 0% in V0.1.0, ordered by demand after V0.3.0 and completed version by version before V1.0.0. Percentages are UI string coverage for that language (`estimated`), not translation quality.

| Language | Code | V0.1.0 | V1.0.0 target | Translation/review | Status |
|---|---|---|---:|---|---|
| English | en-US | source language (100%) | source language | maintainers write directly | designing |
| Simplified Chinese | zh-Hans | core UI paths ≈ 70% (estimated) | 100% UI + key docs | machine first draft + human revision + native review | designing |
| Traditional Chinese | zh-Hant | 0% | 100% UI | human (may adapt zh-Hans) | not started |
| Japanese | ja | 0% | 100% UI | human + native review | not started |
| Korean | ko | 0% | 100% UI | human + native review | not started |
| German | de | 0% | 100% UI | human + native review | not started |
| French | fr | 0% | 100% UI | human + native review | not started |
| Spanish | es | 0% | 100% UI | human + native review | not started |
| Russian | ru | 0% | 100% UI | human + native review | not started |
| Portuguese (Brazil) | pt-BR | 0% | 100% UI | human + native review | not started |
| Arabic | ar | 0% | decide after evaluation (RTL) | human + native review | not started |

Notes:

- "core UI paths ≈ 70%" means menus, dialogs, panels, command labels, error messages and report titles traversed by the 9 acceptance-gate workflows (including CCSDS/kernels, standards/AI, formula library and knowledge/skills panels); non-core dialogs, help text and full terminology explanations fall back to English. Missing-key English fallback is not a failure but must be visible in `cargo xtask i18n-report`.
- Traditional Chinese, Japanese and Korean do not automatically gain support because "they are all CJK"; glyphs, wording and typography differ and need separate translation and review.
- Arabic involves RTL (right-to-left) layout and text shaping; explicitly not in V0.1.0; evaluate cost before V1.0.0 and then decide whether to include it.
- Language count is not a KPI. V0.1.0's value is "English usable + Chinese usable + extensible mechanism", not "supports 12 languages".

### AI and standards-library UI coverage

The V0.1.0 standards-library and AI UIs are user-visible copy and must enter the catalog, not be scattered English literals. Main surfaces:

- **Standards panel**: import wizard (file selection, format explanation, licence/redistribution flags), index status (indexed/indexing/failed), metadata (document id, version, SHA-256, source, pages, text-layer status), search and results, delete/rebuild confirmations.
- **AI panel**: first-enable consent dialog (send scope, privacy statement, local search still available after refusal), provider/endpoint/model settings, API-key input (masked, settings only), session and clear, citation display (document id/version/hash/page), degradation hints (no key, offline, timeout, rate limit), suggested-command confirm button and "AI never auto-executes" notice.
- **Settings and errors**: AI toggle, network proxy, standards directory, permission/read-only errors, PDF without a text layer, oversized files, not-redistributable material hints.

About **120–180 new strings** (estimated); zh-Hans must complete in the same batch as core paths; consent/privacy copy must be human-reviewed, not machine-only. Document ids, versions, hashes and pages in citations are identifiers and are never translated or rewritten. AI/standards status copy must distinguish "not enabled/not configured/offline/failed", not just "AI unavailable".

### Formula library, knowledge and skills UI coverage

mathlib, knowledge and object skills are V0.1.0 user-visible surfaces and sources of copy and terminology:

- **Formula browser**: formula id, name, symbolic/LaTeX, algorithm source (author/year/section/DOI), assumptions and validity range, input/output units, test status, used_by, version and known limits; filtering and search by domain.
- **Proof status**: proved / unproved / not-formalizable, corresponding `lean` reference (project/module/theorem), pinned mathlib4 revision and proof-manifest link; show "not proved in this version" or "reason not formalizable"; never present unproved as proved.
- **Knowledge & skills panel**: 12 object skills (name, object type, property schema, command list, constraints, examples, doc references, related formula ids); knowledge-pack version and search entry; offline human search shares the same index as the AI panel.
- **Audit view**: reports and object properties link to "algorithm source/formula id/skill version"; source identifiers are not rewritten.
- **Errors and status**: mathlib validation failure, missing source/test, skill/CommandSpec drift, knowledge-pack version mismatch.

About **100–150 new strings** (estimated, including 15–25 proof-status and formal-error strings). Formula ids, document numbers, versions, hashes, DOI/URLs, crate names and command ids are identifiers and are not translated; assumptions, validity ranges, proof status and limits enter the catalog and are human-reviewed, never machine-only.

## i18n mechanism

### Shared crate and catalogs

- Use the shared `craft-i18n` crate (shared across Craft, version pinned by `craft-i18n.rev` at the repository root); do not add a custom i18n engine, avoiding divergence from other Craft apps.
- String catalogs live in `crates/ui-egui/i18n/en-US.toml` and `crates/ui-egui/i18n/zh-Hans.toml` and are compiled into the binary by the UI crate build script; no disk or network at runtime, consistent offline and on Web.
- Catalog format is TOML key-value pairs; plural/quantifier variants use `_one`/`_other` suffixes (if `craft-i18n` requires other forms, the shared crate is authoritative; this file constrains semantics only).
- Missing keys fall back to English and never render blank; `cargo xtask i18n-report` lists missing keys per language (aligned with keys translated in other catalogs), reports only and does not fail; `cargo xtask ci` runs it and checks duplicate keys, placeholder sets and line shapes.

### Key naming

- Dotted lowercase: `<area>.<object>.<action>`. Fixed areas: `menu`, `dialog`, `panel`, `command`, `report`, `error`, `unit`, `status`, `about`, `formula`, `skill`, `knowledge`.
- Command labels and menus share one key: `command.<CommandSpec id>`. E.g. command id `scenario.new` → key `command.scenario.new`; menu items reference the same key, avoiding two string sets.
- Examples: `menu.scenario`, `dialog.objectProperties.title`, `panel.objectBrowser.empty`, `error.access.constraintInvalid`, `status.propagating`, `unit.km`.
- Released keys are never renamed; if a rename is unavoidable, keep the old key alias for one MINOR and note it in the revision history.
- Do not use English sentences as keys (English changes break other languages) and do not use numeric indexes.

### Placeholders

- Only named placeholders `{name}`, `{count}`, `{value}`, `{unit}`, `{time}`; positional `{0}` is forbidden because word order differs.
- Translations must not add or remove placeholders, only reorder and add surrounding text; `cargo xtask i18n-report` checks each key's placeholder set against English.
- Formatting happens in the render layer: numbers, times and units are formatted by fixed rules (next section) before filling placeholders; never hard-code numeric formats in translated text.
- Error messages use full-sentence templates, not concatenated fragments (fragments cannot be translated); e.g. `error.access.constraintInvalid` translates the whole sentence with parameters for constraint name and violating value.
- Plurals/quantifiers are catalog variants; Chinese has no plural form, so `_one` and `_other` may be identical.

### Glossary

The glossary is the translation baseline; Chinese terminology follows the table. Identifiers (command ids, crate names, protocol fields, file extensions, STK proper nouns) stay English and are not translated.

| English | Chinese | Notes |
|---|---|---|
| Scenario | 场景 | top-level document object |
| Access | 访问 | visibility intervals between two objects |
| Constraint | 约束 | elevation/azimuth/range/LOS/illumination, etc. |
| Propagator | 传播器 | TwoBody/J2/J4/SGP4/HPOP |
| Central Body | 中央天体 | Earth/Moon/Sun/planets |
| Frame | 参考系 | coordinate frame in a chain |
| Frame chain | 坐标链 | coordinate-conversion sequence |
| Ground track | 星下点轨迹 | satellite ground projection |
| Ephemeris | 星历 | including TLE/OEM sources |
| Epoch | 历元 | scenario time reference |
| Field of view (FOV) | 视场 | sensor geometry |
| Line of sight (LOS) | 视线 | an access constraint |
| Eclipse | 地影 | illumination/eclipse constraint |
| Coverage | 覆盖 | V0.2.0 |
| Figure of Merit (FOM) | 品质因数 | coverage metric |
| Azimuth / Elevation | 方位角 / 仰角 | unit deg |
| Clean room | 净室 | no copying reference-product code |
| Standards library | 资料库 | user-owned standards/material, read-only, local-first |
| Index | 索引 | metadata index and full-text inverted index |
| Provenance | 出处 | document id/version/hash/page cited by reports |
| Hash | 哈希 | SHA-256, not translated as "summary" |
| Consent | 同意 | explicit authorization for first AI enablement |
| API key | API 密钥 | masked, never logged |
| Provider | 提供方 | DeepSeek by default, extensible |
| Retrieval / RAG | 检索 / 检索增强生成 | retrieve from library before generating |
| Citation | 引用 | must carry document id, version and hash |
| Degraded mode | 降级模式 | limited function without key/offline/timeout |
| Endpoint / Model | 端点 / 模型 | endpoint and model configurable (model unverified) |
| Session | 会话 | AI conversation context, clearable |
| Formula / FormulaSpec | 公式 / 公式规格 | source, assumptions, units, tests and used_by |
| Algorithm provenance | 算法出处 | book/paper/standard author, year, section, DOI/URL |
| Assumption / Validity range | 假设 / 适用范围 | conditions and limits under which the formula holds |
| Used by | 使用点 | crates/commands/objects/skills that use the formula |
| Skill | 技能 | one per object, generated from CommandSpec/schema |
| Knowledge pack | 知识包 | command catalog, schema, mathlib, skills, doc index |
| Object schema | 对象 schema | single source of truth for properties and constraints |
| Catalog | 目录 | searchable list of formulas/skills/commands |
| Audit | 审计 | source and version traceability in reports/UI |
| Reference | 参考文献 | cite, never copy text |
| Leap second | 闰秒 | frozen after CGPM-2026, handled by table |
| Time scale | 时标 | UTC/TAI/GPS/TT/TDB |
| Formal documentation | 正式文档 | English release docs requiring human review |
| Review | 审校 | human review, not machine translation |
| Mirror | 镜像 | docs/en one-to-one with Chinese |
| Typography | 排版 | sizes, line heights, tables and numeral styles |
| Typeface | 字体 | craft-fonts or system fallback |
| Line height | 行高 | unified typography parameter |
| Tabular numerals | 等宽数字 | aligned numerics, language-independent |
| Style guide | 风格指南 | unified document/UI format |
| Proof status | 证明状态 | proved / unproved / not-formalizable |
| Proved | 已证明 | has Lean theorem and mathlib4 reference |
| Unproved | 未证明 | explicitly labelled, never treated as proved |
| Not formalizable | 不可形式化 | reason stated, no forced proof |
| Formal layer | 形式化层 | stkcraft-formal, not in the product |
| Theorem | 定理 | entry in the proof manifest |
| Pinned revision | 固定修订 | mathlib4 commit, not translated |

The glossary is shared with [target-app-parity.md](target-app-parity.md) and [ui-parity.md](ui-parity.md); new terms go into this table first, then into the catalogs.

## Bilingual docs, fonts and typography

Beyond UI copy, V0.1.0 also requires bilingual docs and unified typography:

- **Chinese working docs vs English formal docs**: root docs and `docs` use Chinese as the working language for owner review; formal submission and release require complete English versions mirrored under `docs/en/`. English docs are human-reviewed, terminology matches Chinese, and status lines/Revision history stay in sync. Machine translation is draft only and cannot be release documentation; CI checks both sets exist with no missing pages/dead links.
- **Fonts**: UI and document fonts come from `storytold/craft-fonts` (optional runtime input `CRAFT_FONTS_DIR`, not a Cargo dependency, no font files in the repository); the manifest records family/style/scripts/licence/SHA-256, licence OFL-1.1 recorded in [ATTRIBUTION.md](../../ATTRIBUTION.md). Without fonts, fall back to system fonts; Chinese display depends on CJK fonts or system fallback; missing fonts produce a readable hint, not tofu.
- **Typography and format**: unified sizes/line heights/table styles; tabular numerals for data, monospace for code and formulas; heading levels, status lines, Revision history, tables, relative links and file naming follow one format; Chinese/English mixed text does not change numeric, unit or time formats (next section).
- **Review**: English formal docs and key zh-Hans UI copy are human-reviewed (consent/privacy/security/formula sources first); reviewer, date and scope are recorded in docs and release notes. Machine translation never replaces review.

## Date, number and unit localization rules

Core principle: **spaceflight numbers and formats do not change with UI language**. Data exchanged across teams and tools must have stable formats; localization affects natural-language text only, never numbers, units, times, filenames, commands or paths.

- **Time**: internals are TAI seconds; display offers ISO 8601, UTCG, Julian Date, MJD, scenario seconds. Default `2026-11-08T04:00:00.000Z`. Do not change to `08.11.2026` by language; months and weekdays are not translated (numbers or English abbreviations).
- **Numbers**: decimal point always `.`, never a comma; thousands separators off by default (or space, configurable); exports and reports carry no separators. Scientific notation `1.234e-05`.
- **Units**: km, m, km/s, m/s², s, deg, kg; unit symbols are not rewritten or translated (help text may say "kilometres"; numeric displays show symbols only). Unit conversion is triggered only by the scenario unit system, not language.
- **Angles**: decimal degrees by default; degrees-minutes-seconds (DMS) optional, not switched by language; azimuth clockwise from north, elevation from the local horizontal.
- **CSV and reports**: UTF-8 (optional BOM for spreadsheet compatibility), comma-separated, `.` decimal, ISO 8601 time; independent of OS locale. Report titles and column names follow language; numeric cells do not.
- **Files and paths**: `.stkcraft` filenames, object paths, command ids and parameter names use ASCII-safe characters; object names may be Unicode, but export to legacy formats escapes per specification or rejects with an error.
- **Sorting and search**: object tree sorts by name case-insensitively using Unicode code-point order; V0.1.0 does not promise pinyin, kana or German umlaut collation; search does no language-specific folding. Pinyin sorting is evaluated after V0.2.0.
- **Input methods (IME)**: Chinese input under egui/winit is **pending measurement**; object names, report titles and scenario names allow Chinese; candidate-window placement and composition-text compatibility must be tested on Windows/macOS/Linux.
- **Fonts**: UI fonts come from `storytold/craft-fonts` (optional runtime input); Chinese display depends on its CJK fonts or system fallback. Without CJK fonts, Chinese may show boxes; a readable hint is mandatory, never silent failure. PNG chart export needs real fonts; SVG references fonts and may deform where missing — both recorded as pending measurement.
- **Layout**: Chinese labels are usually shorter than English, but minimum widths for buttons, headers and dialogs are reserved for the longest language; language switching must not truncate labels or change layout semantics.

## Effort estimate

Unit agent-hours, `estimated`; assumes `craft-i18n` is available and catalog format fixed. Total 55–90, included in M10's 85–135 (see [roadmap.md](docs-roadmap.md)), about two thirds of it. New AI/standards/formula/knowledge/skills UI strings, English formal docs and font/typography checks are included.

| Work item | Estimate (agent-hours) | Notes |
|---|---:|---|
| Integrate `craft-i18n`, catalog skeleton, language preference and system-language detection | 4–6 | preference persisted; switching immediate, no forced restart |
| English catalog extraction (UI, command labels, error messages, report titles) | 6–10 | estimated 1,800–2,200 entries, adjust to actual |
| zh-Hans core-path translation and terminology proofreading | 8–14 | strings covered by the 9 acceptance-gate workflows first |
| Remaining dialog/error/report strings | 4–8 | non-core paths, may fall back to English |
| Date/number/unit rules implementation and tests | 3–5 | fixed formats, byte-identical across languages |
| Missing-key checks, placeholder checks and CI integration | 2–4 | `cargo xtask i18n-report` and `cargo xtask ci` |
| AI assistant and standards UI strings (about 120–180) | 5–8 | standards panel, AI settings, citations and degradation |
| Consent/privacy/key copy and review | 1–2 | first-enable consent, send scope, key and logs |
| Formula/knowledge/skills panels (about 100–150) | 7–11 | formula browser, skill panel, knowledge search and audit view |
| Human review of source/assumption/range terminology | 3–4 | formula and knowledge terms require human review |
| English formal documentation glossary and review | 7–11 | docs/en mirror, terminology consistency, human review |
| Font/typography/format checks | 3–4 | craft-fonts manifest, tabular numerals, unified format |
| Documentation and localization acceptance | 2–3 | glossary, acceptance records, revision history |
| **Total** | **55–90** | excluding later languages (each estimated 6–12 by language) |

## Acceptance criteria

- English and Simplified Chinese switch in preferences and persist across restarts; first start follows system language (English when unsupported).
- The UI paths of the 9 acceptance-gate workflows (menus, dialogs, panels, command labels, error messages, including standards/AI/formula/knowledge/skills panels) can be completed in zh-Hans with no blanks, mojibake or translation-induced layout truncation.
- Untranslated keys fall back to English visibly; `cargo xtask i18n-report` reports 0 missing zh-Hans core keys, non-core misses listed but not blocking.
- Placeholder-set checks pass; no English-as-key entries; no duplicate keys.
- The same scenario exported as CSV/report in en-US and zh-Hans has byte-identical numbers, times and units (excluding titles/column names).
- Chinese object names, report titles and scenario names can be created, saved and reopened; Chinese paths do not corrupt files; IME behaviour recorded from measurement.
- Standards/AI key copy (consent, send scope, key storage, degradation reason, citation format) is complete in zh-Hans and human-reviewed; document ids, versions, hashes and pages in citations stay unchanged.
- Formula/knowledge/skills key copy (formula name, source, assumptions, validity, used_by, skill version) is complete in zh-Hans and human-reviewed; formula ids, DOI/URLs, document numbers, versions and hashes stay unchanged.
- English formal docs are fully mirrored, terminology consistent, human review signed off, CI checks pass; font manifest/OFL records complete, no font files in the repository, system fallback without fonts; unified-format checks pass.
- Proof-status copy (proved/unproved/not-formalizable, reason not formalizable) is complete in zh-Hans and human-reviewed; `lean` references, pinned mathlib4 revision, theorem names and hashes stay unchanged.
- No claim of RTL, complex-script shaping or localized number formats; those are later-version scope.
- The scoring basis for localization 3% is recorded in [target-app-parity.md](target-app-parity.md); if STK UI-language verification changes, re-estimate and update this file's revision history.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | minor | Sixth-round design update: formula browser adds proof status (proved/unproved/not-formalizable, lean reference, pinned mathlib4 revision) and formal-error copy; glossary adds 7 proof/formal terms; new strings include about 15–25 proof-status entries; language matrix and effort unchanged |
| 2026-11-08 | minor | Fifth-round design update: added "bilingual docs, fonts and typography" (Chinese working vs English formal docs, docs/en human review, craft-fonts optional input and OFL, tabular numerals, unified format); glossary adds 10 terms (leap second/time scale/review/typography etc.); effort 45–75 → 55–90; acceptance 9 gates |
| 2026-11-08 | minor | Fifth-round design update: added formula library, knowledge and object skills UI string coverage (about 100–150) and 13 Chinese/English terms; add formula/skill/knowledge areas; matrix unchanged; effort 35–60 → 45–75; acceptance 7 gates plus source/assumption/range review |
| 2026-11-08 | minor | Third-round design update: added AI assistant and standards-library UI string coverage and terms (standards library, index, provenance, consent, API key, provider, RAG, citation, degraded mode); matrix unchanged; effort 29–50 → 35–60; acceptance 6 gates |
| 2026-11-08 | major | Review revision: STK baseline changed to 13.1.0 (2026 R1); UI-language section updated |
| 2026-11-08 | major | Initial version: STK 13.1.0 UI languages (mainly English, unverified), STKCraft language matrix (en-US source + first zh-Hans batch, rest 0%), craft-i18n mechanism, key naming and placeholders, glossary, date/number/unit rules, effort (29–50), acceptance criteria |
