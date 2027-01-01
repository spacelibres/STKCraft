<h1 align="center">STKCraft</h1>

<p align="center">
  Space mission analysis library and workbench in Rust<br>
  <a href="../../README.md">简体中文</a> · <a href="#mission-workbench">Screenshots</a> · <a href="#architecture">Architecture</a> · <a href="#agents-mcp-and-cli">MCP and CLI</a> · <a href="CHANGELOG.md">Changelog</a>
</p>

[![The 3D Earth view with the International Space Station orbit and the Madrid ground station](../screenshots/en-earth.png)](../screenshots/en-earth.png)

## Mission workbench

**3D scene and layered timeline** · The scene interval, Earth orientation data and station passes share one time axis. The red playhead marks the current instant. Close the floating timeline to see the full orbit.

[![Floating timeline over the globe with separate Earth orientation, Goldstone to ISS and Madrid to ISS tracks](../screenshots/en-timeline.png)](../screenshots/en-timeline.png)

**Constellation members** Select Ground Network in the tree, then check Goldstone and Madrid. The two stations can participate together in access calculations. Select sensors separately.

[![Constellation inspector with two ground stations selected beside the scene tree and Earth orbits](../screenshots/en-constellation.png)](../screenshots/en-constellation.png)

**Multi-hop access** Pin directed line-of-sight tracks in the timeline, enter a name and choose **Save chain**. Pick the longest or shortest remaining window, then use the clock to enable sampling. The blue row shows end-to-end service. The next two rows compare selections at window boundaries and sample times. Red hatching marks a selection displayed after its window expired.

[![Live ISS links in 3D with matching property markers and the selected sampled path on the timeline](../screenshots/en-chain.png)](../screenshots/en-chain.png)

**Web playback** Open an authorized project, select a saved Chain, then compute. Toggle any result lane to change the links on the globe or click a clip to seek. Closing the floating timeline keeps the scene running. This Chinese interface capture uses a local test session.

[![The web workspace showing live ISS relay links above the complete, continuous and 300-second sampled lanes](../screenshots/web-chain.png)](../screenshots/web-chain.png)

**Satellite lighting** Select an Earth satellite and choose the sun icon. Click a sunlight, penumbra or umbra interval to move the 3D view inside that interval. Both captures use the historical ISS sample and DE440s. See [sources and limits](lighting-times.md).

| Desktop · sunlight | Web · umbra |
| :--- | :--- |
| [![ISS orbit and the active sunlight interval](../screenshots/en-lighting.png)](../screenshots/en-lighting.png) | [![The selected umbra interval and the ISS label at the same instant](../screenshots/web-lighting.png)](../screenshots/web-lighting.png) |

**Lighting constraints** Three saved tracks use the same ISS → GPS pair. They select sunlight, penumbra and umbra at the ISS, in that order. This example isolates lighting and leaves line of sight off.

[![Access windows for three lighting conditions in the floating web timeline](../screenshots/web-lighting-access.png)](../screenshots/web-lighting-access.png)

**[Azimuth limits](access-angles.md)** Three tracks use the same historical ISS → GPS sample. From top to bottom the ISS sectors are 90° to 270°, 270° through 0° to 90°, and 320° through 0° to 40°. Selecting a blue interval moves the 3D cursor. These tracks isolate angle tests with Earth obstruction disabled.

[![A selected orbital azimuth window on the shared 3D clock](../screenshots/web-angles.png)](../screenshots/web-angles.png)

**[Endpoint schedules](access-time.md)** The green track shows four ISS availability windows. Removing GPS downtime leaves eight yellow segments. Five last at least 30 minutes and appear in blue. The selected clip sets the 3D clock to minute 46. This demonstration uses synthetic schedules, zero Earth orientation corrections and no Earth obstruction test.

[![Endpoint schedules and duration filters on the 3D timeline](../screenshots/web-access-time.png)](../screenshots/web-access-time.png)

<details>
<summary>Export a selected timeline lane as an STK interval list</summary>

The download icon above the table exports all five blue windows in UTCG. Import the same `.int` file in the desktop Access panel as an inclusion or exclusion list. See [interval clocks](access-time.md#stk-interval-files).

[![Selected interval download, event bounds and the 3D clock](../screenshots/web-intervals.png)](../screenshots/web-intervals.png)

</details>

| Ground tracks | Saturn system |
| :--- | :--- |
| [![Satellite ground tracks and station locations on a world map](../screenshots/en-ground-track.png)](../screenshots/en-ground-track.png) | [![Saturn, its rings and the orbits of several moons](../screenshots/en-saturn.png)](../screenshots/en-saturn.png) |
| **Access analysis** | **Orbit report** |
| [![Goldstone to ISS constraints, window times and durations](../screenshots/en-access.png)](../screenshots/en-access.png) | [![ISS orbit preview showing ICRF coordinates in kilometres against elapsed TAI minutes](../screenshots/en-orbit-report.png)](../screenshots/en-orbit-report.png) |

West and East are synthetic ground stations at 30° N, height 0 km, at 10° E and 11° E respectively. The example runs from 96 to 210 TAI minutes after the epoch, starting when both relays are available to show a handover. The shortest policy switches once and the longest never switches. Both cover the same duration. Reconnecting after a gap does not count as a handover.

The 300-second step makes the sampling effect visible. Choose **Include path boundaries** beside the step to increase the sample count from 23 to 27. Both missed coverage and expired display fall to zero in this example. The orbital model and the one-second link solver tolerance are unchanged.

Select any image for the full resolution. These desktop and web captures use historical orbital elements. The constellation, chain, lighting and azimuth views use zero default Earth orientation parameters. Other captures use IERS Bulletin A predictions. Mission accuracy and agreement with Ansys STK still require independent measurements. [Image credits](../../ATTRIBUTION.md#readme-screenshots)

### Integration and versions

Each component integrates through pull requests into its own `main`. Start development and integration from `main` and pin dependency versions and evidence using the [assembly plan](module-assembly.md). Check that the commits landed before retiring review branches. See [versioning and rollback](versioning-and-changelog.md).

[Project plan](project-plan.md) · [Design review](design-realignment.md) · [Scientific exchange](scientific-data-exchange.md) · [Shared backends](runtime-and-data-services.md) · [Documentation](#design-documentation-index)

> [!IMPORTANT]
> STKCraft is consolidating its foundations. The tables and percentages below describe design targets. Consult the [changelog](CHANGELOG.md) for verified work. Desktop and web share the compute interface. Offline web capabilities are assessed separately.

## Why STKCraft

- **We target the workflow, not a screenshot.** The baseline is **Ansys STK 13.1.0 (2026 R1 baseline)**. STK's value
  is the scenario–orbit–sensor–access–coverage–report loop and verifiable numerical accuracy on critical missions.
  STKCraft rebuilds that loop with the same object model (Scenario, Satellite, Facility, Sensor, Access, …) and proves
  accuracy with public specifications and reproducible tests, rather than claiming "it looks the same".
- **Full CCSDS, pluggable standards.** V0.1.0 delivers full CCSDS NDM-family read/write, time codes, NAIF/SPICE
  kernels and a **user standards library**: import your own standards/specification material, then use it as
  validation evidence and an AI retrieval corpus, with reports citing document id, version and hash. STK's `.sc` is
  a closed scenario folder; V0.1.0 only does experimental read-only import, and failures must fail cleanly.
- **Cross-platform.** The STK desktop runs only on Windows; STKCraft runs natively on macOS, Windows, Linux and
  FreeBSD, and the same engine compiles to WASM for viewing scenarios in a browser.
- **Designed for agents.** Every user-visible action is a `CommandSpec`: menus, shortcuts, the command line, CLI,
  control channel and MCP all use the same command table. An agent can create scenarios, propagate orbits, compute
  access, export reports and take screenshots to verify, entirely headless.
- **Project-format interoperability.** V0.1.0 reads STK `.sc` scenario folders read-only (object tree/time/
  properties/derivable orbits, with unknown items reported item by item); the native project format is our own
  `.stkcraft`. CCSDS has no project/engineering standard, only message and packaging standards (NDM / XFDU), and we
  adopt and document them accordingly.
- **Auditable formulas, a system AI can read.** Every formula in `stkcraft-mathlib` has a source (book/paper/
  standard: section, page, DOI), assumptions, units, tests and used_by; core identities are also formally proved in
  **mathlib4/Lean 4** (`stkcraft-formal`, Apache-2.0, proof layer only, not in the product); `knowledge` assembles
  the command catalog, object schemas, formulas and skills into a self-describing knowledge pack that AI reads before
  answering.
- **Model-swappable, offline by default.** DeepSeek is the first provider: RAG Q&A over the standards library and
  scenario context, with citable command suggestions; off by default, requiring explicit API-key configuration and
  consent to the send scope; AI never executes commands automatically.
- **Time policy follows the decision.** The 28th CGPM decided to stop leap seconds from 2027-05-20; STKCraft freezes
  automatically with a versioned table (TAI−UTC = 37 s), writes no custom algorithm, and tests both sides of 2027.
- **Seamless with the ArtCraft suite.** Registers ArtCraft Launcher catalog/desktop entries/file types and can
  interoperate through each app's MCP/control channel and shared craft-libs; Chinese is the working language, and
  formal releases provide complete English documentation.
- **Free and auditable.** MIT OR Apache-2.0, no account, no subscription, no telemetry; clean-room implementation that
  copies none of STK's code, assets, strings or data.

## V0.1.0 core system

V0.1.0 is the **core-system release**: it makes "create scenario—create objects—propagate—access—visualize—report—
save—automate" work, and **in this release completes the full CCSDS family, SPICE kernels, the user standards library,
DeepSeek, mathlib (including the mathlib4/Lean formal layer), knowledge/skills, STK project-format import, the new
leap-second policy, English formal documentation, versioning/font/format consistency and ArtCraft suite registration**;
Astrogator, Coverage, RF and later modules remain for later versions. The full scope is in
[docs/roadmap.md](docs-roadmap.md#v010-core-system-milestones).

| Capability | V0.1.0 delivery |
|---|---|
| Scenario and time | epoch/start/stop/step; UTC/TAI/GPS and leap seconds, minimal TT conversion (TDB in V0.2); **automatic CGPM-2026 leap-second freeze from 2027-05-20 (no new algorithm)**; ISO 8601, UTCG, JD, MJD; play/step/jump/loop |
| Central bodies, frames and ephemerides | Earth/Moon/Sun/planets; ICRF/J2000, ITRF, TOD/MOD, TEME, topocentric NED/ENU, custom frame chains; IERS EOP and IAU 2006/2000A |
| Orbit propagation | TwoBody, J2, J4, SGP4 (TLE), numerical HPOP (J2–J4/8×8 gravity field, drag, solar radiation pressure, Sun-Moon third body); ground tracks |
| Facilities, targets and sensors | Facility, Target, AreaTarget (basic), Sensor (cone/rectangle FOV, fixed/tracking boresight) |
| Access | elevation/azimuth/range/range-rate/line-of-sight/solar-elevation/eclipse/time-window constraints; interval reports and charts; 2D/3D links |
| 3D/2D visualization | Earth, star field, orbits, ground tracks, sensor FOVs, access links, day/night; Earth-fixed/inertial cameras; 2D map and ground tracks |
| Reports and output | object/orbit/access reports (TXT/CSV); time-series charts (SVG/PNG) |
| Files and interoperability | native `.stkcraft` (versioned container, migration, atomic writes); TLE/CSV import; report export; **read-only STK `.sc` scenario-folder import** (unknown-item report, no write-back) |
| mathlib (public library) | `stkcraft-mathlib` (Rust runtime): formula registry id/symbol/source/assumptions/units/tests/used_by; **`stkcraft-formal` (Lean 4 + mathlib4)**: definitions and proofs of core identities, FormulaSpec gains `lean`/`proofStatus`; mathlib4 is a formal layer only, not in the product |
| knowledge + object skills | system knowledge pack (command catalog/object schemas/mathlib/skills); one `skill.json` per object (properties/commands/constraints/examples/formulas), AI reads the pack first |
| Full CCSDS compliance | full NDM-family read/write (OPM/OMM/OEM, AEM/APM/ACM, TDM, NDM/XML), CDM/RDM/PRM read, 301.0-B-4 time codes, conformance suite and negative cases |
| NAIF/SPICE kernels | in-house reading of SPK 2/3/9/13, BPC/text PCK, FK, LSK, CK, meta-kernel; kernel download/verification/attribution |
| User standards library | import PDF/text/XML/KVN/JSON Schema; SHA-256, metadata, full-text index, provenance; local-first, read-only, sends nothing by default |
| Large model (DeepSeek) | RAG Q&A (citing document id/version/hash), command suggestions requiring user confirmation; off by default, offline degradation |
| Automation | command registry; local control channel (token authentication); CLI; MCP server (including skills/knowledge resources); headless computation |
| Time and version compliance | CGPM-2026 leap-second freeze, table-driven, boundary tests; single version source + release branch + release notes generated from merged PRs (a committed CHANGELOG for every internal iteration) |
| English formal documentation | Chinese working documents + `docs/en/` English mirror, human review before release, CI checks both sets |
| Fonts and unified format | optional craft-fonts input (OFL, no committed fonts), sizes/monospaced digits/icons/brand colours, document and code format (rustfmt/clippy) |
| ArtCraft suite | launcher catalog/desktop entries/file-type registration; read-only discovery and user-triggered cross-app calls (MCP/control channel), deepened in V0.2 |

**Not in V0.1.0**: Astrogator (maneuvers/target solving), Coverage, RF/communications and Radar, EOIR, Missile,
rendezvous and conjunction, OD orbit determination, full Chains support, STK Engine/COM/Python API, terrain/imagery libraries,
plugin SDK, STK Connect compatibility, full localization (DSK shape kernels also remain later). The version ladder is
in [docs/roadmap.md](docs-roadmap.md#version-ladder).

## Parity numbers (target)

This table is a **design-phase target**, not a measurement. After V0.1.0 delivery it is replaced with measurements and
the method recorded in [docs/target-app-parity.md](target-app-parity.md).

| Metric | V0.1.0 target | Definition |
|---|---:|---|
| Feature breadth (STK menu/command catalog hit rate) | **≈ 17%** (≈ 90 / 540 items; STK-equivalent items 60/540 ≈11%) | black-box STK catalog; estimated from public docs before M0 |
| Readiness (ready for real work) | **≈ 30%** (30.1) | ten weighted dimensions, [method](target-app-parity.md) |
| Mainstream practitioner (mission analyst) | **≈ 24%** | core workflow depth × interaction/numerics/file-exchange discounts |
| Essentials user | **≈ 40%** | core features ≈ 55% × startup/discoverability/opening-others'-files discounts |
| V0.1.0 remaining | **1,260–1,950 agent-hours** | 70% parallelizable → about 395–610 wall-clock hours |
| Full parity remaining | **3,840–5,890 agent-hours** | about 65% parallelizable → about 1,200–1,840 wall-clock hours |

Why about one third: STK's Astrogator, coverage, RF/radar, EOIR, missile and OD account for about 32% of weighted
features, and V0.1.0 deliberately omits them; but CCSDS/SPICE/standards library/AI/mathlib/knowledge, the new
leap-second policy, English formal documentation and suite integration make the verifiable surface of the core system
much larger. Making the core loop solid is more valuable than demoing 20 modules.

## Architecture

Pure Rust, layered crates, replaceable UI:

```text
L0  math / time / frames / ephem / astro    math foundations, time, coordinates, ephemerides (incl. SPICE kernels), orbital mechanics
L0/L1 mathlib                                formula registry (source/assumptions/units/tests/used_by)
     formal (Lean 4 + mathlib4)              definitions and proofs of core identities (not in the product binary)
L1  scenario / access                        object model, constraints and access intervals
L2  render / report                          3D/2D rendering, reports and charts
L2/L3 knowledge                              system knowledge pack, object skills, retrieval
L3  formats (CCSDS NDM) / standards / engine standards messages, user standards library, project files, command registry
L4  automation / mcp / ai / suite            control channel, CLI, MCP, DeepSeek/RAG, launcher/cross-app
L5  ui-egui                                  egui shell (replaceable)
    apps                                     stkcraft / stkcraft-cli / stkcraft-web
```

Layering is enforced by `cargo xtask layers`; nothing below L5 depends on egui. The full design is in
[docs/architecture.md](architecture.md).

## Agents, MCP and CLI

One command registry, three channels:

- **Control channel**: `stkcraft --control PORT`, JSON-lines, loopback only + token authentication. Protocol in
  [docs/control-protocol.md](../control-protocol.md).
- **CLI**: `stkcraft-cli run --script ...`, `info`, `export`, `report`, `convert`, `mcp`. See
  [docs/cli.md](../cli.md).
- Start the local [MCP server](mcp.md) with `stkcraft-cli mcp --read-only --project mission.stkcraft`. Other Rust projects can call `stkcraft_mcp::serve` directly. The [`$stkcraft` skill](../../.agents/skills/stkcraft/SKILL.md) covers input checks, track recomputation and report verification.

Example (design target, implemented in V0.1.0):

```json
{"id":1,"token":"<token>","method":"scenario.new","params":{"name":"demo","start":"2026-01-01T00:00:00Z","stop":"2026-01-08T00:00:00Z"}}
{"id":2,"token":"<token>","method":"object.create","params":{"type":"satellite","name":"Sat1","props":{"propagator":"SGP4","tle":["1 25544U ...","2 25544 ..."]}}}
{"id":3,"token":"<token>","method":"access.compute","params":{"from":"Scenario/Facility1","to":"Scenario/Sat1","constraints":{"minElevationDeg":10}}}
{"id":4,"token":"<token>","method":"ui.screenshot","params":{"path":"shot.png"}}
```

Every request carries the session token: `--control PORT` writes `control-token-<port>.txt` into the settings
directory at startup (owner-only 0600); the client reads it and puts it in the `token` field; a missing or wrong token
returns `unauthorized` and closes the connection.

## Design documentation index

Translation coverage: all public documents under `docs/` now have an English mirror in `docs/en/`, except the RFC-0017 process file `docs/progress.d/README.md` (English-only by design) and the local `docs/ccsds_standards/` corpus (not committed, not translated). The root `README.md`, `ROADMAP.md`, `AGENTS.md` and `SECURITY.md` also have English versions here. The table lists every English document; content is human-reviewed before release, and machine translation is never published directly.

| Document | Content |
|---|---|
| [README.md](README.md) | this English README and documentation index |
| [ROADMAP.md](ROADMAP.md) | one-page summary: stage, parity numbers, V0.1.0 milestones, upcoming work |
| [docs-roadmap.md](docs-roadmap.md) | English mirror of `docs/roadmap.md`: milestones M0–M17, 9 acceptance gates, V0.2.0–V1.0.0 ladder, Beta checklist |
| [architecture.md](architecture.md) | layers, data model, time/coordinates, propagation, access, rendering, files, automation, security |
| [target-app-parity.md](target-app-parity.md) | parity method and weights, ten dimensions, thirteen domains, audience model, effort calibration |
| [parity-checklist.md](parity-checklist.md) | STK menu/command catalog definitions and V0.1.0 hit list |
| [ui-parity.md](ui-parity.md) | UI layout and interaction comparison: object browser, 3D/2D windows, time bar, access tools, reports |
| [gaps.md](gaps.md) | all known gaps, numbered and prioritized; the work list |
| [file-format-parity.md](file-format-parity.md) | native format, CCSDS NDM family, NAIF/SPICE kernels, `.sc` strategy, matrices and corpus plan |
| [ccsds-parity.md](ccsds-parity.md) | CCSDS adoption matrix and conformance plan: NDM/ADM/TDM/CDM, time codes, tests and version correspondence |
| [ccsds-standards.md](ccsds-standards.md) | local CCSDS standards-library index: 496 documents, 244 document numbers, SHA-256 checksums |
| [leap-seconds.md](leap-seconds.md) | leap-second policy: CGPM-2026, 2027-05-20 freeze, table-driven behaviour and boundary tests |
| [versioning-and-changelog.md](versioning-and-changelog.md) | Owner-defined iteration/intermediate/major versions, per-iteration changelogs and publication separation |
| [project-plan.md](project-plan.md) | Foundation-first ownership, known deviations, migration/retirement sequence and acceptance |
| [design-review.md](design-review.md) | Detailed architecture/roadmap defects, fixes, counterexamples and remaining acceptance |
| [CHANGELOG.md](CHANGELOG.md) | Verified internal iteration history and explicit limits |
| [documentation.md](documentation.md) | Chinese working documents + English formal documents and the translation/review flow |
| [typography-and-style.md](typography-and-style.md) | craft-fonts, sizes/monospaced digits, icons/brand colours, unified document and code format |
| [suite-integration.md](suite-integration.md) | ArtCraft suite integration: launcher catalog, cross-app MCP/control channels, security boundary |
| [mathlib.md](mathlib.md) | math formula public library: FormulaSpec, source rules, tests and used_by, release policy |
| [build-storage.md](build-storage.md) | build cache, disk-space controls and opt-in debugging |
| [formal-methods.md](formal-methods.md) | mathlib4/Lean 4 formal layer: core identities, proof gate, licensing and honest boundaries |
| [knowledge-and-skills.md](knowledge-and-skills.md) | system knowledge pack and object skills: one skill per object, AI reads the pack first |
| [standards-library.md](standards-library.md) | user standards library: formats, metadata, index, provenance, security and licensing |
| [ai.md](ai.md) | large-model integration: DeepSeek provider, RAG, tools, privacy, offline degradation and evaluation |
| [hardware-parity.md](hardware-parity.md) | performance benchmarks, platform matrix, test methods |
| [localization-parity.md](localization-parity.md) | language matrix, i18n mechanism, glossary |
| [control-protocol.md](control-protocol.md) | local control-channel protocol |
| [cli.md](cli.md) | command line and scripts |
| [mcp.md](mcp.md) | MCP server tools and resources |
| [releasing.md](releasing.md) | versioning, artifacts, signing, CI, release checklist |
| [contributors.md](contributors.md) | contributor-record mechanism |
| [AGENTS.md](AGENTS.md) | engineering rules (Craft house rules + STKCraft-specific rules) |
| [SECURITY.md](SECURITY.md) | security policy: reporting, supported versions, AI/standards boundaries, known limits |
| [progress.d/README.md](progress.d/README.md) | RFC-0017 progress-log fragment format and joining flow |
| [adr/0001-clean-room-and-open-standards.md](adr/0001-clean-room-and-open-standards.md) | clean-room boundary and open-specification decision |
| [adr/0002-ccsds-first-and-spice-kernels.md](adr/0002-ccsds-first-and-spice-kernels.md) | CCSDS-first, in-house SPICE kernel reading and dependency-licensing decision |
| [adr/0003-standards-library-and-deepseek.md](adr/0003-standards-library-and-deepseek.md) | user standards library and DeepSeek integration decision |
| [adr/0004-project-formats.md](adr/0004-project-formats.md) | read-only STK `.sc` import, native `.stkcraft`, CCSDS having no project standard and the XFDU boundary |
| [adr/0005-mathlib-and-skills.md](adr/0005-mathlib-and-skills.md) | mathlib source gate and knowledge/skills single source of truth |
| [adr/0006-leap-second-policy.md](adr/0006-leap-second-policy.md) | leap-second freeze and table-driven time policy |
| [adr/0007-mathlib4-lean.md](adr/0007-mathlib4-lean.md) | mathlib4 as a formal layer only, not in the runtime |

## Standards conformance

STKCraft strictly follows the [storytold](https://github.com/storytold) Craft series standards:

- **Engineering rules**: `AGENTS.md` embeds the craft-contrib house-rules core and rust blocks (with source and hash
  markers); repository-specific rules may only be stricter. See [AGENTS.md](AGENTS.md).
- **Document structure**: isomorphic with cadcraft, gridcraft, deckcraft and other sibling projects — `README.md`,
  `ROADMAP.md`, `docs/{architecture,target-app-parity,parity-checklist,gaps,roadmap,ui-parity,file-format-parity,
  hardware-parity,localization-parity,ccsds-parity,ccsds-standards,mathlib,knowledge-and-skills,control-protocol,cli,mcp,releasing,contributors}.md`,
  `docs/adr/`.
- **Document conventions**: after the title, a status line (Last reviewed / Last updated / Change / Target), a final
  `## Revision history` section, quantified measured/estimated/target labels, honest gap language; progress logs use
  RFC-0017 `docs/progress.d/` fragments.
- [Earth satellite lighting](lighting-times.md) reports UTC boundaries, TAI durations and crossing brackets for sunlight, penumbra and umbra.
- Run [orbit comparisons](orbit-comparison.md) locally. Freeze a plan before measuring and replaying. Public regressions do not count as STK measurements.
- `cargo xtask ci` checks formatting, Clippy, tests, assets, layers, docs, knowledge and WASM. CI calls
  `storytold/craft-common-actions` uniformly.
- **Technology stack**: pure Rust, egui (storytold fork), wgpu, chrono; no Tauri/Electron/webview.
- **Specification baseline**: **CCSDS-first** — navigation/attitude/tracking data follows the CCSDS NDM family (496
  local standards, see [docs/ccsds-standards.md](ccsds-standards.md)); ephemeris and coordinate kernels are read in
  NAIF/SPICE formats by in-house code (local sample kernels `kernels/naif/` 6.17 GB, not in git); STK DevKit is used
  only as interface-semantics reference.
- **Clean room and licensing**: STK is observed black-box only; specifications come from CCSDS/IERS/IAU/WGS84/SGP4
  public documents; assets must be original, public domain or CC0/CC-BY and recorded in
  [ATTRIBUTION.md](../../ATTRIBUTION.md); the licence allowlist is in AGENTS.md.

## Roadmap

- **V0.1.0 core system** (current design target): scenario/time/coordinates/propagation/facilities and sensors/access/
  3D·2D/reports/files/automation + full CCSDS + SPICE kernels + user standards library + DeepSeek + mathlib +
  knowledge/skills + STK project import + leap-second policy + English formal docs + fonts/format + suite registration.
- **V0.2.0**: Coverage and Calculation Objects, standards/AI/skills deepening, formal-proof expansion, XFDU export
  packaging evaluation, ArtCraft suite integration (launcher/extension store/cross-app orchestration).
- **V0.3.0**: Astrogator-lite (maneuver sequences, target solving) and NAIF CK attitude kernels.
- **V0.4.0**: RF/communications links and Radar.
- **V0.5.0**: EOIR, missile/ConOps, rendezvous and conjunction, OD orbit determination.
- **V0.6.0**: STK interoperability (full `.sc` import, Connect compatibility layer, Python API).
- **V1.0.0**: full parity (including Chains, Scheduler, Engine/plugin SDK, all languages).

See [docs/roadmap.md](docs-roadmap.md) and [ROADMAP.md](ROADMAP.md).

## License and acknowledgements

MIT OR Apache-2.0. STKCraft is not affiliated with, sponsored by or endorsed by Ansys or AGI; Ansys STK, STK and
Systems Tool Kit are trademarks of Ansys, Inc. or its subsidiaries, named only to describe the comparison target. See
[NOTICE](../../NOTICE).

CCSDS specification documents are used only as local design references and are not distributed with the software;
NASA SPICE/CSPICE, ANISE, nyx-space and hifitime are not dependencies (licensing in [NOTICE](../../NOTICE) and
[docs/adr/0002](../adr/0002-ccsds-first-and-spice-kernels.md)).

The document structure and engineering rules come from the open-source Craft series projects by
[storytold](https://github.com/storytold) (cadcraft, gridcraft, deckcraft, wordcraft, filmcraft, vectorcraft,
photocraft, pdfcraft, effectcraft, designcraft, texturecraft and others); we thank them. STKCraft adopts only their
public documentation and engineering standards and copies none of their application code.
