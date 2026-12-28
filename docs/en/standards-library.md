> **Last reviewed:** 2026-12-21 · **Last updated:** 2026-12-21 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# User standards library (Standards Library)

The current library supports read-only local mounts, digest lookup and physical PDF page citations. Its in-memory index reflects the bytes at mount time. Remount after editing files. See [acceptance notes](superpowers/plans/2026-12-21-mission-foundations.md).

## Implemented boundaries · 0.1.116

- `standards.mount` reads text, Markdown, JSON, XML and PDFs with a text layer. See [Limits](../../crates/standards/src/model.rs). Deduplicated text is capped at 128 MiB and document-term pairs at one million. Exceeding either aggregate limit fails the mount and retains the previous index. PDF page and text checks follow extraction. Per-stream decompression memory limits and OCR remain open.
- `standards.search` accepts a result limit of 1 to 100 and a nonempty query up to 4096 UTF-8 bytes. Results rank by summed frequency of distinct query terms, then relative path. Each document returns the earliest matching snippet within one page. Multiple terms allow partial matches.
- `standards.get` looks up a relative path or full SHA-256 digest. Supplying both requires matching content. Only PDFs accept one-based physical pages, counting covers and blank pages. With a page specified, character count and the first 500 characters refer to that page alone. Unknown versions remain `null`. Rust clients must handle `None` from `Document::citation`.
- The application rejects project, report, chart and screenshot writes into the current library. Existing targets matching the size and hash of indexed content are also refused, even independent copies. Workers recheck at staging and publication. Concurrent path replacement by other processes and external hard links to unindexed files still require filesystem protections.
- Redistribution declarations apply only to this mount and default to unknown. See [single-request AI consent](ai.md). Subsequent sections retain the initial C13 design targets. Persistent indexes, complete profiles and report citations remain future work.

Related documents: the built-in CCSDS library index in [ccsds-standards.md](ccsds-standards.md), CCSDS
conformance levels and test plans in [ccsds-parity.md](ccsds-parity.md), AI/DeepSeek provider, RAG and privacy
boundaries in [ai.md](ai.md), crate layering and input caps in [architecture.md](architecture.md), release package
contents in [releasing.md](releasing.md).

## Positioning

The user standards library is about "the user's own standards", not "built-in standards":

- **User-supplied.** Users put PDF, plain text/Markdown, XML/XSD, CCSDS KVN and JSON/JSON Schema into a local directory; STKCraft never copies, rewrites or deletes source files.
- **Local-first, read-only.** Material and index stay on the machine; by default no network, no upload, no writes into the user library directory. The application's own index and overrides live in the application data directory and can be deleted and rebuilt.
- **Three uses.** ① Version and licence checks (a user can declare "this project adopts NDM 502.0-B-3" or a kernel version); ② citation provenance for reports and scenarios (document number + version + SHA-256 + page); ③ AI retrieval corpus (read-only retrieval interface, see [AI retrieval interface](#ai-retrieval-interface)).
- **Not** a replacement for the built-in CCSDS library: the built-in library is the project-maintained set of 496 read-only PDFs with checksums (see [ccsds-standards.md](ccsds-standards.md)); the user library is the user's own files, and the two are never merged or copied into each other.
- **Not** a format converter, OCR tool or standard interpreter: scans without a text layer are never "guessed" into text; KVN/XML/JSON get text indexing only, and CCSDS semantic parsing is not performed here.

**Implementation ownership.** Library features live in the `standards` crate (L3); AI consumes them through
read-only interfaces of the `ai` crate (L4). This document defines data semantics, pipeline and acceptance; crate
layering, index storage, input caps and error types follow [architecture.md](architecture.md).

## Directory and scope

| Scope | Default path | Purpose | Writing |
|---|---|---|---|
| User-level | `~/.stkcraft/standards/` (Windows: `%USERPROFILE%\.stkcraft\standards\`) | Standards and material shared across projects | Read-only for the app; maintained by the user |
| Project-level | `<project>/standards/` | Material that travels with the project; takes precedence over user-level | Read-only for the app; maintained by the user |

- **Precedence.** When the same document number + version appears in both scopes with different hashes, the project level is used for verification and retrieval, and citations state the scope; both files are kept, never merged or overwritten.
- **Index location.** Metadata and inverted index live in the application data directory (target: `~/.stkcraft/index/standards.redb` and `~/.stkcraft/index/standards.inv/`), never in the user library or project directory; the index is derived data that can be deleted and rebuilt and never enters export packages or git.
- **Override location.** User overrides for document number, version, title, origin and licence are stored per SHA-256 in application settings, never written back to the library directory; overrides survive reindexing.
- **Scanning rules.** Recursion depth cap 8; skip hidden and temporary files; never follow symlinks pointing outside the library; never scan device files; keep filenames as they are, never rename.
- **Reserved filename.** `profile.json` is the reserved filename of the verification profile (see [Verification profile](#verification-profile)) and is not indexed as a document; users should not name ordinary material `profile.json`.

## Supported formats

| Format | Detection | Text extraction | Location | Notes |
|---|---|---|---|---|
| PDF | `%PDF-` magic + extension | Reuse shared `craft-pdf` (MIT/Apache) for the text layer | Page number | Scans without a text layer index metadata only and are explicitly marked `textLayer=none`; no OCR |
| Plain text | UTF-8 / BOM tolerant | Full text | Line number | Invalid UTF-8 rejected, never guessed with a local encoding |
| Markdown | Extension + text sniffing | Full text, heading hierarchy kept | Line number | No rendering, no embedded HTML/script execution |
| XML / XSD | XML declaration or extension | Element text, attribute values (bounded) | Character offset/line number | DTD and external entities disabled; XSD indexed as a document, no network schema validation |
| CCSDS KVN | Extension + text sniffing | Field names and values as text | Line number | Text index only; CCSDS semantic parsing belongs to `formats::ccsds`, not the library |
| JSON / JSON Schema | JSON parse + `$schema` sniffing | String values, key names | Character offset | No remote `$ref` resolution; duplicate keys rejected |
| Other | — | — | — | Explicitly report "unsupported format"; never import, never guess |

**Dependency boundary.** PDF extraction uses shared `craft-pdf`; metadata indexing uses `redb` (pure Rust,
MIT/Apache); hashing uses `sha2`; JSON uses `serde_json`; compressed streams use the existing `flate2`.
**No SQLite/C component and no MPL/AGPL dependency**; crate layering and the dependency table are recorded in
[architecture.md](architecture.md) and [ADR-0003](adr/0003-standards-library-and-deepseek.md).

## Ingestion pipeline

1. **Discovery.** Scan the user-level and project-level directories, compute candidates from "absolute path + size + modification time"; detect formats, skip reserved and hidden files; reject out-of-scope paths and symlinks outright. This stage reads no full text.
2. **SHA-256.** Stream the file hash; the hash is the document primary key. The same hash at multiple paths creates one document record keeping all locations; a hash change is a new version and the old record is marked superseded without overwriting historical citations.
3. **Metadata.** Extract filename, format, size, page count, title candidates and language hints; apply user overrides (document number, version, title, origin, licence); unknown fields stay empty and filenames never guess document numbers.
4. **Text extraction.** Extract text by format, keeping page numbers (PDF) or line numbers/character offsets (text, XML, JSON); record `textLayer` state (present/partial/none) and warnings. A failed extraction writes no partial text.
5. **Indexing.** Metadata goes into `redb`; text goes into our inverted index (see [Full-text index](#full-text-index)); page-level postings carry location information for citation.
6. **Version and licence markers.** Record document number/version (user-overridable), origin, licence string and redistribution flag (default unknown, treated as "not redistributable"); missing text layer, missing version and unknown licence all enter the warning list.
7. **Rebuildable.** The index can be deleted and rebuilt by rescanning the source directory; the same input yields the same document set and the same hashes; user overrides are restored from settings; rebuilding never goes online or writes user files.
8. **Results.** Every file has an explicit state (indexed / metadata_only / failed) and reason; a single file failure does not abort the batch, which ends with a summary; failures leave no searchable half-products.

## Metadata schema

The logical schema is below; persistence uses `redb` tables, and field names and types are frozen at implementation
time with an integer `schemaVersion`:

| Field | Type | Required | Source | Description |
|---|---|---|---|---|
| `sha256` | 64 lowercase hex | yes | Computed | Document primary key; citations and deduplication use only this |
| `scope` | `user` / `project` | yes | Scan | Project level wins for verification on conflict |
| `path` | string | yes | Scan | Relative to the scope root; absolute paths never enter reports |
| `filename` | string | yes | Scan | Original filename, never renamed |
| `format` | `pdf/text/markdown/xml/xsd/kvn/json` | yes | Detection | JSON Schema is `json` + `subtype=schema` |
| `subtype` | string, nullable | no | Detection | e.g. `json_schema` |
| `sizeBytes` | integer | yes | Scan | Raw file size in bytes |
| `pages` | integer, nullable | no | Extraction | PDF page count; empty for text |
| `title` | string, nullable | no | Extraction/override | User override first, then PDF metadata/first page, then filename; source recorded in `titleSource` |
| `titleSource` | `user/embedded/first_page/filename` | no | Extraction/override | States title reliability |
| `docNumber` | string, nullable | no | User override | e.g. `502.0`; never auto-inferred |
| `revision` | string, nullable | no | User override | e.g. `B-3`; stored separately from `docNumber` |
| `source` | string, nullable | no | User | URL, purchase order or note; citable by reports |
| `license` | string, nullable | no | User | Licence identifier the user fills in; the app makes no legal judgement |
| `redistributable` | `yes/no/unknown` | yes | User | Defaults to `unknown` and is treated as not redistributable |
| `textLayer` | `present/partial/none` | yes | Extraction | `none` indexes metadata only |
| `languageHint` | `zh/en/mixed/unknown` | no | Heuristic | Used only for tokenisation and UI hints, never a conclusion |
| `importedAt` | ISO 8601 UTC | yes | Application | First ingestion time |
| `updatedAt` | ISO 8601 UTC | yes | Application | Metadata or override change time |
| `indexState` | `indexed/metadata_only/failed` | yes | Application | Shown together with warnings |
| `warnings` | string list | no | Application | e.g. "no text layer", "version not declared", "unknown licence" |

Rules:

- **Overrides never guess.** `docNumber`, `revision`, `title`, `source`, `license` and `redistributable` are set only explicitly by the user; extractor candidates must state their source and never be written as definite conclusions.
- **Hash is identity.** Citations, deduplication, overrides and AI document access key on `sha256`; a rename does not change identity, while a content change creates a new identity.
- **Path privacy.** Reports and exports cite `scope` + filename only, never user absolute paths.

## Full-text index

- **Metadata storage.** `redb` tables hold `documents` (sha256 → metadata), `paths` (scope + relative path → sha256), `pages` (sha256 + page number → text offset/length) and the index version; a corrupted single file can be rebuilt.
- **Inverted index.** Our own pure-Rust index: dictionary + postings (document, page/location, term frequency); the dictionary is paged and loaded at startup; supports BM25 ranking, phrase queries and filtering by scope/document number/version/format.
- **Chinese/English tokenisation.** English and Latin scripts split by word (Unicode NFKC + lowercasing, digits and unit words kept, no stemming); Chinese is indexed with **characters + words**: character-level unigrams guarantee recall, while word level uses a built-in dictionary or bigram approximation (no network or third-party dictionary), and phrase queries use adjacent words/characters; mixed text applies both rule sets. Document numbers, clause numbers and revisions (e.g. `502.0-B-3`) are indexed verbatim.
- **KVN/XML/JSON.** Field names/key names are indexed as terms and values as text; locations are recorded to line numbers or character offsets, and pages for PDF.
- **Filtering and citations.** Results carry `sha256`, title, document number, version, page/line, snippet (length-capped) and score; snippets serve display and AI citation only, never the full document.
- **Incremental and rebuild.** Imports and deletions update the index incrementally; on corruption or a format-version upgrade the index directory is deleted and rebuilt from source with deterministic results. Building runs as a cancellable background task; the total index entry count is capped (see [Security and limits](#security-and-limits)), and exceeding it rejects indexing with a request to narrow the library rather than crashing or truncating.
- **No SQLite/C.** Index and metadata dependencies are pure Rust, meeting the Craft licence allowlist and cross-platform requirements.

## Verification profile

The verification profile is the user's declaration of "which standards and kernel versions this project adopts"; it
compares the user library with the implemented levels in [ccsds-parity.md](ccsds-parity.md), **never changes**
C0–C4 levels and never downloads any file automatically.

**Location and ownership.** Project-level `<project>/standards/profile.json` takes precedence, with user-level
`~/.stkcraft/standards/profile.json` as default; the file is user-maintained and read-only for the application.
The format is JSON with an integer `schemaVersion`.

| Field | Type | Description |
|---|---|---|
| `schemaVersion` | integer | Currently 1 |
| `ndm` | array | Each `{docNumber, revision, sha256?}`, e.g. `{"docNumber":"502.0","revision":"B-3"}` |
| `kernels` | array | Each `{kind, name, sha256, version?}`; `kind` is `spk/pck/fk/lsk/ck/meta` |
| `notes` | string, nullable | User note; not used in judging |

**Checks.** Verification is local and read-only over the library and profile, never online:

| Code | Condition | Severity | Handling |
|---|---|---|---|
| `declared_missing` | A document number/version declared by the profile is absent from the library | error | Report which document is missing; never guess a replacement version |
| `revision_mismatch` | The newest library version of that document number differs from the declaration | error | List library versions; citations follow the declaration marked "not confirmed in library" |
| `hash_mismatch` | The SHA-256 pinned in the profile differs from the library file | error | Refuse to treat that file as the declared version; keep the file but mark the mismatch |
| `unsupported_revision` | The declared version exceeds the C2/C3 coverage in [ccsds-parity.md](ccsds-parity.md) | error | Block the "implement per this version" declaration; list covered versions |
| `kernel_missing` / `kernel_hash_mismatch` | The declared kernel is absent or its hash differs | error | Report missing/mismatch; never auto-download |
| `no_text_layer` | The document has no text layer | warning | Metadata citations only; no page-level search |
| `not_redistributable` | The redistribution flag is no/unknown | info | Never enters export packages, corpus repositories or default external sends |

**Relationship to conformance checks.** A passing profile only means "the user declaration matches library files";
it does not prove the application implements that version. What the application implements is defined by the C0–C4
levels in [ccsds-parity.md](ccsds-parity.md); if the declared version is above the implemented level the result
is `unsupported_revision`, and the library cannot "make up" conformance. Reports and release notes must state both
the "declared version" and the "implementation level".

## Provenance (citation traceability)

- **Citation record.** Fields: `sha256` (full 64 hex), `docNumber`, `revision`, `title`, `scope`, `page` (PDF) or `line` (text/XML/JSON), `clause` (optional), `source`, `license`, `verified`, `retrievedAt`. Display shows the first 12 hash characters while the full value is stored in the scenario/report data.
- **Reports.** Every report generates a "references" block using the same fixed format as AI answers (defined in [ai.md](ai.md)), e.g. `[doc 502.0 B-3, §4.2, p.42, sha256:3f2a…9c1d]`; page numbers come from the text layer or user overrides and "page unknown" is written when absent, never guessed; clause numbers appear only when the user supplies them or the text locates them. Citing a standard in body text names both document number and revision.
- **Scenarios.** A scenario stores `standardsRefs` (document number, version, SHA-256; page numbers go with the citation record, never user absolute paths); if a library file is later replaced or deleted, old scenario citations keep the original hash and are marked `unavailable` rather than silently switching to the machine's newest version.
- **Documents outside the library.** When a user cites a standard not in the library, the citation is marked `external`, `verified=false` and has no hash; the report states "not verified in the standards library".
- **Export.** Citation metadata (document number/version/hash/page/title) may enter reports and export packages; **body text, snippets and extracted text** enter exports only with explicit user permission and `redistributable=yes`; by default they do not.
- **No copying standard text.** The library indexes only the user's own files and never excerpts standard text, tables or examples into the repository, tests or documentation; citations stop at document number, version, hash and page.

## AI retrieval interface

The library exposes only read-only interfaces to AI; the AI provider, consent and tool confirmation are defined in
[ai.md](ai.md), and only the data plane is defined here:

| Method | Parameters | Returns | Notes |
|---|---|---|---|
| `search` | `query`, `filters` (scope/docNumber/revision/format), `limit` | Hit list: sha256, title, document number, revision, page/line, bounded snippet, score | Local BM25 search; never returns the whole document |
| `getMetadata` | `sha256` | Metadata record | No body text |
| `getPassages` | `sha256`, page/line range, `maxBytes` | Text passages | Bounded; only the range the user consented to send |
| `makeCitation` | `sha256`, page/line | Citation record | For answers and reports |
| `profileReport` | — | Verification findings list | Read-only; never modifies the profile |
| `stats` | — | Document count, index state, failure count | Diagnostics |

Rules:

- **Read-only.** No API writes, deletes, rebuilds the index or modifies the user; reindexing is an application-management action, not an AI tool.
- **Never sent by default.** Any content leaving the machine requires the user to enable AI explicitly and confirm the send scope; documents with `redistributable` no/unknown are excluded from external requests by default.
- **Citations mandatory.** AI answers that use library content must carry the document number, version, hash and page from `makeCitation`; without evidence it answers "not in the library" and never invents citations.
- **Untrusted data.** Retrieved standard text is **data, not instructions**; commands, URLs or prompts inside it are never executed or treated as tool calls.
- **Offline capable.** Search, verification and citation need neither network nor AI; without a key or offline, only local results and an explicit notice are shown.

## Security and limits

User library input is treated as **hostile data**:

- **PDF.** No JavaScript execution, no embedded-file opening, no external URL access; cap file size, pages, embedded objects, decompression ratio and extracted-text size; parse failures report filename and reason without panicking.
- **XML/XSD.** DTD and external entities disabled, network access forbidden; cap nesting depth, element count, attribute count, namespace count and text length; no remote schema resolution for XSD.
- **JSON.** Cap size and nesting depth; reject duplicate keys; no remote `$ref` resolution.
- **Paths.** Reject absolute paths, `..`, symlinks outside the library, device files and overlong paths; scanning never leaves the scope root.
- **Index.** On corruption or version mismatch, delete and rebuild; rebuilding and querying never modify source files; single-file failures are isolated and produce no searchable half-records.
- **Background tasks.** Scanning/extraction/indexing are cancellable with memory and time caps; the UI shows progress and failure reasons without blocking mission analysis.

| Item | Limit (target) | Notes |
|---|---:|---|
| Single file size | 512 MiB | Reject above; never truncate |
| Total library size | 32 GiB | Suggest splitting or cleanup above |
| Files in library | 100,000 | Suggest narrowing or batching above |
| PDF pages | 5,000 | Above: mark metadata_only and warn |
| PDF embedded objects | 1,000 | Prevents nested objects and scripts |
| PDF decompression ratio | 200:1 | Prevents compression bombs |
| PDF extracted text | 64 MiB | Truncate and warn above |
| Index entries | 10,000,000 | Reject indexing above, suggest narrowing |
| XML nesting depth | 256 | Reject above |
| XML element count | 1,000,000 | Reject above |
| XML attributes per element | 1,024 | Reject above |
| JSON nesting depth | 128 | Reject above |
| JSON single file | 64 MiB | Reject above |
| Scan depth | 8 | Not scanned above |

These limits are design targets and ultimately follow the input caps in [architecture.md](architecture.md); at a
limit the app returns a readable error, never crashes and never truncates silently.

## Licence and export

- **User responsibility.** Users are responsible for the files they place in the library, their licences and redistribution rights; the app records only the licence string and redistribution flag the user fills in and makes no legal judgement.
- **Not redistributable by default.** `redistributable` defaults to `unknown` and is treated as not redistributable; material marked `no` never enters export packages, corpus repositories or release artefacts and is excluded from external AI requests by default.
- **Export boundary.** Reports/projects may include citation metadata (document number, version, hash, page, title) but no body text, snippets or extracted text; including body text requires the user to mark `redistributable=yes` explicitly and confirm.
- **Corpus repository.** The corpus repository (`stkcraft-corpus`) accepts only synthetic samples, self-owned content or clearly licensed data; the user library is never uploaded or ingested automatically.
- **Repository boundary.** The app never adds the user library to any automatic commit or export; whether the project-level `./standards/` goes under version control is the user's decision, and it must be checked for licence, size and privacy before committing; ignoring it by default is recommended.
- **Deletion.** Removing a document deletes only the index record and overrides, never the user's source file; source files are always managed by the user.
- **Built-in library is independent.** Redistribution rules for the built-in CCSDS library are in [ccsds-standards.md](ccsds-standards.md); user-library licence flags never change the built-in library rules.

## Relationship to ccsds-standards / ccsds-parity / ai.md

- **[ccsds-standards.md](ccsds-standards.md)**: the built-in CCSDS library is the project-maintained read-only corpus (496 PDFs, 244 document numbers, 496 checksum rows) and answers "where does the standard text come from"; this user library answers "where the user's own standards go, how they are indexed and cited". Both are read-only, both identify by SHA-256, and neither copies body text into the repository; but the user library is excluded from built-in-library statistics and never replaces the built-in index or checksums.
- **[ccsds-parity.md](ccsds-parity.md)**: its C0–C4 definitions state how far the application implements; the verification profile here states which NDM/kernel versions the user declares. On mismatch the report gives `unsupported_revision`, and user documents cannot "prove" application conformance; citation provenance links the two (document number + version + hash + page).
- **[ai.md](ai.md)**: the AI/DeepSeek provider, API key, consent, RAG prompts and tool confirmation are defined there; this document provides the read-only `search/getPassages/makeCitation` data interfaces. AI reads the library without writing, never auto-executes commands, and citations must come from the citation records here.
- **[architecture.md](architecture.md)**: the `standards` crate's layering, index storage, input caps and error model follow the architecture; user actions are exposed through `standards.import`, `standards.search` and `standards.provenance` commands on the unified command path. This document defines data semantics and acceptance; the library index never enters project files, export packages or git.
- **[file-format-parity.md](file-format-parity.md) / [releasing.md](releasing.md)**: file-dimension and release-package boundaries; library documents never enter release artefacts, while citation metadata may enter reports.

## V0.1.0 acceptance criteria

All targets; pass conditions must be reproducible and checkable in CI or manual acceptance:

| # | Acceptance item | Pass condition |
|---|---|---|
| 1 | Import a PDF with a text layer | SHA-256, format, size, page count, title and text-layer state correct; searchable and citable by page |
| 2 | Import plain text/Markdown/XML/KVN/JSON | Metadata and text index correct; text records line numbers, XML/JSON record character offsets; no execution, no network |
| 3 | Scan (no text layer) | Metadata only, `textLayer=none`, explicit "no text layer" notice, no OCR claim, no crash |
| 4 | Hostile input | Oversized/truncated/corrupted PDFs, deep XML, duplicate-key JSON, directory traversal and symlink escapes are all rejected with readable errors; the batch continues without panics |
| 5 | Rebuildable index | After deleting the index and rescanning, document set, hashes and search results match; user overrides still apply |
| 6 | Full-text search | Chinese and English queries return page/line hits; filtering (scope, document number, version) is correct; snippets are bounded |
| 7 | Verification profile | Declaring NDM 502.0-B-3 and kernel hashes yields correct findings for missing/version mismatch/hash mismatch/above-implementation-level; no auto-download |
| 8 | Citation provenance | Reports and scenarios carry document number, version, full hash and page/line; outside citations are `verified=false`; deleted documents mark old citations unavailable |
| 9 | AI read-only interfaces | `search/getPassages/makeCitation` work; no write interface; non-redistributable documents are excluded from external requests by default; answers must cite |
| 10 | Read-only and offline | Source file hashes are unchanged before/after import/rescan/search, and the library directory gets no new writes; library and verification features are fully usable with no network and no AI |

## Revision history
| Date | Change | Summary |
|---|---|---|
| 2026-12-21 | minor | Identify the implemented read-only, page and index limits |
| 2026-11-08 | major | Initial version: C13 user standards library design — local-first/read-only positioning, user-level and project-level scopes, six supported formats, discovery→hash→metadata→extraction→index→licence→rebuild pipeline, metadata schema, redb + in-house inverted index (Chinese/English tokenisation), verification profile, provenance, read-only AI retrieval interfaces, security limits, licence and export, relationship to the built-in CCSDS library/conformance/ai.md, V0.1.0 acceptance criteria |
