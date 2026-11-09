# CCSDS adoption matrix and conformance plan

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

**Current owner constraint, 2026-11-09:** scientific exchange for every model uses applicable Blue Book formats and official schemas, preserving original NAIF inputs without default custom Protobuf/DYN science formats. See [scientific exchange](scientific-data-exchange.md). Local ODM 502.0-B-3 reading adds the previously omitted OCM. Historical release targets and project-defined levels below are planning, not implementation evidence or official CCSDS conformance levels. Link actual support to clauses, applicable ICS and tests.

This document answers three questions: which CCSDS standards STKCraft adopts, how deep each adoption is, and how we prove reads and writes are correct. The CCSDS-first exchange baseline is the NDM family; **from V0.1.0 the full NDM family is in delivery scope**, and from V0.2.0 only deepening and validation follow. The local standards-library size, gaps and management rules are in [`ccsds-standards.md`](ccsds-standards.md); the user standards library, validation profiles and citation provenance are in [`standards-library.md`](../standards-library.md); the files/interoperability system, corpus plan and acceptance are in [`file-format-parity.md`](file-format-parity.md); module placement is in [`architecture.md`](architecture.md). Historical delivery planning remains below; directions, levels, tests and version mappings are **target / estimated**, not statements of current complete implementation or measurement.

## CCSDS-first: the NDM family as exchange baseline

STKCraft's external navigation, attitude and tracking data exchange uses the CCSDS **NDM (Navigation Data Messages) family** as the sole specification baseline. The reason is not "the standard is more authoritative" but that it writes time systems, frames, units, required/optional fields and version numbers as decidable clauses, making conformance tests and third-party interoperability feasible; STK's `.e`, `.a`, `.vd` are proprietary keyword formats, imported read-only experimentally and not an exchange promise.

Internal Rust computation values directly carry standard meanings using existing TAI, ICRF km/km/s and radian conventions; these values implement standards rather than defining parallel exchange. `formats::ccsds` owns reading/writing, with necessary time/frame/unit transformations through domain modules. Standard validity, scientific readiness and evaluator support are separate. Callers do not duplicate OEM/TDM/XML parsers or repeatedly translate science into custom JSON/Protobuf models.

**V0.1.0 delivers the full NDM family, not split across releases:** ODM (OPM/OMM/OEM/OCM) read/write, ADM (AEM/APM/ACM) read/write, TDM read/write, NDM/XML read/write, time codes 301.0-B-4 read/write, CDM/RDM/PRM read-only — all in V0.1.0. From V0.2.0 no new CCSDS message families are added; only optional-field coverage, cross-version, oracle and C4 clause-matrix deepening and validation.

| Message family | Specification (document) | Messages | Internal mapping | Direction | Version |
|---|---|---|---|---|---|
| ODM | 502.0-B-3 | OPM, OMM, OEM, OCM | states, mean elements and comprehensive trajectory/physical/covariance/maneuver/perturbation/estimation data | read/write target with per-message/block acceptance; not an implementation claim | historical V0.1.0 target |
| ADM | 504.0-B-2 | AEM, APM, ACM | attitude (quaternions, Euler angles, rates) | read/write | V0.1.0 |
| TDM | 503.0-B-2 | tracking data message | measurements (range, range rate, angles, etc.) | read/write | V0.1.0 |
| NDM/XML | 505.0-B-3 | XML envelope | message envelope and namespaces | read/write | V0.1.0 |
| CDM | 508.0-B-1 | conjunction data message | conjunction event and relative state | read | V0.1.0 |
| RDM | 508.1-B-1 | re-entry data message | re-entry event | read | V0.1.0 |
| PRM | 509.0-B-1 | pointing request message | pointing requests | read | V0.1.0 |
| Time code | 301.0-B-4 | ASCII Time Code A/B | time-code/time-system mapping | read/write | V0.1.0 |
| Green Books | 500.0-G-4, 500.1-G-2, 500.2-G-3 | Navigation definitions, Delta-DOR performance and message overview | design reference | reference (C1) | throughout |

**Write-direction principle: write only fields we can guarantee.** Reads must map fully to the internal model or be explicitly rejected; writes only include fields that actually exist and never fabricate covariance, maneuvers, uncertainty or events. CDM, RDM and PRM are read-only in V0.1.0: their input depends on conjunction, re-entry and pointing analysis results, and writing would promise models we do not have; reading is field mapping and rejection paths, needs no analysis results, so it ships with the other NDM messages.

The internal implementation order remains "read before write, text before XML, ODM before others", but that is implementation order, not delivery versions: the external promise is one V0.1.0 full family. That way V0.1.0-exported OEM/OPM plus attitude, tracking and conjunction files can be consumed completely in the same first release.

Non-CCSDS external formats are not in the NDM baseline: TLE, SP3 and NAIF/SPICE kernels (`.bsp`, `.tpc`, `.tf`, `.tls`, `.ck`) are managed by their own parsers; NAIF/SPICE kernels are also V0.1.0 delivery, read by `ephem::kernel`, with matrices and corpus in [file-format-parity.md](file-format-parity.md). STK's `.e`, `.a`, `.vd` are read-only imports; failure is an error, no write-back.

### Time codes 301.0-B-4 and leap-second freeze

CCSDS time codes do not define a leap-second table; they require time tags with an explicit time system and instant, and leap seconds are decided by the UTC implementation. STKCraft follows the **CGPM 2026** decision: the 28th General Conference on Weights and Measures (2026-10-13 to 15, Versailles) decided to stop inserting leap seconds from **2027-05-20 (UTC)**, widening the maximum allowed UTC–UT1 deviation to **3,600 s (1 hour)**. Historical facts: from 1972 leap seconds kept UTC–UT1 within 0.9 s, with **27 positive leap seconds and no negative ones**; current **TAI−UTC = 37 s** (last leap second 2017-01-01). The deciding body is the **CGPM**, not the IAU.

Implementation: **no custom leap-second algorithm; a versioned data table drives it.** The time module records `leapSecondPolicy = CGPM-2026`, `leapSecondsFrozenAfter = 2027-05-20T00:00:00Z` and frozen offset **37 s**; 301.0-B-4 ASCII Time Code A/B read/write, ADM/TDM time tags and NAIF LSK all use the same table. Table details, historical leap-second list and boundary tests are in [leap-seconds.md](leap-seconds.md#impact-on-ccsds-time-codes-and-ndm-time-tags).

**Field-level check (301.0-B-4; the standard itself is unrevised).** 301.0-B-4's ASCII Time Code A/B (3.5.1) allows the seconds field to take a leap-second value; Annex A's binary CCS table gives Second-of-minute range 0–60 or 58 (for positive/negative leap seconds). Thus `60` is a standard-allowed historical leap-second representation and `58` corresponds to a negative leap second; this implementation maps through the historical table, never treating a minus sign as a number or `60` as an ordinary second. Rejecting `23:59:60` after 2027-05-20 is STKCraft's runtime time policy (CGPM-2026) enforced at the parse layer, **not a change to the 301.0-B-4 field range**; historical messages still parse per the standard field. Field-level implementation and rejection paths live in `formats::ccsds::timecode`; test samples are in [leap-seconds.md](leap-seconds.md#test-matrix).

Boundaries for 301.0-B-4:

| Period | UTC leap seconds | Time-code behaviour |
|---|---|---|
| 1972 to 2017-01-01 | 27 positive leap seconds, including 2016-12-31 23:59:60 | **historical time codes still parse**; seconds field 60 is valid and maps to TAI; old data is not rejected because of the freeze |
| 2017-01-02 to 2027-05-19 | no new leap seconds | parse by table; TAI−UTC stays 37 s |
| from 2027-05-20 | no more leap seconds | time codes do not produce 23:59:60; input 23:59:60 is explicitly rejected (invalid after freeze); UTC–TAI offset frozen at 37 s; no new algorithm |
| ADM/TDM time tags at any time | same | share the table; reading old and writing new messages never guesses the offset |

Write rules: after 2027-05-20 use the frozen table and never produce second 60; reading historical codes preserves the original UTC representation and TAI mapping and never "corrects" 23:59:60 to 23:59:59 or the next 00:00:00; post-freeze 23:59:60 is invalid input, explicitly rejected with time and reason. Time tags whose time system or table version cannot be determined are also rejected, never guessed.

**This does not change the full-NDM V0.1.0 conclusion**: 301.0-B-4 remains V0.1.0 read/write at C2/C3; the leap-second freeze is an implementation constraint on the time module and time-code table, not a new message family or version scope. Tests cover the 2016-12-31 historical leap second, 2027-05-19/20 boundary, post-freeze 23:59:60 rejection, and time-code round trips.

## CCSDS has no engineering/project standard

The CCSDS specification system defines **messages, data-unit packaging, time and formats**, and **does not define an engineering/project model standard**: there is no standard format for "scenario/object tree/properties/task sequences". Engineering/project formats are tool-defined — STK uses `.sc` scenario folders (no public schema), STKCraft uses `.stkcraft`. This section states that fact and the XFDU boundary, avoiding mistaking a message standard for an engineering standard or claiming "a CCSDS project format".

| Standard/format | Nature | Relation to engineering model | Decision |
|---|---|---|---|
| NDM (ODM/ADM/TDM/CDM/RDM/PRM/NDM-XML) | message standard | data content for one exchange; does not describe object trees, properties or tasks | external data exchange baseline; V0.1.0 full family read/write or read-only (above) |
| XFDU (661.0-B-1, XML Formatted Data Unit) | data-unit packaging standard | packages data objects, metadata and content into a data unit; defines no engineering objects/properties/commands | export/archive packaging candidate only, evaluated in V0.2.0; C1; does not replace `.stkcraft` |
| Time codes (301.0-B-4) | time representation standard | only time codes, not an engineering model | V0.1.0 read/write |
| `.stkcraft` | project-native engineering format | scenario, object tree, properties, units, access results, view state | native save format; V0.1.0 hardens schema/migration/atomic writes/hostile input |
| STK `.sc` / `.sa` | STK proprietary engineering format | scenario folder + per-object files, no public schema | V0.1.0 read-only import (directory sniffing, per-item reporting, no write-back); no full-fidelity promise |

**Decisions:**

1. **NDM for exchange, not as an engineering model.** Do not assemble OEM/OPM messages into an engineering format and do not claim "saving scenarios with CCSDS".
2. **XFDU only as an export/archive candidate.** If V0.2.0 evaluation finds a need for unified archive/export packaging, XFDU may be an outer-container candidate; it will not become a scenario/object model or change `.stkcraft`'s native status. V0.1.0 implements no XFDU read/write, no XML Schema validation, and does not put XFDU into project files.
3. **`.stkcraft` remains the native engineering format.** Save/reopen/migration/atomic writes and import/export closure live in the native format; switching to XFDU requires a separate ADR and compatibility/migration plan, not a side change this round.
4. **This does not change the full-NDM V0.1.0 conclusion.** 661.0 is a reference (C1), not V0.1.0 delivery, and does not affect NDM C2/C3 and test gates.

Engineering-format implementation and `.sc` import fidelity grades are in [file-format-parity.md](file-format-parity.md); the project-format decision is ADR-0004 (created this round, recording read-only STK `.sc` import, native `.stkcraft` and the XFDU boundary).

## Adoption matrix for 17 applicable standards

The 17 rows correspond one-to-one with the applicable-standards table in [ccsds-standards.md](ccsds-standards.md#applicable-standards); bibliographic information was rechecked by the 2026-11-09 corpus audit. Local reading baselines are not official latest-edition claims; see the [guide](ccsds-library-guide.md) for purposes and edition roles. Levels are the internal C0–C4 depth grading defined below. The version column lists only actions added or completed in that version; `—` means not involved. The "out of scope" column includes V0.3.0/V0.4.0 reference use and never-implemented items. **All read/write and read-only actions for the 8 NDM implementation standards (301.0, 502.0, 503.0, 504.0, 505.0, 508.0, 508.1, 509.0) are in V0.1.0; V0.2.0/V0.5.0/V0.6.0 "deepening/validation" adds no read/write actions.** Test methods are in [conformance test plan](#conformance-test-plan).

| Document | Title | Module | Direction | Level | V0.1.0 | V0.2.0 | V0.5.0 | V0.6.0 | Out of scope | Test method |
|---|---|---|---|---|---|---|---|---|---|---|
| 301.0 | TIME CODE FORMATS | `time` + `formats::ccsds::timecode` | read/write | C2/C3 | read/write (including CGPM-2026 freeze table) | deepening/validation | — | — | — | synthetic time codes + historical leap second/2027 freeze boundary + round trip |
| 500.0 | NAVIGATION DATA— DEFINITIONS AND CONVENTIONS | reference | reference | C1 | reference | reference | reference | reference | — | clause/term comparison review (no code) |
| 500.1 | DELTA-DOR— TECHNICAL CHARACTERISTICS AND PERFORMANCE | reference | reference | C1 | reference | reference | reference | reference | — | Delta-DOR characteristics/performance review (no code) |
| 500.2 | NAVIGATION DATA MESSAGES OVERVIEW | reference | reference | C1 | reference | reference | reference | reference | — | message-family mapping review (no code) |
| 502.0 | ORBIT DATA MESSAGES | `formats::ccsds::odm` | read/write | C3 | OPM/OMM/OEM/OCM full read/write | deepening/validation | — | — | — | synthetic OPM/OMM/OEM/OCM + round trip + independent parser |
| 503.0 | TRACKING DATA MESSAGE | `formats::ccsds::tdm` | read/write | C3 | read/write | deepening/validation | — | — | — | synthetic TDM + round trip + independent parser |
| 504.0 | ATTITUDE DATA MESSAGES | `formats::ccsds::adm` | read/write | C3 | read/write | deepening/validation | — | — | — | synthetic AEM/APM/ACM + round trip + independent parser |
| 505.0 | XML SPECIFICATION FOR NAVIGATION DATA MESSAGES | `formats::ccsds::ndm_xml` | read/write | C2/C3 | read/write | deepening/validation | — | — | — | synthetic XML + depth/entity/negative samples + round trip |
| 508.0 | CONJUNCTION DATA MESSAGE | `formats::ccsds::cdm` | read | C2 | read | deepening/validation | deepening (conjunction analysis) | — | — | synthetic CDM + field mapping + negative samples |
| 508.1 | RE-ENTRY DATA MESSAGE | `formats::ccsds::rdm` | read | C2 | read | deepening/validation | — | deepening (re-entry analysis) | — | synthetic RDM + field mapping + negative samples |
| 509.0 | POINTING REQUEST MESSAGE | `formats::ccsds::prm` | read | C2 | read | deepening/validation | — | deepening (pointing analysis) | — | synthetic PRM + field mapping + negative samples |
| 661.0 | XML FORMATTED DATA UNIT (XFDU) STRUCTURE AND CONSTRUCTION RULES | export/archive packaging reference | reference | C1 | — | evaluation (export/archive packaging) | — | — | no engineering model; does not replace `.stkcraft` | structure/packaging comparison review (no code) |
| 401.0 | RADIO FREQUENCY AND MODULATION SYSTEMS— PART 1 EARTH STATIONS AND SPACECRAFT | RF/communications reference | reference | C1 | — | — | — | — | V0.4.0 reference; no read/write | terminology/model comparison review (no code) |
| 414.1 | PSEUDO-NOISE (PN) RANGING SYSTEMS | RF/communications reference | reference | C1 | — | — | — | — | V0.4.0 reference; no read/write | ranging-model comparison review (no code) |
| 431.1 | VARIABLE CODED MODULATION PROTOCOL | RF/communications reference | reference | C1 | — | — | — | — | V0.4.0 reference; no read/write | modulation-protocol terminology review (no code) |
| 506.1 | DELTA-DOR RAW DATA EXCHANGE FORMAT | OD reference | reference | C1 | — | — | reference | — | V0.5.0 reference; no read/write | observation-model comparison review (no code) |
| 320.0 | CCSDS SPACECRAFT IDENTIFICATION FIELD CODE ASSIGNMENT CONTROL PROCEDURES | scenario metadata | reference | C1 | reference | reference | reference | reference | — | scenario-identifier field check (no code) |

Table notes:

- `C2/C3` means the same document reaches C2 for reading and C3 for writing, not a vague intermediate level; only 301.0 and 505.0 have `C2/C3`.
- The 17 applicable standards have no C4 and no C0; C0 is used for the 228 document numbers outside this matrix (not adopted, indexed only).
- Direction "read" does not mean "parses all optional fields"; optional fields are read under C2 rules or explicitly recorded as "ignored", never silently dropped.
- The complete 500.1 title identifies Delta-DOR performance, not generic propagator performance; 505.0 now has its complete XML specification title. See the [catalog](ccsds-document-catalog.md) for purposes and review limits.
- 500.0, 500.1, 500.2 and 320.0 are C1 references producing no code; 401.0, 414.1, 431.1 reference V0.4.0 and 506.1 references V0.5.0, none entering NDM delivery promises.
- 661.0 (XFDU) is a data-unit packaging standard, not an engineering/project standard; only a V0.2.0 export/archive packaging candidate (C1), not V0.1.0, not a replacement for `.stkcraft`; see [CCSDS has no engineering/project standard](#ccsds-has-no-engineeringproject-standard).

## Conformance levels C0–C4

C0–C4 are STKCraft internal adoption-depth levels, **not CCSDS official certification**; CCSDS has no product certification program. Levels determine code commitments, test evidence and release gates; upgrading a level requires evidence, not just wording changes in docs.

| Level | Name | Code commitment | Minimum evidence | Currently applies |
|---|---|---|---|---|
| C0 | not adopted / indexed only | no code, no parse, no write; appears only in the index | none | the other 228 document numbers |
| C1 | reference | design review, terminology/model comparison only; no file read/write | document number and clause citations; terminology/model mapping review record | 500.0, 500.1, 500.2, 320.0, 661.0, 401.0, 414.1, 431.1, 506.1 |
| C2 | read-only | parse and map to the internal model; unknown/invalid input explicitly rejected; no write-back | minimum legal, full-field, boundary and negative samples; input limits; no panic | 508.0, 508.1, 509.0 (all V0.1.0); 301.0 and 505.0 read paths included in C3 |
| C3 | read/write | bidirectional on top of C2; written files readable by independent parsers; field-by-field round trip | C2 evidence + round trip + independent parser + numerical consistency with internal model | 301.0, 502.0, 503.0, 504.0, 505.0 (all V0.1.0) |
| C4 | full conformance | clause-by-clause mandatory and optional coverage, error handling, cross-version; third-party interop; release gate | clause matrix + third-party interop record + regression + release-gate evidence | none currently; upgrade needs owner scheduling |

Notes:

- Levels apply to **document numbers**, not every chapter of a PDF; e.g. 502.0 C3 covers the OPM/OMM/OEM/OCM field set we implement; unimplemented optional fields are rejected or ignored and recorded under C2 rules.
- External wording only says "implemented at C3 for 502.0-B-3", never "compliant with CCSDS" or "CCSDS-certified"; the latter has no basis.
- Level-upgrade thresholds are in [conformance test plan](#conformance-test-plan) and [version mapping](#version-mapping); without evidence, keep the level.
- **Putting the full family into V0.1.0 does not change level thresholds**: C2/C3 evidence is still delivered all at once in V0.1.0 acceptance gates; V0.2.0 deepening does not automatically upgrade to C4.

## Conformance test plan

### Sample strategy: synthetic samples

Each message type has at least four **synthetic sample** classes; standard examples are never copied:

1. **minimum legal**: only required fields; fully parsed and mapped.
2. **all fields**: covers all optional fields and sections we promise to support; used for field mapping and round trips.
3. **boundary**: minimum/maximum times, leap-second boundaries, legal unit/frame boundaries, array-length caps, numeric-precision boundaries.
4. **invalid**: missing required fields, out-of-range values, unknown enums, wrong version, bad encoding, truncated files; must error, not guess or partially load.

Rules:

- Samples are generated by a test-sample builder with values from independent calculations or public constants (analytical orbits, time-code definitions), **not copied** from standard example messages, tables or appendices; "equivalent rewriting" means regenerating with changed object names, times, values and order, keeping no original fragments.
- Version fields must be asserted; unknown versions are rejected with a "which version is required" error, no downgrade or guessing.
- write→read→field-by-field comparison; textual differences (whitespace, case, number style) do not pass; values compared with field tolerances (time µs, position m, velocity mm/s, target tolerances).
- Self-read/self-write is not interoperability: C3 written files must be read by an independent parser (owner oracle or an allowlisted library).
- **Full-family coverage**: all 8 NDM implementation standards have minimum/full-field/boundary/invalid samples in the repository before V0.1.0 acceptance; CDM/RDM/PRM C2 samples additionally cover the "read only, no write" path.

### Boundaries and error messages

- **Input limits**: file size, line length, field count, array length, XML depth/entities/namespaces, string length, repeated-section count; over-limit errors, no truncation or silent drop.
- **Time**: historical leap seconds (including 2016-12-31 23:59:60), 2027-05-19/20 freeze boundary, no and rejection of 23:59:60 after freeze, UTC/TAI/GPS/TT mapping, MJD/JD and calendar boundaries, ASCII Time Code A/B field width and precision; leap-second table, policy and test matrix in [leap-seconds.md](leap-seconds.md#test-matrix).
- **Frames and units**: frame name and epoch explicit; unknown frames rejected; units interpreted per specification, no implicit conversion; angle/distance conversion only in the display layer.
- **Numbers**: NaN/Inf rejected; exponent form accepted; overflow, overly long numbers and precision truncation have explicit errors.
- **Error messages**: must include filename, line number or byte offset, field name, reason and suggestion; never echo whole file content; error types assertable; no input may panic or time out.
- **Negative corpus**: truncated files, wrong version, non-UTF-8/ASCII, duplicate keys, unknown required sections, XML entity expansion, oversized attributes; fuzzing with fixed seeds and corpus limits; crash or timeout is failure.
- **Test limits**: parse memory and time per file within the input limits in [architecture.md](architecture.md); large files (long arcs, many state segments) have dedicated benchmarks in [hardware-parity.md](hardware-parity.md).

### Interoperability and oracle

- **STK 13.1.0 (owner-run oracle)**: runs only on a legal installation, imports our OEM/OPM/time codes, exports STK OEM for numerical/field comparison; never copy STK-generated files into the repository, never read STK installation contents, never commit STK products.
- **Third-party parsers**: candidates must be on the Craft licence allowlist and approved by the owner; no GPL/LGPL/AGPL implementations, no linking CSPICE (C FFI needs unsafe and NAIF redistribution is restricted). nyx-space may only be run black-box for comparison (AGPL-3.0: no source reading, no dependency, no copying output text).
- **Oracle records**: date, STK/parser version, input SHA-256, tolerance, expected vs actual, executor; recorded in owner release evidence, not in CI. Before execution, docs say target/unverified only, never "aligned".
- **CI**: runs synthetic samples, negative samples, round trips and an allowlisted independent parser; CI does not install STK or download NAIF kernels. The oracle is a manual release-gate step, not a CI step.

### No copying of standard example text

- Cite only document numbers, titles, clause numbers and self-written summaries; do not paste standard body text, tables, figures, example messages or appendices.
- Clauses needing verbatim checking are internal review notes only, never in the repository, commit messages or issue bodies.
- All test messages are synthetic; the corpus stores only synthetic samples and our own exports, no standard PDF excerpts.
- The local library is a read-only snapshot; PDFs are not in git, not in release packages, not in CI caches (see [ccsds-standards.md](ccsds-standards.md#management-rules)).

### Test gates

| Version | CCSDS conformance gate | Evidence |
|---|---|---|
| V0.1.0 | conformance suite and negative cases; 301.0-B-4 read/write (including CGPM-2026 freeze table); 502.0-B-3 OPM/OMM/OEM/OCM full read/write; 503.0-B-2 full read/write; 504.0-B-2 full read/write; 505.0-B-3 read/write; 508.0-B-1 read; 508.1-B-1 read; 509.0-B-1 read | all C2/C3 evidence + negative samples + independent parser + no panic; samples for all 8 implementation standards in the repository; 2016 historical leap second, 2027-05-19/20 boundary, post-freeze 23:59:60 rejection tests pass |
| V0.2.0 | deepening/validation: optional-field coverage, cross-version, oracle records, C4 clause-matrix pre-study; XFDU export/archive packaging evaluation (C1, no engineering model); no new message families | new oracle records; C4 pre-study conclusion; XFDU evaluation conclusion (separate ADR if adopted); full regression green |
| V0.5.0 | CDM deepening: reading linked with OD/conjunction analysis; writing still not done | CDM field mapping and negative-sample regression; analysis-link tests |
| V0.6.0 | RDM/PRM deepening: reading linked with re-entry/pointing analysis; writing still not done | RDM/PRM field mapping and negative-sample regression; analysis-link tests |
| C4 (unscheduled) | clause matrix + third-party interop + release gate | clause-by-clause evidence; no claim before completion |

CCSDS conformance tests are part of the release gate; do not release without passing, and release notes must state the current level (see [releasing.md](releasing.md)).

## Version mapping

| Version | CCSDS delivery (this document's scope) | Not in that version |
|---|---|---|
| **V0.1.0** | conformance suite and negative cases; 301.0-B-4 read/write (including CGPM-2026 freeze table); 502.0-B-3 OPM/OMM/OEM/OCM full read/write; 503.0-B-2 read/write; 504.0-B-2 read/write; 505.0-B-3 read/write; 508.0-B-1 read; 508.1-B-1 read; 509.0-B-1 read | no NDM-family gaps; XFDU (V0.2.0 evaluation); C4 |
| **V0.2.0** | deepening/validation: optional fields, cross-version, oracle records, C4 clause-matrix pre-study; XFDU export/archive packaging evaluation (C1, no engineering model); no new message families | new CCSDS message families; C4 |
| **V0.5.0** | CDM reading linked with OD/conjunction analysis (deepening); CDM writing still not done | RDM/PRM deepening; CDM write; C4 |
| **V0.6.0** | RDM/PRM reading linked with re-entry/pointing analysis (deepening); writing still not done | CDM write; C4 |
| **V1.0.0** | C4 evaluation; no new CCSDS message families promised | document numbers not in this matrix; C4 |

Why this order:

1. **Standard compliance is a first-release promise.** Users require strict CCSDS adherence and NDM is the exchange baseline; if V0.1.0 only did part of ODM, exported scenarios could not be fully consumed by same-version attitude/tracking/conjunction tools — first release incompatible.
2. **Internally still read before write.** Read failures are "reject"; write failures are "wrong data output"; implementation first completes read paths and the error model, then enables write, but delivery versions are unified.
3. **Text before XML.** ODM/ADM/TDM KVN text first, NDM/XML as envelope later; both within V0.1.0.
4. **CDM/RDM/PRM read-only first.** Reading needs only field mapping and rejection paths; writing needs OD/conjunction/re-entry/pointing models that V0.1.0 lacks, so reading enters V0.1.0 and writing is not promised.
5. **Deepening from V0.2.0.** Optional-field coverage, cross-version combinations, oracle and C4 clause matrix are quality work, not new message families; V0.2.0 does not block first-release compliance.

Relation to file-dimension numbers: V0.1.0's "files and interoperability" dimension target is **40%** (one of ten dimensions, see [target-app-parity.md](target-app-parity.md)); CCSDS is the largest part, and the detailed format matrix, corpus and effort are in [file-format-parity.md](file-format-parity.md) and [gaps.md](gaps.md). If this document's version scope conflicts with those two, the file-dimension matrix and gap effort prevail; this document explains the CCSDS part only.

## Relationship with file formats, standards library and architecture

- **[file-format-parity.md](file-format-parity.md)**: OEM/OMM/OPM, AEM, TDM, CDM, RDM, PRM and time-code rows in the fidelity matrix correspond one-to-one with the 17 rows here; synthetic-sample rules in the corpus plan match this document's sample strategy; owner-oracle interoperability matches this document's "interoperability and oracle". This document does not repeat that document's dimension scores and effort.
- **[leap-seconds.md](leap-seconds.md#summary-of-conclusions)**: the sole basis for the leap-second policy, historical leap-second list, 2027-05-20 freeze and boundary tests; 301.0-B-4, ADM/TDM time tags and NAIF LSK here all use that table, not repeated data.
- **[standards-library.md](../standards-library.md)**: the user standards library is used for validation profiles and citation provenance; it does not change this document's C0–C4 levels, only compares "user-declared NDM/kernel versions" with implemented versions and gives reports document id, version, SHA-256 and page. Library content does not replace the local CCSDS library.
- **[architecture.md](architecture.md)**: module names follow the architecture — `formats::ccsds::odm`, `adm`, `tdm`, `cdm`, `rdm`, `prm`, `ndm_xml`, `timecode`, with time codes also touching `time`; rename both places together. Parse limits and the error model are in the architecture's security section.
- **[gaps.md](gaps.md)**: FF/N rows are the work list; this document defines acceptance and levels, not effort figures.
- **[target-app-parity.md](target-app-parity.md)**: CCSDS interoperability measurements against STK go into owner evidence; before recording, every "matches STK" here is target.
- **[releasing.md](releasing.md)**: the release gate includes CCSDS conformance tests; release packages do not include the local standards library or standard PDFs.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Linked complete corpus applicability research; corrected 431.1 and Delta-DOR identities/titles and the 228 remaining-number count; implementation scope unchanged |
| 2026-11-09 | major | Require native Blue Book scientific exchange, include OCM and distinguish standard semantics from implementation; historical targets/project levels are not conformance evidence |
| 2026-11-08 | major | Fifth round: 301.0-B-4 time codes and ADM/TDM time tags follow the CGPM-2026 freeze table — no leap seconds from 2027-05-20, TAI−UTC=37 s, historical leap seconds (including 2016-12-31 23:59:60) still parse; cites specific `leap-seconds.md` sections; adds field-level check (ASCII A/B 3.5.1 and Annex A 60/58 ranges, standard unrevised); tests and V0.1.0 gate synchronized; full-NDM V0.1.0 conclusion unchanged |
| 2026-11-08 | major | Fourth round: added "CCSDS has no engineering/project standard" — NDM is a message standard, XFDU (661.0-B-1) only a V0.2.0 export/archive packaging candidate, `.stkcraft` remains native engineering format; applicable matrix adds 661.0 reference row (C1), C0/counts synchronized; files dimension target 40%; full-NDM V0.1.0 conclusion unchanged |
| 2026-11-08 | major | Third round: full NDM family moved into V0.1.0 (ODM full read/write, ADM/TDM/NDM-XML full read/write, time codes, CDM/RDM/PRM read-only); from V0.2.0 only deepening/validation; matrix version columns, test gates, C0–C4 applicability and version mapping synchronized; adds standards-library/validation-profile cross-links; files dimension target 36% |
| 2026-11-08 | major | Initial version: CCSDS-first and NDM exchange baseline; adoption matrix for 16 applicable standards (module, direction, C0–C4, version, test method); C0–C4 definitions; conformance test plan (synthetic samples/boundary errors/owner oracle/no copied text); V0.1.0–V1.0.0 version mapping |
