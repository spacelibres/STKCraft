> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft control protocol (Control Protocol)

This document defines the **local control channel** of the STKCraft desktop application and headless sessions:
JSON lines over TCP that invoke the same command registry, used by agents, scripts and external tools to drive the
application. This is a V0.1.0 design baseline, not implemented code; all behaviour, limits and error codes are
`target`. Overall architecture is in [architecture.md](architecture.md), the command line in [cli.md](cli.md), and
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
| `scenario.new` | `name`, `centralBody`, `epoch`, `start`, `stop`, `step`, `units` | `scenario` | New scenario; programmatic calls replace the current scenario directly and clear the undo stack |
| `scenario.open` | `path` | `scenario`, `warnings` | Open `.stkcraft`; a higher schema or corruption returns `io_error` or `unsupported` |
| `scenario.save` | `path` (current path when omitted) | `path`, `savedAtTai`, `bytes` | Atomic save; no open scenario returns `not_found` |
| `scenario.info` | `depth` (object-tree expansion depth, default 2) | `scenario`, `objects`, `dirty`, `time`, `units` | Scenario summary without per-point ephemeris |
| `object.create` | `type`, `name`, `parent`, `props` | `object` | Type limited to V0.1.0 object types; duplicate names return `conflict` |
| `object.list` | `parent`, `type`, `recursive`, `limit` | `objects`, `count` | List; `limit` defaults to 1,000 and caps at 10,000 |
| `object.get` | `path` | `object` | Includes properties, graphics properties and lifetime; missing path returns `not_found` |
| `object.set` | `path`, `props` | `object` | Partial update; omitted fields kept; validation failure applies nothing |
| `object.delete` | `path`, `cascade` (default false) | `deleted`, `removedObjects` | With children and `cascade=false` returns `conflict` |
| `propagator.compute` | `object`, `propagator`, `start`, `stop`, `step`, `forces` | `ephemeris` (frame, time range, sample array), `metadata` | Headless computation; results are read-only and never written into the scenario automatically |
| `access.compute` | `from`, `to`, `constraints`, `start`, `stop`, `sampling` | `access` (id, intervals, total duration), `metadata` | Interval boundary accuracy is in [architecture.md](architecture.md#access); a dependency failing inside the interval gives "access dependency unavailable inside the interval at M min" and no windows |
| `report.compute` | `type` (`object`/`orbit`/`access`), `target`, `accessId`, `format` | `report` (id, columns, rows, rowCount) | Build a table in memory; writes no file |
| `report.export` | `reportId` or `type` parameters, `format` (`txt`/`csv`), `path` | `path`, `format`, `bytes` | Write a file; failure leaves no half-product |
| `time.set` | `tai`, `utc` or `scenarioSeconds` (one of), `step` | `time` (TAI, UTC, scenario seconds) | Jump time; outside the scenario range returns `invalid_params` |
| `time.step` | `seconds` (may be negative) | `time` | Step; uses the scenario step by default |
| `time.play` | `rate` (default 1.0, range 0.01–1000) | `time`, `playing` | Start/resume playback |
| `time.pause` | none | `time`, `playing` | Pause; time stays unchanged |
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

**EOP source.** Replies of `satellite.state`, `object.state`, `object.subpoint`, `access.compute`, `report.generate` and `report.chart` carry `eopSource`: `provided` means the scenario has EOP set with `eop.set`; `zero_default` means Earth-rotation results use UT1-UTC = 0 and no polar motion (accuracy unverified). The `propagate.track` reply is `{"points": [...], "eopSource": ...}` (it used to be an array), and the `ui.screenshot` reply carries `eopSource` too. Without EOP, `report.generate` content gains one line `EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)`: under the title in TXT, as a leading `# ` comment line in CSV; `report.chart` puts it in its title.

**Report dependencies.** An orbit report from `report.generate` or `report.chart` resolves its target at the first and last report time before any interior sample: a bound failure returns "report dependency unavailable at the {start|stop} bound (M min): ...", and a failure inside the range after both bounds passed returns "report dependency unavailable inside the interval at M min: ..."; both keep the cause text and no partial report is returned. The object inventory report resolves no states.

**SPK spacecraft states.** Like `satellite.state`, `object.subpoint`, access and reports, `object.state` refuses SPK satellites and their sensors in every frame ("SPK mission state unavailable until coordinate-scale-aware source provenance is implemented"; "SPK sensor state …" for sensors). `origin` accepts only `geocentric`; `ssb` and `heliocentric` return `invalid_params` for every object. Raw kernel states come from `kernel.state`: parameters `target`, `center` (default 0) and `et` (TDB seconds); the reply has `x,y,z,vx,vy,vz` (TDB-rate velocity, `velocityTimeScale: TDB`), `coordinateConvention: unverified` and the kernels used.

**Kernel loading and verification.** `kernel.load` takes `path`, an optional `sha256` (64 hexadecimal digits) and an optional `expectedKind` (`spk` or `non-spk`). SPK and LSK require `sha256` and are verified against the same open file at load: without it the reply is "SPK requires an explicit SHA-256" / "LSK requires an explicit SHA-256", on a mismatch an integrity error, and the loaded kernels are unchanged. Text PCK, FK and meta-kernels take `sha256` optionally and must match when it is given; binary PCK and CK take none. `expectedKind: non-spk` refuses SPK content with the same "SPK requires an explicit SHA-256", which the GUI uses to point to the manual SPK fields; `expectedKind: spk` refuses non-SPK content. A meta-kernel is parsed, and the kernels it lists are not loaded. Every SPK the engine holds is verified; state queries, host provenance and segment listings refuse an SPK without a verified identity with "loaded SPK has no verified SHA-256" instead of reporting a source without one.

**SPK trajectory (`kernel.trajectory`).** Parameters are `target`, an optional `center` (default 0), `startEt`, `stopEt` and `stepSeconds` (TDB seconds, at most 10000 samples). Every entry in `samples` carries `covered`: when `true` it has `x`, `y`, `z`, `vx`, `vy`, `vz` and `sources`; when `false` it has only `et`, meaning no SPK route exists at that time. When coverage has a hole between two covered samples (probed once between consecutive segment boundaries, at most 10000 probes), one `covered: false` entry is inserted inside it, and consumers must not join states across it; a continuous hand-off between kernels is not a hole. `gaps` counts the uncovered entries and `count` all entries. When every sample is uncovered the reply is "every sample from startEt to stopEt is outside the SPK state coverage". The DEBUG trace `engine::kernel_trajectory` records the NAIF ids, the time range, entries, gaps, probes and the outcome class, never paths.

**Central body and project-file version.** `body.set` (`body` or `centralBody`) and the `centralBody` of `scenario.set` accept any of the 32 typed bodies (catalogue ids, ignoring case and surrounding whitespace, such as `mars`, `titan`, `charon`); other names return `invalid_params` and leave the scenario unchanged. The display central body never changes `body`/`parentBody` in state replies. Project files are schema 13: schema 13 loads directly, and schemas 12 and 11 are migrated on load (a schema 11 central body must be earth, sun or moon, otherwise the file is corrupt; neither may contain an OEM orbit source), without modifying the file; saving always writes schema 13, which older versions of the program cannot open. Other versions are refused.

**OEM ephemeris import (`object.import.oem`, `oem.reverify`).** `object.import.oem` takes `path` (required), `name` (optional; defaults to the OEM OBJECT_NAME, with `-2`, `-3`, ... appended when it is taken) and `sha256` (optional; when given, the file content must match it). The file is read-only, at most 8 MiB, UTF-8 text, and must be computable under the "CCSDS OEM evaluation" rules of the coordinate-systems document; otherwise the result is `invalid_params` and the scenario is unchanged. On success one satellite is added to the current scenario and the scenario time span is not changed; the project file records only the canonical path, SHA-256, useable coverage (TAI) and segment count, never the file content. The reply has `object`, `path`, `sha256`, `integrity` (`content-matched`), `sourceKind`, `center`, `timeSystem`, `frame` (`ICRF`), `segments` (method, degree, points, source frame, data lines), `coverage` (`startTai`/`stopTai` and `startUtc`/`stopUtc`) and `warnings`. Opening a project reads each OEM file once and checks its SHA-256; when a file is missing or changed, that satellite's states, reports and access return an `OEM file unavailable` error and no other orbit model is used. `oem.reverify` reads the files again and reports `sources[].status` per satellite (`verified`, or `unavailable` with a reason). An OEM satellite has states only inside its useable coverage: states outside it, and report or access requests whose interval leaves it, return an `outside OEM coverage` error that names the window in UTC; a time inside the coverage but between two segments returns a `no OEM data between segments` error that names both ends of the gap and the whole coverage in UTC. OEM satellites have no orbit period: the 2D ground track and the 3D orbit path show their whole useable coverage within the scenario span (evenly sampled, at least 10 s apart, at most 2,001 points, fixed while time animates), break wherever there is no data and draw nothing outside the coverage, with a note when a track has gaps or lies outside the scenario span; and sensors on OEM satellites are not supported yet. In `object.info`, `orbitType` is `oem` and the `oem` field gives only the file name, SHA-256, segment count and coverage.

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

**3. Compute access.** Request:

```json
{"id": 3, "token": "<token>", "method": "access.compute", "params": {"from": "Scenario/Facility1", "to": "Scenario/Sat1", "constraints": {"minElevationDeg": 10, "maxRangeKm": 2500}, "start": "2026-11-08T00:00:00Z", "stop": "2026-11-09T00:00:00Z", "sampling": {"stepSec": 30, "eventToleranceMs": 1}}}
```

Response:

```json
{"id": 3, "result": {"access": {"id": "acc-0001", "intervalCount": 5, "totalDurationSec": 1873.42, "intervals": [{"start": "2026-11-08T01:12:03.219Z", "stop": "2026-11-08T01:18:41.007Z"}, {"start": "2026-11-08T02:48:55.640Z", "stop": "2026-11-08T02:56:12.888Z"}]}, "metadata": {"frame": "ICRF", "constraintSet": "elevation+range", "eopVersion": "2026-10", "solver": "adaptive+brent"}}}
```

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
| 2026-11-08 | minor | Added read-only knowledge.* (status/list/search/get), mathlib.* (lookup/cite) and skills.* (list/get/validate) methods and examples; capabilities gains three groups; apiVersion stays 2 (purely additive, v1/v2 compatible) |
| 2026-11-08 | minor | Added standards.* (import/list/search/get/provenance) and ai.* (status/consent/ask/cancel) methods, 4 error codes and examples; apiVersion raised to 2 with v1 compatibility explained; security gains AI/library rules |
| 2026-11-08 | major | Initial version: control-channel transport, token authentication, message format, error codes, V0.1.0 method table, examples, version negotiation, security and relationship to MCP/CLI |
