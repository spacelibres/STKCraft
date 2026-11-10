# Contributor records (contributors)

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This document describes how STKCraft records contributors in the About window, the `contributors/people.toml` and `contributors/contributors.json` mechanisms, the credit policy and the flow. In the design phase neither file exists; they are created at M0, with rules before implementation. Related: [ATTRIBUTION.md](../../ATTRIBUTION.md) (asset licensing), [NOTICE](../../NOTICE) (third-party notices), [AGENTS.md](AGENTS.md) (house rules), [releasing.md](releasing.md) (release flow), [docs-roadmap.md](docs-roadmap.md) (version planning).


**Current status, 2026-11-10:** `contributors/people.toml` now records the owner-authorized public-profile preference for @spacelibres (SpaceLibre.cn), with consent provenance in PR #1. No real name/email or other contributor entry is added. Statistics generation and About UI integration remain planned; the original absent-file descriptions below are historical design context.

## Design principles

- **Credit by default, enhancement voluntary.** Anyone with a commit appears automatically by GitHub username; real names and display names are voluntary enhancements, not a prerequisite.
- **People maintain their own entries.** Only a contributor may add or edit their own entry; maintainers do not fill in, guess or copy.
- **Two separate things.** Contributor records answer "who contributed"; [ATTRIBUTION.md](../../ATTRIBUTION.md) answers "where assets came from and under what licence". They do not substitute for each other.
- **Offline and auditable.** Data is compiled into the binary; no disk or network at runtime; raw statistics are reproducible from commit history and generation scripts.
- **Recording is not evaluation.** Commit and line counts are statistics, never ranking, performance review or recruiting filters.

## Mechanism

### Two files

- `contributors/people.toml`: names contributors choose to show. **Each person adds only their own entry** in their own PR; a maintainer may add one only at that person's explicit request and records the source in `consent_source` (issue or PR link).
- `contributors/contributors.json`: commit statistics by GitHub username, refreshed by the craft-common-actions `refresh-contributors` workflow; **never hand-edited**. Refresh once before release so About numbers match the release commit; the repository copy may lag the latest commit.
- Both files are compiled into the binary by the UI crate build script; no disk or network at runtime; desktop and Web show the same content. Generated intermediates are not committed.

### About display

- Location: the About window's Contributors page. Entries: macOS app menu `STKCraft ▸ About STKCraft`, the Help menu's `Contributors…` on all platforms, and links in the About dialog. Web uses the same compiled data.
- Views: a character stream (grab bag, continuously scrolling names) and a table, in the same order; switching language changes only label text, not sort rules.
- Sorting: by name, PR count, commit count, additions, deletions, line delta, binary assets added/deleted, first/last commit date; ascending/descending; name sorting is case-insensitive and ignores `@`.
- Name cycling: **username → display name → real name** three-state cycle; a missing state falls back to `@username`, never blank.
- Empty data: explanatory text ("No contributor records yet; contributions appear automatically by GitHub username"), no sample or placeholder names, no crash.
- Privacy: no email, IP or location; only public usernames and fields the person provided in `people.toml`.

### Fields

`people.toml` entries are keyed by GitHub username; all fields optional:

| Field | Required | Meaning | Notes |
|---|---|---|---|
| `[people.<username>]` | yes | entry key | matches GitHub username case-insensitively |
| `real_name` | no | real name | only when the person explicitly provides it; not verified |
| `display_name` | no | display name/nickname | Chinese, Japanese or a pseudonym allowed; no impersonation |
| `sync_github_name` | no | boolean | when true, use the public GitHub profile name as display name |
| `consent_source` | no | link | required when a maintainer adds an entry; points to the person's request issue/PR |

`contributors.json` per-row statistics: GitHub username, merged PRs, commits, additions, deletions, binary assets added, binary assets removed, first commit date, last commit date. The rules are written into the `refresh-contributors` workflow description: merge commits do not count as contributions; additions/deletions are diff-based; binary assets are identified by repository attributes; large changes in generated files and lockfiles are excluded from line counts (avoid distortion); renames use rename detection.

## Difference from ATTRIBUTION.md

The two are often confused; responsibilities differ:

| File | Records | Maintained by | Purpose |
|---|---|---|---|
| `contributors/people.toml` | names/nicknames (self-provided) | contributors in their own PRs | About display, an honour record |
| `contributors/contributors.json` | commit statistics (workflow refresh) | craft-common-actions `refresh-contributors` | About display, a statistics record |
| [ATTRIBUTION.md](../../ATTRIBUTION.md) | assets, fonts, icons, textures, ephemeris/data sources and licences | the person adding the asset, in the same PR | licence compliance; enforced by `cargo xtask assets` |
| [NOTICE](../../NOTICE) | copyright and third-party notices | maintainers | distribution compliance |
| [LICENSE-APACHE](../../LICENSE-APACHE), [LICENSE-MIT](../../LICENSE-MIT) | code licence (MIT OR Apache-2.0) | maintainers | use and redistribution terms |

Rules:

- Code-contributor records and asset licensing are separate. A person may appear only in `people.toml` (code/docs only) or also in `ATTRIBUTION.md` (provided assets); the latter must state author, source and licence in the same PR.
- Do not put contributor names in `ATTRIBUTION.md` unless the person is the asset author; do not put asset licence information in `people.toml`.
- A missing `ATTRIBUTION.md` row is a bug (asset without licence record); a missing `people.toml` entry is not a bug (username already credits by default).
- The About window does not display licence text; licences live only in `ATTRIBUTION.md`, `NOTICE` and the package's licence files.

## Contribution types and recording

| Contribution type | In About | Recording | Notes |
|---|---|---|---|
| Code | yes | automatic commit statistics | by GitHub username |
| Documentation | yes | same | documentation PRs count |
| Translation | yes | same; quality confirmed in PR review | commits in language directories |
| Tests/corpus | yes | same; corpus-repo commits counted separately | main repository and corpus repository separate |
| Assets (icons/textures/font references) | yes (commit) + must enter ATTRIBUTION | commit stats + asset row | missing ATTRIBUTION row is a bug |
| Issue reports, reviews, design discussion | no | acknowledged in release-note text | mechanism boundary, stated honestly |
| Work done by running an agent | yes (attributed to the runner) | counted as the person's commits | no agent attribution (house rule 15) |

## Credit policy

- **Default credit**: anyone with a commit appears automatically as `@username` in About, no application needed. Real name and display name are optional enhancements, not prerequisites.
- **Own entries only**: anyone may add/edit only their own entry; maintainers may add one only at the person's explicit request and record the source in `consent_source`. **Never guess names**: no inference from git config, commit author, GitHub profile, email or other repositories; never copy another person's entry.
- **Removal**: a person may delete their entry or blank fields in any PR; after the next stats refresh and build it no longer shows. Historical content in released binaries cannot be changed; state this honestly.
- **Renaming**: after a GitHub username change, statistics may split into two rows; the person explains in a PR, maintainers merge during stats generation and update the `people.toml` key. Historical commit author names are not rewritten.
- **Privacy**: no email, phone or address collected; GitHub usernames are public; one may contribute anonymously with a username only. Never show commit emails or log personal information.
- **Machines and agents**: the person running an agent is accountable (house rule 1); commit authors must be people; the repository records no agent attribution (house rule 15). About has no "Models" page and does not show model names from `Co-Authored-By`.
- **No ranking**: About is sortable, but the project does not evaluate contributions by commit count; design, review, testing and documentation matter equally.
- **Compliance**: credit is not copyright assignment; code remains MIT OR Apache-2.0 and contributors retain copyright. Asset credit/licence is in [ATTRIBUTION.md](../../ATTRIBUTION.md).

## Flow

1. Contributors submit code, docs, translations or assets via PR; merge after review.
2. After merge, the next `refresh-contributors` run adds the `@username` row automatically; no action needed.
3. For more credit: edit `people.toml` yourself, add a `[people.<username>]` entry with `real_name`, `display_name`, `sync_github_name` (all optional), and submit it in your own PR.
4. Maintainer review checks only three things: the entry was submitted by the person, fields are empty or obviously wrong, and there is no extra personal information; real names are not verified (cannot and should not be).
5. At build time both files compile into the binary; after `refresh-contributors`, verify the JSON is reproducible and consistent with commit history; About displays it.
6. Regenerate statistics before release; release-note acknowledgements point to About and [contributors.md](../contributors.md), not a separate name list.
7. Removal: the person submits a deletion PR; it takes effect on the next build; for released versions see the next point.
8. About data in a released version is frozen into the binary; deleting an entry does not change old versions. Removing it from an old version requires a new release, stated in release notes.

## Initial state and V0.1.0 targets

- Currently neither `contributors/people.toml` nor `contributors/contributors.json` exists; M0 creates empty files and the generation script.
- About with empty data shows explanatory text, no fabricated sample names, no crash.
- No pre-filled owner or other names; if the owner wants a real name shown, they provide it and `consent_source` records it.
- V0.1.0 acceptance: About opens, switches both views, sorts by column, cycles names with correct fallback; empty and single-row data do not crash; the binary contains no email; Web and desktop display consistently; `refresh-contributors` can refresh repeatedly in CI with no diff (except timestamps); placeholder entries and invalid fields in `people.toml` are rejected by CI.
- Documentation requirement: the new-contributor flow is in the contribution guide; the PR template reminds "add only your own entry"; reviewers do not fill in names for contributors.

## FAQ

- **Can I use only my GitHub username?** Yes, that is the default; no extra file needed.
- **Can I use a pseudonym?** Yes, `display_name` is free-form (no offence or impersonation); a real name is never required.
- **Can I show a Chinese name?** Yes, UTF-8 directly; no transliteration or pinyin conversion; display order follows what the person provides.
- **Why am I not in About?** First confirm the commit is merged, then that statistics were regenerated. Pure issue/review contributions do not appear; that is the mechanism boundary.
- **Can others still see it after deletion?** New builds no longer show it; released binaries cannot be changed and require a new release.
- **Can a company/organization be credited?** Organizations are not a separate field; release notes may thank an organization, while personal credit remains per person.
- **Why no contributor leaderboard?** It encourages gaming and harms collaboration; sorting is a view, not an evaluation system.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Review revision: contributors.json refreshed by the craft-common-actions `refresh-contributors` workflow instead of `cargo xtask stats` |
| 2026-11-08 | major | Initial version: design principles, people.toml/contributors.json mechanism and fields, About display and sorting, difference from ATTRIBUTION.md/NOTICE/LICENSE, contribution-type table, credit policy (own entries only, never guess names, renaming and deletion), contribution flow, initial state and V0.1.0 acceptance, FAQ |
