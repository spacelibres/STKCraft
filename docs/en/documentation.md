# Documentation language and formal versions (Documentation)

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

STKCraft has two document sets: **Chinese working documents** for the owner, Chinese reviewers and agents, under the repository-root `docs/`; **English formal documents** mirrored one-to-one by filename under `docs/en/`, used for public submission and release. The two sets have the same semantics and structure, but English is not a word-for-word machine translation — **machine translation is a draft only and must be human-reviewed before publication**.

Current state (2026-11-08): `docs/` contains Chinese working documents, `docs/en/` is being created, and `cargo xtask docs` does not exist yet. English formal documents and the bilingual gate are **target**, delivered by M15 (82–128 agent-hours, estimated; review effort separate), and V0.1.0 gate 8 requires both sets complete with human-reviewed English. This document defines the target rules; before M15 is complete, do not claim English formal documents are available. Document format and code format in [typography-and-style.md](typography-and-style.md); versioning and release notes in [versioning-and-changelog.md](../versioning-and-changelog.md); release gates and in-package doc links in [releasing.md](releasing.md); terminology and localization in [localization-parity.md](localization-parity.md); contributor credit in [contributors.md](contributors.md).

## Current facts and policy ownership

The active [project plan](project-plan.md) defines phase, ownership, known architectural deviations and acceptance order. [Version policy](versioning-and-changelog.md) governs every verified internal iteration and the committed changelog. Root CHANGELOG.md maps to docs/en/CHANGELOG.md; the conventional uppercase filename is an exception to kebab-case names. The docs gate checks counterparts for README, ROADMAP, AGENTS, SECURITY and CHANGELOG, plus top-level docs and ADRs. It currently checks file presence, not semantic equivalence, status-line equality, anchors or human review. Do not report those planned validations as passed.

Use proposed/implemented/verified/unavailable to separate intended behavior, source implementation, executed evidence and unsupported capability. Historical target tables remain historical until individually reassessed; code/test counts do not establish measured parity.

## Responsibilities of the two document sets

| Set | Location | Readers | Language | When required | Maintenance |
|---|---|---|---|---|---|
| Chinese working docs | `docs/` and `docs/adr/` | owner, Chinese reviewers, agents, design discussion | Simplified Chinese | source of truth in the design phase; daily updates | owner and content authors; may be updated before English |
| English formal docs | `docs/en/`, same-name mirror | public repository readers, external reviewers, release consumers | English | PR submission (after M15) and every release | translator draft + human review; updated in the same PR as Chinese |

- Chinese is the **working language**, English the **release language**. Chinese working docs answer "what is the design now"; English formal docs answer "what is promised externally"; they must not evolve independently.
- Both sets are committed to the repository; no build-time translation and no generation inside release packages. Installers and Release links point to English formal docs; Chinese docs ship with the repository.
- English must be **as detailed as Chinese**: not a summary, not omitting limits and risks, not translating only good news. English may be shorter only through language efficiency, never by dropping information.
- Documentation covers the `docs/` tree only. Root `README.md`, `ROADMAP.md`, `AGENTS.md`, `SECURITY.md`, `NOTICE` and `ATTRIBUTION.md` are maintained by the Lead; their English versions are also release deliverables, with placement determined by the Lead's maintenance rules; README/ROADMAP/AGENTS/SECURITY/CHANGELOG are checked for counterpart presence, while other root material remains subject to release review.
- V0.1.0 promises only Chinese and English; other languages are evaluated after V0.3.0 and are outside this document.

## Directory, mirror and filenames

Chinese and English documents keep a **1:1 path mapping**: `docs/<path>.md` corresponds to `docs/en/<path>.md`, with identical filenames and subdirectories.

| Chinese | English | Notes |
|---|---|---|
| `docs/architecture.md` | `docs/en/architecture.md` | same name and level |
| `docs/adr/0001-clean-room-and-open-standards.md` | `docs/en/adr/0001-clean-room-and-open-standards.md` | ADR directory mirrored as a whole |
| `docs/leap-seconds.md` | `docs/en/leap-seconds.md` | new documents must create both sets |
| `docs/progress.d/README.md` | none | RFC-0017 process file, English for all contributors, no Chinese mirror |
| `docs/release-notes.d/README.md` | none | release-notes fragment process file, same |
| `docs/en/README.md` | — | English documentation index and translation status table; no Chinese counterpart, an explicit exception |
| `docs/ccsds_standards/` | none | local read-only standards corpus, not committed, not translated |

Rules:

- Filenames are lowercase kebab-case and English; **do not translate filenames**, do not use `.zh.md`/`.en.md` suffixes, and do not create differently named `docs/zh/` and `docs/en/` trees. The path is the correspondence key.
- Every English document's first line is also a status line, field names in English (`Last reviewed`, etc.), values identical to Chinese.
- Relative links inside English docs point to same-name partners under `docs/en/` or the repository root (`../../ROADMAP.md`); Chinese docs point to `docs/` or `../ROADMAP.md`. **No cross-language links**: English readers stay in the English tree, Chinese readers in Chinese. Links to code, protocols and root policy files point to real files in both sets.
- Translated headings change anchors: English docs use anchors generated from English headings, never reusing Chinese anchors; CI checks anchors resolve.
- Generated documents (the `parity-checklist.md`, `mathlib.md` catalogue and `ccsds-standards.md` statistics) are produced in both languages from the same data; humans review only explanatory text and do not edit generated data; CI checks both versions' counts agree.
- Adding, renaming or deleting documents changes both sets; after M15, a PR that changes only one set must not merge.

## Translation flow

1. **Content finalized.** The Chinese version is complete and content-reviewed; bulk translation (M15) is frozen by domain batch, during which Chinese only gets errata, no structural rewrites. Feature PRs involving docs complete Chinese and English in the same PR, not two merges.
2. **Unified terminology.** Use the shared glossary in [localization-parity.md](localization-parity.md) (Scenario=场景, Access=访问, Constraint=约束, Propagator=传播器, Leap second=闰秒, Review=审校…); new terms enter the glossary before the docs. The glossary is the single source; do not create a second one.
3. **English draft.** Produced by a translator or "machine translation + human revision"; the PR marks it as draft, and the file contains no "to translate" or "AUTO-TRANSLATED" markers. Drafts must not merge into a release branch.
4. **Human review.** At least one **non-translator** bilingual reviewer checks section by section: semantics, numbers, units, target/estimated labels, links, code blocks, terminology, limits and risks. Sensitive docs (security, release, privacy, licensing, AI consent, time policy) require **two** reviewers (content + language). Reviewers are people accountable for their comments (house rule 1).
5. **Sync status line and Revision history.** English copies the Chinese dates, Change level and Target; revision-history rows and dates correspond one-to-one; summaries are rewritten in English but facts, numbers and conclusions must not change. Translator and reviewer are recorded in the PR, not in the document body.
6. **CI gate.** `cargo xtask docs` (target) checks both file sets correspond, status lines and revision history are synced, links resolve, code fences are complete, no unfinished markers, terminology/identifiers are not translated; `cargo xtask ci` calls it and blocks merge on failure.
7. **Merge and release.** Both sets merge together; the `release` branch requires 100% English coverage, and missing pages or unreviewed English block release. Release notes' Docs section lists doc changes; in-package links point to English formal docs.

Additional rules:

- Translation uses Chinese as the content source; when English review finds Chinese ambiguity or error, **fix Chinese too**, not English only. New facts in English must be written back to Chinese; English may not unilaterally contain more.
- Bulk translation proceeds in domain batches (architecture/interfaces, parity/roadmap, standards/formats, AI/standards library, release/contribution), each with a translation status table; incomplete batches do not count as release coverage.
- Urgent security fixes may merge Chinese and an English draft first, but English review must complete before release; "urgent" is not a reason to publish machine translation.
- Review is not proofreading: reviewers check factual consistency with Chinese, consistency with code/specifications, and whether English readers can understand independently.

## Status line and Revision history sync

The status line is always the first line:

```text
> **Last reviewed:** YYYY-MM-DD · **Last updated:** YYYY-MM-DD · **Change:** major|minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）
```

- `Last reviewed` is the latest content/language review date; `Last updated` is the latest content-change date; they may differ, but both sets must be **field-for-field identical**.
- `Change` has only `major` and `minor`: `major` for first versions, structural rewrites or chapter reordering; `minor` for content updates, corrections and additions. Format/link fixes also count as `minor`; no third level.
- `Target` is the STK benchmark (Ansys STK 13.1.0, 2026 R1), not the STKCraft version; both sets agree.
- Revision history is the final section, columns `Date | Change | Summary`, newest first; both sets have the same row count, dates and Change levels; English summaries translate the same facts, with no added/omitted conclusions.
- Never delete history rows; to correct history, add a row explaining the correction, do not edit old rows. Freeze a version's revision history at release; later changes start a new row.
- Docs have no independent SemVer and no `docs/v0.1/` snapshots; version information comes from the app version and status line.

## Semantic consistency and untranslated content

**Semantic consistency** means both sets give the same conclusions on the same facts, including:

- Same chapter order, heading hierarchy and table structure; English may polish sentences idiomatically but may not add/remove chapters or change argument order.
- All numbers, percentages, effort figures, dates, versions, units, SHA-256s, document numbers and formula ids identical; `target`/`estimated`/`measured`/`unverified` labels identical; never write targets as measurements.
- The same limits, risks and open-verification items appear in both; English may not keep only conclusions while dropping the "why" and "what is not done yet".
- Links point to the same target in the corresponding language; code blocks, commands and protocol samples are byte-identical.
- Conflict is a defect: when review finds a Chinese/English mismatch, first confirm which matches code/specification, then fix both; never assume English or Chinese is right by default.

**Untranslated** (byte-preserved):

- Code, commands, CLI arguments, `cargo` commands, JSON/TOML/YAML, protocol fields and methods, MCP tool names, command ids (e.g. `scenario.new`), error codes, paths, environment variables, file extensions, UTI/MIME, Windows ProgId.
- crate/module names, public API names, formula ids, document numbers and versions (e.g. `CCSDS 502.0-B-3`), DOI/URLs, SHA-256, formula symbols, unit symbols (km, km/s, deg, s).
- Product and institution names: STKCraft, Craft/ArtCraft, Ansys STK, AGI, CCSDS, NAIF/SPICE, DeepSeek, Rust, platform names; Chinese body text may keep English terms in parentheses on first use.
- Example code blocks and command output: copy verbatim, comments included; explain outside the block. If an example UI error message varies by language, state the displayed language and the corresponding text; invent nothing.
- Identifier columns, status enums and protocol fields in tables are not translated; headers and explanatory text are.

Numbers, examples and identifiers are the easiest things to break by "helpful translation"; reviewers check item by item, CI checks structure and numbers, but **semantic equivalence can only be judged by people**.

## Machine-translation rules

Machine translation (general services or LLM translation) is a **draft tool** in this project:

- Allowed: first drafts, terminology lookup, missing-content comparison, sentence-structure checking; PRs may say "draft assisted by machine translation".
- Forbidden: committing unreviewed machine output to `docs/en/` or publishing it; disclaiming with "auto-translated, for reference only"; using machine translation for security, privacy, licensing, AI consent, release notes or other high-risk text; treating machine output as release notes.
- Requirement: reviewers must understand both Chinese source and English translation and check sentence by sentence; "it reads smoothly" is not sign-off. Common machine errors — dropped subjects, dropped conditions, lost negation, target translated as implemented — are release blockers.
- Detection: CI rejects leftover translation markers and obvious machine placeholders; the release manager spot-checks English docs against Chinese paragraphs; unreviewed translation is treated as a defect, reverted and re-reviewed, never kept because "it is already published".
- Responsibility: translator and reviewer are accountable for published text; agents may assist drafting, but credit and responsibility belong to the person running them (house rule 15).

## Reviewers, review and contributor credit

| Role | Duty | Requirement |
|---|---|---|
| Content author | write Chinese source, ensure facts/numbers correct | familiar with the domain and code/specifications |
| Translator | produce English draft, preserve structure | bilingual; may not self-review/self-sign |
| Language reviewer | check semantics, terminology, tone and completeness | non-translator; bilingual; accountable for English quality |
| Content reviewer | check consistency with code, specifications, measured evidence | mandatory for sensitive docs |
| Release manager | confirm coverage, review sign-off and links before release | does not replace review |

- Every English document has at least one **non-translator** reviewer; sensitive docs have two. Sign-off is recorded in PR template fields: `Docs (zh)`, `Docs (en)`, `Translated by`, `Reviewed by`, `Machine-assisted` (yes/no), using GitHub usernames; no agent names and no real names without consent.
- Contributions count in About commit statistics ([contributors.md](contributors.md)); `people.toml` is self-maintained and maintainers never guess names. Translation/review commits count as contributions; pure issue/review contributions follow the contributors.md boundary and may be thanked in release notes but do not enter About.
- Document bodies and Revision history list no personal names; credit and consent live in `contributors/people.toml` and PR records, avoiding repeated edits as people change.
- The reviewer and translator cannot be the same person; if the team has only one bilingual member, the release manager acts as second reviewer and records it in the PR; this cannot be skipped.

## CI gate and release-branch checks

`cargo xtask docs` (target, M15) is the single documentation check entry:

| Check | Content | Failure |
|---|---|---|
| File pairs | except explicit exceptions, `docs/` and `docs/en/` file sets correspond one-to-one; no empty files | blocks merge |
| Status line | first line correctly formatted; Chinese/English fields identical | blocks merge |
| Revision history | final section exists; rows, dates, Change agree; summaries non-empty | blocks merge |
| Links | relative links resolve; anchors exist; no local absolute paths or internal research-directory references | blocks merge |
| Code and identifiers | code fences closed and language-tagged; identifiers/numbers/units not translated | blocks merge |
| Labels | numbers carry one of `target`/`estimated`/`measured`/`unverified`; format matches typography-and-style.md | blocks merge |
| Generated docs | both versions' numbers agree; hand-edited generated data rejected | blocks merge |
| Review records | PR template fields complete; sensitive docs have two reviewers | blocks merge |

- `cargo xtask ci` calls the documentation check; CI checks **completeness and structure** only and cannot replace human judgement of semantic equivalence. Passing CI does not mean releasable.
- The `release` branch check (`cargo xtask docs --release`, target) additionally requires 100% English coverage, no draft markers, updated status lines, complete review sign-offs and a Chinese counterpart for every English document; any failure prevents the release workflow from creating a draft Release.
- Release notes' Docs section links to English docs at the tag; in-package doc links point to English formal docs; Chinese docs ship with the repository and are not the default in-package entry.

## Relationship between document versions and changelog

- Documents have no independent version and no second changelog; version information comes from app SemVer, status lines and Revision history.
- Release notes' Docs section lists documents added/updated in the release (Chinese and English paths); **documentation changes do not generate a separate changelog file**, see [versioning-and-changelog.md](../versioning-and-changelog.md).
- Documentation changes affecting user behaviour (interfaces, formats, migration, limits) must also appear in Features/Fixes or Known gaps and upgrade notes; docs do not replace release notes and vice versa.
- When project schema or interfaces change, Chinese docs, English docs and migration notes update in the same PR; release notes state migration steps and rollback boundaries. An interface change without doc updates is incomplete.
- After release, English docs at that tag are frozen; later changes create new revision-history rows for the next version. Release notes link to fixed tag URLs, never to drifting `main`.

## Suite, fonts and unified format

- **Document format** follows [typography-and-style.md](typography-and-style.md): status lines, heading hierarchy (no jumps), table headers/alignment, code-fence languages, relative links, Revision history, honest labels and naming rules; this document adds language and translation rules only.
- **Fonts**: documents are Markdown rendered with the reader's system fonts; no font files in the repository. App UI and report fonts come from `storytold/craft-fonts` as an optional runtime input (`CRAFT_FONTS_DIR`, manifest, OFL-1.1, system fallback); screenshots and examples must use this app's original UI and never copy STK help, icons or screenshots. Release builds record the font manifest hash and licence.
- **Suite**: documents mentioning app id, desktop entries, file associations or launcher catalog must match [suite-integration.md](suite-integration.md) — app id `io.stkcraft.app`, `.stkcraft` default, `.tle`/`.oem`/`.sc` open-with only; docs must not promise auto-install, auto-launch or launcher listing that has not happened.
- The release gate checks three things together: English doc coverage and review, font manifest/licence, and suite registration field consistency.

## Acceptance criteria and effort

- **Gate 8** ([docs-roadmap.md](docs-roadmap.md#v010-core-system-acceptance-gates)): English formal docs complete and human-reviewed; release notes generated from merged PRs with parity delta; fonts from craft-fonts with no committed fonts; format checks pass; launcher catalog/desktop entries/file-type registration pass.
- Documentation acceptance: except exceptions, `docs/` and `docs/en/` are all paired; status lines and Revision history synced; terminology consistent; every English doc has a non-translator review; sensitive docs (security/privacy/licensing) double-reviewed; `cargo xtask docs` passes; `release` branch checks pass; no machine translation, no unfinished markers, no internal research paths.
- Effort (estimated, see [gaps.md](gaps.md)): English formal docs L10 70–110 agent-hours, bilingual consistency CI gate L11 11–17, within M15's 82–128; continuous maintenance L14 10–16 is V0.2.0. **These are agent-hours excluding owner human review**; review capacity is the release bottleneck, reserved by batch.
- Completion criterion: English docs are not "translated" but "releasable" — an English-only reader can review and use them without going back to Chinese.

## FAQ

- **Why is there no `docs/en/` yet?** The design phase first guarantees the Chinese source of truth; English formal docs are a V0.1.0 deliverable established and reviewed in M15, and release availability is not claimed before then.
- **After M15, can I change only Chinese?** No. Doc PRs must include both sets; merging unreviewed English blocks release and creates technical debt.
- **Can machine translation save the review?** No. Machine translation is draft only; review is a release gate, not optional.
- **Are examples and commands translated?** No, preserved byte-for-byte; explanations go outside code blocks. Identifiers, numbers, units and document numbers likewise.
- **Can English be shorter than Chinese?** Language can be more compact, but facts, limits, numbers and labels cannot be missing; missing information is a defect.
- **Who reviews?** One non-translator bilingual reviewer per document; two for sensitive docs; the release manager confirms coverage only, not a substitute for review.
- **What about root README etc.?** Maintained by the Lead; English versions are also release deliverables; path/naming follows typography-and-style.md, and the implemented root counterpart checks listed above apply.
- **What if Chinese and English disagree?** Treat as a defect: confirm the fact, fix both sets, update status lines/revision history if needed; do not keep two versions of the truth.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | minor | Align active owner version/changelog policy and foundation-first current-state boundaries; preserve earlier design records |
| 2026-11-08 | major | Rewrite: Chinese working vs English formal document responsibilities, `docs/en/` 1:1 mirror and exceptions, translation and human-review flow, status-line/revision-history sync, semantic consistency and untranslated content, machine-translation boundaries, reviewers and credit, CI/release gates, docs/changelog relationship, suite/fonts/format references, acceptance and effort, FAQ |
