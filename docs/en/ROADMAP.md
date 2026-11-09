# STKCraft roadmap

**Stage: foundation unification** · next: executable gates, common identity/host and mission-state service. Existing runnable code is not evidence of completed product acceptance.

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）


Current corrections and handoff are recorded in [design realignment](design-realignment.md). The scientific-exchange/runtime contracts govern current work; old M0–M17 tables and percentages remain historical targets, with no new completion or effort claim.

## Active execution order

Foundation review fixes and counterexamples are recorded in [design-review.md](design-review.md). Native save preservation, layer enforcement, AI injection and real WASM/skills gates are implemented; common mission-state migration remains next.

Follow the owner-approved [project plan](project-plan.md): P0 governance/gates → P1 identity/host/state → P2 command/display consolidation → P3 spacecraft planning → P4 expansion. Product increments follow the [version policy](versioning-and-changelog.md); every verified internal iteration has a PATCH and [changelog](CHANGELOG.md). The following estimates, milestone tables and percentages retain the 2026-11-08 design baseline pending evidence-based reassessment; they are not current measurements or a release claim.

STKCraft targets **Ansys STK** (Systems Tool Kit): the scenario–orbit–sensor–access–coverage–report analysis loop,
verifiable numerical accuracy, and STK's object model and workflows. It also does what STK does not: open formats,
native cross-platform support (macOS/Windows/Linux/FreeBSD/Web), agent-native automation (MCP, control channel, CLI),
and no cost (MIT OR Apache-2.0).

This page is a one-page summary. The authoritative assessment is in [docs/target-app-parity.md](target-app-parity.md),
the work list in [docs/gaps.md](gaps.md), milestone details in [docs/roadmap.md](docs-roadmap.md); UI, files,
hardware, localization, CCSDS conformance and the local standards library are covered in
[ui-parity](ui-parity.md), [file-format-parity](file-format-parity.md), [hardware-parity](hardware-parity.md),
[localization-parity](localization-parity.md), [ccsds-parity](ccsds-parity.md) and
[ccsds-standards](ccsds-standards.md).

## Headline numbers (V0.1.0 target, target)

> Runnable code exists; the numbers below remain historical **V0.1.0 delivery targets**, not current measurements.
> Replace them with measurements after delivery and record the method in
> [docs/target-app-parity.md](target-app-parity.md#goals-and-measurement-methods).

| Number | Value | Kind |
|---|---|---|
| **Feature breadth** (STK menu/command catalog hit rate) | **≈ 17%** (≈ 90 / 540; STK-equivalent items alone 60/540 ≈11%) | target; catalog first estimated from public docs, black-box STK calibration from M0 |
| **Feature depth** (13 weighted domains, features dimension) | **≈ 24%** (24.25) | target ([domain table](#features)) |
| **Readiness (ready for real work)** | **≈ 30%** (weighted 30.1) | target ([dimension table](#by-dimension)) |
| **Mainstream practitioner** (mission analyst) | **≈ 24%** | target: core workflow ≈ 38.5% × 0.85 interaction × 0.85 numerics × 0.88 file exchange |
| **Essentials user** | **≈ 40%** | target: core features ≈ 55% × 0.90 startup × 0.90 discoverability × 0.90 opening others' files |
| **V0.1.0 remaining** | **1,260–1,950 agent-hours** | target; 70% parallelizable → about 395–610 wall-clock hours |
| **Full parity remaining** | **3,840–5,890 agent-hours** | target; about 65% parallelizable → about 1,200–1,840 wall-clock hours |

"agent-hours" are calibrated to an Opus 5.5-class agent, consistent with the Craft sibling projects
([calibration](target-app-parity.md#remaining-effort-and-calibration)).

Why V0.1.0 is about one third: STK's Astrogator, Coverage, RF/communications and Radar, EOIR, missile and OD together
account for about 32% of weighted features, and V0.1.0 deliberately omits them ([scope](docs-roadmap.md#not-in-v010));
but the full CCSDS family, SPICE kernels, the user standards library and DeepSeek make the verifiable surface of the
core system much larger. The core system first makes "create scenario → create object → propagate → access →
visualize → report → save → automate" a trustworthy loop.

## By dimension

| Dimension | Weight | V0.1.0 target | Kind | Doc |
|---|---:|---:|---|---|
| Features (13 weighted domains) | 40% | 24% | target | [target-app-parity](target-app-parity.md) |
| Numerical fidelity/accuracy (mathlib sources, mathlib4 proofs, leap-second policy) | 12% | 35% | target, not measured | [target-app-parity](target-app-parity.md) |
| UI/UX fidelity (font and typography consistency) | 10% | 23% | target | [ui-parity](ui-parity.md) |
| Files and interoperability (including STK import) | 12% | 40% | target | [file-format-parity](file-format-parity.md) |
| Stability and correctness | 9% | 25% | target | [gaps](gaps.md#stability) |
| Performance | 5% | 25% | target | [hardware-parity](hardware-parity.md) |
| Ecosystem and automation (skills/knowledge/suite) | 5% | 55% | target | [gaps](gaps.md#ecosystem-and-automation) |
| Platform | 3% | 60% | target | [hardware-parity](hardware-parity.md#platform-matrix) |
| Localization | 2% | 3% | target | [localization-parity](localization-parity.md) |
| AI features (knowledge pack + skills) | 2% | 55% | target | [docs/ai.md](../ai.md) |
| **Weighted total** | **100%** | **≈ 30% (30.1)** | target | |

## Features

Work is counted once under the [M0–M17 milestones](#v010-milestones); it is not repeated here, to avoid two
breakdowns being added together by mistake.

| Area | Weight | V0.1.0 target | Doc |
|---|---:|---:|---|
| Scenario, time and units | 6% | 55% | [gaps](gaps.md#features) |
| Central bodies, frames and ephemerides | 7% | 30% | [gaps](gaps.md#features) |
| Satellite modeling and orbit propagation | 14% | 35% | [gaps](gaps.md#features) |
| Ground facilities, targets and sensors | 8% | 30% | [gaps](gaps.md#features) |
| Access and constraints | 12% | 35% | [gaps](gaps.md#features) |
| 3D/2D visualization | 10% | 30% | [gaps](gaps.md#features) |
| Reports, graphs and calculation objects | 7% | 25% | [gaps](gaps.md#features) |
| Coverage | 6% | 0% | [roadmap](docs-roadmap.md#version-ladder) |
| Astrogator maneuvers and target solving | 10% | 0% | [roadmap](docs-roadmap.md#version-ladder) |
| RF/communications and radar | 8% | 0% | [roadmap](docs-roadmap.md#version-ladder) |
| EOIR/sensor products | 4% | 0% | [roadmap](docs-roadmap.md#version-ladder) |
| Missile/ConOps/rendezvous and conjunction | 4% | 0% | [roadmap](docs-roadmap.md#version-ladder) |
| Automation and ecosystem (including AI/standards/skills) | 4% | 65% | [gaps](gaps.md#ecosystem-and-automation) |
| **Features dimension** | **100%** | **≈ 24%** (24.25) | |

## Languages

STK 13.1.0's UI is mainly English (public sources do not give a complete language-pack list; verify after
installation). STKCraft's source language is English; V0.1.0 delivers the English UI and a first Simplified Chinese
(zh-Hans) translation; other languages are not promised.

| Language | Status | UI translated |
|---|---|---:|
| English | source language, full | 100% |
| Simplified Chinese (zh-Hans) | first batch in V0.1.0 | target ≈ 60% core paths |
| Other languages | none | 0% |

Mechanism and per-language details are in [localization-parity.md](localization-parity.md).

## V0.1.0 milestones

Net estimates: about 30% has been deducted for shared-crate reuse (craft-libs, craft-common-actions) and for
parallel/design-phase reduction; the rows add up to **1,260–1,950**. Status has only two values: "designing" and "not
started".

| # | Milestone | Status | Estimate (agent-hours) |
|---|---|---|---:|
| M0 | Skeleton and vertical slice: workspace, xtask, CI, command registry, UI shell, scenario + satellite + SGP4 + 3D/2D + screenshot | designing | 40–60 |
| M1 | Scenario, time (including the CGPM-2026 leap-second policy) and object model: time systems/formats, scenario, object tree, units, undo | not started | 63–87 |
| M2 | Central bodies, frames, ephemerides and EOP: frame chains, IAU 2006/2000A, analytical ephemerides | not started | 75–110 |
| M3 | Propagation: TwoBody/J2/J4/SGP4/numerical HPOP, events, ground tracks, accuracy regression | not started | 80–125 |
| M4 | Facilities, targets and sensors: geometry, fields of view, pointing | not started | 40–65 |
| M5 | Access: constraints, interval solving, report tables, graphs | not started | 55–90 |
| M6 | 3D/2D visualization: Earth, orbits, fields of view, access, camera, picking | not started | 75–110 |
| M7 | Reports and graphs: templates, CSV/TXT, SVG/PNG | not started | 30–47 |
| M8 | **Full CCSDS NDM family + NAIF/SPICE kernels + conformance tests**: full NDM read/write, CDM/RDM/PRM read, time codes; SPK/BPC/PCK/FK/LSK/CK/meta; negative cases | not started | 155–235 |
| M9 | **STK project format and native format**: read-only `.sc` folder import (object tree/time/properties/derivable orbits, unknown-item report, no write-back); `.stkcraft` hardening | not started | 45–70 |
| M10 | Automation, UI shell completion and release: control channel/CLI/MCP, i18n, packaging, signing | not started | 85–135 |
| M11 | **User standards library**: formats/metadata/hashes/full-text index/provenance/licence flags, read-only local-first | not started | 100–155 |
| M12 | **AI/DeepSeek**: provider, RAG, citations, command suggestions (confirmation required), consent, offline degradation | not started | 110–173 |
| M13 | **mathlib**: formula registry (source/assumptions/units/tests/used_by) + implementations, public library | not started | 65–105 |
| M14 | **knowledge + object skills**: system knowledge pack, 12 skills, AI reads the pack first | not started | 70–105 |
| M15 | **English formal documentation**: full translation + human review + CI checking both sets | not started | 82–128 |
| M16 | **Versioning/changelog/fonts/unified format + suite registration**: version rules, release notes, craft-fonts, format checks, launcher catalog | not started | 30–50 |
| M17 | **mathlib4/Lean 4 formal layer**: `stkcraft-formal`, pinned mathlib4, proofs of 10–15 core identities, `cargo xtask lean` release gate, FormulaSpec `lean`/`proofStatus` | not started | 60–100 |
| | **V0.1.0 total** | | **1,260–1,950** |

V0.1.0 is released after passing the [V0.1.0 acceptance gates](docs-roadmap.md#v010-core-system-acceptance-gates)
(**9** end-to-end core workflows on Windows/macOS/Linux). Milestone details, exit criteria and the parallel plan are
in [docs/roadmap.md](docs-roadmap.md#v010-core-system-milestones).

## Upcoming

Ordered by priority; estimates and exit criteria are in [docs/roadmap.md](docs-roadmap.md).

1. **Design review sign-off**: this document set passes review and freezes the V0.1.0 scope and number definitions
   (2–4 h).
2. **M0 skeleton**: workspace + xtask (ci/layers/assets/parity) + CI + UI shell + vertical slice (40–60 h).
3. **Time and frame foundation**: M1/M2, first get TAI/UTC, the CGPM-2026 leap-second policy, frame chains and
   analytical ephemerides right (138–197 h).
4. **Propagation core**: M3, validate SGP4 against the public test set, build the numerical HPOP force model and
   integrators (75–120 h).
5. **Access engine**: M5, constraints and interval solving decide whether users can do real work with it (50–85 h).
6. **3D/2D and reports**: M6/M7, correctness before looks (100–152 h).
7. **Project format and automation**: M9/M10, read-only `.sc` import with a fidelity report, `.stkcraft` hardening,
   headless CLI/MCP workflows (130–205 h).
8. **V0.2.0 coverage, calculation objects, AI and suite integration**: Coverage grids and FOMs, Calculation Objects,
   standards/AI retrieval quality and evaluation, XFDU export packaging evaluation, ArtCraft launcher/extension
   store/cross-app orchestration (≈ 480–680 h).

## Progress log

| Date | Entry |
|---|---|
| 2026-11-08 | M11 complete: standards crate (PDF/text/XML/JSON, SHA-256, retrieval, PDF without a text layer skipped), standards.mount/status/search/get, CLI standards; formats/standards/engine/cli tests green. |
| 2026-11-08 | M10 complete: MCP stdio server (9 tools), command palette/Ctrl+K, zh-Hans/en, About/status bar, unsigned Windows/Linux packaging scripts (dry-run passed). |
| 2026-11-08 | M8 complete: CCSDS NDM KVN (OPM/OMM/OEM/ADM/TDM/CDM/RDM/PRM) + NDM/XML (OPM/OMM/TDM/CDM/AEM/APM/ACM/PRM), SPICE DAF/SPK 2/3/9/13/PCK type2/3/CK/LSK/FK/SCLK/meta, engine kernel.*; added mathlib (18 formulas), standards (read-only index), ai (provider skeleton). |
| 2026-11-08 | M9 complete: `.sc` read-only import (report/fidelity/unknown items), engine scenario.import.sc, UI import panel; M8 already implemented NDM KVN/XML OPM/OMM, SPK/PCK/CK/meta, engine kernel commands; 200+ tests, ci passed. |
| 2026-11-08 | M7 complete: report crate (Orbit/Access/Object, TXT/CSV, SVG/PNG), engine report.generate/report.chart, CLI report subcommands, UI Report panel with preview/export. |
| 2026-11-08 | M6 complete: procedural star field, day/night terminator, camera zoom/pan/presets, enhanced 2D trajectories, PNG export; M7 report crate+engine/CLI reports; M8 OPM/OMM/OEM KVN; stage commit. |
| 2026-11-08 | M5 complete: access crate deterministic sampling+bisection, elevation/range/LOS/cone/rect/tracking, SensorFov/Boresight/elevationMask integration; AccessSettings + schema v6, access.settings/access.compute, access panel and links, control/CLI tests; 170+ tests, xtask ci passed. |
| 2026-11-08 | M4 complete: SensorFov cone/rect + Boresight fixed/tracking, Facility/Target elevationMask/color, schema v5 + v1–v4 migrations, sensor.set/facility.set/target.set/object.info, FOV/tracking rendering and property editing, access crate skeleton (M5); 160+ tests, xtask ci passed. |
| 2026-11-08 | M3 complete: SGP4/SDP4 full, TwoBody/J2/J4, HPOP EGM96 8x8+J3, drag/solar radiation pressure/Sun-Moon third-body, RK4/RKF45, subpoint; schema v4, propagator.set/object.subpoint, UI propagator selection and ground track; 120+ tests, xtask ci passed. |
| 2026-11-08 | M2 complete: Frame/J2000/GCRF/ITRF/TOD/MOD/TEME/NED/ENU, IAU 2006/2000A minimal precession-nutation, EOP parsing, low-order Sun/Moon/planet ephemerides; scenario/engine bodies/display frame/EOP/object.state + schema v3 + v1/v2 migrations; UI selectors, Sun/Moon markers; 100+ tests, xtask ci passed. |
| 2026-11-08 | M1 complete: time TT/GPS/TDB/formats/policy version (fixed the 2027-05-20 freeze constant), object tree Satellite/Facility/Target/Sensor, units and time formats, undo/redo, .stkcraft v2 + v1 migration, UI grouped tree/properties/markers, control channel and CLI M1 tests; 80+ tests, xtask ci passed. |
| 2026-11-08 | M0 complete: `cargo xtask ci` passed (60+ tests, including SGP4 Vallado 00005, 5 control-channel, 8 CLI, 22 scenario/engine); offscreen screenshot 1280×800; branch `m0-vertical-slice` with two commits. |
| 2026-11-08 | M0 start: Rust workspace/xtask/CI, time+math+frames+astro(TLE/two-body), scenario+engine, render+egui shell, automation+CLI, offscreen screenshot; `cargo xtask ci` passed. SGP4/object tree/UI camera/control-channel tests assigned to multiple agents. |
| 2026-11-08 | owner confirmed three points and froze V0.1.0: mathlib4/Lean 4 only as a formal layer (not embedded in the runtime); V0.1.0 proves only 10–15 core identities; mathlib4/Lean upgraded in separate quarterly PRs. Design phase ended; next M0. |
| 2026-11-08 | User instruction: use mathlib4 (Lean 4) as the formal layer for the math library. V0.1.0 adds M17 (`stkcraft-formal`, pinned mathlib4, 10–15 core-identity proofs, proof release gate), expands to **1,260–1,950** (M0–M17, 9 acceptance gates), full **3,840–5,890**; numerical fidelity 33%→35%, readiness ≈30.1%; added [formal-methods](../formal-methods.md), [ADR-0007](../adr/0007-mathlib4-lean.md). |
| 2026-11-08 | User instruction: leap seconds end on 2027-05-20 (CGPM-2026), English formal docs, ArtCraft changelog/fonts/format rules, ArtCraft suite integration. V0.1.0 expands to **1,260–1,950** (M0–M17, 9 acceptance gates), full **3,840–5,890**; parity scores updated to breadth ≈17%, readiness ≈30%, mainstream ≈24%, essentials ≈40%; added [leap-seconds](leap-seconds.md), [versioning-and-changelog](../versioning-and-changelog.md), [documentation](../documentation.md), [typography-and-style](../typography-and-style.md), [suite-integration](../suite-integration.md), [ADR-0006](../adr/0006-leap-second-policy.md). |
| 2026-11-08 | User instruction: read STK project files, own project format, mathlib formula source library, knowledge and one skill per object, AI understands the system first. V0.1.0 expands to **1,260–1,950** (M0–M17, 9 acceptance gates), full **3,840–5,890**; parity scores updated to breadth ≈17% (90/540), readiness ≈29%, mainstream ≈24%, essentials ≈39%; added [mathlib](../mathlib.md), [knowledge-and-skills](../knowledge-and-skills.md), [ADR-0004](../adr/0004-project-formats.md), [ADR-0005](../adr/0005-mathlib-and-skills.md). |
| 2026-11-08 | User instruction: the full CCSDS family and SPICE kernels must be in V0.1.0, and a user standards library plus DeepSeek integration are added. That round expanded V0.1.0 to the then-current definition (6 acceptance gates); that definition was superseded by the fourth round on 2026-11-08 (see above). Added [standards-library](../standards-library.md), [ai](../ai.md), [ADR-0003](../adr/0003-standards-library-and-deepseek.md). |
| 2026-11-08 | Introduced the CCSDS-first specification baseline: indexed the local CCSDS library (496 documents, 244 document numbers) with SHA-256 checksums; added [ccsds-parity](ccsds-parity.md), [ccsds-standards](ccsds-standards.md) and [ADR-0002](../adr/0002-ccsds-first-and-spice-kernels.md); M8/M9 were then adjusted to 55–86 / 75–112; that definition was superseded by the third round on 2026-11-08 (see above). |
| 2026-11-08 | Design baseline established: V0.1.0 core-system scope, ten-dimension/thirteen-domain weights, first milestone set, parity definitions and clean-room rules written into the document set. Parity scores unchanged (current implementation 0, all target). Still unsupported: Coverage, Astrogator, RF/communications and Radar, EOIR, Missile/ConOps, OD, Chains, STK Connect/COM/Python API, SPICE ephemerides, terrain/imagery libraries. |

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-09 | minor | Align active owner version/changelog policy and foundation-first current-state boundaries; preserve earlier design records |
| 2026-11-08 | minor | owner confirmed the formal-layer boundary, V0.1.0 proof scope and quarterly upgrade policy; V0.1.0 scope frozen |
| 2026-11-08 | major | Math library adopts mathlib4/Lean 4 as the formal layer; numbers recomputed (1,260–1,950, 3,840–5,890, numerics 35%, 30.1), M0–M17, 9 acceptance gates |
| 2026-11-08 | major | Added the new leap-second policy, English formal documentation, versioning/changelog/fonts/format, ArtCraft suite registration; numbers recomputed (17/24/30/24/40, 1,260–1,950, 3,840–5,890), M0–M17, 9 acceptance gates |
| 2026-11-08 | major | Added mathlib, knowledge/object skills, read-only STK `.sc` import and native `.stkcraft`; numbers recomputed (17/24/29/24/39, 1,260–1,950, 3,840–5,890), M0–M17, 9 acceptance gates |
| 2026-11-08 | major | Per user instruction, moved the full CCSDS family, SPICE kernels, user standards library and DeepSeek integration into V0.1.0; that round's numbers and milestones were superseded by the fourth round |
| 2026-11-08 | minor | Introduced the CCSDS/NAIF specification baseline (local library index, ccsds-parity, ADR-0002), adjusted M8/M9 and V0.2.0 increments; scores unchanged |
| 2026-11-08 | major | Initial version: stage design, V0.1.0 core-system target and numbers, first milestones, Languages, Upcoming |
