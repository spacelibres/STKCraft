# STKCraft roadmap

> **Filename note:** this is the English mirror of `docs/roadmap.md`. It is stored as `docs-roadmap.md` because `docs/en/ROADMAP.md` (the mirror of the root `ROADMAP.md`) already exists and Windows/macOS default filesystems cannot hold filenames that differ only by case.

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

> **Historical design baseline:** milestone labels and feature-version ladders below are retained from 2026-11-08 and have not been reaccepted. Follow [project-plan.md](project-plan.md) for the approved foundation-first order and [version policy](versioning-and-changelog.md) for actual internal versions. A completed label does not establish product acceptance.

This document is the detailed STKCraft plan: current focus, M0–M17 milestones and 9 acceptance gates for V0.1.0, the V0.2.0–V1.0.0 ladder, the Beta checklist and maintenance rules. See [ROADMAP.md](ROADMAP.md) for the one-page summary, [target-app-parity.md](target-app-parity.md) for parity, [gaps.md](gaps.md) for the work list, [architecture.md](architecture.md) for layering, [leap-seconds.md](leap-seconds.md) for the time policy, [versioning-and-changelog.md](../versioning-and-changelog.md) for versioning, [documentation.md](../documentation.md) for docs, [typography-and-style.md](../typography-and-style.md) for fonts/format, [suite-integration.md](../suite-integration.md) for the suite, [mathlib.md](../mathlib.md) and [formal-methods.md](../formal-methods.md) for math, and [knowledge-and-skills.md](../knowledge-and-skills.md) for the knowledge pack.

Effort is in **agent-hours** (calibrated to an Opus 5.5-class agent), always as ranges; numbers are design-time `target` or `estimated`, not measurements. The project is in the **design-planning phase**: there is no product code, and milestone status only indicates whether documents and scope are ready.


**Active sequence:** [project plan](project-plan.md) and [design realignment](design-realignment.md) take precedence over historical version/milestone schedules below. Approved message families retain their scope; no all-standard completion, current percentage or guaranteed delivery date is inferred. Dual-client acceptance includes real Web/backend workflows.

## Current focus

Design review sign-off → start the M0 skeleton. Two tracks: finalize the documents, then advance M0–M17.

1. **Design review sign-off (in progress, designing).** Deliver the document set: this file, [target-app-parity.md](target-app-parity.md), [gaps.md](gaps.md), [architecture.md](architecture.md), [control-protocol.md](../control-protocol.md), [cli.md](../cli.md), [mcp.md](../mcp.md), [ui-parity.md](ui-parity.md), [file-format-parity.md](file-format-parity.md), [hardware-parity.md](hardware-parity.md), [localization-parity.md](localization-parity.md), [releasing.md](releasing.md), [contributors.md](../contributors.md), [parity-checklist.md](parity-checklist.md), [ccsds-parity.md](ccsds-parity.md), [ccsds-standards.md](ccsds-standards.md), [standards-library.md](../standards-library.md), [ai.md](../ai.md), [mathlib.md](../mathlib.md), [formal-methods.md](../formal-methods.md), [knowledge-and-skills.md](../knowledge-and-skills.md), [leap-seconds.md](leap-seconds.md), [versioning-and-changelog.md](../versioning-and-changelog.md), [documentation.md](../documentation.md), [typography-and-style.md](../typography-and-style.md), [suite-integration.md](../suite-integration.md), [ADR-0001](../adr/0001-clean-room-and-open-standards.md)…[ADR-0007](../adr/0007-mathlib4-lean.md). Sign-off criteria: consistent definitions (feature breadth ≈ 17%, i.e. ≈ 90/540, with STK-equivalent items 60/540 ≈ 11%; readiness ≈ 30%, weighted 30.1; mainstream practitioners ≈ 24%; essentials ≈ 40%; V0.1.0 remaining 1,260–1,950 agent-hours); 9 executable acceptance gates; M0 scope frozen; links resolve; no undefined terms.
2. **Start the M0 skeleton and vertical slice (not started, designing).** New scenario → TLE satellite → SGP4 → 3D orbit line and 2D ground track → control-channel screenshot; M0 freezes the CommandSpec registry and the minimal `.stkcraft` container.

The design phase writes documents only: no code, no builds, no releases, no performance measurements. STK comparison comes from public documents and the black-box plan; from M0 the owner records oracles locally per [hardware-parity.md](hardware-parity.md#measurement-methods).

Current-round scope (2026-11-08): add the **mathlib4 / Lean 4 formal layer**. mathlib4 is Lean 4's formal mathematics library (Apache-2.0), not a numerical library and not a stable runtime callable from Rust; hence two-layer mathematics: runtime numerical implementations remain in pure-Rust `stkcraft-mathlib` (executable, publishable, MIT OR Apache-2.0), while the formal layer `stkcraft-formal` (Lean 4 package, pinned mathlib4 commit) defines and proves 10–15 core identities covering rotation/quaternion composition, coordinate-transformation identities, uniqueness of Kepler-equation roots (0≤e<1), geodetic/ellipsoid identities, interval arithmetic and basic numerical-method properties; **it does not claim to prove the full SGP4/HPOP algorithms**. FormulaSpec gains a `lean` reference (project/module/theorem/mathlibRev) and `proofStatus` (proved / unproved / not-formalizable). Lean builds stay out of shared CI and run as a pre-release owner-run gate, `cargo xtask lean`; the product binary contains no Lean runtime. The previous round's time policy, English formal documentation, versioning/changelog/fonts/format and ArtCraft suite registration remain valid. Acceptance gates expand from 8 to 9 and V0.1.0 effort rises to **1,260–1,950**. The STK fact corrections remain: 13.1.0 released 2026-03-05, product family STK Pro / STK Premium / STK Enterprise, `.sc` is a scenario folder, `.vdf` is Visual Data File while Vector Data File is `.vd`, Connect defaults to 5001.

Priority order: M0 → M1/M2 → M3 → M4/M5 → M6/M7/M8 → M9/M13/M14/M17 → M11/M12 → M15/M16 → M10. M1 (including time policy) and M2 can run in parallel; M3 depends on time/frame interfaces; M4/M5 run in parallel after the orbit-state interface; M6/M7 consume access results; M8 starts after M1/M3 stabilize; M9 depends on M1–M3; M13 (Rust mathlib) can start independently from M0; M17 (formal layer) depends on M13 definitions and FormulaSpec and can run in parallel with M14; M14 depends on M13 and CommandSpec; M11 is independent, M12 depends on M11+M14; M15/M16 depend on content and version information; M10 closes out and rehearses the 9 acceptance gates. At 70% parallelism, 1,260–1,950 agent-hours corresponds to about **395–610 wall-clock hours** (estimated, 5–8 agents plus an integrator).

## V0.1.0 core-system milestones

Scope is C1–C14 plus mathlib, knowledge/skills, STK project import, time policy, English formal documentation, version/font/format, suite registration and the formal layer. Net estimates below already deduct about 30% for shared-crate reuse and parallel/design-phase reduction; status distinguishes implementation records from complete acceptance; existing code/material does not establish all exit criteria.

| Milestone | Scope | Status | Estimate (agent-hours) | Exit criteria |
|---|---|---|---:|---|
| M0 skeleton and vertical slice  | layered workspace crates; xtask ci/layers/wasm/assets/parity/version/mathlib/skills; CommandSpec; shell UI; control-channel/CLI/MCP skeleton; minimal `.stkcraft` read/write; vertical slice: scenario → TLE satellite → SGP4 → 3D orbit line and 2D ground track → screenshot | Implementation/material exists; acceptance pending | 40–60 | `cargo xtask ci` green; four-platform startup < 2 s; vertical slice screenshots; first parity catalog generated |
| M1 scenario, time (including leap-second policy) and object model  | scenario new/open/save; epoch/start/stop/step/units; UTC/TAI/GPS/TT and leap seconds; versioned table + freeze marker (CGPM-2026, 2027-05-20, 37 s); time formats; time control; object tree and undo | Implementation/material exists; acceptance pending | 63–87 | historical leap seconds and 2027-05-19/20 boundary pass; no 23:59:60 after freeze; object tree and property panel usable |
| M2 central bodies, frames and ephemerides  | Earth/Moon/Sun/eight planets; ICRF/J2000, GCRF, ITRF/Fixed, TOD, MOD, TEME, body-fixed, topocentric NED/ENU, body, custom chains; IAU 2006/2000A, EOP, GMST/GAST; coordinate conversion; VSOP87/ELP2000 analytical ephemerides | Implementation/material exists; acceptance pending | 75–110 | comparison against public IERS/IAU test values passes; chains compose and record accuracy |
| M3 propagation  | TwoBody, J2, J4, SGP4/SDP4, numerical HPOP (point mass + J2–J4/8×8 gravity, drag, solar radiation pressure, Sun-Moon third body; RK4/RKF45/DP); ground tracks; SGP4 reference test set and numerical regression | Implementation/material exists; acceptance pending | 80–125 | SGP4 matches Vallado test set; TwoBody/J2 errors within project accuracy definitions; 1,000 satellites × 7 days × 60 s < 10 s |
| M4 facilities, targets and sensors  | Facility (geodetic coordinates, ellipsoid/terrain height), Target, AreaTarget (basic); Sensor (cone/rectangle FOV, fixed/tracking boresight, ground/spaceborne); FOV geometry and coverage outlines; cloning and validation | Implementation/material exists; acceptance pending | 40–65 | facilities/targets/sensors create and save; FOV geometry matches independent calculation |
| M5 access  | adaptive sampling + event refinement; constraints: elevation, azimuth, range, range rate, line of sight, solar elevation, illumination/eclipse, time window; interval objects and report tables; access charts; 2D/3D links | Implementation/material exists; acceptance pending | 55–90 | interval boundaries match 0.1 s brute-force sampling; tolerance stored in scenario; reports/charts export |
| M6 3D/2D visualization  | wgpu Earth, procedural/public-domain textures, star field; orbit lines, ground tracks, code-drawn icons, FOVs, access links, day/night; camera; 2D map; time bar and picking | Implementation/material exists; acceptance pending | 75–110 | 100 orbits ≥ 60 fps, 1,000 orbits ≥ 30 fps (target); picking and camera tests pass |
| M7 reports and charts  | object/orbit/access reports (TXT/CSV); templates and column selection; time-series charts (SVG/PNG); shared UI/CLI/MCP commands; preset reports; provenance, formula source, proof status and time-policy version annotations | Implementation/material exists; acceptance pending | 30–47 | report values match access/propagation results; exports re-import; citations traceable |
| M8 full CCSDS NDM, NAIF/SPICE kernels and conformance tests  | full NDM-family read/write (OPM/OMM/OEM, ADM, TDM, NDM/XML, time codes), CDM/RDM/PRM read-only; conformance suite and negative cases; SPK 2/3/9/13, BPC/text PCK, FK, LSK, CK, meta-kernel reading; kernel manifest, SHA-256 and attribution | Implementation/material exists; acceptance pending | 155–235 | NDM family round trips, time codes correct; kernel load/query correct; corrupt/over-limit input fails cleanly; suite passes |
| M9 STK project format and `.stkcraft` hardening  | read-only `.sc` scenario-folder import: directory sniffing, object tree/time/properties, derivable orbits; fidelity grading and per-item unknown reporting; no write-back, no crash; `.stkcraft` schema migration, atomic writes, hostile-input limits; XFDU recorded as a V0.2 candidate | Implementation/material exists; acceptance pending | 45–70 | `.sc` import produces a per-item fidelity report; `.stkcraft` round trips; corrupt/hostile input fails cleanly; no write-back confirmed |
| M10 automation, UI shell, i18n and release  | control channel (token), CLI, MCP, headless computation; UI shell completion; i18n and first zh-Hans batch; four-platform packaging, Web viewing, signing/notarization; release scripts and docs | Implementation/material exists; acceptance pending | 85–135 | 9 acceptance gates pass; three-platform installers install/uninstall; CI uses shared workflows |
| M11 user standards library  | local read-only library; PDF text extraction (scanned pages with no text layer reported), text/Markdown, XML/XSD, KVN, JSON Schema; SHA-256/metadata/source/licence/version; `redb` + inverted index; library panel; sends nothing by default | Implementation/material exists; acceptance pending | 100–155 | hashes/versions/licence correct; index rebuildable; read-only, never modifies user files; not-redistributable flag enforced; retrieval p95 target met |
| M12 AI/DeepSeek  | `ai` crate; DeepSeek (OpenAI-compatible HTTP, optional streaming); RAG over standards library, scenario summary, formulas, proof status, skills, time policy and suite apps; answers cite document id/version/hash/page and formula id; command suggestions require confirmation, never auto-execute; off by default, explicit consent, key 0600, logs contain no key | Implementation/material exists; acceptance pending | 110–173 | Q&A with citations; clear degradation without key/offline; AI never auto-executes; key/log security tests pass; mock coverage |
| M13 mathlib (`stkcraft-mathlib`)  | pure-Rust public library; FormulaSpec (id, symbolic/LaTeX, source, assumptions/range, units, implementation path, tests, used_by, `lean` reference, `proofStatus`); covers numerical/time/coordinates/orbits/access/sensors/coverage/statistics; `cargo xtask mathlib` validates and generates `docs/mathlib.md`; reports/UI auditable | Implementation/material exists; acceptance pending | 65–105 | every public formula has FormulaSpec, source, test and used_by; mathlib validation passes in CI; no catalog drift |
| M14 knowledge + object skills | `knowledge` pack: command catalog, object schema, mathlib, time policy, skills, suite apps, documentation index; 12 object skills generated/validated from CommandSpec/schema; MCP read-only; offline searchable | Implementation/material exists; acceptance pending | 70–105 | 12 skills match CommandSpec/schema; knowledge pack searchable; AI can cite formulas, proof status, time policy and skills; offline usable |
| M15 English formal documentation | `docs/en/` mirrored formal documents; unified glossary; human review and reviewers; CI checks both sets complete, no missing pages, status lines/revision history in sync; machine translation never published directly | Implementation/material exists; acceptance pending | 82–128 | 100% English coverage and human review; CI documentation checks pass; terminology consistent |
| M16 versioning/changelog/fonts/format + suite registration | single version source and xtask version; release branch/draft/RC; release notes generated from merged PRs + parity delta; a committed CHANGELOG.md for every internal iteration; craft-fonts (`CRAFT_FONTS_DIR`, manifest, OFL, no committed fonts, system fallback); unified format; launcher catalog, desktop entries, file-type registration | Implementation/material exists; acceptance pending | 30–50 | version and release-note rules executable; bilingual CHANGELOG for every verified iteration; font-manifest validation passes; launcher registration and read-only discovery pass |
| M17 mathlib4 / Lean 4 formal layer | `stkcraft-formal` package (Lean 4, pinned mathlib4 commit); 10–15 core identities: rotation/quaternion composition, coordinate transformations, Kepler-root uniqueness (0≤e<1), geodetic/ellipsoid, interval arithmetic, basic numerical-method properties; FormulaSpec `lean`/`proofStatus`; `cargo xtask lean` pre-release owner-run gate; proof manifest and upgrade policy | Implementation/material exists; acceptance pending | 60–100 | `lake build` passes on pinned mathlib4; 10–15 identities proved; core FormulaSpecs have `lean` references or explicit unproved; product binary contains no Lean runtime; release checklist records proof results |
| **Total** | | | **1,260–1,950** | row sum: low 1,260, high 1,950 |

The total is 1,260–1,950 (row sum: low 1,260, high 1,950). It excludes owner manual time: STK black-box/oracle, signing keys, DeepSeek account, English review and first Lean/mathlib4 build are not counted. Overlaps (M8 ephemerides and M2, M12 retrieval and M14, M15 docs and content, M17 definitions and M13) are counted once under their primary home.

### M0 skeleton and vertical slice

M0 cuts one vertical slice: the minimum implementation needed at UI, propagation and file-format layers to prove layering and the command model work. Scope: workspace and layered crates; xtask ci/layers/wasm/assets/parity/version with mathlib/skills placeholders; CommandSpec; shell UI; control-channel/CLI/MCP skeleton; minimal `.stkcraft` container; vertical slice = scenario → TLE satellite → SGP4 → 3D orbit line + 2D ground track → control-channel screenshot. M0 freezes command ids and container schema v1.

### Parallel plan and dependencies

- Wave 1: M0 and M1/M2 interfaces; after M0, M1 and M2 in parallel; M13 starts independently.
- Wave 2: M3 and M4 in parallel; M5 waits for M3/M4; M9 waits for M3.
- Wave 3: M6/M7 in parallel; M8 starts after M1/M3 stabilize; M17 depends on M13 definitions and can run with M14.
- Wave 4: M11 independent, M12 depends on M11+M14; M15/M16 depend on content and version information; M10 closes out and rehearses the 9 gates.

Key risks: M1's leap-second policy must be table-driven and tested to the 2027 boundary; M2 precession-nutation/EOP is the accuracy foundation; M8 full NDM and kernel coverage is the largest scope risk; M9's `.sc` has no public schema and can only be observed black-box; M13 source/test quality determines mathlib credibility; M17 formalization is expensive and covers only core identities, not the full SGP4/HPOP algorithms; M14 loose generation/validation would drift; M11 PDF and hostile input are security risks; M12 privacy and network; M15 English review is a human bottleneck; M16 fonts/suite registration involve external rules; 3D drivers and WASM memory are platform risks.

## V0.1.0 core-system acceptance gates

V0.1.0 only looks at 9 end-to-end workflows passing on Windows, macOS and Linux (FreeBSD and Web are not included); standards must not be relaxed:

| # | Workflow | Pass criterion |
|---|---|---|
| 1 | Scenario → satellite → propagation → display | create scenario, create satellite (elements/TLE), propagate 7 days with TwoBody/J2/SGP4, show orbit and ground track in 3D/2D, time animation correct |
| 2 | Facility/sensor → access → report/chart | create ground facility and sensor, define elevation/line-of-sight constraints, compute access intervals, generate report and chart, show link in 2D/3D |
| 3 | Save → reopen → export | save `.stkcraft`, reopen identically (objects, time, access results, views); export OEM/CSV; values unchanged |
| 4 | Agent/CLI/MCP headless end-to-end | headless CLI and MCP complete workflows 1–3; control channel can screenshot and inspect the scenario; the same command behaves consistently in UI/CLI/MCP/control channel |
| 5 | CCSDS/NAIF interoperability | NDM-family read/write round trips, time codes correct; SPK/PCK/FK/LSK/CK/meta load and query correctly; corrupt/over-limit input fails cleanly |
| 6 | Standards library + DeepSeek | import user standards → index/hash/version correct → assistant answers citing document id and hash; clear degradation without key/offline; AI does not auto-execute commands |
| 7 | Project format + formulas + knowledge/skills | STK `.sc` import gives a per-item fidelity report; `.stkcraft` round trips; every mathlib formula has source/test/use site; every object skill matches CommandSpec, AI can answer with citations |
| 8 | Time policy, bilingual docs, version/fonts/suite | leap-second policy takes effect automatically (tests before/after 2027-05-20, no 23:59:60); English formal docs complete and human-reviewed; release notes generated from merged PRs with parity delta (a committed CHANGELOG.md for every internal iteration); fonts from craft-fonts (no committed fonts), format checks pass; launcher catalog/desktop entries/file types registered |
| 9 | Formal layer | `stkcraft-formal` passes `lake build` on pinned mathlib4; 10–15 core identities proved; every core FormulaSpec has a `lean` reference or explicit `unproved`; product binary contains no Lean runtime; release checklist records proof build results |

Overall pass: 9/9 on three platforms; no panic/crash; SGP4 matches the reference implementation; startup < 2 s; 1,000 satellites × 7 days × 60 s SGP4 < 10 s (8 cores); NDM round trips, kernel queries, standards index, AI degradation, mathlib validation and skills consistency, leap-second boundaries, English docs and suite registration, and formal proofs all pass.

Evidence: each workflow keeps command output, screenshots (with version and commit), CI links and dates; "looks right" is not evidence. Feature breadth remains ≈ 17% (≈ 90/540; STK-equivalent 60/540 ≈ 11%), readiness ≈ 30% (30.1), mainstream practitioners ≈ 24%, essentials ≈ 40%. Release notes must state these numbers and gaps.

Execution: the owner or integrator runs and records in order on a clean VM; failure blocks release. Cross-platform differences are recorded separately; "pass" means same version, commit, scenario corpus, standards sample, mathlib version, proof manifest and documentation version.

## Not in V0.1.0

The following are outside V0.1.0, not implemented, not in acceptance gates and not counted in 1,260–1,950; they are scheduled by the version ladder.

| Capability | Planned version | Notes |
|---|---|---|
| Astrogator (maneuver sequences, target solving, optimization) | V0.3.0 | Astrogator-lite delivers a minimum usable set first |
| Coverage (grid coverage, FOM) | V0.2.0 | same version as Calculation Objects (Analysis Workbench); includes formal expansion |
| XFDU export/archive packaging | V0.2.0 evaluation | CCSDS 661.0-B-1 is data-unit packaging, not an engineering model; does not replace `.stkcraft` |
| ArtCraft suite cross-app calls (Launch args, interop, shared extension store) | V0.2.0 | V0.1.0 only does read-only catalog/desktop-entry/file-type registration |
| RF/communications and Radar | V0.4.0 | includes link geometry and interference |
| EOIR, Missile, AdvCAT, OD | V0.5.0 | CDM full read/write in the same version |
| CDM/RDM/PRM write and deepening | V0.5.0 / V0.6.0 | V0.1.0 read-only; CDM in V0.5, RDM/PRM in V0.6 |
| STK `.sc` full import/export and write-back | V0.6.0 | V0.1.0 read-only, fidelity grades, no write-back; deepening only in V0.6 |
| STK Connect, PySTK compatibility, Engine/COM | V0.6.0 | public command subset only; PySTK compatibility evaluated separately |
| Chains, Scheduler, Data Federate | after V0.5.0 | depend on access and resource models |
| Plugin SDK, Python API | evaluate before V1.0.0 | clean-room and licence boundaries first |
| DSK and high-precision ephemeris products | evaluate before V1.0.0 | SPK/BPC/PCK/FK/LSK/CK in V0.1.0 |
| Terrain/imagery library, 3D model import | evaluate before V1.0.0 | asset licensing and size constraints |
| Formal documentation in other languages and full localization | per version from V0.3.0 | V0.1.0 only Chinese/English docs and first zh-Hans UI batch |
| Embedding a Lean runtime / Lean as a product dependency | not adopted | Lean/mathlib4 is a development-time proof tool only; not packaged, not linked |
| Formal proof of the full SGP4/HPOP algorithms | not promised | V0.1.0 proves only 10–15 core identities; the rest marked unproved |
| Other model providers (beyond DeepSeek) | evaluate after V0.2.0 | V0.1.0 delivers DeepSeek only |

## Measurement methods

V0.1.0 "met" claims must be measurable, not based on impressions:

| Method | Purpose | Current state |
|---|---|---|
| `cargo xtask parity` | compare the STK menu/command catalog and generate hit statistics in [parity-checklist.md](parity-checklist.md) (breadth ≈ 17%; STK-equivalent 60/540 ≈ 11% listed separately) | **does not exist before M0** |
| Numerical regression | SGP4 (Vallado), coordinates (IERS/IAU), TwoBody/J2 vs analytical solutions, access intervals vs brute-force sampling; runs with `cargo xtask ci` | built from M0; no code now |
| Leap-second boundary tests | historical leap seconds, 2027-05-19/20, no 23:59:60 after freeze; UTC/TAI/GPS/TT; CCSDS time codes/ADM/TDM/NAIF LSK consistency | built from M1; does not exist now |
| mathlib regression | public test vectors/independent derivation per FormulaSpec; `cargo xtask mathlib` validates source/test/used_by | does not exist before M13 |
| Formal proof checks | `cargo xtask lean` (owner-run, not in shared CI) runs `lake build` on pinned mathlib4; verify 10–15 proved, FormulaSpec `lean`/`proofStatus` against the proof manifest; CI checks reference/manifest consistency only | does not exist before M17 |
| CCSDS conformance suite | OPM/OMM/OEM, ADM, TDM, NDM/XML, time codes and CDM/RDM/PRM read-only: synthetic samples + equivalent rewrites of official examples | built from M0 with CI; does not exist now |
| Kernel-reading regression | SPK 2/3/9/13, BPC/text PCK, FK/LSK/CK/meta: load, interpolation, boundaries, invalid input; record SHA-256 | built from M0; does not exist now |
| STK import fidelity | `.sc` import: object tree/time/properties/orbit coverage and unknown-item reports; fidelity grades and no-write-back checks | does not exist before M9 |
| skills validation | `cargo xtask skills` generates from CommandSpec/schema and compares; 12 skills with no drift; MCP read-only | does not exist before M14 |
| Standards index benchmarks | 1,000-page PDF index time, index size, retrieval p95, index rebuild and corrupt input | does not exist before M11 |
| AI evaluation | mock-provider RAG citation accuracy, no-key/offline degradation, command suggestions requiring confirmation, key/log security; real requests only in the owner environment | does not exist before M12; model and endpoint unverified |
| English documentation checks | docs/en and Chinese one-to-one, status lines/revision history synced, terminology consistent; CI checks missing pages and dead links (`cargo xtask docs`) | does not exist before M15 |
| Changelog generation checks | release notes generated from merged PRs + `docs/progress.d/` fragments with parity delta; a committed CHANGELOG.md for every internal iteration; template fields complete | does not exist before M16 |
| Font and format checks | craft-fonts manifest family/style/scripts/licence/SHA-256; no-font system fallback; status line/table/naming checks | does not exist before M16 |
| Launcher startup benchmarks | launcher catalog load, Detect, Launch{app,args}, file-type registration and read-only discovery | does not exist before M16 |
| Headless benchmarks | satellites/s propagation, access pairs/s, frame rate, loading and memory; JSON records commit/hardware/scenario | **does not exist before M0** |
| Screenshot comparison | `ui.screenshot` / `ui.render` PNGs compared manually with owner-local STK 13.1.0 screenshots of the same scenario; STK screenshots stored only under `plan/stk/screenshots/` | depends on the M0 screenshot command |
| STK owner-run oracle | owner runs the same scenario in STK 13.1.0 (Connect automation) locally and records numerical/time/memory differences; not in CI | owner installation and licence pending |

Honest statement: **these commands and harnesses do not exist before M0** — no runnable program, no `cargo xtask parity`/`mathlib`/`skills`/`docs`/`lean`, no benchmark harness, and no executable numerical regression, leap-second boundary, CCSDS conformance, kernel regression, STK import fidelity, standards index, AI evaluation, English docs/changelog/fonts/launcher checks or Lean proofs; equivalent to the Craft siblings' "No cargo xtask parity or bench yet". Only after M0 can they run; before that all numbers (17%, 30.1%, 1,260–1,950, etc.) are `target`. Results go into the status columns of [target-app-parity.md](target-app-parity.md) and [hardware-parity.md](hardware-parity.md); raw JSON and proof records are archived in the corpus or the `formal/` manifest.

## Version ladder

After V0.1.0, versions are split by theme; each delivers independently and keeps file-format migration. Estimates are **increments after V0.1.0**: low 480+340+290+520+410+540 = **2,580**, high 680+480+430+760+640+950 = **3,940**; adding V0.1.0's 1,260–1,950 gives low **3,840**, high **5,890**. Version numbers follow [releasing.md](releasing.md) and [versioning-and-changelog.md](../versioning-and-changelog.md).

| Version | Theme | Scope | Estimate (agent-hours) | Dependencies and risks |
|---|---|---|---|---:|
| V0.2.0 | Coverage, Calculation Objects, AI/skills deepening, ArtCraft suite integration and formal expansion | coverage grids/intervals/FOM; Analysis Workbench calculation objects; AI RAG quality and skills expansion; XFDU export evaluation; launcher Launch{app,args}, cross-app MCP/control-channel interop, shared craft-extensions store (token/consent, user-explicit launch only); formal layer expands more identities | 480–680 | depends on M5/M7 and M11–M17; suite protocols and formal cost are major risks |
| V0.3.0 | Astrogator-lite | maneuver sequences (impulsive/finite thrust), target solving, segmented propagation and state machines, a minimal scripting calculation object set | 340–480 | depends on M3; solver convergence and maneuver-constraint modeling |
| V0.4.0 | RF/Radar | transmitters/receivers/antennas, link budget, link geometry and interference, radar equation and detection probability, 2D/3D display | 290–430 | depends on M4/M5; lacks a standard link-parameter corpus |
| V0.5.0 | EOIR/Missile/OD/CDM | EOIR products and imagery; simplified missile trajectories; batch/sequential OD; AdvCAT rendezvous and conjunction; full CDM read/write | 520–760 | depends on M3/M5; OD and covariance need numerical baselines |
| V0.6.0 | STK interoperability deepening, Connect, PySTK and RDM/PRM | `.sc` import deepening/export evaluation; Connect command subset; PySTK compatibility evaluation; RDM/PRM read/write | 410–640 | depends on M8/M9; Connect semantics and version differences |
| V1.0.0 | full parity completion | complete all 13 domains, plugin SDK, terrain/imagery library, all languages and formal docs, stability and performance targets, long-term compatibility promise, DSK and high-precision ephemerides | 540–950 | depends on the previous six versions; largest uncertainty in OD, conjunction and the plugin ecosystem |
| **Total (after V0.1.0)** | | | **2,580–3,940** | with V0.1.0 1,260–1,950, full total 3,840–5,890 |

Honest definition of "full parity": all 13 domains have usable implementations, the public STK feature catalog's main items have a hit rate ≥ 70%, core workflows and the 9 acceptance gates keep passing; no promise of 100% item-by-item copying, third-party plugins, industry-specific modules or all data sources.

Exit for each version: update the hit count in [parity-checklist.md](parity-checklist.md); record measurement or target in [target-app-parity.md](target-app-parity.md); update this file's Revision history; update the [ROADMAP.md](ROADMAP.md) progress log through `docs/progress.d/` fragments; keep English formal docs in sync with Chinese. File-format migration completes before the next MINOR; mathlib formulas, proof manifest, skills, time policy and suite versions are recorded with the MINOR.

## Beta checklist

Beta follows the Craft series: readiness ≈ 75%, mainstream workflows usable, opening/saving others' files reliable, with remaining problems limited to known defects and edge features. On the new ladder, Beta targets **V0.6.0** (tentative). Rationale: V0.1.0 readiness is only ≈ 30%; V0.2 adds coverage/calculation objects and suite integration, V0.3 adds Astrogator, V0.4 RF/Radar, V0.5 EOIR/Missile/OD/CDM; only V0.6 completes STK interoperability deepening, Connect, PySTK and RDM/PRM. V0.4/V0.5 still lack interoperability and cannot meet "opening/saving others' files reliably".

| Item | Status | Estimate (agent-hours) | Related |
|---|---|---:|---|
| Numerical baselines: SGP4, HPOP, coordinates, access aligned with the STK oracle | not started | 40–70 | hardware-parity, target-app-parity |
| Full CCSDS and kernels: read/write/query regression, negative cases, version migration | not started | 40–65 | ccsds-parity, gaps |
| `.sc` import fidelity: common objects, unknown-item reports, corrupt input, no write-back | not started | 30–50 | file-format-parity, ADR-0004 |
| mathlib and skills: source/test/used_by, 12 skills without drift | not started | 20–35 | mathlib, knowledge-and-skills |
| Formal layer: pinned mathlib4 build, 10–15 identities, FormulaSpec proof fields consistent | not started | 15–25 | formal-methods, ADR-0007 |
| Time policy: leap-second boundaries, CCSDS/NAIF time tags, no 23:59:60 | not started | 15–25 | leap-seconds, ADR-0006 |
| English formal docs: full mirror, terminology consistent, human review, CI complete | not started | 30–50 | documentation |
| Fonts/format/version: craft-fonts manifest, no-font fallback, release-note rules | not started | 15–25 | typography-and-style, versioning-and-changelog |
| Suite registration: launcher catalog, desktop entries, file types, read-only discovery | not started | 15–25 | suite-integration |
| Access engine: multi-constraint combinations, event-refinement convergence, performance | not started | 40–70 | gaps, hardware-parity |
| 3D rendering: 1,000 orbits at 60 fps, picking, headless rendering | not started | 30–50 | hardware-parity |
| Standards library and AI: index rebuild, corrupt PDFs, no-key/offline degradation, key security | not started | 25–40 | standards-library, ai, releasing |
| File robustness: corrupt ZIP/oversized files/malicious-input fuzz and regression | not started | 25–40 | file-format-parity |
| Four-platform installers and Web viewing; FreeBSD pkg; upgrade/uninstall | not started | 25–45 | releasing |
| Localization: zh-Hans covers core UI paths, missing keys fall back to English | not started | 20–35 | localization-parity |
| Stability: no panic, CI fuzz, long soak | not started | 25–40 | gaps |
| Performance benchmarks: each target met or gap recorded | not started | 30–50 | hardware-parity |
| Reports/charts: custom reports and chart export stable and reproducible | not started | 20–35 | gaps |
| **Total** | | **500–835** | about 70% parallelizable, about 150–240 wall-clock hours |

Entering Beta also requires a commitment list: V1.0.0 scope, file-format compatibility policy, supported platforms, security response time, standards-library/AI data-handling statement, mathlib public-library version, time-policy version, English documentation maintenance and formal-proof maintenance policy; written into [README.md](README.md) and [SECURITY.md](SECURITY.md). The Beta checklist is not a release gate; it is part of the V0.6.0 release gate.

## Relationship with ROADMAP.md

- [ROADMAP.md](ROADMAP.md) is the one-page summary: status line, one-sentence goal, headline numbers (≈17%, ≈30%, ≈24%, ≈40%, 1,260–1,950, 3,840–5,890), ten-dimension and thirteen-domain tables, one-line V0.1.0 milestone list, Upcoming, progress log and Revision history.
- This document is the detail: milestone scope and exit criteria, 9 acceptance gates, version ladder, Beta checklist, parallel plan and dependencies. On conflict, numbers follow [target-app-parity.md](target-app-parity.md) and scope follows the V0.1.0 core-system and added-capability definitions.
- ROADMAP's `## Progress log` is updated only by joining `docs/progress.d/` fragments (RFC-0017); this document's `## Revision history` is appended only when scope/status/estimates change.
- Effort: ROADMAP and this document both use net estimates, row-summing to 1,260–1,950; raw subsystem estimates are in [target-app-parity.md](target-app-parity.md#remaining-effort-and-calibration).
- Maintenance: planner maintains this file; status is batch-updated by the integrator. Review quarterly or after each MINOR: if the deviation exceeds 30%, change the estimate and record why.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-09 | minor | Align active owner version/changelog policy and foundation-first current-state boundaries; preserve earlier design records |
| 2026-11-08 | minor | Sixth design update: added M17 mathlib4/Lean 4 formal layer (60–100); M0–M17 total 1,260–1,950; acceptance gates expanded to 9 (gate 9 formal layer); after V0.1.0 2,580–3,940, full 3,840–5,890; measurement methods add formal-proof checks; README/document list add formal-methods.md and ADR-0007 |
| 2026-11-08 | minor | Fifth design update: added time policy, English formal docs, versioning/changelog/fonts/format, ArtCraft suite registration; M0–M17 (1,260–1,950); 9 acceptance gates; V0.2 480–680; ladder 2,580–3,940 |
| 2026-11-08 | minor | Fourth design update: added mathlib, knowledge/skills, read-only STK `.sc` import; M0–M14 (1,080–1,660); 7 acceptance gates; V0.2 420–580 |
| 2026-11-08 | minor | Third design update: added C11–C14 (full CCSDS, SPICE kernels, standards library, DeepSeek); M0–M11 (900–1,380); 6 acceptance gates |
| 2026-11-08 | major | Review revision: STK baseline changed to 13.1.0 (2026 R1); V0.2 changed to Coverage and Calculation Objects; added measurement-method section |
| 2026-11-08 | major | Initial version: design-stage status, M0–M9, V0.1.0 acceptance gates, version ladder, Beta checklist |
