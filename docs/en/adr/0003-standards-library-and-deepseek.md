> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# ADR 0003: User standards library and DeepSeek integration

- **Status:** Accepted (2026-11-08)
- **Date:** 2026-11-08
- **Scope:** From V0.1.0 (C13 user standards library, C14 DeepSeek integration)
- **Related:** [architecture.md](../architecture.md), [ai.md](../ai.md), [standards-library.md](../standards-library.md), [ADR 0001](0001-clean-room-and-open-standards.md), [ADR 0002](0002-ccsds-first-and-spice-kernels.md)

## Context

This round the user gave two high-priority instructions: first, CCSDS is an international standard and must be
fully complied with and enter V0.1.0; second, the software must support a library of standards material the
user supplies and treat it as standards, with DeepSeek as the first large model integration. The first is
handled by [ADR 0002](0002-ccsds-first-and-spice-kernels.md) (the whole CCSDS family and NAIF/SPICE kernels
enter V0.1.0); the second needs a new decision: how user material is ingested, cited and verified, and how AI
uses it without breaking privacy or reproducibility.

Existing conditions: the machine already has 496 CCSDS standard PDFs (244 document numbers), public STK DevKit
documentation and NAIF documentation; the project is MIT OR Apache-2.0, requires clean room, a licence
allowlist, no unsafe, cross-platform (including WASM), and "never crash". These conditions force the library
to be read-only, local-first and auditable, and AI to be off by default, explainable and non-executing.

Three questions need fixing: how the library is stored and indexed, how the first AI provider is integrated,
and what must not be done. The third matters most — model integration easily crosses "user material never
leaves the machine" and "AI never operates the scenario for me", so this ADR turns the boundary into checkable
rules.

## Decision

### 1. Local read-only standards library (standards crate)

- **Location and read-only.** Default user-level `~/.stkcraft/standards/`, optional project-level
  `./standards/`; mounted read-only, import and indexing never modify the user's files, and directory
  traversal and symlink escape are rejected. Library content is not written into project files; provenance
  records only document number, version and SHA-256.
- **Supported formats.** PDF (text layer extraction only, no OCR; scanned files explicitly report "no text
  layer"), plain text/Markdown, XML/XSD, CCSDS KVN, JSON/JSON Schema. PDF extraction reuses the shared crate
  `craft-pdf` (MIT OR Apache-2.0) and introduces no C library.
- **Metadata.** Each entry records: SHA-256, filename, format, size, page count (PDF), document number and
  version (user-overridable), title, origin, licence/redistribution flag, import time and text-layer status.
  Document number and version are the primary key for citation and verification; the hash is the evidence
  that content is unchanged.
- **Index.** Metadata and inverted index live in `redb` (MIT OR Apache-2.0, pure Rust); full-text search uses
  our own inverted index (mixed character/word for Chinese, word-based for English, BM25 scoring), with no
  SQLite or any C database and no cloud vector store. The index can be rebuilt entirely, and rebuilding needs
  no data beyond the user's files (other than re-extracting text).
- **Uses.** ① Conformance/version checks: a user can declare "this project adopts NDM 502.0-B-3" and reports
  and scenarios cite that declaration; ② provenance: reports name document number + version + SHA-256 (and page
  when needed); ③ AI RAG corpus. All three share one metadata set and index.
- **Library as standards.** User material is treated inside a project as "user-declared standards" and shown
  alongside public CCSDS standards; conflicts are presented side by side with sources labelled, never silently
  adjudicated. Missing material or a hash mismatch marks citations `unverified`, never "valid".
- **Licensing.** Users are responsible for material they supply; the application records only the licence flag.
  Material marked "not redistributable" never enters an export package, a corpus repository or a release
  artefact and is filtered again before any external send (AI).

### 2. DeepSeek first, replaceable providers

- **Contract.** Provider capabilities are defined by the shared `craft-ai-core` crate (request, streaming,
  cancellation, usage, error mapping); the `ai` crate depends only on the contract, not on vendor SDKs.
- **DeepSeek.** The only V0.1.0 provider, using the OpenAI-compatible `/chat/completions`; default model, endpoint
  and API version follow 2026 official documentation, labelled "to be verified", and users may override them.
  Streaming is optional; connect 10 s, first token 30 s, total 120 s; retry at most twice for network errors/
  429/5xx; local token-bucket limiting (default 10 per minute, 200 per day).
- **Replaceable.** Other providers extend through the same contract; each provider needs a separate licence and
  data-processing review and its own ADR; V0.1.0 delivers no other provider and promises no non-OpenAI-
  compatible API.
- **Errors never panic.** Provider failure returns an error with a code (`ai_no_key`, `ai_timeout`,
  `ai_network`, `ai_rate_limited`, etc.) and the session stays usable; offline or without a key, only local
  search results are shown.

### 3. AI never auto-executes, is off by default and requires explicit consent

- **Suggest, never execute.** AI can only produce CommandSpec suggestions (id + params + reason + citations),
  validated by the `ai` crate against the command catalog; only after the user confirms in the UI does normal
  `engine.execute` run, entering the undo stack. AI never calls the engine directly, never edits or saves the
  scenario and never downloads automatically.
- **Off by default.** AI is off on first start; without a key, consent or connectivity, the entry point shows
  why and degrades. The library, CCSDS, kernels and numerical computation do not depend on AI at all.
- **Explicit consent.** First enablement shows a preview of "what will be sent" (scenario summary fields, snippet
  range, endpoint and model, streaming or not); consent is recorded only after confirmation; changing endpoint,
  model or scope requires reconfirmation; consent can be revoked.
- **Key and logs.** The key is stored only in an owner-readable (0600) settings file or an environment variable;
  it never enters logs, project files, protocol responses or crash reports. Request logs record metadata only
  (provider, model, token counts, status, citation ids), never prompt or answer bodies, and can be cleared with
  one action.
- **Data boundary.** The library and scenario never leave the machine by default; sending requires "enabled +
  agreed scope + this request inside the scope". Non-redistributable material never enters external snippets.
  DeepSeek-side data processing is governed by its privacy policy, which the user reads; STKCraft makes no
  promise on a third party's behalf.

### 4. Licence and dependency boundary

- **New allowed dependencies:** craft-pdf, craft-ai-core (shared, MIT/Apache), redb (MIT/Apache), sha2, ureq or
  reqwest + rustls (MIT/Apache), plus the existing serde_json and flate2. All are inside the Craft licence
  allowlist.
- **Explicitly not done:** no SQLite or any C component; no cloud vector store/hosted RAG; no MPL-2.0 or
  AGPL-3.0 dependency; no bundled model weights; no local inference model distribution (V0.1.0).
- **Clean room and user content.** AI and the library do not change the clean-room rules: never read the STK
  installation, never copy standard/help text; user material is the user's own content, which the application
  only indexes and cites, never packages or redistributes.
- **Dependency review.** New dependencies are still checked for licence, size and necessity per house rules;
  the HTTP client is used only by the `ai` crate; `standards` and `engine` never go online.

### 5. Relationship to CCSDS, kernels and "standards"

- Public CCSDS standards and NAIF documentation remain the implementation basis; the user library is
  "user-declared standards/reference" and the two are labelled separately in the UI and reports, never merged.
- The library supports verification and citation; it never replaces deterministic computation. Numerical results
  come only from the engine, `formats::ccsds` and `ephem::kernel`; AI must not generate or modify numbers.
- Kernel data (SPK/BPC/PCK, etc.) and the library are two kinds of data: the former is read-only ephemeris/
  coordinate data, the latter documents and index; both carry SHA-256 and neither enters the main repository.

### 6. Implementation order and acceptance

- **Library first, AI after.** Only after M10 completes import, hashing, metadata, indexing and provenance is
  there a usable corpus for M11; the AI retrieval interface depends only on the stable `standards` interface,
  never on a specific index implementation.
- **Consent before network.** The network client is initialised after the consent gate; without consent the
  `ai` crate creates no provider instance, and tests prove zero requests with a mock.
- **Citations before answers.** Citation location and "say there is no evidence" come before command
  suggestions; answers without citations must not contain claims such as "the standard says".
- **Acceptance.** Gate 6 of the acceptance gates covers: import user material → index/hash/version correct →
  answers cite document number and hash; no key/offline degradation; AI never auto-executes commands. Gate 5
  covers CCSDS/kernel interoperability and together with this ADR forms the evidence for "standards are
  trustworthy".

## Consequences

- **Effort.** V0.1.0 adds M11 (user standards library) 100–155 agent-hours and M12 (AI/DeepSeek) 110–173;
  V0.1.0 totals 1,260–1,950, full parity remaining 3,840–5,890 (the effort basis was updated by the fourth
  round). Feature breadth ≈17% (≈90/540), feature depth ≈24% (24.05), readiness ≈27% (27.1), mainstream
  practitioners ≈23%, essentials users ≈38%; file and interoperability dimension 36%, AI feature dimension
  40%. These are targets, replaced by measurements after delivery.
- **Dependencies and size.** The redb index and PDF text cache take disk space (1,000 documents estimated at
  hundreds of MB); craft-pdf extraction is CPU-intensive and first indexing is slow, so progress and
  cancellation are needed; the build gains two shared-library dependencies, still inside the allowlist.
- **Privacy.** Local-first means zero external sends by default; the cost is that AI capability depends on the
  user configuring it and consenting, which has a first-use learning cost. The audit log and one-action clear
  reduce the risk of "forgot to turn it off".
- **Maintenance.** Provider endpoints, model names, prices and API versions change and must be tracked and
  labelled "to be verified"; prompts and evaluation sets evolve with the library and the command catalog; the
  index schema needs migration; PDF text-layer quality differences must be reported visibly to users; unusual
  formats, encrypted PDFs and huge files need error messages and documented limits.
- **Risks and mitigation.** Prompt injection (library text treated as instructions) → data/instruction boundary
  markers and structured validation of command suggestions; data leakage → off by default, send-scope preview
  and pre-send filtering; runaway cost → local rate limits, token budget, visible cost; model hallucination →
  mandatory citations, "no evidence" answers, numbers only from the engine; user-material licensing disputes →
  licence flags and exclusion from exports/corpus.
- **Positive.** The library makes "standards basis" verifiable, citable and versionable; AI makes search and
  scenario explanation usable without taking control of the scenario from the user. Neither introduces a
  closed-source runtime dependency.

### Impact on dependencies and releases

- The release package gains the size of craft-pdf, craft-ai-core, redb, the HTTP client and rustls (estimated:
  a few MB), without model weights or user material; release checks include "starts and completes all numerical
  work with no key, no library and no network".
- The library directory and AI configuration are user data and are not packaged with the application;
  uninstalling does not delete user material, and the documentation must explain paths and cleanup.

## Alternatives

**A. Use SQLite or a C database for metadata.** Rejected. It introduces a C component, breaking pure Rust,
cross-platform and WASM constraints, and adds unsafe/FFI risk; redb already satisfies metadata and index needs
under MIT/Apache. The library is not a high-concurrency service; an embedded key-value store is enough.

**B. Use a cloud vector store/hosted RAG.** Rejected. "Library and scenario never leave the machine by default"
is a hard constraint this round; a hosted service adds network dependency, recurring cost, data residency and
vendor lock-in; local inverted index + BM25 + scenario filtering meets V0.1.0 retrieval goals. If embeddings are
introduced later, the "never send" boundary must be solved first and a separate ADR written.

**C. Upload full text to the model without local retrieval.** Rejected. It maximises privacy and licensing risk
(a whole standard may not be redistributable); context and cost are uncontrolled; locatable citations
(document number/version/page/hash) are impossible; the model easily treats irrelevant content as evidence.
RAG's retrieval and citation are the precondition for "verifiable".

**D. Integrate another provider first (OpenAI/Claude/local model), DeepSeek later.** Rejected. The user
explicitly asked for DeepSeek first; the OpenAI-compatible contract already preserves replaceability; each
provider needs its own licence, data-processing and cost review, and V0.1.0 focuses on one. Others extend later
per ADR.

**E. Bundle a small local model and infer offline.** Deferred (not permanently rejected). Model weight size,
licensing, quantised quality and cross-platform performance all need independent evaluation; V0.1.0's offline
need is met by "local retrieval + explicit degradation". A future evaluation needs a separate ADR recording
weight licensing, memory and speed targets.

**F. Skip the library and let AI read only public standards.** Rejected. The user explicitly requires the
library of their own material to count as standards; without a local index there is no version check,
provenance or citation location; user material beyond public standards (internal specifications, project
documents) is the differentiating value.

**G. Use OCR/multimodal processing for scans.** Rejected for V0.1.0. OCR quality and licensing are complex and
costly; explicitly reporting "no text layer" for scans is more honest than producing wrong text. Multimodal is
deferred to a later version.

**Conclusion.** The library and AI are two capabilities of "trustworthy standards": the former makes the basis
verifiable, the latter makes it usable; neither changes the authority of deterministic computation, nor takes
user data off the machine.

## References

- DeepSeek open platform and API documentation: <https://platform.deepseek.com/>, <https://api-docs.deepseek.com/>
- OpenAI Chat Completions API reference: <https://platform.openai.com/docs/api-reference/chat>
- redb (embedded key-value store, MIT OR Apache-2.0): <https://github.com/cberner/redb>
- Craft shared libraries (craft-pdf, craft-ai-core): <https://github.com/storytold/craft-libs>
- Craft house rules (licence allowlist and clean room): <https://github.com/storytold/craft-contrib>
- CCSDS standards catalogue: <https://public.ccsds.org/>
- NAIF rules (kernel data and redistribution): <https://naif.jpl.nasa.gov/naif/rules.html>

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: local read-only library (redb + inverted index + craft-pdf), DeepSeek first with replaceable providers, AI never auto-executes, off by default with consent, licence boundary, consequences and alternatives |
