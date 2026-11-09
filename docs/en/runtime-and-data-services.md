# Application runtime: compute backends, NAIF services and both frontends

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** Owner-approved architectural direction; the contracts and deployments below remain proposed, not implemented or accepted. English draft pending human review.

This runtime contract extends the [main architecture](architecture.md) within the [foundation-first plan](project-plan.md). Web and standalone STKCraft clients must call the same compute interface. Propagation, ephemerides, attitude, access, events, batch analysis and scientific report generation execute in a compute backend. Frontends own interaction, view state, result playback and GPU rendering.

The owner requires scientific exchange to use applicable CCSDS Blue Book messages and official schemas without a default custom Protobuf/DYN science format. Task/resource control contracts stay separate from standard payloads. The [scientific exchange rule](scientific-data-exchange.md) supersedes earlier custom binary-state layout assumptions below.

A backend is an execution boundary, not necessarily a public server. The standalone application defaults to its packaged local backend. Web defaults to an explicitly configured remote backend; both clients may use the same supported remote deployment. An offline Web Worker is a bounded deployment profile, not an unverified promise of server-scale capability.


**Delivery boundary:** [design realignment](design-realignment.md) distinguishes local scientific readiness, shared client/server contracts and advanced distribution. Full local originals are a supported design path; implementing a signed block service is not required before verifying the local workflow. Concrete endpoints, new crates and process placement remain proposed.

## 1. Four roles and their ownership

| Role | Owns | Does not own |
|---|---|---|
| Native egui or Rust/WASM Web frontend | Camera, selection, panels, playback cursor, graphics and display caches | Authoritative propagation, kernel source selection, access solving or numerical report computation |
| Compute backend | Engine sessions, scenario revisions, commands, scientific core, scheduling, result validity and analysis artifacts | GUI state or changing scientific models according to download order/camera focus |
| NAIF data service | Source/catalog I/O, authenticity checks, transfer, quotas, block cache, resource preparation and leases | Defining time/frame semantics, choosing substitute ephemerides or editing scenarios |
| Data distribution endpoint | Selected official originals, signed catalogs, immutable manifests and blocks | Receiving user scenarios by default or solving user missions |

The compute backend may run locally, on a LAN or remotely. Data distribution may be separate. Even on the same machine, remote computation and data distribution keep distinct APIs and permissions.

```mermaid
flowchart TD
    W[Web frontend] --> C[Shared compute client contract]
    D[Standalone frontend] --> C
    C --> L[Local backend]
    C --> S[Remote Rust backend]
    L --> E[Engine and shared scientific core]
    S --> E
    E --> N[NAIF resource preparation port]
    N --> P[Local originals and verified cache]
    N --> R[Trusted data distribution]
    E --> O[Versioned state chunks and artifacts]
    O --> W
    O --> D
```

This is execution/data flow, not permission for reverse Cargo dependencies. Display interpolation never becomes a scientific input to backend analysis.

## 2. Three deployment profiles

| Profile | Computation | NAIF data | Lifetime |
|---|---|---|---|
| Standalone default | Local background executor/managed worker process; no heavy work on the UI thread | External core resources, read-only libraries and controlled cache; network according to policy | Application-managed, without a required cloud installation or public listener |
| Web or standalone with server | Explicitly configured Rust compute service | Server-managed data service | Tasks/artifacts may persist according to advertised retention; disconnect alone does not cancel computation |
| Offline Web | Rust/WASM Worker using the validated subset of the same core | Prepared browser core pack/blocks within actual storage quota | Bounded page/Worker lifetime; no guarantee that computation survives browser exit |

Switching a standalone client to a remote backend must not silently upload its scenario. Create a new backend session and check protocol, capabilities, selected input synchronization and versions. Never reuse another backend's task IDs or session validity guarantees.

Web can invoke all tasks advertised by its remote backend; backend capabilities are not limited by the browser's lack of native files, MCP server or large-kernel memory. A frontend need not download the server's NAIF library before starting. Offline Workers must prepare their own actual dependencies and reject missing coverage.

## 3. The scientific core remains part of the system

Scientific code is compiled into backend programs; a validated subset can also be compiled into offline Workers. System core does not mean browser main thread.

| System layer | Ownership |
|---|---|
| L0 `time` | TAI/UTC/TT/TDB, named policies and versioned time contexts |
| L0 `frames` | Frame interpretation, position/velocity transformations, attitude semantics and frame dependencies |
| L0 `ephem` | Bounded kernel parsing, segment priority, reference-center graphs, coverage/record planning and evaluation |
| L0 `astro`, L1 `scenario/access` | User-orbit propagation, scenario semantics, access and events consuming fixed contexts |
| L2 `report` | Scientific tables/reports generated in the backend; the frontend presents or downloads them |
| L3 `engine` | CommandSpec, sessions, scenario revisions, preparation barriers, task orchestration, source eligibility and result commit |

Retain the low-layer StateResolver and strengthen its epoch, origin and provenance contract. It must capture immutable PreparedMission inputs rather than re-read a global mutable kernel table for every sample. L0/L1/L2 must not depend on L3/L4 resource clients or network job APIs.

Raw-byte caches belong to the data service, numerical state/access caches to the backend, and GPU geometry/camera LOD caches to frontend rendering. Kernel file count cannot be their shared version identifier.

## 4. NAIF is required foundation data

Authoritative solar-system states and associated geometry use a selected, verified, locked NAIF profile. Missing data returns a reason, without silent analytical, barycenter or zero-position substitution. The state of an object relative to itself is an identity; explicitly selected user-orbit propagation is not a natural-body ephemeris fallback.

| Data | Preparation |
|---|---|
| Pinned catalog, identity/capability definitions and selected LSK/PCK/GM inputs | Read the resources required by the chosen time/constant profile; scientific semantics belong to the core. Signed distribution catalogs apply when that remote mode is adopted. |
| DE440s base SPK | Default local/server profiles supply an approximately 31.2 MiB external base resource, verified and indexed before advertising the corresponding readiness |
| Mission FK/SCLK/IK | Prepare for the selected mission, not all missions at startup |
| Large SPK/BPC/CK and later supported DSK | Acquire records/blocks for target, origin, frame and time requirements |

Core readiness and task readiness are separate. DE440s does not supply every physical planet center: Titan-relative-to-Saturn queries must distinguish 606, system barycenter 6 and center 699. File size is not an accuracy tier.

Reading LSK/PCK/FK does not prove correct integration with time/frames. Conflicts with the existing versioned time policy must be reported, not silently overwritten. Modern NAIF ICRF-source data labeled J2000 must not acquire arbitrary additional traditional frame bias. CK requires proper SCLK semantics. SGP4 and other named propagators retain their prescribed constants rather than being silently overwritten by external GM values.

## 5. Request-to-result flow

1. Submit a versioned command, parameters, request/session IDs and expectedRevision for scenario edits. Credentials belong to transport, not scenario parameters.
2. The backend checks session permissions/revision and freezes scenario, model parameters and content references.
3. Core planners resolve NAIF/time/frame dependencies. Missing catalogs/definitions/indexes return NeedsPlanningInputs; authorized preparation retrieves them before bounded replanning. Pure planning never implicitly accesses the network.
4. Once planning inputs exist, freeze scientific planId and data snapshotId; resource services prepare the required originals or exact numerical blocks and retain leases.
5. Run scientific computation after the preparation barrier. Integrators, event refinement and access loops do not issue HTTP. Requests outside declared time envelopes require an explicit extended plan rather than an in-place source change.
6. Publish verifiable state chunks or artifacts with evaluator/software version, scenario revision, dataSnapshotId, epoch/frame/origin, units and quality.
7. Frontends display only results matching their current request/revision. Camera movement and playback pause do not rerun scientific solvers.

Preparation covers interpolation neighbors, center chains, frame/attitude dependencies and extended epochs required by enabled light-time corrections, not just requested endpoints. Geometric/apparent correction mode is a task input; future corrections must not silently alter existing query semantics. Non-NAIF inputs such as EOP, gravity fields and atmosphere/space-weather data also pin content identity and validity; NAIF does not replace these sources.

Data identity and scenario revision are distinct. A data snapshotId does not establish that a result belongs to the current scenario. Older results may remain available without replacing the current view.

## 6. Shared client and transport

Proposed L3 `compute-api` contains value contracts/client ports. Serialization and command metadata derive from existing CommandSpecs/schemas instead of a second handwritten command definition. Native LocalClient and remote RemoteClient implement the same capability, command, task and result interface. UI code eventually stops running long tasks through a directly held `Arc<Mutex<Engine>>`.

| Entry point | Proposed contract |
|---|---|
| LocalClient | Bounded message queues or managed IPC; no public listener for default desktop mode |
| `POST /api/v1/commands` | Shared submission, returning a result or accepted/taskId |
| `GET /api/v1/sessions/{id}/snapshot` | Current revision and full state for initialization/resynchronization |
| `GET /api/v1/tasks/{id}` | State, attempt, progress, failure and artifact references |
| `GET /api/v1/artifacts/{id}/manifest` and bounded chunks | Large results fetched incrementally instead of unbounded trajectory messages |
| WSS event subscription | State/progress/result notifications, with bounded polling fallback |

These are proposed endpoints, not implemented services. Existing localhost JSON-lines control and stdio MCP remain adapters to the same engine. A browser cannot directly use raw TCP, so the existing control port is not a completed Web API.

Handshake metadata includes protocolVersion, backendId, commands/capabilities, formats/types, task/result limits, software version and session/artifact retention. Unsupported capabilities fail explicitly rather than being simulated in the client.

Control messages bound size, nesting and object counts. Scientific artifacts use message/segment forms permitted by applicable Blue Books, without a default custom binary-state record. Standard readers preserve numbers, time/frame/origin, units and missing-value semantics before building memory views; missing models/data never become zeros. Decompression bounds compressed and expanded sizes to prevent unbounded allocation from a small response.

File arguments distinguish native paths and remote artifact IDs. Client absolute paths must not be interpreted as server paths, and servers must not read arbitrary submitted paths. Uploads/synchronization include only explicitly selected task inputs, never automatically the standards library, other projects or secret settings.

## 7. Heavy computation and responsive sessions

The backend control plane handles commands, revisions, cancellation and status without holding an Engine/UI lock for long computations. Bounded workers own frozen inputs; engine checks revision/source validity before committing results.

Local execution can start with a background executor and add managed worker processes for memory/failure isolation. Servers use the same scientific core and isolate sessions/private artifacts by workspace. Multicore/GPU optimizations require independent correctness verification; bitwise cross-platform equality or speedups are not presumed.

Proposed states: Accepted → Planning → PreparingData → Queued → Running → Completed, with distinct failure, cancellation, conflict and worker-interruption outcomes. Cancellation first becomes CancelRequested and reaches Cancelled only at a solver safe point. Cancelling a subscription or pausing playback does not cancel computation.

One-shot CLI defaults to waiting for local tasks before exit. Remote detach is available only after persistent task semantics are implemented and advertised. Session-local resourceJobId is not a durable taskId.

## 8. Simulation display and scientific state

Separate backend simulation time, frontend playback time and wall-clock time. Scientific epochs follow the system TAI contract. Browser timers advance display cursors, not physical orbit solutions.

Backends supply time-window ephemeris/attitude artifacts valid under the chosen standard/profile, preserving object, time/frame/origin, units, coverage, interpolation and discontinuity semantics. Artifact references carry task/revision/snapshot identity instead of inventing scientific fields inside standard messages. Shared Rust standard readers build f64 memory views and GPU geometry. Display interpolation stays within explicit intervals, never bridges maneuvers/gaps/source changes and never supplies scientific reports, access or new orbits.

Seeking an unprepared interval requests another view window. Playback/camera interactions are local view operations; editing objects, propagators or scientific time ranges uses backend scenario commands. Display sampling and integration step size are independent settings.

Remote services do not rerun solvers for every screen frame. Buffering supports local playback; latency, window length and transfer budgets require measurement. Progress/transient view frames may coalesce to the latest value; final scientific artifacts remain independently retrievable.

Structured states/artifacts are the default, not continuous video streaming. Server-side offscreen PNG/report rendering may be a separate task, not a replacement for client GPU rendering, picking and camera interaction.

## 9. Reconnection, retries and validity

Events carry backendId, sessionId, taskId, requestId, scenarioRevision and a monotonic sequence; dataSnapshotId is attached once known. Resume from the last sequence. If history is unavailable, return resyncRequired and retrieve a full session snapshot plus task/artifact states.

Scoped, retained idempotency keys prevent reconnects from creating duplicate expensive tasks. Network retries do not promise exactly-once execution. Worker retries retain task identity, increment attempt and verify recoverable inputs/versions. Reconnection never silently adopts the latest catalog or replays an old edit command.

Remote deployments persist JobSpec, status and immutable artifact references and advertise expiresAt/retention. Work that cannot continue after restart becomes Interrupted instead of remaining Running indefinitely. Recovery requires compatible frozen inputs/checkpoints or an explicit retry. Missing/expired tasks return structured reasons. Users may separately pin long-lived project results.

## 10. Data blocks and trust

Byte-block delivery is an advanced acquisition mode, not a prerequisite for a local scientific workflow. Start with verified full originals and bounded local reading/caching; add precise byte retrieval when measured storage/latency warrants it. Block size is a configurable protocol choice (1 MiB was an earlier example), not a CCSDS/NAIF scientific requirement. If partial retrieval is used, trusted per-block hashes and original order are required; whole-file hashes do not authenticate partial downloads.

Signed catalogs are a proposed STKCraft distribution feature, not a claim that NAIF already provides these signed/block manifests. Clients use provisioned or explicitly configured trust roots and verify signatures, catalog version and expiry against rollback. Explicitly pinning an old project snapshot differs from silent rollback. Key rotation/revocation require recovery rules; a hash from the same download URL alone does not establish source trust.

Large BSPs may be consumed as complete local originals, verified full-file resource caches, or precisely retrieved original byte blocks. Only the third mode requires the following block-service structures. Ordinary Web display can consume backend scientific products without acquiring raw BSPs:

| Layer | Contents/use |
|---|---|
| File manifest | Original identity, length, whole/block hashes, source/permission, version and format; validate block counts, offsets and limits |
| Scientific index | DAF segments, target/center/frame/type, coverage, priority and record directories bound to the original digest; indexing never invents segment precedence |
| Bounded record plan | Type 2/3 use record spans; Type 9/13 first obtain unequal-time epoch/directory data and sufficient interpolation neighbors. CK/BPC have their own adapters and support declarations, not a universal time-to-byte formula |
| Read-only byte view | Map a complete original or verified blocks to original offsets; a block is not a standalone BSP and does not rewrite scientific segments |
| Frozen task working set | Lease blocks across segments, centers and extended epochs; explicitly window/reject over-budget work rather than grow memory without bound |

L0 bounded parsing/reading ports consume prepared local bytes and return typed missing-block requirements. Resource services acquire data; synchronous `read_at` never hides network waits, and opening a large kernel never requires copying the whole file into memory. Unsupported record layouts fail explicitly; byte acquisition and numerical evaluation must jointly match original-file results.

Prefer existing originals and verified cache before fetching missing blocks from allowed sources. Range responses must match 206, range, length and resource version, without accidentally accepting an entire large file. Ordinary block endpoints return an exact block with different response semantics.

User libraries and core resources are read-only. Eviction applies only to application-owned, unpinned cache. Active leases, offline pins and budgets prevent mid-task eviction. A mutable user file handle alone does not establish immutable content; reads require corresponding content verification.

Public NAIF blocks may be shared by digest. Private orbits/projects/uploaded kernels/results stay workspace-isolated, without cross-user existence leaks or responses merely because hashes match. Secrets do not enter projects, URLs, task parameters or logs. Public deployments use HTTPS/WSS and check sessions, Origin and write permissions. Local desktop transport preserves a controlled local identity boundary without automatically enabling remote access.

## 11. Integration with current crates

| Location | Target change |
|---|---|
| L0/L1 domain crates | Keep algorithms/resolvers; add fixed time/frame/data contexts and strict source eligibility |
| L3 `engine` | Separate sessions, commands and executable jobs; retain preparation barriers and result commit in the system |
| Proposed L3 `naif-api` / L4 `naif-data` | Resource control contracts and I/O/verification/cache implementation; no reverse low-layer dependencies |
| Proposed L3 `compute-api` | Shared frontend command/task/artifact values and client ports, without duplicated science |
| Executors and HTTP/WSS adapters | L4 or apps; managed engine tasks, without engine depending on upper implementations |
| Proposed headless server app | Wire the same engine/core/NAIF service and remote transport, with no ui-egui dependency |
| `ui-egui` and render | Consume view models/resolved states; submit through compute clients; remove kernel catalog/acquisition ownership |
| Native, CLI, MCP/control and Web entry points | Shared contracts with platform-specific executors, identities and clients |
| Current scenario schema/persistence | Explicit source/snapshot-reference migrations, without persisting remote cache locations |

`frames` must not depend back on `ephem`; L0/L1/L2 do not depend on network/job APIs. Scientific values remain in existing low layers, control DTOs in L3 with boundary conversion. New crates/apps require workspace/layer registration, not changes to shared CI workflows in a feature change.

## 12. Delivery order and acceptance

1. Establish fixed local scientific contexts, mandatory NAIF profiles and no silent fallback.
2. Move catalog/resources from render/UI into the data service; add executable jobs and LocalClient so UI does not hold locks during heavy work.
3. Add compute-api, a headless server composition and remote adapters; both clients invoke the same tasks.
4. Add versioned view chunks, playback, cancellation, idempotency, event resumption and persistent artifacts.
5. Validate real browser runtime behavior; evolve trusted byte-block distribution independently according to measured needs, with offline Worker acceptance by type/budget.

Each verified iteration follows PATCH, bilingual changelogs and required quality gates. Publication, deployment and service-resource provisioning follow existing owner approval rules. This document starts no service, uploads no scenario, and downloads/deletes no data.

Minimum acceptance:

- Web and standalone submit the same scenario/models/snapshot and obtain equivalent backend science within validated tolerances, without frontend propagation fallback.
- LocalClient, HTTPS and MCP/control preserve command semantics for the same backend.
- UI/control remain responsive during heavy work; cancellation does not wait for a UI lock or the entire solver to finish.
- Missing data or unsupported formats/frames fail before solving.
- Old revisions/snapshots/tasks cannot overwrite the current scene.
- Display interpolation, thinning, GPU precision and camera-origin changes do not change analysis results.
- Reconnect creates no duplicate tasks; event gaps trigger full resynchronization; interruption/retry/expiry are explicit.
- Private inputs/artifacts, paths and permissions remain isolated; public cache reveals no private data.
- Desktop offline core profiles work in practice; browser startup, preparation, CORS, Workers/cache and disconnect behavior are tested beyond wasm crate checking.
- Measure queueing, cold/warm preparation, compute time, bytes, frontend responsiveness and memory/disk peaks; performance and STK parity remain unverified until measured.

## 13. Sources and status

- [NAIF Kernel](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html), [SPK](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html) and [Frames](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/frames.html): data and scientific semantics.
- [NAIF rules](https://naif.jpl.nasa.gov/naif/rules.html): original-kernel distribution/attribution, not approval to publish a resource bundle.
- [WHATWG Workers](https://html.spec.whatwg.org/multipage/workers.html): browser background execution/messages.
- [WebGPU](https://www.w3.org/TR/webgpu/): frontend GPU capabilities, not a cross-hardware numerical equivalence guarantee.
- [RFC 6455](https://www.rfc-editor.org/rfc/rfc6455.html) and [HTTP Range](https://www.rfc-editor.org/rfc/rfc9110.html#name-range-requests): transport foundations; application recovery, idempotency and backpressure require additional product semantics.

Current code still has UI-owned kernel management, mutable engine state and incomplete Web service composition. Existing `cargo xtask wasm` checks only render/UI compilation. This contract is not evidence of remote compute, persistent jobs, a complete browser application or numerical certification. This English counterpart is an engineering translation draft pending human review before publication.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-09 | major | Use applicable Blue Book scientific payloads and withdraw the default custom binary-state layout; preserve separate control envelopes and memory/GPU implementation values |
| 2026-11-09 | major | Record the owner-approved shared-backend direction for both clients, mandatory NAIF services, display/science boundaries and deployment/acceptance contracts; implementation remains proposed |
