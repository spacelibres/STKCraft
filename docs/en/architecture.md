> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft architecture (Architecture)

This document retains the V0.1.0 architectural design contract. Runnable implementations now exist; it is not a claim that all design targets are delivered. The [project plan](project-plan.md) records inspected implementation boundaries, existing deviations and migration order. Sizes, performance and accuracy below remain historical estimated/target values until measured. ADR 0008 describes the implemented unified rendering path.

This document pairs with the interface documents: control channel in [control-protocol.md](../control-protocol.md),
command line in [cli.md](../cli.md), MCP in [mcp.md](../mcp.md), file formats in
[file-format-parity.md](file-format-parity.md), user standards library in
[standards-library.md](../standards-library.md), AI assistant in [ai.md](../ai.md).

V0.1.0 adds **C11 full CCSDS compliance, C12 NAIF/SPICE kernels, C13 user standards library, C14 DeepSeek
integration, C15 math formula library mathlib, C16 knowledge pack and object skills, C17 read-only STK project
import, C18 time policy (leap-second freeze/table-driven), C19 ArtCraft suite registration and integration** on top
of C1–C10; it also delivers English formal documentation, versioning/changelog/font rules and the **M17 Lean
4/mathlib4 formal layer** (a development-time proof tool that does not enter the product runtime). Accordingly,
V0.1.0 remaining work is **1,260–1,950 agent-hours**, full parity remaining **3,840–5,890**, feature breadth ≈17%
(≈90/540; STK-equivalent items about 60/540 ≈11%), and readiness ≈30% (30.1).

External data exchange follows **CCSDS-first**: the NDM family (ODM 502.0-B-3, ADM 504.0-B-2, TDM 503.0-B-2,
NDM/XML 505.0-B-3, CDM 508.0-B-1, RDM 508.1-B-1, PRM 509.0-B-1, time codes 301.0-B-4) is read/written through
`formats::ccsds`; NAIF/SPICE kernels are read by the in-house `ephem::kernel`. Rationale, licensing and
alternatives are in [ADR 0002](../adr/0002-ccsds-first-and-spice-kernels.md); the standards-library index and
adoption matrix are in [ccsds-standards.md](ccsds-standards.md) and [ccsds-parity.md](ccsds-parity.md).

The complete corpus research map is in the [CCSDS guide](ccsds-library-guide.md) and [family catalog](ccsds-document-catalog.md): 496 PDFs map to 245 actual numbers and 255 number-color series. Scope review does not certify current editions or implementation conformance. Scientific messages, mission services, link protocols, metadata and preservation remain distinct layers; the research catalog does not expand approved delivery scope.


**Current correction baseline:** [design realignment](design-realignment.md) records conflicts A01–A12. The approved scientific-exchange and runtime contracts govern active work. Version labels and estimated tables below are historical targets, not current implementation/conformance claims.


**Integration update, 2026-11-10 (code 331dcba):** The merged code uses integer-nanosecond `Epoch`/`TimeSpan` and native schema 11, rejecting older schemas. Some numerical paths still use `TaiSeconds(f64)`; full time unification is pending. Older schema 8/9 and floating-only observations below describe earlier snapshots and do not override the [current time plan](time-system-plan.md). No source code is changed by this integration.

## Both frontends and a shared compute backend

On 2026-11-09 the owner confirmed that Web and standalone clients must use the same compute-backend contract. Heavy computation leaves the frontend interaction thread; clients display and play back simulation results. The complete deployment, interface, NAIF, task and acceptance contract is in [Application runtime](runtime-and-data-services.md). This is the architectural direction, not evidence of an implemented remote service or complete browser application. The English additions remain a draft pending human review.

- **Shared local/remote science.** Standalone defaults to an offline-capable local backend; Web defaults to an explicitly configured Rust backend. Both may use supported remote deployments; offline Web Workers require separate bounded acceptance.
- **Separate computation, data and distribution.** Engine and domain crates compute; NAIF services acquire/verify bytes; distribution stores immutable originals/blocks. Remote compute uses the same core instead of delegating scientific choices to downloaders.
- **Frontends consume states.** Cameras, picking, GPU rendering and display interpolation stay local; propagation, access, attitude and scientific reports run in backends. Display values are not scientific inputs.
- **Consistent state.** Tasks pin scenario revision, request, data snapshot, epoch/frame/origin and model versions. Stale results cannot overwrite newer scenarios; solving starts after preparation without implicit HTTP inside loops.
- **Common interfaces and lifetimes.** LocalClient and HTTPS/WSS RemoteClient share command/task/artifact semantics; control/MCP are adapters. One-shot CLI waits for local completion. Remote detach, resumption and persistence require explicit implementation/capability advertisement.

Historical targets remain below. Earlier optional-NAIF, default-analytical or no-Web-kernels assumptions are superseded by this section, the updated NAIF/WASM sections and runtime contract. Current implementation deviations still require evidence-based migration.

## Design principles

**Owner-confirmed exchange constraint, 2026-11-09:** scientific exchange for every model uses applicable CCSDS Blue Book definitions, formats and official schemas, without parallel scientific standards or a default Protobuf/DYN intermediary. Preserve native NAIF originals; computation/display implement standard meanings. See [scientific exchange](scientific-data-exchange.md) for unmapped models, service/implementation boundaries and conformance evidence. This constraint does not establish implemented full-family support.

1. **Clean room.** Implement only from public specifications, public test vectors and black-box observation of STK;
   never read, disassemble or copy STK code, assets, strings or help text. Rules in
   [ADR 0001](../adr/0001-clean-room-and-open-standards.md).
2. **Layering and a replaceable UI.** Computation and document models do not depend on any GUI library; `ui-egui`
   is the topmost swappable shell. Headless mode is not a degraded mode; it is the same engine path.
3. **Everything is a command.** Every user-visible action registers as a `CommandSpec`; menus, shortcuts, the
   command line, CLI, control channel and MCP all use the same command table with consistent behaviour.
4. **Explicit scientific context.** Computation views use TAI with a named epoch, ICRF km/km/s and radians. Parsing, scale/frame/unit conversion and output are scientific boundaries too. Preserve source frame/origin, units, representations and associations; cached computation views do not replace originals.
5. **Never crash.** Production code forbids `unwrap`, `expect`, `panic!` and `unsafe`; input is treated as hostile;
   the engine boundary falls back to `catch_unwind`. This rule outranks feature work.
6. **Public specifications first (CCSDS-first).** External orbit/attitude/tracking data uses the CCSDS NDM family as
   the specification baseline; ephemerides/time/coordinates trace to IERS, IAU, WGS84 and NAIF public documents;
   implementation and tests use only specification semantics and self-written vectors, never copied standard text.
7. **Self-describing, migratable files.** The native format carries an integer `schemaVersion` and an explicit
   migration chain; unreadable files fail cleanly, without guessing or losing data.
8. **Agent-native.** Headless computation, structured output, deterministic algorithms and explicit resource limits
   are designed in from the first line as "driven by programs".
9. **AI is an optional assistant.** AI only retrieves, explains and suggests; it is off by default, sends nothing by
   default, and never executes commands or modifies scenarios automatically. With AI off, the standards library,
   CCSDS, kernels and all numerical computation still work.

## Layers and crates

V0.1.0 crate names and layers are fixed; dependency direction is the target contract; the current layers checker validates all 21 registered workspace packages and their declared dependency kinds/targets (review D01/D02). Total size is about
**150–237 kLOC (estimated, excluding the formal layer)**.

| Layer | Crate | Responsibility | V0.1.0 estimated size (kLOC, estimated) |
|---|---|---|---:|
| L0 | `time` | TAI/UTC/GPS/TT/TDB time systems, versioned leap-second policy table (CGPM-2026: frozen after 2027-05-20, offset 37 s), epochs, durations and time intervals, time formats (ISO 8601, UTCG, JD, MJD, scenario seconds); calendar arithmetic via `chrono` | 4–6 |
| L0 | `math` | vectors/matrices/quaternions, units and angles, interpolation (including Chebyshev and cubic Hermite), numerical integration (RK4/RKF45/DP8), root finding (Brent/bisection), interval arithmetic, complex numbers and special functions | 5–8 |
| L0 | `frames` | reference frames and conversion chains (ICRF/GCRF/ITRF/TOD/MOD/TEME/body-fixed/topocentric NED/ENU/body), IAU 2006/2000A precession-nutation, polar motion, GMST/GAST, WGS84 geodetic coordinates and ellipsoid geometry | 7–11 |
| L0 | `ephem` | body constants (WGS84, EGM2008 subset, GM), analytical ephemerides (VSOP87/ELP2000 class), EOP table reading and interpolation, body-fixed attitude (IAU WGCCRE); `kernel` submodule: in-house NAIF kernel reading (SPK 2/3/9/13, BPC/text PCK, FK/LSK/CK/meta-kernel; no DSK, evaluated before V1.0), kernels are read-only data sources that output internal ICRF state | 13–18 |
| L0 | `astro` | orbit states and elements, TwoBody/J2/J4, SGP4/SDP4, numerical propagation and force models, event detection (ascending/descending nodes, perigee/apogee, eclipse, access events), orbit geometry and ground tracks | 12–18 |
| L0/L1 | `mathlib` (published as `stkcraft-mathlib`) | public formula library: FormulaSpec registry (id, symbolic/LaTeX, source, assumptions, units, used_by, tests, limits, `lean` reference and `proofStatus`), per-domain reference implementations (numerical methods/time/coordinates/orbits/access geometry/sensors/coverage FOM/statistics), `xtask mathlib` source and test gate; pure Rust, promotable to craft-libs | 12–18 |
| L1 | `scenario` | document model: Scenario, object tree, object types and property schemas, unit systems, time ranges, validation, serialization and migration hooks | 7–10 |
| L1 | `access` | constraint evaluation, adaptive sampling and event refinement, interval solver, access objects, access report data | 5–8 |
| L2 | `render` | wgpu 3D scene graph (Earth, orbits, ground tracks, sensors, access links, star field, lighting), 2D maps, camera, picking, headless rendering; may use wgpu, must not use egui | 10–15 |
| L2 | `report` | report templates and tables, CSV/TXT output, chart series and SVG/PNG generation | 4–6 |
| L2 | `knowledge` | system knowledge pack: command catalog (CommandSpec), object schemas, mathlib registry, skills registry, time policy and suite apps catalog, documentation index; generates versioned JSON and a searchable index; single source of truth shared by human search and AI; generated at build time, read-only at runtime | 6–9 |
| L3 | `formats` | `.stkcraft` container (native, schema migration, atomic writes), TLE/OEM/SP3/CSV read/write, read-only `.sc` scenario-folder import (fidelity grades A–D, unknown-item report, no write-back), XFDU export evaluation; `ccsds` submodule: full NDM family (ODM/ADM/TDM/CDM/RDM/PRM/NDM-XML/time codes) schema-driven read/write with error locations | 12–17 |
| L3 | `standards` | user standards library: PDF/text/XML/KVN/JSON Schema import, SHA-256, metadata, text extraction, inverted index (redb), source/licence/version provenance, retrieval interface; read-only, local-first, sends nothing by default | 8–12 |
| L3 | `ai-api` | Provider/configuration/consent/RAG contracts without HTTP implementations; engine-facing injection port | — |
| L3 | `engine` | Session, command registry, command language, time controller, undo/redo, selection, validation, background jobs, headless execution | 12–18 |
| L4 | `automation` | control-channel server, MCP server, CLI bridge, script execution; depends only on `engine` and below, not on `ui-egui` | 5–8 |
| L4 | `ai` | AI assistant: provider abstraction (`craft-ai-core` contract), DeepSeek client, RAG retrieval (standards + scenario summary), citation assembly, command suggestions, consent and jobs; off by default, never auto-executes, does not depend on `ui-egui` | 7–11 |
| L4 | `suite` | ArtCraft suite integration: launcher catalog registration, desktop entries/file types, install detection, read-only cross-app discovery, `Launch{app,args}` and shared-store adaptation; only user-explicit launches, no auto-install, no auto-run | 4–6 |
| L5 | `ui-egui` | egui shell: Object Browser, property panel, 3D/2D windows, time bar, access/report/chart panels, menus and shortcuts, theme, i18n | 15–22 |
| app | `stkcraft` | desktop application (eframe/wgpu), assembling engine + render + ui-egui; ArtCraft suite registration (launcher catalog, desktop entries, file types, `Launch{app,args}`) | 2–4 |
| app | `stkcraft-cli` | `run/info/new/export/report/convert/mcp/version` | 2–3 |
| app | `stkcraft-web` | Rust/WASM frontend using the shared compute client; offline Workers are a separately accepted capability subset, without a raw TCP server | 1–2 |
| tool | `xtask` | `ci`, `layers`, `parity`, `assets`, `version`, `stats`, `i18n-report`, `lean` (owner-run release gate) | 2–3 |
| tool | `formal/` (`stkcraft-formal`) | Lean 4 + pinned mathlib4 formal package: definitions and proofs of 10–15 core identities; `cargo xtask lean` is owner-run before release; not linked, not in the product binary, not counted in kLOC | — |
| **Total** | | | **≈ 150–237** |

**Dependency direction.** Lower layers never depend on higher layers; same-layer dependencies must remain acyclic. L0 follows math/time→frames→ephem→astro, with mathlib's sourced formulas kept independent from scenario/UI. L2 knowledge consumes descriptions supplied by callers, never imports L3 engine to discover commands. L3 ai-api owns provider/configuration/consent/RAG contracts; L3 engine depends on that contract, and L4 ai implements HTTP. Application composition roots register provider factories explicitly. All normal/dev/build/target and renamed declarations are checked through Cargo metadata; unknown workspace packages fail. GUI dependencies below L5 are prohibited, and render alone may use wgpu below L5. Cargo rejects cycles. See [design review](design-review.md) for inspected boundaries and [project plan](project-plan.md) for pending state-service migration.

## Dependencies and licences

Dependency choices first pass the Craft licence allowlist, then are checked for necessity; a new dependency must state
its purpose, licence and alternatives in the change description. Planned V0.1.0 dependencies (licences per SPDX;
the build manifest audit is final):

| Dependency | Purpose | Licence | Status |
|---|---|---|---|
| `chrono` | calendar and time formatting (internal time remains TAI seconds) | MIT OR Apache-2.0 | allowed |
| `nalgebra` | vectors/matrices/quaternions | Apache-2.0 | allowed |
| `serde` / `serde_json` | project-file and protocol serialization | MIT OR Apache-2.0 | allowed |
| `wgpu` | 3D/2D and headless rendering | MIT OR Apache-2.0 | allowed |
| `egui` / `eframe` (Craft fork) | UI shell | MIT OR Apache-2.0 | allowed |
| `quick-xml`-class XML parser | NDM/XML 505.0-B-3 reading | MIT | candidate, needs audit |
| `craft-pdf` (shared) | standards-library PDF text extraction (error on scanned pages without a text layer; no OCR) | MIT OR Apache-2.0 | allowed (new) |
| `craft-ai-core` (shared) | AI provider/job/consent contract | MIT OR Apache-2.0 | allowed (new) |
| `redb` | embedded storage for standards metadata and index | MIT OR Apache-2.0 | allowed (new) |
| `ureq` or `reqwest` + rustls | HTTPS client: AI provider and kernel download | MIT OR Apache-2.0 | choose one, needs audit |
| `sha2` | SHA-256 for standards/kernels/downloads | MIT OR Apache-2.0 | allowed (new) |
| `flate2` | compressed-data decompression (PDF and container) | MIT OR Apache-2.0 | allowed (existing) |
| `criterion` etc. | development-only benchmarks/tests | MIT OR Apache-2.0 | allowed (dev-dependency) |

**Not dependencies, not linked:**

| Component | Licence/nature | Treatment |
|---|---|---|
| CSPICE / NASA SPICE Toolkit | NAIF rules: free for commercial use, but redistribution of an unmodified toolkit needs NAIF written permission; not OSI open source; C library | not linked, not bundled; owner-run black-box oracle and public documentation source only |
| ANISE | MPL-2.0 | not a dependency; only a reference for kernel formats and behaviour |
| hifitime | MPL-2.0 | not a dependency; only reference for time semantics, calendar still goes through `chrono` |
| nyx-space | AGPL-3.0 (premium commercial licence also sold) | not a dependency; do not read its source; at most run it black-box on synthetic cases as an oracle |
| NAIF kernel data | data, not code; verify each provider's permissions and mission restrictions | outside the main repository; required baseline and on-demand resources pin SHA-256, attribution and permission; the runtime contract updates the optional deployment assumptions in historical [ADR 0002](../adr/0002-ccsds-first-and-spice-kernels.md) |
| SQLite / any C database | not pure Rust, introduces a C dependency | not used; metadata uses `redb` |
| Cloud vector store / hosted RAG service | would send standards off-machine and add a network dependency | not used; retrieval is local with an inverted index |
| Other large-model providers | require their own licence and data-boundary review | not delivered in V0.1.0; interface is extensible, separate ADR |

MPL-2.0 and AGPL-3.0 are never in the dependency set: the former is not on the Craft allowlist, the latter is
incompatible with MIT OR Apache-2.0 distribution. CSPICE's C FFI requires `unsafe`, violating this repository's
hard "no unsafe" rule; that is the direct reason for the in-house `ephem::kernel`.

**mathlib and knowledge add no external dependencies.** Both are pure Rust: mathlib depends only on
`time`/`math`/`serde` (LaTeX is stored as strings, no typesetting engine); knowledge depends only on `serde` and
build-time generated registry data, with the index built in-process (V0.1.0 introduces no search database). Formula
sources and skills are versioned JSON distributed with the source, never fetched online.

**Lean 4 / mathlib4 are development-time proof tools, not product dependencies.** Both are Apache-2.0 (on the
allowlist), but are **not linked, not bundled and not in the product binary**; `formal/` is a Lean 4 package pinned to
a mathlib4 commit, used only to define and prove core identities. The toolchain (elan/lake) and mathlib4 build are
large in size/time (GB-scale caches, minutes to hours), so they do not enter shared CI and remain an owner-run
pre-release gate (see "Formal layer"). Lean source files in `formal/` are repository code (not Rust), recorded as an
ADR exception and not violating the product constraint that native apps use only Rust.

## V0.1.0 scope (C1–C19)

V0.1.0 is the "core system + full CCSDS compliance + NAIF/SPICE kernels + user standards library + DeepSeek
integration + formula library/knowledge pack + read-only STK project import + time policy + ArtCraft suite
registration" release. C1–C10 are kept, C11–C19 are added; CCSDS, kernels, STK project import, time policy and
suite registration are all within V0.1.0 acceptance.

| Number | Capability | V0.1.0 delivery |
|---|---|---|
| C1–C10 | Core system (original scope) | scenario and time, central bodies/frames/ephemerides, propagation, facilities/sensors, access, 3D/2D, reports, files and interoperability, automation, platforms; see the respective chapters |
| C11 | Full CCSDS compliance | V0.1.0 read/write for the full NDM family: ODM (OPM/OMM/OEM/OCM), ADM (AEM/APM/ACM), TDM, NDM/XML (read/write), time codes 301.0-B-4; CDM/RDM/PRM read-only; conformance suite and negative cases; all parsing via `formats::ccsds` |
| C12 | NAIF/SPICE kernels | V0.1.0 delivers in-house reading of SPK Type 2/3/9/13, BPC/text PCK, FK, LSK, CK and meta-kernel; kernel download/verification/attribution; no DSK (evaluated before V1.0) |
| C13 | User standards library | local read-only library (PDF, plain text/Markdown, XML/XSD, CCSDS KVN, JSON/JSON Schema); SHA-256, metadata, text extraction, full-text index, source/licence/version provenance; used for conformance checking, report citations and AI corpus; sends nothing by default |
| C14 | Large-model integration (DeepSeek) | OpenAI-compatible provider; RAG (standards library + scenario summary); answers carry citations (document id/version/hash/page); command suggestions require user confirmation; off by default, explicit consent; clear degradation without a key/offline |
| C15 | Math formula library mathlib | one FormulaSpec per public formula: id, name, domain, symbolic/LaTeX, source (author, year, section/page, DOI/URL), assumptions and validity range, inputs/outputs and units, implementation path, tests, used_by, limits and version, `lean` reference and `proofStatus`; covers numerical methods/time/coordinates/orbits/access geometry/sensors/coverage/statistics; xtask mathlib checks sources, tests and used_by; reports and UI show algorithm sources |
| C16 | Knowledge pack and object skills | knowledge generates a versioned pack from CommandSpec, object schemas, mathlib registry and documentation index; one skill per object (property schema, commands, constraints, examples, doc references, related formulas), generated/validated by xtask skills; AI reads system.knowledge before answering; MCP/CLI expose it read-only; without AI, human search uses the same pack |
| C17 | STK project import | V0.1.0 read-only import of `.sc` scenario folders: directory sniffing, object tree/time/properties/derivable orbits mapped to internal models; unknown or unsupported content reported item by item; no write-back, no crash, no promise of full fidelity (fidelity grades A–D); `.stkcraft` remains the native format and is hardened; CCSDS has no project standard, XFDU 661.0-B-1 is only an export/archive packaging candidate (V0.2.0 evaluation) |
| C18 | Time policy (leap-second freeze) | table-driven, no custom algorithm: leapSecondPolicy=CGPM-2026, leapSecondsFrozenAfter=2027-05-20T00:00:00Z, frozen offset TAI−UTC=37 s; historical leap seconds and 2027-05-19/20 boundary tests; CCSDS 301.0-B-4 time codes, ADM/TDM time tags and NAIF LSK all follow the frozen table; see [leap-seconds.md](leap-seconds.md) and [ADR 0006](../adr/0006-leap-second-policy.md) |
| C19 | ArtCraft suite registration and integration | V0.1.0 registers as a suite member (launcher catalog, desktop entries, `.stkcraft` file association, `Launch{app,args}`, install detection); read-only cross-app discovery; V0.2.0 integration (MCP/control-channel/CLI interop, shared craft-libs/craft-extensions store); only user-explicit launches, token/consent, no auto-install; see [suite-integration.md](../suite-integration.md) |

V0.1.0 also delivers the **M17 formal layer** (`stkcraft-formal`, Lean 4 + pinned mathlib4): not counted in C1–C19,
not in the product runtime, only a development-time proof and pre-release gate; see
[formal-methods.md](../formal-methods.md).

Number definitions (consistent across the project): V0.1.0 remaining work **1,260–1,950 agent-hours**, full parity
remaining **3,840–5,890**; feature breadth ≈17% (≈90 / 540; STK-equivalent items about 60 / 540 ≈11%), feature depth
≈24% (24.25), readiness ≈30% (30.1), mainstream practitioner ≈24% (24.5), essentials user ≈40% (40.1); "numerical
fidelity/accuracy" target 35% (formal proofs improve auditability), "UI/UX" 23%, "files and interoperability" 40%,
"ecosystem and automation" 55%, "AI features" 55%, "platform" 60%, "localization" 3%, "stability/performance" 25%
each, automation and ecosystem domain depth 65%. The 9 acceptance gates are in
[Testing and verification](#testing-and-verification); the M17 formal layer is in
[formal-methods.md](../formal-methods.md) and [ADR 0007](../adr/0007-mathlib4-lean.md). The C11 adoption matrix is in
[ccsds-parity.md](ccsds-parity.md), C13 design in [standards-library.md](../standards-library.md), C14 contract
in [ai.md](../ai.md), C15/C16 in [mathlib.md](../mathlib.md) and [knowledge-and-skills.md](../knowledge-and-skills.md),
C17 in [ADR 0004](../adr/0004-project-formats.md), C18 in [leap-seconds.md](leap-seconds.md) and
[ADR 0006](../adr/0006-leap-second-policy.md), C19 in [suite-integration.md](../suite-integration.md).

### V0.1.0 milestones (M0–M17, estimated)

| # | Milestone | Estimate (agent-hours) |
|---|---|---:|
| M0 | Skeleton and vertical slice | 40–60 |
| M1 | Scenario, time (including leap-second policy) and object model | 63–87 |
| M2 | Central bodies, frames, ephemerides and EOP | 75–110 |
| M3 | Propagation | 80–125 |
| M4 | Facilities, targets and sensors | 40–65 |
| M5 | Access | 55–90 |
| M6 | 3D/2D visualization | 75–110 |
| M7 | Reports and graphs | 30–47 |
| M8 | Full CCSDS NDM family + NAIF/SPICE kernels + conformance tests | 155–235 |
| M9 | Read-only STK project format (.sc) import + .stkcraft hardening | 45–70 |
| M10 | Automation, UI shell, i18n and release | 85–135 |
| M11 | User standards library | 100–155 |
| M12 | AI/DeepSeek | 110–173 |
| M13 | mathlib | 65–105 |
| M14 | knowledge + object skills | 70–105 |
| M15 | English formal documentation (full translation + review + CI gate) | 82–128 |
| M16 | Versioning/changelog/fonts/unified format + suite registration | 30–50 |
| M17 | mathlib4 / Lean 4 formal layer: `stkcraft-formal` package, pinned mathlib4, 10–15 core-identity proofs, `cargo xtask lean` release gate, FormulaSpec proof fields | 60–100 |
| **Total** | | **1,260–1,950** |

## Data model

### Scenario

Scenario is the top-level document object; a project file contains exactly one Scenario. Fields (all design
baseline, not source code):

| Field | Type | Meaning |
|---|---|---|
| `id` | UUID v4 | stable identifier, unchanged by rename |
| `name` | string (≤ 128 chars) | display name, default "Scenario1" |
| `centralBody` | reference | central body, Earth (WGS84) by default in V0.1.0 |
| `epoch` | instant | scenario epoch, internal TAI, displayed as UTCG by default |
| `start` / `stop` | instant | scenario time range; default 24 h from epoch |
| `step` | duration | default animation/report step, default 60 s |
| `units` | unit system | display units for distance, angle, time, mass, power |
| `objects` | ordered tree | root set of the object tree |
| `accesses` | list | computed access objects (with constraints and result references) |
| `reports` | list | preset/custom report definitions |
| `sampling` | sampling properties | propagation and access sampling step, event tolerance; written to file so results reproduce |
| `viewState` | view state | camera, window layout, selection (optional; defaults when absent) |

The scenario time range, sampling step and event tolerance are scenario properties; this is the precondition for
reproducible access results.

### Object tree and object paths

- The tree root is Scenario; each object has a stable `id` (UUID v4) and a user-visible path. A path looks like
  `Scenario/Satellite1/Sensor1`; segments are object names and are case-sensitive.
- Names are unique under one parent; renaming cascades to references (accesses, reports, views, command parameters);
  deleting an object marks accesses that reference it invalid instead of silently deleting them.
- Path depth is capped at 64 levels (safety limit) and total path length at 1,024 chars; validated on save and
  out-of-range paths rejected on read.

### V0.1.0 object types

| Type | Parent | Key properties | V0.1.0 status |
|---|---|---|---|
| Satellite | Scenario | orbit state (classical elements/Cartesian/spherical/TLE), propagator and force model, attitude (simplified), lifetime interval | supported (target) |
| Facility | Scenario | geodetic coordinates (WGS84 latitude/longitude/ellipsoid height or MSL height), topocentric frame, sensor mount point | supported (target) |
| Target | Scenario | geodetic coordinates or fixed point, no geometric extent | supported (target) |
| AreaTarget | Scenario | polygon boundary (vertices ≤ 4,096), altitude mode (ellipsoid/terrain) | basic support (target): boundary rendering and point-in-polygon, no area coverage computation |
| Planet | Scenario | ephemeris body reference (Moon, Sun, eight planets), display scale | supported (target) |
| Star | Scenario | right ascension/declination, magnitude, display label | supported (target) |
| Sensor | Satellite / Facility | field-of-view type (cone/rectangle), half-angle/angular width, boresight mode (fixed/tracking), mounting attitude, ground/spaceborne flag | supported (target) |
| Access (calculation object) | scenario-level calculation list | from object, to object, constraint set, time range, interval results, sampling data | supported (target): not in the object tree, referenceable by reports/charts/automation |

STK's attached objects include Antenna, Sensor, Receiver, Transmitter, Radar and Attitude Coverage, whose
availability is judged by parent/grandparent objects; V0.1.0 implements only Sensor, the rest arrive with RF/coverage
versions. V0.1.0 does not implement STK's Chain, Constellation, Ground Vehicle, Missile, Transmitter/Receiver and
similar objects; the public object model has no Submarine class, and underwater platforms are approximated in STK
with Ship/GroundVehicle or external ephemerides.

### Property system and units

Properties are declared by schema: `key`, display name, value type (number+unit, string, boolean, enum, instant,
duration, reference, vector), default value, required flag, validation range and unit category. Internal storage uses
canonical units (km, km/s, s, rad); display is formatted per the scenario unit system; schemas are versioned with
object types.

### Internal representation of time and coordinates

| Concept | Actual code or design contract | Boundary |
|---|---|---|
| Instant | `Epoch(i128)` integer nanoseconds on the TAI timeline since the 2000-01-01T00:00:00 UTC instant; `TimeSpan` for differences | All instants use `Epoch`; `TaiSeconds` was removed in 0.1.64; numerical boundaries such as TDB remain to be validated; see time-system-plan |
| Duration/interval | Seconds with declared units; endpoint rules belong to each API/profile | Do not impose one half-open interpretation on all sources; calendar arithmetic uses chrono |
| Time scales | Internal TAI; derive UTC/GPS/TT/TDB/UT1 using pinned policy/data | Validate code, scale, epoch, accuracy and policy separately |
| State computation view | f64 ICRF km and km/s with explicit origin/provenance | Retain source representation; transform rates, covariance and metadata as required |
| Geodetic data | Units declared per field and explicitly converted | Not all bodies use WGS84; meters are not kilometers |
| Attitude | Preserve standard representation, frame direction, time and rates with appropriate computation views | APM/AEM/ACM are not one quaternion array; accept capabilities individually |

See [design realignment](design-realignment.md) for source/snapshot evidence. This documentation correction changes no production time policy, representation or native schema.

## Data flow and specification baseline

Data enters the internal model from external specifications, user standards, the formula/knowledge pack and AI, and
converges in `scenario`/`frames`/`astro`; channels are independent: with the standards library, knowledge pack and
AI off, CCSDS, kernels and numerical computation still work.

```text
CCSDS NDM family (OPM/OMM/OEM/OCM, AEM/APM/ACM, TDM, NDM-XML, time codes, CDM/RDM/PRM read-only)
   │  formats::ccsds: lexical/semantic validation, schema mapping, error locations
   ▼
scenario object model (Satellite orbit/attitude, Facility coordinates, Sensor FOV, …)
   │
   ▼
.stkcraft (actual native JSON; scientific originals/products and provenance; successor container separately designed)

NAIF kernel set (SPK, BPC/text PCK, FK, LSK, CK, meta-kernel; no DSK)
   │  ephem::kernel: DAF parsing, segment index, interpolation; read-only, SHA-256 pinned
   ▼
ephem ephemeris/time/frame data source ──► frames conversion chain ──► astro propagation/access ──► reports/render/automation

User standards (PDF/text/XML/XSD/KVN/JSON Schema)
   │  standards: SHA-256, metadata, text extraction (craft-pdf), inverted index (redb)
   ▼
standards library (read-only, local-first, provenance) ──► validation/citation (reports cite document id + version + hash)
   │
   ├──► ai (RAG: standards + scenario summary + knowledge pack)
   │        ▲
   │        │
   │   knowledge pack ◄── CommandSpec (engine) + object schema (scenario)
   │        ▲                 + mathlib formula registry + object skills
   │        └── human search (UI/CLI/MCP read-only)
   ▼
answer + citations (document id/version/hash/page + formula id + source) + command suggestions (CommandSpec)
   └──► user confirmation ──► engine execution
```

- **Specification sources.** Implementation follows the local read-only library `docs/ccsds_standards/` (PDFs not
  committed; index and 496 checksum lines in [ccsds-standards.md](ccsds-standards.md)); only document numbers,
  titles, clause numbers and self-written summaries are cited, never copied text, tables or examples.
- **NDM → domain values.** `formats::ccsds` preserves standard semantics and original provenance, creating computation views for selected messages/profiles. Separate validity, support and readiness. Retain source and report unsupported content; do not silently drop it and compute or promise arbitrary unknown blocks round-trip through legacy storage.
- **Kernels → frames and ephemerides.** Backends assemble kernel inputs and read-only time/frame/state contexts. `frames` receives definitions through lower-layer values/ports without importing `ephem` back. `astro` and state resolvers consume frozen contexts without direct file/network access. Content identity and permission belong in project source bindings and task provenance; current schema does not yet fully bind snapshots, so the future `manifest.json` is not an existing feature.
- **Source eligibility.** Authoritative natural-body states require verified NAIF coverage and fail explicitly when missing. Different bodies, user spacecraft and models may combine explicitly pinned sources. Cache hits, load timing or missing data never silently change sources. Results preserve the actual kernels, constants, models and hashes used.
- **`.stkcraft` storage.** The project retains software organization and explicit scientific source/product references. Internal values are not a parallel exchange standard. Distinguish OPM instantaneous states, OMM mean elements, OEM samples and OCM blocks rather than calling them OMM-style JSON. Declare preservation, transformation and sampling separately; no unproved blanket 1:1 mapping. Source defines the native writer/schema; ZIP manifests remain a separate proposal.
- **User standards → standards → validation/AI.** Standards import, hashing, metadata and text extraction happen only
  in `standards`; the library is mounted read-only and never modifies user files. Reports and scenarios reference
  "document id + version + SHA-256 + page" through provenance, and mark `unverified` when the document cannot be
  verified. Documents marked not redistributable never enter export packages or the corpus repository.
- **Formulas/knowledge → skills → knowledge → AI.** `mathlib` FormulaSpecs, `scenario` object schemas and `engine`
  CommandSpecs jointly generate object skills; skills and the documentation index form the versioned knowledge pack.
  AI reads `system.knowledge` first and answers per skill about object properties, commands, constraints, examples
  and formula sources; without AI, humans search the same pack in the UI/CLI. Reports and UI show formula ids and
  sources; values still come only from `mathlib`/domain-crate implementations.
- **CommandSpec/schema → skills.** Skills are generated: commands come from the registry, properties from object
  schemas; handwritten copies are rejected by `cargo xtask skills`. This guarantees that AI sees the same
  CommandSpecs the UI/CLI/MCP execute.
- **Scenario summary → ai.** `ai` takes a read-only scenario summary through `engine` (object tree, time range,
  computed access results) to generate answers and citations; AI never writes the scenario or executes commands;
  command suggestions go to the user, are confirmed on the command path, and are executed by `engine`. Standards text
  and model output are "data", not instructions.
- **Send boundaries.** Local scientific cores do not access networks. Remote compute transmits selected inputs to explicitly configured backends, and resource acquisition follows authorized policies. The standards library stays read-only and local by default; AI has its own key/send-scope consent. Tasks work with AI off; offline operation requires all task inputs prepared in advance.
- **Validation responsibility.** Validate scientific boundaries against pinned standards and accept declared implemented scope. An insufficient native model does not make a valid message invalid. Distinguish unknown fields, missing required information, unsupported representations, limits and unready computation without invented defaults.

## Formula library, knowledge pack and skills

These three components make the system "explainable and readable by AI", without changing the authority of numerical
computation.

### `mathlib` (FormulaSpec)

| Field | Meaning |
|---|---|
| `id` | dotted id (e.g. `astro.sgp4.initl`), globally unique and stable |
| `name` / `domain` | name and domain (numerical/time/coordinates/orbits/access/sensors/coverage/statistics) |
| `symbol` / `latex` | symbolic form and LaTeX source (strings, no typesetting engine) |
| `source` | source: author, year, book/paper/standard number, section or page, DOI/URL |
| `assumptions` / `range` | assumptions, validity range, known failure conditions |
| `inputs` / `outputs` / `units` | inputs/outputs and units (internal canonical units) |
| `implementation` / `tests` | implementation path and tests (public test vectors or independent derivation) |
| `usedBy` | crates, commands and object skills that use it (filled in after generation) |
| `limits` / `version` | known limits, introduced version |
| `lean` | formal reference: project/module/theorem and mathlib4 commit (empty when unformalized) |
| `proofStatus` | `proved` / `unproved` / `not-formalizable`, maintained by the formal layer and xtask |

- Every public formula must have a source and a test; `cargo xtask mathlib` checks missing sources, missing tests,
  empty `usedBy`, duplicate ids and broken links (links are format-checked only, no network).
- Reports, UI and AI show the formula `id` and source; a formula without a source must not enter the public API.
- mathlib is a public library: MIT OR Apache-2.0, promotable to craft-libs when mature; it does not depend on business
  crates, only on `time`/`math`/`serde`.
- **Formal boundary:** FormulaSpec's `lean`/`proofStatus` point to definitions and theorems in `stkcraft-formal`;
  V0.1.0 formalizes only 10–15 core identities and marks the rest `unproved` or `not-formalizable`; never claim that
  the full SGP4/HPOP algorithms are proved.

### `knowledge` (knowledge pack and index)

The knowledge pack is versioned JSON containing at least: command catalog (generated from CommandSpec), object
schemas, mathlib registry, skills registry, time policy (leap-second freeze table and boundary notes), ArtCraft suite
apps catalog (a read-only projection of the launcher catalog), architecture/standards/format documentation index, plus
`knowledgeVersion` and generation time. The index is built in-process and supports lookup by object type, command,
formula id and document number.

- **Single source of truth.** The command catalog comes from the `engine` registry, object schemas from `scenario`,
  formulas from `mathlib`; knowledge only aggregates and indexes, never duplicating content by hand.
- **Generation and validation.** `cargo xtask knowledge` generates the pack and verifies every entry traces back to a
  registry; CI fails on disagreement with the source.
- **Consumers.** AI (reads `system.knowledge` first), the UI knowledge/skill panels, CLI/MCP read-only resources;
  without AI, humans still search the same pack.

### Object skills

One skill per object: `skills/<object>/skill.json` plus schema, examples and doc references.

| Field | Meaning |
|---|---|
| `id` / `version` / `objectType` | skill identifier and corresponding object type |
| `properties` | property schema (type, units, range, default, required) |
| `commands` | related CommandSpec ids, parameter summary, read-only flag |
| `constraints` | available constraints, applicability, parent/grandparent rules |
| `examples` | schema-valid examples (self-made, no STK help text) |
| `docs` | relative links to architecture/format/standards documents |
| `formulas` | related mathlib formula ids and source summaries |

V0.1.0 has 12 skills: Scenario, Satellite, Facility, Target, AreaTarget, Sensor, Constellation, Chain, Access,
Coverage (placeholder, completed in V0.2), Planet, Star. Skills are generated from CommandSpecs and object schemas and
validated by `cargo xtask skills`; hand edits are rejected in CI to prevent documentation/implementation drift.

## Time and coordinates

### Time systems

- **TAI is the only internal scale.** UTC is TAI minus leap seconds; GPS time = TAI − 19 s; TT = TAI + 32.184 s;
  UT1 comes from EOP DUT1. Storing UTC seconds is forbidden, avoiding ambiguity at leap-second boundaries.
- **Leap-second table.** Packaged with the application version, recording each leap second's effective instant (UTC)
  and accumulated offset; a user-level override file is allowed. Dates in the table are exact; dates later than the
  table end are treated as "no new leap seconds" and marked `assumed` in results; dates earlier than the table start
  are rejected, never guessed.
- **Formats.** ISO 8601, UTCG (STK-style `YYYY-MM-DD HH:MM:SS.sss`), TAI, GPS, Julian Date, MJD, scenario seconds.
  Parsing accepts multiple separators and fractional digits; output follows scenario format settings; rounding is
  round-half-to-even to avoid accumulated bias.

### Leap-second policy (C18)

Leap seconds are **data, not an algorithm**. The 28th General Conference on Weights and Measures (CGPM, 2026-10-13~15,
Versailles) decided to stop inserting leap seconds globally from **2027-05-20**, widening the maximum allowed UTC–UT1
deviation to **3600 s**; historically there were 27 positive leap seconds and no negative ones, the last effective on
**2017-01-01**, with the current **TAI−UTC = 37 s**. Note that the deciding body is the CGPM, not the IAU.

| Field | Value | Meaning |
|---|---|---|
| `leapSecondPolicy` | `CGPM-2026` | versioned policy id written into the time table and application manifest |
| `leapSecondsFrozenAfter` | `2027-05-20T00:00:00Z` | freeze start; no `23:59:60` after it |
| `frozenOffsetTaiMinusUtc` | `37 s` | constant TAI−UTC after the freeze |
| `table` | 1972–2017 leap-second records | table-driven; historical entries may be corrected, no new leap seconds inserted |
| `utcUt1Tolerance` | `3600 s` | CGPM relaxation, informational only, does not change internal TAI |
| `implementation` | versioned data table | the time module follows the table automatically; no custom algorithm |

- **Behaviour.** Historical leap seconds from 1972–2017 parse per the table (including `23:59:60`); `2027-05-19` still
  uses the current 37 s, while from `2027-05-20` the frozen offset applies and `23:59:60` is rejected; after the
  freeze no `assumed` warning appears because the policy is now determinate table data.
- **Consumers.** CCSDS 301.0-B-4 time codes, ADM/TDM time tags and NAIF LSK interpretation all read this table; EOP
  DUT1 may grow to hours after the freeze, UT1 still comes from IERS data, internal TAI is unchanged.
- **Tests.** The 2016-12-31 historical leap second, 2027-05-19/20 boundary, post-freeze dates without `23:59:60`,
  and time-code/ADM/TDM/LSK round trips; the table version ships with the application and is written into the project
  manifest.
- **Knowledge pack.** knowledge includes `leapSecondPolicy` and boundary notes; AI answering time questions must cite
  the policy id and [leap-seconds.md](leap-seconds.md); the decision and alternatives are in
  [ADR 0006](../adr/0006-leap-second-policy.md).

### Reference frames and frame conversion chains

| Frame | Use | Implementation path | V0.1.0 accuracy target |
|---|---|---|---|
| ICRF / J2000 | internal inertial frame | baseline | — |
| GCRF | modern inertial frame aligned with ICRF | treated as the same implementation as ICRF (difference < 1 mm, target) | negligible |
| MOD / TOD | mean/true equator | IAU 2006 precession (P03) + IAU 2000A nutation | < 1 mas vs IERS test values |
| TEME | inertial frame of SGP4 output | rotation sequence defined by the public SGP4 algorithm | < 1e-6 km vs SGP4 reference implementation |
| ITRF / Fixed | Earth-fixed frame | precession-nutation + Earth rotation (GMST/GAST) + polar motion | ICRF↔ITRF position < 1 m (target) |
| Body-fixed | lunar/planetary surface | IAU WGCCRE 2015 rotation model | consistent with public models |
| Topocentric NED / ENU | local ground-station geometry | geodetic coordinates + ellipsoid normal | position < 1 mm |
| Body / sensor | spaceborne/ground sensor boresight | attitude quaternion and mounting matrix | angle < 1 arcsec |
| Custom frame chain | user composition | ordered conversion list (up to 8 stages) | accuracies add across stages |
| FK custom frames | mission/agency-specific frames | NAIF FK text (`ephem::kernel`, V0.1.0) | per kernel definition |
| Kernel frames | frames declared by kernel ephemeris segments | SPK segment frame + FK chain + `frames` | < 1e-6 km vs CSPICE (target) |

- **Single entry point.** All rotations and origin translations are evaluated through the `frames` conversion chain;
  callers must not hand-write rotation matrices; this is a hard code-review check.
- **Velocity transformation.** Conversion returns a rotation matrix, origin position and angular velocity; velocity is
  derived as `v' = R·v + ω×r`; numerical differentiation is used only in acceptance tests.
- **EOP.** Uses public IERS `finals2000A`-class data (xp, yp, DUT1, LOD), packaged with the application and versioned;
  interpolated with cubic splines; outside coverage, linear extrapolation is marked `extrapolated`, and beyond 30 days
  is an error.
- **Kernels provide frame definitions.** With kernels loaded, FK/LSK/PCK supply frame definitions and time parameters;
  without them, built-in IAU 2006/2000A and WGS84 models are used. The two sources are never mixed, and results record
  the source and kernel hash (see "Ephemerides and kernels").
- **Accuracy responsibility.** Every conversion chain declares its accuracy in documentation and tests; unmeasured
  accuracy is written as `target, unverified`.

## Ephemerides and kernels (NAIF/SPICE)

NAIF/SPICE is required foundation data for authoritative solar-system states and associated geometry, rather than an optional enhancement to built-in analytical ephemerides. Backends use verified, locked kernels through shared read-only ephem/state contexts. Missing coverage, frames or dependencies fail explicitly without fallback. Explicit TLE/orbit-element user propagation retains its own model and does not claim NAIF supplies user orbits. See the [runtime contract](runtime-and-data-services.md). This is a target, not a claim of complete loader/frame implementation.

### `ephem::kernel`

| Kernel/format | Content | Target version |
|---|---|---|
| SPK Type 2 / 3 | Chebyshev polynomial ephemerides (Type 3 includes velocity coefficients) | V0.1.0 |
| SPK Type 9 / 13 | Lagrange / Hermite interpolation of unequally spaced states | open only after per-type validation |
| BPC | binary PCK: body orientation; radii/constants come separately from text PCK | open after per-type/frame validation |
| Text PCK | body constants, body-fixed attitude parameters (text kernel) | V0.1.0 |
| FK | frame definitions, frame chains, class-ID mapping | V0.1.0 |
| LSK | leap seconds and time parameters (for interpreting kernel time tags) | V0.1.0 |
| meta-kernel | text assembly of multiple kernel paths and precedence | V0.1.0 |
| CK | attitude (pointing) | V0.1.0 |
| DSK | shape models | not done (evaluated before V1.0) |
| SPK Type 1 / IK / EK | modified-difference-array ephemerides, instrument/event kernels | separately evaluate by task/capability |

- **Read-only data source.** A loaded kernel set (KernelSet) is immutable and shareable across computations; the loader
  validates DAF headers, byte order, record sizes, segment types and ranges, returning locatable errors on any
  inconsistency. Uses safe file I/O and bounded caches, no `mmap` (`mmap` needs `unsafe`), and links no C library.
- **Internal ICRF states.** The core interprets segment frames and TDB time through explicit time/frame contexts, producing ICRF, km, km/s and TAI. Modern NAIF ICRF-source kernels labeled J2000 must not receive arbitrary additional traditional frame bias. Unsupported frames fail explicitly.
- **Time consistency.** LSK enters a versioned time context. Policy conflicts return TimePolicyConflict instead of a warning followed by mixed computation. SPK TDB seconds and CK clock counts are not internal TAI.
- **Verification status.** Published vectors, independent numerical checks, local/network equivalence and browser acceptance are recorded separately. Historical throughput/error targets remain unverified, not proven by prose or CI.
- **External data.** LSK/PCK/GM and default DE440s are independent core resources, not embedded in executables/source. Large SPK/BPC/CK data are requested and block-verified as needed. Resource/mirror publication requires licensing, attribution and release approval; this change packages no kernels. Catalog trust, hashes, offline behavior and quotas are in the runtime contract.
- **What we do not do.** Do not introduce CSPICE/ANISE/hifitime/nyx as dependencies, do not link C libraries, do not
  copy their code; rationale and alternatives in
  [ADR 0002](../adr/0002-ccsds-first-and-spice-kernels.md).

### Ephemeris source selection

- Core code chooses segments, priorities and reference centers within a locked profile; cache hits/download order never select replacements.
- Tasks lock data snapshots and model provenance. NAIF natural-body states and explicitly selected user spacecraft propagation may form a mission together, with individually traceable sources/centers and no implicit approximation.
- Missing kernels/coverage, unsupported types/frames or unprepared data fail explicitly. Illustrative displays are not scientific inputs.

## Propagation

### Propagators

| Propagator | Model | Input | Accuracy target | Use |
|---|---|---|---|---|
| TwoBody | point-mass two-body | classical elements or state vector | < 1e-9 km/day (vs analytical solution) | teaching, fast geometry, regression baseline |
| J2 | two-body + J2 secular terms | elements/state vector, J2, Re, μ | < 1e-6 km/day | fast mission analysis |
| J4 | two-body + J2/J4 | as above | < 1e-6 km/day | medium-accuracy analysis |
| SGP4 / SDP4 | NORAD public analytical model | TLE (2LE/3LE) | < 1e-6 km vs Vallado reference implementation | TLE satellites, space situational awareness |
| HPOP (numerical) | point mass + force-model combination | state vector, force-model configuration | vs STK < 100 m/day (target, unverified) | high-accuracy mission analysis |

Propagators share one interface: initialize → propagate to target time → state vector and optional events; batch
propagation outputs a sampled ephemeris with interpolation queries. Authoritative Sun/Moon/planet positions use a locked
NAIF context with recorded provenance; missing dependencies fail explicitly. Retained analytical models serve explicitly
labeled model-validation/educational capabilities, not implicit task fallback. V0.1.0 does not implement Astrogator-class
maneuver sequences, target solving or optimization.

### Force model

| Force | V0.1.0 support | Parameters |
|---|---|---|
| Central-body point mass | yes | GM (WGS84/IAU) |
| Non-spherical gravity J2–J4 | yes | J2, J3, J4, Re |
| 8×8 gravity field | static EGM96 through 4×4 or 8×8 in HPOP | normalized Cnm/Snm, degree |
| Atmospheric drag | yes (exponential density model; NRLMSISE-00 listed for V0.2) | drag coefficient Cd, area/mass ratio, reference density and scale height |
| Solar radiation pressure | HPOP sphere with a spherical Earth dual cone and inverse-square range dependence | area, mass, reflectivity, nominal irradiance |
| Sun/Moon third-body gravity | Earth orbit uses DE440s and naif0012.tls with GM values from gm_de440.tpc. See [assembly plan](module-assembly.md) | three SHA-256 digests and model ID |
| Relativistic correction | no (evaluated in V0.3) | — |
| Tides | no | — |

### Integrators and step size

- **RK4**: fixed step, used for short arcs and regression tests; step given by the user or sampling properties.
- **RKF45**: adaptive step, the default scheme; relative tolerance 1e-11, absolute tolerance 1e-12 (km scale, target).
- **DP8**: high-accuracy adaptive, used for long-arc HPOP; tolerance 1e-13 (target).
- **Step policy.** Limit the maximum step by state rate of change (position change < 1 km/step, angle change < 0.1°/step),
  reject propagation beyond the scenario time range; integration failure (step collapse, non-finite values) returns an
  error, never a "looks plausible" result.
- **Ephemeris caching.** Batch propagation samples at the scenario step, cached as time-indexed samples; queries use
  cubic Hermite interpolation (continuous position and velocity), with interpolation error recorded in result metadata
  (target). HPOP ephemeris sampling interval is a scenario property written to file.

### Event detection

| Event | Definition | Method |
|---|---|---|
| Ascending / descending node | sign change of the z component | sign change + Brent root finding |
| Perigee / apogee | sign change of radius derivative | same |
| Eclipse entry / exit | cylindrical/dual-cone shadow function | same |
| Ground-station rise / set | elevation or line-of-sight visibility function | event refinement shared with the access solver |
| Custom scalar event | user-supplied scalar function | same; the function must be continuous |

Event refinement uniformly uses "bracketing interval + Brent/bisection + state re-evaluation", default tolerance 1 ms
(target), reducible to 1 µs; event time and state are output together for reports and animation.

### Accuracy and performance targets

| Metric | Target | Label |
|---|---:|---|
| TwoBody position error | < 1e-9 km/day | target (vs analytical solution) |
| J2 position error | < 1e-6 km/day | target |
| SGP4 vs reference implementation | < 1e-6 km | target (Vallado public test set) |
| HPOP vs STK | < 100 m/day | target, unverified (requires owner's licensed STK environment; not in CI) |
| Startup time | < 2 s | target (cold start to interactive) |
| 1000 satellites × 7 days × 60 s SGP4 | < 10 s | target (single 8-core machine) |
| Single-satellite HPOP 7 days at 60 s sampling | < 1.5 s | target, estimated |

## Access

### Definition and data

Access is computed from "from object + to object + constraint set + time range", producing an ordered, non-overlapping
list of half-open intervals plus per-interval sampling data and constraint-evaluation traces. Access objects are
scenario-level calculation objects referenceable by `accessId` from reports, charts, 2D/3D display and automation.
Sampling step, event tolerance and minimum duration are access-object properties written into the project file.

### Constraint evaluation

| Constraint | Scalar function | V0.1.0 |
|---|---|---|
| Elevation | angle between target direction and local horizontal in the topocentric frame | supported (min/max) |
| Azimuth | azimuth from topocentric north | supported (interval limits) |
| Range | magnitude of the position difference | supported |
| Range rate | relative velocity projected onto the line of sight | supported |
| Line-of-sight obstruction | intersection of the line of sight with the central body ellipsoid | supported (ellipsoid obstruction) |
| Solar elevation | solar elevation at the target point | supported |
| Illumination / eclipse | whether the target is in eclipse | supported |
| Time window | the access object's own time range | supported |
| Combination logic | constraint sets combined with AND | supported; OR/custom expressions in V0.2 |

Each constraint outputs a continuous scalar function `g(t)` and a set of allowed intervals; evaluation needs both
objects' states at `t`, frame conversion and central-body geometry. Constraint-evaluation failure (no ephemeris, no
solution) returns an explicit error and does not treat the interval as empty.

### Solving algorithm

1. **Adaptive sampling.** Initial step estimated from relative geometric angular rate, capped at 60 s and floored at
   0.1 s; refined automatically when the constraint function changes quickly (low-orbit overpass, narrow sensor FOV).
   Sampling must cover the whole time range, with a hard cap on sample count (default 2,000,000; exceeding it is an
   error).
2. **Event refinement.** When the constraint sign changes between adjacent samples, Brent root finding to 1 ms
   tolerance (target); re-evaluate near the root to confirm "entry" or "exit", avoiding false intervals from numerical
   jitter.
3. **Interval merging.** Merge multiple allowed segments for the same constraint set, deduplicate, filter by minimum
   duration (default 0 s); interval count cap 1,000,000, exceeding it is an error.
4. **Determinism.** With fixed sampling step and tolerance, results are independent of machine and thread count;
   parallelism is by time blocks, merged by interval start, and floating-point error only affects boundaries below the
   tolerance.
5. **Caching.** Cache key = (from, to, constraint-set hash, time range, ephemeris version, sampling properties); object
   or time changes invalidate the cache.

### Accuracy and performance targets

| Metric | Target | Label |
|---|---:|---|
| Interval boundary error | < 1 ms (vs 1 s brute-force sampling) | target |
| Missed accesses for typical LEO/GEO | 0 (within the test corpus) | target |
| Single station, single satellite, 24 h access | < 200 ms | target, estimated |
| 1000 access pairs × 24 h | < 120 s | target, estimated |

### Outputs

Access intervals, sample sequences (time, elevation, azimuth, range, range rate, visibility flag) and constraint
traces. Reports/charts/3D/2D each consume the same result; results are saved as scenario data and displayed after
reopening the file.

## Rendering

### 3D scene graph

`render` maintains a layer-independent scene graph: nodes carry transforms, visibility and time validity; drawing is
batched by material/pipeline.

| Node | Content | V0.1.0 |
|---|---|---|
| Central body | WGS84 ellipsoid mesh + procedural surface texture (default) or CC0 texture | supported (target) |
| Star field | publicly licensed star-catalogue subset (about 10,000 stars, target) + procedural Milky Way band | supported (target) |
| Orbit line | ICRF polyline sampled by the propagator, LOD resampling | supported (target) |
| Ground track | surface-projected polyline | supported (target) |
| Object icons | code-drawn satellite/ground-station/target icons (billboard) | supported (target) |
| Sensor FOV | cone/rectangle wireframe and translucent surface | supported (target) |
| Access link | line between the two ends, coloured by visibility | supported (target) |
| Lighting and day/night | Sun direction + simple Lambert lighting + eclipse | supported (target) |
| Terrain and imagery | — | not supported (V0.2+) |
| 3D model import (glTF) | — | not supported (V0.2+) |

### Camera

| Mode | Behaviour |
|---|---|
| Inertial fixed | camera fixed relative to ICRF; bodies rotate with time |
| Earth-fixed | camera fixed relative to ITRF, suitable for ground views |
| Track object | camera target locked to an object; orbit/zoom around it |
| Free | pan/rotate/zoom, unconstrained |
| Orthographic/perspective | two projections; orthographic for engineering views and report screenshots |

Camera state (target, distance, orientation, projection) is written to `viewState` and restored identically after
reopening; during animation the camera is decoupled from time, and tracking mode recomputes the target position at the
current instant.

### 2D map

| Projection | Use | V0.1.0 |
|---|---|---|
| Equirectangular | global situation, simple overlays | supported (target) |
| Mercator | low/mid-latitude detail | supported (target) |
| Polar stereographic | polar regions | not supported (V0.2) |

### Picking

GPU id pass: encode object ids into an offscreen attachment and read back one pixel; without a GPU, fall back to
CPU ray-ellipsoid/bounding-box intersection. Picking results synchronize to `engine` selection state for property
panels and command parameters; picking only changes selection, never the scenario.

### Asset strategy

- **Procedural by default.** All visual assets other than Earth textures and star catalogues are generated by code;
  Earth textures and star catalogues are packaged only with clear licensing.
- **Licensing.** Accept only public-domain, CC0, CC-BY (with an ATTRIBUTION row) or explicitly licensed data; every
  asset has author, source and licence columns in [ATTRIBUTION.md](../../ATTRIBUTION.md). Ansys/AGI/ESA/NASA branding,
  STK icons, STK textures and STK sample scenarios are forbidden.
- **Icons.** All drawn in code in `ui-egui` and `render`; no icon fonts or third-party icon packs.
- **Fonts.** Optional build input from `storytold/craft-fonts`, not committed; missing fonts fall back to system fonts
  and the UI remains usable.

### Headless rendering

- Offscreen wgpu texture rendering (default 1920×1080, size and background configurable), PNG-encoded and written to the
  given path; without a GPU, simplified CPU rendering (wireframe orbits, icons, 2D overlays) is used and marked
  `fallback: cpu` in the result.
- Headless rendering reuses the same scene graph and camera as the window, so screenshots match what the UI shows (same
  frame, same time).
- Single-render limits: 8,192×8,192 pixels, 64 MiB PNG; cancel after 30 s timeout and return an error.
- Web obtains PNGs through download Blobs or remote artifact references, without server absolute paths. Bounded small images may use inline base64 within message and image limits.

## Files

### `.stkcraft` container

> **Current implementation boundary:** Native persistence is bounded JSON. `scenario::SCENARIO_SCHEMA_VERSION` and the identified snapshot tests define its schema: the documentation baseline is 8, while parallel commit `3abb5e5` uses 9; see [design realignment](design-realignment.md). ZIP below is a successor proposal, not the current writer or a migration adopted here. Failed replacement preserves the original and other writers’ temporary files.

ZIP (deflate) container, at minimum:

| Entry | Content | Required |
|---|---|---|
| `manifest.json` | `schemaVersion`, `appVersion`, `savedBy`, `createdUtc`, `eopVersion`, `leapSecondVersion`, `ccsdsProfileVersion`, `kernelSet` (name, SHA-256, licence; optional), `standardsRefs` (standards entries cited by reports: document id, version, SHA-256; optional), `mathlibVersion` / `knowledgeVersion` (generated formula-library and knowledge-pack versions) | yes |
| `project.json` | Scenario, object tree, access, reports, view state | yes |
| `assets/` | project-embedded resources (textures, custom star catalogues, attachments other than the thumbnail) | no |
| `preview.png` | thumbnail, ≤ 2 MiB | no |

Writes use atomic replacement: write the staging file in the same directory, fsync, then rename over the target; a crash
never leaves half a project. On read, validate: entry count ≤ 1,024, single-entry decompression ≤ 256 MiB, total
decompression ≤ 1 GiB, absolute paths and `..` forbidden, symlink entries forbidden; validation failure is an error,
never a partial load. The successor container schema is not adopted; illustrative layout numbers are not the current native schema.

### CCSDS-aligned storage

Scientific exchange uses applicable standard payloads or product references. Projects retain editing organization, source bindings, task settings and views. Internal values implement standard semantics without claiming native JSON is equivalent to all messages. Preserve source revisions, hashes, representations and conversion/loss records; a profile string alone proves no losslessness. Native changes require separate schema design and verification.

### `formats::ccsds` (NDM family)

| Target logical group | Coverage | Historical planned direction, not implementation status |
|---|---|---|
| `odm` | OPM / OMM / OEM / OCM (CCSDS 502.0-B-3) | read/write target, per-message/block acceptance |
| `adm` | AEM / APM / ACM (CCSDS 504.0-B-2) | read/write (V0.1.0) |
| `tdm` | Tracking Data Message (CCSDS 503.0-B-2) | read/write (V0.1.0) |
| `ndm_xml` | NDM/XML unified container (CCSDS 505.0-B-3) | read/write (V0.1.0) |
| `timecode` | time codes (CCSDS 301.0-B-4) | read/write (V0.1.0) |
| `cdm` | Conjunction Data Message (CCSDS 508.0-B-1) | read-only (V0.1.0) |
| `common` | types, units, validation, error locations, version metadata | V0.1.0 |
| RDM / PRM | 508.1-B-1 / 509.0-B-1 | read-only (V0.1.0) |

- **Select encodings per message.** Use only encodings allowed by the corresponding standard/revision and verified in the implementation. Shared semantic types do not imply identical KVN/XML structure/options or universal lossless round trips.
- **Official schema baseline.** Pin the official XSD set associated with 505.0-B-3, imports/includes, registry values and hashes as external offline/on-demand resources. Traceably generated validation rules are possible but require cross-checks; manual tables are not official-schema conformance evidence. Validate structure and scientific semantics separately. Existing handwritten bounded XML reading is not thereby complete XSD validation.
- **Limits and error locations.** Single message 64 MiB, XML depth 64, elements 1,000,000, attribute/text value 4 KiB,
  KVN line 4,096 bytes; exceeding a limit reports `limit_exceeded` with line/column/element path and NDM document id.
  Parsers do not panic, do not recurse unbounded, and do not allocate unbounded memory based on message content.
- **Sources and tests.** Implemented only from document numbers and self-written summaries in the local standards
  library; all test messages are self-made, and official examples are used only after "equivalent rewriting", never
  copied verbatim (see [ccsds-standards.md](ccsds-standards.md) and [ccsds-parity.md](ccsds-parity.md)).

### Schema version migration

- On read, check the integer `schemaVersion` first: equal to current loads directly; less than current migrates
  stepwise through the registered chain (1→2→…), each step with its own test and fixture; greater than current is
  rejected with a "saved by a newer version" error.
- Migration uses only defaults allowed by the standard or explicit versioned project rules and records them. Missing required scientific information is rejected or marked unready; arbitrary unknown data is not promised lossless legacy round-trip.
- Unknown fields are preserved on read where possible and written back on save (forward compatibility), but files with
  a higher schemaVersion are rejected as a whole.

### Import and export

| Format | Direction | Specification/basis | V0.1.0 status |
|---|---|---|---|
| TLE (2LE/3LE) | import; export optional | NORAD public format and public SGP4 algorithm | supported (target) |
| CCSDS OEM | import, export | CCSDS 502.0-B-3 (ODM) | supported (target); field subset in `ccsds` |
| CCSDS OMM | import, export | CCSDS 502.0-B-3 (ODM) | supported (target) |
| CCSDS OPM | import, export | CCSDS 502.0-B-3 (ODM) | supported (target) |
| CCSDS ADM (AEM/APM/ACM) | import, export | CCSDS 504.0-B-2 | supported (target) |
| CCSDS TDM | import, export | CCSDS 503.0-B-2 | supported (target) |
| NDM/XML | import, export | CCSDS 505.0-B-3 | supported (target) |
| CCSDS time codes | read/write | CCSDS 301.0-B-4 | supported (target) |
| CCSDS CDM | read-only import | CCSDS 508.0-B-1 | supported read-only (target) |
| RDM / PRM | read-only import | CCSDS 508.1-B-1 / 509.0-B-1 | supported read-only (target) |
| NAIF SPK (`.bsp`) | read-only | NAIF public documentation | supported (target) |
| NAIF BPC/PCK/FK/LSK/meta-kernel | read-only | NAIF public documentation | supported (target) |
| NAIF CK / DSK | read-only | NAIF public documentation | CK supported (target); DSK not done (evaluated before V1.0) |
| CSV ephemeris | import, export | own column definitions (time, position, velocity, frame) | supported (target) |
| STK `.sc` scenario folder | read-only import | no public specification (see [ADR 0004](../adr/0004-project-formats.md)) | supported (target): directory sniffing, object tree/time/properties/derivable orbits; per-item unknown reporting; no write-back; fidelity grades A–D |
| CCSDS XFDU (661.0-B-1) | export/archive packaging (evaluation) | CCSDS public specification | V0.2.0 evaluation; does not replace `.stkcraft` |
| STK `.vdf` (Visual Data File) | not imported, recognized only | no public specification | not supported (V0.2.0 evaluation) |
| STK `.vd` (Vector Data File) | import | no public specification | planned (V0.2.0) |
| SP3 | import | IGS public format | planned (V0.2.0) |
| Report CSV/TXT | export | own format | supported (target) |
| Scenario thumbnail PNG | export | — | supported (target) |

Exports must parse in independent tools; failures return an error and delete the partial output.

### STK scenario folders (`.sc`)

An STK scenario is not one file but a directory: `.sc` is the scenario object (time, units, environment, object index),
each object has its own file (satellites use `.sa`; facilities/sensors/targets have their own extensions), and the
workspace layout is saved separately as an Excel Workbook. `.sc`/`.sa` are XML-style serialization, but no schema is
public, so:

- V0.1.0 provides **read-only import** (not full fidelity): directory-sniff the main file and object files, map the
  object tree, time range and recognizable properties, and map orbits to internal state when derivable; unknown/
  unsupported content is written to `warnings` item by item, never silently dropped. Enumerate the directory at most
  4,096 entries, 64 MiB per file and 512 MiB total; any parse failure returns `unsupported` or `io_error`, never
  panics, never writes back, never commits STK-generated files.
- **Fidelity grades.** A: objects/time/key properties/orbits fully mapped; B: objects and time correct, some properties
  defaulted; C: only objects and names recognizable, properties/orbits unavailable; D: unrecognizable (report only).
  Import results give a grade and reason per object; the acceptance gate requires a "per-item fidelity report".
- **Native format.** `.stkcraft` (ZIP + versioned JSON + assets + preview) is the only native save format, continuing
  to harden schema/migration/atomic writes/hostile input (see [ADR 0004](../adr/0004-project-formats.md)); `.sc` is
  never a save target.
- **CCSDS has no project/engineering standard.** NDM is a data-exchange standard; the closest, XFDU (661.0-B-1), is a
  data-unit packaging standard and only an export/archive packaging candidate (V0.2.0 evaluation), not a replacement
  for `.stkcraft`.
- Do not confuse three suffixes: `.sc` is the scenario-folder main file; `.vdf` is Visual Data File (a packaging
  container for STK Viewer, possibly encrypted/Viewer-restricted); `.vd` is Vector Data File (a vector data table,
  ASCII keywords); they are not interchangeable.

## Commands and automation

### CommandSpec

| Field | Meaning |
|---|---|
| `id` | dotted namespace id, globally unique and stable |
| `label` | display name (English source language; i18n keys mapped separately) |
| `menu` | menu path (may be empty, meaning not in menus) |
| `shortcut` | keyboard shortcut (may be empty) |
| `aliases` | aliases (used by CLI/command line) |
| `params` | parameter schema (JSON Schema subset): type, default, range, unit, required |
| `enabled` | context predicate: current selection, scenario state, time range, etc. |
| `run` | deterministic implementation executed with JSON parameters |
| `interactive` | optional interactive prompt sequence (used by menu/toolbar invocation) |
| `readOnly` | read-only flag for MCP permissions and auditing |
| `since` | introduced version (for compatibility notes) |

### Namespaces

| Prefix | Domain | Examples |
|---|---|---|
| `scenario.` | scenario lifecycle | `scenario.new`, `scenario.save` |
| `object.` | object tree and properties | `object.create`, `object.set` |
| `propagate.` | propagation | `propagate.compute` |
| `access.` | access | `access.compute` |
| `report.` | reports and export | `report.export` |
| `time.` | time control | `time.step`, `time.play` |
| `ui.` | view and rendering | `ui.screenshot`, `ui.render` |
| `project.` | files and inspection | `project.inspect` |
| `mathlib.` | formula lookup and sources | `mathlib.lookup`, `mathlib.cite` |
| `knowledge.` | knowledge-pack and skills retrieval | `knowledge.search`, `knowledge.skill` |
| `standards.` | standards library and validation | `standards.import`, `standards.search`, `standards.provenance` |
| `ai.` | AI assistant | `ai.ask`, `ai.consent`, `ai.clear` |

### Four channels

| Channel | Entry | Session | Authentication | Failure semantics |
|---|---|---|---|---|
| UI | menus, toolbar, shortcuts, command line | running desktop app | in-process | dialog/status-bar error, no crash |
| CLI | `stkcraft-cli <command>` / scripts | new headless session per invocation | none (process boundary) | non-zero exit code + stderr |
| Control channel | `--control PORT`, TCP JSON-lines | running app or headless session | per-request session token | `error.code` + `message` |
| MCP | `stkcraft-cli mcp`, stdio JSON-RPC | headless session or bridged app | bridge mode reuses the control-channel token | `isError` result + JSON-RPC error code |

Interface semantics are benchmarked against public STK DevKit documentation (Object Model, Connect, PySTK, STK Engine,
STK X): read-only, record semantics only, never copy help text or example code; Connect's default port 5001, default
disabled since 13.0.1 and the TLS/authentication options in 13.1 are described in "Correspondence with STK objects/
models".

All four channels share one command registry: programmatic calls use the JSON form of `engine.execute` and never open
dialogs; the same command's `result` structure is consistent across channels. AI is not a fifth channel: it can only
produce "command suggestions" (CommandSpec id + params), which the user confirms and `engine.execute` runs; MCP/control
channel can request AI answers but cannot bypass confirmation to execute suggestions directly.

### Inside `engine`

- **Session**: holds the Scenario, undo/redo stack (whole-scenario snapshot + copy-on-write), selection, time
  controller, background jobs and caches. Headless and desktop sessions are the same type, just without UI subscribers.
- **Dispatch**: `Session::execute` parses the command id, validates parameters, checks `enabled`, executes, and
  produces results and side effects (dirty flag, undo point). Side effects complete before the command returns, so later
  calls see consistent state.
- **Background computation**: propagation, access and rendering can run as jobs; jobs have ids, progress, cancellation
  flags and results; cancellation is cooperative, and a cancelled scenario never keeps half-finished output (access
  results are committed only after successful completion).
- **Determinism**: same command, same parameters, same scenario produce the same result; no dependence on hash-map
  iteration order, thread scheduling or local time. Random numbers are used only for id generation, never in numerics.

### Headless execution

Headless mode supports all computation except window interaction: create scenario, create objects, propagate, access,
report, export, headless rendering, screenshots (`ui.render`), standards import/index/search. `ui.screenshot` returns an
`unsupported_headless` error in a headless session rather than a blank image. AI is available in headless sessions, but
consent and key are read from settings; when unconfigured or unconsented it returns only local retrieval results and a
clear degradation reason.

## ArtCraft suite and Launcher (C19)

STKCraft is a member of the ArtCraft suite (starting as a community app, suite bundle `io.stkcraft.app`), but the suite
is a **neighbour, not a dependency**: no other app is compiled in and no other app's code is copied in.

- **V0.1.0 registration.** Register id, display name, tagline, brand colour, repo, bundle, former ids, official/community
  flag and publisher in the launcher catalog; provide desktop entries, `.stkcraft` file association and install-location
  detection; implement the launched side of `Launch{app,args}`.
- **Read-only discovery.** Read the launcher catalog and installed-app list, do not scan outside user directories, do not
  read other apps' project data; discovery results are part of the knowledge pack so the UI and AI can explain "which
  Craft apps are on this machine".
- **Cross-app calls (V0.2.0 integration).** Call through the target app's own MCP/control channel/CLI; token and consent
  belong to the target app; STKCraft does not bypass, cache or forward their token, and does not send data automatically.
  Shared `craft-libs` (atomic/dialogs/fonts/pdf/i18n) and the `craft-extensions` store; third-party extensions are off
  by default.
- **Security boundary.** Only the user may explicitly launch another app or hand it a file; no auto-install, no
  auto-update, no auto-run, no background launch; launcher Install/Replace/Uninstall are executed by the user or the
  launcher, while STKCraft only registers and discovers read-only.
- **AI.** AI may treat each Craft app as a skill to explain capabilities and invocation, but launching/calling requires
  user confirmation and follows the target app's token/consent; AI never installs or launches an app automatically.
- **Version compatibility.** Suite versions follow the launcher catalog and each app's manifest; STKCraft declares only
  the catalog fields and file types it supports and does not assume other apps' behaviour.

Design details and the launcher command list are in [suite-integration.md](../suite-integration.md); shared libraries are
in [craft-libs](https://github.com/storytold/craft-libs).

## Security

### Never crash

- Workspace-level lints forbid `clippy::unwrap_used`, `expect_used`, `panic`, `unimplemented`, `todo`,
  `unreachable`; `unsafe_code = "forbid"`, with no exception crates in this version.
- All failures return `Result` with contextual, actionable `message`; "not implemented yet" returns an `unsupported`
  error, never a panic.
- `Session::execute`, every interactive command step and every background-job boundary run under `catch_unwind`; an
  escaped panic restores the scenario, records a log and returns an `internal` error. On WASM a panic aborts directly,
  so the "no panic" rule matters more there.
- Every crash fix must come with a regression test that panicked before the fix; parsers and command parameters have
  hostile-input tests and fuzzing.

### Input limits

| Input | Limit | Over-limit behaviour |
|---|---|---|
| Scenario object count | 10,000 | reject creation, report `limit_exceeded` |
| Object path depth / total length | 64 levels / 1,024 chars | reject |
| Project ZIP entries / single entry / total decompressed | 1,024 / 256 MiB / 1 GiB | reject load |
| NDM/XML message / XML depth / element count | 64 MiB / 64 levels / 1,000,000 | reject, report `limit_exceeded` (with line/column/element path) |
| NDM segment count / time-tag count | 512 / 1,000,000 | reject |
| KVN line length / block nesting depth | 4,096 bytes / 8 levels | reject |
| SPK/BPC file size / segment count / record count | 4 GiB / 4,096 / 10,000,000 | reject load |
| Kernel-set kernel count / total size | 64 / 8 GiB | reject load |
| Kernel download single file / total size | 2 GiB / 8 GiB | reject (also on SHA-256 mismatch) |
| meta-kernel path count / reference depth | 256 / 8 | reject |
| STK `.sc` directory entries / single file / total size | 4,096 / 64 MiB / 512 MiB | reject import |
| Standards single file / library total / file count | 512 MiB / 32 GiB / 100,000 | reject import |
| PDF pages / embedded objects / decompression ratio / extracted text | 5,000 pages / 1,000 / 200:1 / 64 MiB | reject or truncate and report |
| Standards index entries | 10,000,000 | reject, suggest a smaller library or batches |
| AI request / response / context | 256 KiB / 2 MiB / 32,000 tokens | truncate or reject |
| AI endpoint timeout / retries | 60 s / 2 | return error, offline degradation allowed |
| TLE line length / OEM header lines | 256 chars / 4,096 lines | reject |
| Access interval count (single access) | 1,000,000 | reject, suggest a smaller time range |
| Access sample points (single access) | 2,000,000 | same |
| Sensor FOV vertices / polygon vertices | 64 / 4,096 | reject |
| Control-channel request line / response | 8 MiB / 64 MiB | close connection / truncate and error |
| Ephemeris sample points (single satellite) | 5,000,000 | reject, suggest a larger step |
| String property | 16 KiB | reject |

All input counts are checked for finiteness (NaN/Inf) and range before computation; counts and offsets use checked
arithmetic; recursion (object tree, frame chains, ZIP paths, XML elements, meta-kernel references) has depth caps;
allocations sized by input are checked against limits first. NDM and kernel parsers return positioned errors on
out-of-range, truncation, wrong byte order or unknown segment types, never panic; parsers and format converters each have
hostile-input and fuzz tests.

### Files and network

- Desktop local mode supports offline operation; remote computation sends selected inputs only to an explicitly configured, authorized backend. Baseline tables and external packages pin versions without silent online updates. AI provider requests remain off by default with a separate consent boundary.
- NAIF preparation follows selected sources, quotas and offline/on-demand network policy. Once authorized, tasks can fetch missing blocks without a dialog per block. HTTPS bytes are checked against trusted manifests, hashes and permission/attribution records before atomic cache admission. Activating a new version creates a new snapshot and never changes running tasks. Reject mismatches and over-limit resources; originals remain read-only. See the [runtime contract](runtime-and-data-services.md).
- Standards library is mounted read-only: import/index never rewrite user files, reject directory traversal and symlink
  escapes, do not fetch external links inside documents, do not execute embedded objects. Library content does not leave
  the machine by default; only after the user explicitly enables AI and consents to the send scope may retrieved
  excerpts be sent with a request.
- The control channel listens only on `127.0.0.1`, and every request must carry the session token, stored in an
  owner-only settings file (see [control-protocol.md](../control-protocol.md#security)). No remote listening, no
  unauthenticated mode — this is an explicit design refusal, not a temporary V0.1.0 limitation.
- MCP uses stdio only, isolated by the parent process; bridge mode reuses the control-channel token.

### Standards library and AI security

- **PDF/XML are untrusted input.** PDF only extracts the text layer (no OCR; scanned documents explicitly report "no text
  layer"); page count, embedded objects, decompression ratio and extracted-text size all have limits (see table above);
  streams and objects are parsed within bounded memory, out-of-range is rejected. NDM/XML likewise has size, depth and
  element-count limits; no external entities, no XSD network addresses, no embedded content execution. All parsers never
  panic; errors carry file and position.
- **API key.** The DeepSeek key is stored in only two places: an owner-only (0600) file in the settings directory, or an
  environment variable; masked when typed in the UI and never echoed back. The key never enters logs, project files,
  MCP/control-channel responses or crash reports. A one-click "clear key and session" command (`ai.clear`) returns
  immediately to the default off state.
- **Off by default and explicit consent.** AI is off by default; first enablement must show a preview of "what will be
  sent" (scenario-summary field list + retrieved standards excerpt scope + target endpoint and model); only after user
  confirmation is consent recorded (provider, endpoint, model, date, send scope). Consent can be revoked at any time; no
  requests are sent afterwards. Changing endpoint or model requires re-confirmation.
- **No automatic execution.** Command suggestions in AI output are just data; execution must be confirmed by the user on
  the command path and goes through normal CommandSpec validation and the undo stack. AI must not modify scenarios, save
  automatically, download kernels automatically or reach services beyond the network boundary; tool calls are limited to
  "read-only retrieval" operations.
- **Audit and cleanup.** Locally record AI request metadata (time, provider, model, token counts, result status, cited
  standards ids), without keys or full prompt text; records are viewable and clearable. Standards import records are
  likewise clearable, and clearing the index does not delete the user's original files.
- **Licensing and redistribution.** Users are responsible for their standards; the app only records licence flags.
  Documents marked "not redistributable" never enter export packages, corpus repositories or release artefacts. Library
  paths and contents are not written into project files (only hashes and document ids in provenance).

### WASM differences

| Capability | Desktop | WASM | Notes |
|---|---|---|---|
| Compute entry | local or explicit remote backend | HTTPS/WSS backend; bounded offline Worker | shared tasks, no heavy UI-thread computation |
| Control/MCP | local adapters | no raw TCP/stdio server, but calls the same backend commands | browser limitations are not backend limitations |
| Files | native paths or remote artifacts | explicit upload/download and artifact references | client absolute paths are not server paths |
| Background execution | bounded threads/managed worker processes | remote workers or offline Web Worker | do not presume shared memory or universally Send futures |
| Headless rendering | local/backend offscreen task | downloadable backend artifact plus local frontend GPU display | no default continuous-video architecture |
| NAIF kernels | local backend data service | remote backend data service, or prepared bounded Worker data | Web no longer requires analytical fallback |
| Standards library and AI | retain local-first/default-off/explicit-consent policy | only implemented and authorized backend capabilities | no automatic library uploads or browser service keys |
| Panic behaviour | unwind + fallback | abort | WASM therefore relies more on static checks and tests |

This table is a deployment contract, not a claim that Web entry points, backends or persistent tasks are implemented. Share Rust science, input snapshots and validated tolerances rather than promising unverified cross-hardware bitwise equality. Current wasm checking covers only render/UI crates; browser startup, service calls, CORS, Workers, reconnection and quotas need separate acceptance.

## Bilingual documentation, versioning and fonts

- **Chinese is the working language, English the release language.** Root documents and `docs/` are mainly Simplified
  Chinese for the owner; public submission and release require an English formal version: `docs/en/` mirror, human
  review, glossary and fixed reviewers, with CI checking both sets exist and status lines/Revision history stay in sync.
  Machine translation is a draft only and must not be published directly.
- **Single version source.** `[workspace.package] version` in the workspace root Cargo.toml is the only version source;
  `cargo xtask version` prints it, `cargo xtask version set X.Y.Z[-pre]` changes it; About, `--version` and release
  builds all read it. Release flow: bump on main → push to the release branch → CI builds signed artifacts for all
  platforms → create/update a draft GitHub Release (named like `STKCraft v<version>`, RCs use `X.Y.Z-rc.N`), which a
  maintainer publishes.
- **Changelog.** Commit CHANGELOG.md for every verified internal iteration; release notes are generated from merged PRs plus the parity delta from
  `git diff v<prev> v<this> -- docs/parity-checklist.md`; the progress log uses `docs/progress.d/` fragments
  (RFC-0017). Hand-written or machine-translated release notes are forbidden.
- **Artifacts and identifiers.** Artifact naming `<app>-<version>-<platform>-<arch>.<ext>` + `SHA256SUMS.txt`; app id
  follows ArtCraft rules as `ai.storyteller.<app>` (STKCraft's final id is defined by
  [versioning-and-changelog.md](../versioning-and-changelog.md)), suite bundle `io.stkcraft.app`; file types are
  registered in Info.plist/WiX/MIME.
- **Fonts.** Optional build input `CRAFT_FONTS_DIR` from `storytold/craft-fonts`, not a Cargo dependency; the manifest
  records family/style/file/scripts/licence/SHA-256/pinned source, licence OFL-1.1; no font files in this repository,
  fallback to system fonts; CJK comes from the optional Simplified Chinese manifest.
- **Unified format and code style.** Documents use the uniform status line, Revision history, quantified tables and
  relative links; code formatting is `rustfmt max_width=150`, `use_small_heuristics=Max`, clippy allows unwrap in
  tests and forbids clock APIs that trap on WASM. Details in [documentation.md](../documentation.md) and
  [typography-and-style.md](../typography-and-style.md).

## Formal layer (Lean 4 / mathlib4, M17)

Mathematics has two layers with different jobs: **runtime numerical implementations** in pure-Rust `stkcraft-mathlib`
(executable, publishable, MIT OR Apache-2.0); **formal definitions and proofs** in `formal/`'s `stkcraft-formal` (a
Lean 4 package depending on a pinned mathlib4 commit). The formal layer is not a numerical library and does not enter the
product.

| Item | Content |
|---|---|
| Role | Specification and proof source: rotation/quaternion composition, coordinate-transformation identities, uniqueness of Kepler-equation roots (0≤e<1), geodetic/ellipsoid identities, interval arithmetic, basic properties of numerical methods |
| Scope | V0.1.0 covers only **10–15 core identities**; does not claim to prove the full SGP4/HPOP algorithms |
| Dependencies | Lean 4 toolchain (Apache-2.0, elan/lake) + mathlib4 (Apache-2.0, pinned commit); not Cargo dependencies, not linked into the product |
| Build | mathlib4 caches are GB-scale and builds take minutes to hours; run locally/before release only, not in shared CI |
| Gate | `cargo xtask lean` (owner-run) invokes `lake build` and writes the result into the release checklist; shared CI only checks the `formal/` manifest and FormulaSpec `lean`/`proofStatus` reference consistency |
| Product boundary | The product binary does not link Lean or bundle the toolchain/mathlib4; Lean sources in `formal/` are repository code (not Rust), recorded under the ADR exception |

- **FormulaSpec integration.** Each core formula adds `lean` (project/module/theorem + mathlibRev) and `proofStatus`
  (`proved`/`unproved`/`not-formalizable`); formulas without a formal reference must explicitly say `unproved` or
  `not-formalizable`, never leave it empty to imply proof.
- **Honest boundary.** Formal proof costs far more than implementation; V0.1.0 covers only core identities, while the full
  SGP4/HPOP/access-geometry algorithms still rely on public test vectors and numerical regression; do not claim "all
  formulas formalized".
- **No custom algorithms.** Time policy, coordinate and orbit formulas continue to execute in Rust in
  `time`/`frames`/`astro`; Lean only defines and proves, never participates in runtime computation.
- **Licensing and upgrades.** mathlib4/Lean 4 are Apache-2.0, on the allowlist; record the pinned commit and build results.
  Upgrading mathlib4 requires a separate review and re-running `cargo xtask lean`; the toolchain is never put into release
  artifacts.

Design details are in [formal-methods.md](../formal-methods.md); decisions and alternatives in
[ADR 0007](../adr/0007-mathlib4-lean.md).

## Testing and verification

| Level | Content | Gate |
|---|---|---|
| Unit tests | public behaviour, error paths, boundary input for every crate | CI must pass |
| Property tests | time/unit round trips, frame-conversion inverses, interval algebra, serialization round trips | CI must pass |
| Numerical oracle | SGP4 Vallado public test set, IERS/IAU test values, WGS84 cases, TwoBody analytical solutions | CI must pass |
| CCSDS conformance | NDM-family read/mapping, OEM/OMM, time codes, XML error locations; synthetic samples + equivalent rewrites of official examples | CI must pass (from V0.1.0) |
| NAIF kernel regression | SPK 2/3/9/13, BPC/text PCK, FK/LSK/CK/meta-kernel parsing and state output; SHA-256-pinned fixtures | CI must pass (from V0.1.0) |
| Formula registry | `xtask mathlib`: every public formula has a FormulaSpec, source, test and usedBy; unique ids; generated docs/mathlib.md consistent | CI must pass |
| Skills | `xtask skills`: skills generated from CommandSpecs and object schemas, no drift; all 12 V0.1.0 skills present | CI must pass |
| Knowledge | `xtask knowledge`: knowledge pack rebuildable, versions consistent, entries traceable to registries; retrieval smoke test | CI must pass |
| Time policy | leap-second table-driven: 2016-12-31, 2027-05-19/20, no `23:59:60` after freeze; CCSDS time-code/ADM/TDM/LSK consistency | CI must pass |
| English documentation | `docs/en/` and Chinese documents complete, status lines/Revision history in sync, glossary and human-review records | CI must pass |
| Versioning and changelog | `xtask version` single source; release notes generated from merged PRs + parity delta; artifact naming and `SHA256SUMS.txt` | release gate / CI check |
| Fonts and format | craft-fonts optional input, no committed fonts, manifest/SHA-256/OFL; rustfmt/clippy configuration | CI must pass |
| Suite registration | launcher catalog fields, desktop entries, `.stkcraft` file association, read-only discovery; no auto-install/launch | CI must pass |
| Formal layer (owner-run) | `cargo xtask lean`: `lake build` passes on pinned mathlib4; 10–15 core identities proved; release checklist records the build result | owner-run before release, not in shared CI |
| Formal-manifest consistency | `formal/` manifest matches FormulaSpec `lean`/`proofStatus` references; product binary contains no Lean runtime | CI must pass |
| Standards library | SHA-256, metadata, text extraction, index rebuild, provenance; corrupt PDFs, oversized pages, path traversal, no text layer | CI must pass |
| AI (mock) | provider contract, prompt assembly, citation format, consent gating, offline degradation; no real network access | CI must pass |
| Oracle comparison | CSPICE/nyx black-box owner-run numerical comparison; ANISE as format reference only | not in CI; results recorded in [target-app-parity.md](target-app-parity.md) |
| Access verification | interval boundaries and missed detections vs 1 s brute-force sampling | CI must pass (small corpus) |
| Golden tests | report CSV, OEM output, rendered PNG (small size, tolerance comparison) | CI must pass |
| End-to-end | 9 core gate workflows on Windows/macOS/Linux | must pass before release |
| Fuzzing | project files, TLE, OEM, CSV, NDM/XML, PDF, control-channel JSON, AI response parsing | continuous, corpus committed |
| Performance benchmarks | propagation, access, rendering, loading; record machine and version | recorded every release |
| STK comparison | numerical/behavioural differences, owner runs a licensed STK environment | not in CI; results in [target-app-parity.md](target-app-parity.md) |

- **core gate (V0.1.0 acceptance gates, 9):** ① scenario→satellite→propagation→display (time animation correct);
  ② facility/sensor→access→report/chart; ③ save→reopen→export (values and views identical); ④ agent/CLI/MCP headless
  end-to-end, four channels consistent; ⑤ CCSDS/NAIF interoperability (full NDM family read/write round trips, time codes
  correct; SPK/PCK/FK/LSK/CK/meta load and query correctly; corrupt/over-limit input fails cleanly); ⑥ standards library +
  DeepSeek (import user standards → index/hash/version correct → assistant answers citing document id and hash; clear
  degradation without key/offline; AI does not auto-execute commands); ⑦ project format + formulas + knowledge/skills
  (STK `.sc` import gives a per-item fidelity report; `.stkcraft` round trips; every mathlib formula has source/test/
  use site; every object skill matches CommandSpec, AI can answer with citations); ⑧ time policy + bilingual docs +
  versioning/changelog + fonts/format + suite registration (tests before/after 2027-05-20, no `23:59:60`; English formal
  docs complete and human-reviewed; release notes generated from merged PRs with parity delta, a committed CHANGELOG.md for every internal iteration; fonts from craft-fonts, no committed fonts, format checks pass; launcher catalog/desktop entries/file-type
  registration pass); ⑨ formal layer (`stkcraft-formal` passes `lake build` on pinned mathlib4; 10–15 core identities
  proved; core FormulaSpecs have a `lean` reference or explicit `unproved`; product binary contains no Lean runtime;
  release checklist records proof build results). V0.1.0 is released only when 9/9 pass on Windows/macOS/Linux; FreeBSD and
  Web are not in the acceptance gates.
- **New dual-client acceptance:** the historical core gate above does not establish Web/backend acceptance. Before delivering shared compute capability, run the browser and standalone checks in the [runtime contract](runtime-and-data-services.md). FreeBSD support remains separately verified.
- **Command consistency tests:** every command has at least one test on the UI path and one on the `engine.execute` JSON
  path; parameter-schema round trips (defaults, units, enums) stay stable.
- **Performance definitions:** benchmarks must state machine, load, build type and before/after comparison; unmeasured
  numbers are always labelled `target` or `estimated` in this document set.
- **CCSDS conformance suite:** every NDM type has positive, boundary and negative cases; all messages are self-made and
  official examples are only equivalently rewritten, never copied; errors must locate line/column/element path.
  Conformance levels and the adoption matrix are in [ccsds-parity.md](ccsds-parity.md).
- **Kernel regression:** public NAIF kernels are trimmed into small fixtures (in the corpus repository, SHA-256 pinned,
  not in the main repository), covering Types 2/3/9/13, cross-segment boundaries, time out-of-range, corrupt DAF and wrong
  byte order; read results are compared with owner-run CSPICE records.
- **Oracle relationship:** CSPICE/nyx are owner-run black-box comparisons only, not in CI; nyx is AGPL-3.0, its source is
  not read; CSPICE is not linked or bundled; comparison results and licence constraints are recorded in
  [target-app-parity.md](target-app-parity.md) and [gaps.md](gaps.md).
- **Standards-library tests:** importing the same file twice yields the same SHA-256; the index can be fully rebuilt after
  deletion; metadata and provenance round trip; corrupt PDFs, no text layer, path traversal and decompression bombs are
  rejected without panic.
- **AI tests:** mock provider covers streaming/non-streaming, timeout, rate limit, error codes and offline degradation;
  prompt assembly and citation format are compared against fixed snapshots; when consent is off, assert zero network
  requests; real API tests run only in the owner environment, not in CI.
- **Performance targets (target):** first index of 1,000 documents < 120 s, retrieval P95 < 100 ms, AI first token < 5 s
  (network-dependent); memory peaks and loading benchmarks are in [hardware-parity.md](hardware-parity.md).
- **Generated-artifact gates:** `cargo xtask mathlib`, `xtask skills`, `xtask knowledge` are part of CI; any formula/
  object/command change must update the registry and generated artifacts, or CI fails.
- **Leap-second boundary tests:** 2016-12-31 historical leap second, 2027-05-19/20 freeze boundary, no `23:59:60` after
  the freeze; CCSDS time codes/ADM/TDM/NAIF LSK use the same table.
- **Bilingual release gate:** Chinese working documents and `docs/en/` formal documents must both exist, status lines and
  Revision history in sync, English human-reviewed; CI checks completeness only and does not treat machine translation as
  review.
- **Versioning and changelog gate:** version comes only from the workspace Cargo.toml; release notes come from merged PRs +
  parity delta; each internal iteration requires a committed CHANGELOG.md; unreviewed machine translation must not be published.
- **Fonts and suite gate:** craft-fonts is an optional input and the repository has no font files; launcher catalog/desktop
  entries/file-type registration checks pass, and no other app is auto-installed or launched.
- **Formal gate:** `cargo xtask lean` is a **pre-release owner-run** gate, not in shared CI (house rule 11; the mathlib4
  build cost is unsuitable for every PR). CI only checks the `formal/` manifest, pinned commit and FormulaSpec reference
  consistency; the product build does not link Lean, and the release checklist records proof build results.
- **Formal honesty:** only identities with `proofStatus=proved` may be called "formally proved" in docs/reports;
  `unproved`/`not-formalizable` must keep their status; never use phrases such as "proved the core algorithm".
- **Coverage target:** L0/L1 line coverage ≥ 70% (target); hostile-input tests for parsers and security-critical paths must
  not be reduced.

## Correspondence with STK objects/models

### STK versions and sales packaging (fact baseline, 2026-11)

- Latest version **STK 13.1.0** (released 2026-03-05, Ansys 2026 R1), Help last updated 2026-09; previous **13.0**
  (2025-08-08, Ansys 2025 R2), maintenance release **13.0.1** (2025-11-14, does not listen on Connect by default after
  installation). This document's Target is 13.1.0 (2026 R1 baseline).
- Since **12.3** (2021-10-20), sales packaging is **STK Pro / STK Premium (Air) / STK Premium (Space) / STK Enterprise**;
  "Professional" and "Integration" are pre-12.3 terms, and Integration was once a separate add-on, not a current SKU.
- The public object model has **no Submarine class**; underwater platforms are approximated with Ship/GroundVehicle or
  external ephemerides. There is no module named "STK Search" or "STK ConOps" — ConOps is an analysis concept, not a
  module name.
- STK's available child objects include Antenna, Sensor, Receiver, Transmitter, Radar and Attitude Coverage, whose
  availability is judged by parent/grandparent objects.
- A scenario is saved as a **directory**: `.sc` main file + one file per object (satellites use `.sa`) + workspace Excel
  Workbook. `.vdf` is **Visual Data File** (a packaging container for STK Viewer, possibly encrypted/Viewer-restricted);
  `.vd` is **Vector Data File** (a vector data table). They are different and not interchangeable.
- Connect default TCP port **5001**; since 13.0.1 it does not listen by default and Allow Connect must be checked in
  Preferences ▸ Connect; 13.1 adds TLS/authentication-related options (AllowExternalConnect, ConnectTls*, etc.).
- **PySTK** (PyPI `ansys-stk`, import name `ansys.stk`) **0.3.0, MIT**, Python ≥ 3.10, Windows/Linux, default Windows
  automation, optional gRPC; runtime still requires a valid STK licence. **STK Engine** supports Windows and Linux; the
  desktop product is still Windows.

The table below is used for benchmarking and scope control. "Support level" is the V0.1.0 target, not the current state;
unlisted STK modules are treated as "not supported".

| STK object/module | STKCraft type/status | V0.1.0 support level |
|---|---|---|
| Scenario | `Scenario` document object | supported (target): time, units, object tree, views |
| Satellite | `Satellite` object + propagator | supported (target): elements/Cartesian/TLE, TwoBody/J2/J4/SGP4/HPOP |
| Facility | `Facility` object | supported (target): geodetic coordinates, topocentric frame |
| Target | `Target` object | supported (target) |
| AreaTarget | `AreaTarget` object | partial (target): boundary and point-in-polygon, no coverage |
| Planet | `Planet` object + `ephem` ephemerides | supported (target): Moon, Sun, eight planets; authoritative states require locked NAIF data with body-center coverage |
| Star | `Star` object | supported (target) |
| Sensor | `Sensor` child object | supported (target): cone/rectangle, fixed/tracking; Antenna/Receiver/Transmitter/Radar not in V0.1.0 |
| Access | `access` calculation object | supported (target): elevation/azimuth/range/range rate/line of sight/solar/illumination/time window |
| Report & Graph | `report` reports and charts | partial (target): preset object/orbit/access reports, TXT/CSV, SVG/PNG charts |
| 3D Graphics window | `render` 3D view | partial (target): Earth/orbits/ground tracks/sensors/access/camera |
| 2D Graphics window | `render` 2D map | partial (target): equirectangular/Mercator |
| Astrogator (maneuvers, target solving) | — | planned (V0.3, Astrogator-lite) |
| Coverage (coverage, FOM) | — | planned (V0.2) |
| RF/communications, Radar | — | planned (V0.4) |
| EOIR | — | planned (V0.5) |
| Missile (MTK) | — | planned (V0.5); ConOps is an analysis concept, not a module |
| AdvCAT / rendezvous and conjunction | — | planned (V0.5) |
| OD (orbit determination) | — | planned (V0.5); ODTK is a separate product, not an STK module |
| Chains | — | planned (after V0.5) |
| Scheduler | — | planned (after V0.5) |
| Connect / COM / STK Engine | control channel + CLI + MCP | Connect is not replicated (default 5001, off by default since 13.0.1, TLS/auth options in 13.1); a Connect command-subset compatibility layer is evaluated in V0.6; COM/STK Engine explicitly not done |
| Python API (PySTK `ansys-stk` 0.3.0, MIT) | — | not implemented; runtime still requires an STK licence; agent path uses MCP/CLI (V0.1.0) |
| SPICE/NAIF kernels (SPK/BPC/PCK/FK/LSK/CK/meta-kernel) | `ephem::kernel` (in-house read-only) | supported (target): SPK 2/3/9/13, BPC/text PCK, FK/LSK/CK/meta-kernel; no DSK (evaluated before V1.0) |
| Terrain / imagery library | — | planned (evaluated after V0.6.0) |
| 3D model import (glTF) | — | planned (evaluated before V1.0.0) |
| `.vdf` (Visual Data File) | — | not supported (recognized only, V0.2.0 evaluation) |
| `.vd` (Vector Data File) | `formats` (V0.2.0 planned) | not supported (V0.2.0 plans import/export) |
| `.sc` scenario folder (`.sc` + per-object `.sa` etc. + Workbook) | `formats` read-only import | read-only support (target): directory sniffing, object tree/time/properties/derivable orbits; unknown-item report; fidelity grades A–D; no write-back |
| Formula library / knowledge pack / object skills (no built-in STK equivalent) | `mathlib` + `knowledge` | supported (target): C15/C16; AI consumes read-only and does not auto-execute |
| CCSDS NDM family (OPM/OMM/OEM/OCM/ADM/TDM/NDM-XML/time codes) | `formats::ccsds` | supported (target): full-family read/write + CDM/RDM/PRM read-only in V0.1.0 |
| User standards library + AI assistant (no built-in STK equivalent) | `standards` + `ai` | supported (target): C13/C14; off by default, AI does not auto-execute |
| Formal proofs (no STK equivalent) | `formal/` (`stkcraft-formal`, Lean 4 + mathlib4) | supported (target): M17; development-time proofs, not in the product runtime |

Under the project's unified definitions, V0.1.0 has **feature breadth about 17% (about 90 / 540 items; STK-equivalent items
about 60 / 540 ≈11%)**, **readiness about 30% (weighted 30.1)**, mainstream practitioners about 24%, essentials users about
40%; this section's table is one structural source for those numbers; the full method is in
[target-app-parity.md](target-app-parity.md) and [parity-checklist.md](parity-checklist.md).

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-09 | major | Require applicable Blue Book scientific exchange, remove default custom binary/Protobuf science formats, retain NAIF originals and include OCM |
| 2026-11-09 | major | Add shared compute backends and mandatory NAIF services for both clients; supersede optional-kernel/default-analytical and no-Web-kernel assumptions; interfaces/deployments remain proposed |
| 2026-11-09 | minor | Align active owner version/changelog policy and foundation-first current-state boundaries; preserve earlier design records |
| 2026-11-08 | minor | Added M17 formal layer (`stkcraft-formal`, Lean 4 + pinned mathlib4, not linked, not in runtime, owner-run `cargo xtask lean` before release); M0–M17, 9 acceptance gates; numbers updated to 1,260–1,950 / 3,840–5,890, numerics 35%, readiness 30.1 |
| 2026-11-08 | minor | Added C18 time policy (CGPM-2026 leap-second freeze/table-driven) and C19 ArtCraft suite registration/integration; added the `suite` crate, bilingual documentation/version/font rules, M0–M17 and 9 acceptance gates; numbers updated to 1,260–1,950 / 3,840–5,890, 30.1/24/40 |
| 2026-11-08 | minor | Scope update: added C15 mathlib, C16 knowledge/skills, C17 read-only STK project import; added `mathlib`/`knowledge` crates and data flow; that round's numbers were superseded by the fifth round |
| 2026-11-08 | minor | Scope update: C11–C14 entered V0.1.0 (full CCSDS family, NAIF/SPICE kernels, user standards library, DeepSeek); added `standards`/`ai` crates, data flow, dependencies and security, WASM degradation; that round's numbers were superseded by the fourth round |
| 2026-11-08 | minor | Review revision: CCSDS-first (`formats::ccsds`), in-house NAIF kernels (`ephem::kernel`), data flow and dependency licensing, parsing limits, conformance tests, STK 13.1.0 fact corrections |
| 2026-11-08 | major | Initial version: V0.1.0 design-baseline architecture, layered crates, data model, time/coordinates, propagation, access, rendering, files, commands, security, tests and STK correspondence |
