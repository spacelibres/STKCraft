# File formats and interoperability fidelity

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This document answers: **what STKCraft can read, what it can write, how faithful the read/write is, and why
we can say it read it correctly.** It expands [target-app-parity.md](target-app-parity.md) in the "files and
interoperability" dimension (weight 12%) and is the basis for the FF rows in [gaps.md](gaps.md#file-formats).
**V0.1.0 delivers**: native `.stkcraft` (hardened), **read-only import of STK `.sc` scenario folders**, full
CCSDS NDM-family read/write (ODM/ADM/TDM/NDM-XML/time codes; CDM/RDM/PRM read-only), and the full NAIF/SPICE
kernel family (SPK 2/3/9/13, BPC/text PCK, FK, LSK, CK, meta-kernel; DSK not done); V0.2.0 keeps only
deepening/verification and XFDU export evaluation. Baseline **Ansys STK 13.1.0 (2026 R1)**; design-phase status
and effort are **target / estimated**.


**Active correction:** [design realignment](design-realignment.md) supersedes conflicting completion/fidelity claims below. Historical counts/effort need reassessment after adding OCM; they are not current measured totals. Actual native storage is JSON with the integrated code schema (documentation snapshot 8, parallel `3abb5e5` schema 9), not the proposed ZIP container. Standard validity, supported scope and readiness are separate.


**Integration update, 2026-11-10 (code 331dcba):** The merged code uses integer-nanosecond `Epoch`/`TimeSpan` and native schema 11, rejecting older schemas. Some numerical paths still use `TaiSeconds(f64)`; full time unification is pending. Older schema 8/9 and floating-only observations below describe earlier snapshots and do not override the [current time plan](time-system-plan.md). No source code is changed by this integration.

## Conclusions and numbers

| Metric | V0.1.0 target | Full (including later versions) | Kind |
|---|---:|---:|---|
| Files and interoperability dimension (weight 12%) | **40%** | 100% | target ([target-app-parity.md](target-app-parity.md)) |
| Format coverage | 27 rows: files 9 + NDM 12 + kernels 6 | 42 rows (files 20 + NDM 13 + kernels 9) | estimated |
| Fidelity distribution (V0.1.0) | full 4, partial 22, test 1 | — | target |
| File effort | **218–340** agent-hours | **459–727** agent-hours | estimated (FF section breakdown) |
| Corpus | separate `stkcraft-corpus` repository; synthetic CCSDS samples; kernel samples `kernels/naif` (6.17 GB, not in git) | same, expanded per version | target |

Why the score rose from 36% to 40%: V0.1.0 adds **read-only import of STK `.sc` scenario folders** (directory
sniffing, object tree/time/properties/derivable orbits, per-item unknown reporting, fidelity grading) and hardens
`.stkcraft`; together with the already-planned full CCSDS NDM family and SPICE kernels, the files dimension now
covers four paths: "native format + project format + standard exchange formats + deep-space kernels". It is still
not 100%: `.sc` is read-only with no promise of full fidelity, terrain/imagery/3D models and XFDU packaging
remain for later versions, and `.vdf` is not done.

## Measurement basis and sources

Baseline **Ansys STK 13.1.0 (2026 R1)**; format judgements come from public specifications and STK
DevKit/public help, **never from reading STK installation contents**. Sources fall into six groups:

1. **CCSDS local standards library**: `docs/ccsds_standards/` (496 PDFs, 245 document numbers / 255 series, 524.9 MiB,
   read-only, not in git); index/checksums in [ccsds-standards.md](ccsds-standards.md), adoption matrix and
   C0–C4 grades in [ccsds-parity.md](ccsds-parity.md). Only document numbers and self-written summaries are cited.
2. **CCSDS blue books**: 301.0-B-4 time codes, 502.0-B-3 ODM, 503.0-B-2 TDM, 504.0-B-2 ADM, 505.0-B-3 NDM/XML,
   508.0-B-1 CDM, 508.1-B-1 RDM, 509.0-B-1 PRM; green books 500.0-G-4/500.1-G-2/500.2-G-3 as definition
   references; **661.0-B-1 XFDU only as an export-packaging candidate**. **CCSDS has no engineering/project
   standard** — it defines messages, data, time and packaging, not scenario/object models; project formats are
   carried by `.stkcraft` and STK `.sc` import.
3. **NAIF/SPICE public documentation**: required-reading and kernels notes for SPK/PCK/FK/LSK/CK/DSK; kernels are
   downloadable, unmodified kernels may be redistributed with attribution, modified ones must be renamed with the
   modifier noted.
4. **IGS and general specifications**: SP3-d; WGS84, IERS, IAU 2006/2000A; ZIP APPNOTE 6.3, JSON RFC 8259, ISO
   8601, XML 1.0, glTF 2.0, 3D Tiles.
5. **STK DevKit public documentation** (read-only semantics, no copied text): `.sc` scenario folders, `.sa`
   object files, `.a`/`.e`/`.vd`/`.int` external files, imagery/terrain manifests, `.vdf` = Visual Data File.
6. **Licence conclusions**: do not link CSPICE; do not depend on ANISE/hifitime (MPL-2.0) or nyx-space (AGPL-3.0);
   CSPICE/nyx are owner-run oracles only. See [ADR-0002](../adr/0002-ccsds-first-and-spice-kernels.md),
   [ADR-0004](../adr/0004-project-formats.md) and [AGENTS.md](AGENTS.md).

## Native format `.stkcraft` (V0.1.0 hardening)

> **Current storage:** bounded JSON; the integrated source constant and tests define schema support. ZIP below remains a successor proposal, not a writer or migration adopted here.

Native project file: ZIP container + versioned JSON + assets + preview. V0.1.0 hardens four things: **schema and
migration** (integer major, stepwise migration, old-file fixtures, reject future versions), **atomic writes**
(same-directory staging → fsync → atomic replace, manifest written last), **hostile input** (limits on size,
entries, compression ratio, JSON depth, paths, symlinks; hard rejection, no truncation) and **inspectability**
(manifest + project SHA-256). Consistent with [architecture.md](architecture.md#stkcraft-container); numbers in this
section are authoritative.

### Container structure

| Entry | Required | Content | Size limit |
|---|---|---|---|
| `manifest.json` | yes | format, schema version, fingerprint, time, preview, EOP/leap-second versions | 64 KiB |
| `project.json` | yes | time, units, object tree, access results, views, extension fields | 256 MiB (decompressed) |
| `assets/` | no | embedded resources (textures/models/icons) | 512 MiB (decompressed total) |
| `preview.png` | no | 16:9 thumbnail, suggested 1024×576 | 2 MiB |

Top level is flat, UTF-8 filenames, deflate, ZIP64 allowed, ZIP encryption forbidden; other top-level entries are
preserved as-is (≤ 64 entries). The manifest can be read alone (fast open, early failure).

### Schema, migration and atomic writes

The version unit is an integer major; write the current version; reading an old version migrates stepwise
`1→2→…` (pure functions + fixture assertions); reading a newer version is rejected with the required version
stated; deletion/renaming must bump major; unknown fields/objects are preserved as-is (opaque + warning). Atomic
write: write the whole container to staging → `fsync` → atomic replace (Unix: `fsync` the parent directory before
`rename`; Windows: `ReplaceFileW`/`MoveFileEx`); optional `.bak`; write order project → assets → preview →
manifest; failures return stage-tagged errors and **never fall back to overwriting in place**. Open order: size/
entries → manifest → project (CRC32 + SHA-256) → JSON → semantic validation → build model; any failure fails the
whole open, never partially loads.

### Size limits and hostile input

| Limit | Value | Reason |
|---|---:|---|
| Total file size / decompressed total | ≤ 1 GiB / ≤ 1 GiB | bounded memory and decompression time, bomb protection |
| Single entry decompressed / entry count | ≤ 256 MiB / ≤ 1024 | entry-explosion protection |
| Compression ratio | ≤ 1000:1 (single entry) | decompression-bomb protection |
| JSON depth / single string | ≤ 64 / ≤ 1 MiB | recursion and huge-name protection |
| Objects / FOV vertices / access intervals | ≤ 100,000 / ≤ 4096 / ≤ 1,000,000 | scenario-scale limits |
| `preview.png` | ≤ 2 MiB, ≤ 4096×4096 | image-decoder bomb protection |

Paths and entries: reject absolute paths, drive letters, UNC, `..`, backslashes, NUL/control characters,
case-insensitive duplicates, symlinks/device files; never recursively unpack. Each limit has tests and self-made
hostile fixtures.

## Fidelity matrix

Legend: status = supported/experimental/planned/not done; fidelity = full/partial/data-only. This table lists only
**file-level** formats; the CCSDS NDM family and NAIF kernels are in the next two sections. The three matrices
together equal the FF section of [gaps.md](gaps.md#file-formats): V0.1.0 **218–340**, full **459–727** agent-hours.

| Format | Direction | Specification source | V0.1.0 status | Fidelity | Risks and notes | Effort | Target version |
|---|---|---|---|---|---|---|---|
| `.stkcraft` (native, hardened) | read/write | this document; ZIP APPNOTE 6.3, JSON RFC 8259 | supported | full | schema/migration/atomic writes/hostile input | 20–28 | V0.1.0 |
| STK `.sc` directory sniffing/main-file detection | read-only | no public spec; DevKit/help only say "main file + one file per object" | experimental | partial | directory structure, main and object file detection | 8–12 | V0.1.0 |
| STK `.sc` object tree/time/properties/derivable orbits | read-only | as above; fidelity grading in [`.sc` import](#stk-sc-import-v010) | experimental | partial | derive when possible, otherwise mark non-derivable | 22–34 | V0.1.0 |
| STK `.sc` per-item unknown report/fidelity grading | read-only | as above | experimental | partial | list missing resources, unknown objects and unrecognized files item by item; no write-back | 12–18 | V0.1.0 |
| STK `.sc` resource references/Workbook/privacy | read-only | as above | experimental | partial | paths are not executed, no network, full paths not printed in reports | 3–8 | V0.1.0 |
| TLE (2LE/3LE) | read | public TLE format and SGP4 public papers | supported | full (element level, no write-back) | validation, epoch, TEME→internal frame | 6–8 | V0.1.0 |
| CSV ephemeris | read/write | own column conventions ([numeric format and unit rules](#numeric-format-and-unit-rules)) | supported | full (defined column set) | column mapping must be explicit | 4–7 | V0.1.0 |
| Report CSV/TXT | write | own CSV conventions | supported | full | columns/units/time format match report tables | 2–4 | V0.1.0 |
| File corpus and round-trip tests | read/write (test) | synthetic + public data ([corpus plan](#corpus-plan)) | planned | — | without it, the fidelity of the other rows cannot be proven | 4–6 | V0.1.0 |
| SP3-d | read/write | IGS SP3-d public specification | planned | partial (position; clocks optional) | version line, satellite table, units, GPS time | 10–16 | V0.2.0 |
| STK external keyword files `.e`/`.a`/`.vd`/`.int` | read | STK DevKit/public help (`stk.v.x` + BEGIN/END) | planned | partial | many keyword groups; `.vd` is Vector Data File | 14–22 | V0.2.0 |
| Report/graph style library | read/write (own) | STK scenario/style library; no independent `.report`/`.graph` found | planned | data-only | export first; import after structure is confirmed | 6–10 | V0.2.0 |
| CSV/ephemeris variants and regional formats | read/write | public general conventions | planned | partial | decimal comma, date order, extra columns | 4–8 | V0.2.0 |
| XFDU (CCSDS 661.0-B-1) export-packaging candidate | write | 661.0-B-1; data-unit packaging only, not an engineering model | evaluating | — | V0.2.0 evaluation; does not replace `.stkcraft` | 8 | V0.2.0 |
| `.sc` import deepening | read-only/evaluation | no public spec | planned (V0.6.0 deepening) | partial | Workbook/resources/write-back evaluation; no promise of full fidelity | 60–100 | V0.6.0 |
| Terrain/imagery (bmp/clds/ecw/img/jp2/jpg/lbl/ntf/pgm/png/ppm/sid/tga/tif, etc.) | read | public raster specs; AGI terrain `.pdtt/.pdttx` is private; 3D Tiles public | planned | partial | large files, coordinate datums, licensing and caching | 75–120 | V1.0.0 |
| 3D models (glTF 2.0 / OBJ) | read | glTF 2.0 public specification | planned | partial | materials and coordinate conversion; COLLADA/`.mdl` removed/deprecated | 30–48 | V1.0.0 |
| Project-file encryption/signing | read/write | own container | planned | — | not in V0.1.0; evaluate only with real demand | 12–20 | V1.0.0 |
| STK `.vdf` (Visual Data File) | — | no public spec; STK Viewer packaging | not done | — | see [`.vdf` and `.vd` are different](#vdf-and-vd-are-not-the-same) | 0 (not done) | — |
| COLLADA (`.dae`) | — | removed in STK 13.0 | not done | — | users should switch to glTF | 0 (not done) | — |

## STK `.sc` import (V0.1.0)

**`.sc` is a scenario folder, not a single file**: STK saves a scenario as a directory; the scenario object is the
`.sc` main file, each object has its own file (satellites use `.sa`, facilities/sensors/targets have their own
files), and window layout is saved as an Excel Workbook. Public material only says "main file + one file per
object" and **publishes no schema**; third-party observation suggests `.sa` is XML-like, but that is only an
inference (unverified).

V0.1.0 import is **read-only, best-effort, fidelity-graded**, in four steps: **directory sniffing** (identify main
file/object files/Workbook/unknown files; limit entry count and depth); **object tree and time** (object classes,
names, paths, scenario epoch/start/stop/step, units); **properties and derivable orbits** (map properties to the
internal schema; derive an orbit from properties/state when possible, otherwise mark "non-derivable", never guess);
**per-item unknown reporting** (missing resources, unknown objects, unrecognized files and unsupported properties
each become a report entry with filename and reason). No write-back, no committing STK products, no crashes.

Fidelity grading (the report gives a grade per object/property): **full** (structure and values usable),
**partial** (structure usable, some properties/orbits missing), **structure-only** (objects and time readable,
properties not usable), **notice-only** (detected but not importable). V0.6.0's "full import" is downgraded to
**deepening**: Workbook/resource references, more object types, write-back evaluation (still no write-back by
default), with no promise of full fidelity.

| Risk | Impact | Mitigation |
|---|---|---|
| Unknown directory file types/missing object files | incomplete objects | directory sniffing + per-item reporting; missing items become "structure-only/notice-only" |
| `.sc`/`.sa` internal encoding (XML/binary/compressed) unknown | only some files recognized | classify black-box samples; if indistinguishable, reject and explain |
| Property semantics unpublished | mappings may be wrong | map only high-confidence fields; low-confidence fields marked "unmapped" |
| Orbit not derivable | no orbit can be generated | mark "non-derivable", keep object and properties, do not guess |
| Internal references/absolute paths | missing resources or local-path leakage | paths not executed, no network, full paths not printed in reports |
| Malicious construction/directory traversal | crash or reading outside the directory | traversal limits, entry/depth caps, treat as untrusted input |

## CCSDS NDM-family matrix

V0.1.0 delivers the full family: ODM (OPM/OMM/OEM/OCM), ADM (AEM/APM/ACM), TDM, NDM/XML and 301.0-B-4 time-code
read/write, plus CDM/RDM/PRM read-only. Specification details, C0–C4 grades and the test plan are in
[ccsds-parity.md](ccsds-parity.md); the local library index is in [ccsds-standards.md](ccsds-standards.md).
**No standard text/examples are copied**: test samples are synthetic. V0.1.0 effort in this matrix **89–141**,
V0.2.0 deepening **12–19**.

| Message/format | Direction | Specification | Fidelity | Risks and notes | Effort | Target version |
|---|---|---|---|---|---|---|
| OEM | read/write | 502.0-B-3 | partial | position/velocity, UTC, covariance read; version header and time-system enum | 7–10 | V0.1.0 |
| OMM | read/write target | 502.0-B-3 | pending clause acceptance | Match declared mean-element theory; do not assume every message means TEME/SGP4 | historical estimate 5–8; reassess | historical V0.1.0 scope |
| OPM | read/write | 502.0-B-3 | partial | single-point orbit parameters | 8–12 | V0.1.0 |
| OCM | read/write target | 502.0-B-3 | pending clause acceptance | Trajectory/physical/covariance/maneuver/perturbation/OD blocks; validity is not readiness | not estimated in old table; reassess by clauses | historical V0.1.0 scope |
| ADM (AEM/APM/ACM) | read/write | 504.0-B-2 | partial | quaternions/Euler angles/rates, reference frame and interpolation | 16–26 | V0.1.0 |
| TDM | read/write | 503.0-B-2 | partial | range/range-rate/tracking data | 8–12 | V0.1.0 |
| NDM/XML (read) | read | 505.0-B-3 | partial | XML form; shares the field model with text NDM | 5–8 | V0.1.0 |
| NDM/XML (write) | write | 505.0-B-3 | partial | deliver to XML toolchains | 6–10 | V0.1.0 |
| Time codes (ASCII A/B) | read/write | 301.0-B-4 | partial | UTC/TAI/GPS/TT/TDB mapping; leap seconds and day/year rollover | 8–12 | V0.1.0 |
| CDM | read | 508.0-B-1 | partial | conjunction/collision data exchange | 8–14 | V0.1.0 |
| RDM | read | 508.1-B-1 | partial | re-entry/lifetime data exchange | 5–9 | V0.1.0 |
| PRM | read | 509.0-B-1 | partial | pointing-request exchange | 5–8 | V0.1.0 |
| NDM conformance test suite | test | 500.x green books + blue books | — | synthetic family samples, per-field assertions, negative cases | 8–12 | V0.1.0 |
| NDM deepening and cross-validation | read/write | blue books | partial | Additional profile/option depth and independent checks; required official-schema validation is not deferred | 12–19 | V0.2.0 |

ODM messages have distinct structural and content requirements; do not assume every member uses the same META section. APM/AEM/ACM have distinct blocks and semantics. Select encodings and required fields by message/revision; preserve frame direction, scale, origin, units and associations. NDM/XML requires the pinned official schemas plus scientific semantic validation, not merely a common envelope or handwritten field table.

## NAIF/SPICE kernel matrix

Ephemeris/attitude/time/frame kernels are read by the in-house `ephem::kernel`
([ADR-0002](../adr/0002-ccsds-first-and-spice-kernels.md)): **CSPICE is never linked**, **ANISE/hifitime/nyx-space
are never dependencies**; CSPICE and nyx are owner-run oracles only. NAIF public documentation is the
specification source. V0.1.0 effort in this matrix **48–74**, V0.2.0 deepening **10–16**.

| Kernel type | Content | Fidelity | Risks and notes | Effort | Target version |
|---|---|---|---|---|---|
| SPK (Type 2/3) | Type 2 position Chebyshev with analytic velocity; Type 3 separate position/velocity coefficients | per-type acceptance pending | Check DAF, scale, frame and coverage; do not substitute finite differences for source semantics | historical estimate 22–34 | historical V0.1.0 scope |
| SPK (Type 9/13) | Lagrange/Hermite position and velocity | partial | non-uniform nodes and high-order interpolation stability | (included above) | V0.1.0 |
| BPC/PCK (binary + text) | body orientation, shape/constants | partial | frame-name mapping and time system (TDB/TT) | 8–12 | V0.1.0 |
| FK (text) | frame definitions, class/frame IDs, relative relations | partial | frame-chain recursion and precedence | 3–4 | V0.1.0 |
| LSK (text) | leap-second table, time-scale offsets | partial | version conflicts with the project's built-in leap-second table | 2–4 | V0.1.0 |
| Meta-kernel (text) | kernel load paths, symbols and precedence | partial | path variables, relative paths, missing-kernel degradation | 3–4 | V0.1.0 |
| CK | binary attitude/pointing (segments, quaternions/rates) | partial | attitude frame and interpolation; boundary with attitude files | 10–16 | V0.1.0 |
| Kernel deepening | remaining SPK types, caching and performance, corrupted-kernel fuzz | partial | insufficient coverage and stability | 10–16 | V0.2.0 |
| DSK (shape kernel) | binary body shape/terrain | — | outside the V1.0 boundary; terrain uses public rasters and 3D Tiles | 0 (not done) | — |

Kernel data: general NAIF kernels are downloaded on demand (**not in the main repository, not in release
packages**); local samples live in `kernels/naif` (6.17 GB, already in `.gitignore`; only source, version,
SHA-256, licence and attribution are recorded). Unmodified kernels may be redistributed with attribution; modified
ones must be renamed with the modifier noted. Readers treat kernels as untrusted input: limit segment/record
counts and size, validate DAF structure and byte order, and reject corrupt/truncated files.

### `.vdf` and `.vd` are not the same

**`.vdf` = Visual Data File**: an STK scenario/data package for STK Viewer or STK, possibly encrypted or restricted
to Viewer use; there is no public format specification, so this project does not implement it
([gaps.md](gaps.md#file-formats) FF32). **`.vd` = Vector Data File**: an ASCII keyword vector data table
(`stk.v.x` version stamp, `BEGIN VectorData`, `CoordinateAxes`, interpolation parameters, time/value rows);
this project reads it in V0.2.0 and does not write it (FF12). Documents and code use only these full names.

## XFDU and "a CCSDS project format"

**CCSDS has no engineering/project standard.** It defines messages (ODM/ADM/TDM/CDM/RDM/PRM), time codes,
navigation data and packaging (XFDU), not scenario/object models. Project formats are therefore carried by
`.stkcraft` (native save) and STK `.sc` import (read-only project data), with NDM as the data-exchange standard.
**XFDU (CCSDS 661.0-B-1) is only data-unit packaging**: V0.2.0 evaluates using it to package "scenario + data
packages + provenance" into an archive/exchange package; it does not replace `.stkcraft` and does not express
object semantics. Records are in [ccsds-parity.md](ccsds-parity.md); until it is verified, do not claim
"CCSDS project-format compatibility".

## Corpus plan

Test corpora live in the **separate repository** `storytold/stkcraft-corpus`; the main repository keeps only fetch
instructions and a hash manifest; CI fetches with a pinned commit + SHA-256. Six categories:

| Category | Content | Licence/source | Size rules |
|---|---|---|---|
| Synthetic samples | self-made TLE/OEM/OMM/OPM/ADM/TDM/NDM-XML/time codes/SP3/CSV/attitude; boundary and invalid input | original, MIT OR Apache-2.0 | single file ≤ 1 MiB |
| Synthetic `.sc` directories | self-made directory structures (no STK products) to verify sniffing/reporting/fidelity grading; real STK samples are observed black-box by the owner and never enter the repository | original | single file ≤ 256 KiB |
| CCSDS conformance samples | self-written samples equivalent in shape to official messages + per-field expectations | original; specifications cited by document number only | single file ≤ 256 KiB |
| Kernel conformance samples | small NAIF kernels (public licence) + self-made corrupt samples; large kernels never enter the repository | record source/licence/SHA-256 | single file ≤ 5 MiB |
| Public data | IGS/NASA public ephemeris and catalogue excerpts | record source and licence; per-file `SOURCE.md` | single file ≤ 5 MiB, repository ≤ 200 MiB |
| Malicious/hostile input | ZIP bombs, path traversal, truncated NDM, corrupt SPK, wrong SHA-256, deep directories | original, tests only | single file ≤ 1 MiB, decompression limited |

Files generated by STK **never enter the repository**; the local `kernels/naif` (6.17 GB) is for development/
acceptance only; owner-run oracle runs commit only numerical results and reports. Regression matrix (one row per
format; V0.1.0 creates the skeleton, later versions fill it in):

| Test | Input | Assertion | Available from |
|---|---|---|---|
| `.stkcraft` round trip/crash safety | synthetic project + injected write failure | field-by-field equality; target bytes unchanged; errors carry the stage | V0.1.0 |
| Hostile input | `hostile/` | error returned, no panic, no oversized allocation | V0.1.0 |
| STK `.sc` import | synthetic directories + owner black-box samples | object tree/time/properties correct; unknown items reported item by item; stable fidelity grades; no write-back | V0.1.0 |
| TLE | Vallado test set | SGP4 position error < 1e-6 km | V0.1.0 |
| NDM family | synthetic conformance samples | text/XML synonymous, fields/units/time scales consistent; negative cases rejected | V0.1.0 |
| Time codes | boundary samples | ASCII A/B round trip; leap seconds/day/year correct | V0.1.0 |
| Kernels | small kernels + corrupt samples | segments/units/time scales correct; corrupt files rejected | V0.1.0 |
| XFDU export | synthetic scenario package | package parses, provenance complete | V0.2.0 (evaluation) |
| STK mutual recognition | our output handed to STK | owner-run oracle | owner required, not in CI |

## Interoperability acceptance criteria

V0.1.0 acceptance is split into blocking/non-blocking; every judgement requires a reproducible fixture.

| # | Acceptance item | Criterion | Level |
|---|---|---|---|
| 1 | `.stkcraft` save/reopen | objects/time/units/access intervals/tolerances/views field-by-field equal; target bytes unchanged on crash | blocking |
| 2 | STK `.sc` import | directory sniffing correct; object tree/time/properties/derivable orbits mapped; unknown items reported item by item; fidelity grades; no write-back, no panic | blocking |
| 3 | NDM family | OPM/OMM/OEM/OCM/ADM/TDM/NDM-XML/time codes round-trip consistently; CDM/RDM/PRM fields complete; negative cases fail cleanly | blocking |
| 4 | SPICE kernel family | SPK 2/3/9/13, BPC/text PCK, FK, LSK, CK, meta-kernel load/query correctly; corrupt/over-limit files rejected | blocking |
| 5 | TLE and CSV | Vallado test set passes; column names/units/time format/row count/values consistent | blocking |
| 6 | Hostile input | at least one fixture per limit; error returned and no panic | blocking |
| 7 | Third-party readability | our OEM/NDM passes an independent parser check | blocking (NDM/OEM) |
| 8 | STK opens our output | owner-run oracle | non-blocking (blocking from V0.6.0) |

V0.2.0 only deepens and verifies: NDM XML Schema/third-party comparison/binary time codes, remaining SPK types and
kernel performance, XFDU export evaluation, `.sc` import deepening; no new "supports format X" scope statements
(apart from the XFDU evaluation conclusion).

## Numeric format and unit rules

What a file writes, what the internals use and what the UI displays are separate and traceable; **never convert
silently**.

| Quantity | Internal | File | Notes |
|---|---|---|---|
| Time | Epoch integer nanoseconds since the 2000-01-01T00:00:00 UTC instant; numerical boundaries separately declared | ISO 8601/UTCG; CCSDS `TIME_SYSTEM` (UTC/TAI/GPS/TT/TDB) | leap-second table versioned; TDB via LSK/kernel time scales |
| Position/velocity | km, km/s (ICRF) | km, km/s; SP3 velocity dm/s; SPK units declared by the kernel | conversion only at format/kernel boundaries |
| Angles | rad | deg (TLE/NDM/sensors/reports) | conversion centralized in one place |
| Attitude | quaternions | AEM quaternions/Euler angles/rates; STK `.a` keyword groups | interpolation order per file declaration |
| Time codes | structured time scale + instant | 301.0-B-4 ASCII A/B; Binary deepened in V0.2.0 | the same instant is explicitly labelled in different scales |
| Frame | enum + conversion chain | name + epoch; kernel frame names | files must state the frame |

- **Floating point**: JSON uses the shortest round-trip representation of f64; never write NaN/Infinity.
- **CSV**: UTF-8 without BOM, comma-separated, decimal point `.`, LF, header row first; units/time scales in comment
  lines.
- **CCSDS**: time system and reference frame must be declared in the header; implicit UTC/ICRF is not accepted.
- **Kernels**: kernel-declared time scales/frame names take precedence; on conflict, reject and report, never
  silently pick one.
- **Units**: the file saves the display unit system; internal computation is always km/rad/s.

## Open verification

1. **STK `.sc` derivable-orbit range and fidelity-grade criteria**: which properties suffice to derive an orbit and
   which can only be marked non-derivable; the grading criteria need owner black-box sample calibration.
2. **`.sc` internal schema and cross-version differences** (13.0/13.0.1/13.1): main-file format, whether `.sa` is
   XML, directory-structure changes; black-box observation only, never reading installation contents.
3. **XFDU (661.0-B-1) scope**: confirm it is data-unit packaging only (V0.2.0 evaluation), not an object model and
   not a replacement for `.stkcraft`.
4. **CCSDS family conformance-sample boundary**: official examples cannot be copied; the criteria and repository
   scope for "shape-equivalent" synthetic samples depend on [ccsds-parity.md](ccsds-parity.md).
5. **NAIF kernel licensing and type coverage**: per-kernel redistribution/export terms; the V0.2/V1.0 boundary for
   remaining SPK types and DSK.
6. **STK `.report`/`.graph` and `.trn` terrain**: not found in this round; AGI terrain is `.pdtt/.pdttx`; add rows
   if confirmed.
7. **Third-party NDM/OEM parsers**: CI validation needs an independent parser on the allowlist (no GPL); candidates
   to be confirmed.
8. **`.vdf` internal container**: with no public specification it stays `wontfix` (FF32); `.vd` keyword groups
   affect FF12.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-08 | minor | Review revision (fourth round): read-only STK `.sc` scenario-folder import promoted to V0.1.0 (directory sniffing/object tree/time/properties/derivable orbits/per-item unknown reporting/no write-back/fidelity grading; the former V0.6 full import downgraded to deepening); `.stkcraft` hardening (schema/migration/atomic writes/hostile input); clarified that CCSDS has no project standard and XFDU 661.0-B-1 is only a V0.2 export-packaging candidate; files dimension 40%; three matrices total V0.1.0 218–340, full 459–727, consistent with the FF section of gaps.md |
| 2026-11-08 | minor | Third round: V0.1.0 covers the full CCSDS NDM family and full SPICE kernel family; files dimension 36%; matrix totals 173–270 / 406–649 |
| 2026-11-08 | major | Initial version: target STK 13.1.0 (2026 R1 baseline); native `.stkcraft`; format matrix; `.sc` read-only strategy, corpus plan, interoperability acceptance, unit rules |
