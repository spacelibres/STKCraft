> **Last reviewed:** 2026-12-30 · **Last updated:** 2026-12-30 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft MCP server

## Project sessions · 0.1.149

Use `stkcraft_mcp::serve_project` for one selected revision. The host verifies permissions at each transfer. The 13 read-only `PROJECT_QUERIES` and `knowledge.status`, `knowledge.list`, `knowledge.search`, `knowledge.skill`, `knowledge.system` form the upper bound. Check `tools/list` in that session. Requests for unavailable tools, including task submissions, return `-32602`. General local sessions still use `serve`. Local access to `kernel.constants`, `kernel.orientation` and `object.subpoint` does not grant these tools to project sessions.

## chain.access

Check `tools/list` for the selected project revision. When advertised, the ordinary query and task submission both accept the exact Chain name from `object.list`. Creation and editing remain local. Example arguments for a synthetic project follow.

```json
{"name":"Relay","durationOrder":"shortest","includeTransitions":true,"sampleStepNs":"300000000000","includeStrandEdges":true,"cursorOffsetNs":"6040000000000"}
```

Only `name` is required. For optional sampling or a cursor frame, supply `durationOrder` (`longest` or `shortest`). Send decimal nanosecond strings. The grid starts at the analysis start. The cursor is relative to the scenario epoch on TAI. Edge insertion requires a grid. Inspect `chain.complete`, `chain.gaps` and `chain.strands` with one-based connection numbers into `view.tracks`. Check the source, context and revision before matching `chain.frame` to the scene. An expired sampled path is excluded from the live links. Discard results when the project revision changes.

## constellation.access

See STK 13.1 [constellation membership](https://help.agi.com/stk/13.1.0/Content/chains/constellation-01.htm) and [constraints](https://help.agi.com/stk/13.1.0/Content/chains/constellation-02.htm). This implementation covers explicit membership and a single directed connection to an anchor. No nested groups, owner grouping, multi-hop routing or STK oracle comparison.

Read `object.list` in the current local project. Use the actual `objectId` of each satellite, facility, target or sensor. Adding a parent does not add its sensors. The following synthetic requests assume sites 2 and 3 and a satellite 1. Check tool availability and obtain confirmation before editing. The hosted read-only tool list is unchanged.

```json
{"method":"object.create.constellation","params":{"name":"Sites","memberIds":[2,3]}}
```

```json
{"method":"constellation.access","params":{"name":"Sites","anchorId":1,"role":"from","restriction":"atLeast","minimumObjects":2,"filters":{"los":true,"minElevationDeg":5.0}}}
```

`constellation.set` replaces the complete ordered `memberIds` array by name. A project may have up to 256 groups with 0–1024 distinct physical members each, subject to the overall object limit. Renames preserve membership and deletions prune removed IDs. Removing a group keeps its members. A group has no state vector or parent body. Older readers reject schema 14 projects containing the optional `constellations` extension.

A query expands 1–8 members into transient tracks with common `filters`. With `role: "from"` each member sends to the anchor. With `"to"` the anchor sends to each member. The restrictions `any` and `all` require one and all members respectively. Only `atLeast` accepts and requires `minimumObjects` between one and the member count. Inspect `intervalReport.coincidence` and the returned IDs. The query does not save a view. A separate `timeline.set` saves a snapshot of the tracks and will not follow later membership edits.

An explicit `filters.minElevationDeg` uses the source endpoint's WGS84 normal. To apply a minimum elevation at each station, put the stations in the group and choose `role` equal to `from`. Reversing this direction puts the explicit constraint at the satellite. Site elevation masks apply in both directions.

## object.relative

Use a trusted local project with `stkcraft-cli mcp --read-only --project <file>`. In the built-in sample, request

```json
{"from":"GPS BIIR-5","to":"ISS (ZARYA)","frame":"icrf","timesMinutes":[0,1.5,3]}
```

The vector is target minus observer, both Earth-owned, in icrf (default), gcrf or j2000. Set minutes, omit it for the cursor, or use 1 to 64 strictly increasing timesMinutes in TAI minutes from the scenario epoch. The request fails as a whole on a missing state or zero separation. Both identities and epochs are in stateContext. A sensor inherits the position of its parent.

Compare the geometric subset of [STK Relative Motion](https://help.agi.com/stk/Subsystems/dataProviders/Content/html/dataProviders/Relative_Motion.htm). Relative position is in km and velocity in km/s. Projected range rate in km/s is positive for recession. Right ascension from +X toward +Y and declination from the XY plane are radians. Their rates are rad/s from the supplied velocity. They may differ from finite differences of a propagated track. At either pole, right ascension and both angle rates are null. No light time, refraction, aberration or visibility decision. Unavailable in selected account projects.

### Primary orbital frames

```json
{"from":"ISS (ZARYA)","to":"GPS BIIR-5","orbitalFrames":true,"timesMinutes":[0,1,3]}
```

Use an Earth satellite as `from`. Construct the axes from its geocentric position and inertial velocity at each epoch. R points outward, C follows position crossed with velocity, and I follows C crossed with R. T follows velocity and N follows T crossed with C. Zero speed, nearly radial motion or one unresolved state rejects the entire request.

- `orbital.ric` and `orbital.ntc` contain projected `positionKm` and `inertialVelocityDiffKmS` in the axis order listed in `orbitalFrames`. Signed `timeDifferenceS` divides in-track displacement by the primary inertial speed.
- `orbital.sampledRates` uses actual TAI intervals in seconds. Interior points use a nonuniform quadratic derivative, endpoints use the adjacent secant and one point returns null. The `ricKmS` and `ntcKmS` fields differentiate moving coordinates. The norm of the first gives `speedRelativeToRicKmS`.
- `sampledRates.rangeRateKmS` differences the range. The `rangeRateDotKmS2` field differences the outer projected `rangeRateKmS`. These numerical rates depend on sample spacing and the input model. Analytic rotating velocities are unavailable.

## object.elements

See the [STK Classical Elements data provider](https://help.agi.com/stk/Subsystems/dataProviders/Content/html/dataProviders/Classical_Elements.htm). Bind `BODY399_GM` with a known source, digest and scale using `kernel.bind_gm` in the native host before saving. Use `stkcraft-cli mcp --read-only --project <file>` with a trusted local project. Restricted project sessions exclude this command. The tool accepts neither a path nor a GM override.

```json
{"name":"ISS (ZARYA)","frame":"icrf","timesMinutes":[0,2,7]}
```

- Use `minutes` for one time, defaulting to the cursor, or `timesMinutes` for 1 to 64 TAI minute offsets from the scenario epoch. Times must increase strictly after nanosecond conversion. The default is ICRF. GCRF and J2000 are also supported. One failed sample rejects the whole request.
- Check `epochTai`, `positionKm`, `velocityKmS` and `stateContext` on every row of `samples`. Inspect the digest, bits, units and `geocentricTtScaled` declaration in `gmSource`. The GM applies to the inverse conversion. Refer to each state for the propagation or interpolation source. Never use these values as mean TLE elements.
- Distances use km, velocities km/s, angles rad and periods s. Equatorial orbits have no reported RAAN. Argument of periapsis is absent for equatorial and near-circular states. Near-circular states also omit true and mean anomaly. The Cartesian state remains available. Periapsis radius is measured from Earth's center. Open conics have no period. Hyperbolas report dimensionless `hyperbolicMeanAnomaly` and parabolas report `barkerParameter`. See [scope](formal-methods.md#p2eo).

## Verified scope · 0.1.116

Use `stkcraft-cli mcp` to reopen a local project, recompute a multitrack timeline and preview reports. This example selects a project at startup for a read-only session.

MCP and the [read-only HTTPS service](runtime-and-data-services.md#read-only-https-available-now) own separate sessions. Task IDs cannot cross processes. Both omit GM paths and local diagnostics, OEM filenames and kernel paths. Compare sources by digest. The daily file hash appears in `eop.sha256` or `dailyEop.sha256`. The separate `eopSha256` includes the model, prediction policy and loading status.

When the owner enables `--web-dir`, the Rust/WASM browser and native HTTPS clients share a backend snapshot, request sequence and task slot. The workflow is available at `stkcraft://skills/stkcraft`. Browsers do not launch stdio MCP. Compare `timeline.compute` by saved view, time scale, source digests and complete result. Local sorting and hiding affect display only.

[WSS progress](runtime-and-data-services.md#read-only-wss-task-notifications) belongs to the HTTPS computation session. MCP `tasks/get`, `tasks/result` and `tasks/cancel` require a task ID assigned on their own stdio connection. Never substitute an event sequence, state-call count or HTTPS request ID.

```sh
stkcraft-cli mcp --project mission.stkcraft --read-only
```

The local stdio server loads the selected project before serving requests. Omit `--project` for an empty session. A load failure stops startup. If a referenced ephemeris is unavailable, clients can still inspect saved views but computations that need it fail. Clients cannot switch project paths.

- `--read-only` uses one catalog for discovery and execution. With no CK snapshot, 20 explicitly exposed commands with a declared schema and a read-only engine effect can run. Omitting this flag enables 31 tools, including `scenario.sample`, `scenario.new`, `scenario.set`, `object.create.satellite`, `object.create.facility`, `object.create.sensor`, `sensor.set`, `access.settings`, `timeline.set`, `timeline.remove` and the file-capable `report.generate`. Read-only mode governs command effects. Diagnostic logs remain available. Binding a CK snapshot adds kernel.pointing in either mode.
- For an existing Earth satellite, pass `kind=lighting` and `target` to `report.preview`. The host must bind DE440s and naif0012.tls by default. Check sources, penumbra and sampling limits in [Lighting times](lighting-times.md).
- For simultaneous access and lighting, send `constraints` to `access.compute` with a `lighting` entry per endpoint. Check `stateContext.access.geometry.lighting` and the crossing indices. See [the two-endpoint example](lighting-times.md).
- For [schedules](access-time.md), apply `intervals` to each endpoint in TAI minutes from the epoch. Filter split windows with `duration` in seconds. Verify `access.temporal`, condition indices and duration bounds on replay.
- For [angular access limits](access-angles.md), specify `azimuth` or `sunGroundElevation`, the endpoint and inclusive bounds in degrees. Verify `stateContext.access.geometry.angles` and the source before replay.
- Use command IDs as tool names. Call `timeline.list` and pass a saved `name` to `timeline.compute`. It returns the `view`, recomputed `tracks` in saved order and the `intervalReport`. Visibility affects display only. Hidden tracks participate in the saved view's interval operations. For one station call `access.compute`. To verify a report against that calculation, pass the same endpoints and constraints and supply `stateContext.access.contextSha256` as `expectedContextSha256` to `report.preview`. Preview rejects any `path`, including null.
- Native hosts accept 2025-11-25. All hosts support 2025-06-18, 2025-03-26 and legacy 2024-11-05. Unsupported versions negotiate to 2025-06-18. Omitting the version retains legacy behavior. Successful responses include JSON text. Versions 2025-11-25 and 2025-06-18 add `structuredContent` for objects. Modern parameter errors use `-32602` with engine classes in `error.data.class`. Execution failures return `isError=true` with a JSON `class` field in the content. Legacy engine failures retain `-32603`. Requests above 8 MiB and encoded replies above 64 MiB return `-32600` and `-32603` respectively.

### Reproducible SPK queries

Start the local process with `stkcraft-cli mcp --read-only --kernels kernels/naif --kernel-focus earth` to use a host-selected NAIF directory. Both options are required together. The server verifies the selected files before accepting requests. Missing or inconsistent inputs stop startup. MCP cannot choose a directory or load a file.

1. Call `kernel.list` with `{"summary":true}`. Inspect the low-to-high source order, origin, kind, byte count and SHA-256. Check against the expected catalog before accepting `loadedKernelSetSha256`.
2. Call `kernel.state` with NAIF `target`, `center`, TDB seconds past J2000 in `et` and the accepted digest in `expectedKernelSetSha256`. For Earth relative to the solar system barycenter use 399 and 0. Positions use km and velocities use km per TDB second.
3. A changed set returns `stale_analysis`. Review the new manifest before repeating a calculation. Neither tool exposes source paths over MCP, even without these optional fields. A matched set does not establish segment coverage, coordinate convention or accuracy.

### TLE propagation settings

Read `modules.geometry.tlePropagation` in `knowledge.status`. Check model names in `models`. Only HPOP uses `hpop.defaults`. The inclusive range `hpop.projectStepSeconds` is in seconds.

In a read-only session inspect `objects[]` in `object.list` or `propagators[]` in `scenario.info`. Omitted HPOP options yield effective defaults. Other models have a null `hpop` field. Check the integrator, configured step, gravity degree and force switches before comparing states. Ordinary `drag` uses a local approximation. External atmosphere samples require separate authorization.

Check `stateContext.sources[].dragDensityModel`. The legacy profile is `unverified`. Match `knowledge.status.modules.environment.drag.gfz` to `modelPins.gfz`. An authorized Rust host can prepare historical drivers with `Stage::gfz_forcing`. Read-only MCP cannot load drivers, select a service or approve disclosure.

### SGP4 initialization evidence

Check `modules.geometry.sgp4` in `knowledge.status`. Query a satellite in a read-only project through `object.state`. The command counts `minutes` from the scenario epoch. The Rust propagator counts minutes from the TLE epoch. Align epochs and request `frame: "teme"` for comparison with reference vectors.

For a `stateContext.sources[]` entry with `model=sgp4`, check `gravity=WGS72` and `scope=initl` under `sgp4Initialization`. Call `knowledge.search` with `{"query":"orbit.sgp4.initl"}`. Compare its `formula.evidence.scopedProof.inputsSha256` with the source's `sgp4Initialization.formula.inputsSha256`. This digest identifies proof inputs. The orbital data has a separate source digest. The complete algorithm remains `unproved`. The raw period in `object.list` cannot determine the propagation branch. `sgp4Xp=false` means SGP4-XP is unsupported. A 4 in column 63 of TLE line 1 makes an ordinary SGP4 query fail without coordinates.

### Commit and version review

Match the four fields of `knowledge.status.assembly` to their namesakes in `cargo xtask assembly`. A product version can span several plan revisions. Check `planChangelog` using the [assembly standard](module-assembly.md). On mismatch, stop using that manifest as evidence.

Compare `knowledge.status.modules` with `providerPins` from `cargo xtask assembly`. Verify revision, version, package digest and the commit identified by the `changelog` link. For safety, `referenceVersion` identifies a source reference only. It cannot confirm a deployment. Only the private identity binding is public.

The five public entries in `knowledge.status.modules` expose `changelog` and `changelogSha256` over the original bytes at the pinned commit. Only a successful local `cargo xtask assembly --verify <directory>` export contains `providerReview`. MCP accepts no review directory and reports no verification outcome.

### HPOP lunisolar gravity and solar pressure

When `srp` or `thirdBody` is enabled, compare `modules.geometry.tlePropagation.hpop.lunisolar` from `knowledge.status`, the exported `modelPins.lunisolar` and `stateContext.sources[].lunisolar` from `object.state`. Check `id`, `spkSha256`, `lskSha256`, `gmSha256` and the two state flags. The host loads DE440s and the active naif0012.tls. The GM digest identifies the source of the compiled values. Read-only MCP cannot accept kernel paths. Report unavailable inputs. Catalog entries describe capabilities only. The whole algorithm remains `unproved`.

### Degree 4 and 8 Earth gravity

Compare `knowledge.status.modules.geometry.tlePropagation.hpop.egm96` with `modelPins.egm96` from `cargo xtask assembly`. Check the model ID, degree, order and coefficient digest against `stateContext.sources[].harmonicGravity`. Central attraction is included. Even for TEME output, check `eopSource`, `eopSha256` and daily support from the TLE epoch. Zero EOP is approximate. Recompute earlier trajectories. The projection identity cannot certify the complete algorithm.

### Zonal gravity evidence

Compare `knowledge.status.modules.geometry.zonalGravity` with `stateContext.sources[].zonalGravity` in `object.state`. Look up `formula.id` with `knowledge.search` and verify `formula.inputsSha256`. The scopes are `secularJ2` for secular J2 terms, `j2PartOfTruncatedJ4` for only the J2 component of truncated J4 and `centralAndJ2` for central gravity and J2 in the HPOP degree 2 configuration. Other degrees omit this field. Every scope reports `algorithmStatus` as `unproved`.

### Elliptic diagnostics and previews

Inspect `knowledge.status.modules.geometry.elliptic`. For a TLE, `orbit.semiMajorAxisKm` and `orbit.periodMinutes` in `object.list` derive from mean motion. Check the source if the summary is missing. Use the state query's `stateContext` for the mission propagator and actual evidence. The Rust shortcut `position_eci` returns a TEME two-body approximation. The planetary fit uses a TT approximation and substitutes the Earth-Moon barycenter for Earth. Verify SPK centers, frames and coverage separately for precision work.

### Text PCK constants

For P2en, match `modules.geometry.textPck.provider`, `profile`, `evidence` and `review` to GeoCalc, `TextPck::parse_standalone`, `TextPck::constant_records` and REVIEW-042. The independent local probe can compare token hashes on valid fields. It never runs Lean. A false `geoCalcBitwiseEquivalent` refers to the native pool. No additional file or project operations are exposed.

To compare Earth, Mars and the Moon, request `kernel.list` with `summary=true`. Pass its `loadedKernelSetSha256` as `expectedKernelSetSha256` to `kernel.constants` with `body=399`, `compareWith=[499,301]` and optionally `requireComplete=true`. The primary reply stays compatible. `comparison.rows` includes the primary first, followed by the requested IDs. Each row keeps separate source hashes, units and a `missing` list. A bad winning field, repeated ID or stale digest invalidates the whole batch. In strict mode a missing field does too. The 32-body limit bounds request work. `allFieldsPresent` asserts availability only. Keep body and system GM distinct as in the [STK central body settings](https://help.agi.com/stkdevkit/Content/stk/referenceFramesSettings.htm). No gravity model or time convention is selected.

Each present field contributes ordered records to `components`. The three axes use X, Y, Z in that order, preserving distinct equatorial axes as in [STK ellipsoid properties](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgStkCentralBodyEllipsoid.html). Match the row body ID plus field, zero-based component, unit, file and token digests and `binary64` to a separately verified `lean --pck` report. The command reports `leanChecked=false`. It never transmits the original numeric text or runs proof code.

Inspect `modules.geometry.textPck` in `knowledge.status`. Its `proof` covers priority only. Follow `valueProof` to `modules.formal.pckConstants` and check `sourceSha256` against the offline assembly record. The seven statements have [explicit assumptions](formal-methods.md). File authority, decimal conversion and trajectory accuracy remain outside their scope.

Follow `gridProof` to `modules.formal.binary64`. Match the assembly source digest and the imported bundle digest before relying on the eight declarations. The domain runs from positive zero through the largest finite word. A successful check binds one rational to one word. Overflow, decimal extraction and Rust correspondence remain outside this scope.

Read `modules.formal.decimal64` for local token checks and limits. Match the assembly's `decimal64Sha256`. Only the local operator runs `cargo xtask lean --pck`. Never transmit paths or kernels through MCP. A correct word for zero still fails physical field selection.

Use `kernel.list` with `{"summary":true}`. Send its `loadedKernelSetSha256` as `expectedKernelSetSha256` to `kernel.constants` with an integer NAIF `body`. Never send a file path. The [local host](cli.md) selects the inputs before starting. This tool is outside the project query allowlist.

Read `gm` and `radii` separately. Each non-null result carries its own `source.sha256`, value and unit. A missing variable returns null. A malformed winner stops the entire request. On `stale_analysis`, review the ordered set again. See [selection and limits](module-assembly.md).

### Binary PCK orientation

Start the host with `stkcraft-cli mcp --read-only --binary-pck <file> --binary-pck-sha256 <digest>`. The two options are a pair. Use an independent SHA-256. Installation fails before the first request if the file does not match. MCP cannot select a file.

After checking `kernel.list` with `summary=true`, call `kernel.orientation` with the ordered digest as `expectedKernelSetSha256`. Include the PCK frame class ID in `body`, the base frame ID in `frame` and TDB seconds past J2000 in `et`. Omit `instrument`, which selects a legacy CK fixture. A changed set returns `stale_analysis`. Keep `kernelSha256` with the result. A class ID is distinct from the body's center ID. See [P2cz](module-assembly.md) for the direction, units and type-2 scope.

### Concurrent access to at least N distinct counterparts

Use `timeline.list` to check filters and endpoint IDs. Every track must share the same `fromId` or the same `toId`. Supply the saved view `name`, that common `anchorId` and an integer `minimumObjects` to read-only `timeline.compute`. The minimum ranges from one to the number of distinct opposite IDs. Partial queries, mixed directions, self-links and out-of-range thresholds fail. Existing name-only queries are unchanged.

- `intervalReport.algorithm` is `interval-set-tai-v2`. Parse `spanNs`, `sources[].totalNs`, each series' `totalNs` and each window's `startOffsetNs`, `endOffsetNs` and `durationNs` as decimal integer strings. Signed offsets are relative to `epochTai`. Match a source by directed endpoint IDs and solve digest, independently of display order. Verify `timing.formula` against `knowledge.search` for `access.interval.accumulate`.
- Each minute offset is quantized separately. Identical boundaries are grouped. Touching intervals merge in the union and contribute no instantaneous overlap. Distinct offsets rounding to a single tick fail the comparison. An exact duration tie selects the first interval. Verify `any.totalNs + gaps.totalNs = spanNs`. The total of all tracks counts overlaps repeatedly. Seconds are for display.
- The coincidence lane uses `distinct-counterparts-tai-v2`. Recompute both hashes after upgrading. The CSV columns retain their original positions and append the two signed offsets, duration, series total, analysis span and formula input digest. The three-series CSV also appends its algorithm. Keep integer columns as text on import to spreadsheets.
- `intervalReport.coincidence` includes `anchorRole`, sorted unique `memberIds`, the threshold, positive-duration windows, total seconds and the longest window number. Boundaries are TAI minutes from the scenario epoch. Hidden tracks participate. A member qualifies if any of its filtered tracks qualifies. Sensors and parents are separate objects.
- This covers one directed hop of the [STK constellation constraint](https://help.agi.com/stk/Content/chains/constellation-02.htm). It combines completed solutions. Physical station availability and completeness for short events remain unverified. Keep `accuracy=unverified`.
- `sourceSetSha256` identifies the input solves. `coincidence.contextSha256` also binds direction, members, anchor, threshold and algorithm version. Use each track’s own `stateContext.access.contextSha256` for its report preview.
- Choose Combine tracks. A unique common endpoint and at least two distinct members enable the Concurrent lane. Select it to change the minimum with −1 and +1. Hover the endpoint for members. Copy CSV exports this lane alone. An empty result retains the query with empty event fields. Other combined lanes export the original three series. Threshold changes last for the session.
- Rust clients can call `stkcraft_engine::intervals::compare_members` or `stkcraft_report::intervals::combine_at_least`. Report callers must supply completed solves with a common epoch, span and direction.

### Background analysis tasks

On native task admission, an engine rejection includes `error.data.class` alongside the existing JSON-RPC code. A protocol error or a registry limit may omit that field. Only a successful submission supplies a task ID. Compare the class with the equivalent inline engine error, never a localized message.

A synchronous analysis during an outstanding job returns the engine class `analysis_busy` under the negotiated error convention. This includes a completed worker awaiting publication. Keep using the original task handle. Lightweight calls such as `scenario.info` remain available. Use `tools/list` for allowed operations. The local CLI catalog can include privileged commands.

While a task is awaiting publication, another task submission returns `-32001` even if the worker has finished. Only `tasks/get` or `tasks/result` for the original ID can publish that result. Until then `tasks/cancel` can still cancel the job. A rejected submission cannot commit an earlier result or remove a retained one before expiry. If a saved view changes, pending `timeline.compute` results can be stale even when the scene revision is unchanged. Keep the original query, view and source digests with the task. Never apply an earlier published result to a changed view.

Native stdio and Rust `serve` support [experimental tasks in MCP 2025-11-25](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/tasks). Request this version explicitly at initialization. Check `capabilities.tasks.requests.tools.call` and look for `execution.taskSupport` set to `optional` in `tools/list`. Both access modes support tasks for `propagate.track`, `access.compute`, `timeline.compute` and `report.preview` only. Omit `task` for a synchronous call. Earlier versions and WASM do not advertise tasks.

Send this line in a session with the ISS project already loaded. Sampling uses TAI seconds. Retention uses milliseconds.

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"propagate.track","arguments":{"name":"ISS","frame":"ecef","sampleSeconds":37},"task":{"ttl":60000}}}
```

1. Keep `result.task.taskId`. Use a fresh JSON-RPC request ID for each subsequent request, passing the opaque string as `params.taskId`. The task starts in `working`. Poll `tasks/get` according to `pollInterval`. The state count measures calls started. It cannot predict completion percentage. The session can answer `ping` and scenario queries during computation.
2. `tasks/result` waits for a terminal response. One stdio stream serves requests in sequence. To keep cancellation available, poll first. Check `io.modelcontextprotocol/related-task` in the result’s `_meta` or in `error.data._meta` for protocol errors. Check both JSON-RPC errors and `isError`. Retrieval is repeatable until expiry.
3. Use `tasks/cancel` before publication to transition to `cancelled`. The worker stops at checkpoints. A queued but unpublished result can still be cancelled. A stale scene or source at publication produces `failed` with `stale_analysis`. Terminal states `completed`, `failed` and `cancelled` are immutable. Published results reflect earlier inputs. Recompute after edits.
4. One background worker per engine, no queue. Retain up to 32 tasks and 128 MiB of encoded results, reserving 64 MiB before accepting another task. Busy and capacity errors return `-32001`. The default lifetime is 60000 ms. Nonnegative integer requests are clamped to 1000–300000 ms. Check the actual `ttl` in the reply. A monotonic clock measures elapsed time from creation. The worker checks expiry before state calls. The next request prunes expired records. Expired and invalid IDs or cancellation of a terminal task return `-32602`.
5. Only the current connection owns its tasks. Disconnecting or reinitializing discards them and signals any active worker to stop. Stdio has no independent user authentication, so `tasks/list` is unavailable. Keep random task IDs private and use a separate session per caller.

### Setting the analysis period

Read `scenario.info` first. With approval in a writable session, use `scenario.set` for an in-memory edit. This example selects the P2x ISS interval. Use it only when this reference epoch and period are intended.

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"scenario.set","arguments":{"epoch":"2026-12-18T12:00:00Z","startUtc":"2026-12-18T15:53:00Z","stopUtc":"2026-12-18T16:11:00Z"}}}
```

The period runs from minute 233 to minute 251 from epoch and the cursor moves to minute 233. Alternatives are `startTai` and `stopTai`, or `startMinutes` and `stopMinutes`. See [control protocol](control-protocol.md) for time semantics. Verify the exact TAI bounds, recompute affected views and preview reports again. In read-only mode use per-query bounds where available.

### Layering by signed range rate

Range rate projects relative velocity onto the line of sight at a common TAI instant in Earth-fixed axes. Positive denotes recession and negative denotes approach in km/s. For approaching objects use `"constraints":[{"type":"rangeRate","maxKmS":0},"los"]` in access and reports. Line of sight is a separate condition. Supply at least one of `minKmS` and `maxKmS`. Bounds are finite, ordered and inclusive. Use `minRangeRateKmS` and `maxRangeRateKmS` in track `filters`. Keep explicit zero and omit unused bounds.

Edit only with approval in a writable session. Read existing definitions with `timeline.list` and object IDs with `object.list`. Use `timeline.set` to create or fully replace a named view. Retain desired rows and display settings. Use `timeline.remove` only on explicit request. Edits stay in memory. `access.settings` updates scenario-wide sampling and refinement tolerance in TAI seconds. Recompute with `timeline.compute` and preview reports with each track's `stateContext.access.constraints` and `contextSha256`. Read-only sessions can recompute saved views.

## Cross-platform setup

Run `cargo build --locked --release -p stkcraft-cli` at the repository root. Set the client's `command` to the absolute executable path under `target/release`. Use `stkcraft-cli.exe` on Windows and `stkcraft-cli` on other native systems. Pass each argument separately, keeping a path containing spaces in one argument. For hosts supporting `mcpServers`, adapt the paths below or place the executable on PATH.

```json
{
  "mcpServers": {
    "stkcraft": {
      "command": "stkcraft-cli",
      "args": ["mcp", "--read-only", "--project", "mission.stkcraft"]
    }
  }
}
```

For a project pinned to a daily table, append `"--eop-file", "finals2000A.all"` to `args` using the actual snapshot path. Startup reuses the engine's digest check and the saved prediction policy. An unpinned project rejects this option. A mismatch exits before serving requests. Without the file, saved views remain inspectable and calculations requiring the table fail. Clients cannot call `eop.load`, replace the table or enable predictions. Query `eop.at` for polar motion and UT1 flags and `object.state` for an object at a specific time and frame. Flags at one instant cannot establish quality for the entire interval.

### Inspect object capabilities

Call `knowledge.skill` with `{"id":"Facility","includeSchemas":true}`. Check status first. Only available types expose operations. Each command includes its own `inputSchema` from the engine. Use required parameters for that method and inspect constraints for conditional fields. A card describes a collection of operations. Intersect the methods with `tools/list` and observe the session's permissions. A catalog entry is never permission to execute a command.

Satellite, Facility, Target, Sensor, Constellation and Chain are editable instances. Scenario is the container and Access is a computation. AreaTarget is planned. Coverage, Planet and Star are placeholders. Existing central bodies and rendered stars are not editable instances. Sensor state follows the mount. The subpoint query accepts sites and Earth satellites. A site's height is measured from the owner ellipsoid in km. Access offsets use TAI minutes and the search step and tolerance use seconds. Read `object.info` through the engine for actual values, subject to transport availability.

### Inspecting Earth-fixed attitude

The optional `rotation` parameter on `eop.at` accepts `mission` or `compare`. Omit it for the original response. Supply either elapsed TAI `minutes` or an `epoch`. Start with `{"minutes":0,"rotation":"mission"}` and check `earthFixed.comparisonAvailable`. Check the Earth orientation source and prediction flags before interpreting the result.

- `earthFixed.mission` carries the saved model. Read `model` on both results. Existing projects default to P03 precession, four-term nutation and apparent sidereal time. The row-major `icrfToFixed` matrix acts on a geocentric ICRF column vector. `poleRaRad` and `poleDecRad` locate terrestrial Z including polar motion. `rotationFromNodeRad` runs about positive terrestrial Z from inertial Z cross terrestrial Z to terrestrial X. At a common pole, right ascension and the node angle are null.
- `compare` adds `earthFixed.comparison` and the principal relative angle `earthFixed.separationRad`. The CIO result uses the truncated IAU 2006/2000A_R06 series from IERS 2010 chapter 5 within one Julian century of J2000.0 TT, subject to UTC availability. `cipX` and `cipY` are dimensionless direction cosines. CIO, TIO and Earth rotation angles are radians. Both paths use the same UT1 and polar motion. No observed dX, dY, subdaily tidal or realization corrections are applied. This measures model differences only. On a CIO project the comparison is the P03 path. The query never switches the mission model.
- [STK Earth Fixed Frame](https://help.agi.com/stk/12.9.0/Subsystems/dataProviders/Content/html/dataProviders/Earth_Fixed_Frame.htm) separately reports the difference between J2000 and ICRF axes. Here `separationRad` compares two Earth rotation models using the same input axes. Report those quantities separately.
- The host may pass `--iers-cio-dir <directory>` at startup to `stkcraft`, `stkcraft-cli mcp` or `stkcraft-server`. Rust hosts can use `Engine::bind_cio_directory` or supply ordered bytes to `Engine::bind_cio_tables`, also available on WASM. No file arguments in tools or automatic downloads. The series are mandatory for CIO projects using `--eop-file` and for all comparison requests. A bad directory fails startup. A failed rebind preserves the previous verified series.
- The [IERS numerical files](https://github.com/CS-SI/Orekit/tree/13.1/src/main/resources/assets/org/orekit/IERS-conventions/2010) are checked by exact bytes and capped at 192 KiB each. Preserve line endings and whitespace. Tables are external.

| 文件 / File | SHA-256 |
| --- | --- |
| `tab5.2a.txt` | `19549252df9eb77c8237dbf5b749de82b7fd7713a8b60b35371538cd36b6aa1d` |
| `tab5.2b.txt` | `1f17a3a6ad0b468705b3323bfe72d0320ce996798ec7cba0cdde4405d88f14d9` |
| `tab5.2d.txt` | `fe94c83e1ef6f92b15b3f007779ae70c0984c06ee45d5511b4c821ee9a0ecded` |

Read `stateContext.dailyEop` on object states, computed access results, report previews and individual timeline tracks. With a daily policy, `loaded` describes file binding and `used` describes the calculation. Earth-fixed site pairs and celestial-only rotations can return `used=false` with prediction flags omitted. Crossing between celestial and Earth-fixed axes requires the table. Tracking a satellite can introduce that dependency through a sensor. For `used=true`, inspect both polar motion and UT1 prediction flags across `supportStartTai` through `supportStopTai`. Each time uses `seconds` and `nanoseconds` elapsed since 2000-01-01T00:00:00 UTC on the TAI scale. Central differences extend both ends of the analysis interval by 0.5 seconds. Recompute results with a daily policy after upgrading and use the new `expectedContextSha256` for previews.

The [stdio transport](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports) exchanges UTF-8 JSON lines separately from logs. Lines over 8 MiB are discarded through the next newline. Beyond 16 MiB the session stops to bound work. Browser WASM needs a host-supplied channel to reach a native process.

### Check a scene image

Call `eop.at` at the same `minutes` as [project rendering](cli.md). Match the keys in the PNG `STKCraft.EOP` text chunk or control-channel `ui.screenshot` result under `orientation` against the MCP response. The query retains `eop` and `epochUtc`. Read-only MCP has no image-writing tool.

- Check seconds and nanoseconds in `epochTai`, then `eopSource`, `xpArcsec`, `ypArcsec`, `ut1MinusUtcS` and `accuracy`.
- For a daily table, `dailyEop` identifies the product, bulletin, model, SHA-256 and prediction policy. `quality` gives the bracketing UTC MJD knots and flags for polar motion and UT1. Both fields are null for constant or zero-default inputs.
- This record describes Earth orientation at the displayed instant only. Editors can remove or change metadata. A missing record prevents comparison. Verify object states and trajectories separately.

### Center-mounted sensors

`sensor.pointing` is read-only. Pass a sensor `name` and optional TAI `minutes` since the scenario epoch. The default is the playhead. It returns `epochTai`, `axesModel` and dimensionless ECEF unit vectors `boresight`, `width` and `height`, with height × width = boresight. On-axis membership is independent of roll. For vertical tracking without azimuth, `rollDefined=false` and both transverse vectors are null. Indeterminate off-axis rectangular tests fail. Coincident targets have no direction and the query fails. This endpoint requires Earth hosts.

Fixed and tracking modes use `local-az-el-v1`. For a center-mounted sensor on an Earth satellite, use either `boresight` below with `object.create.sensor` or `sensor.set`. Omit target and angles. Both use `axesModel` = `geocentric-nadir-velocity-v1`.

| Mode | Frame for the position derivative | Height +X |
|---|---|---|
| `nadirEci` | `icrf` | Inertial velocity projected onto the plane normal to the geocentric radius |
| `nadirEcf` | `ecef` | Earth-fixed velocity projected onto the same plane, accounting for Earth rotation |

+Z points to the center of Earth. Width +Y is +Z × +X. Normalize all axes. Zero radius, zero speed and radial motion leave this frame undefined. Output vectors always use ECEF components. Check `velocityFrame` and `velocityTimeScale` (TAI) under `stateContext.pointing.boresight`. Both modes describe model assumptions. Actual attitude is unverified. Fixed −90° follows the local ellipsoid normal downward. Recompute windows after a change.

`stateContext.pointing` records aperture and pointing inputs. `sources[0]` identifies the sensor and its mount. For tracking, `sources[1]` identifies the target, including actual OEM sample evidence where applicable. Azimuth is north through east. Fixed nadir retains the given azimuth for the width axis. Use `access.compute` for obstruction and site constraints. Recompute earlier access digests for sensors or explicit rectangles.

A center-mounted sensor on an OEM spacecraft has its own `objectId`. The mount supplies `positionSourceId`, position, velocity, owner and interpolation evidence. `object.state` and orbit reports query location independently of pointing. Continuous operations check the mount's usable segments. Access also checks the tracked object. A grid of valid nodes cannot bridge an unsupported interval.

In an authorized writable session, create with `object.create.sensor` and change the FOV or pointing with `sensor.set`. Use a `parent` from `object.list`. For tracking, specify `boresight` as `tracking` and provide the actual `target`. Keep the pointing and FOV definitions together with your analysis. Recompute access after retargeting. The project file remains unchanged.

### WGS84 position and velocity heading

In a read-only session, call `object.subpoint` with `{"name":"ISS","minutes":720,"kinematics":true}` for one instant. Use `report.preview` with `{"kind":"lla","target":"ISS","format":"csv","sampleSeconds":240}` for the analysis period. A sensor needs `kinematics:true` to query its host position. Check `stateContext.lla` and prediction flags before interpreting results. The angles describe Earth-fixed velocity and the normal foot uses the WGS84 ellipsoid. The [units, source restrictions and export checks](runtime-and-data-services.md) apply to both API and UI.

Read `epochTai`, `longitudeDefined` and `stateContext.geodetic` first. For each ID in `formulas`, call `knowledge.search` and check `formulaId` and `inputsSha256` in `formula.evidence.scopedProof`. Object skills list possible dependencies. Cite the projection returned by this call. Treat missing or mismatched evidence as unverified. `unproved` means the complete algorithm still lacks proof.

### Cartesian tracks

Read-only `propagate.track` selects position and velocity samples when given `sampleSeconds`. It accepts Earth sites and targets, Earth-centered OEMs, TLEs and their center-mounted sensors. Omit the bounds for the analysis period. To inspect one timeline window, pass `windows[i].startMinutes` and `endMinutes` as `fromMinutes` and `toMinutes`. Both are signed TAI minutes from the scenario epoch. The cursor stays in place.

```json
{"name":"ISS","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37}
```

- The origin is geocentric. Axes default to `icrf`. Other choices are `j2000`, `gcrf`, `ecef`, `itrf`, `fixed`, `tod`, `mod` and `teme`. Each point carries `minutes`, exact `epochTai`, `positionKm` and `velocityKmS`. Velocity differentiates position in those axes with respect to TAI seconds. Display units have no effect on either vector.
- The grid matches the `orbit` grid of `report.preview`. Use 1 ns to 86400 s steps, a positive span up to 7 days and at most 10000 points including both ends. STKCraft includes a short final step. The example yields 31 points with a 7 s last step. Deduplicate shared `epochTai` values when joining requests. Inexact default bounds, non-increasing instants or missing data fail the whole request.
- Check `stateContext.track`, `sources` and `dailyEop`. Each OEM point carries `oemSample` with zero-based segment and window start, size and model provenance. One node indicates a direct sample. Without a declared or explicitly selected interpolation model, continuous sampling fails even if every grid point lands on a node.
- Legacy calls take only `name` and optional `minutes` and `step`, both in TAI minutes. They give ICRF positions from the scenario epoch in display units and omit a partial last step. See `stateContext.track.lastSampleMinutes` and `positionUnit`. Mixing modes fails.

### Evidence for access calculations

- Read `stateContext.access.geometry` from `access.compute` or each track of `timeline.compute`. Its `formulas` list covers actual geodetic inversion, local angles, rates, visibility and sensor geometry. Resolve IDs with `knowledge.search` and match `inputsSha256`. Recompute both fixed and adaptive digests because this evidence now enters the solve hash. Use the separate `contextSha256` of each track.
- `stationRateTests` counts adaptive probes at stationary endpoints. These compute range rate internally. `rangeRateFilterTests` counts evaluations for explicit rate filters. Multiple limits share one evaluation at the same probe. Coincident points increment `coincidentProbes` and skip direction and visibility tests. Check the actual sensor pointing mode.
- `stateContext.aer.geometry` covers report samples separately. Angles, rates and summaries use the same local geometry. Empty windows have no report formula calls. Externally supplied windows have no solve evidence. Export comments distinguish `phase=access` and `phase=aer`.
- `search.completeness` remains `unverified`. Tolerance applies to detected brackets only. A clipped edge does not establish a crossing. An isolated touch cannot establish positive duration. Formula evidence does not bound missed events between probes.

### Short ground passes

Read `stateContext.access.timing` for `access-bracket-tai-v1`. The access digest now includes the events and their proof references. Recompute old fixed and adaptive results before passing `expectedContextSha256`. Each event has the following fields.

- `start.tai` and `stop.tai` carry the sampled endpoints and the estimate as TAI epochs. Parse `widthNs` and `radiusNs` as decimal integers. `widthSeconds` retains the floating minute difference in seconds. `radiusNs` uses the farther endpoint after rounding. It is null for a clip, rendered as `clip` in report comments.
- `duration` carries `estimateNs`, `minNs` and `maxNs` as decimal strings. Hold domain clips fixed. The bounds assume the corresponding transitions lie in their brackets. They cannot bound missed windows or physical errors.
- Verify `timing.formulas` against `knowledge.search`. A detected crossing uses `access.event.bracket`. A computed window uses `access.window.duration`. An empty solve uses neither. Computed access and AER exports carry timing and per-window comments. Disregard lines beginning with `#` when reading numeric columns.

Adaptive `access-v2` keeps `elevationSubdivisions` as the subset of `subdivisions` triggered solely by a reversal of elevation rate at a fixed ground endpoint. Recompute adaptive v1 results before using `expectedContextSha256`. The fixed grid keeps `access-v1`.

Geometry and rate samples keep both edges. If there is no interior grid point, the solver inserts the TAI midpoint or fails when it cannot distinguish all three instants. Check `stateContext.aer.minimumSamplesPerWindow` (3). The midpoint need not be a peak.

### Ground observer AER rates

Take `from`, `to` and `stateContext.access.contextSha256` from the selected `timeline.compute` track. Keep its constraints, search settings and analysis span. Pass `kind: "aer"`, `series: "rates"` and `expectedContextSha256` to `report.preview`. Read-only previews reject paths. The default cadence is 60 TAI seconds. Sampling restarts at each window start and includes its exact end. The `minutes` field uses elapsed TAI minutes from the scenario epoch.

| Field in samples | Unit | Positive direction |
|---|---|---|
| `azimuthRateDegS` | °/s | Clockwise from north |
| `elevationRateDegS` | °/s | Increasing elevation |
| `rangeRateKmS` | km/s | Receding |

The observer must be a fixed Earth facility, a ground target or a facility-mounted sensor. At zenith or nadir both angular rates are `null` and the CSV and TXT cells are blank. Zero distance fails. Omit `series` or use `"geometry"` to read the original angles and distance. Both series carry the same access digest. No signal propagation or Doppler measurement is modeled.

### AER pass summaries

Use the same endpoints, access constraints, span and digest as above. Set `series` to `"summary"` in `report.preview`. The `summaries` array contains one record per window and is empty for zero windows. Missing data, stale context, invalid inputs and work limits fail the entire request. Writable sessions can use `report.generate` for CSV or TXT. This series is unavailable in `report.chart`.

| Fields | Meaning |
|---|---|
| `window`, `startMinutes`, `stopMinutes` | One-based window and access boundaries. All Minutes fields use elapsed TAI minutes from the scenario epoch |
| `minElevationDeg`, `maxElevationDeg`, `meanElevationDeg` | Minimum, maximum and time-weighted mean elevation in degrees |
| `minRangeKm`, `maxRangeKm`, `meanRangeKm` | Minimum, maximum and time-weighted mean slant range in km |
| `minElevationMinutes`, `maxElevationMinutes`, `minRangeMinutes`, `maxRangeMinutes` | Four distinct event fields. Do not assume simultaneous extrema |

`sampleSeconds` caps the initial integration step for this series. Inspect `maxPanelSeconds`, `refinementSeconds` and `evaluations` in `stateContext.aer`. Refinement width applies only to detected rate reversals. A finite scan can miss extrema. See [limitations](mission-analysis-design.md#per-pass-elevation-and-slant-range).

### Rust library

Use the same snapshot for typed samples once the engine has a scenario and the required sources. Pass `None` to use the analysis period.

```rust
use stkcraft_engine::{CartesianTrack, Engine, EngineError, Frame};

fn interval(engine: &Engine, name: &str, bounds: Option<(f64, f64)>) -> Result<CartesianTrack, EngineError> {
    engine.mission_snapshot().cartesian_track(name, Frame::Ecef, bounds, 37.0)
}
```

Depend on `stkcraft-engine` and `stkcraft-mcp` by Cargo path or Git. For direct computation call `Engine::execute`. To speak MCP, give [serve](../../crates/mcp/src/lib.rs) that same preloaded engine, access mode and streams. It blocks until EOF and returns the number of replies sent. The caller owns stream lifetimes, timeouts and write authority. Failed reply writes do not undo an executed command.

```rust
use stkcraft_mcp::{Access, serve};
use stkcraft_engine::Engine;

fn session(engine: &mut Engine) -> std::io::Result<usize> {
    serve(engine, Access::ReadOnly, std::io::stdin().lock(), std::io::stdout().lock())
}
```

### Skills and resources

[Codex](https://learn.chatgpt.com/docs/build-skills) can discover the [repository workflow](../../.agents/skills/stkcraft/SKILL.md). Try `$stkcraft Recompute my saved timeline by station and identify predicted inputs.` For use across repositories, copy the entire `stkcraft` skill folder to the user-level `.agents/skills/` directory. Configure the MCP server separately.

Use `resources/list` and `resources/read` via [MCP resources](https://modelcontextprotocol.io/specification/2025-06-18/server/resources). The 15 read-only resources include `stkcraft://knowledge/system`, the workflow `stkcraft://skills/stkcraft`, the index `stkcraft://skills/index` and 12 generated object cards such as `stkcraft://skills/skill.satellite`. Only exact listed URIs are accepted. Object cards describe engine capabilities. Use `tools/list` for the session's callable tools. See the [replay record](superpowers/plans/2026-12-21-mission-foundations.md). The remainder describes design targets, including unavailable bridge mode, prefixed tools and remote interfaces.

## Design baseline

`stkcraft-cli mcp` exposes STKCraft's command registry as an MCP (Model Context Protocol) server so an agent can
create scenarios, propagate orbits, compute access, produce reports and take screenshots for verification within one
session. This is a V0.1.0 design baseline, not implemented code; behaviour, schema and limits are `target`. The control
channel is in [control-protocol.md](control-protocol.md), the command line in [cli.md](cli.md), and the command model in
[architecture.md](architecture.md#commands-and-automation).

The MCP server is a "projection", not a second implementation: every tool ultimately becomes one command or one
control-channel method, with the same schema for parameters and results. MCP therefore differs from the CLI and the
control channel only in transport and lifetime.

## Design conventions

MCP is a "narrow interface for agents", not a second API surface. A few conventions follow:

- **Tools wrap commands; they add no semantics.** Every tool input maps to a registered command or a control-channel method; tool defaults equal command defaults. Tool names carry the `stkcraft_` prefix to avoid collisions with other servers on the same client, each tool does one thing, and no giant `do` tool covers everything.
- **The result is one text content.** `tools/call` always returns `content: [{type: "text", text: "<JSON>"}]`, the JSON serialization of the result. This keeps structured fields while staying compatible with text-only clients; on error `isError: true` and the text begins with the control-channel error code (e.g. `invalid_params: ...`) for easy log searching.
- **Parameters use explicit fields.** Time parameters accept ISO 8601 or UTCG strings, or `{"tai": seconds}`; angle fields end in `Deg`, distances are in km (except fields ending in `Meters`); enum values have fixed case. Unit guessing is not accepted, and ambiguity is always `-32602`.
- **Bounded sizes.** Lists and samples are paged or truncated by default, with `truncated` and the total in the result; agents should `list`/`get` first and then decide whether to pull everything, rather than requesting a whole ephemeris at once.
- **Writes are attributable.** Every write tool's result carries a `path` or `id` and the `dirty` state so the agent can decide whether saving is needed.
- **Version is explicit.** `initialize`'s `serverInfo` and `resources/read stkcraft://commands` expose `apiVersion`, `schemaVersion` and the command catalogue; clients choose tools from that rather than assuming all versions behave identically.

These conventions match the CLI's `--json` fields and the control channel's `result` fields, so the same agent logic
can switch between the three transports.

## Transport

| Item | V0.1.0 specification |
|---|---|
| Transport | stdio: read requests from stdin, write responses to stdout; stderr for logs only |
| Protocol | JSON-RPC 2.0; one JSON object per message, one per line (newline separated), UTF-8 |
| MCP version | Native `2025-11-25`, shared `2025-06-18`, `2025-03-26` and `2024-11-05`. Unknown versions negotiate to `2025-06-18`. |
| Message limits | Request 8 MiB, response 64 MiB; over-limit returns JSON-RPC `-32603` and logs to stderr |
| Lifecycle | `initialize` → `notifications/initialized` → normal requests; `shutdown` → `exit` |
| Capabilities | `tools`, `resources` and optional native `tasks` as negotiated above |
| Concurrency | Requests within one session are serial (the engine is single-writer); separate processes do not affect each other |
| Timeouts | Headless mode has no per-request timeout; bridge mode is bound by the control channel's 60 s per-request timeout |

There are two modes:

| Mode | Startup | Drives | Authentication |
|---|---|---|---|
| headless | `stkcraft-cli mcp --project mission.stkcraft` (empty session without `--project`) | The in-process headless session | None (process boundary) |
| bridge | `stkcraft-cli mcp --bridge 127.0.0.1:9876` | A desktop application started with `--control 9876` | Reads the control-channel token file automatically; `--token-file` may override |

Both modes have identical tools, parameters and results; bridge mode adds "operate the already-open application" —
the UI updates with commands and `stkcraft_screenshot` captures the real window. Startup failures (file not openable,
port unreachable, token unreadable) explain the reason on stderr and exit non-zero rather than starting half
functional.

The server reports `name: "stkcraft"`, `version`, `apiVersion`, `schemaVersion`, and EOP and leap-second table versions in
`initialize`'s `serverInfo` so clients can judge capabilities.

## Tools

20 tools cover sessions, objects, propagation, access, reports, screenshots, generic commands, the user library, the
AI assistant, the knowledge pack, the formula library and object skills. Every tool input is a JSON object; unknown
fields are JSON-RPC `-32602` errors listing acceptable fields (strict parameters, so typos are never ignored). Library
tools are read-only or only modify the index (never user files); AI tools are off by default, require prior consent and
return only answers and suggestions, never executing commands.

| Tool | Purpose | Read-only |
|---|---|---|
| `stkcraft_scenario` | Create/open/save/inspect a scenario | `new`/`open`/`save` write, `info`/`inspect` read |
| `stkcraft_object` | Object tree CRUD | `create`/`set`/`delete` write, `list`/`get` read |
| `stkcraft_propagate` | Compute ephemeris | Read (never changes the scenario) |
| `stkcraft_access` | Compute access intervals | Read; `store: true` writes into the scenario |
| `stkcraft_report` | Generate report tables | Read |
| `stkcraft_screenshot` | Window screenshot or headless render | Read (never changes the scenario, may write files) |
| `stkcraft_execute` | Execute an arbitrary command | Depends on the command's `readOnly` flag |
| `stkcraft_standards_import` | Import user material (PDF/text/XML/KVN/JSON Schema) | Write (index and metadata only, never user files) |
| `stkcraft_standards_list` | List library entry metadata | Read |
| `stkcraft_standards_search` | Local full-text search | Read |
| `stkcraft_standards_get` | Fetch one entry's metadata/text chunks | Read |
| `stkcraft_standards_provenance` | Generate/verify citations (document number + version + hash + page) | Read |
| `stkcraft_ai_status` | AI state, consent, usage and limits | Read |
| `stkcraft_ai_ask` | Ask from the library and scenario summary | Reads the scenario; goes online (`openWorldHint: true`) |
| `stkcraft_knowledge_search` | Search commands/objects/skills/formulas/documents in the system knowledge pack | Read (no side effects, no network) |
| `stkcraft_knowledge_get` | Fetch one knowledge-pack entry | Read (no side effects) |
| `stkcraft_mathlib_lookup` | Look up FormulaSpec and source by formulaId | Read (never executes formulas) |
| `stkcraft_mathlib_cite` | Generate/verify formula citations | Read (no side effects) |
| `stkcraft_skill_list` | List object skills | Read (no side effects) |
| `stkcraft_skill_get` | Fetch object skill details | Read (no side effects) |

### stkcraft_scenario

| Field | Type | Required | Description |
|---|---|---|---|
| `action` | enum `new`/`open`/`save`/`info`/`inspect` | yes | Action |
| `name` | string (≤ 128) | optional for `new` | Scenario name |
| `path` | string | required for `open`/`save` | `.stkcraft` path; `save` defaults to the current path |
| `epoch` / `start` / `stop` | time strings | optional | Time settings |
| `step` | number (seconds) | optional | Step |
| `centralBody` | string | optional | Defaults to Earth |
| `includeView` | boolean | optional | Whether `inspect` includes view state |

Returns: `scenario` (name, central body, time range, step, object count, `dirty`), `objects` (tree, with property
summaries under `inspect`), `warnings`. Write actions return `path` and `savedAtTai` (`save`).

Example:

```json
{"name":"stkcraft_scenario","arguments":{"action":"new","name":"demo","epoch":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","step":60}}
```

### stkcraft_object

| Field | Type | Required | Description |
|---|---|---|---|
| `action` | enum `create`/`list`/`get`/`set`/`delete` | yes | Action |
| `type` | enum `satellite`/`facility`/`target`/`areaTarget`/`planet`/`star`/`sensor` | required for `create` | Object type |
| `name` | string | required for `create` | Unique among siblings |
| `parent` | path | optional | Defaults to Scenario; required when creating a Sensor |
| `path` | path | required for `get`/`set`/`delete` | e.g. `Scenario/Sat1/Sensor1` |
| `props` | object | optional | Properties validated against the object schema (orbit, geodetic coordinates, field of view, etc.) |
| `recursive` / `limit` | boolean / integer | optional | For `list`; `limit` defaults to 1,000 and caps at 10,000 |
| `cascade` | boolean | optional | Whether `delete` cascades to children, default false |

Returns: `object` (`path`, `type`, `id`, `props`) or an `objects` list plus `count`. Example:

```json
{"name":"stkcraft_object","arguments":{"action":"create","type":"satellite","name":"Sat1","props":{"propagator":"SGP4","tle":["1 25544U ...","2 25544 ..."]}}}
```

### stkcraft_propagate

| Field | Type | Required | Description |
|---|---|---|---|
| `object` | path | yes | Target object (satellite) |
| `propagator` | enum `TwoBody`/`J2`/`J4`/`SGP4`/`HPOP` | no | Defaults to the object's own configuration |
| `start` / `stop` | time strings | no | Default to the scenario range |
| `stepSec` | number | no | Sampling step, defaults to the scenario step |
| `frame` | enum `ICRF`/`ITRF` | no | Output frame, default ICRF |
| `forces` | object | no | HPOP force model: `drag`, `srp`, `thirdBody`, `gravityDegree` |
| `includeSamples` | boolean | no | Whether to inline the sample array; by default only first/last state and statistics are returned |

Returns: `ephemeris` (`object`, `frame`, `start`, `stop`, `step`, `sampleCount`, `first`/`last` states, `samples` (optional)),
`metadata` (propagator, force model, integrator, tolerance). The sample cap is 5,000,000 and the inline cap is 100,000
points; beyond that, use `stkcraft_execute` with an export command.

Example (no inlined samples):

```json
{"name":"stkcraft_propagate","arguments":{"object":"Scenario/Sat1","propagator":"HPOP","start":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","stepSec":60,"forces":{"drag":true,"srp":true,"thirdBody":true,"gravityDegree":8},"includeSamples":false}}
```

### stkcraft_access

| Field | Type | Required | Description |
|---|---|---|---|
| `from` / `to` | path | yes | The two endpoints |
| `constraints` | object | yes | `minElevationDeg`, `maxElevationDeg`, `maxRangeKm`, `maxRangeRateKmS`, `minSolarElevationDeg`, `los` (boolean, ellipsoid occlusion) |
| `start` / `stop` | time strings | no | Default to the scenario range |
| `sampling` | object | no | `stepSec` (default 30), `eventToleranceMs` (default 1) |
| `store` | boolean | no | Whether to write the result into the scenario (default false) |

Returns: `access` (`id`, `intervalCount`, `totalDurationSec`, `intervals` array with `start`/`stop`), `metadata` (frame,
constraint set, EOP version, solver). With `store: true` the returned `id` can be referenced by later reports and
resources. Example:

```json
{"name":"stkcraft_access","arguments":{"from":"Scenario/GroundStation","to":"Scenario/Sat1","constraints":{"minElevationDeg":10,"los":true},"start":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","store":true}}
```

### stkcraft_report

| Field | Type | Required | Description |
|---|---|---|---|
| `type` | enum `object`/`orbit`/`access` | yes | Report type |
| `target` | path | required for `object`/`orbit` | Object |
| `accessId` | string | one of two for `access` | References a saved access |
| `from` / `to` / `constraints` | as in `stkcraft_access` | the other path for `access` | Compute access then report |
| `format` | enum `json`/`csv`/`txt` | no | Default `json` |
| `rowLimit` | integer | no | Default 10,000, cap 100,000 |

Returns: `report` (`id`, `columns`, `rows`, `rowCount`, `truncated`); with `format: csv`, `rows` is CSV text.
`stkcraft_report` only builds in memory and writes no file; for files use `stkcraft_execute` with `report.export`.

Example:

```json
{"name":"stkcraft_report","arguments":{"type":"orbit","target":"Scenario/Sat1","format":"csv","rowLimit":5000}}
```

### stkcraft_screenshot

| Field | Type | Required | Description |
|---|---|---|---|
| `mode` | enum `window`/`render` | no | Default `window`; headless supports only `render` |
| `path` | string | no | PNG output path; inline base64 when omitted |
| `width` / `height` | integer | no | Render size, default 1600×900, cap 8192×8192 |
| `time` | time string | no | Render instant, defaults to the current time |
| `camera` | string | no | Camera preset or object path (tracking) |
| `background` | enum `dark`/`white`/`#rrggbb` | no | Background |

Returns: `path`, `width`, `height`, `bytes`, `fallback` (`gpu`/`cpu`); without `path` it returns `pngBase64`. Example:

```json
{"name":"stkcraft_screenshot","arguments":{"mode":"render","path":"C:/tmp/stkcraft-3d.png","width":1920,"height":1080,"time":"2026-11-08T06:00:00Z"}}
```

### stkcraft_execute

| Field | Type | Required | Description |
|---|---|---|---|
| `command` | string | yes | Command id (any id returned by `engine.commands`) |
| `params` | object | no | Command parameters, passed verbatim to command schema validation |
| `wait` | boolean | no | Whether to wait for long commands, default true |

Returns: `command`, `result` (command result). This is the generic entry covering all UI/automation commands, such as
time control, report export and scenario saving; it is equivalent to the control channel's `engine.execute`. Example:

```json
{"name":"stkcraft_execute","arguments":{"command":"time.set","params":{"utc":"2026-11-08T06:00:00Z"}}}
```

### stkcraft_standards_import

| Field | Type | Required | Description |
|---|---|---|---|
| `path` | string | yes | Absolute path (directory or single file), mounted read-only, originals untouched |
| `recursive` | boolean | no | Recurse into directories, default true |
| `limit` | integer | no | ≤ 200 files and ≤ 512 MiB per call; over-limit returns `limit_exceeded` |
| `tags` | string array | no | User tags written into metadata |

Returns: `imported`, `skipped` (`[{path, reason}]`), `errors`, `libraryVersion`, `durationMs`. Scanned PDFs return
`no-text-layer` and are skipped; no OCR. Example:
`{"name":"stkcraft_standards_import","arguments":{"path":"/home/user/standards","recursive":true}}`.

### stkcraft_standards_list

| Field | Type | Required | Description |
|---|---|---|---|
| `type` | enum `pdf`/`text`/`xml`/`kvn`/`json` | no | Format filter |
| `tags` | string array | no | Tag filter |
| `limit` / `cursor` | integer / string | no | `limit` defaults to 50, cap 200; `cursor` pages |

Returns: `documents` (docId, title, docNumber, version, format, bytes, pages, sha256, license, textLayer, importedAt),
`nextCursor`, `count`. Metadata only, never body text.

### stkcraft_standards_search

| Field | Type | Required | Description |
|---|---|---|---|
| `query` | string (≤ 512) | yes | Query; Chinese/English mixed text uses local tokenisation |
| `topK` | integer | no | Default 8, cap 20 |
| `filters` | object | no | `type`, `docNumber`, `version`, `license` |

Returns: `hits` (docId, score, snippet ≤ 512 characters, page, version, sha256), `tookMs`. Search is read-only over the
local index, with no network and no external send.

### stkcraft_standards_get

| Field | Type | Required | Description |
|---|---|---|---|
| `documentId` | string | yes | Library docId |
| `includeText` | boolean | no | Default false; true returns text chunks (≤ 64 KiB total) |
| `pageFrom` / `pageTo` | integer | no | Page range (PDF) |

Returns: `document` (metadata), `chunks` (`[{page, text}]`, only with includeText), `provenance`.

### stkcraft_standards_provenance

| Field | Type | Required | Description |
|---|---|---|---|
| `documentId` | string | one of two | Library entry |
| `reportId` | string | one of two | A generated report |

Returns: `refs` (`[{documentId, docNumber, version, page, sha256, license}]`). The unified citation format in MCP results
and reports is:

```text
[doc 502.0-B-3 v3, p.41, sha256:ab12cd34ef56]
```

A missing document returns `isError` `not_found`; a document replaced so the hash mismatches returns
`citation_missing` rather than pretending the citation is valid.

### stkcraft_ai_status

No parameters. Returns: `enabled`, `consented`, `provider`, `endpointHost`, `model`, `usage` (requestsToday,
tokensMonth, costEstimate), `limits`, `lastError`. Never returns keys or full endpoint paths. AI is off by default, so a
new session usually returns `enabled: false`.

### stkcraft_ai_ask

| Field | Type | Required | Description |
|---|---|---|---|
| `question` | string (1–4,000) | yes | Question |
| `includeScene` | boolean | no | Whether to include the scenario summary, default false |
| `documentIds` | string array | no | Restrict retrieval to these library entries (≤ 16) |
| `topK` | integer | no | Number of retrieval snippets, default 4, cap 8 |
| `maxTokens` | integer | no | Output cap, default 800, cap 2,000 |

Returns: `answer` (≤ 32 KiB), `citations` (document number, version, page, SHA-256, title), `suggestions` (command
suggestions: `command`, `params`, `reason`, `citations`), `usage`, `degraded`.

- **Consent first.** Without consent it returns `isError` `consent_required` and suggests completing consent in the local UI/CLI (MCP offers no consent tool, so the agent cannot widen its own permissions).
- **Suggest, never execute.** `suggestions` is data; the client must have the user confirm and then call `stkcraft_execute` itself; the server never executes any command, edits the scenario or downloads because of a suggestion.
- **Offline/no key.** It returns `isError` `provider_offline` with `localHits` (local search results) in `content` for degraded display; library and numerical tools are unaffected.
- **Citation format.** Same as `stkcraft_standards_provenance`; without evidence the answer must state "no basis found in the standards library" and never invent citations.

### stkcraft_knowledge_search

| Field | Type | Required | Description |
|---|---|---|---|
| `query` | string (≤ 512) | yes | Query |
| `section` | enum `commands`/`objects`/`skills`/`formulas`/`docs` | no | Restrict to a knowledge-pack section |
| `topK` | integer | no | Default 10, cap 50 |

Returns: `hits` (kind, id, title, snippet, version), `stale` (true when the pack version differs from the binary),
`knowledgeVersion`. Local read-only search, no network, no side effects.

### stkcraft_knowledge_get

| Field | Type | Required | Description |
|---|---|---|---|
| `kind` | enum `command`/`object`/`skill`/`formula`/`doc` | yes | Entry type |
| `id` | string | yes | Entry id (command id, object type, skill id, formula id, document number) |

Returns: `entry` (details, related links, version), `stale`. Missing returns `isError` `not_found`.

### stkcraft_mathlib_lookup

| Field | Type | Required | Description |
|---|---|---|---|
| `formulaId` | string | yes | Dot-separated formula id, e.g. `orbit.sgp4.initl` |

Returns: `formula` (symbol, latex, inputs/outputs, units, assumptions, source, tests, usedBy, limits, version). Read-only
registry; never executes formulas or computes numbers. Example:

```json
{"name":"stkcraft_mathlib_lookup","arguments":{"formulaId":"orbit.sgp4.initl"}}
```

### stkcraft_mathlib_cite

| Field | Type | Required | Description |
|---|---|---|---|
| `formulaId` | string | yes | Formula id |

Returns: `citations` (formulaId, source, version). A formula that exists without a source returns `isError`
`citation_missing`; a missing id returns `not_found`.

### stkcraft_skill_list

| Field | Type | Required | Description |
|---|---|---|---|
| `objectType` | string | no | Filter by object type |
| `limit` / `cursor` | integer / string | no | Default 50, cap 100; paging |

Returns: `skills` (id, version, objectType, commandCount), `count`.

### stkcraft_skill_get

| Field | Type | Required | Description |
|---|---|---|---|
| `skillId` | string | one of two | Skill id |
| `objectType` | string | one of two | Object type (e.g. `Satellite`) |

Returns: `skill` (properties, commands, constraints, examples, docs, formulas), `version`. Missing returns `not_found`.

All six tools above are read-only, side-effect free and offline (`openWorldHint: false`), and work with AI off; they
are the public entry points for "read the system knowledge first" before AI answers.

**Tool annotations.** Every tool carries `title` and the four MCP hints (`stkcraft_standards_import`'s
`destructiveHint` is false because it only modifies the index): `readOnlyHint` (true for read-only tools),
`destructiveHint` (true for actions that overwrite state such as `object.delete` and `scenario.new`), `idempotentHint`
(true for `info`/`get`/`list`), `openWorldHint` (true only for `stkcraft_ai_ask`); the knowledge-pack/formula/skills tools
are all `readOnlyHint: true` with no side effects. Clients may skip confirmation for read-only tools accordingly.

**Strict parameters.** Unknown parameters are `-32602` errors listing acceptable fields; parameter types, ranges and
units follow command schema validation. Tool execution failures are not JSON-RPC errors but `content` text results with
`isError: true` carrying the error code and actionable information, keeping the session usable; only protocol-layer
problems use JSON-RPC error codes: `-32700` parse failure (does not exit the service), `-32600` invalid request,
`-32601` method not found, `-32602` invalid parameters, `-32603` internal error (a panic was caught).

## Resources

Resources provide "read snapshots" and never replace tools. The URI scheme is `stkcraft://`:

| URI | Content | MIME | Notes |
|---|---|---|---|
| `stkcraft://scenario` | Scenario summary and the full object tree | `application/json` | Equivalent to `stkcraft_scenario` `inspect`, read-only |
| `stkcraft://scenario/objects` | Flat object list (path, type, id, property summary) | `application/json` | Easy for agents to scan paths |
| `stkcraft://report/access/{accessId}` | Interval table of a saved access | `text/csv` | Row number, start/stop UTC, duration seconds |
| `stkcraft://commands` | Command catalogue (id, label, menu, shortcut, params, enabled, readOnly) | `application/json` | Equivalent to `engine.commands` |
| `stkcraft://standards` | Library entry metadata (docId, title, document number, version, SHA-256, licence flag, page count, import time) | `application/json` | Read-only; no body text; supports `?type=` filtering |
| `stkcraft://standards/{docId}` | One entry's metadata and provenance (citation fields, text-layer state, page count) | `application/json` | Read-only; a missing `docId` returns `-32602` with available ids |
| `stkcraft://ai/status` | AI state (enabled, consented, provider, model, usage, limits) | `application/json` | Read-only; never returns keys |
| `stkcraft://knowledge/system` | Knowledge-pack metadata and section counts (knowledgeVersion, generatedAt, commands/objects/skills/formulas/documents) | `application/json` | Read-only; for AI's first system read |
| `stkcraft://skills/{object}` | Object skill (properties, commands, constraints, examples, formulas) | `application/json` | Read-only; a missing object returns `-32602` with available objects |
| `stkcraft://mathlib/{formulaId}` | FormulaSpec and source (source, tests, usedBy) | `application/json` | Read-only; `citation_missing` marked when no source |

Resource listings and reads carry `ttlMs` and `cacheScope` hints (session-level cache, invalidated after write commands).
Resources are read-only: there is no `resources/write`, and all modification goes through tools. Reading a missing
`accessId` returns `-32602` with the available ids in the message.

## Sessions and state

**headless mode** is an independent process: it opens `--project` at startup (or creates an empty scenario), the
scenario lives in memory, writes take effect immediately and unsaved changes are lost at exit. It has no UI, so
`stkcraft_screenshot` supports only `render` mode; calling `ui.screenshot` through `stkcraft_execute` returns an
`unsupported` error.

**bridge mode** connects to a running application: the tools see the user's on-screen scenario, writes synchronise to the
UI before returning (selection, time and camera update) and `stkcraft_screenshot` captures the real window. When the
application exits or disconnects, later tool calls return `isError`; the server keeps running but every request fails
explaining the lost connection; after restarting the application the bridge must be restarted too, and the token changes
with the application restart.

**Scenario replacement.** `stkcraft_scenario {action:"new"}` replaces the current scenario directly in a headless
session and reports discarded unsaved changes (`discardedDirty: true`); bridge mode likewise opens no dialog, with
identical semantics. Programmatic calls never ask — a direct result of the "never open dialogs" rule.

**Saving.** Only `stkcraft_scenario {action:"save"}` or `stkcraft_execute` calling `scenario.save` writes to disk; there is no
autosave and no background snapshot. Saving is atomic, failure returns `io_error` and the old file on disk stays intact.

**Caching and invalidation.** Resource reads carry `ttlMs` (default 1,000 ms) and `cacheScope: "session"`; any write
command increments the session version, invalidating resources and the `enabled` state in `stkcraft://commands`. Clients
may reread immediately after a write instead of waiting for expiry.

**Concurrency.** Requests within the server are serial and the engine is single-writer; during long computations (HPOP,
large access sets) two write commands never interleave. Multiple MCP clients connecting to one headless server are out
of scope for V0.1.0: one server is one stdio session, so give each client a process for parallelism.

**Reconnection.** A process restart has no session recovery: clients `initialize` again and reread `stkcraft://scenario` or
call `stkcraft_scenario {action:"inspect"}` for state. The scenario itself is on disk and is not lost when the MCP session
ends.

## Example session

A complete agent session (excerpt, omitting redundant `jsonrpc` and `id` fields; every actual message is one line):

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"agent","version":"1.0"}}}
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false},"resources":{"subscribe":false,"listChanged":false}},"serverInfo":{"name":"stkcraft","version":"0.1.0","apiVersion":2,"schemaVersion":1}}}
```

Create a scenario:

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"stkcraft_scenario","arguments":{"action":"new","name":"demo","epoch":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","step":60}}}
{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"{\"scenario\":{\"name\":\"demo\",\"objectCount\":0,\"step\":60}}"}],"isError":false}}
```

Add a ground station and a satellite:

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"stkcraft_object","arguments":{"action":"create","type":"facility","name":"GroundStation","props":{"latitudeDeg":51.5,"longitudeDeg":-0.1,"altitudeM":0}}}}
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{\"object\":{\"path\":\"Scenario/GroundStation\",\"type\":\"facility\"}}"}],"isError":false}}
```

Compute access and produce a report:

```json
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"stkcraft_access","arguments":{"from":"Scenario/GroundStation","to":"Scenario/Sat1","constraints":{"minElevationDeg":10},"store":true}}}
{"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"{\"access\":{\"id\":\"acc-0001\",\"intervalCount\":5,\"totalDurationSec\":1873.4}}"}],"isError":false}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"stkcraft_report","arguments":{"type":"access","accessId":"acc-0001","format":"json","rowLimit":1000}}}
{"jsonrpc":"2.0","id":5,"result":{"content":[{"type":"text","text":"{\"report\":{\"id\":\"rep-0001\",\"columns\":[\"#\",\"Start (UTCG)\",\"Stop (UTCG)\",\"Duration (s)\"],\"rowCount\":5,\"truncated\":false}}"}],"isError":false}}
```

Screenshot and resource read:

```json
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"stkcraft_screenshot","arguments":{"mode":"render","path":"C:/tmp/access.png","width":1600,"height":900,"time":"2026-11-08T06:00:00Z"}}}
{"jsonrpc":"2.0","id":6,"result":{"content":[{"type":"text","text":"{\"path\":\"C:/tmp/access.png\",\"width\":1600,\"height\":900,\"bytes\":612004,\"fallback\":\"gpu\"}"}],"isError":false}}
{"jsonrpc":"2.0","id":7,"method":"resources/read","params":{"uri":"stkcraft://scenario"}}
{"jsonrpc":"2.0","id":7,"result":{"contents":[{"uri":"stkcraft://scenario","mimeType":"application/json","text":"{\"scenario\":{...},\"objects\":[...]}"}]}}
```

Library and AI (the user has completed AI consent locally; MCP offers no consent tool):

```json
{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"stkcraft_standards_search","arguments":{"query":"OEM time system","topK":3}}}
{"jsonrpc":"2.0","id":8,"result":{"content":[{"type":"text","text":"{\"hits\":[{\"docId\":\"doc-0007\",\"score\":12.4,\"page\":41,\"version\":\"3\",\"sha256\":\"ab12cd34ef56\"}],\"tookMs\":23}"}],"isError":false}}
{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"stkcraft_ai_status","arguments":{}}}
{"jsonrpc":"2.0","id":9,"result":{"content":[{"type":"text","text":"{\"enabled\":true,\"consented\":true,\"provider\":\"deepseek\",\"model\":\"deepseek-chat\"}"}],"isError":false}}
{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"stkcraft_ai_ask","arguments":{"question":"Which time system do OEM time tags use?","topK":4,"maxTokens":800}}}
{"jsonrpc":"2.0","id":10,"result":{"content":[{"type":"text","text":"{\"answer\":\"OEM uses CCSDS time codes...\",\"citations\":[{\"documentId\":\"doc-0007\",\"docNumber\":\"502.0-B-3\",\"version\":\"3\",\"page\":41,\"sha256\":\"ab12cd34ef56\"}],\"suggestions\":[{\"command\":\"report.export\",\"params\":{\"format\":\"csv\"},\"reason\":\"export a table for checking\"}],\"usage\":{\"promptTokens\":2100,\"completionTokens\":180}}"}],"isError":false}}
```

Without consent, `stkcraft_ai_ask` returns `isError` with text starting with `consent_required`; offline or without a key
it returns `provider_offline` with `localHits`. `suggestions` are suggestions only; execution requires separate
`stkcraft_execute` calls after user confirmation.

Typical loop: `resources/read stkcraft://scenario` or `stkcraft_scenario inspect` → get paths → edit objects/compute
access → `stkcraft_report` → `stkcraft_screenshot` to inspect the result → undo or adjust if wrong. Writes take effect
immediately in headless mode and synchronise to the UI in bridge mode.

## Security and permissions

Threat model: the server runs with the permissions of the user that started it, and the client on stdin is trusted
(usually the agent host); untrusted clients should not be granted that stdio. The risk is misuse rather than remote
attack — write tools modify user files, write paths are not restricted to a directory, and `stkcraft_execute` can
trigger any command. `--read-only`, tool annotations and the audit log therefore work together instead of relying on
caller discipline.

- **Local stdio.** The server never listens on the network and only talks through stdin/stdout given by its parent; its lifetime is controlled by the parent and ends when the parent exits. There is no network attack surface.
- **Read-only versus write tools.** Every tool and command carries a read-only flag; with `--read-only`, write tools (`scenario.new/open/save`, `object.create/set/delete`, `access store:true`, non-read-only commands in `stkcraft_execute`, file-writing `stkcraft_screenshot`) return `isError` explaining "server started read-only". Clients may also rely on tool annotations before calling.
- **Bridge-mode authentication.** Same token as the control channel: the server reads the token file from the settings directory and sends it with every request; tokens never enter logs or appear in any result. If the token cannot be read the bridge fails to start rather than degrading to no authentication.
- **Audit log.** Every `tools/call` appends one line to `mcp-audit.log` in the settings directory: time, tool name, parameter keys (not values), outcome (ok/error code), duration and session mode; capped at 10 MiB with 3 rotations. Logs contain neither tokens nor file contents.
- **Paths and permissions.** Headless and bridge both run with the starting user's permissions; file-path parameters come from the caller and V0.1.0 does not restrict the directory (a recorded gap, listed in [gaps.md](gaps.md)), so the server should not be exposed to untrusted clients. In bridge mode files are written by the desktop application under the same user permissions.
- **Resource limits.** Single message 8 MiB, response 64 MiB, inlined samples 100,000 points, reports 100,000 rows, screenshots 8192×8192; over-limit returns `isError` or a JSON-RPC error without crashing or OOM.
- **Cancellation.** `notifications/cancelled` best-effort cancels a running tool: computational tools stop at the next checkpoint and leave no half-product; no response is sent after cancellation.
- **AI and library boundaries.** AI is off by default; `stkcraft_ai_ask` requires the user to have completed consent locally (through UI/CLI/control channel; MCP offers no consent tool), otherwise it returns `consent_required`; keys are never transmitted through MCP and never appear in tool parameters or results. Library tools only modify the index and metadata, never the user's original files; `stkcraft_standards_import` rejects directory traversal and oversized files. `stkcraft_ai_ask` is the only tool that goes online (`openWorldHint: true`); the audit log records only tool names and parameter keys, never prompt/answer bodies or keys.
- **No hidden capabilities.** There is no sampling, filesystem browsing, shell execution or network-access tool; `stkcraft_execute` can only call commands in the command registry.

## Testing and offline behaviour

- **Mock provider.** CI injects a mock provider into the test build to cover streaming/non-streaming, timeout, 429, 5xx, structural error and network failure; it asserts that no real network request occurs. The real DeepSeek is only run manually in the owner environment and never in CI.
- **Schema and citations.** Every tool has strict parameter tests (unknown fields return -32602); citation formats are compared against fixed snapshots; hash-mismatched citations must show `citation_missing`.
- **Consent gating.** Without consent, `stkcraft_ai_ask` must return `consent_required` with zero external sends; MCP cannot grant consent itself.
- **Offline semantics.** Without network, all `stkcraft_standards_*` tools work; `stkcraft_ai_ask` returns `provider_offline` with `localHits`; `stkcraft_ai_status` reports `lastError`.
- **Library regression.** The index can be rebuilt after deletion; repeated imports yield the same SHA-256; directory traversal, oversized files and no-text-layer PDFs are all rejected or skipped without panicking.
- **Read-only server.** `--read-only` rejects write operations such as `stkcraft_standards_import` but allows search, read and `stkcraft_ai_ask` (which changes no local scenario; external send still depends on consent).
- **Audit.** Every `tools/call` records the tool name and parameter keys, never prompt/answer bodies or keys.

## Relationship to the CLI and control channel

| MCP tool | headless equivalent | bridge equivalent |
|---|---|---|
| `stkcraft_scenario` | `scenario.*` commands / `project.inspect` | Same, via `engine.execute` |
| `stkcraft_object` | `object.*` | `object.*` |
| `stkcraft_propagate` | `propagator.compute` | `propagator.compute` |
| `stkcraft_access` | `access.compute` | `access.compute` |
| `stkcraft_report` | `report.compute`/`report.export` | Same |
| `stkcraft_screenshot` | `ui.render` | `ui.screenshot`/`ui.render` |
| `stkcraft_standards_import` | `standards.import` | `standards.import` |
| `stkcraft_standards_list` | `standards.list` | `standards.list` |
| `stkcraft_standards_search` | `standards.search` | `standards.search` |
| `stkcraft_standards_get` | `standards.get` | `standards.get` |
| `stkcraft_standards_provenance` | `standards.provenance` | `standards.provenance` |
| `stkcraft_ai_status` | `ai.status` | `ai.status` |
| `stkcraft_ai_ask` | `ai.ask` | `ai.ask` |
| `stkcraft_knowledge_search` | `knowledge.search` | `knowledge.search` |
| `stkcraft_knowledge_get` | `knowledge.get` | `knowledge.get` |
| `stkcraft_mathlib_lookup` | `mathlib.lookup` | `mathlib.lookup` |
| `stkcraft_mathlib_cite` | `mathlib.cite` | `mathlib.cite` |
| `stkcraft_skill_list` | `skills.list` | `skills.list` |
| `stkcraft_skill_get` | `skills.get` | `skills.get` |
| `stkcraft_execute` | `engine.execute` | `engine.execute` |

Relationship: the CLI is "one process running a batch of commands", MCP is "one session receiving tool calls", and the
control channel is "a long-running application accepting JSON lines". The CLI's `mcp` subcommand provides MCP transport;
MCP's bridge mode provides a control-channel client. There is only one command registry, so a tool's `result` fields match
the same-named command and control method; on tool failure the control-channel `error.code` is placed verbatim at the
start of the content for log comparison.

## Revision history
| Date | Change | Summary |
|---|---|---|
| 2026-12-23 | minor | Document task publication, competing submissions and saved-view changes. |
| 2026-12-22 | minor | Separate solve and report geometry evidence and document digest migration. |
| 2026-12-22 | minor | Expose read-only subpoint queries and LLA previews. |
| 2026-12-22 | minor | Add Earth attitude queries, series binding and interpretation limits. |
| 2026-12-22 | minor | Distinguish compute notifications from MCP task control. |
| 2026-12-22 | minor | Document the shared browser and native HTTPS slot and the separate MCP boundary. |
| 2026-12-22 | minor | Distinguish MCP and HTTPS sessions, source digests and omitted fields. |
| 2026-12-22 | minor | Describe the local compute client, command discovery and shared admission limits. |
| 2026-12-22 | minor | Document native managed kernel selection, source order and query checks. |
| 2026-12-22 | minor | Describe directed concurrent access, repeated filter tracks and query identity. |
| 2026-12-22 | minor | Describe cancellable native analysis tasks and the shared track worker. |
| 2026-12-22 | minor | Document interval Cartesian states and legacy track behavior. |
| 2026-12-22 | minor | Support analysis period editing in writable MCP with read-only restrictions intact. |
| 2026-12-22 | minor | Expose in-memory view editing and sampling settings. Describe range-rate layers. |
| 2026-12-22 | minor | Distinguish inertial and Earth-fixed velocity constraints at nadir |
| 2026-12-22 | minor | Identify sensor axes and rectangular aperture semantics |
| 2026-12-22 | minor | Cover OEM sensor mounts, trajectory provenance and MCP permissions |
| 2026-12-22 | minor | Describe adaptive elevation turns and the three-point minimum per AER pass |
| 2026-12-22 | minor | Check the displayed Earth orientation across project rendering, PNG and MCP |
| 2026-12-22 | minor | Per-pass AER extrema, time means and event times |
| 2026-12-22 | minor | Add geometric ground observer AER rates, signs, units and singular cases |
| 2026-12-22 | minor | Explain daily table dependency, velocity support and digest refresh |
| 2026-12-22 | minor | Add Rust stream embedding, pinned EOP startup, object state tools and workflow discovery |
| 2026-12-21 | minor | Document project startup, read-only tracks, previews, versioned tool responses and replay limits |
| 2026-11-08 | minor | Added six read-only knowledge tools (`stkcraft_knowledge_search/get`, `mathlib_lookup/cite`, `skill_list/get`) and three resources; all `openWorldHint=false`, side-effect free and usable with AI off |
| 2026-11-08 | minor | Added seven library/AI tools (`stkcraft_standards_*`, `stkcraft_ai_ask/status`), library and AI resources, consent-first and off-by-default rules, apiVersion 2 |
| 2026-11-08 | major | Initial version: MCP transport and versioning, 7 tools, resources, example session, security and permissions, relationship to CLI/control channel |
