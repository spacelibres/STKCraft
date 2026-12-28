# Application runtime: compute backends, NAIF services and both frontends

> **Last reviewed:** 2026-12-23 · **Last updated:** 2026-12-23 · **Change:** minor · **Status:** Local and single-project HTTPS available. Rust client recovery tested on loopback. Browser recovery tested offline. English draft pending review.

This runtime contract extends the [main architecture](architecture.md) within the [foundation-first plan](project-plan.md). Web and standalone STKCraft clients must call the same compute interface. Propagation, ephemerides, attitude, access, events, batch analysis and scientific report generation execute in a compute backend. Frontends own interaction, view state, result playback and GPU rendering.

The owner requires scientific exchange to use applicable CCSDS Blue Book messages and official schemas without a default custom Protobuf/DYN science format. Task/resource control contracts stay separate from standard payloads. The [scientific exchange rule](scientific-data-exchange.md) supersedes earlier custom binary-state layout assumptions below.

A backend is an execution boundary, not necessarily a public server. The standalone application defaults to its packaged local backend. Web defaults to an explicitly configured remote backend; both clients may use the same supported remote deployment. An offline Web Worker is a bounded deployment profile, not an unverified promise of server-scale capability.


**Delivery boundary:** [design realignment](design-realignment.md) distinguishes local scientific readiness, shared client/server contracts and advanced distribution. Full local originals are a supported design path; implementing a signed block service is not required before verifying the local workflow. Section 6 lists the implemented read-only endpoints.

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

L3 `stkcraft-compute-api` provides the `ComputeClient` trait and serializable values. `stkcraft_engine::LocalClient` takes an exclusive borrow of one engine without a GUI or network. Capabilities derive from `CommandSpec` effects, parameter schemas and engine task support. Run `stkcraft-cli info --compute` for the full local catalog. A read-only client limits commands by effect. External services still need tool and file access controls. A local access mode cannot authenticate remote users.

**Local protocol v1.** Call `snapshot` after opening a connection. Supply `protocolVersion`, a positive `requestId`, the latest `expected` snapshot, `method` and `params` in each `Request`. Snapshots include a process-local connection ID, client revision, engine scenario revision, scenario presence, loaded kernel set digest and EOP digest. Successful non-read-only commands advance the client revision, including timeline edits. Workers also check their actual scientific inputs. Moving playback alone preserves a fixed-interval job. Request IDs strictly increase per connection. A dispatched ID remains consumed even on failure. The blocking `execute` convenience method assigns IDs automatically. Prefer either automatic or explicit numbering for a connection.

**Limits and results.** Method names are limited to 128 bytes. Parameter trees allow 64 levels and 262144 values. Each value costs 16 bytes plus UTF-8 string and key bytes, with an 8 MiB total budget. Transports must also bound raw messages before decoding. One analysis per engine uses a single-result mailbox. Native `submit` returns an immediate result or a connection-local task handle. Poll while `running` or `cancel_requested`. Terminal phases are `completed`, `failed`, `cancelled`, `stale` and `interrupted`. Only completion carries a scientific result. Failures include an error class. Terminal retrieval consumes the handle and prevents repeat publication. Closing the client requests cancellation. Tasks cannot resume across connections. The WASM local backend runs synchronously and advertises no background tasks.

Long analyses from CLI scripts, reports, control, MCP and the desktop use the engine's admission and publication checks. Control still uses a connection thread. The UI still takes the session lock to capture inputs and collect results.

### Read-only HTTPS available now

`stkcraft-server` runs as a separate native Rust process with one project, one read-only `LocalClient` and one authorized client certificate. CLI, desktop and stdio MCP sessions do not start it automatically. The owner can start it on loopback with an automatically assigned port printed to stdout.

```text
stkcraft-server --project mission.stkcraft --eop-file finals2000A.all --cert server.pem --key server.key --client-ca ca.pem --client-cert client.pem
```

- Supply directly signed server and client leaf certificates from a private CA. The server certificate IP SAN must match the endpoint. Each PEM holds a single item. Use owner-only permissions on unencrypted key files. The server needs only the public client certificate. TLS 1.3 client chain validation precedes an exact client leaf check. No plaintext or anonymous mode is available. Restart to rotate certificates. Explicit `--bind` accepts loopback, private IPv4 or unique-local IPv6. Confirm permissions and network boundaries before LAN use.
- Supply `--eop-file` only to rebind the project's daily table using its recorded hash and prediction policy. Optionally supply both `--kernels` and `--kernel-focus`. Clients cannot supply host paths. Compare `scenario.info` field `eop.sha256` with `dailyEop.sha256` in results. Snapshot `eopSha256` also covers model, prediction policy and loading status.
- In a separate Rust project depend on `stkcraft-compute-https`. On an I/O worker call `HttpsClient::connect(addr, ca_pem, client_cert_pem, client_key_pem)` and use the shared `ComputeClient`. Each request opens a fresh connection. Inspect `capabilities()` and `session()`. Use only listed read-only methods. Background tasks cover `propagate.track`, `access.compute`, `timeline.compute` and `report.preview`. Poll through the terminal phase, including after `cancel_requested`.
- Use one HTTP/1.1 request per connection, `Host` and `X-STKCraft-Protocol: 1`. POST requires `application/json` and explicit `Content-Length`. Origin is rejected by default. All modes reject compression and chunked transfer. Limits are eight connections, 30 seconds of I/O per connection, 16 KiB and 40 header fields, 8 MiB of JSON input and 32 MiB of output. For 413 reduce the interval and use a new request ID. Excess connections are closed. A busy session lock returns 503.
- Use `GET /api/v1/session` to establish the session. `GET /api/v1/sessions/{sessionId}/snapshot` returns the same capabilities, revision and source metadata, highest reserved ID and retained ticket. Obtain scenario contents through query commands. Responses use `kind` and `data` as defined by `stkcraft_compute_api::Response`.
- `POST /api/v1/commands` accepts a v1 `Request` with object parameters. Use increasing IDs from 1 through 2⁵³−1. Immediate replies return 200. Accepted tasks return 202 with `sessionId` and `requestId`. Retry a reserved ID with byte-identical input only. The service caches the latest reserved submission reply and the latest accepted task independently. Different payloads, obsolete IDs and stale snapshots return 409. Permission denials return 403. Execution rejections return 422 or 409. After a lost reply reconnect and inspect the handshake before retrying. Never automatically assign a new ID to repeat work.
- `GET /api/v1/tasks/{sessionId}/{requestId}` supports repeated terminal reads. `POST /api/v1/tasks/{sessionId}/{requestId}/cancel` takes exactly `{}`. Observation of a terminal state over HTTPS or WSS releases the slot. The next accepted task replaces its predecessor. Missing tickets return 404. Restart discards all memory and assigns a new session ID. Durable recovery, separate artifact storage and cross-origin browser support remain pending.

### Recover one original task

- Before submission create `stkcraft_compute_api::remote::Recovery::new(client.session(), request)` with the next unused request ID. Keep the value in memory. Submit its `request()` once. On a lost reply or reconnect open a fresh client and call `verify_retained(&recovery)`. Both Rust clients require the same backend, session, full snapshot and retained ticket. Neither verification nor status retrieval issues a command.
- `POST /api/v1/tasks/{sessionId}/{requestId}/verify` takes the original command bytes. It compares their SHA-256 with the retained submission without polling, reserving a number or starting a worker. Require 202 and the same ticket. Changed bytes return 409. A replaced or unknown ticket returns 404. Older services may lack this route. Stop recovery on failure. Never substitute a new task or retry via the command endpoint automatically.
- Pass validated progress to `recovery.observe(session, progress, sequence)`. Use the WSS sequence for notices and `None` for HTTP including cancellation acknowledgements. Stop on rejection. Use `stream_after()` for a new subscription only when it returns a sequence. After switching to HTTP, continue polling. A terminal notice remains binding across failed downloads. An HTTP result must match its phase, error, evaluation count, request and full snapshot before checking the scientific payload. An already replaced local ticket produces `Error::Protocol` before I/O. Another client can also replace the ticket between verification and retrieval. Handle the resulting 404 by stopping.

### Read-only WSS task notifications

- Check `supports_events()` first. Both clients recognize the HTTPS response header `X-STKCraft-Events: stkcraft.events.v1`. Use bounded HTTPS polling on older hosts without this declaration. WSS shares the HTTPS port, TLS 1.3 and pinned client certificate. Only `/api/v1/events` with subprotocol `stkcraft.events.v1` is supported. Native callers send the application protocol header. Browsers require `--web-dir`, the listener Host and a matching HTTPS Origin. Never downgrade to plaintext.
- Call `subscribe(ticket, after)` in Rust. Use `EventStream::recv` on a native I/O worker or `BrowserEvents::try_recv` from the WASM event loop. Send one `Subscription` per connection. Start at zero or resume after the last verified sequence. A native empty read means the lease ended. In the browser it means no cached notice is ready. Closing the subscription leaves the task running.
- A `progress` notification carries backend, session, task and request IDs, scenario revision, data snapshot identity, a per-task sequence starting at one and a `Progress` record. The task ID equals the session-scoped request ID. The `dataSnapshotId` is a SHA-256 of compact JSON containing the protocol domain, backend ID and full `Snapshot`. Use this within a session and compare file and analysis context digests across sessions. Only observed changes are sent. The number of state calls has no known denominator. Retrieve the authoritative result by HTTPS and match it to the terminal notification.
- Each subscription samples at most once per roughly 100 ms. The current task retains its last 64 distinct observations. Frame and message caps are 4 KiB. Up to two of eight connections can subscribe. Each lease lasts about 25 seconds. Slow sockets may close sooner. Network I/O and waits occur outside the session lock. Observing a terminal state releases the computation slot. The next accepted task replaces both history and result.
- A gap, future cursor, exhausted terminal stream or replaced task returns `resyncRequired`. Reconnect, check the full snapshot and retained ticket, then retrieve the original task over HTTPS. Stop on replacement. The browser automatically renews a lost stream at most twice before bounded polling. It also polls on silence or a gap. After a full network outage, manual recovery is available in the same page. A service restart invalidates old tickets.
- A terminal response must fit the 32 MiB limit, including the task envelope, before the service publishes completion. A retained `413 response_limit` supersedes earlier progress. A subscriber receives `resyncRequired` and must verify the original request before GET. The same ticket returns the same error on repeated reads. Stop polling, keep the last checked result and let the user choose a smaller query.

The following table describes the broader target. The supported subset is listed above.

| Entry point | Proposed contract |
|---|---|
| LocalClient | Bounded message queues or managed IPC; no public listener for default desktop mode |
| `POST /api/v1/commands` | Shared submission, returning a result or accepted/taskId |
| `GET /api/v1/sessions/{id}/snapshot` | Current revision and full state for initialization/resynchronization |
| `GET /api/v1/tasks/{id}` | State, attempt, progress, failure and artifact references |
| `GET /api/v1/artifacts/{id}/manifest` and bounded chunks | Large results fetched incrementally instead of unbounded trajectory messages |
| WSS event subscription | State/progress/result notifications, with bounded polling fallback |

Existing localhost JSON-lines control and stdio MCP remain adapters to the same engine. A browser cannot directly use raw TCP, so the existing control port is not a completed Web API.

Handshake metadata includes protocolVersion, backendId, commands/capabilities, formats/types, task/result limits, software version and session/artifact retention. Unsupported capabilities fail explicitly rather than being simulated in the client.

Control messages bound size, nesting and object counts. Scientific artifacts use message/segment forms permitted by applicable Blue Books, without a default custom binary-state record. Standard readers preserve numbers, time/frame/origin, units and missing-value semantics before building memory views; missing models/data never become zeros. Decompression bounds compressed and expanded sizes to prevent unbounded allocation from a small response.

File arguments distinguish native paths and remote artifact IDs. Client absolute paths must not be interpreted as server paths, and servers must not read arbitrary submitted paths. Uploads/synchronization include only explicitly selected task inputs, never automatically the standards library, other projects or secret settings.

### Same-origin layered timeline

The project owner can enable a browser entry point on the service above. Install Rust's `wasm32-unknown-unknown` target and match `wasm-bindgen-cli` 0.2.130 to Cargo.lock. The generator's `deno` output mode emits a self-loading ES module. The browser runs it without Deno or handwritten scripts. Supply the credentials and external data required for the selected project.

```text
cargo build --locked --release -p stkcraft-web --target wasm32-unknown-unknown
wasm-bindgen --target deno --no-typescript --out-name stkcraft --out-dir target/web target/wasm32-unknown-unknown/release/stkcraft_web.wasm
stkcraft-server --project mission.stkcraft --eop-file finals2000A.all --cert server.pem --key server.key --client-ca ca.pem --client-cert client.pem --web-dir target/web
```

- Use a trusted build directory. Startup reads just the fixed module and WASM files, limited to 2 MiB and 16 MiB respectively, plus the optional owner-supplied white icon described in [ATTRIBUTION](../../ATTRIBUTION.md). Restart to change the build. Keep private keys in host certificate configuration and outside the assets.
- Open the printed HTTPS address in a browser that trusts the server certificate and has the authorized client identity. Host and any Origin must match the listener's IP and port. Only GETs of the index, generated module, WASM and optional icon may omit the application header. Cross-origin requests are rejected. With Web disabled the native restrictions still apply.
- Other Rust/WASM projects can use `stkcraft_compute_web::BrowserClient::connect().await` on the page's origin. Inspect `session()` for capabilities and snapshot, build a `Request`, then call `submit(&request).await`. Use the returned `Ticket` with `poll` or `cancel` through termination. Clients share one request sequence and one task slot. Read the latest session state after a conflict.
#### 3D workspace and time navigation

- Following the [STK time display and animation reference](https://help.agi.com/stk/content/training/L1_BuildScenarios.htm), the project tree, Earth viewport, optional inspector and docked lanes share a cursor. Object browsing also works without saved views.
- Select a source lane to locate its first endpoint. Use a marker or object row to choose a related lane, then repeat to cycle. Drag to orbit and use the wheel to zoom without changing time. Top right controls resize the dock and toggle details. Narrow views start with the tree closed.
- Read-only `object.state` requests use `bodyfixed` and the current TAI minutes. Check snapshot, object ID, epoch, geocentric origin, units, EOP and kernel identity. Scrubbing invalidates old positions. Playback prepares the next frame before advancing. A late frame cannot replace a new selection. The line connects visible endpoints only inside a reported source window.
- Earth only. Load at most 4096 names. Query up to eight lanes’ endpoints plus one selected object, or initially up to 16 without tracks. Omit unavailable positions. The viewport uses the native camera and ellipsoid occlusion. The [Solar System Scope](https://www.solarsystemscope.com/textures/) texture is credited in [ATTRIBUTION](../../ATTRIBUTION.md). Shading is illustrative. Browser and service checks are separate.


- Loading reads scene metadata, object names and saved tracks. Explicitly launch `timeline.compute` for up to eight tracks and 20,000 windows. Distinct-object thresholds require a common endpoint in the same direction. Reorder, compact layout, solo, hide, zoom, playback and seeking are local display choices. They leave the project and export intact. The download contains the compact JSON result object. Its SHA-256 appears on screen.
- Hover over a track header or focus it with the keyboard to inspect its filters. Below the input tracks, `any`, `all`, optional `coincidence` and `gaps` share the same playhead. All include hidden inputs. Intersection requires every filter track. Coincidence counts a counterpart ID once. A zero count is selectable. An unrequested threshold has no row.
- Select a clip to see its six-row page. Previous and next follow visible inputs when a source is selected and only the selected series on a result row. Hover over the duration total or a clip for integer nanoseconds. Pixel widths and rounded labels are display aids. Use the downloaded JSON for calculations.
- Web requires `interval-set-tai-v2` and the registered accumulation formula evidence. The viewer matches directed endpoints, filters and solve digests, then checks TAI nanoseconds, source totals, the union and gap partition and distinct members. Old or inconsistent responses cannot reach display or download. Update both ends, refresh the session and recompute. The client does not solve access again or infer model accuracy from a digest.
- Select a source window on the Web ruler and expand the clock below its table. Each edge shows either a fixed analysis limit or the lower probe, estimate and upper probe in TAI nanoseconds since the scenario epoch. The search radius applies only if the crossing lies inside the bracket. Failed filters use zero-based indices in that solve. Changing the window updates the evidence. Combined rows and gaps have no source bounds.
- For Rust callers enable `access-evidence` on `stkcraft-compute-api` and pass `stateContext`, the scenario epoch, the analysis range in TAI minutes and a pinned `access.contextSha256` to `timeline::evidence::checked_access_events`. A digest from the same response checks internal consistency only. `None` rejects the evidence. An empty vector means a valid response with zero detected windows.
- On desktop select a source window and click the clock next to its count or press B (`ui.timeline.bounds`). Alt+Up and Alt+Down switch tracks. With the inspector open, moving the playhead follows the current source. Moving into a gap or selecting a combined series removes the source details. A fixed limit has no search radius. The bounds use TAI nanoseconds from the scenario epoch. Duration limits apply inside the analysis range.
- Use the same clock on a combined window, or expand its sources in Web. Hover over a track for the full digest. Scrub to see the most recent interior change, with the first one previewed before it occurs. Selection includes the opening and excludes the closing. Plus and minus signs mark starts and stops. A dash means outside the analysis period. Zero means no detected active tracks on that side.
- Add `includeTransitions: true` to a read-only `timeline.compute` request or read `Comparison.transitions` in Rust. The default response stays unchanged. Model `directed-transitions-tai-v1` groups `intervalReport.transitions.changes` by increasing signed decimal `offsetNs` from the scenario TAI epoch, including both analysis limits. The limits are eight tracks, 20,000 windows and 40,002 instants. Resolve the one-based `edges[].source` against `transitions.sources` by `fromId`, `toId` and `contextSha256`. Use the one-based `window`, `side` and `clipped` to distinguish simultaneous events. An analysis limit may have an empty edge list.
- Apply all stops and starts at the same instant together. Adjacent positive spans appear as `before` and `after`, with null outside the domain. Hidden tracks contribute to `trackCount`. Only a directed threshold query supplies a distinct `memberIds` array. Otherwise the field is null. The `opens` and `closes` lists contain only result lanes changing state. Both can be empty during a handoff. Clients check every result window against validated source events. Missing results stay unavailable. Digests check consistency only. Source crossing radii do not bound aggregate timing errors.
- For native Rust use `stkcraft_engine::intervals::evidence` with the current revision. Check `matches_source` against the ordered endpoints and the full analysis period, and `TrackFilters::matches_access_context` against `stateContext`. Recheck the revision before publication. Read `events()` and `context_sha256()` on that same evidence. An empty slice is a successful solve with zero detections. An absent proof cannot authorize timing claims.
- On a server advertising `includeTransitions`, the browser requests and checks the full change list. Otherwise it uses the original response shape. Recomputing the same view keeps the previous checked board, digest and download together until the new result passes validation. Changing the selection or successfully loading another scene clears the display. Recovery requires the original page and server session. See [P2ba](superpowers/plans/2026-12-21-mission-foundations.md) for offline tests.

### Filter by duration

Read-only `timeline.compute` accepts `minimumDurationNs`, `maximumDurationNs` or both. Limits are inclusive decimal strings in TAI nanoseconds from 0 through 2¹²⁸ − 1. Signs, leading zeros, whitespace, exponents, fractions, JSON numbers, null and reversed bounds are invalid. Omit one limit for an open-ended search. Omitting both preserves the original response. This corresponds to duration filtering of interval lists in the [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm).

This example uses the P2ay clip project. Equal bounds select intervals lasting exactly 41.257781982 seconds.

```json
{"name":"Europe","minimumDurationNs":"41257781982","maximumDurationNs":"41257781982","includeTransitions":true}
```

- Read `intervalReport.durationSelection`. Source, union, intersection, gap and optional coincidence lanes are filtered independently. Sources follow the canonical `intervalReport.sources` order. Resolve the original tracks by `fromId`, `toId` and `contextSha256`. Hidden tracks still participate. Each lane lists one-based original window ordinals in `numbers`. Its `originalCount` refers to the full lane. Only selected rows contribute to `count` and `totalNs`. Empty selections retain provenance.
- The full partition is computed first. Selection leaves the original `any` and `gaps` intact. The selected lane totals can sum to less than the domain length. Use the complete partition to determine gaps. Comparisons use integer differences of estimated endpoints. Actual crossing times may still be uncertain.
- Check `sourceSetSha256` and the optional coincidence context. The selection digest is SHA-256 of compact JSON with object keys sorted and its own top-level `contextSha256` removed. It checks consistency only. Cross-task replay requires an independently retained digest of the entire result. Start a new task after changing a filter.
- Enable `access-evidence` for Rust module `stkcraft_compute_api::timeline::durations`. Construct `DurationFilter::new(Some(41257781982), Some(41257781982))` and call `selected_durations(bytes, expected_sha256, filter)`. Archive bytes must contain transitions. Unfiltered results allow a fresh selection. A previously filtered archive must match both the requested bounds and the reconstructed index. Web response validation also binds the index to the request.

#### Native timeline

- Press `F` or select the funnel in the track toolbar. Optionally enter a minimum (≥), maximum (≤) or both in **TAI seconds**. Include the integer part and use at most nine decimal places. Entering `41.257781982` corresponds to `"41257781982"` nanoseconds in the command. Selection uses solved endpoints independently of display rounding.
- Leave `N` blank for no count limit, or enter an integer from 1 to 20001 without signs, spaces or leading zeros. Select the left or right edge arrow for the first or last N. In a field, `Alt+Home` or `Alt+End` selects the direction and focuses the count. The commands are `ui.timeline.first_intervals` and `ui.timeline.last_intervals`. A new filter defaults to first. Each lane applies duration bounds before the cut. At least one field is required.
- Use `Tab` to switch fields, `Enter` to apply, `Esc` in a field to discard edits and `Shift+F` to clear. Command palette IDs are `ui.timeline.duration`, `ui.timeline.apply_duration` and `ui.timeline.clear_duration`. Invalid input retains the last applied selection. The session filter resets when a saved view is recomputed or the scene revision changes.
- To get the last six intervals lasting at least ten minutes, enter `600` under ≥, press `Alt+End`, enter `6` and press `Enter`. This corresponds to `minimumDurationNs` set to `"600000000000"` and `lastIntervals` set to `6`. On a narrow table each pair of rows shows ordinal and start, then duration and stop. Select a timestamp to seek to that endpoint, or the number or duration for the midpoint.
- Each source and combined lane is filtered independently. The table shows matches, original count and selected duration. A funnel on an empty lane means all existing intervals were filtered out. Hover for the original count. Pages follow selection order. Row numbers, clip tooltips and `B` details retain the original ordinal. Up and Down jump between matching boundaries on the current lane. Hold `Shift` to search visible sources only. Hidden sources still participate in the full comparison. Marking a clip, focusing and snapping use matched intervals. Free playhead scrubbing remains available.
- The filter changes interval display and navigation only. The original partition, profile curves, reports, existing playback marks, project file and copied CSV stay complete. An excluded interval cannot establish a coverage gap.

#### Web timeline

- Open the funnel or press `F` with a result visible. Enter either inclusive TAI duration bound in seconds with up to nine decimal places, a per-lane count N, or both. Choose first or last with the edge buttons or press `Alt+Home` or `Alt+End` in an input. The shortcut focuses N. Leave N empty for all duration matches or enter 1 to 20001 without signs, spaces or leading zeros. A count alone is valid.
- Press `Enter` to apply locally, `Esc` to discard drafts and `Shift+F` to clear. An empty form, invalid field or reversed duration range leaves the previous selection in effect. For example, enter `600` in the minimum field, press `Alt+End`, enter `6` and press `Enter`. Each lane shows its last six qualifying intervals in chronological order.
- Clips, rows and previous/next navigation follow matches. Source jumps follow visible or solo tracks. Combined lanes navigate within the selected series. Each page shows up to six matches with original ordinals. Scrub to inspect source changes inside a match. Statistics include hidden tracks. Combined lanes retain the full source set. A funnel marks a lane whose intervals were all excluded. An originally empty lane stays blank.
- Editing, applying and clearing submit no jobs. The main compute button requests complete lanes without selection indexes. To request an index after applying, use the compute icon next to the download in the evidence panel. It freezes the applied keys before connecting. The client checks that the backend advertises their types and rejects unsupported requests. Reconnect verifies the retained job using its original request.
- The client reconstructs `durationSelection` and `ordinalSelection` for the requested keys from the complete verified lanes. It rejects unexpected, missing or mismatched indexes. A valid reply initializes the display from those keys. While computing or after rejection, the previous result remains readable. Changing views or the coincidence threshold and successfully refreshing the scenario clear it.
- Download saves the complete verified response as `timeline-<SHA-256>.json`. The digest covers the exact file bytes. The tooltip identifies which backend index is present. Local display edits never rewrite that index or change the filename. Use the digest to compare content, not to authenticate its author.

### Select leading or trailing intervals per lane

For `timeline.compute`, supply either `firstIntervals` or `lastIntervals` as a JSON integer from 1 through 20,001. Omit both for the existing response. The following arguments require a saved view of the given name.

```json
{"name":"Europe","lastIntervals":2,"minimumDurationNs":"600000000000","includeTransitions":true}
```

- [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) provides first/last and duration filters. STKCraft defines its own composition order. Complete the interval sets, apply inclusive duration bounds, then keep up to N matches per lane. A budget of 20,000 source windows allows up to 20,001 gaps. Short lists retain every match. Empty lanes return an empty array.
- `intervalReport.ordinalSelection.sources` follows the canonical source order of the full report. Match directed endpoint IDs and `contextSha256`. Touching source rows keep separate numbers. Simultaneous matches on different lanes have separate quotas. Union, intersection, gaps and optional coincidence each use their complete merged rows. Hidden tracks and multiple constraint tracks for a single object retain the existing voting rules.
- `originalCount` is the full count and `eligibleCount` counts duration matches. `numbers` contains original one-based ordinals in ascending time order even for a tail selection. `count` and `totalNs` cover the final rows only. When bounds are supplied, `durationSelection` still contains all duration matches. Use the full `any` and `gaps` for coverage.
- With `access-evidence`, use `IntervalLimit::new(IntervalEnd::Last, 2)` from `stkcraft_compute_api::timeline::durations` for the count in this example. For one lane, pass signed TAI nanosecond offsets to `limit.select(rows, duration)`. For a pinned archive use `selected_intervals(bytes, expected_sha256, limit, duration)` with an optional `DurationFilter`, `includeTransitions` and an independently retained file digest. A supplied index must agree with the external query. Rehashing an incorrect ordinal list cannot make it pass. The native timeline selects locally from complete results. Rust and read-only MCP can generate the replay index.

### Retaining boundaries and grouping across gaps

[STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) describes merging by gap duration. [Connect TimeTool Interval List](https://help.agi.com/stk/SubSystems/connectCmds/Content/cmd_TimeToolIntervalList.htm) exposes both threshold directions. The table defines STKCraft behavior. Equality and composition order have not been measured in STK.

| Rust rule | Retain boundary | Join adjacent rows |
| --- | --- | --- |
| `KeepAtLeast(t)` | gap ≥ t | gap < t |
| `KeepAtMost(t)` | gap ≤ t | gap > t |

Enable `access-evidence` on `stkcraft-compute-api`. Call `timeline::groups::GapRule::group(rows, duration, limit)` on each complete lane. Each half-open interval uses two signed TAI nanosecond offsets from a common epoch. Supply positive, ordered, non-overlapping intervals. Empty lanes are valid. A lane with more than 20,001 rows or an invalid suffix is rejected in full.

Apply inclusive duration bounds, take the first or last N matches, then group. A missing original ordinal always breaks a group. Touching intervals have a zero gap. Both rules keep the boundary at zero threshold. Only the first rule joins touching intervals at positive thresholds. Each group retains one-based original ordinals and every internal separation. Its span equals `selected_ns` plus `bridged_ns`. The former sums the selected rows in that lane. The latter counts only internal gaps. Selected time on the gaps lane is still downtime. Read coverage from the original partition.

Run `cargo xtask lean --groups at-least <ns> <file> <sha256>` offline or use `at-most`. Use a canonical unsigned decimal threshold. Supply one to eight complete responses with transitions and independently obtained SHA-256 digests. Each file is limited to 32 MiB and 128 rows across source and derived lanes. Exceeding a limit rejects the batch. Check `gapRule`, `outputs[].resultSha256`, source identities and each lane's `grouping`. Declared duration and ordinal constraints are replayed. Absent constraints leave all rows eligible. The general theorem `Stkcraft.gap_groups` checks the boundary rules, ordering, exact expansion and span decomposition. Per-file theorems recompute results from integer endpoints and must have empty axiom lists. Full Rust refinement, physical accuracy and event completeness remain unverified.

#### Reading the index in Rust and read-only MCP

The two optional `timeline.compute` keys correspond to the rules above. Supply only one, using a canonical decimal string between zero and `u128::MAX` nanoseconds. Omitting both leaves out `gapGrouping`. This example uses the gap between the first two union rows of the P2ay Europe reply. It requires the corresponding saved view and anchor in the project.

```json
{"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true,"keepGapsAtLeastNs":"5143532409668"}
```

- `keepGapsAtLeastNs` retains boundaries at or above the threshold. `keepGapsAtMostNs` retains boundaries at or below it. The command rejects fractions, signs, leading zeroes, nulls, JSON numbers and simultaneous directions.
- `intervalReport.gapGrouping.sources` follows canonical source order. Identify sources by `fromId`, `toId` and `contextSha256`. Hidden tracks participate. Grouping applies independently to `any`, `all`, `gaps` and optional `coincidence`. The counts `originalCount` and `eligibleCount` refer to original rows and duration matches. Empty selections retain the lane with an empty `groups` array.
- Each group's `numbers` refer to the original full lane. Both `startOffsetNs` and `endOffsetNs` are relative to `epochTai`. The array `gapsNs` gives one separation per neighboring pair inside the group. Separate `selectedNs` and `bridgedNs` totals appear on groups and lanes. Retained gaps between groups never enter these totals.
- `contextSha256` covers the sorted index excluding itself. This includes the algorithm identifier `gap-grouping-tai-v1`, retention condition, filter order, source set, optional coincidence query, parent selection digests and lane results. A condition change remains visible even when the selected rows coincide. Digests check consistency. Obtain reference values independently from a trusted source.
- The command can omit transitions. For full replay pass `includeTransitions: true` and retain the compact result bytes outside the protocol envelope. Call `stkcraft_compute_api::timeline::durations::checked_grouping(bytes, expected_sha256, params, expected_source_set)` with an independently retained response digest, the original arguments and the expected source set digest. A missing index, mismatched request, stale source set or disagreement with reconstructed groups yields `None`. The archive-only `checked_durations` also reconstructs every declared index. It cannot determine caller intent.
- Grouped replies exceeding 32 MiB are rejected as a whole. The web client rejects unsolicited grouping.

### Native timeline controls

Press **F** and use either gap icon in the filter panel. With a field focused, **Alt+PageUp** retains gaps ≥ the threshold and **Alt+PageDown** retains gaps ≤ it. Type TAI seconds with up to nine decimal places. Blank disables grouping. Zero is valid. **Enter** applies all fields together. **Esc** restores the last applied fields and **Shift+F** clears all three criteria. Recomputing the view also clears them.

Each lane keeps its original clips. Visible dashed lines indicate gaps within a group. The **G** column identifies the group even when it spans pages. Click the badge to seek the first member's midpoint. Hover to read the original range and both totals in nanoseconds. **#** seeks an individual midpoint. Start, stop, boundary evidence and clip marks refer to the original member. The totals beside the clip and gap icons correspond to `selectedNs` and `bridgedNs`. The local view does not edit the coverage partition, copied CSV or saved view.

### Web timeline grouping

Press F on the timeline. With an input focused, Alt+PageUp retains gaps at least as long as the threshold. Alt+PageDown retains gaps at most that long. Enter TAI seconds with up to nine decimal places. Blank disables grouping and zero is valid. Enter applies locally, Esc discards the draft and Shift+F clears. Dashes connect original members of a group. Click G to jump to the first member's midpoint across pages. Click the interval number for its boundary evidence. Hover over G for original numbers, selected time and bridged time in nanoseconds.

The main compute button requests complete lanes. To save an indexed result, apply the filter and use the compute button next to download. The backend must advertise the chosen direction as a string parameter. Unsupported requests fail. Reconnection resumes the original job. The web client checks the job, scenario and sources and rebuilds each index from the parent selections and complete lanes. Missing, extra, stale or inconsistent indexes cannot replace a checked result.

Download preserves the last accepted compact JSON in full. Compare the bytes against the original request and an independent trusted digest. Local edits and clearing the panel leave the file's `gapGrouping` unchanged. The display distinguishes offline replay, WSS notifications and HTTPS retrieval.

### Two-source differences

The two-list Minus and XOR operations in the [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) provide the functional reference. Returning both differences and XOR together, half-open intervals, canonical source positions and evidence links are STKCraft conventions.

1. Run `timeline.compute` on a saved view with `includeTransitions: true`. Identify both entries in `intervalReport.sources` by `fromId`, `toId` and `contextSha256`. Include hidden lanes. Display order and names do not identify sources. Match each context when the same endpoints have different constraints.
2. Repeat the request with `leftSource`, `rightSource` and `expectedSourceSetSha256`. Choose distinct one-based canonical positions among at most eight sources. Use the prior `intervalReport.sourceSetSha256`. Missing fields, out-of-range positions, omitted transitions and stale source sets fail. Confirm both identities again after a new solve.
3. Read `intervalReport.difference`. For left A and right B, `minus` contains A alone, `reverseMinus` contains B alone and `xor` is their union. Each lane has `windows`, `count` and decimal string `totalNs`. Empty results retain an empty array, zero count and zero total. Duration limits, ordinal cuts and gap groups leave the complete input lanes intact.
4. `startOffsetNs` and `stopOffsetNs` are integer nanoseconds from the same `epochTai`, with the start included and stop excluded. Apply all stops and starts at a tick before classifying the following span. XOR can remain continuous across a change of owner. Resolve one-based `startChange` and `stopChange` in `intervalReport.transitions.changes` and inspect every boundary and interior change's `edges`. A source search radius does not bound the combined result.

This request is specific to the P2ay Europe sources. Obtain the actual source list and digest for any other project.

```json
{"name":"Europe","includeTransitions":true,"anchorId":1,"minimumObjects":2,"leftSource":1,"rightSource":2,"expectedSourceSetSha256":"d30e3d7d0deef6f14ac139eba3079c8e69bff3ad6828125314b4b7ec9f9a48fa"}
```

Enable `access-evidence` in `stkcraft-compute-api`. Construct `timeline::transitions::difference::SourcePair::new(left, right, source_set)` with the independently retained source set digest. Use `timeline::durations::selected_difference(bytes, expected_sha256, &pair)` for local computation on a complete response. For a requested index, pass the original parameters and an independently retained compact result digest to `checked_difference(bytes, expected_sha256, &params)`. An existing index must match reconstruction. A missing requested result fails. See [formal methods](formal-methods.md) for proof scope.

### Native two-track comparison

Pin at least two solved tracks, then press **D** or select the comparison icon. The initial canonical sources are #1 and #2. **Alt+A** and **Alt+B** cycle each operand, skipping the other. With two sources use **Shift+D** or the swap button. Press **D** again to close. The combine button returns to union, intersection, coincidence and gaps.

- `L` is a display swatch number. `#` is the canonical source position for this solve. They can differ. Hover over a selector label for direction, constraints and full digests. Reordering or hiding tracks keeps the binding. Adding or removing a pin, revising the scene or publishing a new solve clears the comparison.
- A − B, B − A and A ⊕ B use both complete sets of detected windows. Wide screens show full totals above the lanes. Hover over a result header for exact TAI nanoseconds and the difference digest. F, first/last limits and grouping affect the drawing and table only. Window numbers remain stable. Copy CSV still exports the combined result of all pins. Use `timeline.compute` above for the actual difference data.
- Select a result lane and click a clip or table number to seek. Press B inside the window to inspect A, B and other events. Track counts include all sources. Up and Down follow the selected lane. Edges retain the original transition minutes and stops are exclusive. Rounding for display preserves the underlying integer nanoseconds.

### Web comparison and recovery

1. Compute the timeline with transition details. With at least two sources, press D or click the comparison icon. Alt+A and Alt+B cycle the operands. Shift+D swaps them. Form fields retain their own keyboard behavior.
2. The # numbers identify canonical sources. Hover to inspect the original track, direction, constraints and solve digest. Check the constraints and digest even for identical endpoints. Order, visibility, solo and filtering preserve these bindings. The three comparison lanes replace the aggregate lanes. The union and simultaneous coverage summaries still use all sources.
3. The strip shows complete durations. Hover for TAI nanoseconds. F opens filters. The table retains original window numbers. Filtering and grouping leave full windows intact. Select a window and press B for evidence. Plus and minus indicate entry and exit. A and B identify the operands. Simultaneous changes from other tracks remain visible.
4. “归档” means the ordered comparison matches the accepted difference digest. “本地” indicates a local projection. Downloads always contain the original accepted JSON. Hover over the download button to see the original pair. To obtain a file for a different selection, explicitly submit the index request beside the provenance heading. A normal computation requests full results and clears local selections on successful publication.
5. Recovery verifies the original session, request, revision and sources without resubmission. Pending jobs lock source selection. A mismatched comparison or invalid evidence leaves the last accepted result intact. Replacing the scene or view clears the previous comparison. Offline browser replay and Rust client HTTPS/WSS loopback were tested separately. Browser mutual TLS reconnect and recovery across server restart are unverified.

### Fixed time offsets for scheduling

Fixed Time Offset in [STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) takes a reference interval list. [Connect Interval List](https://help.agi.com/stk/SubSystems/connectCmds/Content/cmd_TimeToolIntervalList.htm) interprets the offset in Connect time units. STKCraft defines its own TAI nanosecond input, sign, clipping and provenance rules. A shifted schedule provides no evidence of access at the new time.

1. Call `timeline.compute` on the saved view with `includeTransitions` enabled. Check endpoints and context in `intervalReport.sources`. Retain the one-based source number and `sourceSetSha256`. Hidden tracks participate. Display order cannot identify a source.
2. Retain the request and add `offsetSource`, `expectedSourceSetSha256` and `timeOffsetNs` as a signed decimal string. Positive shifts move later and negative shifts earlier. Use `"0"` for zero. A leading plus, leading zeros, negative zero, non-integers, out-of-range values and changed sources are rejected. Any endpoint addition overflowing i128 fails the entire request. Paired differences share the same source-set digest. Duration and ordinal selections, grouping and differences leave the complete input intact.
3. Each row of `intervalReport.fixedTimeOffset` retains the original ordinal, source change numbers, translated endpoints relative to `epochTai` and clipping status. Intersect [a+d,b+d) with the original domain [L,H). If b+d ≤ L or a+d ≥ H, retain the reason and a null `window`. Other rows use `clippedStart`, `clippedStop` or `inside`. Only nonempty windows contribute to `count` and `totalNs`. No extrapolation or merging of adjacent source windows occurs.

This P2bs Europe request places the first start 1 ns before the domain to test clipping. It retains six windows totalling 3633679504394 ns. Obtain the appropriate digest for other projects.

```json
{"name":"Europe","anchorId":1,"minimumObjects":2,"includeTransitions":true,"offsetSource":1,"timeOffsetNs":"-49065124969483","expectedSourceSetSha256":"d30e3d7d0deef6f14ac139eba3079c8e69bff3ad6828125314b4b7ec9f9a48fa"}
```

Enable `access-evidence` in `stkcraft-compute-api`. Build a query with `timeline::transitions::offset::TimeOffset::new` and use `timeline::durations::selected_time_offset` on the original archive. To verify a declared schedule, supply the exact reply bytes, independently retained SHA-256 and original parameters to `checked_time_offset`. Read-only MCP exposes the same command.

#### Typed Rust schedule rows

Use `timeline::durations::checked_schedule(bytes, result_sha256, params)` for the declared result or `selected_schedule(bytes, result_sha256, &query)` for a local projection on its parent. A different declared shift fails validation. For a live computation, pass the source-set digest from the checked report to `report.transitions.schedule(&query, &report.source_set_sha256)`. Do not use the request itself as the authority for that digest.

- `Schedule::track_index` takes the full set of checked context digests and original window counts in display order, including hidden and empty tracks. It returns a zero-based position. Missing, duplicate or stale entries invalidate the binding. The source, row and change numbers remain one-based.
- Each `ScheduleRow` keeps the original start and stop in `original`. Read `change` to trace the event, `minutes` to revisit the solver estimate and `offset_ns` for exact TAI ticks. Rounding to nanoseconds can lose the original floating-point value.
- `shifted` contains the two unclipped ticks. `status` distinguishes both clipping directions and both exclusions from an interior window. Only a retained row has a `retained` span with `start_ns`, `stop_ns` and `width_ns`. An empty source yields a valid schedule with no rows. A failed check yields `None`.


#### Native timeline schedules

Pin computed access tracks or recompute a saved timeline view. Press `T` to show or close the schedule. The initial query uses source #1 and zero shift. `L` identifies the pinned track, while `#` identifies its source in the canonical set. Hover over the source to inspect the endpoints and digests.

- `Alt+T` cycles through sources with the last applied shift. Edit Δt in TAI nanoseconds and press Enter or click the check mark. The native field accepts an optional plus on positive integers and normalizes it for the API. A rejected edit leaves the previous result in place.
- `Alt+J` and `Alt+K` step through original windows, including excluded rows. `Alt+I` and `Alt+O` seek to the original start and end. `Shift+T` seeks to the retained start. Click an outlined clip to select its row and seek to its midpoint. All use the 3D view's clock.
- The read-only schedule uses the same ruler. Hover to inspect the original and shifted bounds, clipping or exclusion. The schedule contributes nothing to access statistics, snapping or CSV. Reordering, hiding and filtering preserve the source. Solo hides the schedule. Changing pinned membership, replacing the solved view or editing the scenario clears the schedule. It is not saved to the project.

#### Web timeline schedules

After a verified solve with transitions, press `T` in the workspace or use the schedule icon. The outlined lane scrolls with the existing tracks under the Earth view. It shares the same TAI cursor. `Alt+T` cycles canonical sources. Enter applies a local preview in nanoseconds. Use the same row and edge shortcuts as on desktop. Hover over an offset clip for the original, shifted and retained bounds. An excluded row still gives access to its original endpoints.

The compute control in the inspector submits the last applied offset, source-set digest and active filters or pair. The normal compute action requests the full view. Source changes and offset edits are locked while a job is pending. Recovery reuses the original request. A changed sign, source, snapshot, missing projection or unsolicited index cannot replace the accepted result. Download always returns the last verified server response, including its original indexes. Local changes never rewrite those bytes.


### Interval list span and extrema

Set both `includeTransitions` and `includeIntervalExtrema` in `timeline.compute`. The response at `intervalReport.intervalExtrema` contains `sources` in canonical order and the `any`, `all`, `gaps` and optional `coincidence` lanes. Identify sources by direction, object IDs and context digest. Other filters, groups, differences and offsets can accompany this request without changing the complete lists. Omit the new switch for the original response format.

- `span` extends from the first start to the last stop. Its `durationNs` equals `totalNs + interiorGapNs`. Internal gaps exclude both outer margins. Endpoints are half-open TAI offsets from `epochTai`. Nanoseconds are decimal strings.
- `longest` and `shortest` retain the original one-based number, offsets and duration. The earliest row wins a tie. For an empty list both picks, `span` and `interiorGapNs` are null. Count and total are zero. Invalid, reversed or overlapping rows reject the list. Touching intervals keep their individual numbers.
- With the `access-evidence` feature of `stkcraft-compute-api`, use `timeline::transitions::extrema::IntervalSummary::from_intervals` for integer endpoints relative to one epoch. For archives call `timeline::durations::checked_interval_extrema` with the original bytes, an independently pinned SHA-256 and the original request parameters. Keep the external pin separate from the reported digest.
- Hover over the window count on desktop or Web for complete-list statistics. The header continues to show the selected count and duration. Web requests the index automatically when both booleans are advertised. Missing, unsolicited or inconsistent indexes leave the last accepted result in place. Older responses support local tooltips from the validated complete endpoints.
- Run `cargo xtask lean --extrema <file> <sha256>` on earlier archives. Indexed responses also trigger extrema checks under `--timeline` or a matching `--groups` run. See `formula.evidence.timelineAudit.intervalExtrema` for scope. A span may include inactive time. Numbering, ties and empty-list handling are local conventions. See the interval list selection features in the [STK 13.1 Time Tool](https://help.agi.com/stk/13.1.0/Content/stk/timeTool.htm).

### Shared workspace

`stkcraft_render::workspace::Layout` owns the visibility, preferred bounds and position of the three auxiliary windows. Use `ui.window.tree`, `ui.window.time`, `ui.window.tools`, `ui.window.height` and `ui.window.focus`. The scene occupies the entire client surface. A title bar moves a window without seeking time or rotating the camera. Escape restores a focused layout. The Web title bars also accept arrow keys and Home. Window positions belong to the current session and never enter a mission file.

Native egui and the read-only WASM client still have different control bindings. Opening a window does not grant access to an operation. The Web canvas and its ECEF overlay use one projection and the shorter dimension sets the field of view. The CPU raster has a fixed pixel budget. Resizing does not alter state samples, SI units or time.

### Shared 3D navigation

Both hosts take tool order and commands from `stkcraft_render::workspace::CAMERA_TOOLS`. Zoom in, zoom out and reset use `ui.camera.closer`, `ui.camera.further` and `ui.camera.home`. Hosts bind translations and SVGs and pass actions to `Camera3d::navigate`. Focus mode hides the camera tools. Floating windows leave the viewport unchanged.

Left drag orbits the target. Right drag down moves closer and up moves away, following the [public STK 3D training](https://help.agi.com/stk/13.1.0/Content/training/L1_BuildScenarios.htm). Middle drag translates the eye and pivot together. Home resets the scene, retaining the selected desktop focus body or object. Home on a Web title grip still restores window placement. Motion uses logical pixels, independent of raster size. A downward right drag of 80 points or upward wheel motion of 100 points, three lines or one page gives the same increment as one zoom-in click. Zero vertical wheel motion leaves scale unchanged. Sensitivity and middle drag are local choices.

The shorter axis spans 45°. Web uses `EarthViewport::from_fixed` for Earth-fixed translation and rejects other targets, nonidentity axes and viewpoints inside Earth. Centred `new` and `with_size` discard inertial translation. Navigation consumes available states without computing access or changing the project, permissions or TAI cursor. Matching projection does not guarantee matching lighting, tracks, labels, pixel density or remote editing capabilities.

### Positive gaps between intervals

Set `includeTransitions` and `includeGapExtrema` to true. Each complete list in `intervalReport.gapExtrema` includes `intervalCount`, a positive gap `count`, `totalNs`, `shortest` and `longest`. Exclude leading and trailing margins. Each positive gap begins at the previous stop and ends at the next start. `before` and `after` identify one-based original neighbors. Ties select the earliest pair. Without a positive gap both extrema are null. Filters and scheduling do not change these lists.

Use `timeline::transitions::gap_extrema::GapSummary::from_intervals` and the `access-evidence` feature. Verify the exact bytes, retained digest and request using `timeline::durations::checked_gap_extrema`. A declared index must match its recomputation before publication or download. Replay a pinned parent with `cargo xtask lean --gap-extrema <file> <sha256>`. The model covers integer comparisons and totals. It does not certify physical event discovery or the Rust implementation.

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

### Geometric WGS84 motion

The Rust entry points are `engine.mission_snapshot().lla_state(name, minutes)` and `lla_track(name, span, sample_seconds)`. A span is a pair of TAI minutes relative to the scenario epoch or `None` for the analysis period. Each point retains its TAI epoch and, where applicable, OEM interpolation support. A series uses the Earth site, TLE or Earth OEM source of an object or attached sensor. The Cartesian grid includes both endpoints and permits up to 10,000 rows over seven days with steps up to one day.

- Request `object.subpoint` with `kinematics:true` for a single instant. Use `report.preview` with `kind:"lla"`, `target` and `sampleSeconds` for a series. Pass `stateContext.lla.contextSha256` as `expectedContextSha256` to `report.generate` to reject a changed context before writing. Check the EOP policy and prediction flags. CSV and TXT keep explicit units, the digest and the EOP summary. Keep the JSON for full evidence.
- `stateContext.geodetic.method` distinguishes three paths. `stored` returns validated site coordinates without projection. `inverse` converts a fixed-frame satellite position to WGS84. `kinematic` also projects velocity. Earth sites and their sensors first need the forward conversion. `earthRotationRequired` describes the path. Check `dailyEop` separately for actual use and prediction flags. These formula references cover geodetic processing only.
- When `longitudeDefined` is false, a basic response retains a site's supplied longitude or uses the axial convention of zero degrees. Kinematics returns null. The inverse rejects the centre and ambiguous normals. Preview again before export because `contextSha256` now binds projection evidence. CSV and TXT add `# formula=` comments and keep the same data columns.
- In the report panel select LLA and generate a preview. The five SVG controls switch position, rates, velocity direction, speeds and geocentric subpoint coordinates for the table and three timeline lanes. Hover for values and click a sample to seek. Missing angles are null in JSON, blank on export and gaps in the plot.
- [LLA State](https://help.agi.com/stk/subsystems/dataproviders/Content/html/dataProviders/LLA_State~Vehicle.htm) and [Heading](https://help.agi.com/stk/13.1.0/SubSystems/dataProviders/Content/html/dataProviders/Heading.htm) define the public comparison scope. The model uses [EPSG 9602](https://epsg.io/9602-method) with WGS84. Height is ellipsoidal. The direction of ITRF velocity is measured clockwise from local geodetic north with elevation above the tangent plane. Horizontal speed at altitude differs from the speed of the normal foot on the ellipsoid. `centricLatDeg`, `centricLonDeg` and `subpointRadiusKm` refer to the normal foot at zero ellipsoidal height. No attitude, terrain, geoid or light-time correction is inferred. STK agreement remains unverified.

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
| L3 `stkcraft-compute-api` | Shared command and task values and client trait. Artifact transport pending. |
| Executors and HTTP/WSS adapters | L4 or apps; managed engine tasks, without engine depending on upper implementations |
| `stkcraft-server` and L4 `stkcraft-compute-https` | Headless single-project service and blocking native client with shared value types. L4 `stkcraft-compute-web` supplies the async Rust/WASM client used by `stkcraft-web`. |
| `ui-egui` and render | Consume view models/resolved states; submit through compute clients; remove kernel catalog/acquisition ownership |
| Native, CLI, MCP/control and Web entry points | Shared contracts with platform-specific executors, identities and clients |
| Current scenario schema/persistence | Explicit source/snapshot-reference migrations, without persisting remote cache locations |

`frames` must not depend back on `ephem`; L0/L1/L2 do not depend on network/job APIs. Scientific values remain in existing low layers, control DTOs in L3 with boundary conversion. New crates/apps require workspace/layer registration, not changes to shared CI workflows in a feature change.

## 12. Delivery order and acceptance

1. Establish fixed local scientific contexts, mandatory NAIF profiles and no silent fallback.
2. Move catalog/resources from render/UI into the data service; add executable jobs and LocalClient so UI does not hold locks during heavy work.
3. Add compute-api, a headless server composition and remote adapters; both clients invoke the same tasks.
4. Add versioned view chunks, playback, cancellation, idempotency, event resumption and persistent artifacts.
5. The same-origin timeline has run in Chrome. Validate further browsers and deployments, evolve trusted byte-block delivery according to measurements and verify offline Workers separately by type and budget.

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

`cargo xtask wasm` checks render, native UI compatibility and the Web timeline build. Record browser runs separately. UI-owned kernel management and mutable engine state remain. Public deployment, persistent tasks, a full browser workbench and STK numerical accuracy are unverified. This English draft awaits human review before publication.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-23 | minor | Document Web 3D integration, state validation and limits. |
| 2026-12-23 | minor | Document P2by shared camera commands, input units, Earth-fixed pan and short-axis framing. |
| 2026-12-23 | minor | Document shared floating windows and P2bx adjacent gap evidence. |
| 2026-12-23 | minor | P2bw Document complete interval statistics, invocation and evidence scope. |
| 2026-12-23 | minor | P2bv Document typed Rust schedules, full track binding and original endpoint values. |
| 2026-12-23 | minor | P2bu Distinguish local schedule previews, indexed jobs, recovery and original downloads in the Earth workspace. |
| 2026-12-23 | minor | P2bt Document native schedule controls, source identity and invalidation. |
| 2026-12-23 | minor | P2bs Document fixed offset source binding, direction, clipping, replay and evidence limits. |
| 2026-12-23 | minor | P2br Document Web comparison, immutable downloads and recovery scope. |
| 2026-12-23 | minor | P2bq Document native comparison selection and evidence. |
| 2026-12-23 | minor | P2bp Document ordered pair requests, evidence and replay. |
| 2026-12-23 | minor | P2bo Document grouped Web lanes, recovery and downloads. |
| 2026-12-23 | minor | P2bn Document native grouping and navigation. |
| 2026-12-23 | minor | P2bm Document grouped timeline requests, results and replay. |
| 2026-12-23 | minor | P2bl Document the Rust gap rules, separate time totals and offline evidence. |
| 2026-12-23 | minor | P2bk Document local ordinal filtering, explicit indexed runs, recovery and digest-based downloads. |
| 2026-12-23 | minor | P2bj Document native first/last counts, shortcuts and narrow table targets. |
| 2026-12-23 | minor | P2bi Describe count limits, composition order and verified replay. |
| 2026-12-23 | minor | P2bh Document browser filtering, original ordinals and complete JSON download scope. |
| 2026-12-23 | minor | P2bg Document native duration controls, keyboard navigation, scope and reset conditions. |
| 2026-12-23 | minor | Document duration filtering, original ordinals and archive replay. |
| 2026-12-23 | minor | Document recovery when the server cannot encode the terminal response within budget. |
| 2026-12-23 | minor | Bind recovery to original request bytes and retain validated timeline output. |
| 2026-12-22 | minor | Document WGS84 motion, timeline lanes and reproducible LLA exports. |
| 2026-12-22 | minor | Describe WSS observation, cursor recovery, resync and polling compatibility. |
| 2026-12-22 | minor | Add the same-origin Rust/WASM client, layered timeline and recovery limits. |
| 2026-12-22 | minor | Document single-project HTTPS, source projection, retries and task retention. |
| 2026-12-22 | minor | Describe the local compute client, command discovery and shared admission limits. |
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-09 | major | Use applicable Blue Book scientific payloads and withdraw the default custom binary-state layout; preserve separate control envelopes and memory/GPU implementation values |
| 2026-11-09 | major | Record the owner-approved shared-backend direction for both clients, mandatory NAIF services, display/science boundaries and deployment/acceptance contracts; implementation remains proposed |
