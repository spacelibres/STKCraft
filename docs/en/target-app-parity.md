# Target-app parity: STKCraft vs Ansys STK 13.1.0

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This document is the authoritative parity assessment: how far STK still is from STKCraft, where V0.1.0 lands, how the numbers are measured, and how many agent-hours remain. [ROADMAP.md](ROADMAP.md) is the summary, [gaps.md](gaps.md) the work list; deep checklists are in [parity-checklist.md](parity-checklist.md), [ui-parity.md](ui-parity.md), [file-format-parity.md](file-format-parity.md), [hardware-parity.md](hardware-parity.md), [localization-parity.md](localization-parity.md); milestones are in [roadmap.md](docs-roadmap.md).

**Implementation exists; current parity is unverified.** The repository has native/CLI entry points, commands and renderers. This assessment retains the 2026-11-08 target/estimated baseline; no current score or remaining-effort estimate has been remeasured. Follow the [project plan](project-plan.md) for foundation acceptance, then replace individual targets with evidence rather than inferring completion from implementation or test counts.

This page answers three questions that cannot replace one another:

1. **Feature breadth**: how many items in the STK catalog have an equivalent command in STKCraft? (≈17%, ≈90/540; 60 STK-equivalent plus 30 extensions; excluding extensions ≈11%.)
2. **Feature depth and readiness**: for someone who must do real work, what percentage of STK does STKCraft match? (depth ≈24%, readiness ≈29%.)
3. **Remaining effort**: to V0.1.0 and to full parity, how many Opus 5.5-class agent-hours remain? (1,260–1,950; 3,840–5,890.)

Anchors for other documents: [`#headline`](#headline), [`#goals-and-measurement-methods`](#goals-and-measurement-methods), [`#audience-mainstream-practitioner`](#audience-mainstream-practitioner), [`#audience-essentials-user`](#audience-essentials-user), [`#by-feature-domain`](#by-feature-domain), [`#by-dimension-ready-for-real-work`](#by-dimension-ready-for-real-work), [`#remaining-effort-and-calibration`](#remaining-effort-and-calibration), [`#capability-boundaries-with-stk`](#capability-boundaries-with-stk).

## Headline

| Number | Value | Kind |
|---|---|---|
| **Feature breadth** (STK menu/command catalog hit rate) | **≈ 17% (≈ 90 / 540 items)** | target (60 STK-equivalent + 30 extensions; excluding extensions 60/540 ≈11%. Catalog estimated from public material; black-box measured from M0, see [parity-checklist.md](parity-checklist.md)) |
| Feature depth (13 weighted domains, features dimension) | **≈ 24% (24.25)** | estimated (automation and ecosystem 55%→65%, see [by feature domain](#by-feature-domain)) |
| **Readiness (ready for real work)** | **≈ 30% (30.1)** | estimated (ten-dimension weighted 30.11, see [by dimension](#by-dimension-ready-for-real-work)) |
| Mainstream practitioner (mission analyst) | **≈ 24% (24.5)** | estimated (38.53% × 0.85 × 0.85 × 0.88, see [audience: mainstream practitioner](#audience-mainstream-practitioner)) |
| Essentials user | **≈ 40% (40.1)** | estimated (54.97% × 0.90 × 0.90 × 0.90, see [audience: essentials user](#audience-essentials-user)) |
| V0.1.0 remaining effort | **1,260–1,950 agent-hours** | estimated (raw subsystems 1,810–2,780 × ≈0.70; 70% parallelizable → about 395–610 wall-clock hours, see [remaining effort and calibration](#remaining-effort-and-calibration)) |
| Full-parity remaining effort | **3,840–5,890 agent-hours** | estimated (1,260–1,950 + 2,580–3,940 later; 65% parallel → about 1,200–1,840 wall-clock hours) |
| Current implementation | **0 commands, 0 panels, 0 lines of product code** | measured (repository state, 2026-11-08; not a parity score) |

Four reading rules to avoid misusing the numbers:

- **One third of the 17% breadth is "new capability".** Of the 90 items, 60 correspond to STK catalog items and 30 are extensions STK does not have. The denominator remains 540 (project convention, comparable with earlier rounds); excluding extensions gives 60/540 ≈11%. Whenever 17% is cited, this must be stated.
- **Depth 24% and audience 24% are not contradictory.** Depth weights all 13 domains and the 32% of weight in zero-depth domains (Coverage 6%, Astrogator 10%, RF 8%, EOIR 4%, missile 4%) is unchanged; the audience view removes omitted modules from the denominator, raising the base to 38% and 54%, then interaction, numerics and file-exchange discounts bring it back to 24% and 39%.
- **Audience numbers are a multiplication model.** Discount factors must list evidence in the table (target evidence, replaced after delivery); this round changes file exchange from 0.80 to 0.88 and essentials from 0.85 to 0.90 because full CCSDS NDM read/write entered V0.1.0.
- **Effort is a net estimate.** 1,260–1,950 already deducts shared-crate reuse and parallel overlap; raw subsystems total 1,810–2,780. Do not add the two or apply the reduction twice.

Stage judgement: **design** (before pre-alpha, implementation 0). After V0.1.0 passes the [nine acceptance gates](docs-roadmap.md), it is expected to sit between pre-alpha and alpha: breadth ≈17%, readiness ≈30%, both below the 40% alpha band; no alpha date is predicted.

## Goals and measurement methods

### Benchmark target and version definition

- **Product**: Ansys STK (Systems Tool Kit) 13.1.0, Ansys 2026 R1; the desktop product supports only Windows x64 (Linux has STK Engine only, no desktop UI). The baseline is "version + public Help + public DevKit + local black-box observation", not a patch level on one machine.
- **Version facts** (public): 13.1.0 released **2026-03-05**, corresponding to **Ansys 2026 R1** (Help footer `v 2026 R1`, updated 2026-09); previous releases 13.0 (2025-08-08, 2025 R2) and 13.0.1 (2025-11-14). Relevant 13.x changes: from 13.0 rendering requires OpenGL 4.5; from 13.0.1 the Connect socket does not listen by default (Allow Connect must be checked); 13.1 adds Connect TLS/authentication and makes Python an Astrogator plugin language. **Unverified**: SKU and module ownership (licence file and Help Product page are authoritative; a third party mentions 2026-03-11, this document uses the official FAQ's 03-05). The baseline is fixed at 13.1.0; older-version differences are recorded in [gaps.md](gaps.md) only when they affect parity.
- **Benchmark target**: object model (Scenario, Satellite, Facility, Sensor, Access, …), workflows (create scenario → create objects → propagate → access → visualize → report → save → automate), numerical accuracy, automation interface shape. **Not** UI pixels, and not item-by-item menu names.
- **V0.1.0 added scope (C11–C19)**: C11 full CCSDS (NDM read/write, CDM/RDM/PRM read-only, time codes, conformance suite); C12 SPICE kernels (SPK 2/3/9/13, BPC/PCK, FK, LSK, CK, meta; no DSK); C13 standards library (PDF/text/XML/KVN/JSON read-only indexing and provenance); C14 DeepSeek (RAG, suggestions only, off by default); C15 project format (read-only STK `.sc` import + fidelity report; `.stkcraft` hardening); C16 `stkcraft-mathlib` (FormulaSpec source/test/used_by); C17 knowledge + object skills (generated validation, AI read-only); C18 delivery standards (leap-second freeze table, English docs, version/font/format, suite registration); **C19 formal layer** (`stkcraft-formal`: Lean 4 + pinned mathlib4 proofs of 10–15 core identities, FormulaSpec gains `lean`/`proofStatus`, `cargo xtask lean` owner-run release gate, not linked/bundled). Acceptance gates: **9**; milestones M0–M17 (see [roadmap.md](docs-roadmap.md)). CCSDS/SPICE/STK import have STK counterparts; the rest are extensions — the source of the "30 extension items" in 90/540.
- **Product family and packaging** (public): since **STK 12.3 (2021-10-20)** packaging is **STK Pro** (core modeling, 2D/3D, sensors, communications, radar, optics, geometry/time/space analysis, Chains, terrain and advanced constraints), **STK Premium (Space)** (+Astrogator, space environment, rendezvous/conjunction), **STK Premium (Air)** (+Aviator, missile/hypersonic/rotor profiles), **STK Enterprise** (+TETK, Behavior Engine). Before 12.3 it was "base product + add-ons"; **Integration** (Connect/COM) was a pre-12.3 add-on, no longer listed separately in official dependency tables (whether it is folded into Pro is **unverified**).
- **Modules that do not exist**: there is no product module called **STK Search** or **STK ConOps**. Search refers to object search and Astrogator search profiles; "ConOps" is a **workflow** for concept-of-operations analysis (composed from MTK/Chains/coverage), not a module name.
- **Specialized modules and adjacent products** (public): Scheduler, SOLIS, MTK, TETK, **ODTK (separate product)**, RF Channel Modeler, Parallel Computing, **STK Engine** (Windows/Linux), **STK X** (Windows ActiveX), **STK Cloud**, **PySTK** (`ansys-stk` 0.3.0, MIT, Python ≥3.10, Windows/Linux, optional gRPC), Analyzer (deprecated from 13.0), Aviator (Premium Air, 2025 R2). Names and packaging follow the licence file and Help Product page.
- **File and naming conventions**: an STK scenario is saved as a **directory** (main `.sc` file plus one file per object; satellites use `.sa`), not a single scenario file. `.vdf` is **Visual Data File** (packages scenario/data/models for STK Viewer or STK); **Vector Data File is `.vd`**, not VDF. Public material often confuses the two; this document, [file-format-parity.md](file-format-parity.md) and [parity-checklist.md](parity-checklist.md) use this convention.

### Clean-room and black-box methods

STK may be **observed**, not **read** — measurement is where boundaries are easiest to cross.

Allowed: install, launch, operate the UI with synthetic scenarios; capture screenshots by window handle (stored only under `plan/stk/screenshots/`, never committed); record menu item **names and paths**, behaviour and values; read public help/tutorials for facts only.

Forbidden: read file contents inside the installation (only enumerate filenames); disassemble or extract strings; copy icons/textures/ephemerides/samples/licence/help text; commit any STK-generated file.

Specifications and data sources are in the next section. Two hard clean-room boundaries remain: never read or link GPL/LGPL/AGPL astrodynamics implementations; STK itself is observed black-box only — no reading installation contents and no copying help text.

### Sources and licence boundaries

The facts in this document and [parity-checklist.md](parity-checklist.md) come from the table below — it determines what may be read, which libraries may be depended on, and what may enter the repository.

| Source | Use | Licence / boundary |
|---|---|---|
| STK public Help, release notes, public tutorials | versions, module names, menu names, visible behaviour | facts only; do not copy help text, screenshots or sample scenarios |
| **STK DevKit** | interface semantics: Object Model, Connect, PySTK, Engine, STK X | **documentation, not code**; read semantics only (paths, command groups, return values); do not copy text/examples/headers |
| **CCSDS** local library (496 documents, 244 document numbers) | navigation/attitude/tracking exchange specifications (ODM/ADM/TDM/NDM-XML/CDM/RDM/PRM/time codes) | cite only **document number, title, clause number, self-written summary**; PDFs not in git; see [ccsds-standards.md](ccsds-standards.md) and [ccsds-parity.md](ccsds-parity.md) |
| **NAIF / SPICE** docs and kernels | ephemeris kernel specifications and test data | commercial use allowed at no charge; **redistribution of an unmodified toolkit needs written permission**; not OSI. → do not link CSPICE; metadata may enter the repository, binaries may not |
| **nyx-space** | optional black-box comparison oracle (numbers only) | **AGPL-3.0** (also commercially dual-licensed): no dependency, no source reading, no linking; black-box comparison on synthetic cases only |
| **anise** | reference implementation for SPICE kernel formats (BSP/SPK, BPC/PCK; no CK/DSK/IK/EK) | **MPL-2.0**, not on the Craft dependency allowlist: no dependency; format reference and comparison only |
| **hifitime** | time-semantics reference (leap seconds, time scales) | **MPL-2.0**, not on the allowlist: no dependency; calendar arithmetic still goes through `chrono` |
| **CSPICE** | optional oracle | C library + FFI needs `unsafe`, violating repository rules; not linked, not bundled |
| **DeepSeek API** (OpenAI-compatible) | first AI provider | public API docs; **user-owned key** (settings 0600 or environment variable), never in logs/projects/git; off by default, send scope requires consent; default model **unverified**; no SLA |
| **craft-pdf**, **craft-ai-core** | PDF extraction; provider/job/consent contracts | MIT/Apache shared libraries; PDF treated as untrusted input (size/page/decompression-ratio limits), scanned pages report "no text layer" |
| **redb** and an HTTP client | standards metadata index; DeepSeek calls | MIT/Apache, on the allowlist; no SQLite/C, no MPL/AGPL |
| **Public literature and standards** (mathlib sources) | book/paper/standard + author/year/section page/DOI | record **bibliographic information** only; do not copy body text/tables/derivations; no source means no mathlib entry |
| **System knowledge pack and skills** (self-produced) | knowledge pack, skills, command/schema index | generated, read-only, xtask-validated; AI/MCP read-only, citations carry id and version |
| **CGPM leap-second decision** (public resolution) | 2027-05-20 freeze, TAI−UTC=37 s, historical table | facts and dates only; do not copy resolution text; table versioned and updated with releases |
| **ArtCraft suite public docs** (Launcher, craft-fonts) | launcher catalog fields/protocol, font manifest and OFL, extension-store rules | read semantics only; **fonts never enter this repository**; do not copy brand assets |
| **mathlib4 / Lean 4** (Apache-2.0) | `stkcraft-formal` definitions and proofs (rotations/quaternions, Kepler-root uniqueness, ellipsoid, interval arithmetic) | **development-time proof tool only**, pinned commit; not linked/bundled/in the binary; shared CI does not run Lean; do not copy their source |
| Public baselines and standards | Vallado SGP4 test set, IERS/IAU test values, WGS84/EGM2008, IGS SP3, glTF, 3D Tiles | record source and licence; large data goes to the corpus repository |

Four consequences:

1. **The dependency list will never contain an MPL/AGPL astrodynamics library.** nyx-space (AGPL-3.0), anise and hifitime (MPL-2.0) are outside the allowlist; at most they are owner-run **black-box oracles** on synthetic cases, not part of the implementation.
2. **SPICE kernel reading is implemented in-house, not by linking CSPICE.** SPK 2/3/9/13, BPC/PCK, FK, LSK, CK, meta-kernel are read by `ephem::kernel` (V0.1.0), with CSPICE only as an optional oracle; this also settles licence redistribution and `unsafe`. Decision in [ADR-0002](../adr/0002-ccsds-first-and-spice-kernels.md).
3. **CCSDS is the specification baseline, not copyable text.** The local library is read-only; implementation rewrites semantics and test messages are self-made. V0.1.0 delivers full NDM read/write and conformance suite; mapping in [ccsds-parity.md](ccsds-parity.md).
4. **The user standards library and AI output are untrusted data.** The library is mounted read-only; content and licensing are the user's responsibility, and flags are recorded, not endorsed. AI answers and retrieved text are treated as data, not instructions; citations must carry document id, version and SHA-256; AI only suggests commands and execution requires confirmation. It sends nothing by default; without a key/offline it only does local retrieval and states the degradation.
5. **mathlib formulas need sources; skills are read-only and registry-generated.** FormulaSpec records bibliographic data (author/year/section page/DOI); `cargo xtask mathlib` validates source, tests and used_by; UI/AI cite formula id + source. knowledge/skills are generated from CommandSpec, schema and the mathlib registry; `xtask skills` prevents drift; AI/MCP are read-only. The formal layer proves only core identities and `proofStatus` says proved/unproved.

### Building the menu-catalog oracle

The goal is a catalog of "which user-visible commands STK has": names, paths, categories (main menu/toolbar/context/object property dialog) and availability preconditions. It is the breadth denominator and the input to [parity-checklist.md](parity-checklist.md).

Steps (from M0):

1. In an empty scenario and a standard synthetic scenario (satellite + ground station + sensor), expand menus deterministically and record leaf items; insert objects and enumerate object-related items again.
2. Do one pass each for toolbar and context menu, deduplicate by category; for property dialogs record only page signatures and field-group names.
3. Output a list containing only names and paths, with version/date/machine in the header; the owner maintains it and it is reviewed before entering the repository; unreviewed catalogs are not used for external numbers.
4. Compare with the command registry and produce hit/miss tables (read by `cargo xtask parity`, available after M0).
5. Re-run when STK is upgraded (13.1 → next), record the diff in parity-checklist revision history; if 540 changes, update Headline and [ROADMAP.md](ROADMAP.md) together.

Before M0, 540 is the catalog size **estimated from public material and tutorials**, marked "estimate, pending measurement"; every percentage with 540 as denominator (including 11%) inherits that uncertainty. The sampling quota is in [parity-checklist.md](parity-checklist.md#statistics-definition).

### Comparison with STK numbers: owner-run oracle

Numerical fidelity cannot rely on "looks right". Comparison with STK is an **owner-run oracle**:

- **Why not in CI**: requires a licence, a Windows desktop and manually confirmed scenarios; shared CI has none. CI runs public baselines only.
- **Method**: run the same synthetic scenario (SGP4/J2 each 7 days, ground-station access windows, coordinate conversions, solar elevation and eclipse) once in STK and once in STKCraft, export CSV and compare position/velocity/angles and event times.
- **Recording**: results go to the `stkcraft-corpus` repository; the corresponding rows change from `target, unverified` to `measured` with sample size and tolerance; unrun rows stay unverified.
- **Tolerance written before measurement**: TwoBody < 1e-9 km/day; J2 < 1e-6; SGP4 vs reference < 1e-6 km; HPOP vs STK < 100 m/day (target, pending measurement). Tolerance and sample size must appear together.
- **Not promised**: until the owner runs the oracle, no statement that "numbers match STK" holds (see [capability boundaries](#capability-boundaries-with-stk)).

### Measurement on the STKCraft side

- **Breadth**: `cargo xtask parity` generates the hit table in [parity-checklist.md](parity-checklist.md) from the command registry (CommandSpec menu paths). A hit = a **functionally equivalent** CommandSpec, not a same-name one; an STK menu item needing several commands is "partial hit" and not counted as a full hit (definition in the checklist).
- **Depth/accuracy**: every propagator, frame chain and access constraint has regression tests; only after tests pass and sample size and tolerance are documented may estimated become measured. Test sources are public baselines (Vallado SGP4 test set, IERS/IAU values, analytical solutions, brute-force sampling).
- **UI**: control-channel `ui.screenshot` / `ui.render` screenshots compared with local STK screenshots, plus the manual checklist (see [ui-parity.md](ui-parity.md#acceptance-methods)).
- **Performance**: the hardware-parity benchmark table (startup, propagation throughput, access solving, rendering frame rate, loading).
- **Automation**: end-to-end scripts over control channel/CLI/MCP, verifying "programmatic calls never open dialogs" and "the same command behaves consistently on three channels".

### Labelling rules

| Label | Meaning | Use here |
|---|---|---|
| `target` | V0.1.0 target value | most scores |
| `estimated` | calculated from weights/discounts/rates | depth, readiness, audience, effort |
| `measured` | has command, sample size and reproduction method | replace rows after delivery |
| pending measurement / unverified | STK-side fact not black-box confirmed | catalog, menus, version, accuracy |

Hard rules: every percentage must be reproducible from the weights on this page; numbers without a reproduction path do not enter tables; ranges use an en dash (–), not a hyphen.

## Audience: mainstream practitioner

The mainstream practitioner is the **mission analyst** who uses it every week: build scenario/satellites/ground stations, compute access, view 3D/2D, produce reports, hand to colleagues. Excluded: Astrogator, Coverage, RF, OD, missile/ConOps, Chains/Scheduler, plugins, non-English UI.

| Domain (weekly use) | Weight | V0.1.0 depth | Weighted |
|---|---:|---:|---:|
| Orbit propagation (TwoBody/J2/J4/SGP4/numerical HPOP) | 19% | 37% | 7.03 |
| Access and constraints | 24% | 37% | 8.88 |
| 3D/2D visualization | 14% | 31% | 4.34 |
| Facilities, targets and sensors | 11% | 31% | 3.41 |
| Reports and charts | 9% | 27% | 2.43 |
| Scenario, time and units | 8% | 55% | 4.40 |
| Automation and ecosystem (command surface + skills/knowledge + suite) | 7% | 68% | 4.76 |
| File exchange (CCSDS NDM/OEM/TLE/CSV; read-only STK `.sc` import) | 8% | 41% | 3.28 |
| **Core weighted depth** | **100%** | | **38.53 ≈ 38.5%** |

Depth uses the same numbers as [by feature domain](#by-feature-domain) and [by dimension](#by-dimension-ready-for-real-work); weights estimate where an analyst spends the week. This round raises automation 65%→68% (suite and skills deepen the command surface), file exchange 40%→41% (STK import plus trustworthy time codes after the leap-second freeze), reports 26%→27%, propagation 36%→37%.

| Discount | Factor | V0.1.0 target evidence (measured after delivery) |
|---|---:|---|
| Interaction fidelity (camera, object-tree context menu, property-panel density) | ×0.85 | 3D camera has only zoom/rotate/pan/track; view saving, multi-window sync and inline property editing are simplified (see [ui-parity.md](ui-parity.md#v010-target-items-and-gaps)) |
| Numerical trust (usable for delivery) | ×0.85 | Until the owner-run oracle is complete, HPOP and access event times can only be `target, unverified`; analysts will not put unverified numbers in reports |
| File exchange with colleagues (CCSDS, TLE, `.sc`) | ×0.88 | Full CCSDS NDM read/write, time codes and SPICE kernels make ephemeris/attitude/tracking exchangeable; but `.sc` is read-only and the private schema is incompatible, so STK private-format round trips are impossible, hence not 1.0 |

**Mainstream practitioner ≈ 38.53% × 0.85 × 0.85 × 0.88 = 24.50% ≈ 24%** (estimated).

Reading: 24% is still below the 30% readiness: three hard discounts, lower visualization/report depth, read-only `.sc`. Gains come from automation 55%→65%, file exchange 36%→40% and numerical trust (sources + formal proofs make results more usable, but the oracle is unrun so the discount stays 0.85). The next things to improve remain **verifiable numerics + writable engineering interoperability + interaction efficiency**.

## Audience: essentials user

Essentials users occasionally view a mission geometry: create a scenario, place a satellite, play the animation, measure elevation, save an image and send it to a colleague. Excluded: advanced constraints, report styling, scripting, batch analysis.

| Core feature | Weight | V0.1.0 depth | Weighted |
|---|---:|---:|---:|
| Startup, new/open scenario | 9% | 70% | 6.30 |
| Create satellite (classical elements or TLE) | 13% | 56% | 7.28 |
| Propagation and orbit display | 14% | 50% | 7.00 |
| Create facilities and sensors | 9% | 46% | 4.14 |
| Compute access and see results | 14% | 49% | 6.86 |
| 3D/2D view operations (zoom, track, pick) | 8% | 41% | 3.28 |
| Time animation (play, step, jump) | 7% | 56% | 3.92 |
| Report/chart export | 5% | 31% | 1.55 |
| Save and reopen own scenario | 9% | 76% | 6.84 |
| AI assistant Q&A / standards search (local library) | 6% | 68% | 4.08 |
| Formula/skill search (mathlib source + skills explanations) | 6% | 62% | 3.72 |
| **Core weighted depth** | **100%** | | **54.97 ≈ 55%** |

| Discount | Factor | V0.1.0 target evidence (measured after delivery) |
|---|---:|---|
| Startup and stability | ×0.90 | first release, CI gates exist but real-machine coverage is limited; Web is view-only (see [hardware-parity.md](hardware-parity.md)) |
| Discoverability | ×0.90 | menus/toolbar/object tree follow STK habits, but shortcuts, context menus and hints are first-release; no onboarding |
| Opening files from others | ×0.90 | full CCSDS NDM read/write, OEM/TLE/CSV and own `.stkcraft` interconvert, **STK `.sc` folders import read-only with unknown items listed**; but no write-back and private schema is not fully promised, so not 1.0 |

**Essentials ≈ 54.97% × 0.90 × 0.90 × 0.90 = 40.07% ≈ 40%** (estimated).

Reading: 40% is above the 24% mainstream and above the 30% readiness. Essentials users touch only a dozen core actions, exactly the V0.1.0 core system + CCSDS + formula/skill search; the three discounts cover "can't find the menu, read-only `.sc`", but not the "numbers must be trustworthy" bar. The path 40%→60% is short; 24%→40% is long.

## By feature domain

Weights estimate each domain's share of STK user value; depth is the proportion V0.1.0 will deliver, not current implementation. Zero depth does not mean meaningless: these domains total 32% weight, kept visible so the price of "not done" is honest.

| Domain | Weight | V0.1.0 target depth | Evidence / main gaps | V0.1.0 effort (net) | Target version |
|---|---:|---:|---|---:|---|
| Scenario, time and units | 6% | 55% | has: UTC/TAI/GPS, UTCG/JD/MJD/ISO, play/step/jump/loop, animation modes, unit systems; **leap seconds via a versioned table** (CGPM-2026: 2027-05-20 freeze, TAI−UTC=37 s, 27 historical events parse, no custom algorithm). missing: scenario templates, multiple scenarios in parallel, complete time-format/unit presets | 63–87 | V0.1.0 |
| Central bodies, frames and ephemerides | 7% | 30% | has: Earth/Moon/Sun/eight planets; ICRF/J2000/Fixed/ITRF/TOD/MOD/TEME, topocentric NED/ENU, body, custom chains; IAU 2006/2000A, EOP; VSOP87/ELP2000; **in-house NAIF/SPICE kernel reading** (SPK 2/3/9/13, BPC/PCK, FK, LSK, CK, meta). missing: 40+ built-in frames, VGT coordinate chains, DSK, terrain occlusion, higher-order gravity fields | 75–110 | V0.1.0 |
| Satellite modeling and orbit propagation | 14% | 35% | has: classical elements/Cartesian/spherical/TLE; TwoBody, J2, J4, SGP4, HPOP (J2–J4 or 8×8 gravity, drag, solar radiation pressure, Sun-Moon third body; RK4/RKF45/DP8). missing: Astrogator, OD, complex attitude models | 80–125 | V0.1.0 |
| Ground facilities, targets and sensors | 8% | 30% | has: Facility, Target, AreaTarget (basic), Sensor (cone/rectangle FOV, fixed/tracking boresight). missing: LineTarget, Place, GroundVehicle, Aircraft, Ship, Missile, LaunchVehicle, Constellation (**no Submarine class**); antennas/transceivers | 40–65 | V0.1.0 |
| Access and constraints | 12% | 35% | has: adaptive sampling + event refinement; elevation/azimuth/range/range-rate/line of sight/solar elevation/illumination/time window; interval tables, reports, charts, 2D/3D links. missing: Basic, Central Body, Terrain/3D Tiles Mask constraints, custom constraints, RF/link, coverage and chain access | 55–90 | V0.1.0 |
| 3D/2D visualization | 10% | 30% | has: Earth/procedural textures, star field, orbit lines, ground tracks, code-drawn icons, FOVs, access links, day/night, camera (Earth-fixed/inertial, tracking, zoom); 2D equirectangular/Mercator, ground tracks, picking. missing: glTF, terrain imagery library, volumes/clouds, 3D Tiles, layout persistence | 75–110 | V0.1.0 |
| Reports, charts and calculation objects | 7% | 25% | has: object/orbit/access reports (TXT/CSV), time-series charts (SVG/PNG), shared with commands, same engine; reports can carry **provenance** (document id + version + SHA-256). missing: Report & Graph Manager style library, Calculation Objects (including VGT), Connect report commands | 30–47 | V0.1.0 |
| Coverage | 6% | 0% | no grid coverage, FOM or coverage maps; STK's 16 FOM classes (Access Duration, Revisit Time, DOP, N Asset, etc.) not in V0.1.0 | 0 | V0.2.0 |
| Astrogator maneuvers and target solving | 10% | 0% | no maneuver sequences, target solving/optimization or differential correction; explicitly out of V0.1.0 | 0 | V0.3.0 |
| RF/communications and radar | 8% | 0% | no transmitters/receivers/antennas, link budget or radar; explicitly out of V0.1.0 | 0 | V0.4.0 |
| EOIR/sensor products | 4% | 0% | no electro-optical/infrared imaging chain; explicitly out of V0.1.0 | 0 | V0.5.0 |
| Missile/ConOps/rendezvous and conjunction | 4% | 0% | no missile trajectories, no ConOps (an analysis **workflow**, not a module), no AdvCAT rendezvous/conjunction; explicitly out of V0.1.0 | 0 | V0.5.0 |
| Automation and ecosystem | 4% | 65% | has: command registry, control channel, CLI, MCP, headless computation; CCSDS/kernels/standards/AI/mathlib/knowledge/skills share one command surface, AI only suggests with confirmation, skills read-only and searchable; ArtCraft Launcher catalog registration. missing: Connect, COM, PySTK compatibility, plugin SDK, Scheduler | 30–45 | V0.1.0 |
| **Total** | **100%** | **≈ 24% (24.25)** | | **448–679** | |

Effort: 448–679 is **domain body** net effort; cross-domain work (M0 40–60, CCSDS+conformance 100–145, SPICE 55–90, STK import 45–70, UI/i18n/release 55–90, standards 100–155, AI 110–173, mathlib 65–105, skills 70–105, English docs 82–128, version/fonts/suite 30–50, formal M17 60–100) totals **812–1,271**, and the sum is **1,260–1,950**, aligned with M0–M17; the latter six categories are not among the 13 domains and appear only in cross-domain rows.

Why keep zero-depth weights: deleting 32% would jump depth to ≈36% (24.25 / 68), seemingly "closer to STK" but equivalent to claiming users do not care about Astrogator and Coverage. Keeping the weights makes positioning honest — **a core-system release, not a shrunken STK**; the added CCSDS/SPICE/standards/AI are not in the 13 domains and show up in file/ecosystem/AI dimensions.

## By dimension (ready for real work)

Ten dimensions answer "can a professional replace STK with it". Weights reflect switch-decision order: features and file compatibility first, stability and numerics next, performance and ecosystem next, platform/localization/AI last.

| Dimension | Weight | V0.1.0 target | Kind | Basis |
|---|---:|---:|---|---|
| Feature depth (13 weighted domains) | 40% | 24% | estimated | [by feature domain](#by-feature-domain) (24.25) |
| Numerical fidelity/accuracy (mathlib sources + formal proofs) | 12% | 35% | target (unverified) | every mathlib formula has source/test/used_by; core identities have Lean 4/mathlib4 proofs and proofStatus; leap seconds via CGPM-2026 freeze table; accuracy against public baselines, STK-side comparison pending owner-run oracle |
| UI/UX fidelity | 10% | 23% | estimated | [ui-parity.md](ui-parity.md) (16 areas weighted 22.99; including AI, standards, formula browser, knowledge/skills, fonts/typography, suite panel) |
| Files and interoperability (including STK import) | 12% | 40% | estimated (module level) | full CCSDS NDM read/write + SPICE kernels + native `.stkcraft` hardening + TLE/OEM/CSV + **read-only STK `.sc` import with per-item fidelity report**; `.sc` no write-back, private schema not fully promised. Definitions in [file-format-parity.md](file-format-parity.md) |
| Stability and correctness | 9% | 25% | target | first release, CI gates, no panic; real-machine coverage limited |
| Performance | 5% | 25% | target | hardware-parity baselines: startup < 2 s; 1000 satellites × 7 days × 60 s SGP4 < 10 s (8 cores) |
| Ecosystem and automation (skills/knowledge/suite) | 5% | 55% | target | control channel/CLI/MCP + knowledge pack + object skills; ArtCraft Launcher catalog registration and read-only discovery; no Connect/COM/PySTK/plugin SDK |
| Platform | 3% | 60% | target | four desktop platforms + Web viewing; signing and packaging unverified |
| Localization | 2% | 3% | target | English source language + Chinese start; STK multilingual set not benchmarked |
| AI features (knowledge pack + skills) | 2% | 55% | target | DeepSeek assistant reads the knowledge pack first (including leap-second policy and suite app list), explains objects/formulas via skills, answers with citations, only suggests commands requiring confirmation; no-key/offline degradation. STK-side AI is a different class and not compared item by item |
| **Readiness (ready for real work)** | **100%** | **≈ 30% (30.1)** | estimated | |

Recompute: 0.40 × 24 + 0.12 × 35 + 0.10 × 23 + 0.12 × 40 + 0.09 × 25 + 0.05 × 25 + 0.05 × 55 + 0.03 × 60 + 0.02 × 3 + 0.02 × 55 = 9.60 + 4.20 + 2.30 + 4.80 + 2.25 + 1.25 + 2.75 + 1.80 + 0.06 + 1.10 = **30.11**, written as `≈ 30%`, with 30.1 in parentheses.

Two easy misreadings:

- **Feature depth 40% + files 12% + numerics 12% = 64%**, and these three decide whether professional users switch; performance is only 5% because mission-analysis computation is not a bottleneck on modern CPUs (1000 satellites × 7 days SGP4 is on the order of 10 s).
- **Platform 60% vs localization 3%** shows the V0.1.0 strategy: cross-platform is our structural advantage over STK; localization is a long-term investment and the first release does not do it.

The files and interoperability dimension rose from 12% to **40%**: full CCSDS NDM read/write, SPICE kernels, native `.stkcraft` hardening, TLE/OEM/CSV interchange and **read-only STK `.sc` scenario-folder import + per-item fidelity report**. Why not 100% is in [file-format-parity.md](file-format-parity.md): `.sc` no write-back, private schema not fully promised, some exports and XFDU archiving not done. AI 55% contributes 1.1 points, UI 23% contributes 2.3, ecosystem 55% contributes 2.75, numerics 35% contributes 4.2 (the formal layer improves auditability).

## Remaining effort and calibration

### Calibration definitions

- **Unit**: `agent-hours`, calibrated to an **Opus 5.5-class agent**, following the Craft series.
- **Rates**: first-build `presence`-level commands about **25 commands/agent-hour**; medium features 2–5 h; subsystems (frame chains, HPOP, access solver, renderer, CCSDS codec, kernel reader, PDF extraction/index, formula library) 40–140 h; "depth" work adds a **1.3× verification tail** (regression tests, numerical benchmarks, conformance suite, source checks, screenshot comparison).
- **Why ranges**: eight unknowns — SGP4/frame-chain accuracy rework, access-solver numerical stability, wgpu rendering and picking, NDM negative-case scale, PDF extraction and Chinese indexing, RAG citation accuracy, FormulaSpec source checks, `.sc` unknown-item inventory. Width about ±20%, widest for M11–M14 (first time).
- **Not counted**: calendar time waiting for STK licences and Windows machines, human review, translation review, release approval, real DeepSeek API waiting/cost, user standards copyright review.

### Subsystem effort

"V0.1.0 raw" is the pre-reduction scope estimate; summing rows gives 1,810–2,780 (authoritative); after about 30% reduction it is 1,260–1,950. Later versions are listed as increments and are not discounted again.

| Subsystem | V0.1.0 raw |
|---|---:|
| Workspace, xtask, CI, release skeleton (M0) | 55–80 |
| Scenario, time (including leap-second policy) and object model (M1) | 90–125 |
| Central bodies, frames, ephemerides and EOP (M2) | 100–150 |
| Propagators (M3) | 110–170 |
| Facilities, targets and sensors (M4) | 60–90 |
| Access engine and constraints (M5) | 75–120 |
| 3D/2D visualization (M6) | 100–150 |
| Reports, charts and provenance (M7) | 45–65 |
| Full CCSDS NDM read/write + conformance suite (M8 part 1) | 130–200 |
| NAIF/SPICE kernel reading (M8 part 2) | 80–120 |
| STK project import + `.stkcraft` hardening (M9) | 60–95 |
| Automation, UI shell, i18n and release (M10) | 120–185 |
| User standards library (M11) | 140–210 |
| AI/DeepSeek integration (M12) | 150–235 |
| mathlib (M13) | 90–140 |
| knowledge + object skills (M14) | 95–145 |
| English formal documentation (M15) | 110–170 |
| Versioning/changelog/fonts/unified format + suite registration (M16) | 40–65 |
| mathlib4 / Lean 4 formal layer (M17) | 90–140 |
| Platform, Web and release packaging | 35–55 |
| Tests, numerical benchmarks, corpus and performance | 35–70 |
| **Subtotal** | **1,810–2,780** |

Reduction: `1,810–2,780 × ≈0.70 ≈ 1,260–1,950`. It comes from three sources and must not be counted twice — shared-crate reuse (craft-libs atomic writes, time primitives, `craft-pdf`, `craft-ai-core`, CI actions, `craft-fonts`), parallelizable and wait-overlap work, and design-phase reductions (deepening explicitly deferred to V0.2+). Lean build cost is outside the reduction (owner-run release gate, see [formal-methods.md](../formal-methods.md)).

Later increments by version ladder (agent-hours):

| Version | Theme | Increment |
|---|---|---:|
| V0.2.0 | Coverage + Calculation Objects + AI/skills deepening + ArtCraft suite integration + XFDU export evaluation + formal expansion | 480–680 |
| V0.3.0 | Astrogator-lite | 340–480 |
| V0.4.0 | RF/Radar | 290–430 |
| V0.5.0 | EOIR/Missile/OD/CDM | 520–760 |
| V0.6.0 | STK interoperability deepening/Connect/PySTK/RDM/PRM | 410–640 |
| V1.0.0 | full parity completion | 540–950 |
| **Later subtotal** | | **2,580–3,940** |

**Full parity = V0.1.0 net 1,260–1,950 + later net 2,580–3,940 = 3,840–5,890 agent-hours.** The subsystem table and the version ladder agree in total; do not add them. Details in [roadmap.md](docs-roadmap.md).

### Parallelism

- **V0.1.0**: about 70% of work can be split by crate/domain across 6–8 agents (frame chains, propagators, access, rendering, reports, CCSDS, SPICE, standards, AI, mathlib, knowledge/skills, formal layer, docs and suite are mostly decoupled; UI shell and engine have interface dependencies). Serial portion ≈30% → about **395–610 wall-clock hours**; Lean builds are an owner-run release gate and not on the parallel critical path.
- **Full parity**: about 65% parallelizable, but more human steps: numerical oracles must be owner-run, English docs/translation need native review, releases need signing approval, real DeepSeek API and user standards are validated only in the owner environment, and mathlib sources/formal proofs need human review. At 30% serial, **≈1,200–1,840 wall-clock hours**; at a strict 35%, 1,344–2,062 h, the difference coming from review waits and overlap — the low end is optimistic. Recompute after M1 and write back.

### Why 1,260–1,950 and 3,840–5,890

**Why V0.1.0 is not 700 h.** Of the nine gates, gates 5–9 are CCSDS/NAIF, standards+DeepSeek, project format+mathlib+skills, leap seconds+English docs+version/suite, and the formal layer. M8 155–235, M11 100–155, M12 110–173, M13 65–105, M14 70–105, M15 82–128, M16 30–50, M17 60–100 h already total 672–1,046 h; baselines and screenshot comparison add another 20–30%. Skipping any item means "runs but is not trustworthy, auditable, bilingual or formally verifiable".

**Why full parity is not 10,000 h.** Core algorithms have public implementations and test sets; CCSDS/NAIF have public specifications; the Craft ecosystem provides shared crates, CI and release flows; egui/wgpu saves a self-built UI. What remains is mostly **module count** (Astrogator, Coverage, RF, EOIR, OD, Chains are each independent subsystems), **numerical verification** and **data quality**.

**Sensitivity.** Tightening HPOP to < 10 m/day: +60–120 h; conformance suite covering more clauses: +30–60 h; standards OCR: M11 +80–150 h (not done); AI multi-turn and orchestration: M12 +40–80 h; mathlib expanded to ~1,200 entries: M13 +40–70 h; `.sc` Workbook coverage: M9 +25–45 h; two-person English review: M15 +40–70 h; suite expanded to cross-app driving: M16 +30–60 h; formal layer expanded to 30 identities: M17 +60–120 h (mathlib4 upgrades may require reproving). Degrading AI to local retrieval only saves 60–100 h but loses the "AI 55%" target.

**Reference point.** cadcraft's first release had about 51,000 lines, 290 commands and 47% breadth, using about 11.5 Opus 5.5 agent-hours (with some parallelism). STKCraft's first release has about 120 commands but ten "first time" subsystems: CCSDS, SPICE, standards, AI, mathlib, knowledge/skills, STK import, English docs, suite and formal layer, plus formula sources/tests and core-identity proofs — the main reason for 1,260–1,950.

## Capability boundaries with STK

This section is a **prohibition list** for reviews, README, release notes and PRs: these statements do not hold in V0.1.0 or before full parity.

| Must not claim | Reason | Acceptable phrasing |
|---|---|---|
| Pixel-identical UI / screenshot comparison passed | clean room observes behaviour only; icons and layout are original | "rebuilds the information hierarchy of object tree, properties, 3D/2D and time bar" |
| Item-by-item menu parity / menus fully matched | catalog itself is pending measurement; same-name-different-meaning and same-meaning-different-name items both exist; 30 of the 90 are our additions with no STK counterpart | "≈90 / 540 items (60 STK-equivalent, 30 extensions; estimated catalog)" |
| Full `.sc` compatibility (read and write) | scenarios are directories (`.sc` + per-object files such as `.sa`), schema unpublished; V0.1.0 is read-only import with per-item reporting, no write-back | "read-only import + fidelity report; failures error without crashing" |
| Numbers exactly match STK | no per-scenario comparison samples before the owner-run oracle | "target, unverified; tolerance and sample size in the methods section" |
| Performance equal to or faster than STK | no same-machine, same-scenario comparison data | "internal baselines: startup < 2 s, 1000 satellites × 7 days SGP4 < 10 s (8 cores)" |
| Module coverage parity (Coverage/Astrogator/RF/EOIR/missile/OD/Chains) | explicitly out of V0.1.0; delivered by the version ladder | "delivered by the version ladder from V0.2.0, see [roadmap.md](docs-roadmap.md)" |
| Full CCSDS compliance / CCSDS-certified / byte-identical with any implementation | CCSDS has no official certification program; conformance uses synthetic samples + equivalent rewrites of official examples, not copied text, and does not promise byte identity with other implementations | "full NDM read/write + self-built conformance suite; not officially certified" |
| User standards library = authoritative standards source / we guarantee content correctness | it is user material; we only do read-only indexing, hashing and provenance; content/version/licence are the user's responsibility; scanned pages only report "no text layer", PDF layout not guaranteed | "local read-only index + document id/version/SHA-256; content responsibility is the user's" |
| AI answers are correct / can execute directly / uploads standards | model output is untrusted; citations are given only when the library actually has the document; only suggests commands, execution needs confirmation; no key/offline does local retrieval with degradation; sends nothing by default | "suggestions with citations; never auto-executes" |
| Full SPICE kernel compatibility / "uses CSPICE" | in-house reading only for SPK 2/3/9/13, BPC/text PCK, FK, LSK, CK, meta-kernel; CSPICE not linked; DSK not done; untested kernel types are not compatible | "in-house reading for the listed kernel families; CSPICE is only an owner-run oracle, not the implementation" |
| STK `.sc` import "lossless / writable" | private schema unpublished; only derivable content is imported, unknown items reported item by item, no write-back, no full-fidelity promise | "read-only import + fidelity report; unsupported items listed; no crash" |
| mathlib formulas "directly citable as standard answers" | sources are bibliographic, not verbatim copies; accuracy is per test vectors and tolerances; unmeasured marked unverified | "formula id + source + test vectors; accuracy labelled separately" |
| knowledge/skills can be hand-edited or written by AI | knowledge pack and skills are generated from registries and xtask-validated; AI/MCP read-only | "read-only knowledge pack; regenerate and validate after schema/command changes" |
| nyx-space / ANISE / hifitime as implementation or dependency | nyx is AGPL-3.0; ANISE and hifitime are MPL-2.0; all outside the dependency allowlist; clean room also does not read nyx source | "independent implementation; nyx is only a black-box oracle on synthetic cases" |
| Leap seconds will continue / we built a custom leap-second algorithm | CGPM-2026 decided to **stop leap seconds from 2027-05-20** (UTC–UT1 allowed ±3600 s); handled by a versioned table (frozen offset 37 s), no custom algorithm; 27 historical events still parse | "table-driven + frozen; no 23:59:60 afterwards" |
| Chinese docs are enough for formal delivery / machine translation may be published directly | Chinese is the owner working document; public release needs English formal docs (`docs/en/` + human review + CI bilingual checks); machine translation is draft only | "Chinese working document + English formal version" |
| Automatic interop with ArtCraft apps / auto-install | V0.1.0 only registers the Launcher catalog and discovers read-only; cross-app calls require explicit user action with token/consent; no auto-install/run/data transfer | "registration + read-only discovery; explicit user trigger" |
| Formal layer proves all formulas / proves SGP4/HPOP | only **10–15 core identities** are proved; the rest are explicitly `unproved`; mathlib4 is not a numerical library and does not contain SGP4/HPOP algorithms | "10–15 identities proved; the rest unproved" |
| Lean/mathlib4 as a runtime dependency / callable | development-time proof tool only; the binary contains no Lean runtime and does not bundle the toolchain; `lake build` only in the owner release gate | "proof layer not in the binary; owner runs lake build before release" |
| Shared CI runs Lean builds on every PR | GB-scale, minutes-to-hours builds; shared CI does not run them, only checks the formal manifest and FormulaSpec reference consistency | "CI checks the manifest; Lean build precedes release" |
| Affiliation, sponsorship or endorsement by Ansys/AGI | no relationship | "Ansys STK and Systems Tool Kit are their owners' trademarks, used only to describe the comparison target" |

Conversely, what may be claimed (and only as target): the object model and workflows rebuild STK's organization; numerical methods and sources are auditable; open file formats and native cross-platform; command/control-channel/CLI/MCP automation is more unified than Connect/COM. These are design goals, not completed facts.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | minor | Align active owner version/changelog policy and foundation-first current-state boundaries; preserve earlier design records |
| 2026-11-08 | major | Sixth-round scope update: added C19 formal layer (Lean 4 + pinned mathlib4, `stkcraft-formal`, 10–15 core identities, FormulaSpec `lean`/`proofStatus`, `cargo xtask lean` owner-run release gate, not linked/bundled); numerical dimension 33%→35%, readiness 29.87→30.11 (≈30%), V0.1.0 1,260–1,950, full 3,840–5,890; M17 60–100, raw 1,810–2,780, V0.2 ladder includes formal expansion; capability boundaries add proof scope/runtime/CI rows |
| 2026-11-08 | major | Fifth-round scope update: added leap-second policy (CGPM-2026, 2027-05-20 freeze, data-table driven, no custom algorithm), English formal docs (M15), version/font/format and ArtCraft suite registration (M16); Headline becomes readiness ≈30% (29.87), mainstream ≈24% (24.50), essentials ≈40% (40.07), V0.1.0 1,260–1,950, full 3,840–5,890; ten dimensions: numerics 33, UI 23, ecosystem 55; M1 adds leap-second policy 63–87; raw effort 1,720–2,640; ladder V0.2 480–680; capability boundaries add leap-second/English docs/suite rows |
| 2026-11-08 | major | Fourth-round scope update: V0.1.0 adds C15 project format (read-only STK `.sc` import + fidelity report, `.stkcraft` hardening), C16 mathlib, C17 knowledge + object skills; those numbers were superseded by the fifth round (C18 time policy, C19 suite, English docs, version/font/format) |
| 2026-11-08 | major | Third-round scope update: V0.1.0 adds C11 full CCSDS, C12 SPICE kernels, C13 user standards library, C14 DeepSeek; those numbers were superseded by the fourth round; sources add DeepSeek API, craft-pdf, craft-ai-core, redb; capability boundaries add CCSDS certification, standards responsibility and AI untrusted-data limits |
| 2026-11-08 | minor | Review revision: product family changed to STK Pro / STK Premium (Space and Air) / STK Enterprise (Integration a pre-12.3 add-on), added 13.1.0 release date 2026-03-05 and Connect TLS/auth; removed Search/ConOps and Submarine misnomers; `.sc` changed to scenario directory, `.vdf`=Visual Data File and `.vd`=Vector Data File; added "sources and licence boundaries"; files dimension remains 12%; breadth 11% and 540/60 unchanged |
| 2026-11-08 | major | Initial version: V0.1.0 delivery-target parity assessment — Headline (first-round numbers, superseded by the third round on 2026-11-08), measurement methods and oracle split, thirteen-domain and ten-dimension weights, effort calibration and capability boundaries |
