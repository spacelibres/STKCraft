# STKCraft project unification plan

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** owner-approved foundation-first sequence

This plan follows repository code, the Cargo dependency graph and git history inspected on 2026-11-09. The owner approved unifying foundations before expanding features. It supersedes claims that implementation is zero, that completing M0–M17 implies release readiness, and that feature counts alone should advance intermediate versions. Existing targets, gap identifiers and historical records remain traceable. Percentages, performance and accuracy without new measurements remain `unverified`.


**Active design alignment:** [design-realignment.md](design-realignment.md) records A01–A12 corrections and implementation handoff. Preserve approved scope and foundation-first order; historical full-conformance labels, format mappings and browser limits cannot override the scientific-exchange/runtime contracts. This chat refines documentation; parallel source changes remain independently reviewed and verified.

See the [six-module integration standard and work plan](module-assembly.md) for cross-repository ownership, interfaces, prerequisites and acceptance by work ID.

## 1. Product boundary and tradeoffs

The owner further requires scientific exchange for every model to use applicable CCSDS Blue Books and official schemas, withdrawing default custom Protobuf/DYN science formats while preserving native NAIF originals. Record unmapped models as standards gaps without conformance claims. See [scientific exchange](scientific-data-exchange.md) for revisions, propagation/interpolation distinctions and both clients. This design constraint does not mark unverified capabilities complete.

On 2026-11-09 the owner additionally confirmed that Web and standalone clients must share a compute-backend contract: heavy tasks leave the frontend, which owns interaction and simulation-result display, with NAIF as required foundation data. This direction is incorporated into the [main architecture](architecture.md) and [application runtime contract](runtime-and-data-services.md). Services/protocols remain proposed, not implemented. The foundation-first sequence remains in force; section 7 defines integration and acceptance.

The product connects celestial navigation, satellite/spacecraft modelling, orbit design, analysis and planning in one mission system. The Milky Way, Solar System, planets and natural satellites share a navigation hierarchy. Catalog membership does not imply usable gravitational parameters, attitude or mission ephemerides.

| Keep | Consolidate or migrate | Retire or defer |
|---|---|---|
| Existing Rust mathematics, time, frame, propagation and access implementations with independent reference tests | Distinct celestial identity, dynamical host, coordinate origin and viewing focus, queried consistently | Per-view positions, propagation fallbacks and host decisions |
| `ephem::universe` hierarchy and `render::universe` GPU pipeline | Engine-owned mission states at one epoch, consumed by rendering, reporting and access | Independent legacy software 3D code (removed in 0.1.18) |
| Native/WASM, CLI/control/MCP, read-only STK/CCSDS/SPICE inputs | Generate UI/knowledge/interface descriptions from commands; do not preserve faulty legacy code solely for compatibility | Scenario edits bypassing commands; treating schematic galaxy artwork as dynamics |
| Local user `assets/user/milky_way.png`, black galactic exterior and Sun-colored marker | Explicit provenance and accuracy for schematic display versus physical states | Fabricated ephemerides and name lists presented as positioned objects |
| AI off by default, read-only libraries, confirmation for suggested commands | Service interfaces between optional AI implementations and the engine | Expanding AI, Coverage, RF/Radar, EOIR or OD before foundation acceptance |

Inner/outer Solar System are camera-range presets or catalog groups, never separate systems, physical states or propagation rules. Galactic navigation remains explicitly schematic when measured states are unavailable; near-Earth states do not acquire light-year translations.

## 2. Confirmed problems and evidence

This is a repository structure and documentation consistency audit, not numerical certification of every algorithm.

| ID | Source evidence | Decision |
|---|---|---|
| G01 | Original `version()` in `xtask/src/main.rs` only printed; invalid set/bump succeeded | Implement real increments and changelog checks this iteration, with regressions first reproducing the old behavior |
| G02 | Root roadmap says complete, gaps say implementation zero, English statements differ | Correct current phase; retain historical rows for evidence-based reassessment, without inventing 218 closed gaps |
| G03 | Original layer checker skipped wrong paths and incomplete registrations | **Fixed in 0.1.7:** 21 real workspace packages, all declaration kinds/targets and renamed dependencies; failing reverse-edge fixtures |
| G04 | Engine directly constructed upper-layer HTTP providers | **Fixed in 0.1.7:** L3 ai-api contracts, injected L4 implementations, native application wiring and moved HTTP integration tests |
| G05 | `Engine::scene_states` primarily supplies kernel overrides; `WorldSnapshot::build` still calls Scenario propagation and rebases/falls back | Shared display exists, shared business-state service is incomplete; consolidate in P1 |
| G06 | Body, BodyId, BodyCatalog, UniverseNode and three-value scenario::CentralBody coexist; ObjectState also has parent_body | Distinguish compatibility enums, stable identities, navigation nodes and physical capabilities; replace implicit conversions gradually |
| G07 | The original render root was approximately 3,708 lines and combined software 3D and 2D; engine and UI roots were also large | 0.1.18 removes the separate software 3D path; continue splitting responsibilities, without treating line count as a quality score |
| G08 | CI omitted WASM/skills and docs checks only establish counterpart presence | **0.1.7 corrected existing gates:** actual WASM compilation and generated knowledge/skills drift in CI; STK oracle and semantic document review remain separate |
| G09 | Version policy prohibits CHANGELOG while mathlib/knowledge require it | Commit version and bilingual changelog for every verified internal iteration; publication approval stays separate |

## 3. Module ownership

This is the intended dependency contract; G03/G04 were fixed in 0.1.7; remaining business migrations retain separate acceptance.

| Layer | Crates and interfaces | Keep and adjust |
|---|---|---|
| L0 | math: algebra; time: TAI/calendar; frames: transformations | Preserve algorithms/reference vectors; callers do not implement alternate physical rotations or calendars |
| L0 | ephem: identity, physical parameters, ephemeris/attitude, quality/source; astro: host-relative propagation | Separate catalog, capability and states; explicit epoch/frame/origin/km/km/s; unavailable is an error/state |
| L0 | mathlib: sourced/tested/used formula registry | Retain registry and Lean references; internal increments do not imply new accuracy or proofs |
| L1 | scenario: persistent mission objects/hosts/units/settings; access: constraints and intervals | Separate compatibility mappings from runtime identity; access consumes common state queries |
| L2 | render: camera/LOD/grid/depth/picking/primitives; report: result formatting | Move business propagation/fallback out of rendering; GUI and PNG share states, primitives and labels |
| L2 | knowledge: generated read-only command/schema/formula/document pack | No parallel handwritten capability catalog; executable drift checks |
| L3 | ai-api: AI service contracts; formats: bounded boundary parsing; standards: local read-only material/provenance; engine: commands/session orchestration | Separate command domains and state services; test migrations independently from algorithms; remove upper-layer provider dependencies |
| L4 | automation: protocol adapters; ai: optional retrieval/inference/providers; suite capabilities retain their boundary | Assemble services above the engine; do not bypass command confirmation or launch other applications automatically |
| L5 / apps | ui-egui: interaction/presentation; stkcraft/stkcraft-cli: composition roots | Scenario changes through commands; no entry-point-specific mission algorithms |
| Tooling | xtask/formal/packaging | Separate from mission runtime; accurately label Lean/signing/device checks as owner-run |

## 4. Common state contract

The P1 service is a target design, not a completed migration. Each state must identify object, dynamical host, absolute TAI epoch, frame, origin, position/velocity, units, source and quality. Structural nodes do not automatically acquire mass, inertia or a propagator.

Order: read scenario, resolve epoch/host, choose explicit kernel/analytic/propagation source, transform through frames, emit mission state, then consume it in rendering/access/reports. Cache keys include object, epoch, model parameters, kernel version, EOP and frame/origin, rather than only object name or camera scale.

- Changing focus does not change mission host, units or saved orbit.
- Missing selected kernel states stay unavailable rather than silently switching propagators.
- Preserve inertial/body-fixed labels and transform once; origin translation and axis rotation are distinct.
- Surface objects inherit body attitude; sensors inherit parent states; natural satellites and spacecraft share host semantics.
- Reject analyses with unsupported physical capability instead of substituting zero coordinates, default mass or image scale.

## 5. Dependency order and acceptance

Break each row into verified internal iterations, each with PATCH and changelog. Intermediate-version acceptance depends on evidence rather than commit counts.

| Phase | Scope | Acceptance | Blocks |
|---|---|---|---|
| P0a governance, 0.1.6 | versioning tool, policies, changelogs, entry documents, this plan | Real version mutation; regressions for missing records, bad arguments, downgrade, overflow and failed lock refresh; bilingual version/date agreement; consistent current-state statements | All subsequent commits |
| P0b executable gates and dependency inversion | xtask, engine/AI assembly, workspace manifests | Complete workspace/target/build/dev graph checking with failing reverse-dependency fixtures; no engine dependency on L4 provider implementations; real WASM/skills/parity checks or explicit unavailable gates | P1 and intermediate-version review |
| P1a identity and host | ephem catalogs/bodies/universe, scenario, formats | Unique IDs, acyclic hierarchy, separate host/focus/origin; reject old schemas without modifying files; unsupported capability rejected | P1b, multibody spacecraft missions |
| P1b state service | engine state entry, scenario propagation, WorldSnapshot, access/report | Same object/TAI/frame/origin gives matching inputs in CLI/control/GUI/PNG/reports/access; independent tests for kernel coverage/failure, explicit source selection and moon host chains | P2 and planning |
| P1b/P3 scientific exchange | existing formats::ccsds/XML paths and state inputs | Pin clauses/schema/options for the messages actually used; distinguish valid, unsupported, unready and lossy conversions; retain the approved family/direction scope | Scientific import/export and planning built on these paths |
| P2 command/display consolidation | engine domains, UI panels, knowledge pack, legacy consumers | Same commands agree across interfaces; retain 2D before removing old 3D production calls; navigation never changes mission data; actual GPU/PNG verification | Stable external workflows |
| P3 satellite/spacecraft planning loop | initial conditions, mission segments, maneuvers, constraints, persistence/replay/reporting | Reproducible modelling-to-propagation-to-constraints-to-display-to-reopen/export loop; reference scenarios before additional models | Next feature scope |
| P4 expansion | Coverage/Calculation Objects, deeper Astrogator, RF/Radar, EOIR, OD | Separate design, data contract and public-reference acceptance per capability; owner prioritizes | No advance promises of versions or completion percentages |

Numerical gates use public vectors or independent calculations. GUI gates inspect real images. File gates cover hostile input and migrations. Automation gates compare entry points. Local CI does not replace cross-platform, accuracy, signing or release acceptance.

## 6. Documentation sources of truth

| Source | Purpose | Update rule |
|---|---|---|
| Root Cargo.toml | Current product version | Tool-controlled; crates inherit, Cargo updates lock |
| CHANGELOG.md and docs/en/CHANGELOG.md | Per-iteration changes, validation and limits | Same commit as code/version; label retrospective records |
| ROADMAP.md and this plan | Phase, dependency order, decisions and acceptance | Evidence-based, not inferred from checked-off historical tasks |
| architecture and ADRs | Contracts, known deviations and rationale | Distinguish proposed, implemented and verified; avoid duplicated policy |
| gaps and parity documents | Stable gap IDs and evidence | Original 218 rows await reassessment; completion requires references, never bulk done |
| Commands/schema/mathlib/knowledge | Capability and interface definitions | Generate from code rather than parallel handwritten catalogs |
| progress.d | Parallel progress inputs | Not a substitute for changelogs; unavailable joiners are not described as working |
| releasing | Publication, signing, artifacts and human approval | Internal PATCH creates no tag/Release; human-reviewed external notes summarize verified records |

Chinese and English retain the same states, limitations and dates. See the detailed [design review](design-review.md). Current docs checking proves counterpart presence, not semantic or numerical review. See [versioning-and-changelog.md](versioning-and-changelog.md).

## 7. Shared backends and NAIF integration for both clients

Scientific core, local NAIF services, remote distribution and frontend display have distinct ownership. The core may run in a local backend, remote Rust service or validated bounded WASM Worker. Keeping science in the system does not mean computing on the frontend main thread. Compute services and original-data distribution are separate roles.

| Phase | Required contract | Acceptance boundary |
|---|---|---|
| P1b shared scientific state | Fixed time/frame/model/data contexts, NAIF core/task readiness, no silent fallback and reused resolver | Identical inputs/snapshots across access/reports/rendering; reject missing dependencies before solving |
| P2 entry/frontend consolidation | Remove catalog/data ownership from UI/render; LocalClient, nonblocking tasks and common compute API | Offline standalone operation; responsive UI/control during heavy work, without solver-held UI locks |
| P2 remote access for both clients | Headless Rust server composition, HTTPS/WSS adapters and shared commands/tasks/artifacts | Equivalent submissions from both clients, with traceable versions/revisions/provenance and validated numerical tolerances |
| P3 planning and simulation display | Preparation barrier, versioned time chunks, separate playback/science, cancellation and result commit | Stale tasks cannot overwrite current scenarios; display interpolation is not analysis input; seek requests a new window |
| Resources/recovery throughout | Trusted blocks, quotas/offline leases, idempotency, event resumption and explicit persistence capabilities | No duplicate expensive tasks; resynchronize after disconnect; no assumed survival after CLI/browser exit |

Standalone defaults to its packaged local backend. Web defaults to an explicitly configured remote backend, not approximate ephemerides merely because browsers lack raw TCP or a large native filesystem. Offline Worker profiles require separate acceptance; existing wasm crate checking is not complete browser runtime validation.

Scenarios persist selected profiles, source bindings and snapshot references. Native schema/I/O currently reside in scenario; add migrations at their actual location without an unrelated whole-format move. Explicit source changes participate in dirty/undo; downloads/progress do not edit scenarios. Camera/playback state changes neither dynamical ownership nor scientific models.

New modules preserve directed layers; command/object descriptions derive from CommandSpec/schema. Deployment, public release and service provisioning retain existing owner approval requirements. This iteration defines contracts without starting remote services, downloading kernels or deleting files. English additions are engineering drafts pending human review.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-09 | major | Require Blue Book scientific exchange, preserve NAIF originals and explicit standards gaps, and withdraw default custom science formats |
| 2026-11-09 | major | Integrate owner-approved shared backends for Web/standalone, heavy-compute/display separation, required NAIF services and phased acceptance; implementations remain proposed |
| 2026-11-09 | major | Owner-approved foundation-first order, repository evidence, ownership, retirement sequence and acceptance; per-iteration changelog governance |
