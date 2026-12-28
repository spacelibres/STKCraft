> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-12-22 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft control protocol (Control Protocol)

This document defines the **local control channel** of the STKCraft desktop application and headless sessions:
JSON lines over TCP that invoke the same command registry, used by agents, scripts and external tools to drive the
application. The V0.1.0 design is the baseline. Limits and error codes remain targets except where identified as current behavior. Overall architecture is in [architecture.md](architecture.md), the command line in [cli.md](cli.md), and
MCP in [mcp.md](mcp.md).

The control channel is not a remote API: it serves only the same local user, and its only purpose is to let programs
operate STKCraft with the same semantics as the UI. It therefore deliberately offers no network exposure, no
multi-user isolation and no TLS.

## Transport

The desktop application starts the control channel with `--control PORT`; when `PORT` is 0 the operating system
assigns one and the actual port is printed to stderr. The environment variable `STKCRAFT_CONTROL_PORT` is also
accepted: an explicit `--control PORT` takes precedence over the environment variable, and bare `--control` uses the
environment variable's port. Headless sessions (`stkcraft-cli run --control PORT`) provide the same protocol with
identical behaviour.

| Item | V0.1.0 specification |
|---|---|
| Listen address | `127.0.0.1` only (IPv4 loopback); never `0.0.0.0`, `::` or any external interface |
| Transport | TCP, one message per line; one request line, one response line |
| Encoding | UTF-8 without BOM; invalid UTF-8 is handled as `parse_error` |
| Line ending | LF (0x0A); CRLF accepted, responses always LF |
| Request line limit | 8 MiB; above that return `limit_exceeded` and close the connection |
| Response line limit | 64 MiB; above that truncate to an error response |
| Empty lines | Skipped, no response |
| Connections | 16 concurrent; above that return `busy` and close that connection |
| Request queue | At most 64 outstanding requests per connection; above that return `busy` (`state: not-run`) |
| Per-request timeout | 60 s; on timeout return `timeout` and use `state` to say whether execution may have happened |
| Idle timeout | Close the connection after 10 min without data |
| Write timeout | Close the connection if a response is not written within 30 s |
| Ordering | Within one connection, requests are processed and answered in arrival order; connections may run concurrently |

The timeout `state` has two values and the client must decide retries from it: `not-run` means the engine has not
started execution, the request is cancelled and will never run, so a resend is safe; `may-have-run` means execution
started and may have modified the scenario, late results are discarded, and the client should inspect state with
`project.inspect` or `scenario.info` before resending.

Startup, shutdown and logs: on startup the control port, token-file path and protocol version are printed; every
request writes one audit-log line (time, method, id, duration, error code) without `token` or parameter contents.
Disconnecting never changes scenario state; exit best-effort deletes the token file.

## Authentication

The V0.1.0 control channel **requires a session token**; there is no "unauthenticated mode".

- **Token generation.** 32 random bytes per start, lowercase hexadecimal, 64 characters; exists only in memory and the token file, never written to logs, never part of any response.
- **Token file.** Written into the user settings directory as `control-token-<port>.txt`, readable only by the owner (Unix 0600; Windows grants only the current user). The file content is the token itself plus one trailing newline. The startup log prints the full path and clients read the file; this requires the client to have that user's filesystem permissions, which is exactly the trust boundary.
- **Per-request check.** Every request line must carry `token`; a missing or mismatched token returns `unauthorized` and **closes the connection immediately** (no further data on that connection is processed), using a constant-time comparison to avoid timing side channels.
- **Lifetime.** The token expires when the application exits; a restart generates a new token and old tokens are always invalid. Concurrent instances generate different tokens, with files distinguished by port.
- **Settings directory.** Windows: the STKCraft directory under `%APPDATA%`; macOS: `~/Library/Application Support/STKCraft`; Linux/FreeBSD: `$XDG_CONFIG_HOME/stkcraft`, or `~/.config/stkcraft` when unset. `STKCRAFT_CONFIG_DIR` overrides it (for isolated tests and CI).

Loopback TCP cannot distinguish operating-system users on the same machine, so **file permissions are the
authentication boundary**: a process that can read the token file is treated as the same user and trusted. No TLS
(loopback traffic never leaves the machine), no username/password, no multi-user sessions — these are deliberately
rejected by design, not gaps left for "later". If cross-machine driving is ever needed, that is a new protocol and a
new security review, not a switch added to this channel.

## Message format

### Requests

One JSON object per line:

```json
{"id": 1, "token": "<64 hex session token>", "method": "scenario.new", "params": {"name": "demo"}}
```

| Field | Type | Required | Rule |
|---|---|---|---|
| `id` | number or string | yes | 1–64 characters; echoed back to match responses; recommended unique per connection |
| `token` | string | yes | 64 lowercase hex characters; see "Authentication" |
| `method` | string | yes | Dot-separated lowercase method name, ≤ 128 characters; must be in the method table |
| `params` | object | no | Method parameters; parameterless methods may omit it or pass `{}` |
| `protocol` | integer | no | Client protocol version; 1 when omitted; unsupported versions return `unsupported_protocol` |

The request object accepts only the fields above: unknown top-level fields return `invalid_request` naming the field,
so typos are never silently ignored (the "strict parameters" principle, matching MCP).

### Responses

Success:

```json
{"id": 1, "result": {"scenario": {"name": "demo"}}}
```

Failure:

```json
{"id": 1, "error": {"code": "invalid_params", "message": "params.constraints.minElevationDeg: expected number in [-90, 90], got 100", "data": {"param": "minElevationDeg"}}}
```

| Field | Description |
|---|---|
| `id` | Same as the request; may be `null` when the request cannot be parsed |
| `result` | Method return value; always a JSON object (may be empty) |
| `error.code` | Stable error code, see the table below |
| `error.message` | Human-oriented explanation in the English source language, including field name and expected value |
| `error.data` | Optional structured detail (field name, expected/actual, limits) |
| `error.state` | Timeout errors only: `not-run` or `may-have-run` |

A success response has `result` and a failure response has `error`; they never coexist, and clients check for
`error` first.

## Error codes

| code | Trigger | Client may retry | Connection closed |
|---|---|---|---|
| `parse_error` | Request line is not a valid JSON object | No (fix the request) | Yes |
| `invalid_request` | Missing `id`/`method`, wrong field type, unknown top-level field | No | No |
| `unauthorized` | Missing or wrong `token` | No | Yes |
| `unsupported_protocol` | Unsupported `protocol` version | No (negotiate first) | No |
| `unknown_method` | `method` not in the method table | No; check `version`/`engine.commands` | No |
| `invalid_params` | Missing/out-of-range parameter, wrong unit, unknown enum | No | No |
| `not_found` | No scenario open, object path missing, file missing | Check state, then retry | No |
| `conflict` | Duplicate name, scenario already open, state conflict | Change parameters, then retry | No |
| `unsupported` | Feature not implemented, platform unsupported, unsupported headless | No | No |
| `limit_exceeded` | Input limit exceeded (objects, intervals, render size, etc.) | Reduce input, then retry | Depends |
| `busy` | Queue full or resource busy (`state: not-run`) | Yes (after backoff) | No |
| `timeout` | Execution exceeded 60 s | Depends on `state` | No |
| `cancelled` | Request cancelled (disconnect, job cancellation) | Depends | No |
| `io_error` | File read/write failure, disk full, insufficient permissions | Fix the environment, then retry | No |
| `internal` | Internal error (a panic was caught and recovered) | No; attach `message` to a report | No |
| `consent_required` | AI has no consent or this request exceeds the agreed scope | No (call `ai.consent` first) | No |
| `provider_offline` | Provider unreachable, no network or no key configured | Yes (local search first) | No |
| `rate_limited` | Local token bucket or provider 429 | Yes (after backoff) | No |
| `citation_missing` | Citation cannot be located (document moved, hash mismatch, no evidence) | No (fix the material first) | No |

`unknown_method`'s `message` must suggest using `version` for the protocol version and `engine.commands` for the
executable command list; these are different things: the former is a protocol method, the latter a command catalogue.

## V0.1.0 method table

All methods require `token`. The "Parameters" column uses JSON field names; the "Returns" column gives top-level
`result` fields.

| Method | Parameters | Returns | Description |
|---|---|---|---|
| `ping` | none | `pong`, `serverTimeTai` | Health check; never touches the scenario |
| `version` | none | `apiVersion`, `appVersion`, `schemaVersion`, `platform`, `eopVersion`, `leapSecondVersion` | Capability and version negotiation entry |
| `engine.execute` | `command` (command id), `params` (object) | `command`, `result` | Execute any command; never opens dialogs; replaces making every command a protocol method |
| `engine.commands` | `filter`, `enabledOnly` | `commands` (id, label, menu, shortcut, aliases, params, enabled, readOnly) | Command catalogue; reflects current `enabled` state |
| `scenario.new` | Optional `name` | Scenario summary | Create an empty scenario, clear history and use `scenario.set` to set the clock |
| `scenario.load` | `path` | Scenario summary | Load .stkcraft and seek to analysis start |
| `scenario.save` | `path` | `path`, `bytes`, `schemaVersion` and metadata | Save native project |
| `scenario.info` | None | `epochTai`, bounds, `durationMinutes`, `minutes` and metadata | Inspect the period and cursor |
| `scenario.set` | Name, epoch, analysis period, central body or display preferences | Updated scenario summary | One undoable edit |
| `object.create` | `type`, `name`, `parent`, `props` | `object` | Type limited to V0.1.0 object types; duplicate names return `conflict` |
| `object.list` | `parent`, `type`, `recursive`, `limit` | `objects`, `count` | List; `limit` defaults to 1,000 and caps at 10,000 |
| `object.get` | `path` | `object` | Includes properties, graphics properties and lifetime; missing path returns `not_found` |
| `object.set` | `path`, `props` | `object` | Partial update; omitted fields kept; validation failure applies nothing |
| `object.delete` | `path`, `cascade` (default false) | `deleted`, `removedObjects` | With children and `cascade=false` returns `conflict` |
| `propagator.compute` | `object`, `propagator`, `start`, `stop`, `step`, `forces` | `ephemeris` (frame, time range, sample array), `metadata` | Headless computation; results are read-only and never written into the scenario automatically |
| `timeline.set` | `view` | `count` | Create or replace the entire definition by name. Undoable. Returns the total number of views |
| `timeline.list` | None | `views` | List definitions in insertion order without running a calculation |
| `timeline.remove` | `name` | `count` | Remove a view. Undoable. Returns the remaining view count |
| `timeline.compute` | `name`, optional `anchorId` with `minimumObjects` | `view`, `count`, `tracks`, `intervalReport` | Recompute all rows. The paired inputs add `coincidence` for a shared directed endpoint. Multiple filters on one counterpart count once. Hidden rows participate. See [MCP](mcp.md). |
| `access.compute` | `from`, `to`, `constraints`, `startMinutes`, `stopMinutes`, `stepSeconds`, `toleranceSeconds`, `searchMode` | `count`, `windows`, `stateContext`, `eopSource` | Signed TAI minutes from the epoch. A sampled dependency failure reports the time and returns no windows |
| `report.compute` | `type` (`object`/`orbit`/`access`), `target`, `accessId`, `format` | `report` (id, columns, rows, rowCount) | Build a table in memory; writes no file |
| `report.export` | `reportId` or `type` parameters, `format` (`txt`/`csv`), `path` | `path`, `format`, `bytes` | Write a file; failure leaves no half-product |
| `time.set` | `minutes` | `minutes` | Set finite signed TAI minutes from epoch. Only the cursor changes |
| `time.format` | `format` | `timeFormat`, `epoch` and metadata | Select iso, utcg, jd or mjd display |
| `ui.screenshot` | `path`, `width`, `height` | `path`, `width`, `height`, `analyticBodies` | Render the current scene to PNG; `analyticBodies` lists the catalog ids of bodies drawn from the analytic ephemeris beside kernel bodies (empty when no kernel body is present), since the raster carries no text; drawn at the engine's current time (`time.set`), with the same checks as the app's `--screenshot` and the CLI `render --minutes` (`automation::check_headless_world`); refusals return `screenshot_failed` |
| `ui.render` | `path`, `width`, `height`, `time`, `camera`, `background` | `path`, `pngBase64` (WASM), `width`, `height` | Headless render; independent of window visibility |
| `project.inspect` | `includeView` | `scenario`, `objectTree`, `accesses`, `reports`, `viewState`, `warnings` | Full project picture in one call for agent planning |
| `standards.import` | `path`, `recursive`, `limit`, `tags` | `imported`, `skipped`, `errors`, `libraryVersion` | Import user material (PDF/text/XML/KVN/JSON Schema); read-only mount, original files untouched |
| `standards.list` | `parent`, `type`, `limit`, `cursor` | `documents`, `nextCursor`, `count` | List metadata (docId, title, version, SHA-256, licence flag, page count) |
| `standards.search` | `query`, `topK`, `filters` | `hits` (docId, score, snippet, page, version, sha256) | Local inverted index + BM25; no network, no external send |
| `standards.get` | `documentId`, `includeText`, `pageFrom`, `pageTo` | `document`, `chunks`, `provenance` | Fetch metadata; `includeText` must be explicit and returns truncated text chunks |
| `standards.provenance` | `documentId` or `reportId` | `refs` (document number, version, SHA-256, page, licence flag) | Generate/verify citations; unlocatable returns `citation_missing` |
| `ai.status` | none | `enabled`, `consented`, `provider`, `model`, `usage`, `limits` | AI state and budget; off by default |
| `ai.consent` | `enabled`, `provider`, `endpoint`, `model`, `scope`, `confirm` | `consent` | Enable/revoke consent; keys never appear in the protocol |
| `ai.ask` | `question`, `context`, `maxTokens` | `answer`, `citations`, `suggestions`, `usage`, `degraded` | Returns only answers and command suggestions, never executes; non-streaming |
| `ai.cancel` | `requestId` | `cancelled` | Cancel an in-progress question |
| `knowledge.status` | none | `knowledgeVersion`, `generatedAt`, `counts` (commands/objects/skills/formulas/documents), `consistent` | Read-only knowledge-pack state; `consistent: false` when it differs from the binary version |
| `knowledge.list` | `section` (commands/objects/skills/formulas/docs), `limit`, `cursor` | `entries`, `nextCursor`, `count` | List metadata of knowledge-pack entries |
| `knowledge.search` | `query`, `section`, `topK` (≤ 50) | `hits` (kind, id, title, snippet, version), `stale` | Local knowledge-pack search; no network, no external send |
| `knowledge.get` | `kind` (command/object/skill/formula/doc), `id` | `entry` (details, related links, version), `stale` | Fetch one entry; missing returns `not_found` |
| `mathlib.lookup` | `formulaId` | `formula` (symbol, latex, inputs/outputs, units, assumptions, source, tests, usedBy, limits, version) | Read-only formula registry; performs no numerical computation |
| `mathlib.cite` | `formulaId` or `reportId` | `citations` (formulaId, source, version) | Generate citations; no source or missing id returns `citation_missing`/`not_found` |
| `skills.list` | `objectType`, `limit`, `cursor` | `skills` (id, version, objectType, commandCount), `count` | Read-only skill list |
| `skills.get` | `skillId` or `objectType` | `skill` (properties, commands, constraints, examples, docs, formulas) | Read-only skill details |
| `skills.validate` | `skillId` (optional; all when omitted) | `valid`, `drift` (field diff), `checkedAt` | Read-only validation, never regenerates; drift returns `valid: false` with details |

**Relationship to commands.** The method table covers session-level operations only; domain actions (such as
`propagator.compute`, `access.compute`) have explicit methods and can also be invoked through `engine.execute` by
command id. Both paths implement the same command with identical result fields; explicit methods are simply more
stable shortcuts. UI-only commands (`ui.theme` and similar) can only be invoked through `engine.execute`.

**Parameter types.** Time parameters accept ISO 8601 strings, UTCG strings, Unix seconds or `{"tai": <seconds>}`;
angle units follow the field-name suffix (`...Deg` degrees, `...Rad` radians); distances are always km unless the
field name contains `Meters`. When one parameter has several forms, the most specific one is validated and conflicts
return `invalid_params`.

**Named timeline views**

Schema 14 omits `timelineViews` when empty and allows up to 16 entries. Use `scenario.save` to persist edits. Each view has a unique `name`, one to eight ordered `tracks`, a `compact` row-height flag, zero-based `selected` index, `zoomPower` from 0 to 12 and viewport origin `left`. The visible fraction is 2⁻ᶻ where z is the zoom power. The origin ranges from zero to one minus this fraction.

Each row has two distinct project-local object IDs `fromId` and `toId`, a `visible` flag, a unique `swatch` from 0 to 7 and `filters`. Optional filters are `minElevationDeg`, `rangeKm` (minimum and maximum), `minRangeRateKmS`, `maxRangeRateKmS`, `los`, `coneHalfAngleDeg`, `rectHalfAnglesDeg` (half width and half height) and `tracking`. Repeated ordered pairs with identical filters are rejected. Renames preserve references. Deletion removes affected rows and empty views.

Range rate projects relative velocity onto the line of sight at a common TAI instant in Earth-fixed axes. Positive denotes recession and negative denotes approach in km/s. For approaching objects use `"constraints":[{"type":"rangeRate","maxKmS":0},"los"]` in access and reports. Line of sight is a separate condition. Supply at least one of `minKmS` and `maxKmS`. Bounds are finite, ordered and inclusive. Use `minRangeRateKmS` and `maxRangeRateKmS` in track `filters`. Keep explicit zero and omit unused bounds.

With this constraint `stateContext.access.rangeRatePositive` is `receding`. Exchanging endpoints preserves the derivative. Direction is undefined at zero range. Adaptive sampling can identify a traversal between samples on opposite sides of the band. A fixed grid may miss it. Undetected reversals remain possible. Check smaller steps. Tolerance limits refinement of detected edges only. The model excludes light time and frequency shifts.

Replay includes hidden rows. It uses adaptive search with the current scenario span, step, tolerance and sources. Limits are 10,000 intervals per row and 20,000 overall. Read each row's `stateContext` and `eopSource`. Unavailable inputs, cancellation or a definition mismatch at publication yield no partial output.

**State identity and provenance**

`object.state` returns the project-local `objectId` and `epochTai`. `satellite.state` is the same query in ICRF. Computed states, `access.compute`, orbit and access reports and charts include a JSON `stateContext`. Persist the response alongside any exported file to retain this metadata.

- `frame`, `origin`, `originNaifId` and `timeScale` describe the coordinates and interval. `startTai`, `stopTai` and orbit `sampleTai` entries are integer `seconds` and `nanoseconds` on the TAI timeline from the instant 2000-01-01T00:00:00 UTC. The sample array follows row order. The request origin remains geocentric. For a non-Earth `bodyfixed` result the reported origin is `parent`, with the owner's NAIF ID.
- `sources` lists the queried object or the access pair in from/to order. `positionSourceId` identifies the sensor mount or the object itself. `ownerNaifId` is independent of the display centre. `contentSha256` covers the two stored TLE lines, each followed by LF without a name, or the verified OEM bytes. Elements include `gmSha256`. State and report responses omit the GM input path, including the former `gm_path` column.
- `inputSha256` covers serialized model inputs for this implementation, including parsed TLE values and active propagator settings. Compare it within a version alongside the owner, EOP digest and loaded kernel set digest. The latter identifies the ordered session inputs. It cannot establish that a particular file contributed to a sample. `accuracy` remains `unverified`.
- `access` records normalized constraints, step and tolerance in seconds, endpoint masks and sensor pointing. Tracking adds `boresight.trackingSource`. Supplying `windows` without `expectedContextSha256` for an access report or chart bypasses computation. In that case the context contains only `kind=suppliedWindows` and `provenance=unverified`, the top-level `eopSource` is `unverified` and no scenario EOP line is added. Object inventories have null context.

**Access search.** For `access.compute` and recomputed access reports or charts, `searchMode` accepts `adaptive` (default) or `fixed`. Reports use `fromMinutes` and `toMinutes`. A mode with external windows requires a fresh solve. The mode applies to one request. The project retains the step and tolerance in seconds.

- `stateContext.access.search` records `algorithm`, `mode`, `evaluationLimit`, `evaluations`, `subdivisions`, `refinements` and `maxProbeGapSeconds`. Evaluations include both bounds. The maximum gap is measured before crossing refinement. Short events or data holes between probes can escape detection.
- Adaptive `access-v2` keeps `elevationSubdivisions` as the subset of `subdivisions` triggered solely by a reversal of elevation rate at a fixed ground endpoint. Recompute adaptive v1 results before using `expectedContextSha256`. The fixed grid keeps `access-v1`.
- `stateContext.access.events` pairs each window with its `start` and `stop`. A clip has cause `analysisStart` or `analysisStop` and zero width. For `constraints`, read `lowerMinutes`, `upperMinutes` and `widthSeconds` against `access.toleranceSeconds`. The result uses the bracket midpoint. `constraintIndices` are zero-based positions in `access.constraints`. `failedConditions` lists endpoint failures among `fromMask`, `toMask`, `fromFov`, `toFov` and `degenerate` (coincidence). These are all failures on the invisible side. The bracket does not establish their order.
- One request allows 64 additional constraints, 1,000,000 evaluations including refinement, depth 64 per grid cell and 10,000 windows. Budget exhaustion, loss of time resolution and missing dependencies abort the operation. See [search design](mission-analysis-design.md).

`sensor.pointing` is read-only. Pass a sensor `name` and optional TAI `minutes` since the scenario epoch. The default is the playhead. It returns `epochTai`, `axesModel` and dimensionless ECEF unit vectors `boresight`, `width` and `height`, with height × width = boresight. On-axis membership is independent of roll. For vertical tracking without azimuth, `rollDefined=false` and both transverse vectors are null. Indeterminate off-axis rectangular tests fail. Coincident targets have no direction and the query fails. This endpoint requires Earth hosts.

Fixed and tracking modes use `local-az-el-v1`. For a center-mounted sensor on an Earth satellite, use either `boresight` below with `object.create.sensor` or `sensor.set`. Omit target and angles. Both use `axesModel` = `geocentric-nadir-velocity-v1`.

| Mode | Frame for the position derivative | Height +X |
|---|---|---|
| `nadirEci` | `icrf` | Inertial velocity projected onto the plane normal to the geocentric radius |
| `nadirEcf` | `ecef` | Earth-fixed velocity projected onto the same plane, accounting for Earth rotation |

+Z points to the center of Earth. Width +Y is +Z × +X. Normalize all axes. Zero radius, zero speed and radial motion leave this frame undefined. Output vectors always use ECEF components. Check `velocityFrame` and `velocityTimeScale` (TAI) under `stateContext.pointing.boresight`. Both modes describe model assumptions. Actual attitude is unverified. Fixed −90° follows the local ellipsoid normal downward. Recompute windows after a change.

`stateContext.pointing` records aperture and pointing inputs. `sources[0]` identifies the sensor and its mount. For tracking, `sources[1]` identifies the target, including actual OEM sample evidence where applicable. Azimuth is north through east. Fixed nadir retains the given azimuth for the width axis. Use `access.compute` for obstruction and site constraints. Recompute earlier access digests for sensors or explicit rectangles.

**Cartesian tracks.**

Read-only `propagate.track` selects position and velocity samples when given `sampleSeconds`. It accepts Earth sites and targets, Earth-centered OEMs, TLEs and their center-mounted sensors. Omit the bounds for the analysis period. To inspect one timeline window, pass `windows[i].startMinutes` and `endMinutes` as `fromMinutes` and `toMinutes`. Both are signed TAI minutes from the scenario epoch. The cursor stays in place.

```json
{"name":"ISS","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37}
```

- The origin is geocentric. Axes default to `icrf`. Other choices are `j2000`, `gcrf`, `ecef`, `itrf`, `fixed`, `tod`, `mod` and `teme`. Each point carries `minutes`, exact `epochTai`, `positionKm` and `velocityKmS`. Velocity differentiates position in those axes with respect to TAI seconds. Display units have no effect on either vector.
- The grid matches the `orbit` grid of `report.preview`. Use 1 ns to 86400 s steps, a positive span up to 7 days and at most 10000 points including both ends. STKCraft includes a short final step. The example yields 31 points with a 7 s last step. Deduplicate shared `epochTai` values when joining requests. Inexact default bounds, non-increasing instants or missing data fail the whole request.
- Check `stateContext.track`, `sources` and `dailyEop`. Each OEM point carries `oemSample` with zero-based segment and window start, size and model provenance. One node indicates a direct sample. Without a declared or explicitly selected interpolation model, continuous sampling fails even if every grid point lands on a node.
- Legacy calls take only `name` and optional `minutes` and `step`, both in TAI minutes. They give ICRF positions from the scenario epoch in display units and omit a partial last step. See `stateContext.track.lastSampleMinutes` and `positionUnit`. Mixing modes fails.

**EOP source for computed results.** Replies of `satellite.state`, `object.state`, `object.subpoint`, `access.compute`, `report.generate` and `report.chart` carry `eopSource`: `provided` means the scenario has EOP set with `eop.set`; `zero_default` means Earth-rotation results use UT1-UTC = 0 and no polar motion (accuracy unverified). The `propagate.track` reply contains `points`, `stateContext` and `eopSource`, and the `ui.screenshot` reply carries `eopSource` too. Except for AER below, without EOP, `report.generate` content gains one line `EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)`: under the title in TXT, as a leading `# ` comment line in CSV; `report.chart` puts it in its title.

**Access intervals.** With `kind: "access"`, `report.generate` and `report.chart` take `fromMinutes` and `toMinutes` in signed TAI minutes from scenario epoch. Each omitted bound defaults to its scenario counterpart. Windows must be ordered, positive, non-overlapping and inside that span. Touching is allowed. Every positive window or gap must have distinct TAI nanosecond endpoints.

- To solve, pass `from`, `to` and any search options. Optionally set `expectedContextSha256` to the earlier `access.compute` value at `stateContext.access.contextSha256`. When also supplying `windows`, every original endpoint and its order must match the fresh solve. A digest or endpoint mismatch prevents publication. The native linked track report uses this path.
- With `windows` alone, no solve runs. Supply at most 10,000 entries each containing only `startMinutes` and `endMinutes` (aliases `start` and `end`). Omit the pair, constraints, step, mode and tolerance. Provenance and EOP remain unverified. The span defines the complement and cannot prove completeness.
- The authoritative `intervalSummary.accessNs`, `gapNs` and `spanNs` are decimal strings. Individual durations come from separately quantized endpoints. The table digest includes the exact totals and `access.interval.accumulate` input digest even for supplied intervals. Supplied windows still lack solve evidence. Refresh prior digests.
- Numeric report `samples` have one-based `window`, `startMinutes`, `endMinutes` and `durationMinutes`. CSV and TXT add a `# access-intervals-tai-v2` metadata line. Skip comment lines starting with `#` before parsing CSV. Both commands include `intervalSummary` with full range, epoch, `accessSeconds`, `gapCount`, `gapSeconds`, `source` and `tableSha256`. This fingerprint binds the version, epoch, span, source class, context digest (or null) and ordered numeric rows. It checks identity only.
- SVG and PNG share two lanes across the entire span. The upper lane shows windows and the lower lane their complement. Width must be 320–4096 and height 200–4096 pixels. Crowded ticks switch to TAI seconds from the start. The chart identifies its origin in TAI seconds and residual nanoseconds since 2000-01-01 00:00 UTC. SVG preserves subpixel widths and PNG fills occupied pixels. An empty solve allows a zero-row report and returns a chart error.

**Orbit state.** Pass `kind: "orbit"` with `target` to `report.generate` or `report.chart`. Optional `fromMinutes` and `toMinutes` are signed TAI minutes from epoch. The default is ten equal intervals. With `sampleSeconds`, index each step from the start and include the exact stop. If the last regular sample rounds to the stop nanosecond, keep only the stop. The minimum step is 1 ns. Limit the table to 10,000 rows. Reject unresolvable times, discontinuous coverage and access-only options.

- Each numeric report sample in `samples` has `minutes`, `positionKm` and `velocityKmS`. Both vectors follow geocentric ICRF X, Y, Z order. String cells in `rows` have variable decimal lengths. TXT and CSV with explicit cadence add `# orbit-icrf-v1` metadata after any zero EOP notice. The default grid retains the original header order.
- Both commands return `stateContext.sampleTai` and `stateContext.orbit`. The latter includes epoch, range, grid, step, units and context digest. The same sampling run keeps its digest when chart components change. The digest identifies inputs and grid. It cannot establish correctness.
- Orbit charts alone accept `series` as `position` (default) or `velocity`. Supply `path` and `format` (svg or png), width 320–4096 and height 200–4096 pixels. If minute labels repeat, the chart gives the precise TAI start and labels elapsed seconds. Element models requiring custom GM provenance still refuse chart export. See [checks](superpowers/plans/2026-12-21-mission-foundations.md#p2g-orbit-report-verification).

**Ground AER.** Use `kind: "aer"` with `report.generate` or `report.chart`. Supply an ordered `from` and `to`. Optional inputs include `fromMinutes`, `toMinutes`, access constraints, search mode, step and tolerance. The observer must be an Earth facility, surface target or their mounted sensor. Both commands recompute access and reject `target` and supplied `windows`. Use `expectedContextSha256` to check `stateContext.access.contextSha256`. That hash identifies access inputs only. Check epoch, algorithm and cadence separately in `stateContext.aer`.

- `sampleSeconds` defaults to 60 and must be finite and at least 10⁻⁹ seconds. Each window starts a fresh grid and retains its exact end. Geometry and rate samples keep both edges. If there is no interior grid point, the solver inserts the TAI midpoint or fails when it cannot distinguish all three instants. Check `stateContext.aer.minimumSamplesPerWindow` (3). The midpoint need not be a peak. The full table allows 10,000 rows. Indistinguishable times and budget overflow fail the request.
- Numeric reports return `samples` containing one-based `window`, TAI `minutes` from epoch, clockwise-from-north `azimuthDeg`, `elevationDeg` and `rangeKm`. Vertical azimuth is null or an empty cell. TXT and CSV use leading `#` lines for model and source metadata, with any zero EOP warning first. No windows yield an empty table. Use the raw samples for machine processing.
- Charts require `path`, `format` (svg or png), nonempty data, width 640–4096 and height 384–4096 pixels. The title includes EOP and accuracy status. Projection is geometric at one instant without refraction, light time or aberration. See [AER checks](superpowers/plans/2026-12-21-mission-foundations.md#p2f-aer-verification).

**Report dependencies.** An orbit report from `report.generate` or `report.chart` resolves its target at the first and last report time before any interior sample: a bound failure returns "report dependency unavailable at the {start|stop} bound (M min): ...", and a failure inside the range after both bounds passed returns "report dependency unavailable inside the interval at M min: ..."; both keep the cause text and no partial report is returned. The object inventory report resolves no states. With `kind=object` use `report.generate` for TXT or CSV. `report.chart` rejects this kind before writing.

**SPK spacecraft states.** Like `satellite.state`, `object.subpoint`, access and reports, `object.state` refuses SPK satellites and their sensors in every frame ("SPK mission state unavailable until coordinate-scale-aware source provenance is implemented"; "SPK sensor state …" for sensors). `origin` accepts only `geocentric`; `ssb` and `heliocentric` return `invalid_params` for every object. Raw kernel states come from `kernel.state`: parameters `target`, `center` (default 0) and `et` (TDB seconds); the reply has `x,y,z,vx,vy,vz` (TDB-rate velocity, `velocityTimeScale: TDB`), `coordinateConvention: unverified` and the kernels used.

**Kernel loading and verification.** `kernel.load` takes `path`, an optional `sha256` (64 hexadecimal digits) and an optional `expectedKind` (`spk` or `non-spk`). SPK and LSK require `sha256` and are verified against the same open file at load: without it the reply is "SPK requires an explicit SHA-256" / "LSK requires an explicit SHA-256", on a mismatch an integrity error, and the loaded kernels are unchanged. Text PCK, FK and meta-kernels take `sha256` optionally and must match when it is given; binary PCK and CK take none. `expectedKind: non-spk` refuses SPK content with the same "SPK requires an explicit SHA-256", which the GUI uses to point to the manual SPK fields; `expectedKind: spk` refuses non-SPK content. A meta-kernel is parsed, and the kernels it lists are not loaded. Every SPK the engine holds is verified; state queries, host provenance and segment listings refuse an SPK without a verified identity with "loaded SPK has no verified SHA-256" instead of reporting a source without one.

**Kernel set identity.** `kernel.list` accepts an optional boolean `summary`. When true, only kind, load origin, content digest and bytes appear per source. `priorityOrder` is `low-to-high`. `loadedKernelSetSha256` identifies the ordered sequence of kind, origin and content hash used by the engine's scene revision. The digest excludes paths. The default detailed response retains segment and local path information in the engine. `kernel.state` optionally accepts `expectedKernelSetSha256` as 64 hexadecimal digits. A mismatch fails with `stale_analysis` before SPK evaluation. Pinned success includes the matching digest and omits source paths. MCP filters local path fields for both commands in all modes.

**Input SPK axes.** Each SPK in detailed `kernel.list`, `kernel.state` → `kernels` and `kernel.trajectory` → `samples[].sources` reports `frame1Axes` (`icrf` or `j2000`). The field describes how input frame code 1 is interpreted, independently of the output ICRF axes, TDB time rate and `coordinateConvention`. See [coordinate systems](coordinate-systems.md#j2000-and-icrf-frame-bias).

**SPK trajectory (`kernel.trajectory`).** Parameters are `target`, an optional `center` (default 0), `startEt`, `stopEt` and `stepSeconds` (TDB seconds, at most 10000 samples). Every entry in `samples` carries `covered`: when `true` it has `x`, `y`, `z`, `vx`, `vy`, `vz` and `sources`; when `false` it has only `et`, meaning no SPK route exists at that time. When coverage has a hole between two covered samples (probed once between consecutive segment boundaries, at most 10000 probes), one `covered: false` entry is inserted inside it, and consumers must not join states across it; a continuous hand-off between kernels is not a hole. `gaps` counts the uncovered entries and `count` all entries. When every sample is uncovered the reply is "every sample from startEt to stopEt is outside the SPK state coverage". The DEBUG trace `engine::kernel_trajectory` records the NAIF ids, the time range, entries, gaps, probes and the outcome class, never paths.

**Analysis period.** `scenario.set` accepts the reference epoch and bounds in one operation. Choose a single pair below. A positive `duration` in TAI minutes can replace the corresponding stop. Explicit periods must be strictly increasing. Combining a stop and duration, mixing representations or duplicating duration or epoch aliases fails.

| Start | Stop | Input |
|---|---|---|
| `startUtc` | `stopUtc` | UTC text such as `2026-12-18T15:53:00Z`, up to nine fractional digits. Positive leaps require a matching table entry |
| `startTai` | `stopTai` | Exact `{seconds, nanoseconds}` object with continuous TAI seconds since 2000-01-01T00:00:00Z and nonnegative nanosecond remainder |
| `startMinutes` | `stopMinutes` | Signed TAI minutes from the resulting epoch, rounded to nanoseconds at the numeric interface |

Both the edit reply and `scenario.info` expose all three representations. UTC values are null when unavailable. TAI bounds are authoritative. If an explicit endpoint changes when converted to floating-point minutes and back, choose an epoch closer to the period. Errors preserve the scenario, cursor and history. An explicit edit seeks to the start. Undo and redo seek to the restored start when bounds change. Epoch-only edits preserve the absolute bounds and reset the cursor to zero. A duration alone still uses the current start and permits zero.

Playback marks belong to the session. “Use marks for analysis” prefills the editor. Only Save invokes `scenario.set`. Saved track definitions survive. Recompute and refresh digests after checking ephemeris and Earth orientation coverage. Period edits cannot extend source data.

**Central body and project-file version.** `body.set` (`body` or `centralBody`) and the `centralBody` of `scenario.set` accept any of the 32 typed bodies (catalogue ids, ignoring case and surrounding whitespace, such as `mars`, `titan`, `charon`); other names return `invalid_params` and leave the scenario unchanged. The display central body never changes `body`/`parentBody` in state replies. This build reads and writes only schema 14. It rejects earlier and later schemas without modifying the original or replacing the active project. Keep older files and open copies with a matching build. There is no automatic upgrade.

**Object identity in schema 14.** `object.list` and `object.info` return `objectId` for every object, `parentId` for sensors and `boresight.targetId` for tracking. Commands still accept names. `object.remove` returns `removedIds` in the same order as `removed`. `object.delete` returns `deletedId` for the requested object. Visibility is session-local and follows the ID through undo and redo.

Each native object stores a positive 32-bit unsigned ID. Only IDs encode links on disk. `lastObjectId` records the highest allocated value, including deleted and undone objects. Zero means no allocation so far. Exhaustion blocks new objects. Opening a different project or an earlier copy changes the identity scope. Refresh the list after replacing the scene. Never treat IDs as globally unique.

**OEM ephemeris import (`object.import.oem`, `oem.reverify`)**

- Supply a local `path` and optionally a `name` and expected `sha256`. The default name comes from OBJECT_NAME with a numeric suffix on collision. The importer reads regular UTF-8 files up to 8 MiB, hashes the original bytes and detects KVN or the unqualified XML subset by content. OEM 2.0 and 3.0 are supported. There are no downloads. Failure leaves the scenario intact. Success adds a satellite without changing scenario bounds.
- A segment with neither interpolation field supports only exact samples by default. An explicit `"missingInterpolation":{"method":"HERMITE","degree":3}` applies only to such segments. Partial declarations, unused selections and invalid degrees fail. See [OEM evaluation](coordinate-systems.md#ccsds-oem-evaluation) for other methods. The desktop file picker supplies no fallback.
- Replies include `object`, `path`, `sha256`, `integrity`, `sourceKind`, `center`, `timeSystem`, `frame`, `encoding`, `oemVersion`, `missingInterpolation`, `coverage`, `segments` and `warnings`. Each segment lists the input frame, state count, full and usable TAI bounds, method, degree, point count and `methodSource` (`file`, `user` or `samplesOnly`). Samples-only degree is null. Overall coverage may contain gaps.
- `object.info` returns `orbitType=oem` and source details without the directory. In `object.state`, `stateContext.sources[]` separates original `contentSha256` from policy-sensitive `inputSha256`. The `oemSample` evidence identifies the actual zero-based segment and first row, window size, model and user selection. Exact nodes have window size 1. Floating-point minute offsets may miss distant nanosecond epochs. Set `scenario.set` field `epoch` to exact TAI seconds and nanoseconds and query `minutes=0` in that case.
- Schema 14 references the canonical path, digest, coverage, segment count and optional policy. Each scenario allows 16 distinct identities. Open, undo, redo and `oem.reverify` recheck them. The latter reports `sources[].status` per satellite (`verified` or `unavailable` with a reason). Reverify after external changes. Missing sources do not fall back to another model. Project saves and report, chart and scene PNG exports refuse to replace referenced OEM inputs or matching copies.
- Continuous access, orbit reports, charts and tracks require a model and an unbroken domain over the requested interval. The check includes a sensor's tracking target. Errors distinguish `outside OEM coverage` from `no OEM data between segments`. A center-mounted sensor on an OEM spacecraft has its own `objectId`. The mount supplies `positionSourceId`, position, velocity, owner and interpolation evidence. `object.state` and orbit reports query location independently of pointing. Continuous operations check the mount's usable segments. Access also checks the tracked object. A grid of valid nodes cannot bridge an unsupported interval.

**GM binding status.** `gmBindings[].status` in `scenario.info` is `content matched; user-supplied source; revalidated before use`, `unverified: <reason>`, or, inside the GUI app while background verification has not finished, `pending background PCK verification`. A control channel started by the GUI app shares the GUI's background verification: until it completes, state, access and report requests for element satellites return the same pending error; TLE satellites are unaffected. The headless CLI and MCP verify synchronously on every request.

### standards.* and ai.* method contract

These two groups were introduced in apiVersion 2; standards.import and standards.search are read-only over the local
library, and ai.* is off by default, requires consent and only returns suggestions.

| Method | Parameter detail | Return detail | Semantics |
|---|---|---|---|
| standards.import | path (absolute, directory or single file); recursive (default true); limit (≤ 200 files and ≤ 512 MiB per call); tags | imported (indexed count); skipped ([{path, reason}]); errors; libraryVersion; durationMs | Read-only mount, original files untouched; scans return textLayer:"none" and are skipped; over-limit returns invalid_params suggesting batching |
| standards.list | type (pdf/text/xml/kvn/json); tags; limit (≤ 200, default 50); cursor | documents (docId, title, docNumber, version, format, bytes, pages, sha256, license, textLayer, importedAt); nextCursor; count | Metadata only, never body text |
| standards.search | query (≤ 512 characters); topK (≤ 20, default 8); filters (type/docNumber/version/license) | hits (docId, score, snippet ≤ 512 characters, page, version, sha256); tookMs | Local inverted index + BM25; no external send, no network |
| standards.get | documentId; includeText (default false); pageFrom/pageTo | document (metadata); chunks ([{page, text}], ≤ 64 KiB total); provenance | includeText must be explicit; text truncated per page and marked |
| standards.provenance | documentId or reportId | refs ([{documentId, docNumber, version, page, sha256, license}]) | Generate/verify citations; hash mismatch returns citation_missing, missing entry returns not_found |
| ai.status | none | enabled, consented, provider, endpointHost, model, usage (requestsToday, tokensMonth, costEstimate), limits, lastError | Never returns keys or full endpoint paths |
| ai.consent | enabled; provider; endpoint; model; scope (sceneSummary, librarySnippets, maxSnippets ≤ 8); confirm (must be true) | consent (granted, scope, since, provider, model) | Enable/revoke consent; never accepts keys; missing confirm returns invalid_params |
| ai.ask | question (1–4,000 characters); context (includeScene, documentIds ≤ 16, topK ≤ 8); maxTokens (≤ 2,000); requestId (client-generated, optional) | answer (≤ 32 KiB); citations ([{documentId, docNumber, version, page, sha256, title}]); suggestions ([{command, params, reason, citations}]); usage; degraded | Non-streaming; returns only answers and suggestions, never executes; without consent returns consent_required |
| ai.cancel | requestId | cancelled (boolean) | Cancel an ai.ask running on another connection; the ask then returns cancelled |

Rules: ai.ask suggestions are data only and the client must have the user confirm before executing them through
engine.execute; AI never writes the scenario, downloads or accesses other services. ai.ask without a configured key
or on network failure returns provider_offline, with data.localHits giving local search results for degraded display.
Keys live only in local settings (0600 or environment variable); no protocol method accepts, returns or echoes keys.

### knowledge.* / mathlib.* / skills.* method contract

These three groups are also pure additions in apiVersion 2 and are all **read-only**: they never write the scenario or
library, never regenerate the knowledge pack or skills and never trigger the network. They let agents read the system
before enabling AI.

| Method | Parameter detail | Return detail | Semantics |
|---|---|---|---|
| knowledge.status | none | knowledgeVersion, generatedAt, counts (commands/objects/skills/formulas/documents), consistent | consistent is false when it differs from the running binary version; reads still work but results are marked stale |
| knowledge.list | section (commands/objects/skills/formulas/docs); limit (≤ 200, default 50); cursor | entries (kind, id, title, version), nextCursor, count | Metadata only, no long text |
| knowledge.search | query (≤ 512 characters); section (optional); topK (≤ 50, default 10) | hits (kind, id, title, snippet ≤ 512 characters, version), stale | Knowledge-pack local index; no network, no external send |
| knowledge.get | kind (command/object/skill/formula/doc); id | entry (details, related links, version, stale) | Missing entry returns not_found; no implicit generation |
| mathlib.lookup | formulaId | formula (symbol, latex, inputs/outputs, units, assumptions, source, tests, usedBy, limits, version) | Read-only FormulaSpec; never executes formulas or computes numbers |
| mathlib.cite | formulaId or reportId | citations (formulaId, source, version) | Generate citation text; no source returns citation_missing, missing id returns not_found |
| skills.list | objectType (optional); limit (≤ 100); cursor | skills (id, version, objectType, commandCount), count | Read-only list |
| skills.get | skillId or objectType | skill (properties, commands, constraints, examples, docs, formulas), version | Read-only details; missing skill returns not_found |
| skills.validate | skillId (optional; all when omitted) | valid, drift ([{field, expected, actual}]), checkedAt | Read-only consistency check; drift is reported, never fixed |

Rules: AI's off-by-default and consent rules are unchanged; these methods need neither a key nor consent; their results
may feed an AI answer, but humans and CLI/MCP can call them identically when AI is off. Stale knowledge results must be
shown as a warning by clients and never treated as matching the current version.

## Request lifecycle and concurrency

The processing order of a request is fixed so clients can reason about it:

1. **Parse.** Read one line, decode UTF-8, parse JSON; a non-object or missing `method` returns `parse_error` or `invalid_request`.
2. **Authenticate.** Check `token`; failure returns `unauthorized` and closes the connection.
3. **Dispatch.** Look up `method` in the method table; unknown methods return `unknown_method` with a `message` pointing to `version` and `engine.commands`.
4. **Validate.** Validate types, ranges, units and exclusive fields against the method's parameter schema; unknown fields return `invalid_params` rather than guessing intent.
5. **Execute.** Call the engine; scenario-modifying commands complete under the engine's single-writer lock, read-only commands may run concurrently. A command either applies wholly or not at all, never leaving a half-updated state.
6. **Respond and audit.** Write `result` or `error`, then append the audit log; a failed response write (client gone) does not affect an already-completed command.

**Concurrency semantics.** Different connections never block each other; one connection is serial. Write commands in a
session execute in arrival order, so when two clients modify the same object simultaneously the later one sees the
state committed by the earlier one rather than merging against an old snapshot. Read-only methods (`ping`,
`version`, `scenario.info`, `project.inspect`) may run in parallel with write commands but read a consistent snapshot.

**Long tasks.** The V0.1.0 control channel has no asynchronous job interface or progress notifications: a request must
finish within 60 s, and timeout returns `timeout` and cancels. Long propagations, very large access sets and
high-resolution renders should use CLI scripts or headless MCP (no 60 s cap), or be split into smaller
`propagator.compute` segments. Asynchronous job queries and progress events are listed as a V0.2 protocol extension,
implemented by new methods without changing existing semantics.

**Disconnects.** When a client disconnects, computations in progress on that connection are cooperatively cancelled;
committed commands are not rolled back (command-level atomicity, not session transactions) and the scenario keeps the
last successful commit. After reconnecting, use `scenario.info` or `project.inspect` to confirm state before resending.

**Idempotency.** `ping`, `version`, `scenario.info`, `project.inspect`, `object.get` and `object.list` are read-only and
idempotent; write methods such as `object.create`, `scenario.save` and `report.export` are not, so retries must follow
the timeout `state` to avoid duplicate creation or overwriting.

### Current local analysis behavior (0.1.116)

These rules apply to direct calls to `propagate.track`, `access.compute`, `timeline.compute`, `report.preview`, `report.generate` and `report.chart`. They take precedence over the concurrency targets above.

- The native panels, control server and [MCP tasks](mcp.md#background-analysis-tasks) share one background slot when using the same engine. There is no queue. A second request receives `analysis_busy`. A connection processes requests in order. Another authenticated connection can query state or edit the scene.
- The job captures the scenario, kernels, EOP and validated inputs at submission. It runs the original command and stages files outside the lock. Publication requires the same session and revision. Changes yield `stale_analysis`. Validation and computation errors retain `command_failed`. Worker faults yield `analysis_worker`.
- Keep the request stream open until the reply. The worker checks a 60 s budget before every state or host provenance evaluation and probes the connection every 256 calls. It checks both before publication. Observed EOF (including a peer write shutdown) or a connection fault inhibits publication and produces `analysis_cancelled` on the server. Exceeding the budget produces `timeout`. A single evaluation, disk operation or encoding pass can run beyond the budget until the next check. Unread pipelined bytes can delay detection of EOF. A disconnected client may never receive the error reply.
- CSV, TXT, SVG and PNG exports use a temporary file in the destination directory. Publication compares destination existence, file type, length and timestamps with submission. Changes prevent publication. New destinations require hard link support. Existing writable regular files are replaced by rename. External replacements with identical metadata or races after the final check may escape detection. Replacement changes file identity and may change permissions or hard link relationships. Unpublished files are cleaned up on drop where possible. Disconnecting cannot roll back a published file. Inspect the destination before retrying.
- A connection's `id` correlates replies only. Reconnecting neither replays results nor retries a request. Ordinary CLI and MCP calls remain synchronous. Persistent jobs, cross-process recovery and remote services remain future work.

## Examples

The examples use `<token>` for the value read from the token file; every actual request is one JSON line with no
embedded newline.

**1. Create a scenario.** Request:

```json
{"id": 1, "token": "<token>", "method": "scenario.new", "params": {"name": "demo", "epoch": "2026-11-08T00:00:00Z", "start": "2026-11-08T00:00:00Z", "stop": "2026-11-09T00:00:00Z", "step": 60}}
```

Response:

```json
{"id": 1, "result": {"scenario": {"name": "demo", "centralBody": "Earth", "start": "2026-11-08T00:00:00.000Z", "stop": "2026-11-09T00:00:00.000Z", "step": 60.0, "objectCount": 0}}}
```

**2. Create a satellite (TLE).** Request:

```json
{"id": 2, "token": "<token>", "method": "object.create", "params": {"type": "satellite", "name": "Sat1", "props": {"propagator": "SGP4", "tle": ["1 25544U 98067A   26200.50000000  .00016717  00000-0  30777-3 0  9993", "2 25544  51.6400 208.9163 0006700  30.0000 330.0000 15.49800000400000"]}}}
```

Response:

```json
{"id": 2, "result": {"object": {"path": "Scenario/Sat1", "type": "satellite", "id": "6f1c2a90-3f5a-4a3f-9a0e-1b2c3d4e5f60", "props": {"propagator": "SGP4", "epoch": "2026-07-19T12:00:00.000Z", "tleChecksum": "valid"}}}}
```

**3. Compute access in the built-in demo.** With `scenario.demo` loaded, search five minutes inside the historical scenario.

```json
{"id":3,"token":"<token>","method":"access.compute","params":{"from":"Goldstone","to":"ISS (ZARYA)","constraints":[{"type":"minElevation","minElevationDeg":10}],"startMinutes":1950,"stopMinutes":1955,"stepSeconds":300,"toleranceSeconds":0.05,"searchMode":"adaptive"}}
```

For this TLE with zero EOP, `access-v2` reports one window. Check `windows[0].startMinutes` and `windows[0].endMinutes`. Both event edges reference constraint 0. The fixed mode has no interior grid sample and returns zero windows.

**4. Screenshot.** Request:

```json
{"id": 4, "token": "<token>", "method": "ui.screenshot", "params": {"path": "C:/tmp/stkcraft-3d.png", "format": "png"}}
```

Response:

```json
{"id": 4, "result": {"path": "C:/tmp/stkcraft-3d.png", "width": 1600, "height": 900, "bytes": 842113}}
```

**5. Full picture in one call.** Request:

```json
{"id": 5, "token": "<token>", "method": "project.inspect", "params": {"includeView": true}}
```

Response (excerpt):

```json
{"id": 5, "result": {"scenario": {"name": "demo", "dirty": true, "start": "2026-11-08T00:00:00.000Z", "stop": "2026-11-09T00:00:00.000Z"}, "objectTree": [{"path": "Scenario/Sat1", "type": "satellite", "children": []}, {"path": "Scenario/Facility1", "type": "facility", "children": []}], "accesses": [{"id": "acc-0001", "from": "Scenario/Facility1", "to": "Scenario/Sat1", "intervalCount": 5}], "warnings": []}}
```

Error example (parameter out of range):

```json
{"id": 6, "error": {"code": "invalid_params", "message": "params.constraints.minElevationDeg: expected number in [-90, 90], got 100", "data": {"param": "minElevationDeg", "expected": "[-90, 90]", "got": 100}}}
```

**6. Import material and search.** Request:

```json
{"id": 7, "token": "<token>", "method": "standards.import", "params": {"path": "/home/user/standards", "recursive": true, "tags": ["ccsds"]}}
```

Response:

```json
{"id": 7, "result": {"imported": 42, "skipped": [{"path": "scan.pdf", "reason": "no-text-layer"}], "errors": [], "libraryVersion": 3, "durationMs": 5140}}
```

```json
{"id": 8, "token": "<token>", "method": "standards.search", "params": {"query": "502.0-B-3 ephemeris message", "topK": 3}}
```

```json
{"id": 8, "result": {"hits": [{"docId": "doc-0007", "score": 12.4, "snippet": "OEM ...", "page": 41, "version": "3", "sha256": "ab12cd34ef56"}], "tookMs": 23}}
```

**7. AI status, consent and asking.** Request:

```json
{"id": 9, "token": "<token>", "method": "ai.status", "params": {}}
```

```json
{"id": 9, "result": {"enabled": false, "consented": false, "provider": "deepseek", "model": "deepseek-chat", "usage": {"requestsToday": 0, "tokensMonth": 0, "costEstimate": 0}, "lastError": null}}
```

```json
{"id": 10, "token": "<token>", "method": "ai.consent", "params": {"enabled": true, "provider": "deepseek", "endpoint": "https://api.deepseek.com", "model": "deepseek-chat", "scope": {"sceneSummary": true, "librarySnippets": true, "maxSnippets": 8}, "confirm": true}}
```

```json
{"id": 10, "result": {"consent": {"granted": true, "scope": {"sceneSummary": true, "librarySnippets": true, "maxSnippets": 8}, "since": "2026-11-08T05:00:00Z", "provider": "deepseek", "model": "deepseek-chat"}}}
```

```json
{"id": 11, "token": "<token>", "method": "ai.ask", "params": {"requestId": "q-11", "question": "Which time system do OEM time tags use?", "context": {"includeScene": false, "topK": 4}, "maxTokens": 800}}
```

Response (excerpt; suggestions are not executed):

```json
{"id": 11, "result": {"answer": "OEM uses CCSDS time codes...", "citations": [{"documentId": "doc-0007", "docNumber": "502.0-B-3", "version": "3", "page": 41, "sha256": "ab12cd34ef56", "title": "Orbit Data Messages"}], "suggestions": [{"command": "report.export", "params": {"type": "orbit", "format": "csv"}, "reason": "export the ephemeris as a table for checking", "citations": ["doc-0007"]}], "usage": {"promptTokens": 2100, "completionTokens": 180, "costEstimate": 0.0021}, "degraded": null}}
```

**8. Cancel a question.** Another connection may send:

```json
{"id": 12, "token": "<token>", "method": "ai.cancel", "params": {"requestId": "q-11"}}
```

```json
{"id": 12, "result": {"cancelled": true}}
```

**9. Read the knowledge pack.** Request:

```json
{"id": 13, "token": "<token>", "method": "knowledge.status", "params": {}}
```

```json
{"id": 13, "result": {"knowledgeVersion": "2026.11.1", "generatedAt": "2026-11-08T04:00:00Z", "counts": {"commands": 96, "objects": 12, "skills": 12, "formulas": 148, "documents": 244}, "consistent": true}}
```

```json
{"id": 14, "token": "<token>", "method": "knowledge.search", "params": {"query": "satellite attitude", "section": "skills", "topK": 5}}
```

```json
{"id": 14, "result": {"hits": [{"kind": "skill", "id": "satellite", "title": "Satellite skill", "snippet": "properties: attitude ...", "version": "1"}], "stale": false}}
```

**10. Look up a formula source.** Request:

```json
{"id": 15, "token": "<token>", "method": "mathlib.lookup", "params": {"formulaId": "astro.sgp4.initl"}}
```

```json
{"id": 15, "result": {"formula": {"id": "astro.sgp4.initl", "symbol": "n0 = sqrt(mu/a^3)", "source": "Vallado 2006, §...", "tests": ["sgp4-test-set"], "usedBy": ["astro"], "version": "1"}}}
```

```json
{"id": 16, "token": "<token>", "method": "mathlib.cite", "params": {"formulaId": "astro.sgp4.initl"}}
```

```json
{"id": 16, "result": {"citations": [{"formulaId": "astro.sgp4.initl", "source": "Vallado 2006, §...", "version": "1"}]}}
```

**11. Look up a skill by object.** Request:

```json
{"id": 17, "token": "<token>", "method": "skills.get", "params": {"objectType": "Satellite"}}
```

```json
{"id": 17, "result": {"skill": {"id": "satellite", "version": "1", "objectType": "Satellite", "commands": ["object.create", "propagate.compute"], "formulas": ["astro.sgp4.initl"]}, "version": "1"}}
```

```json
{"id": 18, "token": "<token>", "method": "skills.validate", "params": {"skillId": "satellite"}}
```

```json
{"id": 18, "result": {"valid": true, "drift": [], "checkedAt": "2026-11-08T05:10:00Z"}}
```

## Version negotiation and backward compatibility

- `apiVersion` is an integer; for STKCraft with library, AI, knowledge and formula methods it is **2** (previously 1); the application version (semver) and the protocol version are independent, UI/command iteration never changes `apiVersion`, and only protocol semantics changes raise the major version.
- Client startup flow: connect → read token → call `version` → check that `apiVersion` is supported → call other methods. Requests may carry a `protocol` field for the client's expected version; the server accepts **1 and 2**, treating omissions as 2. A `protocol: 1` client can call all old methods with unchanged behaviour, but calling the v2 additions `standards.*`, `ai.*`, `knowledge.*`, `mathlib.*` and `skills.*` returns `unsupported_protocol` (suggesting an upgrade), preventing old clients from assuming capabilities exist.
- **Backward compatibility:** v1 → v2 only adds methods, result fields and error codes, without changing existing parameters or return types; v1 clients that declare `protocol: 1` are unaffected. The new error codes (`consent_required`, `provider_offline`, `rate_limited`, `citation_missing`) require clients to treat unknown codes as displayable errors rather than assertion failures.
- **Only additive changes within 1.x:** new methods, new optional parameters (with defaults), new result fields and new error codes (clients must treat unknown codes as displayable errors rather than assertion failures); deleting or renaming methods, changing existing parameter semantics, making optional parameters required and changing existing result field types are forbidden.
- The server validates request parameters strictly: unknown parameters return `invalid_params`, so new client parameters fail explicitly on old servers rather than being silently ignored.
- Deprecation policy: methods or parameters are marked in `version`'s `deprecated` list and keep working throughout 1.x; removal happens only in 2.0 and is recorded in the revision history of [architecture.md](architecture.md) and this document.
- Clients may use the `capabilities` returned by `version` (`scenario`, `object`, `propagate`, `access`, `report`, `time`, `ui`, `project`, `standards`, `ai`, `knowledge`, `mathlib`, `skills`) to decide server abilities and whether to degrade a workflow.

## Security

**Threat model.** The control channel faces other user processes on the same machine, clients mistakenly exposed to a
LAN, and malicious local programs. It does not face remote network attacks, because it is not on the network.

- **Loopback only.** The listen address is hard-coded to `127.0.0.1`; there is no `--control-host`, no `0.0.0.0` option and no port-forwarding support. Cross-machine driving requires a new channel and a new security review — this is an explicit design refusal.
- **Per-request token.** As in "Authentication", a missing or wrong token returns `unauthorized` and closes the connection; the token rotates every start, lives only in an owner-readable file and is never written to logs or responses. There is no "disable authentication" switch.
- **File permissions are the boundary.** Other local users cannot read the token file and therefore cannot call the channel; the app relies on operating-system file permissions rather than on usernames. Pointing `STKCRAFT_CONFIG_DIR` at a shared directory exposes the token — the documentation warns about this explicitly.
- **Resource limits.** Connection count, queue depth, line length, response size, execution timeout and idle timeout all have limits (see "Transport"), preventing one client from dragging down the UI or exhausting memory; over-limit returns `busy` or `limit_exceeded` without crashing.
- **Input validation.** Parameters pass strict command-schema validation; numbers are checked for finiteness and range; object paths for depth and existence; file-path parameters **are not restricted to a directory** in V0.1.0 (the app runs with user permissions), which is a recorded gap (listed in [gaps.md](gaps.md)), not a security promise.
- **Audit.** Every request writes one audit-log line (time, method, id, result code, duration) without tokens or parameter contents; logs are in the settings directory, append-only, capped at 10 MiB, rotated 3 times.
- **AI and the library.** The control channel never transmits API keys; ai.consent records only the send scope, while keys live only in local settings/environment variables; ai.ask without consent returns consent_required, and without a key or network returns provider_offline with local results; logs never contain prompts or answer bodies. The library is mounted read-only, so imports/searches never modify user files.
- **Shared boundary with MCP/CLI.** MCP bridge mode shares tokens and permissions with the control channel; headless MCP listens on no network; the CLI offers no network service. See [mcp.md](mcp.md) and [cli.md](cli.md).

## Relationship to MCP and CLI

| Channel | Implementation | Authentication | Session | Typical use |
|---|---|---|---|---|
| Control channel | This document, TCP JSON-lines | Session token | Running application or headless session | Drive an open desktop application; screenshot to verify the UI |
| CLI | `stkcraft-cli`, in-process call | None (process boundary) | New per invocation | Batch work, CI, scripts |
| MCP | `stkcraft-cli mcp`, stdio JSON-RPC | Bridge mode reuses the control token; headless has none | Headless session or bridged application | Agent tool calls |
| UI | Menus/shortcuts/command line | In-process | Running application | Human operation |

The three are not three implementations: the CLI and MCP ultimately call the `engine` command registry, and the
control channel's `engine.execute` is the same entry point. They differ only in transport, authentication and
lifecycle. Therefore the same command has identical parameter schema, `enabled` decisions and result structure across
all three channels, and tests cover all three with the same cases.

## Revision history
| Date | Change | Summary |
|---|---|---|
| 2026-12-22 | minor | Document native managed kernel selection, source order and query checks. |
| 2026-12-22 | minor | Describe directed concurrent access, repeated filter tracks and query identity. |
| 2026-12-22 | minor | Describe cancellable native analysis tasks and the shared track worker. |
| 2026-12-22 | minor | Document interval Cartesian states and legacy track behavior. |
| 2026-12-22 | minor | Align scenario commands, period bounds, cursor and playback marks. |
| 2026-12-22 | minor | Document range-rate constraints, track filters, sign and search limitations. |
| 2026-12-22 | minor | Distinguish inertial and Earth-fixed velocity constraints at nadir |
| 2026-12-22 | minor | Identify sensor axes and rectangular aperture semantics |
| 2026-12-22 | minor | Cover OEM sensor mounts, trajectory provenance and MCP permissions |
| 2026-12-22 | minor | Describe adaptive elevation turns and the three-point minimum per AER pass |
| 2026-12-21 | major | Document schema 14, object IDs, link fields, version rejection, SPK input axes, state identity, supplied windows and access events, OEM source identity and interpolation choices, local analysis concurrency, file publication, timeline views, ground AER and orbit sampling |
| 2026-11-08 | minor | Added read-only knowledge.* (status/list/search/get), mathlib.* (lookup/cite) and skills.* (list/get/validate) methods and examples; capabilities gains three groups; apiVersion stays 2 (purely additive, v1/v2 compatible) |
| 2026-11-08 | minor | Added standards.* (import/list/search/get/provenance) and ai.* (status/consent/ask/cancel) methods, 4 error codes and examples; apiVersion raised to 2 with v1 compatibility explained; security gains AI/library rules |
| 2026-11-08 | major | Initial version: control-channel transport, token authentication, message format, error codes, V0.1.0 method table, examples, version negotiation, security and relationship to MCP/CLI |
