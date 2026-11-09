# Scientific exchange: CCSDS Blue Books and original NAIF data

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** Owner-approved design constraint; individual readers, writers, solvers and services still require implementation/verification. English draft pending human review.

## 1. Governing rule

Scientific exchange for every model directly adopts applicable CCSDS Blue Book definitions, message formats and official schemas. Reuse prescribed meanings, types, units, conditions and extension mechanisms without inventing parallel scientific standards or a default custom Protobuf/DYN-style exchange layer. Web, standalone, CLI and backend follow the same rule.

Adopting the complete CCSDS corpus means identifying applicable documents, revisions, options and dependencies, not enabling incompatible historical editions or unrelated protocols together. Applicable Blue Book requirements govern; Green Books explain, and other document colors retain their stated roles rather than becoming competing field standards.

Models without an identified Blue Book mapping become explicit standards gaps with purpose and boundaries. Do not insert arbitrary fields into standard messages or claim CCSDS conformance. Review the corpus and standard extension mechanisms before enabling exchange; unresolved requests remain unavailable.

## 2. Baseline and model mapping

This iteration uses pinned documents in the local read-only corpus; see the [library index](ccsds-standards.md) and [checksums](../ccsds-standards.sha256). Cite clauses and write original summaries/synthetic tests without copying standard prose, tables or examples.

| Scientific content | Blue Book baseline | Design requirement |
|---|---|---|
| Orbit initial conditions, mean elements, ephemerides and comprehensive data | ODM 502.0-B-3: OPM, OMM, OEM, OCM | Validate each message's evaluation prerequisites; map OCM trajectory/physical/covariance/maneuver/perturbation/estimation blocks by clause |
| Attitude parameters, series and comprehensive data | ADM 504.0-B-2: APM, AEM, ACM | Preserve frame direction, attitude/rate representation, interpolation/propagation and block semantics |
| Tracking observations | TDM 503.0-B-2 with pinned corrigenda | Preserve participants, signal paths, time tagging, observables and corrections |
| Standard XML exchange | NDM/XML 505.0-B-3 | Use official qualified/unqualified schema sets compatible with message versions; pin dependencies/hashes |
| Time codes | 301.0-B-4 with pinned corrections | Specify scale, epoch and encoding; encoding does not establish time accuracy or policy validity |
| Conjunction, re-entry and pointing requests | Applicable revisions of 508.0-B-1, 508.1-B-1, 509.0-B-1 | Preserve the adoption matrix's actual direction limits; this rule creates no analysis/writer capability |

This is scope, not an implementation or conformance claim. OCM corrects a historical omission; status depends on the [adoption plan](ccsds-parity.md) and actual evidence. Pin and map SANA frame/center/representation vocabulary rather than exporting internal enum names unchanged.

## 3. Messages, computation and original inputs

`formats::ccsds` owns standard reading, validation and writing. Rust computation values directly carry standard meanings and explicit source contexts; parse once and reuse. These values implement the standards, not a new standard. Required time/frame/origin/unit transformations still use domain modules with recorded versions/accuracy. Callers do not duplicate parsers or repeatedly translate science into custom JSON/Protobuf models.

Cross-client commands carry standard scientific payloads or artifact references instead of a second JSON orbit, attitude or covariance array in task envelopes. UI forms and local commands may use memory values without bypassing standard exchange through control APIs. Solver implementation settings absent from standards remain explicitly identified software conventions, not claimed CCSDS fields.

NAIF/SPICE remains the core original-data source. Preserve, verify, index and evaluate its read-only native kernels instead of converting every file to obtain a common extension. When exchanging derived ephemerides/attitudes, backends emit applicable CCSDS messages and report coverage, representation and accuracy changes. SPK, CK, PCK, FK, LSK, SCLK, IK and DSK support is declared individually; admission to storage does not imply evaluation support.

Project organization, task status, cache indexes, content identity, authentication and GPU buffers are implementation information, not automatically CCSDS scientific fields. Review applicable service/packaging standards first; necessary additions stay separate from scientific payloads and preserve their meanings. Native `.stkcraft` schema follows the integrated production constant and verified migration rules; this design defines no replacement schema or CCSDS project format. See [design realignment](design-realignment.md) for parallel snapshots.

## 4. Propagation and evaluation contracts

- OPM enters compatible dynamics propagation from its epoch state and available parameters; supplementary osculating elements never silently replace that source.
- OMM uses its declared mean-element theory and matching parameters; unsupported theories fail instead of defaulting to two-body or SGP4.
- OEM evaluates within declared coverage/usable intervals with appropriate interpolation. Outside-span propagation requires an explicit model and prepared inputs, not implicit extrapolation.
- OCM selects interpolation/compatible propagation according to its blocks, preserving physical, covariance, maneuver, perturbation and estimation relationships.
- APM, AEM and ACM validate their respective parameter, series and comprehensive prerequisites rather than reducing every input to ordinary quaternion interpolation.

Standard validity, scientific readiness and evaluator support are separate decisions. Metadata-only messages or permitted unknown values may be valid without defining a computable orbit. Apply prescribed defaults from the pinned standard and record their origin; other absent values remain absent.

Submission, cancellation, progress, reconnection and artifact management follow the [shared-backend design](runtime-and-data-services.md), with applicable CCSDS service standards reviewed first. MAL 521.0-B-3's abstract patterns are not a specific numerical-propagation RPC or our existing HTTP/WSS implementation. Do not claim MAL support without corresponding verification.

## 5. Both clients and incremental retrieval

Both frontends share standard-message reading and semantic validation. Request bounded scientific artifacts by time using message/segment forms allowed by the selected Blue Books. Never truncate XML/KVN arbitrarily and call fragments valid messages. Task/revision identities, resource hashes and authorization stay in the implementation control boundary, without a competing orbit-record format or nonstandard scientific fields.

After reading scientific states, build in-memory views and GPU geometry. Buffering, cameras, picking and display interpolation remain client responsibilities; display values never become scientific inputs. Custom binary trajectory protocols and `.proto` scientific master formats are not the default. Measure standard-message handling, parse reuse, caching and request windows before considering applicable standard encodings/transports; guessed performance never justifies silently replacing the standards.

Original-kernel verification blocks and scientific-message time segments are distinct. Blocks retrieve exact pinned bytes; standard segmentation preserves meaningful exchange. Chunking never authorizes kernel rewriting or missing required metadata.

## 6. Interface control and conformance evidence

Trace every capability through pinned document/hash, clause, standard field/message, Rust representation, validation, test and actual support. Interface-control records specify message/format/version, standard options, frame/time/unit, model theory, coverage/interpolation, uncertainty/maneuvers, errors/conversion loss, transport limits and failure behavior.

Use ODM 502.0-B-3 Annex A's implementation statement for its requirements. NDM/XML 505.0-B-3 Annex A provides no separate ICS; consult constituent message standards. Project-invented levels, XSD validation, successful decoding or passing CI do not establish full conformance or scientific accuracy.

Local reading references: 502.0-B-3 sections 3.1, 4.1, 5.1, 6.1–6.2 and Annexes A/I; 504.0-B-2 sections 3.1, 4.1, 4.2.4.8 and 5; 505.0-B-3 section 3.1 and Annexes A/I; 521.0-B-3 section 1.2. Official references: [ODM](https://ccsds.org/Pubs/502x0b3e1.pdf), [ADM](https://ccsds.org/Pubs/504x0b2.pdf), [NDM/XML](https://ccsds.org/Pubs/505x0b3e2.pdf), [MAL](https://ccsds.org/Pubs/521x0b3.pdf), [SANA schemas](https://sanaregistry.org/r/ndmxml/). These pinned sources are not a latest-edition audit.

This iteration changes design constraints only. It implements/runs no new parser, solver, schema validator or network service, downloads no kernels, publishes no resources and changes no file formats. English is an engineering draft requiring human review before publication.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-09 | major | Adopt Blue Book scientific exchange, preserve original NAIF inputs, withdraw default custom Protobuf, and include OCM and clause-level acceptance |
