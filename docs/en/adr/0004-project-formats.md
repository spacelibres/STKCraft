> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# ADR 0004: Boundary between the STK project format, our project format and CCSDS

- **Status:** Accepted (2026-11-08)
- **Date:** 2026-11-08
- **Scope:** From V0.1.0 (C17); XFDU evaluated from V0.2.0
- **Related:** [architecture.md](../architecture.md), [file-format-parity.md](../file-format-parity.md), [ADR 0001](0001-clean-room-and-open-standards.md), [ADR 0002](0002-ccsds-first-and-spice-kernels.md)

## Context

The user raised three points: parity with STK requires reading STK's project format; we also need our own
project format; if CCSDS has a project standard format, adopt it. These map to import, our own format, and the
standards boundary.

Verified facts:

- **An STK scenario is a folder, not a single file.** `.sc` is the scenario object (time, units, environment,
  object index); each object in the directory stores its own file (satellites `.sa`, facilities/sensors/targets
  with their own extensions), and the workspace layout is stored separately as an Excel Workbook. `.sc`/`.sa`
  are XML-style serialization, but **there is no public schema**; public material only says "a scenario object
  plus one file per object".
- **`.vdf` and `.vd` are different things.** `.vdf` is a Visual Data File (a packaged container for STK Viewer,
  possibly encrypted/Viewer-limited); `.vd` is a Vector Data File (a vector data table in ASCII keywords).
  Both differ from `.sc`.
- **CCSDS has no project standard.** CCSDS defines message, data, time and packaging standards; the NDM family
  is a data exchange standard. The closest packaging standard is XFDU (CCSDS 661.0-B-1, XML Formatted Data
  Unit), a data-unit packaging standard, not a project model; it cannot express the object tree, scenario
  settings or operation history.
- **Clean-room boundary.** Never read the STK installation contents, never disassemble, never copy help text; a
  user-supplied `.sc` file is user data that may be parsed by "black-box structural observation", without
  promising a complete schema.

We must therefore decide how far V0.1.0 `.sc` import goes, how our own format is defined, and what role CCSDS
plays in project formats. Answering the three separately avoids mistaking a "data exchange standard" for a
"project standard".

## Decision

### 1. STK `.sc`: V0.1.0 read-only import (best-effort, graded fidelity)

- **Directory sniffing.** Open the user-supplied directory, enumerate entries (cap 4,096 entries, 64 MiB per
  file, 512 MiB total), identify the main scenario file and object files; execute no embedded content, follow no
  symlinks, reject path traversal.
- **Parsing strategy.** Conservatively parse XML-style content (bounded depth, element count and attribute
  length), extracting only what maps unambiguously: scenario time range and units, object names/types/hierarchy,
  recognisable properties, derivable orbit state (e.g. explicit state vectors, classical elements or TLE);
  fields that cannot be determined are left at defaults rather than guessed.
- **Fidelity grades.** Each object gets A–D: A means object/time/key properties/orbit fully mapped; B means
  object and time correct with some properties defaulted; C means only object and name recognisable, properties
  and orbit unusable; D means unrecognised (report only). The import result is an item-by-item report listing
  each object's grade, reason, skipped fields and suggestions.
- **Unknown items reported one by one.** Unknown object types, unrecognised properties, corrupted files and
  encrypted/protected content all enter warnings/reports; never silently dropped, never faked as success.
  Partial import is allowed, but the report must tell the user what is missing.
- **No write-back, no crash.** `.sc` is never a save target; import is read-only, never modifies user files,
  never writes temporary files into the original directory. Any parse failure returns a locatable error (file,
  object, position), never panics, never "ignores the whole scenario".
- **Never commit STK-generated files.** Import test samples live only in the corpus (user-supplied/synthetic);
  the main repository commits no STK artefacts; documentation copies no STK help text.
- **No complete fidelity.** V0.1.0 promises no `.sc` round-trip and no coverage of every object type and
  property; complete import and write-back are deferred to V0.6 deepening (if any), with a separate evaluation
  of EULA and clean-room boundaries.

### 2. `.stkcraft`: the only native project format

- **Container.** ZIP + versioned `project.json` + `manifest.json` + `assets/` + `preview.png`; the manifest records
  `schemaVersion`, `appVersion`, EOP/leap-second/CCSDS/kernel/mathlib/knowledge versions.
- **Hardening.** Read limits (entry count, per-entry and total uncompressed size, path safety), no symlinks,
  atomic writes (staging + fsync + rename), schema migration chain (upgrade old versions, reject new ones) and
  preservation of unknown fields.
- **Ownership.** The format is publicly defined by this project (MIT OR Apache-2.0) and depends on no STK schema;
  users can export, diff and archive it long-term without vendor lock-in.
- **CCSDS alignment.** Object state is stored in CCSDS-aligned structures (OMM/OEM/ADM/TDM style) to ease
  import/export mapping, but the file itself is native JSON, not a CCSDS wrapper.

### 3. CCSDS's role in project formats: no project standard, XFDU only a candidate

- **Explicitly record: CCSDS has no project standard.** Record this fact in
  [ccsds-parity.md](../../ccsds-parity.md) and [ccsds-standards.md](../../ccsds-standards.md) so NDM is never
  mislabelled a project format.
- **NDM is a data exchange standard.** Planet orbit, attitude, tracking and conjunction data go through
  `formats::ccsds`; that is not a project model.
- **XFDU (661.0-B-1) is only an export/archive packaging candidate.** V0.2.0 evaluates packaging reports,
  ephemerides and scenario snapshots as an XFDU archive for external organisations; even if adopted, it is an
  export-side wrapper that neither replaces `.stkcraft` nor changes the internal model.
- **No promise.** V0.1.0 delivers no XFDU read/write; adoption depends on the V0.2.0 evaluation and user needs.

### Import workflow and reporting

- **Entry points.** The UI's "Import STK scenario", the CLI's convert (experimental switch) and the headless API
  share one formats-layer entry point; all are read-only and never write to the original directory.
- **Steps.** ① Directory pre-check: determine whether it is a `.sc` directory, enumerate entries, check size/
  permissions/symlinks; ② sniff: identify the main scenario file, object files and Workbook; ③ conservative
  parse: parse only clearly recognisable structures and properties; ④ map: time range/units/object tree/
  derivable orbits; ⑤ report: per-object fidelity grade, skipped fields, suggestions; ⑥ commit: open the import
  result as a new scenario; failure never overwrites the current scenario.
- **Errors.** Missing/unreadable directory returns `io_error`; no recognisable main file returns
  `unsupported`; exceeding size/entry/depth caps returns `limit_exceeded`; encrypted or protected content
  returns `unsupported` with an explanation; a single object failure does not abort the whole import but is
  summarised in the report; in no case panic or write to the original directory.
- **Report fields.** File path, object path/type, fidelity grade, reason, missing-field list, skipped-file list,
  total warning count, suggestions (e.g. "orbit cannot be derived; enter elements manually"). Reports can be
  exported as text/JSON for audit.
- **No write-back.** Import is read-only; saving writes `.stkcraft` (explicit save-as) and leaves the original
  `.sc` directory untouched.

### Fidelity grade criteria

| Grade | Criteria | User-visible result |
|---|---|---|
| A | Time/units recognisable; all objects mapped; orbit state derivable and passing dimension/range checks | Usable for computation and display; report marks "import fidelity A" |
| B | Time/units recognisable; objects mapped; some properties defaulted or the orbit only derivable from TLE | Display and partial computation; report lists defaults |
| C | Only object names/types recognisable; properties and orbits unusable | Structural reference only; not used in computation |
| D | Unrecognised (unknown type, corrupted, encrypted) | Appears only in the report; never enters the scenario |

Grades are produced automatically by the parser, never self-assessed by the user; the report must include the
basis. Any object whose key fields were filled by guessing must not be graded A.

### CCSDS packaging versus project model

| Need | NDM family | XFDU 661.0-B-1 | `.stkcraft` |
|---|---|---|---|
| Object tree/scenario settings/window layout | Not expressed | Not expressed (packages data units only) | Expressed, native JSON |
| Orbit/attitude/tracking data | Expressed (exchange standard) | As packaged data | Stored in NDM-aligned structures |
| Versioning and migration | Message version | Package manifest | `schemaVersion` + migration chain |
| Purpose | Data exchange | Export/archive packaging candidate | Native save and working format |

Conclusion: even if adopted, XFDU is only an export-side wrapper; the project model must be carried by
`.stkcraft`.

## Relationship to clean room, EULA and data ownership

- **Read-only user data.** A `.sc` file is the user's own data; parsing happens only on explicit import, never
  reads the STK installation, never decompiles, never copies help text or samples. Both the import result and the
  original file stay on the user's machine.
- **Test samples.** Only synthetic scenarios and samples the user explicitly provides; the main repository
  commits no STK-generated files; the corpus lives in a separate repository with origin and authorisation status
  recorded.
- **EULA risk.** No complete-compatibility promise and no "STK-compatible format" marketing; only "experimental
  read-only import + graded fidelity". Whether parsing a user-supplied `.sc` file is permitted is for the user to
  judge under their licence; documentation states this clearly.
- **Data egress.** Imported scenarios never enter the library or AI context by default; only explicit user
  action can let AI use them, following the consent and send-scope rules in [ai.md](../ai.md).

## Impact on the UI, CLI and automation interfaces

- **UI.** The import wizard shows an item-by-item report and fidelity grades; objects enter a new scenario only
  after user confirmation; there is no "write back to `.sc`" entry point.
- **CLI.** The convert/import path needs an explicit experimental switch; a successful import returns 0 even when
  it contains C/D objects (the report explains), while unreadable/over-limit/unsupported return 3/4/5; the report
  supports `--json`.
- **Headless and MCP.** Import is a local read-only operation callable by commands and tools; the report is
  returned as a result and never changes the existing scenario or triggers the network.

## Consequences

- **Effort.** V0.1.0 M9 (STK project import + `.stkcraft` hardening) is estimated at 45–70 agent-hours; V0.1.0
  totals **1,260–1,950**, full parity **3,840–5,890**. Feature breadth ≈17% (≈90/540, including STK-import
  commands); the "file and interoperability" dimension target is 40%.
- **Acceptance.** Gate 7 of the 9 acceptance gates requires: STK `.sc` import yields an item-by-item fidelity
  report; `.stkcraft` round-trips consistently (numbers and view). A missing report or missing items counts as a
  failure.
- **User value.** Users can migrate with existing STK scenarios, reducing lock-in; the import report makes "how
  much can be read" transparent instead of claiming "full compatibility". Import never modifies the original
  file, so users can import repeatedly, compare reports and then decide whether to migrate to `.stkcraft`.
- **Risks.** Without a public schema, import is necessarily incomplete; STK version differences change fields;
  users may expect complete fidelity; EULA and clean-room boundaries need continuous review. Mitigation: graded
  fidelity + item-by-item reports + read-only + no promises, clear documentation, synthetic/user-provided samples
  only.
- **Maintenance.** Every STK major release needs regression with user-provided samples; import code and tests
  must stand alone without an STK installation; negative tests for corrupted/oversized/encrypted input join CI.
- **Positive.** Our own `.stkcraft` stays fully controllable, auditable and cross-platform; CCSDS carries only
  the data exchange it is good at; the XFDU evaluation does not block V0.1.0.

**Unchanged facts.** `.sc` import does not turn STK's object model into STKCraft's: internal types remain Scenario/
Satellite/Facility, etc., and import only fills them; STK proprietary property names never become public API.
Any proposal to "raise `.sc` fidelity" must first prove a public basis or user-sample evidence, not violate
clean room, and have item-by-item tests; otherwise it is rejected.

## Alternatives

**A. Skip `.sc` import and support only CCSDS/TLE.** Rejected. The user explicitly asked for reading STK's
project format; without import, migration cost becomes unacceptable and the entry point to "STK workflow parity"
is lost.

**B. Reverse-engineer the full `.sc`/`.sa` schema and read the STK installation.** Rejected. It violates clean
room and the EULA; installation contents are not readable; reverse-engineering a commercial file format carries
high legal risk. Only user-supplied samples are observed structurally, read-only, never written back.

**C. Deliver complete-fidelity import and write-back in V0.1.0.** Rejected (deferred). Without a public schema,
complete fidelity is unverifiable; write-back would modify user STK files with uncontrollable risk and
responsibility; V0.1.0's goal is "can read, can report, does not damage", with full interoperability deferred to a
later version and a separate review.

**D. Treat `.sc` as our own format, or write back to `.sc` directly.** Rejected. The format is closed, has no
schema and is constrained by copyright and the EULA; it would make the project depend on a competitor's private
format. Our own format must be `.stkcraft`.

**E. Adopt a CCSDS project standard (none exists) or use XFDU directly as the project format.** Rejected. CCSDS
has no project model standard; XFDU is a packaging standard that cannot express the object tree, properties,
time or operation history; treating packaging as a model loses semantics. XFDU remains an export/archive
candidate only.

**F. Use a third-party library to parse `.sc`.** Rejected. There is no public, clearly licensed `.sc` parser;
introducing a parser of unknown origin violates clean room and the licence allowlist; even if one existed, it
would not solve the root problem of "no public schema".

## References

- STK scenario-save explanation (public FAQ): <https://analyticalgraphics.my.site.com/faqs/articles/Keyword/How-to-save-a-scenario>
- PySTK scenario guide (public documentation): <https://stk.docs.pyansys.com/version/0.3/user-guide/create-load-scenarios.html>
- CCSDS XFDU (661.0-B-1) standards catalogue: <https://public.ccsds.org/>
- CCSDS NDM family (data exchange, not a project format): <https://public.ccsds.org/>
- Craft house rules (clean room and licensing): <https://github.com/storytold/craft-contrib>

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: STK `.sc` read-only import and graded fidelity, native `.stkcraft`, no CCSDS project standard and XFDU as candidate, alternatives and consequences |
