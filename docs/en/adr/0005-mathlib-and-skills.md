> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# ADR 0005: mathlib as a public library, and a single source of truth for knowledge/skills

- **Status:** Accepted (2026-11-08)
- **Date:** 2026-11-08
- **Scope:** From V0.1.0 (C15/C16)
- **Related:** [architecture.md](../architecture.md), [mathlib.md](../mathlib.md), [knowledge-and-skills.md](../knowledge-and-skills.md), [ai.md](../ai.md), [ADR 0003](0003-standards-library-and-deepseek.md)

## Context

The user made three requirements: build our own mathematical formula library, mathlib (a public library), where
every formula must have an algorithmic source and a place of use; mathlib must be combined with knowledge; and
first of all let AI understand our system, with every object being a skill.

There are three existing problems. First, formulas are scattered across the `frames`, `astro`, `access` crates
and the documentation, with sources recorded only in a few comments or paper notes, so users cannot check "which
book, which page produced this number" and reviewers cannot judge whether an implementation is faithful to its
assumptions. Second, commands, object properties and documentation are each written separately and drift when
changed; AI can only do RAG over the user library and knows nothing about the system's own commands, objects and
constraints. Third, explaining externally "why this result" lacks a citable intermediate layer: reports give
numbers but not formulas and sources.

The constraints are equally clear: clean room (cite public sources only, never copy textbook/standard text),
MIT OR Apache-2.0, no new external dependencies, CI-checkable, AI read-only and never executing. mathlib and
knowledge must serve both human verification and AI understanding without breaking these constraints.

## Decision

### 1. mathlib: a public library with a provenance gate

- **Positioning.** A new `mathlib` crate (L0/L1, pure Rust, MIT OR Apache-2.0), both a formula registry and a
  per-domain reference implementation; once mature it can be promoted to craft-libs as a public library. It
  depends only on `time`, `math` and `serde`, on no business crate, and introduces no LaTeX typesetting engine.
- **One FormulaSpec per formula.** Fields include: id (dot-separated, e.g. `astro.sgp4.initl`), name, domain,
  symbols and LaTeX source, source (author, year, book/paper/standard number, section or page, DOI/URL),
  assumptions and validity range, inputs/outputs and units, implementation path, tests (public test vectors or
  independent derivation), `used_by` (crate/command/object skill), known limitations and version.
- **Provenance gate.** `cargo xtask mathlib` checks: every public formula has a FormulaSpec, a source, a test and
  a non-empty `used_by`; ids are unique; generated `docs/mathlib.md` matches the registry. Links are
  format-checked only, never fetched. If any item is missing, CI fails.
- **Visible citations.** Reports, UI and AI show id and source when citing a formula; a formula without a source
  must not enter the public API. mathlib versions with the application, and a published formula id is never
  renamed.
- **Source rules.** Prefer public standards and public literature; cite section/page/DOI and never copy text,
  tables or the full derivation. Test vectors prefer public sets (such as the public SGP4 set), otherwise record
  an independent derivation and numerical comparison.

### 2. knowledge/skills: a single source of truth, generated not hand-written

- **Source-of-truth split.** CommandSpec is the single source of truth for commands (engine); the object schema
  is the single source of truth for properties (scenario); FormulaSpec is the single source of truth for
  formulas (mathlib). knowledge only aggregates and indexes; skills are only the object-view projection.
- **knowledge pack.** Versioned JSON containing: command catalog, object schemas, mathlib registry, skills
  registry, architecture/standards/format document index, `knowledgeVersion` and generation time.
  `cargo xtask knowledge` generates and verifies that every entry traces back to a registry; mismatch with the
  source fails CI.
- **Object skills.** One `skills/<object>/skill.json` per object: id, version, objectType, properties (property
  schema), commands (CommandSpec id and parameter summary), constraints, examples, docs, formulas. V0.1.0 covers
  12 objects: Scenario, Satellite, Facility, Target, AreaTarget, Sensor, Constellation, Chain, Access, Coverage
  (placeholder), Planet, Star.
- **Generation and verification.** `cargo xtask skills` generates skills from CommandSpec and object schema and
  compares; hand-written or stale content is rejected by CI. Examples must pass schema validation, be
  self-authored, and never copy STK help or DevKit examples.
- **Shared by humans and AI.** The UI knowledge/skill panel, CLI knowledge search, MCP read-only resources and AI
  all read the same pack; there is no "one copy for AI, one for humans".

### 3. AI consumes read-only and never auto-executes

- Before answering, AI reads `system.knowledge`: confirms the `knowledgeVersion` matches the running binary;
  locates the object skill and commands for the question; looks formulas back up in mathlib; citations include
  the doc/formula/skill kinds.
- Command suggestions must pass both CommandSpec schema validation and cross-validation against the
  corresponding skill's properties; suggestions that fail are not shown as executable buttons. Execution still
  goes through `engine.execute` after user confirmation; AI never calls the engine directly.
- AI is off by default, and consent/key rules follow [ADR 0003](0003-standards-library-and-deepseek.md);
  knowledge and mathlib are local read-only data, need no network, and remain available when AI is off.

### 4. Licence, release and versioning

- mathlib is released under MIT OR Apache-2.0 and can ship as a public library on its own or be promoted to
  craft-libs; the API and FormulaSpec schema must be stable before release.
- Sources are citation facts, not copied content; FormulaSpec and `docs/mathlib.md` list author, year, section/
  page and DOI/URL, never copyrighted body text.
- The knowledge pack and skills are build artefacts released with the application; `knowledgeVersion`, skill
  version and mathlib version evolve independently, and CI verifies cross-references.
- The knowledge pack contains no user data; the user library and AI sessions never enter the pack and are not
  released with the application.

### Generation workflow and file layout

- In the repository: mathlib's FormulaSpecs and implementations are organised by domain; skills are emitted to
  `skills/<object>/skill.json` with schema/examples/docs; knowledge is emitted as a rebuildable
  `system.knowledge` and index metadata.
- xtask order: mathlib → skills → knowledge, each feeding the next; `cargo xtask ci` runs all three in order and
  rejects the merge if any fails.
- Versions: mathlib uses semver with stable formula ids and no renaming; `knowledgeVersion` increases
  monotonically with the content hash; skill version increments per object; CI cross-checks all three.
- Failure messages must be locatable: missing source/test/usedBy names the formula id; skill drift shows the
  field diff; knowledge traceability failure shows the entry path and source registry.

## Implementation order and acceptance

- **M13 (mathlib).** First register existing formulas from `frames`/`astro`/`access` as FormulaSpecs with sources
  and tests, then add new formulas; `xtask mathlib` is a gate from day one, preventing "implement first, add
  sources later".
- **M14 (knowledge + skills).** Generate skills and the knowledge pack from M13's registry and the existing
  CommandSpec/schema; connect UI/CLI/MCP read-only search and AI's `system.knowledge` reading; cover the 12
  object skills.
- **Acceptance.** Gate 9 requires: every mathlib formula has a source/test/use site; every object skill matches
  CommandSpec; AI can answer from skills with citations; all pass on Windows/macOS/Linux.
- **Regression.** Formula test vectors, skills generation consistency, knowledge pack rebuild and search smoke
  tests all join CI; real AI calls remain evaluated in the owner environment only, while mocks cover citation
  and degradation paths.

## Boundary with clean room, the library and AI

- **Clean room.** Formula sources are citations, not copies; never put textbook/standard text into FormulaSpec
  or docs; examples and test vectors are self-authored or from public test sets with the source noted.
- **Standards library.** The user standards library and the system knowledge pack are two kinds of data: user
  content versus project-generated artefacts; AI may cite both, but citation format must distinguish doc from
  formula/skill.
- **AI.** AI only consumes the knowledge pack read-only and never modifies or generates the registry; command
  suggestions must pass schema validation; off-by-default, consent and no-auto-execution rules are unchanged.
  Knowledge and mathlib remain usable without AI.

### Impact on existing crates

- Existing formula implementations in `frames`, `astro` and `access` are registered in mathlib progressively:
  pure scalar/geometry/numerical parts move into or call mathlib, while domain orchestration (objects, time
  intervals, access solving) stays in the original crate; mathlib does no IO and does not depend on the object
  model.
- Migration proceeds domain by domain, with the same test vectors comparing results before and after each step;
  mathematical semantics must not change in a migration PR, avoiding regressions hidden as "incidental formula
  edits".
- `used_by` is filled in by xtask (which crate/command/skill uses the formula); callers must not duplicate a
  formula implementation, and duplicate implementations found in review are required to migrate.
- The acceptance criterion for migration is numerically identical results within existing tolerances; any
  difference must state the reason and add new test vectors.

### Release and versioning strategy

- Once the API and FormulaSpec schema are stable, mathlib is released independently under semver and can become
  a craft-libs member; until then it ships with the application version.
- The FormulaSpec schema is versioned: new optional fields are minor; changing the semantics of existing fields
  is major; formula ids are stable, with deprecated formulas keeping a marker and a replacement id.
- The knowledge pack ships with the application and `knowledgeVersion` increases monotonically; skills are not
  released separately but generated by the build; `docs/mathlib.md` is generated by xtask and release notes list
  added/changed formula ids.
- Release checks: `xtask mathlib/skills/knowledge` all green, docs match the registry, citation links are
  format-valid; the release package contains no user material, AI sessions or private data beyond the pack.

### Target benefits (target)

| Metric | Target | Description |
|---|---|---|
| Auditable public formula rate | 100% | Every formula has a source, test and usedBy, checked by the gate |
| Skill vs CommandSpec consistency | 100% | Generated + CI-checked; hand edits rejected |
| AI citation rate for object questions | 100% | Answers cite skill/formula, otherwise say there is no evidence |
| Rebuild consistency of generated artefacts | 100% | knowledge and skills rebuild from the registry |
| Human search usability | Same as AI | The same pack is usable when AI is off |

These are targets, replaced by measurements after delivery; they are not written as achieved before being
measured.

## Relationship to other ADRs

- **ADR 0001 (clean room).** FormulaSpecs cite public sources only and never copy text; skill examples are
  self-authored, never from STK help or DevKit examples. mathlib's provenance review follows the same process as
  the clean-room review.
- **ADR 0002 (CCSDS/kernels).** CCSDS and NAIF documentation are public sources for formulas; interpolation and
  coordinate-conversion formulas used by kernel reading may register their provenance in mathlib, while the
  implementation still belongs to `ephem`/`frames`.
- **ADR 0003 (library and DeepSeek).** The library is user content and the knowledge pack is a project-generated
  artefact; AI may cite both but must distinguish doc from formula/skill citations; consent, off-by-default and
  no-auto-execution rules are unchanged.
- **ADR 0004 (project formats).** `.sc` import only fills scenario objects and changes neither formulas nor the
  knowledge pack; import reports and formula provenance are two independent auditable lines.

## Consequences

- **Effort.** V0.1.0 M13 (mathlib) 65–105 agent-hours and M14 (knowledge + skills) 70–105; V0.1.0 totals
  1,260–1,950, full parity 3,840–5,890.
- **Auditability.** Every number traces to a formula id and source; every command/property traces to CommandSpec
  and the object schema; every AI answer traces to doc/formula/skill citations. Gate 7 directly checks these
  properties.
- **Drift prevention.** Skills and knowledge are generated artefacts; hand edits are rejected by CI; command,
  property and formula changes must update the registry and generated artefacts together, lowering review cost.
- **AI credibility.** AI no longer answers vaguely from the library alone but reads the system knowledge pack
  first; "which properties/commands/constraints/formulas does this object have" has a definite answer, and
  citations are verifiable. Humans search the same pack when AI is off, so capability is not held hostage by AI.
- **Cost and risk.** Organising formula provenance is long-term work needing domain review; source accuracy,
  versions and dead links need periodic checking; skill schema evolution needs migration; pack size and
  generation time grow with objects/commands; AI may still misuse formulas or be overconfident — mitigation is
  mandatory citations, "say there is no evidence" and no auto-execution.
- **Consistent basis.** The effort, dimension targets and acceptance gates above follow the project-wide basis;
  progress and milestones are in [ROADMAP.md](../../ROADMAP.md) and [roadmap.md](../../roadmap.md).
- **Public-library value.** mathlib can be reused by other Craft projects; MIT/Apache and pure Rust make it
  independently releasable, but the API and provenance schema must stabilise first.

**Conclusion.** The value of mathlib and knowledge/skills is not "one more library" but making every number,
command and object definition citable and verifiable; AI is simply the first consumer of these verifiable facts.

## Alternatives

**A. Keep formulas scattered across crates and documents, with comments only.** Rejected. Provenance and tests
cannot be machine-checked and review is not auditable; users and AI get no unified citation; comments go stale
fastest when implementations change.

**B. Make mathlib a registry only and keep implementations in business crates.** Rejected (V0.1.0). The registry
and implementations easily diverge, `used_by` cannot be filled automatically, the public library has little reuse
value, and tests cannot concentrate at the formula layer. Only with implementation and registry in one crate can
`xtask mathlib` check both.

**C. Hand-write skills instead of generating from CommandSpec/schema.** Rejected. Drift is inevitable; AI would
read stale commands/properties; review cannot guarantee consistency. Generation plus CI verification is the only
sustainable approach.

**D. Scrape STK help or DevKit content to generate skills.** Rejected. Copyright and clean-room rules; help text
is not copyable; generated artefacts must come from this project's registries and self-authored examples.

**E. Replace mathlib with an external math/orbit library.** Rejected. External libraries have no unified
FormulaSpec/provenance/units/used_by, and their licences may not be on the allowlist; orbit implementations must
be driven by public specifications and test vectors. mathlib's value is exactly "auditable", not "one more math
library".

**F. Train/fine-tune a model on the system instead of the knowledge pack + RAG.** Rejected. Privacy, cost,
updatability and explainability are all worse; the model goes stale and cannot cite; the pack + citations is the
more controllable approach.

**G. Split mathlib into a separate craft-libs repository immediately.** Deferred (not permanently rejected). The
API and FormulaSpec schema are not yet stable; iterate in this repository first and release through the
craft-libs process once stable.

## References

- Vallado, Fundamentals of Astrodynamics and Applications (source for SGP4 and orbital mechanics)
- Public SGP4 test set: <https://celestrak.org/publications/AIAA/2006-6753/>
- IAU SOFA documentation (precession/nutation models, etc.): <https://www.iausofa.org/>
- IERS Conventions 2010: <https://www.iers.org/IERS/EN/Publications/TechnicalNotes/tn36.html>
- CCSDS standards catalogue: <https://public.ccsds.org/>
- Craft house rules (clean room, licensing, generated-artefact gates): <https://github.com/storytold/craft-contrib>
- Craft shared libraries: <https://github.com/storytold/craft-libs>

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: mathlib public library with provenance gate, knowledge/skills as a single source of truth with generation and verification, AI read-only consumption, licensing and release, consequences and alternatives |
