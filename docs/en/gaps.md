# STKCraft gap list

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This file retains the 2026-11-08 gap design baseline with 218 stable identifiers. Runnable implementation now exists. Rows await evidence-based reassessment; open does not mean no code exists. Current priorities, known structural gaps and acceptance order are in the [project plan](project-plan.md). Percentages and effort totals below are historical target/estimated values, not measured current completion or remaining effort.

## How to read this list

### Relationship with target-app-parity.md

[target-app-parity.md](target-app-parity.md) answers "how far from STK are we now": ten-dimension weights, thirteen-domain depth, audience discounts, effort calibration and measurement methods. This file only breaks the gap into executable rows; both share the same headline: feature breadth ≈ 17% (≈ 90 / 540), feature depth ≈ 24%, readiness ≈ 30% (weighted 30.1), mainstream practitioner ≈ 24%, essentials ≈ 40%, V0.1.0 remaining 1,260–1,950, full 3,840–5,890 agent-hours.

- Row effort sums exactly to **1,260–1,950** (V0.1.0) and **3,840–5,890** (full), equal to the headline; rows are already reduced.
- Details: files/interoperability in [file-format-parity.md](file-format-parity.md); time policy in [leap-seconds.md](leap-seconds.md); formulas/formal methods in [mathlib.md](../mathlib.md) and [formal-methods.md](../formal-methods.md); knowledge/skills in [knowledge-and-skills.md](../knowledge-and-skills.md); versioning/changelog in [versioning-and-changelog.md](../versioning-and-changelog.md); English docs in [documentation.md](../documentation.md); fonts/typography in [typography-and-style.md](../typography-and-style.md); suite integration in [suite-integration.md](../suite-integration.md); standards library in [standards-library.md](../standards-library.md); AI in [ai.md](../ai.md).
- Version themes and milestones are in [roadmap.md](docs-roadmap.md); target versions: V0.1.0 existing scope + time policy + English formal docs + version/fonts/format + suite registration + **formal layer (M17)**; V0.2.0 Coverage/Calculation Objects/AI/skills deepening + ArtCraft suite integration + formal expansion; V0.3.0 Astrogator-lite; V0.4.0 RF/Radar; V0.5.0 EOIR/Missile/OD/conjunction; V0.6.0 STK interoperability deepening; V1.0.0 full parity.

### Numbering

Prefixes denote categories; numbers are permanent and never reordered or reused; closed rows keep their number and are marked `done`. This round appends ML12–ML18 to the `mathlib` section (no new prefix).

| Prefix | Category | Anchor | Notes |
|---|---|---|---|
| F | Features | [Features](#features) | analysis capabilities, object types, time policy |
| FF | File formats | [File formats](#file-formats) | `.stkcraft`, STK `.sc` import, CCSDS NDM, NAIF kernels, XFDU evaluation |
| N | Numerical fidelity | [Numerical fidelity](#numerical-fidelity) | accuracy, baselines, oracles, CCSDS conformance, mathlib sources/proofs |
| ML | Math library/formal | [Math library](#math-library) | FormulaSpec, source gate, tests, used_by, Lean proofs and toolchain |
| KN | Knowledge pack | [Knowledge and skills](#knowledge-and-skills) | CommandSpec/object schema/mathlib/skills index |
| SK | Object skills | [Knowledge and skills](#knowledge-and-skills) | one skill per object, generated from commands and schemas |
| U | UI/UX | [UI/UX](#uiux) | interfaces, interaction, accessibility, formula/knowledge/skill/suite panels |
| S | Stability | [Stability](#stability) | crashes, gates, security, hostile input |
| H | Performance | [Performance](#performance) | baselines, throughput, memory, PDF/index/AI/import performance |
| P | Platform | [Platform](#platform) | four platforms, Web, packaging, GPU, launcher/file associations |
| E | Ecosystem/automation | [Ecosystem and automation](#ecosystem-and-automation) | commands, channels, CLI, MCP, version/changelog, suite, kernel data |
| SL | Standards library | [Standards library](#standards-library) | user standards library |
| L | Localization | [Localization](#localization) | i18n, English formal docs, fonts/typography |
| AI | AI features | [AI features](#ai-features) | DeepSeek, RAG, consent, degradation, AI safety |

### Effort definitions (agent-hours)

Unit is **agent-hours** (calibrated to an Opus 5.5-class agent), always as ranges; wall-clock follows the parallelism assumption in [ROADMAP.md](ROADMAP.md) (V0.1.0 about 395–610 h; full about 1,200–1,840 h).

The V0.1.0 net estimate adds **M17 formal layer 60–100** to the previous round and takes **1,260–1,950**; this file splits 1,260–1,950 into V0.1.0 rows (**already reduced, do not multiply by 0.7 again**), row sum = 1,260–1,950; later net = 2,580–3,940; full row sum = 3,840–5,890. Row grouping differs from the subsystem table in [target-app-parity.md](target-app-parity.md); row subtotals must not be added across tables.

### Status field

| Status | Meaning | When it changes |
|---|---|---|
| `open` | gap is real; scope or acceptance is undecided (usually waiting for measurement/oracle) | to `planned` or `done` after a conclusion |
| `planned` | scheduled for the target version, executed row by row | to `done` after completion and verification |
| `wontfix` | explicitly not done, reason in "impact"; effort counted as 0 | only an owner decision changes it |

`done` is used only when the gap is truly closed (test or measurement evidence); there are no `done` rows in the design phase. `wontfix` rows are kept to explain "considered, and why not".

## Effort summary

| Section | V0.1.0 (agent-hours) | Full (agent-hours) | Rows |
|---|---:|---:|---:|
| [Features](#features) | 328–482 | 1673–2451 | 25 |
| [File formats](#file-formats) | 218–340 | 459–727 | 39 |
| [Numerical fidelity](#numerical-fidelity) | 52–86 | 173–276 | 18 |
| [Math library](#math-library) | 125–205 | 131–211 | 18 |
| [Knowledge and skills](#knowledge-and-skills) | 70–105 | 76–111 | 11 |
| [UI/UX](#uiux) | 49–79 | 147–228 | 11 |
| [Stability](#stability) | 33–49 | 67–103 | 12 |
| [Performance](#performance) | 24–36 | 111–178 | 13 |
| [Platform](#platform) | 16–26 | 52–83 | 8 |
| [Ecosystem and automation](#ecosystem-and-automation) | 50–80 | 445–710 | 19 |
| [Standards library](#standards-library) | 99–150 | 119–182 | 11 |
| [Localization](#localization) | 101–162 | 209–342 | 14 |
| [AI features](#ai-features) | 95–150 | 178–288 | 19 |
| **Total** | **1,260–1,950** | **3,840–5,890** | **218** |

Definition: the V0.1.0 column counts only rows targeting V0.1.0; the full column counts all rows in that section. Both totals sum exactly to the headline; when replacing estimates with measurements before release, update this table, [target-app-parity.md](target-app-parity.md) and [ROADMAP.md](ROADMAP.md) together.

## Features

Features weight 40%, V0.1.0 target 24%. F1–F7 correspond to M1–M7 in [roadmap.md](docs-roadmap.md); F25 is the time policy (leap-second freeze 2027-05-20, 37 s, historical/boundary tests). Misnomers corrected: STK has no "Search" module, ConOps is a workflow not a module, the public object model has no Submarine; Aviator was introduced in 13.0.

| ID | Gap | Impact | Basis/evidence | Effort (agent-hours) | Target version | Status |
|---|---|---|---|---|---|---|
| F1 | Scenario, object tree, time systems and unit model not implemented (no Scenario/tree/TAI/UTC/GPS/formats; STK 13.1 also has TT/TDB) | foundation of everything; can't create or save a scenario | V0.1.0 C1 ([roadmap.md](docs-roadmap.md)); [architecture.md](architecture.md); crates `time`/`scenario` | 34–49 | V0.1.0 | open |
| F2 | Central bodies, frame chains (ICRF/J2000/Fixed/TOD/TEME/ITRFYYYY/B1950/MeanEarth etc.), IAU 2006/2000A precession-nutation, EOP and analytical ephemerides (VSOP87/ELP2000) not implemented | orbits, sensors and access use wrong coordinates | V0.1.0 C2; IERS/IAU public specs; crates `frames`/`ephem` | 52–83 | V0.1.0 | open |
| F3 | Orbit propagators (TwoBody/J2/J4/SGP4/numerical HPOP) and ground tracks not implemented | core user output; no propagation, no mission analysis | V0.1.0 C3; Vallado SGP4 public paper; crate `astro` | 65–91 | V0.1.0 | open |
| F4 | Facility, target, sensor geometry and pointing not implemented (geodetic coordinates, ellipsoid height, FOV, boresight) | can't create ground stations/sensors; access impossible | V0.1.0 C4; WGS84 public spec; crate `scenario` | 35–50 | V0.1.0 | open |
| F5 | Access engine and constraints not implemented (elevation/azimuth/range/range-rate/LOS/solar elevation/eclipse/time window; STK Basic/Central Body/Temporal/Geometry classes) | STK's most-used analysis action; without it only an orbit viewer remains | V0.1.0 C5; crate `access` | 48–69 | V0.1.0 | open |
| F6 | 3D/2D visualization not implemented (Earth, stars, orbits, ground tracks, FOVs, access links, camera, 2D map) | users can't see or verify results | V0.1.0 C6; [ui-parity.md](ui-parity.md); crates `render`/`ui-egui` | 57–84 | V0.1.0 | open |
| F7 | Reports and charts not implemented (object/orbit/access reports, TXT/CSV, SVG/PNG charts) | no deliverables, workflow not closed | V0.1.0 C7; crate `report` | 26–37 | V0.1.0 | open |
| F24 | TDB time system and formats not done (STK 13.1 has UTC/TAI/GPS/TT/TDB; CCSDS time codes and kernel LSK need TDB) | inconsistent with deep-space/precision time users | STK 13.1 Help: AgECCSDSTimeSystem; [architecture.md](architecture.md); V0.1.0 | 3–7 | V0.1.0 | open |
| F25 | No time-policy implementation (leap-second freeze: leapSecondPolicy=CGPM-2026, leapSecondsFrozenAfter=2027-05-20, frozen offset 37 s; 27 historical leap seconds and 2027-05-19/20 boundary, no 23:59:60 afterwards; same table for CCSDS time codes/ADM/TDM/NAIF LSK) | after 2027-05-20 looking for leap seconds with old logic is wrong; time tags untrustworthy | [leap-seconds.md](leap-seconds.md), [ADR-0006](../adr/0006-leap-second-policy.md); V0.1.0 | 8–12 | V0.1.0 | open |
| F8 | No Coverage (coverage definitions, grids/areas, FOMs; STK 13.1 has 16 FOM classes including access duration, revisit, gaps, DOP, navigation accuracy) | STK's second analysis pillar; mission design needs coverage | [roadmap.md](docs-roadmap.md#version-ladder); V0.2.0 | 152–215 | V0.2.0 | planned |
| F10 | No Calculation Objects (Analysis Workbench) or VGT vector geometry tools (parameter sets, derived quantities, coordinate-chain composition) | no derived quantities or custom analysis; limited reporting | STK DevKit public docs (Object Model / Analysis Workbench); V0.2.0 | 102–150 | V0.2.0 | planned |
| F16 | No multi-satellite coordination (constellation, SatelliteCollection, batch objects and batch access) | inefficient constellation analysis | STK 13.1 public object model; V0.2.0 | 30–48 | V0.2.0 | planned |
| F18 | Simplified attitude model (no precomputed attitude, spin/nutation, pointing bias, attitude-file driving) | sensor pointing differs from real satellites | STK DevKit public docs; [file-format-parity.md](file-format-parity.md#ccsds-ndm-family-matrix); V0.2.0 | 38–62 | V0.2.0 | planned |
| F19 | Limited sensor FOV types (cone/rectangle only; no custom polygons, SAR, EOIR FOVs) | complex payloads can't be modeled | STK DevKit public docs (SensorPattern); V0.2.0 | 25–42 | V0.2.0 | planned |
| F20 | No deep-space mission-level ephemeris products and validation beyond SPK kernel reading (planetary ephemerides, spacecraft ephemeris products, interpolation strategy) | no evidence for deep-space accuracy/reproducibility | NAIF public docs; V0.2.0 | 40–65 | V0.2.0 | planned |
| F9 | No Astrogator (maneuver sequences, target solving, differential correction, optimization) | core of orbit design and mission planning | [roadmap.md](docs-roadmap.md#version-ladder); V0.3.0 | 164–250 | V0.3.0 | planned |
| F11 | No RF/communications or Radar (transmitters/receivers/antennas, link budget, interference, radar equation and detection) | communications/radar users can't migrate | [roadmap.md](docs-roadmap.md#version-ladder); V0.4.0 | 153–252 | V0.4.0 | planned |
| F12 | No EOIR (infrared sensors, radiometry, backgrounds and detection) | missing EO/IR mission analysis | [roadmap.md](docs-roadmap.md#version-ladder); V0.5.0 | 80–120 | V0.5.0 | planned |
| F13 | No Missile/MTK or conjunction/collision (AdvCAT) analysis; ConOps is a workflow, not a separate module | missile and safety-analysis users can't migrate | STK capability list (MTK/AdvCAT; no ConOps module); V0.5.0 | 103–135 | V0.5.0 | planned |
| F14 | No OD orbit determination (batch/sequential filters, residuals, covariance) | observation data can't become orbits | [roadmap.md](docs-roadmap.md#version-ladder); V0.5.0 | 103–135 | V0.5.0 | planned |
| F15 | No Chains or Scheduler (chained access, scheduling, resource allocation) | multi-hop links and mission scheduling missing | [roadmap.md](docs-roadmap.md#version-ladder); V1.0.0 | 120–155 | V1.0.0 | planned |
| F17 | Access has no terrain occlusion, only ellipsoid LOS | real-terrain visibility wrong | [file-format-parity.md](file-format-parity.md#fidelity-matrix); V1.0.0 | 35–55 | V1.0.0 | planned |
| F21 | No 3D model import or custom models (glTF/OBJ) | visualization looks like symbols, not a scene | [file-format-parity.md](file-format-parity.md#fidelity-matrix); V1.0.0 | 35–55 | V1.0.0 | planned |
| F22 | No Aviator or Aircraft/GroundVehicle/Ship/LaunchVehicle/Missile vehicle objects (public object model has no Submarine) | aviation and multi-domain scenarios can't be modeled | STK capability list and object model (no Submarine); V1.0.0 | 110–150 | V1.0.0 | planned |
| F23 | No TETK, Scheduler, MTK and similar specialized tools (Analyzer deprecated since 13.0; no STK Search module in the public catalog) | test/evaluation and scheduling users can't migrate | STK capability list (no Search; Analyzer deprecated); V1.0.0 | 55–80 | V1.0.0 | planned |

## File formats

Files and interoperability weight 12%, V0.1.0 target 40%: full CCSDS NDM read/write, full SPICE kernel family, read-only STK `.sc` import, `.stkcraft` hardening; CCSDS has no engineering standard, XFDU (661.0-B-1) is only a V0.2 export-packaging candidate. Details in [file-format-parity.md](file-format-parity.md).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| FF1 | Native `.stkcraft` container/schema/migration/atomic-write hardening not implemented (versioned JSON, schema migration chain, staging+fsync atomic replace) | no own project format; crash/power loss may lose scenarios | [architecture.md](architecture.md); [file-format-parity.md](file-format-parity.md#native-format-stkcraft-v010-hardening) | 20–28 | V0.1.0 | open |
| FF2 | TLE (2LE/3LE) reading not implemented (validation, epoch, anomaly and rejection rules) | most common external orbit data can't enter | [architecture.md](architecture.md); public TLE format and SGP4 paper | 6–8 | V0.1.0 | open |
| FF3 | CCSDS OEM read/write not implemented (v2.0/v3.0, UTC, position/velocity, covariance read) | exchange with external ephemeris tools broken | CCSDS 502.0-B-3; [ccsds-parity.md](ccsds-parity.md) | 7–10 | V0.1.0 | open |
| FF4 | CSV ephemeris read/write not implemented (columns, time format, units) | most generic exchange format missing | [file-format-parity.md](file-format-parity.md#numeric-format-and-unit-rules) | 4–7 | V0.1.0 | open |
| FF5 | STK `.sc` directory sniffing and main-file detection not implemented (main file + per-object files such as `.sa` + Workbook; no public schema) | existing STK scenarios can't be brought in | [file-format-parity.md](file-format-parity.md#stk-sc-import-v010) | 8–12 | V0.1.0 | open |
| FF6 | Report CSV/TXT export not implemented | reports viewable but not deliverable | V0.1.0 C7; crate `report` | 2–4 | V0.1.0 | open |
| FF7 | No file corpus or round-trip consistency tests (only synthetic samples) | fidelity can't be proven | [file-format-parity.md](file-format-parity.md#corpus-plan) | 4–6 | V0.1.0 | planned |
| FF8 | CCSDS OMM reading not implemented (mean elements, TEME, SGP4 theory) | can't build satellites from OMM in bulk | CCSDS 502.0-B-3; V0.1.0 | 5–8 | V0.1.0 | planned |
| FF9 | CCSDS OPM read/write not implemented (single-point orbit parameters) | awkward parameter exchange with flight-dynamics systems | CCSDS 502.0-B-3; V0.1.0 | 8–12 | V0.1.0 | planned |
| FF11 | CCSDS ADM not implemented (AEM/APM/ACM read/write, 504.0-B-2) | attitude data can't be exchanged; sensor pointing manual | CCSDS 504.0-B-2; V0.1.0 | 16–26 | V0.1.0 | planned |
| FF19 | CCSDS NDM/XML reading not implemented (505.0-B-3) | XML-form NDM can't enter | CCSDS 505.0-B-3; V0.1.0 | 5–8 | V0.1.0 | planned |
| FF20 | CCSDS NDM/XML writing not implemented (505.0-B-3) | results can't be delivered as XML NDM | CCSDS 505.0-B-3; V0.1.0 | 6–10 | V0.1.0 | planned |
| FF21 | CCSDS time codes (301.0-B-4) read/write not implemented (ASCII Time Code A/B, UTC/TAI/GPS/TT/TDB mapping) | time tags can't be exchanged with CCSDS systems | CCSDS 301.0-B-4; V0.1.0 | 8–12 | V0.1.0 | planned |
| FF23 | CCSDS TDM read/write not implemented (503.0-B-2: range/range-rate/tracking data) | tracking-data exchange and OD prerequisite missing | CCSDS 503.0-B-2; V0.1.0 | 8–12 | V0.1.0 | planned |
| FF24 | CCSDS CDM reading not implemented (508.0-B-1: conjunction data message) | conjunction/collision data can't be exchanged | CCSDS 508.0-B-1; V0.1.0 | 8–14 | V0.1.0 | planned |
| FF25 | CCSDS RDM reading not implemented (508.1-B-1: re-entry data message) | re-entry/lifetime analysis data can't be exchanged | CCSDS 508.1-B-1; V0.1.0 | 5–9 | V0.1.0 | planned |
| FF26 | CCSDS PRM reading not implemented (509.0-B-1: pointing request message) | pointing requests can't be exchanged with ground/payload systems | CCSDS 509.0-B-1; V0.1.0 | 5–8 | V0.1.0 | planned |
| FF27 | No NDM conformance test suite (family synthetic samples, per-field assertions, negative cases; no copied standard text) | CCSDS compliance can't be proven | [ccsds-parity.md](ccsds-parity.md); [file-format-parity.md](file-format-parity.md#corpus-plan); V0.1.0 | 8–12 | V0.1.0 | planned |
| FF28 | NAIF SPK kernel reading not implemented (Type 2/3 Chebyshev, 9/13 Lagrange/Hermite) | deep-space/high-accuracy ephemerides limited to analytical series | NAIF SPK public docs; [file-format-parity.md](file-format-parity.md#naifspice-kernel-matrix); V0.1.0 | 22–34 | V0.1.0 | planned |
| FF29 | NAIF PCK/BPC and text PCK reading not implemented (body orientation/shape/constants) | planetary/lunar pointing and body-fixed frames lack data | NAIF PCK public docs; V0.1.0 | 8–12 | V0.1.0 | planned |
| FF30 | NAIF FK/LSK/meta-kernel assembly not implemented (frames, leap seconds/time scales, kernel precedence) | kernel chains can't be assembled; time-scale/frame semantics incomplete | NAIF FK/LSK public docs; V0.1.0 | 8–12 | V0.1.0 | planned |
| FF31 | NAIF CK reading not implemented (pointing/attitude) | high-accuracy attitude only via precomputed files | NAIF CK public docs; V0.1.0 | 10–16 | V0.1.0 | planned |
| FF36 | `.sc` object tree, time, properties and derivable-orbit import not implemented (properties→internal objects; derive when possible, otherwise mark) | STK project files can't enter; migration is manual | [ADR-0004](../adr/0004-project-formats.md); [file-format-parity.md](file-format-parity.md#stk-sc-import-v010); V0.1.0 | 22–34 | V0.1.0 | planned |
| FF37 | `.sc` per-item unknown/unsupported reporting and fidelity grading not implemented (missing resources, unknown objects, unrecognized files; read-only, no write-back, no crash) | import results untrustworthy; users don't know what was lost | [ADR-0004](../adr/0004-project-formats.md); V0.1.0 | 12–18 | V0.1.0 | planned |
| FF38 | `.sc` external resource references/Workbook/privacy handling not implemented (paths not executed, no network, full paths not printed) | importing others' scenarios may leak local paths or miss resources | [file-format-parity.md](file-format-parity.md#stk-sc-import-v010); V0.1.0 | 3–8 | V0.1.0 | planned |
| FF10 | SP3-d read/write not implemented (GPS/precise ephemerides, position and clocks) | precise-orbit and navigation users blocked | IGS SP3-d public spec; V0.2.0 | 10–16 | V0.2.0 | planned |
| FF12 | STK external keyword files (`.e`/`.a`/`.vd`/`.int`) reading not implemented | much existing STK data can't enter | STK DevKit/public help (External Files); V0.2.0 | 14–22 | V0.2.0 | planned |
| FF16 | Report/chart style library unsupported (STK styles live in scenario/style libraries; no independent `.report`/`.graph` files found publicly) | report templates can't be reused/shared | STK interface facts (no `.report` found); V0.2.0 | 6–10 | V0.2.0 | planned |
| FF17 | Limited CSV/ephemeris variants, time formats and regional formats | third-party CSV needs manual cleanup | [file-format-parity.md](file-format-parity.md#numeric-format-and-unit-rules); V0.2.0 | 4–8 | V0.2.0 | planned |
| FF22 | CCSDS time-code deepening (binary variants, CAL/interval combinations, cross-system boundaries) | some ground systems accept only binary time codes | CCSDS 301.0-B-4; V0.2.0 | 2–3 | V0.2.0 | planned |
| FF34 | NDM deepening and cross-validation (XML Schema validation, third-party parser comparison, atypical messages) | "reads" is not "reads correctly" | [ccsds-parity.md](ccsds-parity.md); V0.2.0 | 10–16 | V0.2.0 | planned |
| FF35 | Kernel deepening (remaining SPK types, caching/performance, corrupt-kernel fuzz) | insufficient kernel coverage/stability | NAIF public docs; V0.2.0 | 10–16 | V0.2.0 | planned |
| FF39 | No XFDU (CCSDS 661.0-B-1) export/archive packaging candidate evaluation; CCSDS has no project/engineering standard, XFDU does not replace `.stkcraft` | archive/exchange packaging unverified | CCSDS 661.0-B-1; [ccsds-parity.md](ccsds-parity.md); V0.2.0 | 8 | V0.2.0 | planned |
| FF13 | STK `.sc` import deepening (Workbook/resources/write-back evaluation; no full-fidelity promise) | deep-interop promise unavailable; V0.1.0 read-only experiment only | [file-format-parity.md](file-format-parity.md#stk-sc-import-v010); re-evaluate in V0.6.0 | 60–100 | V0.6.0 | open |
| FF14 | Terrain/imagery formats not implemented (STK imagery manifests; terrain and 3D Tiles; AGI terrain `.pdtt/.pdttx` private) | real terrain occlusion and surface visualization impossible | public raster specs; V1.0.0 | 75–120 | V1.0.0 | planned |
| FF15 | No 3D model format support (glTF/OBJ; COLLADA and `.mdl` removed/deprecated) | scenes limited to procedural geometry | public specs (glTF 2.0); V1.0.0 | 30–48 | V1.0.0 | planned |
| FF18 | Project-file encryption/signing and integrity policy undecided | no protection for classified/distribution scenarios | [file-format-parity.md](file-format-parity.md#size-limits-and-hostile-input); V1.0.0 | 12–20 | V1.0.0 | planned |
| FF32 | Do not implement STK `.vdf` (Visual Data File, STK Viewer packaging) | no public spec; use OEM/CSV/screenshots for review deliverables | [file-format-parity.md](file-format-parity.md#vdf-and-vd-are-not-the-same) | 0 (not done) | — | wontfix |
| FF33 | Do not implement NAIF DSK (shape kernels) | outside the V1.0 boundary; terrain uses public rasters and 3D Tiles | NAIF DSK docs; product-scope decision | 0 (not done) | — | wontfix |

## Numerical fidelity

Numerical fidelity weight 12%, V0.1.0 target **35%**: propagation/frame/access baselines, CCSDS/kernel conformance, mathlib sources and tests, and **Lean formal proofs improving auditability** (core FormulaSpecs marked proved/unproved; no claim that all SGP4/HPOP algorithms are proved). Any "matches STK/CSPICE" statement requires an owner-run oracle record first.

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| N1 | Propagator accuracy unmeasured (TwoBody <1e-9 km/day, J2 <1e-6, SGP4 <1e-6 all target) | users can't judge whether it can replace STK | [architecture.md](architecture.md); [target-app-parity.md](target-app-parity.md) | 6–10 | V0.1.0 | open |
| N2 | SGP4 not compared case by case with Vallado's public test set | implementation-level SGP4 agreement unproven | Vallado "Revisiting Spacetrack Report #3" test set; `astro` tests | 4–6 | V0.1.0 | open |
| N3 | Frame conversions not checked against IERS/IAU public values (precession-nutation, polar motion, GMST/GAST) | coordinate errors propagate to access/display | IERS Conventions, IAU 2006/2000A values; `frames` | 6–9 | V0.1.0 | open |
| N4 | Access event-refinement tolerance undefined and not compared with brute-force sampling | interval endpoint errors opaque | [architecture.md](architecture.md); `access` | 5–8 | V0.1.0 | open |
| N5 | Difference between analytical ephemerides and STK default ephemerides unquantified | kilometer-level systematic differences in lunar/planetary scenarios | [target-app-parity.md](target-app-parity.md) | 5–8 | V0.1.0 | open |
| N6 | Numerical HPOP difference from STK unmeasured (target <100 m/day, target, unverified) | numerical propagation is the core of the "high accuracy" promise | [architecture.md](architecture.md); [target-app-parity.md](target-app-parity.md) | 5–9 | V0.1.0 | open |
| N14 | SPICE kernel interpolation not compared with CSPICE (owner-run oracle; SPK 2/3/9/13, PCK) | "can read" is not "computes correctly" | NAIF docs; CSPICE owner-run only; [file-format-parity.md](file-format-parity.md#naifspice-kernel-matrix) | 5–8 | V0.1.0 | open |
| N15 | Full NDM family not compared with official-shape samples/third-party parsers (OEM/OMM/OPM/ADM/TDM/NDM-XML/CDM/RDM/PRM) | CCSDS compliance unproven | [ccsds-parity.md](ccsds-parity.md); [file-format-parity.md](file-format-parity.md#corpus-plan) | 4–7 | V0.1.0 | open |
| N16 | CCSDS time-code boundaries untested (ASCII A/B, leap seconds, UTC/TAI/GPS/TT/TDB, day/year rollover) | time tags misalign at boundaries | CCSDS 301.0-B-4; `time`/`formats` | 4–7 | V0.1.0 | open |
| N17 | Frame and time-scale semantics after FK/LSK/PCK combination unverified (kernel precedence, TDB/TT, body-fixed) | same SPK gives different results under different kernel chains | NAIF FK/LSK docs; V0.1.0 | 3–6 | V0.1.0 | open |
| N18 | NDM negative cases and truncated/oversized messages uncovered (error paths per message family) | error paths crash or silently accept dirty data | [ccsds-parity.md](ccsds-parity.md); V0.1.0 | 5–8 | V0.1.0 | open |
| N7 | No owner-run STK oracle process or archived results | "matches STK" lacks evidence; CI doesn't install STK | [target-app-parity.md](target-app-parity.md) | 8–12 | V0.2.0 | planned |
| N11 | Integrator accuracy and step control unbenchmarked (RK4/RKF45/DP8) | HPOP error uncontrolled | public integrator literature; V0.2.0 | 12–20 | V0.2.0 | planned |
| N13 | Precession-nutation/EOP long-period extrapolation error unassessed | post-2030 scenario accuracy unknown | IERS bulletins; V0.2.0 | 8–14 | V0.2.0 | planned |
| N8 | Gravity field only 8×8 (no high-order EGM2008) | large long-term LEO propagation error | public EGM2008 docs; V0.3.0 | 15–24 | V0.3.0 | planned |
| N9 | Simplified drag, solar radiation pressure, third-body and tide models | growing LEO/deep-space divergence from STK | public model docs; V0.3.0 | 45–65 | V0.3.0 | planned |
| N10 | No relativistic, solid-Earth/ocean tide or plate-motion corrections | centimeter-level applications unusable | IERS Conventions; V1.0.0 | 18–30 | V1.0.0 | planned |
| N12 | No geoid/terrain-height model (ellipsoid height only) | facility altitudes differ from real terrain | EGM96/EGM2008 public docs; V1.0.0 | 15–25 | V1.0.0 | planned |

## Math library

**Two-layer mathematics** (M13 target 65–105, M17 target 60–100; this section totals 125–205): ① runtime numerical implementation remains pure-Rust `stkcraft-mathlib` (executable, publishable, MIT OR Apache-2.0); ② formal layer `stkcraft-formal` is a Lean 4 package (depends on a **pinned mathlib4 commit**) defining and proving **10–15** core identities: rotation/quaternion composition, coordinate-transformation identities, Kepler-equation root uniqueness (0≤e<1), geodetic/ellipsoid identities, interval arithmetic, basic numerical-method properties; **no claim to prove the full SGP4/HPOP algorithms**. FormulaSpec gains a `lean` reference (project/module/theorem/mathlibRev) and `proofStatus` (proved/unproved/not-formalizable). mathlib4/Lean 4 are Apache-2.0 but **not bundled or linked**; only development-time proof tools. `cargo xtask lean` is a **pre-release owner-run gate** (not in shared CI; CI only checks the `formal/` manifest and formula-reference consistency); results go into the release checklist. See [mathlib.md](../mathlib.md) and [formal-methods.md](../formal-methods.md).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| ML1 | No mathlib crate or FormulaSpec registry (id, name, domain, symbolic/LaTeX, source, assumptions/range, I/O units, implementation path, tests, used_by, limits, version) | formulas unauditable; algorithm provenance unprovable | [mathlib.md](../mathlib.md), [ADR-0005](../adr/0005-mathlib-and-skills.md); V0.1.0 | 9–14 | V0.1.0 | open |
| ML2 | No source gate (book/paper/standard: author, year, section/page, DOI/URL; no source, no merge) | sources unverifiable; misuse/plagiarism risk | [mathlib.md](../mathlib.md); V0.1.0 | 5–8 | V0.1.0 | open |
| ML3 | No public test vectors for numerical-method formulas (integration/root finding/interpolation) | numerical correctness unproven | [mathlib.md](../mathlib.md); V0.1.0 | 8–13 | V0.1.0 | open |
| ML4 | No sources/tests for time and time-scale formulas (leap seconds/TAI/UTC/GPS/TT/TDB) | time-conversion errors contaminate all data | [mathlib.md](../mathlib.md); V0.1.0 | 6–9 | V0.1.0 | open |
| ML5 | No sources/tests for coordinate and frame formulas (IAU 2006/2000A, IERS, SGP4 TEME) | coordinate chains untrustworthy; mismatch with STK | [mathlib.md](../mathlib.md); V0.1.0 | 11–21 | V0.1.0 | open |
| ML6 | No orbit-mechanics formula registry entries (TwoBody/J2/J4/SGP4/HPOP force model/events) | propagation implementation and docs disconnected | [mathlib.md](../mathlib.md); V0.1.0 | 9–15 | V0.1.0 | open |
| ML7 | No access and sensor geometry formula entries (occlusion/elevation/interval refinement/FOV) | access results unexplainable | [mathlib.md](../mathlib.md); V0.1.0 | 5–8 | V0.1.0 | open |
| ML8 | No coverage FOM or statistics/error-propagation formula entries | coverage metrics unauditable | [mathlib.md](../mathlib.md); V0.1.0 | 3–4 | V0.1.0 | open |
| ML9 | No `cargo xtask mathlib` validation or `docs/mathlib.md` generation (missing FormulaSpec/source/test/used_by fails) | formula library drifts; public release impossible | [mathlib.md](../mathlib.md); V0.1.0 | 6–9 | V0.1.0 | open |
| ML10 | No formula-audit presentation (reports/UI show algorithm sources) | users can't verify formula sources | [mathlib.md](../mathlib.md); V0.1.0 | 3–4 | V0.1.0 | open |
| ML12 | No `stkcraft-formal` (Lean 4 package on a pinned mathlib4 commit; specification/proof source only, not in the product binary) | formal layer absent; mathlib4 unusable for proof audit | [formal-methods.md](../formal-methods.md), [ADR-0007](../adr/0007-mathlib4-lean.md); V0.1.0 | 12–17 | V0.1.0 | open |
| ML13 | No proofs of 10–15 core identities (rotation/quaternion composition, coordinate-transformation identities, Kepler-root uniqueness 0≤e<1, geodetic/ellipsoid identities, interval arithmetic, basic numerical-method properties) | core mathematical properties not machine-proved; audit is manual reading | [formal-methods.md](../formal-methods.md); V0.1.0 | 18–35 | V0.1.0 | open |
| ML14 | FormulaSpec lacks `lean` reference (project/module/theorem/mathlibRev) and `proofStatus` (proved/unproved/not-formalizable) | formulas and proofs disconnected; proved/unproved indistinguishable | [mathlib.md](../mathlib.md), [formal-methods.md](../formal-methods.md); V0.1.0 | 6–9 | V0.1.0 | open |
| ML15 | No `cargo xtask lean` pre-release owner-run gate (`lake build`; not in shared CI; result in release checklist) | proof builds ungated; release cannot state formal results | [formal-methods.md](../formal-methods.md); V0.1.0 | 7–11 | V0.1.0 | open |
| ML16 | No Lean toolchain build/cache management (elan/lake; GB caches, minutes-to-hours builds; CI only checks `formal/` manifest and formula-reference consistency) | build cost uncontrolled; shared CI would be overwhelmed | [formal-methods.md](../formal-methods.md); V0.1.0 | 8–13 | V0.1.0 | open |
| ML17 | No Lean/mathlib4 upgrade and maintenance policy (pinned-version upgrades, proof breakage repair, licence records, build-cache updates) | upgrades break proofs; version drift untraceable | [formal-methods.md](../formal-methods.md); V0.1.0 | 6–9 | V0.1.0 | open |
| ML18 | No read-only proof-status display or AI/knowledge-pack citations (reports/UI show proved/unproved; honest boundary: no claim that all SGP4/HPOP algorithms are proved) | users can't see proof coverage; easy to overclaim | [formal-methods.md](../formal-methods.md), [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 3–6 | V0.1.0 | open |
| ML11 | No formula-library expansion, coverage statistics or public-library release process | insufficient formula coverage; cannot publish as a public library | [mathlib.md](../mathlib.md); V0.2.0 | 6 | V0.2.0 | planned |

## Knowledge and skills

knowledge/skills (M14 target 70–105): a versioned read-only knowledge pack + one skill per object (generated/validated from CommandSpec and object schema); AI reads the pack first; proof status and formula sources enter knowledge-pack citations. See [knowledge-and-skills.md](../knowledge-and-skills.md).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| KN1 | No knowledge crate or pack (CommandSpec catalog, object schemas, mathlib, skills, architecture/standards doc index; versioned JSON) | neither AI nor humans have a system map | [knowledge-and-skills.md](../knowledge-and-skills.md), [ADR-0005](../adr/0005-mathlib-and-skills.md); V0.1.0 | 9–14 | V0.1.0 | open |
| KN2 | No searchable index (shared by AI and humans; offline) | system knowledge unsearchable | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 7–11 | V0.1.0 | open |
| KN3 | No knowledge-pack generation/version/drift validation | pack disagrees with source | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 4–6 | V0.1.0 | open |
| KN4 | No `system.knowledge` self-describing manifest (AI reads the pack first) | AI can't "understand the system" | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 4–6 | V0.1.0 | open |
| KN5 | No knowledge/skill panel or offline search UI | without AI, humans can't search the same pack | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 4–6 | V0.1.0 | open |
| SK1 | No skills registry or `skills/<object>/skill.json` (id, version, object type, property schema, commands, constraints, examples, doc refs, related formulas) | per-object knowledge scattered in code | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 9–14 | V0.1.0 | open |
| SK2 | No xtask skills generation/validation (generated from CommandSpec and object schema to prevent drift) | skills drift from commands/properties | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 7–11 | V0.1.0 | open |
| SK3 | No 12 V0.1.0 object skills (Scenario/Satellite/Facility/Target/AreaTarget/Sensor/Constellation/Chain/Access/Coverage placeholder/Planet/Star) | object-level capability unreadable by AI/search | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 12–18 | V0.1.0 | open |
| SK4 | No MCP/CLI/control-channel read-only skills exposure | automation channels can't see object capability | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.1.0 | 7–8 | V0.1.0 | open |
| SK5 | No AI skill-use flow (answer properties/commands/constraints/examples/formula sources; generate schema-valid command suggestions) | AI answers lack grounding; suggestions unexecutable | [knowledge-and-skills.md](../knowledge-and-skills.md), [ai.md](../ai.md); V0.1.0 | 7–11 | V0.1.0 | open |
| KN11 | No knowledge/skills deepening (more objects, ranking, AI integration) | knowledge coverage and retrieval quality insufficient | [knowledge-and-skills.md](../knowledge-and-skills.md); V0.2.0 | 6 | V0.2.0 | planned |

## UI/UX

UI/UX weight 10%, V0.1.0 target 23%: UI foundation, standards/AI panels, formula/knowledge/skill/suite panels; read-only proof status (optional) counts into U11 or later. U9 is `wontfix` (no copying STK icons/layout/strings).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| U1 | UI shell and main panels not implemented (Object Browser, Properties, Timeline, 3D/2D windows, status bar) | no usable GUI | V0.1.0 C6; [ui-parity.md](ui-parity.md); `ui-egui` | 31–54 | V0.1.0 | open |
| U2 | Keyboard/shortcuts/command search not implemented (command palette, context menus) | low efficiency for power users; poor discoverability | [ui-parity.md](ui-parity.md) | 6–7 | V0.1.0 | open |
| U3 | Theme, high DPI, window layout and font fallback not implemented | unusable on 4K/multi-monitor; blurry Chinese | [ui-parity.md](ui-parity.md); craft-fonts rules | 3–5 | V0.1.0 | open |
| U11 | Standards library and AI assistant panels not implemented (import/index status/citations/consent/degradation) | C13/C14 have no UI; users can't configure | [standards-library.md](../standards-library.md), [ai.md](../ai.md); V0.1.0 | 9–13 | V0.1.0 | open |
| U5 | No advanced property pages or wizards (orbit/attitude/constraints/sensor page-by-page editing) | object configuration only via CLI/JSON | [ui-parity.md](ui-parity.md); V0.2.0 | 18–28 | V0.2.0 | planned |
| U6 | No report/chart manager UI (report templates, chart series selection) | reporting limited to presets | [ui-parity.md](ui-parity.md); V0.2.0 | 12–20 | V0.2.0 | planned |
| U7 | No Analysis Workbench/calculation-object UI | derived quantities and custom analysis not visual | [ui-parity.md](ui-parity.md); V0.2.0 | 20–32 | V0.2.0 | planned |
| U8 | No accessibility support (AccessKit tree, high contrast, full keyboard operation) | keyboard/assistive users excluded | [ui-parity.md](ui-parity.md); V0.2.0 | 12–18 | V0.2.0 | planned |
| U10 | Missing 3D interaction details (picking, camera animation, view save/named views) | inefficient demos and verification | [ui-parity.md](ui-parity.md); V0.2.0 | 12–20 | V0.2.0 | planned |
| U4 | No multi-window/dockable workspace (STK tiles multiple 3D/2D windows; layout in Workbook) | inefficient multi-view comparison | STK UI facts (Workbook layout); V1.0.0 | 24–31 | V1.0.0 | planned |
| U9 | No pixel-perfect UI parity (item-by-item menus, icons, colours) | explicitly not promised; avoids misleading and IP risk | [AGENTS.md](AGENTS.md); clean-room rules | 0 (not done) | — | wontfix |

## Stability

Stability weight 9%, V0.1.0 target 25%: M0 skeleton and quality gates, first-release "never crash" promise, hostile input for standards/AI/STK import; S8 is `wontfix` (`catch_unwind` does not work on wasm).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| S1 | No runnable skeleton or quality gates (workspace, xtask, CI: fmt/clippy/test/assets/layers/wasm/parity) | no gates, no stability; M0's first task | [roadmap.md](docs-roadmap.md#m0-skeleton-and-vertical-slice); Craft house rules | 7–10 | V0.1.0 | open |
| S2 | No crash discipline or hostile-input tests (project files, TLE/OEM/CCSDS, kernels, control-channel JSON, CLI args) | crashes lose scenarios; "never crash" needs evidence | [AGENTS.md](AGENTS.md); Craft house rules rust #1 | 5–9 | V0.1.0 | open |
| S3 | No regression baselines or corpus runs (SGP4, IERS, CCSDS conformance, access intervals, kernels) | fix one thing, break another, unnoticed | [file-format-parity.md](file-format-parity.md#corpus-plan) | 7–10 | V0.1.0 | open |
| S4 | First-release soak, crash recovery and undo consistency unverified (long animations, repeated saves, abnormal exit) | first release fear: "crashes after two days" | [target-app-parity.md](target-app-parity.md); V0.1.0 gates | 7–8 | V0.1.0 | open |
| S5 | Control-channel security unverified (loopback only, per-request session token (0600), request size/rate limits) | other local processes can drive the app | [control-protocol.md](../control-protocol.md) | 3–5 | V0.1.0 | open |
| S12 | No standards/AI security boundary (PDF/XML bombs, API-key leakage, prompt injection, send-scope escape) | user data and key risk; AI may be injected | [standards-library.md](../standards-library.md), [ai.md](../ai.md), [SECURITY.md](SECURITY.md); V0.1.0 | 4–7 | V0.1.0 | open |
| S6 | No autosave/crash recovery (autosave, recovery prompt, `.bak`) | users lose unsaved work | [file-format-parity.md](file-format-parity.md#native-format-stkcraft-v010-hardening); V0.2.0 | 6–10 | V0.2.0 | planned |
| S7 | No fuzz/random command-sequence tests (command params, undo/redo, save round trips) | edge paths uncovered | Craft sibling `command_sequence_fuzz` approach; V0.2.0 | 8–12 | V0.2.0 | planned |
| S9 | No long-run/memory-leak baselines (1000 satellites × 24 h, long 3D animation, kernel caches) | long analyses slow down or OOM | [hardware-parity.md](hardware-parity.md); V0.2.0 | 6–10 | V0.2.0 | planned |
| S11 | No kernel/NDM hostile-input or validation tests (corrupt SPK, truncated NDM, wrong SHA-256, oversized messages) | untrusted input crashes parsers or misreads data | [file-format-parity.md](file-format-parity.md#ccsds-ndm-family-matrix); V0.2.0 | 4–7 | V0.2.0 | planned |
| S10 | No audit log/operation traceability (who changed what and when; AI suggestions and executions) | team/review scenarios lack evidence chains | [control-protocol.md](../control-protocol.md), [ai.md](../ai.md); V0.6.0 | 10–15 | V0.6.0 | planned |
| S8 | `catch_unwind` ineffective on wasm (panic aborts) | platform limitation, unfixable; must rely on tests and code discipline | [AGENTS.md](AGENTS.md); wasm reality | 0 (not done) | — | wontfix |

## Performance

Performance weight 5%, V0.1.0 target 25%: acceptance-gate hard numbers and benchmark framework, PDF/index, AI latency; [hardware-parity.md](hardware-parity.md) adds Lean build time/cache and launcher startup baselines.

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| H1 | Startup < 2 s and 1000 satellites × 7 days × 60 s SGP4 < 10 s unmeasured (target) | acceptance-gate numbers unmeasured | [hardware-parity.md](hardware-parity.md) | 5–8 | V0.1.0 | open |
| H2 | No performance benchmark framework or regression gate (tables, machine definitions) | performance regressions invisible | [hardware-parity.md](hardware-parity.md) | 5–7 | V0.1.0 | open |
| H12 | PDF text extraction and standards indexing performance unbenchmarked (large PDFs, 10k documents, first index/rebuild) | standards import too slow to use | [hardware-parity.md](hardware-parity.md); [standards-library.md](../standards-library.md); V0.1.0 | 8–12 | V0.1.0 | open |
| H13 | AI latency/streaming/memory unbenchmarked (first token, long answers, offline detection) | assistant stalls or exceeds memory | [hardware-parity.md](hardware-parity.md); [ai.md](../ai.md); V0.1.0 | 6–9 | V0.1.0 | open |
| H3 | Access computation performance unbenchmarked (multi-constraint, large scenarios, long periods) | access is interactive; 10× slower is unusable | [hardware-parity.md](hardware-parity.md); V0.2.0 | 12–20 | V0.2.0 | planned |
| H4 | 3D rendering frame rate unverified (60 fps, million-point orbits, 1000 satellites) | visual stutter | [hardware-parity.md](hardware-parity.md); V0.2.0 | 12–20 | V0.2.0 | planned |
| H5 | No parallel propagation/threads (1000–10000 satellites batch) | batch scenarios unacceptably slow | [hardware-parity.md](hardware-parity.md); V0.2.0 | 15–22 | V0.2.0 | planned |
| H6 | Large-project load/save throughput unbenchmarked (100 MB, 10k objects) | opening historical projects hangs | [hardware-parity.md](hardware-parity.md); V0.2.0 | 8–14 | V0.2.0 | planned |
| H9 | No incremental/cached computation (reuse access and propagation results) | repeated computation wasted | [hardware-parity.md](hardware-parity.md); V0.2.0 | 8–14 | V0.2.0 | planned |
| H10 | SPICE kernel load/interpolation performance unbenchmarked (e.g. 1 GB SPK load < 2 s, 1M queries/s, target) | deep-space scenarios open slowly | [hardware-parity.md](hardware-parity.md); V0.2.0 | 6–10 | V0.2.0 | planned |
| H11 | NDM large-message parsing performance unbenchmarked (million-point OEM/NDM-XML) | large ephemerides stall the UI | [hardware-parity.md](hardware-parity.md); V0.2.0 | 4–6 | V0.2.0 | planned |
| H7 | No memory limits or streaming ephemeris reading | large ephemerides/long periods OOM | [hardware-parity.md](hardware-parity.md); V0.3.0 | 12–20 | V0.3.0 | planned |
| H8 | WASM performance unoptimized (single-thread, SIMD, memory cap) | in-browser only "view", not compute | [hardware-parity.md](hardware-parity.md); V0.3.0 | 10–16 | V0.3.0 | planned |

## Platform

Platform weight 3%, V0.1.0 target 60%: four desktop platforms runnable, Web viewable; P8 is launcher/desktop file associations and install-location detection (V0.2). P7 is `wontfix` (no mobile).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| P1 | Four desktop platforms (Windows/macOS/Linux/FreeBSD) and Web-view build/packaging not implemented | platform promise has no artifacts | V0.1.0 C10; [hardware-parity.md](hardware-parity.md#platform-matrix) | 13–20 | V0.1.0 | open |
| P2 | Signing/notarization/distribution depend on owner accounts and certificates | macOS notarization/Windows signing block release (manual) | [releasing.md](releasing.md) | 3–6 | V0.1.0 | open |
| P3 | No Flatpak/FreeBSD ports/package-manager distribution (Homebrew, winget, AUR) | high installation barrier | [releasing.md](releasing.md); V0.2.0 | 6–10 | V0.2.0 | planned |
| P4 | No ARM64 Windows/FreeBSD or CI matrix coverage | target platform matrix has gaps | [hardware-parity.md](hardware-parity.md#platform-matrix); V0.2.0 | 6–10 | V0.2.0 | planned |
| P5 | No GPU backend compatibility matrix (wgpu: Vulkan/Metal/DX12/GL; STK 13.0 requires OpenGL 4.5) | 3D black screens/crashes on some machines | [hardware-parity.md](hardware-parity.md); V0.2.0 | 6–10 | V0.2.0 | planned |
| P6 | Web local files and large-project persistence limited | browser can't be a primary tool | [hardware-parity.md](hardware-parity.md); V0.2.0 | 8–12 | V0.2.0 | planned |
| P8 | No launcher/desktop file association or install-location detection (Info.plist/WiX/MIME, `<app>-<version>-<platform>-<arch>` naming and SHA256SUMS) | double-click/associations/update paths unusable | [releasing.md](releasing.md), [suite-integration.md](../suite-integration.md); V0.2.0 | 10–15 | V0.2.0 | planned |
| P7 | No mobile (iOS/Android) | consistent with STK; explicitly not invested | [roadmap.md](docs-roadmap.md); product positioning | 0 (not done) | — | wontfix |

## Ecosystem and automation

Ecosystem/automation weight 5%, V0.1.0 target 55%: commands/channels/CLI/MCP, kernel download, standards/AI command groups, single version source, release notes (PR-generated + parity delta, a committed CHANGELOG.md for every internal iteration), launcher suite registration; V0.2 cross-app calls, shared store, release automation. See [versioning-and-changelog.md](../versioning-and-changelog.md) and [suite-integration.md](../suite-integration.md).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| E1 | Command registry, control channel, CLI, MCP not implemented | agent-native is the core selling point | V0.1.0 C9; [control-protocol.md](../control-protocol.md), [cli.md](../cli.md), [mcp.md](../mcp.md) | 18–27 | V0.1.0 | open |
| E11 | No NAIF kernel download/validation/licence-manifest flow (SHA-256, attribution, version pin; binaries not in the main repo) | kernel sources untraceable; licence risk | NAIF kernel rules; [file-format-parity.md](file-format-parity.md#naifspice-kernel-matrix); V0.1.0 | 4–7 | V0.1.0 | planned |
| E12 | AI/standards command groups not wired into the unified command table and CLI/MCP (import, index, Q&A, consent) | automation channels lack new capability; four entries inconsistent | [standards-library.md](../standards-library.md), [ai.md](../ai.md); V0.1.0 | 8–12 | V0.1.0 | planned |
| E13 | No single-version-source flow (workspace root `[workspace.package] version`; xtask version/set; About/--version/release all read it) | version drift; releases non-reproducible | [versioning-and-changelog.md](../versioning-and-changelog.md); V0.1.0 | 7–11 | V0.1.0 | open |
| E14 | No release-notes generation (merged PRs + `git diff v<prev> v<this> -- docs/parity-checklist.md` parity delta; a committed CHANGELOG.md for every internal iteration) | release notes hand-written/machine-translated, unauditable | [versioning-and-changelog.md](../versioning-and-changelog.md); V0.1.0 | 5–11 | V0.1.0 | open |
| E15 | No ArtCraft launcher suite registration (catalog id/display name/brand colour/repo/bundle/former ids, desktop entries, file-type registration; V0.1.0 registration and read-only discovery) | STKCraft absent from the suite catalog; can't launch/associate from launcher | [suite-integration.md](../suite-integration.md); V0.1.0 | 8–12 | V0.1.0 | open |
| E2 | No scripting language/batch scripts (`.script`-style flows) | repetitive flows manual | [cli.md](../cli.md); V0.2.0 | 12–20 | V0.2.0 | planned |
| E8 | Limited MCP tool/resource coverage (7 tools, scenario-tree resource) | limited agent driving | [mcp.md](../mcp.md); V0.2.0 | 6–10 | V0.2.0 | planned |
| E9 | No package-manager/store distribution or auto-update | upgrade path missing | [releasing.md](releasing.md); V0.2.0 | 8–14 | V0.2.0 | planned |
| E16 | No cross-app calls (launcher Launch{app,args}, interoperating via each app's MCP/control channel/CLI; token/consent, user-explicit launch only) | no suite interop; auto-calls risky | [suite-integration.md](../suite-integration.md); V0.2.0 | 14–25 | V0.2.0 | planned |
| E17 | No shared craft-libs/craft-extensions store reading or Craft Anything orchestration (themes/plugins/resources, observe-rebuild) | missing suite shared capability | [suite-integration.md](../suite-integration.md); V0.2.0 | 10–18 | V0.2.0 | planned |
| E18 | No release automation (main bump → release branch → CI all-platform signing → draft GitHub Release; RC via X.Y.Z-rc.N + workflow_dispatch) | manual, error-prone release | [versioning-and-changelog.md](../versioning-and-changelog.md); V0.2.0 | 8–14 | V0.2.0 | planned |
| E19 | No craft-extensions store integration (theme/plugin/resource manifests, trust tiers, third-party off by default) | extension ecosystem can't connect | [suite-integration.md](../suite-integration.md); V0.2.0 | 8–12 | V0.2.0 | planned |
| E3 | No STK Connect compatibility layer (text commands, default TCP 5001, default off since 13.0.1, TLS/auth in 13.1) | existing STK automation scripts can't migrate | STK DevKit public docs (Connect); V0.6.0 | 96–130 | V0.6.0 | planned |
| E5 | No STK Object Model semantic benchmark (COM root objects/path addressing/events/unit preferences; equivalent semantics via a cross-platform API) | automation scripts/toolchains can't migrate by object model | STK DevKit public docs (Object Model); V0.6.0 | 35–55 | V0.6.0 | planned |
| E4 | No complete Python API (benchmark PySTK/`ansys.stk` 0.3.0, MIT, optional gRPC; evaluate V0.6.0, deliver V1.0.0) | Python users can't automate | STK DevKit public docs (PySTK); V1.0.0 | 58–90 | V1.0.0 | planned |
| E6 | No plugin SDK (Rust/WASM plugins, custom sensors/reports) | ecosystem can't extend | public plugin shape (unverified); V1.0.0 | 50–105 | V1.0.0 | planned |
| E7 | No STK Engine-like host/embedding (in-process API, headless runtime, gRPC remote compute) | weak headless service/host integration | STK DevKit public docs (Engine/STK X); V1.0.0 | 50–75 | V1.0.0 | planned |
| E10 | No Data Federate/multi-user collaboration or shared scenario service | missing team collaboration | STK capability list (product family); V1.0.0 | 40–62 | V1.0.0 | planned |

## Standards library

Standards library (C13, M11 target 100–155): read-only mount, PDF extraction (no text layer explicitly reported, no OCR), multiple formats, SHA-256/metadata, redb + inverted index, provenance, licence flags, security limits, version binding; see [standards-library.md](../standards-library.md).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| SL1 | No user standards mount (user-level `~/.stkcraft/standards/` + project-level `./standards/`; read-only, never modifies user files) | users can't use their standards as validation/citation/AI corpus | [standards-library.md](../standards-library.md); V0.1.0 | 9–12 | V0.1.0 | open |
| SL2 | No PDF text extraction (reuses craft-pdf; scanned pages without a text layer explicitly report "no text layer"; no OCR) | the most important input class can't enter | [standards-library.md](../standards-library.md); V0.1.0 | 13–20 | V0.1.0 | open |
| SL3 | No multi-format import (plain text/Markdown, XML/XSD, CCSDS KVN, JSON/JSON Schema) | standards/material formats varied; ingestion incomplete | [standards-library.md](../standards-library.md); V0.1.0 | 10–15 | V0.1.0 | open |
| SL4 | No ingestion metadata (SHA-256, filename, format, size, pages, document id/version, title, source, licence, import time, text-layer status) | can't cite/validate/audit | [standards-library.md](../standards-library.md); V0.1.0 | 9–14 | V0.1.0 | open |
| SL5 | No full-text index (metadata in redb; self-built inverted index, Chinese by character/word, English by word; rebuildable) | standards search unusable; AI RAG has no retrieval base | [standards-library.md](../standards-library.md); V0.1.0 | 21–32 | V0.1.0 | open |
| SL6 | No provenance (report/scenario cites document id + version + SHA-256 + page) | citations unverifiable; fails traceability | [standards-library.md](../standards-library.md); V0.1.0 | 9–14 | V0.1.0 | open |
| SL7 | No licence/redistribution flags (not-redistributable material never enters export packages or the corpus repository) | redistribution risk | [standards-library.md](../standards-library.md); V0.1.0 | 5–8 | V0.1.0 | open |
| SL8 | No standards security limits (PDF/XML size, pages, decompression ratio, nesting depth; reject directory traversal) | hostile PDF/XML can exhaust resources | [standards-library.md](../standards-library.md), [SECURITY.md](SECURITY.md); V0.1.0 | 8–12 | V0.1.0 | open |
| SL9 | No consistency/version binding (user declares a standard version; scenario/report citations checked) | can't prove "which standard version was used" | [standards-library.md](../standards-library.md), [ccsds-parity.md](ccsds-parity.md); V0.1.0 | 7–11 | V0.1.0 | open |
| SL10 | No standards management UI or import flow (paths, rebuild index, delete/rescan, status) | users can't manage the library | [standards-library.md](../standards-library.md); V0.1.0 | 8–12 | V0.1.0 | open |
| SL11 | No standards deepening (OCR, incremental indexing, dedup, cross-library search) | scanned/incremental updates unavailable | [standards-library.md](../standards-library.md); V0.2.0 | 20–32 | V0.2.0 | planned |

## Localization

Localization weight 2%, V0.1.0 target 3% (i18n depth); English formal docs are a submission/release deliverable (L10–L11) and do not raise the localization score; L12–L13 are fonts/typography; L14 is V0.2 maintenance. See [documentation.md](../documentation.md) and [typography-and-style.md](../typography-and-style.md).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| L1 | i18n mechanism not implemented (string catalogs, language switching, date/number/unit regional formats) | adding languages later means rewriting the UI | [localization-parity.md](localization-parity.md) | 4–7 | V0.1.0 | open |
| L2 | First Chinese UI batch not implemented (localization definition: core UI paths ≈70% strings, estimated; V0.1.0 depth target 3%) | Chinese usability | [localization-parity.md](localization-parity.md) | 3–7 | V0.1.0 | open |
| L9 | Standards/AI UI strings and Chinese terminology undefined (index, citations, consent, degradation) | new panels lack Chinese copy | [localization-parity.md](localization-parity.md), [ai.md](../ai.md); V0.1.0 | 2–4 | V0.1.0 | open |
| L10 | No English formal docs (full translation + human review; Chinese working docs for the owner; submission/release requires the `docs/en/` mirror) | external submission/release unusable; reviewers can't read | [documentation.md](../documentation.md); V0.1.0 | 70–110 | V0.1.0 | open |
| L11 | No bilingual consistency CI gate (status lines/revision history/tables/links complete in both; machine translation never published directly) | languages drift; English may omit content | [documentation.md](../documentation.md); V0.1.0 | 11–17 | V0.1.0 | open |
| L12 | No font integration (craft-fonts manifest/OFL, `CRAFT_FONTS_DIR` optional runtime input, no committed fonts, system fallback, CJK strategy) | Chinese/English typography uncontrolled; font-licence risk | [typography-and-style.md](../typography-and-style.md), [ATTRIBUTION.md](../../ATTRIBUTION.md); V0.1.0 | 8–12 | V0.1.0 | open |
| L13 | No unified format checks (rustfmt max_width=150/use_small_heuristics=Max, clippy, status lines/headings/tables/code fences/naming) | inconsistent docs/code style; high review cost | [typography-and-style.md](../typography-and-style.md); V0.1.0 | 3–5 | V0.1.0 | open |
| L3 | Bilingual UI not complete (core paths in L2; non-core by version, 100% by V1.0.0) | Chinese users still second-class | [localization-parity.md](localization-parity.md); V0.2.0 | 15–25 | V0.2.0 | planned |
| L6 | No glossary or unit/regional-format spec (decimal comma, thousands separators, date order) | inconsistent regional display | [localization-parity.md](localization-parity.md); V0.2.0 | 8–14 | V0.2.0 | planned |
| L7 | CLI/MCP/diagnostic messages not localized | automation users see English errors | [localization-parity.md](localization-parity.md); V0.2.0 | 6–10 | V0.2.0 | planned |
| L8 | No CJK font fallback or IME compatibility (beyond craft-fonts) | Chinese displays boxes or candidate-window misalignment | Craft house rules font rules; V0.2.0 | 6–10 | V0.2.0 | planned |
| L14 | No continuous English documentation maintenance (sync translation for new features, glossary updates, reviewer rotation) | English lags each version | [documentation.md](../documentation.md); V0.2.0 | 10–16 | V0.2.0 | planned |
| L4 | Other languages not started (zh-Hant, ja, ko, de, etc.; ordered by demand after V0.3.0, complete before V1.0.0) | missing international markets | [localization-parity.md](localization-parity.md); V1.0.0 | 45–75 | V1.0.0 | planned |
| L5 | Complex text shaping and RTL unsupported (whether Arabic is included in V1.0.0 is under evaluation) | those language UIs unreadable | [localization-parity.md](localization-parity.md); V1.0.0 | 18–30 | V1.0.0 | planned |

## AI features

AI features weight 2%, V0.1.0 target 55%: DeepSeek provider, RAG (standards + scenario summary + knowledge pack/skills + formula sources/proof-status citations), consent/privacy, offline degradation, suggested commands requiring confirmation, AI safety; AI5/AI6 are red lines (zero telemetry, no fabricated data). See [ai.md](../ai.md).

| ID | Gap | Impact | Basis/evidence | Effort | Target | Status |
|---|---|---|---|---|---|---|
| AI1 | Agent tool descriptions and prompt quality unassessed (MCP/CLI discoverability) | agents can drive it but may not know how | [mcp.md](../mcp.md); [ai.md](../ai.md); V0.1.0 | 3–6 | V0.1.0 | open |
| AI7 | No DeepSeek provider (OpenAI-compatible `/chat/completions`, configurable endpoint/model, optional streaming, timeout/retry/rate limits; model and API version unverified) | C14's first provider missing | [ai.md](../ai.md); V0.1.0 | 17–26 | V0.1.0 | open |
| AI8 | No RAG retrieval (standards inverted index/BM25 + scenario summary; answers cite document id/version/hash/page) | assistant has no grounding | [ai.md](../ai.md), [standards-library.md](../standards-library.md); V0.1.0 | 19–30 | V0.1.0 | open |
| AI9 | No "say so when there is no evidence" citation handling (no fabrication, no unsourced conclusions) | hallucinations enter mission analysis | [ai.md](../ai.md); V0.1.0 | 6–10 | V0.1.0 | open |
| AI10 | No consent/privacy (off by default, explicit send-scope consent on first enable, key in settings 0600, no key in logs, clearable) | user standards and key risk | [ai.md](../ai.md), [SECURITY.md](SECURITY.md); V0.1.0 | 9–14 | V0.1.0 | open |
| AI11 | No offline degradation (no key/network failure → local retrieval + explicit error; standards/validation don't depend on AI) | offline users blocked or see vague errors | [ai.md](../ai.md); V0.1.0 | 6–10 | V0.1.0 | open |
| AI12 | No "suggest commands but never auto-execute" (CommandSpec id + params needs user confirmation and the normal command path) | AI could silently change scenarios | [ai.md](../ai.md); V0.1.0 | 8–11 | V0.1.0 | open |
| AI13 | No AI security boundary (prompt injection, standards content and model output as untrusted data, no automatic network downloads) | injected documents could induce privilege escalation | [ai.md](../ai.md), [SECURITY.md](SECURITY.md); V0.1.0 | 7–11 | V0.1.0 | open |
| AI14 | No mock provider or prompt/citation/degradation tests | critical paths unregressed; real API can't enter CI | [ai.md](../ai.md); V0.1.0 | 6–9 | V0.1.0 | open |
| AI15 | No token/cost/latency display or cancellation | long answers uncontrolled | [ai.md](../ai.md); V0.1.0 | 3–5 | V0.1.0 | open |
| AI16 | DeepSeek default model/endpoint/version unverified and unset | default config may be stale | [ai.md](../ai.md); V0.1.0 | 2–4 | V0.1.0 | open |
| AI17 | No AI session history/context trimming (length control for scenario summary and standards excerpts) | context overflow or cost blow-up | [ai.md](../ai.md); V0.1.0 | 4–6 | V0.1.0 | open |
| AI18 | No standards Q&A evaluation set (citation accuracy, no-evidence refusal rate) | RAG quality unmeasurable | [ai.md](../ai.md); V0.1.0 | 5–8 | V0.1.0 | open |
| AI2 | No assistant extensions, other providers, multi-turn or report generation (V0.2 deepening) | high barrier for non-experts | [ai.md](../ai.md); V0.2.0 | 30–50 | V0.2.0 | planned |
| AI19 | No standards+AI deepening (incremental indexing, more formats, cross-library search) | standards cover only the first format batch | [ai.md](../ai.md), [standards-library.md](../standards-library.md); V0.2.0 | 10–18 | V0.2.0 | planned |
| AI3 | No intelligent report interpretation/anomaly detection (access anomalies, orbit alerts) | analysts scan tables manually | V1.0.0 | 25–42 | V1.0.0 | planned |
| AI4 | No local-model integration or privacy boundary (offline usable, data never leaves the machine) | classified/offline users can't use cloud AI | model licensing under evaluation; V1.0.0 | 18–28 | V1.0.0 | planned |
| AI5 | No telemetry or training-data upload | privacy promise: zero telemetry by default; AI uses local/explicitly chosen models only | [AGENTS.md](AGENTS.md) | 0 (not done) | — | wontfix |
| AI6 | Never generate/fabricate orbit or ephemeris data | numbers must be traceable; AI only explains and assists | [architecture.md](architecture.md) | 0 (not done) | — | wontfix |

## Top 20 priorities

Ordered by "without it a workflow or acceptance gate cannot run"; the first 8 align with [ROADMAP.md Upcoming](ROADMAP.md#upcoming), followed by key CCSDS/kernel, STK import, mathlib/formal, skills, time-policy and English-doc rows.

| Rank | ID | Why here | Target |
|---|---|---|---|
| 1 | S1 | without workspace, xtask and CI gates, every later row is unverifiable | V0.1.0 |
| 2 | F1 | scenario, object tree and time systems are the foundation of all features | V0.1.0 |
| 3 | F2 | frames and EOP determine whether every number is right | V0.1.0 |
| 4 | F3 | propagation is the core output; SGP4 first | V0.1.0 |
| 5 | F25 | leap-second freeze takes effect 2027-05-20; time tags are part of acceptance gate 8 | V0.1.0 |
| 6 | N2 | the SGP4 public test set is the ruler for propagation | V0.1.0 |
| 7 | N3 | IERS/IAU test values decide whether frame conversion is trustworthy | V0.1.0 |
| 8 | F4 | without facilities and sensors, access has nowhere to start | V0.1.0 |
| 9 | F5 | access is STK's most-used analysis action | V0.1.0 |
| 10 | F6 | results can't be checked without display; 3D/2D is the work surface | V0.1.0 |
| 11 | F7 | reports and charts make analysis deliverable | V0.1.0 |
| 12 | FF1 | `.stkcraft` is the native save format; harden it first | V0.1.0 |
| 13 | FF5 | STK `.sc` directory sniffing is the entry to project-format import | V0.1.0 |
| 14 | FF36 | object tree/time/properties/derivable-orbit import, the M9 body | V0.1.0 |
| 15 | FF21 | time codes underpin NDM/import time tags (including no 23:59:60 after freeze) | V0.1.0 |
| 16 | FF27 | without an NDM conformance suite, CCSDS compliance can't be proven | V0.1.0 |
| 17 | ML9 | `xtask mathlib` makes source/test/used_by executable | V0.1.0 |
| 18 | ML13 | 10–15 core-identity proofs are the formal layer deliverable (M17) | V0.1.0 |
| 19 | ML15 | `xtask lean` makes proof builds auditable; not in shared CI | V0.1.0 |
| 20 | L10 | English formal docs are required for submission/release; review cannot be skipped | V0.1.0 |

The ranking is not a scheduling promise; scheduling follows [roadmap.md](docs-roadmap.md) and [ROADMAP.md](ROADMAP.md) Upcoming.

## Open verification

1. **Lean build cost and caching**: mathlib4 builds are GB-scale caches with minute-to-hour builds; local cache placement, the CI boundary (manifest consistency only) and pre-release owner-run gate duration need measurement.
2. **Pinned mathlib4 upgrade policy**: upgrading Lean/mathlib4 breaks proofs; need a fixed upgrade window, proof-repair flow and licence/attribution records.
3. **Selection of 10–15 proofs**: priority of core identities (rotation/quaternion composition, coordinate transformations, Kepler-root uniqueness, geodetic/ellipsoid, interval arithmetic, numerical-method properties) and the "formalizable/not-formalizable" criteria need review.
4. **FormulaSpec `lean`/`proofStatus` semantics**: how proved/unproved/not-formalizable synchronize with docs/reports/knowledge pack; whether missing `lean` blocks release needs a decision.
5. **Formal-layer honesty boundary**: no proof of full SGP4/HPOP, no claim that "all formulas are formalized"; external wording needs one confirmation.
6. **Lean toolchain not bundled/linked**: mathlib4/Lean are development-time proof tools; the product binary contains no Lean runtime; Lean sources in `formal/` are repository code (not Rust) and need the ADR exception note.
7. **Leap-second freeze details** (CGPM 2026: stop inserting from 2027-05-20, UTC–UT1 allowed 3600 s; frozen offset 37 s): external data-source update cadence, exceptions before 2035, history of negative leap seconds (none).
8. **English formal documentation review resources**: full `docs/en/` mirror, glossary, reviewer rotation; machine translation must not be published directly.
9. **ArtCraft launcher catalog/protocol, craft-extensions trust tiers, craft-fonts manifest/CJK licensing, release-notes generator, cross-app call security boundary**: verify per [suite-integration.md](../suite-integration.md) and [versioning-and-changelog.md](../versioning-and-changelog.md).
10. **Version ladder vs per-version row sums**: the global 1,260–1,950 / 3,840–5,890 are exact; row sums by target version are not equal per version; planner/Lead decide whether per-version alignment is required.

After verification, update affected rows, statuses and [Revision history](#revision-history); do not add temporary placeholders.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | minor | Align active owner version/changelog policy and foundation-first current-state boundaries; preserve earlier design records |
| 2026-11-08 | minor | Review revision (sixth round): added mathlib4/Lean 4 formal-layer gaps ML12–ML18 (`stkcraft-formal` Lean 4 package + pinned mathlib4, 10–15 core-identity proofs, FormulaSpec lean/proofStatus, `cargo xtask lean` pre-release owner-run gate, Lean build/cache management, upgrade maintenance, proof-status display and honest boundary); numerical dimension target 35%; V0.1.0 rows 1,260–1,950, full 3,840–5,890; 218 rows |
| 2026-11-08 | minor | Fifth round: leap-second freeze policy, English formal docs, version/changelog, fonts/typography, ArtCraft suite integration; 211 rows (old effort definitions obsolete) |
