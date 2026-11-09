# UI parity: STKCraft vs Ansys STK 13.1.0

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

Part of [target-app-parity.md](target-app-parity.md). This document compares STKCraft and Ansys STK **UI layout and interaction**: object tree, property panel, 3D/2D windows, time control, access tools, report manager, menus and status bar, plus the five V0.1.0 panels STK does not have (AI assistant, user standards library, formula browser, knowledge/skills, suite). The authoritative assessment is [target-app-parity.md](target-app-parity.md); the score here is its "UI/UX fidelity" row (weight 10%, V0.1.0 target 23%). Work items are U and F rows in [gaps.md](gaps.md); AI/standards are in [ai.md](../ai.md) and [standards-library.md](../standards-library.md); formulas/skills in [mathlib.md](../mathlib.md) and [knowledge-and-skills.md](../knowledge-and-skills.md); fonts/suite in [typography-and-style.md](../typography-and-style.md) and [suite-integration.md](../suite-integration.md).

**Implementation exists; this is a historical design baseline.** Panels, command registries and unified renderers are present. Scores below remain target/estimated pending new measurements. Current structural deviations and acceptance order are in the [project plan](project-plan.md); screenshots and test counts do not establish parity.

**One-sentence conclusion (estimated): UI/UX fidelity ≈ 23% (16 areas weighted 22.99).** V0.1.0 has the object tree, property panel, 3D/2D windows, time bar, access tools, reports, and five extension panels: AI assistant, user standards library, formula browser, knowledge & skills, ArtCraft suite; fonts and typography follow craft-fonts rules. But most are "operable" rather than "smooth": no view saving, no multi-window sync, no Analysis Workbench, first-version context menus and shortcuts. Every interaction item has an explicit status (done / partial / deferred); no unverifiable phrases such as "basically usable".

## How to measure

- **STK side (black box)**: operate synthetic scenarios in a running STK 13.1.0 and record entry paths, panel counts, operation steps and visible behaviour; record names and behaviour only, do not copy help text or screenshots into the repository. Screenshots stay under `plan/stk/screenshots/` (gitignored). Public Help structures (Object Browser graphics toggles/colours, Timeline View global time bar + ruler + time components, Access tools, Report & Graph Manager, Analysis Workbench/VGT) are **structural corroboration**; menu/control details remain "pending measurement".
- **STKCraft side**: no implementation in the design phase, so estimate depth from the "interaction items to deliver in V0.1.0" — list required interactions per area, judge "V0.1.0 can do / partial / deferred", then convert to an area depth percentage. After delivery, switch to measurement: `ui.screenshot` / `ui.render` screenshots + checklist ticks + operation-step comparison.
- **Weights**: attention share in a typical session; V0.1.0 has 16 areas (object tree 9%, properties 7%, 3D 14%, 2D 6%, time 8%, access 8%, reports 5%, Analysis Workbench 4%, menus/toolbar 8%, status bar 3%, AI assistant 6%, standards library 5%, formula browser 5%, knowledge/skills 5%, fonts/typography 4%, suite panel 3%). The last five are extensions STK lacks, estimated by "how much time V0.1.0 users will spend".
- **Not scored**: pure visual preference (colours, corner radius, shadows). Icons and layout are original, not copied from STK. Quantifiable items (panel counts, reachable entries, steps to finish a task) take priority over subjective judgement.

## Layout comparison

| Area | STK 13.1.0 behaviour (public Help + pending measurement) | STKCraft V0.1.0 target | Kind |
|---|---|---|---|
| **Object Browser (object tree)** | left tree: object hierarchy (platforms/targets/celestial bodies/organization objects and child objects under Scenario); graphics toggles and colour control; cut/copy/paste and find (public Help) | same hierarchy; visibility and colour toggles; right-click create/rename/delete/clone; filter box; double-click opens properties | target |
| **Properties (property panel)** | selected object's property panel: grouped tabs (Basic/Orbit/Propagator/Graphics…), fields with units, some read-only, some editable | non-modal property panel grouped by object type; units follow scenario unit system; read-only and editable values visually distinct; no modal dialogs | target |
| **3D Graphics window** | Earth, stars, orbit lines, ground tracks, FOVs, access links, day/night and lighting; camera navigation and object tracking; window toolbar and properties | procedural Earth + stars + orbits + ground tracks + code-drawn icons + FOVs + access links + day/night; Earth-fixed/inertial camera, zoom/rotate/pan/track | target |
| **2D Graphics window** | map window: projection switch, ground tracks, facilities and links, rasters and measurement | equirectangular/Mercator; ground tracks and surface tracks; facilities/targets/links; click picking and coordinate readout | target |
| **Timeline / Time Control** | Timeline View: global time bar + ruler + time components; animation modes Real Time, Time Step, X Real-Time (public Help) | bottom time bar: play/pause/step/jump to start/loop; time display format follows scenario; drag to seek | target |
| **Access tools** | access dialog + interval table + chart + report; editable constraints | constraint editing + interval table + report + chart; shared computation with the command registry | target |
| **Report & Graph Manager** | report/chart definitions, styles, export; preset and custom styles | preset reports + CSV/TXT export + time-series charts (SVG/PNG); **no style library** | target |
| **Analysis Workbench** | Calculation Objects, Vector Geometry Tool (VGT), parameter/coordinate-chain construction | **not in V0.1.0**; Calculation Objects from V0.2.0 | target |
| **Menus/toolbar** | main-menu groups + toolbar + context menus; entries vary with scenario and selection (older tutorials list File/Edit/Insert/View/Scenario/Window/RT3/Utilities/Help/Analysis; current Help's menu set pending measurement) | 8 main-menu groups (File/Edit/View/Insert/Scenario/Tools/Utilities/Help) + toolbar + object-tree/window context menus; menu items map 1:1 to command ids ([parity-checklist.md](parity-checklist.md)) | target |
| **Status bar** | time, current object, coordinate readout, hints and messages | time, units, selected object, last command, inline errors/hints | target |
| **AI Assistant panel** | STK 13.1 has no equivalent assistant (Search is object find, ConOps is a workflow, neither is an AI panel) → **extension, not benchmarked against STK UI** | dockable panel: single-turn chat, citation cards (document id/version/SHA-256/page), send-scope notice, "suggested command → confirm execution", settings and clear; off by default, degraded state without key/offline | target |
| **Standards Library panel** | STK help/standards are built-in docs, no user standards-library UI → **extension** | panel: library list, import wizard (PDF/text/XML/XSD/KVN/JSON), document details (hash/version/licence/text layer), search box, reindex progress; read-only, sends nothing by default | target |
| **Formula Browser** | STK has no public formula-library UI; its help describes algorithms but gives no verifiable source registry → **extension** | panel: browse/search formulas by domain; each shows id, symbolic/LaTeX, source (book/paper/standard + section/page/DOI), assumptions and range, I/O units, test vectors, used_by; jump from reports/answers | target |
| **Knowledge & Skills panel** | STK has no system knowledge pack/object-skill UI → **extension** | panel: search command catalog, object schemas, formulas, skills and doc index; one skill page per object (properties/commands/constraints/examples/formulas); offline, works with AI off | target |
| **Suite panel** | STK is a standalone desktop app with no Craft-suite concept → **extension** | panel: installed Craft apps list (read-only catalog: id/display name/version/publisher), Launch (with args, user-explicit), show file associations; no auto update/install; calls carry token/consent | target |

Layout principles (same **information hierarchy** as STK, not pixels):

1. **Objects left, properties right, views centre, time bottom** — the industry habit; do not change just to look different.
2. **Views tile**: 3D and 2D visible together is basic; V0.1.0 at least one 3D + one 2D side by side, multi-window tiling and layout saving deferred.
3. **Selection syncs**: selecting an object in the tree syncs property and 3D/2D highlight; this is the boundary between "three panels are one app" and not.
4. **Computation does not block with modal dialogs**: compute actions run in the background and results go to tables/charts; only file-choosing import/export opens dialogs.
5. **Extension panels respect boundaries**: the AI panel only suggests and never changes the scenario, presenting "command + params + confirm"; the standards panel is read-only and only indexes, never modifies user files. Neither is a required path — turn them off and scenarios/access/reports still work.

## Interaction checklist

### Object tree operations

| Operation | STK 13.1.0 (pending) | STKCraft V0.1.0 target |
|---|---|---|
| Create object (Insert menu / right-click) | both available; layered by object type | both entries use the same command id; programmatic calls open no dialogs |
| Rename (F2 / context) | inline rename | inline edit; duplicate names error, never overwrite |
| Delete (Delete / context) | delete and clear its access results | confirm first; referencing access results invalidated with a notice |
| Clone (context) | copy properties to a new object | auto-numbered name, path updated |
| Multi-select and batch | supported (public Help mentions cut/copy/paste) | single selection in V0.1.0; batch deferred (U gap) |
| Drag-and-drop reparent | move child objects to another parent | deferred (U gap) |
| Visibility and colour | tree graphics toggles and colour control | done: per-object 3D/2D visibility and colour |
| Find/filter | in-tree find | done: filter by name; type filter deferred |
| Expand/collapse | supported; expansion state saved with scenario | expansion state saved with scenario |
| Double-click/right-click properties | double-click selects and shows properties | same |

### Camera navigation and tracking

| Interaction | STK 13.1.0 (pending) | STKCraft V0.1.0 target |
|---|---|---|
| Rotate/zoom/pan | drag + wheel | done: left-drag rotate, wheel zoom, middle/Shift pan |
| Track object (follow/track) | camera follows object | done: track selected object; attitude-hold optional |
| Look at object | camera points at object | done: double-click to look at it |
| Earth-fixed/inertial view | switchable | done: Fixed and ICRF views |
| Reset/Home | available | done: reset to default; save/restore named views deferred (U gap) |
| Multi-window camera sync | supported (pending) | deferred (U gap) |
| Pitch/roll limits and collision | engineering limits | not in V0.1.0 |

### Picking and information

| Interaction | STK 13.1.0 (pending) | STKCraft V0.1.0 target |
|---|---|---|
| Click-pick object | click in 3D/2D selects | done: pick and sync tree/properties |
| Hover highlight | available | done: highlight object outline |
| Object information | info window/labels | done: status bar and floating label show name, type, key values |
| Coordinate readout | Earth-fixed/inertial coordinates at pointer | done: status bar shows Earth-fixed and inertial coordinates (km) |
| Click empty space to deselect | available | done |
| 2D/3D pick consistency | same object selected in both views | done: select in one, highlight in both |
| Occlusion and translucent picking | depth handled | V0.1.0 ray picking only (no translucent sorting; H performance item deferred) |

### Time animation

| Interaction | STK 13.1.0 (pending) | STKCraft V0.1.0 target |
|---|---|---|
| Play/pause | time-bar buttons and shortcuts | done |
| Step (forward/back) | step by animation step | done; step from scenario settings |
| Jump (start/end/time) | drag + enter time | done |
| Loop | supported | done |
| Animation modes | Real Time / Time Step / X Real-Time (public Help) | Time Step and Real Time; X Real-Time (speed multiplier) deferred (U gap) |
| Time display formats | multiple (UTCG, scenario seconds, etc.) | UTCG, ISO 8601, scenario seconds; JD/MJD in properties |
| Playback speed adjustment | available | deferred (U gap) |

### Context menus and shortcuts

| Interaction | STK 13.1.0 (pending) | STKCraft V0.1.0 target |
|---|---|---|
| Object-tree context menu | New/Rename/Delete/Clone/Properties/Report/Access/Graphics | done: 8 entries (see [parity-checklist.md](parity-checklist.md#v010-initial-index)) |
| 3D/2D window context menu | view properties, display options, quick actions | done: reset view, toggle display, pick info |
| Time-bar context menu | animation settings | deferred |
| Menu shortcuts (new/open/save) | Ctrl+N/O/S (platform convention) | done, consistent with the command registry |
| Object shortcuts (F2 rename, Delete) | platform convention | done |
| Play/pause shortcut | Space (pending) | done: Space; STK's actual binding pending, no claim of matching |
| View shortcuts (reset, track) | available | 2–3 common bindings; full table deferred |
| Shortcut discoverability | shortcut shown in menu items | done: shortcut on the right of menu items |

### Dialog flows

| Flow | STK 13.1.0 (pending) | STKCraft V0.1.0 target |
|---|---|---|
| Object creation | property panel + few dialogs | command with defaults creates directly, properties edited in panel; no modal |
| Import/export | file dialog + options | file dialog + options; errors reported, no crash |
| Access computation | dialog (constraint set) + result table | non-modal panel: constraints + compute + result table; programmatic calls use JSON params |
| Report generation | Report & Graph Manager dialog | preset reports generated directly; custom deferred |
| Long tasks | progress and cancel | background + progress + cancel; UI not frozen |
| Error presentation | message window | inline status-bar hint + message log (`ui.messageLog`) |

### AI assistant panel

| Interaction | STK 13.1.0 | STKCraft V0.1.0 target |
|---|---|---|
| Enable | no counterpart | off by default; first enable shows send-scope confirmation (what goes to DeepSeek), only then can ask |
| Ask | no counterpart | question + current scenario/selected object context; single turn; optional streaming |
| Answers and citations | no counterpart | answers must carry citation cards (document id, version, SHA-256, page); when the library has no evidence, say so explicitly |
| Suggested commands | no counterpart | AI outputs only CommandSpec id + params; user confirms before engine executes; no auto scenario changes or downloads |
| No key/offline | no counterpart | degraded panel: local standards search only, explains "AI disabled"; scenarios and validation unaffected |
| Privacy | no counterpart | request logs contain no key; one-click clear key and session; sends nothing by default |

### Standards library panel

| Interaction | STK 13.1.0 | STKCraft V0.1.0 target |
|---|---|---|
| Import | no counterpart (built-in help) | wizard: PDF/plain text/Markdown/XML/XSD/CCSDS KVN/JSON Schema; read-only mount, never modifies user files |
| Metadata | no counterpart | SHA-256, filename, format, size, pages, document id/version (overridable), licence/redistribution flag, text-layer status |
| Scanned pages | no counterpart | PDF without a text layer explicitly reports "no text layer"; no guessing, no OCR (V0.1.0) |
| Search | no counterpart | full-text search (Chinese/English tokenization) + filters by document id/version/licence; results jump to details |
| Index maintenance | no counterpart | reindex progress visible and cancellable; index rebuildable without write access to originals |
| Provenance | no counterpart | reports/exports cite document id + version + SHA-256; not-redistributable material excluded from export packages |

### Formula Browser

| Interaction | STK 13.1.0 | STKCraft V0.1.0 target |
|---|---|---|
| Browse | no public formula library UI | tree by domain (numerical/time/coordinates/orbits/access/sensors/coverage/statistics) + search; dotted formula ids |
| Source display | none | source (book/paper/standard, author/year, section/page, DOI/URL), assumptions/validity; formulas without source or test do not appear |
| Proof status (read-only) | none | `proofStatus`: proved/unproved/not-formalizable; proved links a Lean theorem reference (project/module/theorem + pinned mathlib4 rev); never shows "all proved"; unproved explicitly labelled |
| Symbols and form | none | symbol table + LaTeX rendering + inputs/outputs and units; no textbook text, only bibliographic info and our own explanation |
| Tests and accuracy | none | test vectors (public sets or independent derivation) and tolerances; unmeasured marked unverified |
| Formal vs runtime | none | panel shows proof status only, does not run Lean or show Lean source; `lake build` is the owner-run release gate (see [formal-methods.md](../formal-methods.md)); no "verify all formulas" button |
| used_by | none | reverse lookup: which crates/commands/objects/skills use the formula; navigate from reports and AI answers |
| Citations | none | reports/exports/AI answers can insert formula id + source; offline usable |

### Knowledge & Skills panel

| Interaction | STK 13.1.0 | STKCraft V0.1.0 target |
|---|---|---|
| Search | no system knowledge pack | unified search across command catalog (CommandSpec), object schemas, mathlib registry, skills and doc index; same pack as AI |
| Object skill page | none | one skill per object: properties, commands, constraints, examples, related formula ids, doc links; one page for each of the 12 V0.1.0 objects |
| Skill details | none | schema version, generation source (CommandSpec/object schema/mathlib), examples and validation status |
| Validation status | none | latest `xtask skills` / `xtask mathlib` result; clear warning on drift |
| Read-only exposure | none | control channel/MCP expose knowledge/skills read-only; AI reads the pack first; the panel itself never modifies the system |
| Offline | none | with AI off, humans can search the same panel; works offline and without a key |

### Suite panel

| Interaction | STK 13.1.0 | STKCraft V0.1.0 target |
|---|---|---|
| App list | none (standalone app) | read-only list of installed Craft apps from the ArtCraft Launcher catalog: id, display name, version; offline |
| Launch | none | user explicitly clicks Launch (optionally with args) to start another app; token/consent; no auto-launch |
| File associations | none | show registered file types (`.stkcraft` etc.) and desktop-entry status; never auto-hijack associations |
| Status and versions | none | app versions and compatibility hints; no auto update/install/data transfer |

## Visual and information hierarchy

- **Theme and colour**: colours come from `theme::Tokens`, consistent with Craft; light/dark themes only guarantee contrast in V0.1.0, not STK-like palettes. Object colours, access highlighting and eclipse penumbra palettes are configurable and readable.
- **Icons**: all code-drawn (`crates/ui-egui/src/icons.rs`); no vendor icons, textures or fonts copied; Earth textures procedural or CC0/CC-BY recorded in [ATTRIBUTION.md](../../ATTRIBUTION.md).
- **Information hierarchy**: tree (what exists) → properties (what it is) → view (where it is) → time (when). The four layers must not duplicate: tree does not show orbit parameters, properties do not show 3D coordinates, views contain no tables.
- **Terminology**: UI and prose pair "Chinese (English)" on first use; proper nouns (Object Browser, Timeline View, Access, FOM) stay English, not force-translated.
- **Units**: every dimensional field shows units and follows scenario unit system; internals are km, km/s, s, rad; conversion only in the display layer, never silent.
- **Density**: property panels use collapsible groups; only Basic expanded by default; one field per row, name left, value right, unit with value.
- **Read-only vs editable**: editable values use normal text; read-only values use muted colour and a lock hint; computed values are labelled "computed", not disguised as editable.
- **Errors and empty states**: empty panels give one-line "how to start"; errors show inline under the field and in the message log; no modal interruptions.
- **AI answer blocks**: citations visually separate from prose (left rule + grey card); "suggested command" is a separate card with a confirm button, never chat text that silently writes to the scenario; errors/degradation have prominent marks, not tiny text.
- **Formula citation blocks**: formulas in the browser and AI answers show monospace id + source line ("id · source · page/DOI"); click returns to the formula page; LaTeX rendering separate from chat text.
- **Proof badge**: proved uses a neutral badge + Lean theorem id; unproved/not-formalizable use muted colour with a reason; **never** vague wording such as "verified"; proof status is read-only, the panel does not imply in-app re-proving.
- **Skill cards**: object skill pages use fixed-field cards (properties/commands/constraints/examples/formulas/validation); missing fields show "undefined", not blank; validation failures use warning colour with reason.
- **Standards markers**: each document shows licence/redistribution badge and text-layer status; not-redistributable uses warning colour and is excluded on export; hashes in monospace for checking.
- **Fonts and typography**: fonts are an optional runtime input (`CRAFT_FONTS_DIR` pointing to the craft-fonts manifest); **font files never enter this repository**; system fallback without fonts. OFL-1.1 recorded in [ATTRIBUTION.md](../../ATTRIBUTION.md); Chinese (CJK) uses the Simplified Chinese font declared in the manifest, with fallback and a hint for missing glyphs.
- **Typography rules**: sans-serif for prose and tables; monospace with tabular figures for numbers, time, hashes and formula ids, right-aligned; sizes/line heights from `theme::Tokens`, not scattered in panels; at most three heading levels.
- **Format consistency**: status lines, revision history, quantified tables, link style and naming (lowercase repo/binary, CamelCase display name, app id `io.stkcraft.app`, file extension) follow one standard, see [typography-and-style.md](../typography-and-style.md).
- **Not done**: pixel-perfect STK window chrome, copying its icons/fonts/colours, copying help text/screenshots; do not stuff STK help text into default standards-library content.

## V0.1.0 target items and gaps

Listed by gap class (prefixes match [gaps.md](gaps.md): U = UI/interaction, F = features, H = performance/hardware); no invented ids — maintainers assign ids in gaps.md after delivery.

| Gap | Class | V0.1.0 handling |
|---|---|---|
| Object-tree multi-select and batch editing | U | deferred: single selection in V0.1.0 |
| Object-tree drag-and-drop reparent | U | deferred |
| Property panel covers common fields only; coordinate/unit editing incomplete | U, F | partial: core fields editable, rest read-only and labelled |
| 3D no named view saving, no multi-window camera sync | U | deferred |
| 3D no glTF/3D models, no terrain/imagery library | F | deferred (V0.2.0+) |
| 2D only two projections, no measurement tools | F | partial: two projections; measurement deferred |
| Time bar no speed playback, no video/snapshot export | U, F | deferred |
| Access tools no custom report columns/styles | F | deferred |
| Report & Graph Manager no style library/custom charts | F | deferred |
| Analysis Workbench/VGT completely missing | F | deferred (V0.2.0) |
| Shortcuts cover common keys only, no full table | U | partial: common keys; full table deferred |
| Status-bar fields fewer than STK | U | partial: time/units/selected object/last command |
| High DPI and multi-monitor unverified | H | pending measurement |
| Web (WASM) view-only, no complete interaction | H, F | partial: viewing + basic playback; editing deferred |
| AI panel no multi-turn or tool orchestration (V0.1.0 single turn + command suggestions) | U, F | deferred (V0.2.0) |
| AI no real-API CI test (only mock and owner environment) | U, F | partial: mock unit tests + owner manual verification |
| Standards library no OCR, layout reconstruction or multilingual tokenizer tuning | F | deferred: scanned pages report "no text layer"; layout only text layer |
| Standards library/index unavailable in WASM (read-only desktop) | H | partial: hide panel on Web with an explanation |
| Formula browser no rich text/math typesetting engine (V0.1.0 LaTeX text + basic rendering) | U | partial: LaTeX text + basic rendering |
| Knowledge/skills search only by id/name/tag, no ranking tuning | U | partial: basic search; ranking deferred |
| Formula source checks rely on humans (no automated DOI matching) | U | pending measurement: spot-check 20 formulas in V0.1.0 |
| Chinese/English typography details (punctuation, line breaks, mixed script) not polished item by item | U | partial: fonts/sizes from tokens; details deferred |
| System-fallback glyph differences without fonts unverified | H | pending measurement: screenshot comparison of no-font build |
| Suite panel only read-only discovery and explicit launch, no cross-app orchestration UI | U | partial: read-only V0.1.0; orchestration deferred (V0.2) |
| Insufficient repair guidance on skills validation failure (only drift diff) | U | partial: report diff; auto-repair deferred |
| AI citation accuracy has no automated evaluation (manual samples needed) | U | pending measurement: 20 manual questions in V0.1.0 |
| Proof status read-only, no in-app proof rerun/self-check | F | deferred: `lake build` is an owner-run release gate, not in UI |
| Lean theorem ids vs FormulaSpec drift detected only in CLI/CI | U | partial: `xtask mathlib` reports diff, UI shows snapshot |

Each item has only three states: **done** (checked by screenshots and steps at V0.1.0 acceptance), **partial** (state what is missing), **deferred** (target version stated). "Basically usable" is not allowed.

## Weights and score

| Area | Weight | V0.1.0 target depth | Basis (how depth is derived) | Weighted |
|---|---:|---:|---|---:|
| Object Browser | 9% | 27% | tree structure, visibility/colour, 9 context entries, filter; multi-select/drag-drop/type filter missing | 2.43 |
| Properties | 7% | 25% | non-modal panel and groups; field coverage/unit editing partial; no inline calculation objects | 1.75 |
| 3D Graphics window | 14% | 22% | Earth/stars/orbits/FOVs/links/day-night; no view saving, multi-window sync, models or terrain | 3.08 |
| 2D Graphics window | 6% | 17% | two projections and tracks; no measurement or imagery basemap | 1.02 |
| Timeline / Time Control | 8% | 22% | play/pause/step/jump/loop; no speed multiplier or full time-components panel | 1.76 |
| Access tools | 8% | 19% | constraints/intervals/report/chart; constraint types and styles far fewer than STK | 1.52 |
| Report & Graph Manager | 5% | 13% | preset reports and CSV/TXT; no style library or custom charts | 0.65 |
| Analysis Workbench | 4% | 5% | not in V0.1.0, entry only, no Calculation Objects panel | 0.20 |
| Menus/toolbar | 8% | 23% | 8 menu groups + toolbar + context menus consistent with the registry; full shortcuts/dynamic menus not benchmarked | 1.84 |
| Status bar and pick info | 3% | 16% | time/units/object/coordinate readout; simplified hierarchy and message log | 0.48 |
| AI assistant panel | 6% | 26% | panel, ask, citation cards, suggested commands and degradation; reads knowledge pack first; no multi-turn or automated evaluation | 1.56 |
| Standards library panel | 5% | 30% | import, metadata, search, reindex and provenance; no OCR/layout reconstruction; unavailable on Web | 1.50 |
| Formula browser | 5% | 34% | domain browse/search, sources and LaTeX, test vectors, used_by; no rich math typesetting or automated DOI checks | 1.70 |
| Knowledge/skills panel | 5% | 28% | command/schema/formula/skills search, 12 object skill pages and validation state; weak ranking/repair guidance | 1.40 |
| Fonts and typography | 4% | 33% | craft-fonts optional input + system fallback, OFL records, tabular figures and tokens; CJK detail and no-font verification missing | 1.32 |
| Suite panel | 3% | 26% | read-only catalog, explicit Launch, file-association display; no orchestration UI or auto-update | 0.78 |
| **Total** | **100%** | | | **22.99 ≈ 23%** |

Recompute: 0.09×27 + 0.07×25 + 0.14×22 + 0.06×17 + 0.08×22 + 0.08×19 + 0.05×13 + 0.04×5 + 0.08×23 + 0.03×16 + 0.06×26 + 0.05×30 + 0.05×34 + 0.05×28 + 0.04×33 + 0.03×26 = 2.43 + 1.75 + 3.08 + 1.02 + 1.76 + 1.52 + 0.65 + 0.20 + 1.84 + 0.48 + 1.56 + 1.50 + 1.70 + 1.40 + 1.32 + 0.78 = **22.99**, written `≈ 23%`.

Role in the total: UI/UX weight 10%, contributing 0.10 × 23 = **2.3 points** to readiness (2.30 of the 30.11 in [target-app-parity.md](target-app-parity.md#by-dimension-ready-for-real-work)). Sensitivity: if 3D camera and object-tree interaction each gain 5 points, UI/UX rises to ≈24.0% and readiness to ≈30.0 — **interaction improvements have less marginal effect than features and files**; the five extension panels total 23% weight with 26–34% targets; raising UI scores comes from "usable and explainable" (citations, sources, validation), not looks.

## Acceptance methods

- **Screenshot comparison (manual)**: at V0.1.0 delivery use control-channel `ui.screenshot` (running app) or `ui.render` (headless/locked screen) to export PNG, compare side by side with STK reference screenshots under `plan/stk/screenshots/`: panel positions, information hierarchy, entry paths, empty states. Baselines are not committed; review records "which item, what differs, accepted or not".
- **Black-box observation (manual)**: complete the same task in STK (scenario → satellite → ground station → access → 3D/2D → report → save), record steps and entries; do the same in STKCraft and compare step counts. Step difference is harder evidence than a percentage.
- **Automation (Rust side)**: control-channel JSON-lines scripts (e.g. `cargo xtask screenshots`) drive fixed scenarios and take screenshots; pixel comparison only against **our own historical baseline** (UI regression), **not** against STK screenshots.
- **Playwright is unusable, reason stated**: STKCraft is a native egui desktop app with no DOM or stable selectors; repository rules forbid handwritten JavaScript/TypeScript; the Web (WASM) build is only a viewer and canvas content cannot be asserted with selectors. Therefore Playwright is not part of acceptance; use screenshots + control-channel scripts + manual checklist. If browser automation is ever needed for Web, decide separately in the [hardware-parity.md](hardware-parity.md) Web row; not a V0.1.0 gate.
- **AI panel (mock/offline)**: mock provider tests single-turn answers with citations, "no evidence" statements, suggested commands not executing before confirmation, correct degradation without key/offline, and no key in logs; real DeepSeek calls only in the owner environment, not CI (consistent with [ai.md](../ai.md)).
- **Standards import flow**: synthetic samples (PDF/text/XML/KVN/JSON) through "import → SHA-256 → metadata → index → search → report provenance"; scanned pages report "no text layer"; not-redistributable material absent from export packages; user file mtime/content unchanged before and after (read-only mount).
- **Formula browser and skill search (offline)**: independent of AI/network; browse/search formulas by domain, verify each has source/test/used_by; jump from reports and AI answers to formula pages; knowledge/skills panel searches commands, schemas, formulas and 12 object skills; panel shows drift differences when `xtask mathlib` / `xtask skills` validation fails.
- **Proof status display (read-only)**: each formula shows `proofStatus` (proved/unproved/not-formalizable) and Lean theorem reference; unproved explicitly labelled; panel does not run Lean and offers no "verify all" button; `lake build` is an owner-run release gate (see [formal-methods.md](../formal-methods.md)).
- **V0.1.0 pass criteria**:
  1. at least 14 of 16 areas have operable implementations, and "deferred" items are recorded here;
  2. seven main paths pass screenshot comparison: object tree→properties→3D selection sync; time play/step; access interval table and chart; report export; AI ask→citation→suggested command→confirm; formula/skill search→source→citation; suite panel→explicit launch;
  3. standards path: import→hash/metadata→index→search→report provenance (extension path, details in [standards-library.md](../standards-library.md));
  4. formulas and skills path: formula page has source/test/used_by, 12 object skills match CommandSpec (see [mathlib.md](../mathlib.md), [knowledge-and-skills.md](../knowledge-and-skills.md));
  5. fonts and suite path: no-font build falls back to system fonts, fonts not in repository; suite panel reads catalog and launches explicitly, no auto install/run;
  6. proof status path: every core formula's `proofStatus` and Lean reference visible, unproved explicitly labelled, UI does not run Lean;
  7. every interaction item has an explicit state, no "basically usable";
  8. no panic; errors inline and in the message log;
  9. menu items, toolbar buttons and shortcuts match the command registry (checked by `cargo xtask`, preventing "menu without command").
- **Not in CI**: comparison with STK needs a licence, Windows desktop and human judgement; never in CI. CI only runs our own screenshot regression and interaction smoke tests.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | minor | Distinguish implemented UI from historical design targets; link foundation acceptance |
| 2026-11-08 | major | Sixth-round scope update: formula browser adds read-only proof status (`proofStatus` proved/unproved/not-formalizable + Lean theorem reference; panel does not run Lean); acceptance adds proof-status path and pass criterion 6; gaps add proof read-only and drift detection; area weights unchanged (22.99≈23%) |
| 2026-11-08 | major | Fifth-round scope update: added suite panel (read-only catalog + explicit launch) and font/typography rules (craft-fonts optional input, OFL, system fallback, tabular figures, unified format); 16-area weights recomputed (22.99 ≈ 23%, contributing 2.3 points to readiness); acceptance adds font/suite paths and 8 criteria; gaps add 4 typography/suite rows |
| 2026-11-08 | major | Fourth-round scope update: added formula browser and knowledge/skills panel; that round's 14-area/22% definition was superseded by the fifth round's 16-area 22.99≈23%; added formula/skill offline acceptance and skills validation; visuals add formula citation blocks and skill cards; gaps add formula typography, source checks and skills repair guidance |
| 2026-11-08 | major | Third-round scope update: added AI assistant panel and user standards-library panel (layout/interaction/status/gaps); 12-area weights recomputed (19.98 ≈ 20%, contributing 2.0 points to readiness); added AI mock/offline acceptance and standards import flow; visuals add citation cards and licence badges; gaps add AI multi-turn/OCR/citation evaluation |
| 2026-11-08 | major | Initial version: UI/interaction assessment against STK 13.1.0 (2026 R1 baseline) — 10-area layout comparison, six interaction checklists (object tree/camera/picking/time/context menus and shortcuts/dialogs), visual and information hierarchy, V0.1.0 target items and gaps, 10-area weights (17.99 ≈ 18%), acceptance methods and why Playwright is not applicable |
