# CCSDS local standards library index

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** read-only local snapshot; current official editions not exhaustively checked

The collection contains 496 PDFs, not 496 independent current standards. The 2026-11-09 read-only audit covered every file, 42,245 pages and SHA-256 values, correcting identities from covers. See the [analysis guide](ccsds-library-guide.md), [245-number / 255-series catalog](ccsds-document-catalog.md), [per-file CSV](../ccsds-corpus-files.csv) and [audit JSON](../ccsds-corpus-audit.json). Original PDFs remain local, outside git, releases and CI caches. English text is a draft pending human review.

## Statistics

| Metric | Value | Definition |
|---|---:|---|
| PDFs | 496 | All match the existing hash manifest |
| Actual document numbers | 245 | Cover-verified identities; filenames are hints |
| Number-color series | 255 | Different colors recorded separately |
| Three-digit series | 132 | For example, 500 and 502; not working-group count |
| Bytes / size | 550,388,221 / 524.9 MiB | Approximately 550.4 decimal MB |
| Pages / text-bearing pages | 42,245 / 42,139 | Not a clause-by-clause certification |
| Explicit historical notices | 254 PDFs | The remaining 242 are not thereby certified current |
| Standalone corrections / internal drafts / translations | 46 / 3 / 3 | Categories may overlap; not independent new standards |
| Parse errors / identical-hash duplicates | 0 / 0 | Two scanned historical files were not fully OCRed |

| Numeric range | Document numbers | PDFs |
|---|---:|---:|
| 100s | 36 | 94 |
| 200s | 15 | 43 |
| 300s | 28 | 56 |
| 400s | 10 | 40 |
| 500s | 30 | 59 |
| 600s | 29 | 43 |
| 700s | 38 | 60 |
| 800s | 22 | 26 |
| 900s | 37 | 75 |
| **Total** | **245** | **496** |

## Management rules

1. **Read-only.** Do not edit, rename, move or delete PDFs; never copy standard body text, tables, figures or examples into code, comments or documents. Record bibliographic metadata, clause references, original summaries and synthetic tests.
2. **Separate evidence.** The index/catalog is a research map; [ccsds-parity.md](ccsds-parity.md) defines adoption and acceptance scope. Code and actual tests establish implementation. Color, file counts and CI do not certify conformance.
3. **Pin identity.** Record number, color, issue, amendments, selected options and SHA-256 while retaining filenames. For composite 401.0, also pin individual recommendations; do not mechanically construct identities from filenames.
4. **Separate roles.** Distinguish historical editions, internal drafts, translations, standalone corrections and full corrected books. No historical notice does not mean current; reading entries are not official latest-edition selections.
5. **Local snapshot.** All 496 files are mapped. The 245/255 counts are not official whole-publication counts. Check revisions, withdrawals and applicability periodically. The official all-publications page returned 429 this time and was not repeatedly retried; exhaustive status verification remains open.
6. **Redistribution.** Default to local read-only use; no PDFs in git, releases or CI caches. Redistribution beyond authorized scope needs owner review.
7. **Exchange.** Scientific exchange uses applicable Blue Books and official schemas; retain original NAIF formats. See [scientific data exchange](scientific-data-exchange.md). XFDU packages data; it is not the STKCraft project model.
8. **Update together.** Verify source, cover, applicability, revision and corrections when adding/replacing files; regenerate metadata/statistics and update adoption records. Do not claim latest, supported or conformant without evidence.
9. **Time and retrieval.** Separate standard time codes, selected scales and repository [time policy](leap-seconds.md). Follow the [standards library](../standards-library.md) retrieval/AI boundary; product policy is not a revision of a standard.

## Applicable standards

The existing 17 approved implementation/reference planning entries remain below; corpus research does not expand delivery commitments. Former latest-edition labels are now local reading baselines, and front matter corrects titles. Pin precise amendments from the audit. V0.1.0 and similar columns are historical target labels, not evidence of delivery or conformance; the [project plan](project-plan.md) sets current order. OCM belongs to 502.0 and must not be omitted. See the [guide](ccsds-library-guide.md) for broader proposed uses.

| Document | Local reading baseline | Title | Date | STKCraft module | Target version | Level |
|---|---|---|---|---|---|---|
| 301.0 | B-4 | TIME CODE FORMATS | November 2010 | time + formats::ccsds::timecode | V0.1.0 | C2/C3 |
| 500.0 | G-4 | NAVIGATION DATA— DEFINITIONS AND CONVENTIONS | November 2019 | docs/ccsds-parity | reference (unscheduled) | C1 |
| 500.1 | G-2 | DELTA-DOR— TECHNICAL CHARACTERISTICS AND PERFORMANCE | November 2019 | docs/ccsds-parity | reference (unscheduled) | C1 |
| 500.2 | G-3 | NAVIGATION DATA MESSAGES OVERVIEW | March 2023 | docs/ccsds-parity | reference (unscheduled) | C1 |
| 502.0 | B-3 | ORBIT DATA MESSAGES | April 2023 | formats::ccsds::odm | V0.1.0 | C3 |
| 503.0 | B-2 | TRACKING DATA MESSAGE | June 2020 | formats::ccsds::tdm | V0.1.0 | C3 |
| 504.0 | B-2 | ATTITUDE DATA MESSAGES | January 2024 | formats::ccsds::adm | V0.1.0 | C3 |
| 505.0 | B-3 | XML SPECIFICATION FOR NAVIGATION DATA MESSAGES | May 2023 | formats::ccsds::ndm_xml | V0.1.0 | C2/C3 |
| 508.0 | B-1 | CONJUNCTION DATA MESSAGE | June 2013 | formats::ccsds::cdm | V0.1.0 | C2 |
| 508.1 | B-1 | RE-ENTRY DATA MESSAGE | November 2019 | formats::ccsds::rdm | V0.1.0 | C2 |
| 509.0 | B-1 | POINTING REQUEST MESSAGE | February 2018 | formats::ccsds::prm | V0.1.0 | C2 |
| 661.0 | B-1 | XML FORMATTED DATA UNIT (XFDU) STRUCTURE AND CONSTRUCTION RULES | September 2008 | export/archive packaging reference (no code) | V0.2.0 evaluation | C1 |
| 401.0 | B (file issue hint 32) | RADIO FREQUENCY AND MODULATION SYSTEMS— PART 1 EARTH STATIONS AND SPACECRAFT | October 2021 | RF/communications reference | V0.4.0 | C1 |
| 414.1 | B-3 | PSEUDO-NOISE (PN) RANGING SYSTEMS | January 2022 | RF/communications reference | V0.4.0 | C1 |
| 506.1 | B-1 | DELTA-DOR RAW DATA EXCHANGE FORMAT | June 2013 | OD reference | V0.5.0 | C1 |
| 431.1 | B-1 | VARIABLE CODED MODULATION PROTOCOL | February 2021 | RF/communications reference | V0.4.0 | C1 |
| 320.0 | M-7 | CCSDS SPACECRAFT IDENTIFICATION FIELD CODE ASSIGNMENT CONTROL PROCEDURES | November 2017 | scenario metadata | reference (unscheduled) | C1 |

## Complete catalog

The former heuristic 244-row table is replaced by the [245-family purpose catalog and 255-series inventory](ccsds-document-catalog.md). Each family has purpose, limits and a local reading entry. The [CSV](../ccsds-corpus-files.csv) covers all 496 files with hashes, roles, pages and purposes; [JSON](../ccsds-corpus-audit.json) adds identity basis, extraction coverage and audit limits. Neither contains standard body text. The former per-number current/historical binary classification is withdrawn in favor of positive per-file historical evidence.

## Gaps and replenishment flow

| Item | Resolution or remaining work |
|---|---|
| Unmapped 141x10 / 356xb1 | Covers identify 141.10-O-1 and 356.0-B-1 |
| Unmapped 912X1R1.99h | Mapped to 912.1 and flagged unauthorized internal draft |
| Misleading filenames | 230x0 is 230.1; both 431x0 files are 431.1 |
| Incomplete titles | Re-extracted/checked front-matter titles; 500.1 correctly identified as Delta-DOR |
| Scanned files | Two historical covers visually checked; bodies not fully OCRed |
| Current editions and new publications | Exhaustive official comparison remains open; no automatic download, replacement or historical deletion |

Replenishment sequence: register the gap/expected identifier → verify official source and authorization → obtain while retaining filename → check cover/revision/corrections → hash → update metadata/statistics/applicability → review and commit derived records. A downloaded publication does not establish protocol support. PDFs remain outside git. The 496/245/255 counts are a dated snapshot, not immutable future validation constants.

## Checksum notes

The [manifest](../ccsds-standards.sha256) retains original ordering and content: 496 lines of lowercase 64-character SHA-256, two spaces and relative filename, LF endings and one final newline. All 496 files match; none remain unmapped. JSON also records the manifest's own SHA-256 to pin this audit's basis.

On Linux/macOS, run `sha256sum -c ../ccsds-standards.sha256` from the local corpus folder; on Windows compare `Get-FileHash -Algorithm SHA256` for a chosen file with its manifest entry. Byte or filename changes require updated records. Matching hashes do not prove official origin or current status; official publications remain authoritative.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Re-audited 496 files, corrected 245 numbers/255 series, replaced heuristic titles and current-status claims, linked full scope catalog and metadata |
| 2026-11-08 | major | Fifth round: management rules add the "time definition" — 301.0-B-4 time codes and ADM/TDM time tags follow the CGPM-2026 freeze table, no leap seconds from 2027-05-20, TAI−UTC=37 s; historical leap seconds still parse, post-freeze 23:59:60 rejected; adds field-level check (standard unrevised) and specific `leap-seconds.md` links; full-NDM V0.1.0 conclusion unchanged |
| 2026-11-08 | major | Fourth round: records that CCSDS has no engineering/project standard; applicable-standards table adds 661.0 (XFDU) reference row (V0.2.0 evaluation, C1, no read/write); version definition adds "NDM is a message standard, XFDU is only a packaging candidate, does not replace `.stkcraft`"; full-NDM V0.1.0 conclusion unchanged |
| 2026-11-08 | major | Third round: NDM family (301.0, 502.0, 503.0, 504.0, 505.0, 508.0, 508.1, 509.0) target versions unified to V0.1.0, deepening/validation only from V0.2.0; RF/OD reference docs stay V0.4.0/V0.5.0 reference; adds version-definition management rule and standards-library cross-link |
| 2026-11-08 | major | Initial version: 496 PDFs / 244 document numbers / 524.9 MB statistics and 100–999 series distribution; read-only, not-in-git, quarterly checks and gap registration rules; 16 applicable-standards table; 244-document-number master table (script-generated from the local-library manifest); gaps and replenishment flow; 496-line SHA-256 checksum notes |
