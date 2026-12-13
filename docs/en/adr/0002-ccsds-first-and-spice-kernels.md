> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# ADR 0002: CCSDS-first and an in-house NAIF kernel reader

- **Status:** Accepted (2026-11-08)
- **Date:** 2026-11-08
- **Scope:** All versions; the full CCSDS NDM family and NAIF kernel reading both start in V0.1.0
- **Related:** [architecture.md](../architecture.md), [ccsds-parity.md](../../ccsds-parity.md), [ccsds-standards.md](../../ccsds-standards.md), [file-format-parity.md](../file-format-parity.md), [ADR 0001](0001-clean-room-and-open-standards.md)


**2026-11-09 amendment:** Pure-Rust readers and dependency exclusions remain accepted. Scientific exchange, source readiness and deployment decisions follow [design realignment](../design-realignment.md), [scientific exchange](../scientific-data-exchange.md) and [runtime contracts](../runtime-and-data-services.md). Original version labels are historical targets, not completed capabilities. This amendment updates technical assumptions without adding dependencies or redistribution authorization.

## Context

This round the user supplied four kinds of material usable directly for design: a local CCSDS standards
library (`docs/ccsds_standards/`, 496 PDFs, 245 document numbers / 255 series, 524.9 MiB), public STK DevKit documentation
(Object Model, Connect, PySTK, STK Engine, STK X), the NAIF/NASA SPICE Toolkit with public kernels, and Rust
ecosystem libraries such as nyx-space and ANISE/hifitime. They answer three questions respectively: which
specification governs external data exchange, how ephemerides and coordinates read industry-standard kernels,
and which ready-made libraries are usable.

Of the three, the first two are capability questions and the third is licensing and engineering constraints.
The Craft house rules require clean-room development, a licence allowlist, "never crash and no unsafe";
STKCraft is MIT OR Apache-2.0 and must guarantee that every dependency is redistributable and every number is
independently verifiable. Any ready-made library that "saves time" but crosses these lines cannot enter the
dependency set.

Verified licences and facts (a writing basis, not legal advice):

| Component | Licence/rules | Meaning for this project |
|---|---|---|
| nyx-space | AGPL-3.0 (premium features under a separate commercial dual licence) | Must not be a dependency; house rules forbid reading its source; at most run synthetic cases black-box as an oracle |
| hifitime | MPL-2.0 | Not on the licence allowlist; no dependency; time semantics are reference only, calendar arithmetic stays on `chrono` |
| ANISE | MPL-2.0; supports BSP/SPK, BPC/PCK; text kernels must be converted to `.pca`/`.lka`; no CK/DSK/IK/EK | No dependency; reference for kernel formats and behaviour only |
| NASA SPICE Toolkit / CSPICE | NAIF rules: commercial use allowed, no fee; **redistribution of an unmodified toolkit requires NAIF written permission**; not OSI open source; C library | Never link or bundle; owner-run black-box oracle and public documentation source only |
| SPICE kernel data | Distributed by NAIF, downloadable and redistributable (unmodified with attribution; modified versions must be renamed and note the modifier) | Metadata and download list may be committed; binary kernels live in the corpus/downloads, never in the main repository |
| STK DevKit | Public documentation (`help.agi.com/stkdevkit`) | Interface-semantics comparison only; never copy help text, examples or headers |


The earlier V0.1.0 interoperability design centred on "OEM + CSV + TLE", with few formats that each went their
own way: CSV used custom column definitions, OEM covered only ephemerides, and attitude and tracking had no
standard exit. The local CCSDS library the user supplied changes that premise — since industry standards
already cover orbits, attitude, tracking, conjunction and time codes in full, keeping custom formats only adds
parser, test and migration cost and turns "readable by independent tools" into an unverifiable sentence.
CCSDS-first therefore does not mean "supporting a few more extensions"; it means unifying the external
exchange data model on one set of public specifications.

The ADR therefore fixes three things: the specification baseline for external data exchange, the
implementation route for kernel reading, and the dependency/licence boundary. It also explains why "just use
some library" was rejected.

## Decision

### 1. CCSDS-first: external navigation data uses the NDM family as its specification baseline

- **Specification family.** External orbit, attitude, tracking and conjunction data always goes through the
  CCSDS NDM family: ODM (CCSDS 502.0-B-3, covering OPM/OMM/OEM/OCM), ADM (504.0-B-2, covering AEM/APM/ACM), TDM
  (503.0-B-2), NDM/XML (505.0-B-3), CDM (508.0-B-1, approved read-only scope), RDM (508.1-B-1), PRM (509.0-B-1), time codes
  (301.0-B-4); Green Books 500.0-G-4, 500.1-G-2, 500.2-G-3 are references. RF/OD-related 401.0-B-32, 414.1-B-3,
  431.1-B-1 and 506.1-B-1 are references for later versions only and do not enter V0.1.0.
- **Single entry point.** All parsing and serialization happens inside `formats::ccsds`; callers must not write
  ad-hoc parsers. Submodules follow message families: `odm`, `adm`, `tdm`, `cdm`, `ndm_xml`, `timecode`,
  `common`; KVN text and XML parse into the same internal types, and writing chooses the encoding the caller
  asks for.
- **Internal alignment.** Reuse standard semantics in typed computation values without declaring native JSON a CCSDS-equivalent 1:1 model. OPM instantaneous states, OMM mean elements, OEM samples and OCM blocks remain distinct. Preserve original references, versions, fields and declared conversion/loss behavior. Native organization/schema follow actual source and explicit migrations.
- **Local standards library.** `docs/ccsds_standards/` is a read-only reference library; the PDFs themselves
  are not committed. The index and checksums ([ccsds-standards.md](../../ccsds-standards.md),
  `ccsds-standards.sha256`) and the adoption matrix ([ccsds-parity.md](../../ccsds-parity.md)) are committed.
  Implementation relies only on document numbers, titles, clause numbers and self-written summaries; never
  paste standard text, tables or examples into code or documentation.
- **Version management.** Pin the selected document/color/issue/amendments, official schemas/registries and hashes. A higher issue or absence of a historical notice does not certify current status. Exhaustive official edition verification remains open. C0–C4 are internal planning depths, not official certification.
- **V0.1.0 scope.** Read/write the whole NDM family: ODM (OPM/OMM/OEM/OCM), ADM (AEM/APM/ACM), TDM, NDM/XML
  (read/write), time codes 301.0-B-4; CDM/RDM/PRM read-only; conformance suite and negative cases. The
  "file and interoperability" dimension target is 36%, driven by complete NDM read/write and conformance
  evidence, not read-only import alone.

### 2. In-house `ephem::kernel`: a read-only reader for NAIF kernels

- **Format scope (V0.1.0).** SPK Type 2/3 (Chebyshev), Type 9/13 (Lagrange/Hermite; 13 supports unequal-step
  Hermite), BPC and text PCK, FK, LSK, CK, meta-kernels. No DSK (evaluated before V1.0); IK/EK not planned.
  All formats are implemented from NAIF public documentation (including the SPK/BPC/PCK/FK/LSK required
  reading), never from CSPICE or ANISE source.
- **Read-only data source.** Loaded kernels form an immutable KernelSet shareable by many computations; the
  parser validates the DAF header, byte order, record size, segment types and time coverage, returning
  locatable errors on any inconsistency. Uses safe file reads and bounded caches, no `mmap` (needs
  `unsafe`), no C linking.
- **Internal output representation.** Interpret each kernel type’s time and frame semantics. SPK epochs use TDB seconds past J2000; CK time needs SCLK interpretation. Convert through pinned time/frame contexts into computation views while preserving source context. The internal instant `Epoch` (integer TAI nanoseconds) has its own documented epoch. LSK is time-conversion input, not a generic parser for every kernel time tag; policy conflicts report explicitly.
- **Data management.** NAIF is required for selected formal natural ephemerides/geometry. Prepare the relevant pinned core/task data before computation and report missing coverage without silent analytical substitution. Keep originals external and read-only; use local originals/full-file caches before measured byte-block extensions. No blanket redistribution permission is granted here; source-specific constraints and approval still apply.
- **Conformance targets.** Owner-run black-box comparison with CSPICE: position difference < 1e-6 km (target,
  unverified); interpolation error against the source kernel recorded in result metadata; load/query
  benchmarks in [hardware-parity.md](../../hardware-parity.md) (1 GB SPK load < 2 s, 1M queries/s single core
  are targets).

### 3. Dependency and licence boundary

- **Dependency allowlist.** Only dependencies inside the Craft licence allowlist: `chrono` (MIT OR
  Apache-2.0), `nalgebra` (Apache-2.0), `serde`/`serde_json` (MIT OR Apache-2.0), `wgpu` (MIT OR Apache-2.0),
  `egui`/`eframe` (Craft fork, MIT OR Apache-2.0), and an MIT-licensed XML parsing library (candidate, needs
  audit). A new dependency must state its purpose, licence and alternatives in the change description and be
  recorded in NOTICE/ATTRIBUTION.
- **Explicitly not dependencies.** ANISE (MPL-2.0), hifitime (MPL-2.0) and nyx-space (AGPL-3.0) are not on the
  allowlist; CSPICE is a C library under NAIF redistribution rules and linking it needs `unsafe`. MPL/AGPL/
  proprietary dependencies are never introduced; if truly needed, the owner decides, a separate ADR is written
  and NOTICE is updated — the default is "no".
- **No unsafe.** The workspace sets `unsafe_code = "forbid"`. CSPICE's FFI directly violates this, so it is
  excluded by design now, not "evaluated later"; the in-house reader is a direct product of this rule.
- **Oracle policy.** CSPICE and nyx serve only as owner-run black-box comparisons (run then compare numbers),
  never in CI; nyx is AGPL, never read or linked; ANISE is a format reference only. Comparison results,
  environment and limits are recorded in [target-app-parity.md](../../target-app-parity.md), never written as
  "measured".

### 4. Relationship to clean room and public specifications

CCSDS standards, NAIF documentation and IERS/IAU documentation are public specifications and may serve as the
implementation basis; the STK DevKit is used only for interface-semantics comparison. Both allow only "read the
specification, write our own implementation and test messages": never copy text, tables, examples, headers or
help text. All test messages are self-authored; official examples are used only after an "equivalent rewrite".
This boundary matches [ADR 0001](0001-clean-room-and-open-standards.md); this ADR only adds "where the
specifications come from and how data is read".

### 5. Implementation order and verification gates

- **Order.** V0.1.0: time codes (301.0-B-4) → NDM/XML read/write skeleton (505.0-B-3) → OMM/OPM/OEM read/write
  (502.0-B-3) → ADM (AEM/APM/ACM) and TDM → conformance framework and negative cases → SPK 2/3/9/13 →
  BPC/text PCK/FK/LSK/CK/meta-kernel → kernel download and verification; CDM/RDM/PRM read-only. No DSK
  (evaluated before V1.0).
- **Conformance levels.** The adoption matrix uses C0–C4: C0 not applicable; C1 syntax readable; C2 semantics
  correctly mapped to the internal model; C3 bidirectional round-trip consistent; C4 results agree with
  official or independent tools. V0.1.0 targets NDM family read/write C3, time codes C3, CDM/RDM/PRM read-only
  C2, and kernel reading with "agreement with the CSPICE owner-run comparison" as the C4 evidence source.
- **Test before implementation.** For each format, write self-authored test messages and negative cases first,
  then the parser; errors must locate the line/column/element path; unsupported optional blocks are skipped
  with a `warning`, missing required blocks fail the whole message — "parse halfway then continue" is not
  allowed.
- **Gates.** The CCSDS conformance suite and kernel regression run in CI; owner-run comparisons (CSPICE/nyx) do
  not, but every comparison records versions, kernel hashes and differences. Without this evidence,
  documentation may not claim "conformant" or "measured".

## Consequences

- **Effort.** V0.1.0 M8 is **155–235 agent-hours**, V0.1.0 total **1,260–1,950**; V0.2.0 increment **420–580**;
  the ladder after V0.1.0 totals **2,520–3,840**; full parity **3,840–5,890**. Headline numbers (breadth ≈17%
  (90/540), readiness ≈29%, mainstream ≈24%, essentials ≈39%) follow the fourth round.
- **Test assets.** Needs a CCSDS conformance suite (self-authored positive/boundary/negative messages), NAIF
  kernel regression fixtures (public kernels trimmed into the corpus, pinned by SHA-256), NDM large-message
  parsing benchmarks and kernel load/query benchmarks. These exceed the original V0.1.0 plan but are reusable
  and auditable.
- **Maintenance burden.** Check CCSDS revisions quarterly; kernel versions must pin hashes and be recorded in
  the project manifest; NDM/XML schema evolution and DAF variants need continuous regression; CSPICE/nyx
  comparisons depend on the owner's licensed environment and cannot be automated.
- **Risks.** The effort of in-house DAF/SPK/BPC parsing and its edge conditions (cross-segment, out-of-range,
  corrupted files) are the main technical risk; element-level NDM/XML error location needs extra design;
  kernels may reach GB scale, so memory and load-time caps are mandatory. Mitigation: split the parser, use
  hostile inputs and fuzzing, and keep fixtures in the corpus rather than large binaries in the main
  repository.
- **Positive consequences.** Data exchange no longer depends on custom formats; ephemerides can consume
  industry-standard public kernels; everything stays pure Rust, cross-platform (including the WASM built-in
  ephemeris path), with no new non-redistributable dependency.

- **Impact on other documents.** After this ADR takes effect, the NDM/kernel matrix in
  [file-format-parity.md](../file-format-parity.md), the FF/N/E rows in [gaps.md](../../gaps.md), M8/M9 and the
  V0.2 scope in [roadmap.md](../../roadmap.md), the kernel benchmarks in
  [hardware-parity.md](../../hardware-parity.md) and the kernel list in [releasing.md](../../releasing.md)
  must be updated in the same round; numbers follow the update brief and are never summed independently.
**Decision rule.** Any later proposal to "just use a ready-made library" must answer three questions first:
can the licence be redistributed alongside MIT OR Apache-2.0, does it introduce `unsafe`/C FFI, and are
format coverage and failure fallback controllable. If one answer is negative, the boundary in this ADR
applies; exceptions need a separate ADR and a NOTICE update, never a quiet extra line in the dependency list.

## Alternatives

**A. Use ANISE as a dependency to read kernels.** Rejected. MPL-2.0 is not on the Craft licence allowlist; it
does not support CK/DSK/IK/EK and text kernels need prior conversion, effectively handing compatibility to a
third-party converter; format support follows upstream, so STKCraft cannot fix it independently; it also makes
kernel reading, a core capability, depend on an external project. Its public interface and behaviour may be
read as reference, but it is never linked or copied.

**B. Link CSPICE through FFI.** Rejected. The C library plus FFI needs `unsafe`, violating the workspace ban;
NAIF rules require written permission to redistribute an unmodified toolkit, and SPICE is not OSI open
source; CSPICE cannot run on WASM, breaking the platform matrix; making it a runtime dependency would damage
all three goals of "open source, auditable, cross-platform". CSPICE is retained only as an owner-run oracle.

**C. Depend on nyx-space for propagation/ephemerides.** Rejected. AGPL-3.0 is incompatible with MIT OR
Apache-2.0 distribution, and its network-use clause would reach the host application; house rules forbid
reading AGPL source, and "link but don't read" still makes AGPL a dependency; premium features have a separate
commercial licence. nyx serves only as a black-box comparison to find numerical differences, never as an
implementation source.

**D. Depend on hifitime for time.** Rejected. MPL-2.0 is not on the allowlist; house rules require time to go
through `chrono`; two sets of TAI/UTC semantics would raise inconsistency risk. Internally we keep TAI seconds
plus a versioned leap-second table; hifitime is only a semantic reference.

**E. Keep TLE/OEM plus custom formats and skip the NDM family.** Rejected. It loses interoperability and
conformance evidence with the CCSDS ecosystem; custom formats cannot be verified with public test suites; the
local standards library this round exists precisely to remove that "talking to ourselves".

**F. Commit the specification PDFs or official example text into the repository.** Rejected. The 524.9 MB size
and redistribution policy forbid it; standard text is copyrighted; only the index, checksums and self-written
summaries are committed, while the text stays in a local read-only library.

## References

- CCSDS official site and standards catalogue: <https://public.ccsds.org/>
- CCSDS 502.0-B-3 (Orbit Data Messages, April 2023): <https://public.ccsds.org/Pubs/502x0b3e1.pdf>
- CCSDS 301.0-B-4 (Time Code Formats): <https://public.ccsds.org/Pubs/301x0b4e1.pdf>
- NAIF rules (redistribution and licensing): <https://naif.jpl.nasa.gov/naif/rules.html>
- NAIF SPICE Toolkit documentation: <https://naif.jpl.nasa.gov/naif/toolkit.html>
- NAIF public kernels and data: <https://naif.jpl.nasa.gov/naif/data.html>
- SPK required reading: <https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html>
- nyx-space (AGPL-3.0): <https://github.com/nyx-space/nyx>
- ANISE (MPL-2.0): <https://github.com/anise-toolkit/anise>
- hifitime (MPL-2.0): <https://github.com/nyx-space/hifitime>
- STK DevKit (public interface documentation): <https://help.agi.com/stkdevkit/>
- IERS and IAU public documentation: <https://www.iers.org/>, <https://www.iausofa.org/>
- Craft house rules: <https://github.com/storytold/craft-contrib>

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-08 | minor | Scope update: the whole CCSDS family and NAIF/SPICE kernels (including CK) moved into V0.1.0; the effort basis was later updated by the fourth round to 1,260–1,950 / 3,840–5,890 |
| 2026-11-08 | major | Initial version: CCSDS-first, in-house NAIF kernel reading, dependency and licence boundary, consequences and alternatives |
