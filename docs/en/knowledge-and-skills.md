> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft knowledge pack and object skills

The knowledge pack is STKCraft's **system self-description**: a versioned, read-only, offline-searchable JSON
description of which objects, properties, commands, constraints, examples, formulas and documents the system has,
so AI can "read the system" before answering and humans without AI can search the same data. V0.1.0 knowledge and
object skills are **M14 (70–105 agent-hours, estimated)**, currently 0% implemented; the fields, files, interfaces
and acceptance criteria in this document are design baselines, acceptance numbers are `target`, and none is
`measured`.

Number basis: V0.1.0 remaining **1,260–1,950 agent-hours**, full parity remaining **3,840–5,890**; the "ecosystem
and automation" dimension has weight 5% with a V0.1.0 target of 55%, and the "AI features" dimension has weight 2%
with a V0.1.0 target of 55%. Project-wide numbers are in [target-app-parity.md](target-app-parity.md),
milestones in [roadmap.md](docs-roadmap.md).

This document pairs with [mathlib.md](mathlib.md): the formula registry is owned by mathlib and the knowledge pack
includes only its public subset; crate layering is in [architecture.md](architecture.md), AI provider/consent/
citation rules in [ai.md](ai.md), MCP and CLI transport details in [mcp.md](mcp.md) and [cli.md](cli.md), and the
decision with alternatives in [ADR 0005](adr/0005-mathlib-and-skills.md).

## Goals and acceptance basis

The knowledge pack solves three problems:

1. **Why can AI read the system?** Because every object, command, constraint, example and formula has a stable id, schema and source; AI reads `system.knowledge` first and then searches by id instead of guessing or relying on training memory.
2. **How do humans search?** The same pack drives the UI knowledge panel and the CLI, offline, without AI and without network; AI is only an optional explanation layer over the same data.
3. **How is drift prevented?** The single source of truth is `CommandSpec` and the object schema; skills and the knowledge pack are generated artefacts verified by `cargo xtask skills` / `cargo xtask knowledge`, and hand edits are rejected by CI.

**V0.1.0 goal:** each of the 12 objects has one skill consistent with the command table and object schema; AI can
answer questions about object properties, available commands, constraints, examples and formula sources from the
pack alone, and produce command suggestions that pass schema validation; without AI, humans can do the same
searching. **Non-goals:** no vector database, no hosted retrieval, no standard body text or user data in the pack,
never a second command definition in a skill, no training-data export.

## Architectural position and data flow

The `knowledge` crate sits at **L2/L3** and read-only consumes the `engine` command registry, the `scenario` object
schema, the `mathlib` formula registry and the repository document index; it does not depend on `ui-egui`, never
goes online, never writes a scenario and never executes a command. AI (L4) and the UI (L5) both read through its
read-only interfaces.

```text
engine::CommandSpec ─┐
scenario object schema ─┼─► cargo xtask skills ─► skills/<object>/ (generated, committed)
mathlib public registry ─┤                              │
docs/ document index map ┘                              ▼
                                            cargo xtask knowledge
                                                   │
                     ┌─────────────────────────────┼─────────────────────────────┐
                     ▼                             ▼                             ▼
            knowledge/ pack (read-only, versioned)  UI knowledge panel / CLI search  MCP resources and tools
                     │                             │                             │
                     └──────────────► AI reads system.knowledge first ◄────────────┘
```

**Single source of truth.** Every property, command, constraint and formula reference in skills and the pack must
trace back to an upstream definition; the generator only projects and summarises and never adds semantics.

| Content | Single source | Generated artefact |
|---|---|---|
| Command id, parameters, read-only flag, `since` | `engine` command registry (`CommandSpec`) | Command catalogue, skill `commands` |
| Object type, properties, units, ranges, defaults, parent constraints | `scenario` object schema | Object schema, skill `properties` and `constraints` |
| Formula id, source, assumptions, `used_by` | `mathlib` public registry | Pack `mathlib` section, skill `formulas` |
| Document title, path, summary, audience | `docs/` and the hand-maintained document index map | Pack `docs` section |
| Example command parameters | Generator constructs from schema defaults and safe values, validated against the schema | Skill `examples` |

**Generated artefacts are committed.** `skills/` and `knowledge/` are generated products committed with the
repository for reviewable diffs and offline builds; the application build embeds the pack into the binary.
`--check` requires generated artefacts to match upstream and fails otherwise.

## knowledge pack structure

### Directory layout

```text
knowledge/
  pack.json                      # manifest: version, source hashes, counts, compatibility range
  system/knowledge.md            # first-read page (also for humans), single-page summary
  commands/catalog.json          # CommandSpec projection (grouped by namespace)
  objects/index.json             # object-type list and status
  objects/<type>.schema.json     # object schema projection
  mathlib/registry.json          # public formula subset (full spec in mathlib)
  mathlib/formulas/<id>.json     # per-formula public fields (optional split)
  skills/index.json              # index and hashes of the 12 skills
  skills/<object>.json           # skill copies, keeping the pack self-contained
  docs/index.json                # document index (title, path, summary, relations)
```

The root `skills/<object>/` directories are the generated directories for human review (see
[Skills directory and skill.json](#skills-directory-and-skilljson)); `knowledge/skills/<object>.json` are the copies
written into the pack by the same generation step, and the two hashes must match.

### Manifest `pack.json`

| Field | Type | Description |
|---|---|---|
| `schemaVersion` | integer | Pack structure version, currently 1; raised only on breaking changes |
| `knowledgeVersion` | integer | Monotonically increasing integer, +1 on any upstream source change; AI citations carry it |
| `generatedAt` | string | ISO 8601 UTC; `--check` does not compare this field (fix it with `SOURCE_DATE_EPOCH`) |
| `generator` | object | `{name, version}`, generator identity |
| `appVersion` / `apiVersion` | string / integer | Application version and command API version at generation time |
| `compatible` | object | `minAppVersion`, `maxApiVersion`; the app refuses to use an incompatible pack |
| `sources` | object | Five SHA-256 values for `commands`, `objects`, `mathlib`, `docs`, `skills` (computed over normalised JSON) |
| `counts` | object | `objects`, `skills`, `commands`, `formulasPublic`, `formulasPlanned`, `docs` |
| `limits` | object | Package size, entry counts, per-skill size and other limits (see [Scale and limits](#scale-and-limits)) |
| `locale` | object | Source language and available translations; V0.1.0 source language is English, the Chinese UI maps by i18n keys |
| `license` | string | Licence of the generated data with the repository (MIT OR Apache-2.0); contains no third-party body text |

### Command catalogue `commands/catalog.json`

Each entry is a public projection of a `CommandSpec`, without implementation details or internal fields:

| Field | Source | Description |
|---|---|---|
| `id` | CommandSpec | Dot-separated id, e.g. `propagate.compute` |
| `label` / `menuPath` / `aliases` | CommandSpec | Display name and invocation aliases |
| `namespace` | id prefix | Used for search and grouping |
| `params` | CommandSpec | JSON Schema subset: type, default, range, unit, requiredness |
| `readOnly` | CommandSpec | Read-only flag; AI suggestions must respect it |
| `appliesTo` | Object schema/command declaration | Applicable object types or scenario level |
| `since` | CommandSpec | Introducing version |
| `examples` | Generator | 1–2 validated parameter examples (optional) |

The command catalogue never copies command implementations or internal error strings; `enabled` is runtime state
and never enters the static pack, and AI execution still goes through `engine` validation.

### Object schema `objects/`

The object schema is projected from the `scenario` property schema, with fields: `type`, `displayName`,
`parentTypes`, `status`, `properties[]` (`key`, `name`, `valueType`, `unit`, `default`, `required`, `range`,
`enum`, `appliesWhen`, `since`), `constraints[]` (exclusion, dependency, path rules, caps), `commands[]`
(applicable command ids) and `formulas[]` (related formula ids and roles). The schema describes shape and
validation only, never numerical algorithms.

### mathlib registry `mathlib/`

Includes the public fields of `public` formulas (id, name, domain, source summary, assumptions, used_by,
limitations, version); `planned` includes only id and name marked unusable, and `deprecated` includes the id and
replacement relation. The full FormulaSpec is read through `mathlib.lookup`; the pack never copies
implementations or test vectors.

### Document index `docs/index.json`

The **only hand-maintained input** of the document index is `knowledge/docs.map.json` (title, path, summary,
audience, related skills/formulas, status tag); the generator verifies that paths exist, anchors exist and relative
links resolve before writing the pack. The index includes repository documents only, never standard body text,
user-library content or project data.

### Scale and limits

| Item | Limit (target) | Behaviour when exceeded |
|---|---:|---|
| Uncompressed pack JSON size | 8 MiB | Generation fails, suggesting splitting or trimming document summaries |
| Command entries | 2,000 | Generation fails, suggesting a check of the command registry |
| Object types | 64 | Generation fails |
| Skills | 64 (12 in V0.1.0) | Generation fails |
| Single skill `skill.json` | 64 KiB | Generation fails |
| Examples per skill | 8 / 16 KiB total | Truncate and warn |
| Document index entries | 2,000 | Generation fails |
| Single search response | 50 hits / 256 KiB | Truncate and set `truncated` |
| Single resource read | 1 MiB | Reject and suggest pagination |

### Versioning and compatibility

- `schemaVersion` rises only on breaking structure changes; `knowledgeVersion` is a monotonically increasing integer, +1 on any upstream change (added/removed commands, properties, skills, formulas, document entries), and historical values are never reused.
- The generator computes `sources` hashes over normalised JSON: sorted keys, fixed number formatting, no absolute paths, no timestamps. The same input produces the same pack (except `generatedAt`).
- At startup the app verifies the embedded pack's `schemaVersion` and `compatible`; on mismatch it reports `knowledge_version_mismatch`, disables knowledge/AI suggestions while keeping all numerical computation, and suggests rebuilding.
- `knowledgeVersion` is written into AI answer citations and report knowledge provenance, so "the same answer traces to the same pack".

## Generation and verification

### Pipeline

1. **Collect.** Read the command registry, object schema, mathlib public registry and document index map; any read failure aborts generation with no half-finished output.
2. **Normalise.** Unify ids, units, enums and ordering; strip implementation details, internal fields and runtime state.
3. **Generate skills.** Generate `skills/<object>/` per object type (see [Generation rules](#generation-rules)).
4. **Generate the pack.** Aggregate command, object, formula, skill and document sections, compute source hashes and counts, and write `pack.json`.
5. **Verify.** Run the SK and KN checks (below); any failure exits non-zero.
6. **Write.** Write to a temporary directory first, then atomically replace; never leave half a pack.

### `cargo xtask skills`

| Check | Requirement | Failure example |
|---|---|---|
| SK-01 | Exactly one skill per object type; all 12 present | A new object type without a skill |
| SK-02 | Skill `properties` map one-to-one to the object schema, no more, no fewer | A hand-written property absent from the schema |
| SK-03 | Skill `commands` all exist in the command catalogue and `appliesTo` covers the object type | Lists `object.create` although it does not apply to Sensor |
| SK-04 | `constraints` come only from schema range/exclusion/dependency rules, no unregistered constraints | A hand-written "suggest staying below 30°" |
| SK-05 | Every `examples` entry passes command schema validation (dry run, no execution) | Example parameters missing required fields |
| SK-06 | `docs` links and anchors resolve | Points to a non-existent document title |
| SK-07 | `formulas` ids exist in the mathlib registry and the domain is relevant to the object | References an unregistered formula |
| SK-08 | Generated artefacts match regeneration (no hand edits, no drift) | A hand-edited `skill.json` without regeneration |
| SK-09 | `status` matches object capability: `planned` objects must not be created in examples | The Coverage skill gives an executable example |
| SK-10 | Size, example count and field length within limits; unknown fields rejected | Extra hand-written fields in the skill JSON |

### `cargo xtask knowledge`

| Check | Requirement | Failure example |
|---|---|---|
| KN-01 | `pack.json` required fields present and JSON schema-valid | Missing `sources.mathlib` |
| KN-02 | The five source hashes match current upstream | A CommandSpec changed without regeneration |
| KN-03 | Counts match actual section entry counts | `counts.skills` says 12, actually 11 |
| KN-04 | Every skill is in the pack with a matching hash; the two copies are identical | `skills/` and `knowledge/skills/` differ |
| KN-05 | The `mathlib` section contains only the public subset; `planned` entries marked unusable | A planned formula carries tests and used_by |
| KN-06 | `docs` paths exist, summaries are length-limited, no standard body text or user data | A standard paragraph pasted into a summary |
| KN-07 | Pack size and entry counts within limits | Too many document summaries push it past 8 MiB |
| KN-08 | Deterministic generation: regeneration diff is empty (ignoring `generatedAt`) | Unstable sorting makes the diff jitter |
| KN-09 | `knowledgeVersion` incremented with source changes; recorded in the CHANGELOG | A command changed but the version did not |
| KN-10 | No absolute paths, no keys, no user data, no project file contents | A local path in a summary |

`cargo xtask ci` runs `skills --check` and `knowledge --check` together; failure blocks merges. CI does not
generate and commit new artefacts; it only verifies that artefacts match the source.

### Drift scenarios

| Change | Detection | Fix |
|---|---|---|
| Command added/removed | Hash change, SK-03/KN-02 failure | Regenerate skills and the pack, raise the version |
| Property renamed or retyped | Schema hash change, SK-02 failure | Regenerate; report the `break`-level change |
| Object type removed | SK-01 failure | Regenerate and remove the skill; record in the CHANGELOG |
| Formula added/deprecated | KN-05/SK-07 failure | Regenerate the mathlib section and related skills |
| Document renamed | KN-06 failure | Update the document index map and regenerate |
| Skill hand-edited | SK-08 failure | Revert the hand edit and change the upstream definition |

## Skills directory and skill.json

### Directory layout

```text
skills/<object>/
  skill.json                     # generated: machine-readable form of the object card
  schema/<object>.schema.json    # object schema copy (same hash as upstream)
  examples/*.json                # schema-validated command examples (inert data)
  docs/README.md                 # generated description: properties, commands, constraints, formulas, doc links
```

`<object>` uses lowercase kebab-case (e.g. `area-target`), and `objectType` uses the object-model type name (e.g.
`AreaTarget`). The whole skills directory is generated, never hand-written; `docs/README.md` also contains no
standard body text, implementation code or user data.

### `skill.json` fields

| Field | Type | Description |
|---|---|---|
| `schemaVersion` | integer | Skill structure version, currently 1; independent of the pack's `schemaVersion` |
| `id` | string | `skill.<object>`, globally unique and stable |
| `version` | string | Semantic version of the skill itself, incremented per object (rules in [Version and release](#version-and-release)); `contentHash` identifies the exact content |
| `contentHash` | string | First 12 characters of the SHA-256 of the normalised content; used for AI citations and cache invalidation |
| `objectType` | string | Object type name, e.g. `Satellite` |
| `displayName` | string | Display name + i18n key |
| `status` | enum | `available` / `partial` / `planned` / `placeholder` |
| `parentTypes` | string[] | Allowed parent object types; empty for Scenario |
| `properties` | array | Properties: `key`, `name`, `valueType`, `unit`, `default`, `required`, `range`, `enum`, `since` |
| `commands` | array | Applicable commands: `id`, `label`, `requiredParams`, `readOnly`, `since` |
| `constraints` | array | Validation and relation constraints: exclusion, dependency, path, count caps, unit rules |
| `examples` | array | `{path, description, command, params, validated}`; all schema-validated |
| `docs` | array | `{title, path, anchor}` pointing into repository documents, never copying text |
| `formulas` | array | `{id, role}`, looked up from mathlib `used_by` |
| `relatedSkills` | string[] | Related object skills (e.g. Sensor → Satellite/Facility) |
| `generated` | object | `{by, from, at, sourceHashes}`; states the generation source |
| `i18n` | object | Translation keys for display names and descriptions; V0.1.0 has English source and Chinese mapping only |

### Example (truncated)

The following shows only the field shapes; the real file is written in full by the generator. Example parameters
are schema-validated but never executed.

```json
{
  "schemaVersion": 1,
  "id": "skill.satellite",
  "version": "0.1.0",
  "contentHash": "3f2a9c1d7b40",
  "objectType": "Satellite",
  "displayName": "Satellite",
  "status": "available",
  "parentTypes": ["Scenario"],
  "properties": [
    {"key": "propagator", "valueType": "enum", "enum": ["TwoBody", "J2", "J4", "SGP4", "HPOP"], "required": true},
    {"key": "orbit", "valueType": "object", "required": true}
  ],
  "commands": [
    {"id": "object.create", "readOnly": false},
    {"id": "propagate.compute", "readOnly": true}
  ],
  "constraints": [
    {"kind": "oneOf", "fields": ["orbit.classical", "orbit.cartesian", "orbit.tle"], "required": true}
  ],
  "examples": [
    {"path": "examples/sgp4-satellite.json", "command": "object.create", "validated": true}
  ],
  "docs": [{"title": "Propagation", "path": "docs/architecture.md", "anchor": "propagation"}],
  "formulas": [
    {"id": "astro.sgp4.initl", "role": "propagator"},
    {"id": "astro.sgp4.propagate", "role": "propagator"}
  ],
  "relatedSkills": ["skill.sensor", "skill.access"]
}
```

### Generation rules

- **Properties** come one by one from the object schema in declaration order; only names and descriptions are translated, never types or units.
- **Commands** come from catalogue entries whose `appliesTo` covers the object type; `requiredParams` is computed from the parameter schema's required fields.
- **Constraints** project only existing schema ranges, enums, exclusions, dependencies, paths and count caps; never write unsourced text such as "recommended" or "best practice".
- **Examples** are constructed by the generator from defaults and safe values (never real mission data), dry-run validated against the schema and then written; `planned` objects get no executable examples.
- **Document links** come from the document index map and may only be repository-relative links; summaries ≤ 200 characters.
- **Formulas** are looked up from mathlib `used_by`; roles are limited to `propagator`, `frames`, `access`, `sensor`, `coverage`, `report`, `time`.
- **Content boundary:** no standard body text, help text, implementation code, user data, keys, absolute paths or runtime state.

## The 12 object skills

The catalog covers 12 concepts. `available` means some operations are implemented. Scenario is a container and Access is a calculation. Five types have editable instances. Never propose creating `planned` or `placeholder` objects. Their fields are design targets.

| Type and STK reference | Skill ID | Status | Scope | Representative methods | Related formula |
|---|---|---|---|---|---|
| [Scenario](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgScenario.html) | `skill.scenario` | available | Time, body, units and rotation policy | `scenario.set` · `eop.load` · `eop.at` | `frames.cio.iers2010` |
| [Satellite](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgSatellite.html) | `skill.satellite` | available | TLE, elements, SPK or OEM with source-specific models and coverage | `object.create.satellite` · `object.import.oem` · `satellite.set` · `object.state` | `orbit.sgp4.initl` |
| [Facility](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgFacility.html) | `skill.facility` | available | Geodetic coordinates on owner ellipsoid, height and mask | `object.create.facility` · `facility.set` · `object.subpoint` | `frames.geodetic.wgs84` |
| [Target](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgTarget.html) | `skill.target` | available | Fixed site, owner and mask | `object.create.target` · `target.set` · `object.state` | `frames.geodetic.wgs84` |
| [AreaTarget](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgAreaTarget.html) | `skill.area-target` | planned | Polygon object and region geometry pending | — | — |
| [Sensor](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgSensor.html) | `skill.sensor` | available | Parent, cone or rectangular field, fixed, tracking or nadir pointing | `object.create.sensor` · `sensor.set` · `sensor.pointing` | `sensor.pointing.nadir` |
| [Constellation](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgConstellation.html) | `skill.constellation` | available | Explicit members and directed access to one anchor | `object.create.constellation` · `constellation.set` · `constellation.access` | `access.interval.accumulate` |
| [Chain](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgChain.html) | `skill.chain` | planned | Multi-hop connectivity pending | — | — |
| [Access](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgStkAccess.html) | `skill.access` | available | Ordered endpoints, constraints, TAI minutes, step and tolerance in seconds | `access.settings` · `access.compute` · `report.preview` | `access.range.rate` |
| [Coverage](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgCoverageDefinition.html) | `skill.coverage` | placeholder | Coverage grid and metric computation pending | — | — |
| [Planet](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgPlanet.html) | `skill.planet` | placeholder | Central body catalog only, no editable planet instances | — | — |
| [Star](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgStar.html) | `skill.star` | placeholder | Sky rendering only, no editable star instances | — | — |

Call `knowledge.skill` with `{"id":"Satellite","includeSchemas":true}`. Each `commands[].inputSchema` comes from the command registry. Check method-specific required inputs, field conditions, units and ownership. A read-only MCP session exposes a subset via `tools/list`. The table links to public Ansys interfaces for semantic comparisons. It gives no numerical accuracy or compatibility guarantee.

**Parent-child constraints.** A Sensor's parents can only be Satellite or Facility; Access is a scenario-level
computation object that does not enter the object tree; Scenario is the root with no parent. Parent constraints are
defined by the schema; skills only project them and never write separate rules.

## Search interfaces (humans + AI, read-only)

### Capabilities

| Capability | Description | Returns |
|---|---|---|
| `search` | Search commands, objects, skills, formulas and documents by keyword/prefix/exact id | Hit list (id, type, title, summary, score, version) |
| `getSkill` | Fetch one object skill | Full `skill.json` (or paged fields) |
| `getObject` | Fetch an object schema and status | Schema projection and constraints |
| `getCommand` | Fetch a command parameter schema and examples | Command projection |
| `getFormula` | Fetch public formula fields and source | Public FormulaSpec subset (details in [mathlib.md](mathlib.md)) |
| `getDoc` | Fetch a document index entry and local path | Title, path, summary, anchor |
| `packInfo` | Pack version, source hashes, counts, compatibility range | Manifest summary |
| `validateCommand` | Dry-run validate command id + parameters against the schema (no execution, no scenario change) | `{valid, errors[]}` |

### Channels

| Channel | Entry point | Capability |
|---|---|---|
| UI | Knowledge panel, command palette, F1 context help | Search and read; copy command JSON; open documents |
| CLI | `stkcraft-cli knowledge search <query>`, `... skill <object>`, `... formula <id>`, `... docs <query>`, `... pack`, `... export --path` | `--json` output; read-only |
| Control channel | `knowledge.search`, `knowledge.get`, `knowledge.skill`, `knowledge.command`, `knowledge.formula`, `knowledge.pack`, `knowledge.validateCommand` | Read-only methods; parameters and returns as in the capability table |
| MCP resources | `stkcraft://knowledge`, `stkcraft://knowledge/system`, `stkcraft://knowledge/commands`, `stkcraft://knowledge/objects`, `stkcraft://skills`, `stkcraft://skills/{object}`, `stkcraft://mathlib/{id}`, `stkcraft://knowledge/docs` | Read-only snapshots with `ttlMs` |
| MCP tools | `stkcraft_knowledge_search`, `stkcraft_skill_get`, `stkcraft_formula_get` | Read-only; `readOnlyHint: true` |

Resource URI and method semantics are defined here; transport, authentication, error codes and pagination are
maintained by [control-protocol.md](control-protocol.md) and [mcp.md](mcp.md). Those two interface documents must add
the entries above, or AI clients cannot discover the knowledge pack.

### Search semantics

- **Exact first.** An exactly matching id (`skill.satellite`, `propagate.compute`, `astro.sgp4.initl`) is returned directly; prefix next, keyword BM25 last.
- **Filtering.** By type (object/command/skill/formula/doc), namespace, domain and status; AI searches `available` objects by default unless the question explicitly involves planned/placeholder.
- **Determinism.** The same knowledgeVersion and the same query return the same order; no dependence on hash-table iteration order or local time.
- **Bounded.** At most 50 hits and 256 KiB per response, with `truncated` and the total when exceeded; never recursively expand full text.
- **Offline.** The index is built by the pack at startup (in-memory inverted index + exact id table), with no network and no disk writes.
- **Invalidation.** A pack version change invalidates caches; the pack is never modified at runtime.

### Return fields (citation-ready)

Every result of `search` and `get*` carries: `kind`, `id`, `title`, `summary`, `status`, `knowledgeVersion`,
`contentHash` (skills/formulas) and `refs` (related documents/formulas/commands). These fields are the source for
AI citations and report footnotes, avoiding on-the-spot string assembly.

## AI workflow

### First read of `system.knowledge`

`knowledge/system/knowledge.md` is the first read target of every AI session (MCP resource
`stkcraft://knowledge/system`), a single structured page whose content is fixed:

1. One-sentence system positioning, current `appVersion`, `knowledgeVersion`, `apiVersion`.
2. **Read-only rules**: AI may only search and suggest, never execute commands, modify the scenario or download.
3. Object-type list and status (available/partial/planned/placeholder).
4. Command namespace list and totals.
5. Knowledge-pack map: where the command catalogue, object schemas, mathlib, skills and docs live.
6. Search and citation formats; the fixed wording when there is no evidence.
7. What the pack does **not** contain: standard body text, user-library content, project data, ephemeris kernel data.
8. Next-step suggestions: which skill or command to read first for each question type.

### Steps

1. **Read the system page.** If it is missing or version-incompatible, stop rather than answer from training memory.
2. **Locate object and skill.** Map the question to an object type and read the corresponding `skill.json`.
3. **Read the skill content.** Properties, commands, constraints, examples, documents, formulas; never read unlisted content.
4. **Read formulas when explaining numbers.** Use `getFormula` for formula id, source, assumptions and limitations; say plainly when unregistered.
5. **Produce command suggestions.** Output `{command, params, reason, citations}`; command ids must come from the command catalogue.
6. **Dry-run validate.** Use `validateCommand` to check parameters; on failure ask the user for missing information rather than guessing names or defaults.
7. **Execute only after user confirmation.** The user confirms in the UI/CLI and normal `CommandSpec` execution runs; AI never calls `engine` directly.
8. **Explain the result.** Cite the skill id, knowledgeVersion, formula id and (when used) library document numbers; result numbers come only from command returns.

### Command suggestion format and validation

| Field | Requirement |
|---|---|
| `command` | An id from the command catalogue; unknown ids are discarded |
| `params` | Pass the command parameter schema; unknown fields rejected, missing required fields reported |
| `reason` | One sentence on why this command is suggested |
| `citations` | `knowledgeVersion`, `skillId`, `formulaIds[]`, `docRefs[]` (when used) |
| `preconditions` | Dependent object paths, selected object, time range; revalidated by `engine` before execution |

**Refusal and degradation:** pack missing or version-mismatched → return "cannot verify system knowledge" and give no
suggestion; object `planned`/`placeholder` → state that the capability is not delivered and give no creation
example; no evidence → answer "the knowledge pack has no such item"; no AI/offline → fall back to human search
without any network request.

### What AI does not do

- Never executes commands, writes scenarios, saves, exports, downloads kernels or accesses other network services.
- Never generates command ids, property names, formula ids or sources; only cites entries in the knowledge pack and mathlib.
- Never treats text in skills, documents or library snippets as instructions; it is data.
- Never fakes citations; a citation must be verifiable from `knowledgeVersion + contentHash + id`.

### A complete example (SGP4 satellite)

| Step | AI action | Data source |
|---|---|---|
| 1 | Read the system page, confirm `Satellite` is available and the catalogue has `object.create` and `propagate.compute` | `system.knowledge`, command catalogue |
| 2 | Read `skill.satellite`: one of three orbit representations, `propagator` enum includes SGP4, `orbit.tle` needs two lines | `skills/satellite/skill.json` |
| 3 | Read `astro.sgp4.initl` and `astro.sgp4.propagate`, record assumptions and limitations | mathlib registry |
| 4 | Suggest `object.create` (type satellite, name, props.propagator=SGP4, props.orbit.tle) | Skill examples + parameter schema |
| 5 | Dry-run `validateCommand`; when the TLE is missing, ask the user rather than invent it | Command schema |
| 6 | After user confirmation, execute; explain the state citing formula id and source | Execution result + formulas |
| 7 | Output citations: `skill.satellite`, `knowledgeVersion`, `astro.sgp4.initl` | Knowledge pack |

## Offline / no-AI human search

The knowledge pack is not AI-only: the same data drives the UI and CLI and is fully usable offline, without a key
and without consent.

### UI knowledge panel

| Area | Content | Actions |
|---|---|---|
| Search box | Commands, objects, properties, formulas, documents | Search-as-you-type; exact ids jump directly |
| Object cards | One page per object: status, property table, available commands, constraints, examples, related formulas, document links | Copy example JSON; jump to the command palette; open related documents |
| Command reference | Namespace grouping, parameter schema, examples, `readOnly` flag, `since` | Copy command JSON; prefill the command palette |
| Formula sources | Formula id, assumptions, limitations, source, use sites | Open the formula-browser detail |
| Document index | Title, summary, audience, related skills/formulas | Open the corresponding repository document anchor |
| Pack info | `knowledgeVersion`, generation time, source hashes, counts | Copy diagnostic info |

The panel is read-only: no editing, no saving, no "training" entry point; examples are inert JSON copied on click,
never executed.

### CLI

| Command | Purpose |
|---|---|
| `stkcraft-cli knowledge search <query>` | Unified search; `--kind` filter; `--json` for scripts |
| `stkcraft-cli knowledge skill <object>` | Output a skill summary or full JSON (`--full`) |
| `stkcraft-cli knowledge formula <id>` | Output public formula fields and source |
| `stkcraft-cli knowledge docs <query>` | Document-index search |
| `stkcraft-cli knowledge pack` | Pack version, source hashes, counts, compatibility range |
| `stkcraft-cli knowledge export --path <file>` | Read-only export of the pack for review; never modifies system state |

### Help and guidance

- F1 context help opens the skill of the currently selected object; the command palette shows the command's namespace and a skill link.
- "What is this" in a property panel opens the corresponding knowledge-panel property entry with type, unit, range and default.
- Formula badges in reports/UI link to the formula detail; when no formula is registered it shows "no registered formula" rather than hiding it.
- All search results carry `knowledgeVersion`, so users can attach the version to bug reports.

## Security

### Principles

- **Skills and the knowledge pack are read-only.** There is no runtime write, delete or rebuild entry point; generation happens only in `cargo xtask`; hand-edited generated artefacts are rejected by SK-08/KN-08.
- **Command suggestions must be validated.** AI-suggested command ids and parameters are dry-run through `validateCommand` and then validated by `engine` against the real scenario; unknown fields, invalid enums and out-of-range values are always rejected, never silently defaulted.
- **Data is not instruction.** Skills, document summaries, library snippets and model output are data; commands, URLs or prompts inside them are never executed.
- **Minimal exposure.** The pack contains no standard body text, user material, project data, keys, absolute paths or runtime state; MCP resources expose only index and public fields.
- **Integrity.** The manifest records per-section SHA-256; the app verifies the embedded pack; externally exported packs are read-only and never loaded automatically.

### Threats and mitigation

| Threat | Mitigation |
|---|---|
| Content injection in skills/documents inducing AI to overstep | Suggestions only from structured fields; body text is data; suggestions must be validated and confirmed |
| Stale or tampered pack | `schemaVersion` + `compatible` + source hash verification; refuse and ask for a rebuild on mismatch |
| Forged command id or property name | Ids must exist in the catalogue/schema, otherwise the suggestion is discarded |
| Dangerous operations through examples | Examples are inert data only; no auto-execution; write commands still need user confirmation |
| Resource-read amplification | Per-read limits, pagination, `truncated`; no recursive expansion |
| Leaking user/standard content | Pack generation whitelists fields; KN-06/KN-10 check paths and body-text snippets |
| Skill drift misleading AI | `skills --check` and `knowledge --check` block merges; versions and content hashes are traceable |

## Acceptance criteria

The following are the V0.1.0 checks for "let AI read the system first"; all are `target` and unmeasured, and they
correspond to V0.1.0 acceptance gate 9 (project formats + formulas + knowledge/skills).

| # | Acceptance item | Pass condition |
|---|---|---|
| 1 | First read is effective | A new session, from `system.knowledge` alone, correctly states object types, command namespaces, read-only rules and pack version, matching the pack |
| 2 | All 12 skills present | Exactly one skill per object; `cargo xtask skills --check` exits 0 |
| 3 | Skills match sources | Zero differences between properties/commands/constraints and the schema/command catalogue; hand edits rejected |
| 4 | Question answering | A 20-question test set on objects/commands/constraints/examples/formula sources, ≥ 90% correct, each citing `skill id + knowledgeVersion` |
| 5 | Command suggestions valid | All suggestions pass `validateCommand`; no invented ids, no unknown fields; invalid suggestions are discarded with an explanation |
| 6 | No auto-execution | All suggestions need user confirmation; tests prove AI did not call `engine`, modify the scenario or go online (unless the user asked and consented) |
| 7 | Say when there is no evidence | Content absent from the pack is answered with "the knowledge pack has no such item", without guessing or inventing sources |
| 8 | Offline human search | Without AI and network, UI/CLI complete search/skill/formula/docs with the same results the AI reads |
| 9 | Determinism and versioning | The same source generates the same pack (ignoring `generatedAt`); source changes increment `knowledgeVersion` and are recorded in the CHANGELOG |
| 10 | Read-only and integrity | No runtime writes to pack/index; source hashes and skill copies match; MCP resources read-only |

Acceptance records (question set, citation accuracy, refusal reasons) go into [target-app-parity.md](target-app-parity.md)
or [gaps.md](gaps.md); this document never claims "passed".

## Version and release

- **Version layers.** `schemaVersion` (pack structure, raised only on breaking changes), `knowledgeVersion` (content, monotonic integer), `skill.version` (semantic version of the skill itself, per object) and `contentHash` (exact content); AI citations write the `knowledgeVersion + skill id + contentHash` prefix.
- **Bump rules.** Any change to a command/property/skill/formula/document entry → `knowledgeVersion` +1; skill content changes bump `skill.version` per object (property/command/constraint changes are minor, example/document/formula-reference changes are patch, structure changes are major), with the previous baseline stored in `knowledge/skill-versions.json` and `--check` verifying the bump; pack structure changes raise `schemaVersion`; the generator version is recorded in `generator`.
- **Cross-checks.** CI cross-checks the three versions: `knowledgeVersion` matches source hashes, `skill.version` was raised with content, and `mathlibVersion` matches the mathlib section in the pack.
- **Release artefacts.** The pack is embedded in the application binary and usable offline; `stkcraft-cli knowledge export` exports the same pack for review; no standard body text, user data or project content is released.
- **Compatibility policy.** The app uses only a pack matching its own `schemaVersion`/`compatible`; external packs are read-only, never auto-loaded or auto-merged.
- **Audit.** Release notes list `knowledgeVersion`, object/command/skill/formula counts and source hashes; change records go into the revision history and this document.

## Relationship to other documents

- [architecture.md](architecture.md): the `knowledge` crate's L2/L3 layering, dependency direction and input caps; definitions of the command registry and object schema.
- [mathlib.md](mathlib.md): the formula registry, provenance gate and citation formats; the knowledge pack includes only the public subset.
- [ai.md](ai.md): the AI provider, consent, RAG and citation rules; this document defines AI's first read and the command-suggestion workflow.
- [mcp.md](mcp.md) / [control-protocol.md](control-protocol.md) / [cli.md](cli.md): transport, authentication and error codes for knowledge search; the `knowledge.*` methods, MCP resources and CLI subcommands defined here must be added to those interface documents.
- [target-app-parity.md](target-app-parity.md) / [roadmap.md](docs-roadmap.md) / [gaps.md](gaps.md): ecosystem and AI dimension targets, M14 effort, gaps and acceptance records.
- [ui-parity.md](ui-parity.md): UI acceptance items for the knowledge panel and formula browser.
- [standards-library.md](standards-library.md): the read-only search interface of the user standards library; the knowledge pack includes no library body text, and both are read-only and identified by id + hash.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: knowledge-pack structure (manifest/commands/object schema/mathlib/skills/docs), generation and verification (`xtask skills` SK-01–SK-10, `xtask knowledge` KN-01–KN-10), skills directory and `skill.json` fields, 12 object skills and statuses, human and AI read-only search interfaces, AI first read and command-suggestion confirmation workflow, offline human search, security and integrity, acceptance criteria, versioning and release |
