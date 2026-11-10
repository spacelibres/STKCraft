# Design realignment: standards, scientific core and shared backends

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** documentation correction within owner-approved direction; implementation requires separate acceptance. English draft pending human review.


**Integration update, 2026-11-10 (code 331dcba):** The merged code uses integer-nanosecond `Epoch`/`TimeSpan` and native schema 11, rejecting older schemas. Some numerical paths still use `TaiSeconds(f64)`; full time unification is pending. Older schema 8/9 and floating-only observations below describe earlier snapshots and do not override the [current time plan](time-system-plan.md). No source code is changed by this integration.

## 1. Conclusion and document authority

The old design contains conflicting assumptions: planned scope described as complete capability, native JSON presented as an equivalent CCSDS copy, offline browser limits applied to the entire Web product, and complex block infrastructure preceding a scientific workflow. Retain existing Rust algorithms, shared state and source-validation work. Correct these assumptions and downstream contracts without inventing another scientific exchange format.

The current path is **public scientific inputs with pinned provenance → shared Rust scientific core → applicable CCSDS scientific messages/products → local or remote backends → Web and standalone interaction/display**. User spacecraft initial conditions and TLE inputs retain their own sources and semantics. Not every input comes from NAIF, and originals are not all converted into CCSDS first.

Resolve conflicts by responsibility, rather than treating the newest file or an old table as permission to change direction:

| Material | Authority |
|---|---|
| Owner-approved scope and repository constraints | Pure Rust, public specifications, no silent scientific fallback, privacy and version governance |
| [Project plan](project-plan.md) and this record | Active phase, dependencies, conflict resolution and implementation handoff |
| [Scientific exchange](scientific-data-exchange.md) and [runtime contracts](runtime-and-data-services.md) | Scientific semantics versus control/deployment/resources; new interfaces remain proposed |
| [Corpus guide](ccsds-library-guide.md) and [adoption matrix](ccsds-parity.md) | Applicability, pinned baselines and approved directions, not implementation proof |
| Definitions, actual tests and measurements | Behavior of the identified code snapshot; an entry point alone does not establish conformance |
| Historical roadmaps, estimates, percentages and original ADR rationale | Traceability; conflicting provisions are corrected here rather than used to reschedule work |

This record changes no external standard and does not turn product decisions into CCSDS/NAIF requirements. Unmapped engineering models remain explicit gaps; unmeasured accuracy/interoperability remain `unverified`.

## 2. Inspected code snapshots

| Snapshot | Read-only observation | Documentation implication |
|---|---|---|
| Documentation baseline `efed3d1` | Native JSON with `scenario::SCENARIO_SCHEMA_VERSION = 8`; `TaiSeconds(f64)`; handwritten bounded XML reader; no OCM type/read/write entry found | ZIP, split integer/subsecond time, complete official XSD validation and OCM delivery are not established implementations |
| Parallel code commit `3abb5e5` | Adds externally constrained dynamics bindings and native schema 9; same time type/epoch | Preserve source-validation direction; reconcile actual schema, migration and interfaces after integration rather than overwriting code with schema 8 assumptions |
| Parallel uncommitted changes | Not used as completed evidence, modified or included here | Check subsequent commits and validation records rather than treating conversational progress as completion |

Evidence locations are the version constant and JSON I/O in `crates/scenario/src/lib.rs`, time definitions in `crates/time/src/lib.rs`, and `crates/formats/src/ccsds.rs` / `ndm_xml.rs`. These are dated observations, not continuous certification of another chat's future code. This iteration's CI covers the documentation branch only.

## 3. Drift register and correction

Corrected documentation does not mean the implementation acceptance conditions below have passed.

| ID | Original location and drift | Current decision | Implementation evidence needed |
|---|---|---|---|
| A01 | Architecture C11 full conformance, parity full-family completion and old checked milestones | Keep approved families and directions; accept individual revisions/encodings/fields/options; do not imply all 255 CCSDS series are implemented | Clauses, direction, entry points, positive/negative cases, interoperability and unsupported scope |
| A02 | Architecture/ADR 0002 uses OMM-like data for mean and osculating elements, promises native JSON 1:1 equivalence | Distinguish OPM/OMM/OEM/OCM; computation values preserve standard semantics; separate originals/derived representations; no blanket lossless mapping | No osculating-to-mean reinterpretation; report preserved, transformed, unsupported and lost information |
| A03 | Architecture promises unknown fields in legacy storage while rejecting every native-schema mismatch | Separate standard validity, support and readiness; an insufficient internal model does not invalidate the standard message | Retain source and report unsupported valid input; do not drop information and compute or promise arbitrary unknown structures can round-trip |
| A04 | Architecture forbids runtime XSD loading and relies on manual tables; old matrix defers XML Schema | Pin official schemas, dependencies, revisions, registries and hashes; use offline resources or traceably generated validation rules with interoperability checks | Structural/scientific validation separately; handwritten subsets are not complete XSD validation; reject entities, limits and unpinned external references |
| A05 | File-format/ADR/architecture tables omit OCM or conflate ADM structure | Include OCM; interpret APM/AEM/ACM separately by revision; grouping does not imply identical blocks | Clause coverage for OCM/ACM and AEM boundaries/interpolation; function existence or round trips are insufficient |
| A06 | Documents specify split i64/f64 time since J2000 TAI instead of actual f64 epoch; units described as display-only conversion | Zero is the `2000-01-01T00:00:00 UTC` instant, labeled `00:00:32 TAI`; distinguish J2000 TDB/TT and TAI midnight. Scientific boundary conversions remain necessary | Exact scale/epoch, frame/origin, units and covariance tests; no silent reinterpretation without explicit migration |
| A07 | Hardware plan makes Web a small, kernel-free read-only viewer | Full Web uses the shared backend; only offline Worker capability is bounded by local browser resources | Equivalent tasks/products, real browser startup/cancel/reconnect, authorization and quotas |
| A08 | ADR 0002 treats NAIF as optional, Type 13 as equally spaced and LSK as interpreting all labels | NAIF underpins formal natural ephemerides/geometry; kernel types have specific time semantics; Type 13 supports unequal-step Hermite; close task dependencies/coverage | Separately check readable files, decodable types, interpreted frames/time, closed dependencies and task coverage; no barycenter substitution for body centers |
| A09 | Runtime fixes a signed 1 MiB block protocol as an initial prerequisite | Start with scientific source selection and verified originals; local I/O/full-file caching can ship first; precise byte blocks need measurement and configurable sizing | Equal evaluation from full/partial storage; no model substitution; ordinary Web clients consume products without needing SPK byte services |
| A10 | Storage descriptions mix JSON, ZIP and schema 1/7/8 | Separate project organization from scientific payloads; actual writer follows integrated source/tests; ZIP successor is a separate proposal | Format/schema identification and explicit migration; unsupported versions reject without defaulting scientific values |
| A11 | Control endpoints, MAL patterns, resource lifecycle and science formats all called CCSDS interfaces | Review applicable services; software contracts own task identity/authentication/leases; MAL/bindings have separate adoption gates | Custom HTTP/WSS does not imply MAL/SLE/CSTS conformance; catalogs remain definition-generated |
| A12 | Old schedules override current constraints; PDF counts/CI/percentages imply completion | Separate research, contract, implementation and evidence; resolve core dependencies/semantics before feature expansion | Identify commits, tests, skipped scope and environments; knowledge generation does not generate functionality or certify science |

Type 13 correction follows the corresponding section of [NAIF SPK Required Reading](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html), paraphrased without copying body text/tables. CCSDS references remain the fixed local corpus and clauses in [scientific exchange](scientific-data-exchange.md), without a new exhaustive current-edition claim.

## 4. Seven persistent system contracts

1. **Complete scientific identity.** Separate object/body ID, dynamical host, origin, axis frame and camera focus; display does not choose mass parameters or model sources.
2. **Pinned time and provenance.** Lock scenario revision, selected models, time/frame/constants and data snapshots per task. Missing definitions/coverage report unavailable; explicit source changes create traceable configurations.
3. **Standard scientific exchange.** Use applicable native Blue Book messages and official schemas. Preserve allowed unknown/missing/default semantics without parallel JSON/Protobuf scientific definitions.
4. **Computation representations.** Rust values, GPU vertices and project organization are implementation details. An ICRF/km view is not all source-message information and must not redefine scale, covariance or segmentation.
5. **Shared backends.** One scientific core serves local/remote execution. Frontends use command/task/product contracts; playback interpolation is display-only. Process boundaries can evolve without duplicating science.
6. **Bounded preparation.** Initialization, standard resources, task resources and display windows have separate readiness conditions. Original validation, byte blocks and message intervals are distinct; PDFs are not mandatory startup inputs.
7. **Evidence-based state.** Distinguish design, compilation, parsing, readiness, numerical validation and conformance. Unavailable capability does not masquerade as low-accuracy success.

## 5. Current sequence and implementation handoff

Use targeted in-place corrections plus this central drift record. New appendices alone leave misleading instructions active; a wholesale rewrite risks losing valid constraints and evidence. This iteration changes neither stack nor feature scope and deploys no service.

| Location | Current work | Exit condition |
|---|---|---|
| P1a/P1b | Identity/host, existing bindings, correct time/frame/constants, provenance and coverage readiness | Shared access/report/display inputs; explicit missing/conflict errors; sources unaffected by camera/cache |
| Scientific exchange alongside P1b/P3 | Review existing OPM/OMM/OEM/OCM and ADM paths with state contracts before planning builds on them | Pinned clauses/encodings/options and official schemas; valid-but-unready, unsupported and lossy cases tested |
| P2 local execution/frontend | Bounded execution, result validity and responsive local calls before remote adaptation | Shared command/payload semantics; no stale result overwrite or UI-locked long solving |
| P2 dual clients | Web/native share backend contracts with local default and explicit remote modes | Real browser/native equivalent-task, authorization, reconnect and input-sync checks |
| Independent data distribution | Verified originals/full-file cache → task selection → measured need for precise byte service | No scientific semantic changes; unfinished block services do not block full local-original workflows |
| P3/P4 | Complete approved planning workflow before expanding models, stations, communications and other domains | Public basis, applicability and independent acceptance; no PDF-count-based launch expansion |

The code chat can use A01–A12 as acceptance questions, with small iterations and independent regressions. This chat owns documentation, mappings, acceptance requirements and status consistency; it does not modify another workspace's source/uncommitted work or mark implementation exits complete.

## 6. Change and verification boundary

Correct source documents and English mirrors and add this handoff record. Apart from mandatory PATCH/changelogs/generated knowledge, no application code or native schema changes occur. Versions belong to the current branch; reconcile later numbers through [version policy](versioning-and-changelog.md) when integrating parallel work. Equal version numbers do not establish equal content.

CI checks software/document/version quality. It does not execute every scientific or dual-client acceptance condition here or certify another code snapshot. Current standards, source authenticity, external-kernel vectors, actual browsers/platforms, performance and STK oracle results need separate evidence. Owner-specified time policy is unchanged; only representation and the policy/standard boundary are corrected.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Record A01–A12 evidence/corrections; align standards, provenance, science and frontend boundaries and implementation handoff while retaining approved scope and foundation-first order |
