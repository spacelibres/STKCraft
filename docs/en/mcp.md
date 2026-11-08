> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft MCP server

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
| MCP version | Supports `2025-06-18`, also accepts `2025-03-26`; `initialize` negotiates and falls back to the nearest supported version |
| Message limits | Request 8 MiB, response 64 MiB; over-limit returns JSON-RPC `-32603` and logs to stderr |
| Lifecycle | `initialize` → `notifications/initialized` → normal requests; `shutdown` → `exit` |
| Capabilities | `tools` (`listChanged: false`), `resources` (`subscribe: false`); no sampling, roots, prompts or elicitation |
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
| `formulaId` | string | yes | Dot-separated formula id, e.g. `astro.sgp4.initl` |

Returns: `formula` (symbol, latex, inputs/outputs, units, assumptions, source, tests, usedBy, limits, version). Read-only
registry; never executes formulas or computes numbers. Example:

```json
{"name":"stkcraft_mathlib_lookup","arguments":{"formulaId":"astro.sgp4.initl"}}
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
| 2026-11-08 | minor | Added six read-only knowledge tools (`stkcraft_knowledge_search/get`, `mathlib_lookup/cite`, `skill_list/get`) and three resources; all `openWorldHint=false`, side-effect free and usable with AI off |
| 2026-11-08 | minor | Added seven library/AI tools (`stkcraft_standards_*`, `stkcraft_ai_ask/status`), library and AI resources, consent-first and off-by-default rules, apiVersion 2 |
| 2026-11-08 | major | Initial version: MCP transport and versioning, 7 tools, resources, example session, security and permissions, relationship to CLI/control channel |
