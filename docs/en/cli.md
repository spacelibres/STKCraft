> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-12-29 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft command line (CLI)

## Text planetary constants · 0.1.131

Use `stkcraft-cli mcp --read-only --text-pck <file> --text-pck-sha256 <digest>`. Repeat the two options in increasing priority order. Each digest must come from an independently reviewed manifest. Missing pairs, wrong type or mismatched content prevent the session from starting. Each file needs a standalone KPL/PCK header and a data block. The host rejects incremental assignments and enforces a 16 MiB file limit. The [read-only command](mcp.md) reports GM and radii with separate provenance. Loading a file does not bind GM to an orbit.

## Native CK pointing · 0.1.129

Run `stkcraft-cli pointing` for one query or `stkcraft-cli mcp --read-only` for a session. In both cases the host must supply `--ck SHA256:PATH --sclk SHA256:PATH --spacecraft ID --instrument ID --frame ID`. Each selector uses the independent digest of that original file. TDT clocks also require `--clock-lsk SHA256:PATH`. Omit it for TDB. The limits are 32 MiB for CK and 1 MiB per text kernel. File selection is local to the host.

Choose exactly one time input. For continuous ticks pass `--encoded-ticks TICKS` or `encodedTicks`. For TDB seconds past J2000 pass `--request-et-tdb-seconds ET` or `requestEtTdbSeconds`. The latter follows [SCE2C](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/sce2c_c.html) and preserves fractional ticks. Angular velocity is optional via `--require-rates` or `requireRates`. In MCP verify `kernel.list` → `pointingSource` first. Supply its `sha256` as `expectedSourceSha256` in `kernel.pointing`. Without a host selection the tool is absent.

Only the ET input allows `--max-et-offset-seconds` or `maxEtOffsetSeconds`, default zero. Both the clock round trip and the hit must be within this absolute limit of the original request. The comparison uses exact finite binary64 values. `toleranceTicks` remains an independent search radius. An exceeded limit fails the request. Never silently relax either limit.

Read `clockEtTdbSeconds` for the forward conversion of `encodedTicks`. `clockRoundTripSeconds` and `etOffsetSeconds` are signed differences from the requested ET, the first for the clock, the second for the hit. Reported differences can round. A miss retains clock results but has null `etOffsetSeconds` and `etTdbSeconds`. The v2 source pin is unchanged.

For replay, send `replayParams` unchanged as the arguments of `kernel.pointing` through Rust or MCP. Keep all binary64 digits, the source digest, axes, rates, tolerance and original time input. An ET replay retains its offset budget. A different source is rejected. The parameters confer no access and contain no host paths.

Always keep `expectedResultSha256` from `replayParams`. On the CLI repeat the same arguments with `--expected-result-sha256 HEX`. An initial query needs no result pin. The pin binds the normalized source, original time domain and limits, returned time mapping, selected tick, matrix, rate and missing values. It grants no access. A changed request or result returns `stale_analysis` without a new attitude. Stop on mismatch. Do not remove the digest or relax limits. The native GeoCalc 0.2.18 CK6 reader may retain a rounded clock rate after crossing a gap. A different query order can change angular velocity even with the same source and matched tick.

A tick request also returns `tickProjection`, including on a miss. Its `etTdbSeconds` refers to the requested tick. The top-level `etTdbSeconds` belongs to the selected sample. `roundTripTicks` is the continuous inverse of the projection or null when unavailable. `ticksPreserved` requires an available inverse numerically equal to the original tick. A changed tick can still select the same sample. Never infer coverage from this diagnostic. In Rust use `CkSnapshot::pointing_at_ticks`.

[CKGP](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ckgp_c.html) and [CKGPAV](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ckgpav_c.html) describe the direction and rate conventions. Query continuous spacecraft ticks. A hit reports [TDB seconds past J2000](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/sct2e_c.html), the matrix mapping reference components to instrument components and, on request, angular velocity in reference axes in rad/s. A miss returns `found=false`. A clock, frame or validation error fails the query. The older `kernel.orientation` instrument mode accepts legacy fixtures only. Its type-3 rate is now null.

An optional `--tolerance-ticks` (`toleranceTicks`) specifies a finite, nonnegative radius in encoded ticks. Keep zero for an exact query. Tolerance may favor a higher-priority segment over a closer sample. `--output-frame` (`outputFrame`) defaults to the bound frame. A change requires one native inertial frame and an output among built-in IDs 1–21. The matrix maps output-frame components to instrument components. Rates are expressed in output axes.

Preserve the original continuous count when replaying a tick request. Conversion to a binary64 ET and back can round across a CK boundary. A zero ET limit does not recover discarded tick precision.

`encodedTicks` is the request. Read `matchedTicks` for the actual attitude and its ET. `tickOffset` equals matched minus requested ticks. The closed `windowTicks` uses rounded binary64 endpoints. If the exact distance exceeds the radius, even when the displayed difference equals it, `deltaExceedsTolerance` is true. Reject flagged results if the application requires the difference test. A miss has null match, offset, boundary flag, ET, matrix and rate. Renew pre-0.1.126 pins from `kernel.list`.

## Local compute capabilities · 0.1.116

`stkcraft-cli info --compute` emits one JSON object. Inspect `protocolVersion`, `softwareVersion`, limits and each command's `effect`, `task` and `inputSchema`. This describes a trusted local Rust client. Use MCP `tools/list` for session permissions. Plain `info` retains text output. `run` waits for each command in order. Report exports use the shared staging and publication checks. See [local task semantics](runtime-and-data-services.md#6-shared-client-and-transport).

## Native kernel selection · 0.1.116

`mcp`, `run`, `report`, `render` and `kernel` accept the pair `--kernels <directory> --kernel-focus <body-id>`. These options are opt-in. Omitting both preserves existing CLI behavior. The focus selects required files, independently of the scenario's central body. For example, `stkcraft-cli kernel --kernels kernels/naif --kernel-focus earth --list` verifies the planetary base and time model, then lists the local sources. See [resource loading](resource-loading.md) and [MCP](mcp.md).

## Implemented project rendering · 0.1.116

Use `stkcraft-cli render --project` at a chosen instant and check the PNG Earth orientation record against read-only MCP `eop.at`.

```text
stkcraft-cli render --project mission.stkcraft --eop-file finals2000A.all --minutes 4 --out epoch.png
```

Substitute a real project, original snapshot and unused destination. Explicitly supply the matching snapshot for a pinned project. Its saved prediction policy applies. Omit `--eop-file` for constant or zero-default projects. Omitting `--project` renders the built-in sample. The default time is zero elapsed TAI minutes from the project epoch. Native 3D rendering requires a GPU adapter. Each output dimension must be between 1 and 8192 pixels.

For an IERS CIO mission, pass `--iers-cio-dir` together with `--eop-file` on render and report. See [MCP](mcp.md) for exact input digests. Only a trusted local host may change the policy via `eop.load` with `rotationModel` set to `iers2010-5.2abd-v1` or `p03-meeus4-gast-v1`. Omitting the option preserves the saved model. Replacing a pinned policy requires `replace: true`. Setting a manual constant with `eop.set` clears daily inputs and selects P03. Recompute results after a change.

In project mode the last line on success is JSON. Compare it with the PNG `STKCraft.EOP` text chunk and the corresponding [MCP point query](mcp.md#check-a-scene-image). Missing daily data, digest mismatch, forbidden predictions, times outside coverage and unresolved visible objects at that instant prevent export. Existing destinations are refused to protect the project, source files and hard links.

## Design baseline

`stkcraft-cli` is STKCraft's headless command line: it opens no window and executes the same command registry as the
desktop application directly in-process, for scripts, CI, batch computation and agent calls. This is a V0.1.0 design
baseline, not implemented code; all behaviour, limits and exit codes are `target`. The control channel is in
[control-protocol.md](control-protocol.md), MCP in [mcp.md](mcp.md), and the command model in
[architecture.md](architecture.md#commands-and-automation).

The CLI and the desktop application share the engine, formats and numerical implementation, so the same scenario gives
the same results on both; they differ only in session lifetime and output form.

## Installation and invocation

`stkcraft-cli` is installed with the desktop installer and is not released separately:

| Platform | Default location |
|---|---|
| Windows | `%LOCALAPPDATA%/Programs/STKCraft/stkcraft-cli.exe` (under Program Files for all-user installs), not on PATH |
| macOS | Ships with the desktop application, or a standalone `stkcraft-cli-<version>-macos-<arch>.zip` asset |
| Linux (deb/rpm/AppImage) | `/usr/bin/stkcraft-cli`, on PATH |
| FreeBSD | Same layout as Linux (port/pkg or official archive) |

Invocation forms:

```text
stkcraft-cli <command> [options]
stkcraft-cli help [command]
stkcraft-cli --version
```

Global options (may appear before or after the command):

| Option | Effect |
|---|---|
| `--project PATH` | Open an existing `.stkcraft` as the session starting point; for `run` and the desktop control channel this is equivalent to `scenario.open` |
| `--save` | Save back to the `--project` path at the end (atomic write) |
| `--save-as PATH` | Save as a new path at the end |
| `--json` | Machine-readable output: one JSON line per result, no human summary |
| `--quiet` | Print only results and errors, no progress or notices |
| `--log-level error/warn/info/debug` | Log level, default `warn`; logs go to stderr only |
| `--data-dir DIR` | Override the user data directory (for isolated tests; does not affect the control token in settings) |
| `--config-dir DIR` | Override the settings directory (e.g. point the CLI at a temporary config directory) |

Rules: all options may appear before or after the command name; unknown commands, unknown options and missing required
parameters always exit with code 2 and print usage hints to stderr. `stkcraft-cli help`, `--help` and `-h` print the
reference and exit 0.

## Execution model

Every `stkcraft-cli` invocation creates a new headless session: the same type as a desktop session but without UI
subscribers, and it does not share memory with a running desktop instance. The CLI therefore does not depend on the
application being open and does not "continue from last time" — to continue state, pass `--project` explicitly.

- **Session lifetime.** Open or create a scenario → execute commands/scripts → optionally save → exit. On failure, the effects of completed commands remain in memory but are not written automatically; `--save` is an explicit action and the CLI never saves automatically in the background.
- **File lock.** With `--save`/`--save-as` overwriting `--project`, the CLI holds an OS file lock next to the project file from before reading until exit: a second concurrent CLI waits and explains on stderr, then continues from the content saved by the first, avoiding overwrites. The lock is released by the OS on crash and stale lock files are harmless. The desktop application and MCP sessions do not participate in this lock (they hold the scenario in their own process), so never save the same file from the CLI and the desktop simultaneously.
- **Environment variables.** `STKCRAFT_CONFIG_DIR` (settings, including MCP audit logs and the control token), `STKCRAFT_DATA_DIR` (user data: star-catalogue cache, EOP override tables) and `STKCRAFT_LOG` (log level, equivalent to `--log-level`). Explicit command-line options take precedence over environment variables.
- **Reproducibility.** The same project file, command and application version give the same numerical results; timestamps, durations and random ids are the only non-deterministic fields in output. This makes the CLI suitable for golden comparisons in CI.
- **Resource budget.** The CLI does not apply the control channel's 60 s per-request timeout but is bound by memory and input caps (object count, sample count, render size); over-limit fails with `limit_exceeded` and exit code 5. Ctrl-C triggers cooperative cancellation: the current command is cancelled, partial files removed and exit code 130 returned.
- **Threads and determinism.** Propagation and access may use multiple threads, but results are independent of thread count; `--threads N` affects speed only (default: available cores, capped at 64).

## Command table

| Command | Purpose | Main parameters and flags | Output |
|---|---|---|---|
| `run` | Run a script or headless session commands | `--script FILE` (`-` for stdin), `--keep-going`, `--export PATH`, `--control PORT`, `--stop-on-warning` | One JSON line per command (`--json`) or human summary |
| `info` | Read scenario/file summary | `--json`, `--detailed`, `--tree-depth N` | Scenario name, epoch, time range, object count, access count, schema/EOP versions |
| `new` | Create an empty scenario | `--output PATH`, `--name`, `--central-body`, `--epoch`, `--start`, `--stop`, `--step` | New file path and summary |
| `export` | Export ephemeris/tables | `--project PATH`, `--object PATH`, `--format oem/csv/tle`, `--output PATH`, `--start`, `--stop`, `--step`, `--frame` | Output path, byte count, sample count |
| `report` | Generate reports and charts | `--scenario PATH`, `--kind object/orbit/access/aer`, `--target`, `--from`, `--to`, `--constraints-json`, `--search-mode`, `--step-seconds`, `--tolerance-seconds`, `--expected-context-sha256`, `--sample-seconds`, `--format txt/csv`, `--chart svg/png`, `--series position/velocity`, `--out PATH` | Report text or file status |
| `convert` | Format conversion | `--input PATH`, `--output PATH`, `--to stkcraft/oem/csv/tle`, `--name`, `--allow-experimental` | Output path and conversion summary |
| `mcp` | Start the MCP server | `--project PATH` or `--bridge HOST:PORT`, `--token-file PATH`, `--read-only` | JSON-RPC on stdio; logs on stderr |
| `version` | Version and capabilities | `--json` | Application version, apiVersion, schemaVersion, EOP/leap-second table versions, build target |
| `knowledge` | Knowledge-pack search/read | `search QUERY`, `get KIND ID`, `status`; `--section`, `--top-k`, `--json` | Pack version, entries, hits (read-only, no network) |
| `mathlib` | Formula registry lookup and citation | `lookup FORMULA_ID`, `cite FORMULA_ID`; `--json` | FormulaSpec and source citation (read-only) |
| `skills` | Object skills list/details/validation | `list`, `get OBJECT_TYPE`, `validate [SKILL_ID]`; `--json` | Skill list, details, consistency check (read-only) |

### run

`run` is the CLI core: it opens (or creates) a headless session, executes the script line by line, then optionally
saves.

- `--script FILE` and `--script -` are mutually exclusive; without a script, stdin is read. Script format is in the next section.
- By default the first failing command stops execution with a failure; `--keep-going` continues subsequent lines but the final exit code is still 1 if any line failed (failed lines are listed in the result).
- `--export PATH` is a shortcut for `ui.render`: after the script, render the final frame of the current scenario as PNG to that path; an explicit `ui.render` in the script is equivalent.
- `--control PORT` opens the control channel on the headless session (same protocol, same token rules, see [control-protocol.md](control-protocol.md)) for "no window but drivable" debugging.
- Each command result is one JSON line: `{"line": 3, "command": "object.create", "ok": true, "result": {...}}`; failures have `ok: false` with `error: {code, message}`. Human mode prints equivalent summaries and errors.
- `--save` / `--save-as` save atomically after the script succeeds (or partially succeeds under `--keep-going`); a save failure returns 1 and never silently drops modifications.

### info

`stkcraft-cli info mission.stkcraft` reads the file and prints a summary: scenario name, epoch, start/stop, step, unit
system, object tree (per `--tree-depth`, default 2), access object list, report definitions, `schemaVersion`, EOP
version, leap-second table version, and warnings produced during reading (e.g. fields skipped by experimental `.sc`
import). `--json` outputs the same structure as `scenario.info` for scripts. `--detailed` adds per-object orbit/
propagator summaries and the interval count of the last access result (without recomputation).

### new

`stkcraft-cli new --output base.stkcraft --name demo --epoch 2026-11-08T00:00:00Z --start 2026-11-08T00:00:00Z --stop 2026-11-09T00:00:00Z --step 60`
creates the minimal openable scenario file: one Scenario, an empty object tree and the default view. When time
parameters are omitted, 24 hours from the epoch with a 60 s step; `--central-body` defaults to Earth, and V0.1.0
supports Earth, Moon and planet names. An existing output is refused by default; `--overwrite` explicitly allows atomic
replacement.

### export

Export one object's ephemeris or tables:

- `--format oem` writes CCSDS OEM (the field subset of public specification 502.0-B-3); `--format csv` writes CSV with its own column definition (time, position, velocity, frame); `--format tle` is available only when the object is propagated from a TLE and the time lies inside the TLE validity window, otherwise it returns `unsupported`.
- `--start`, `--stop` and `--step` default to the scenario time range and step; `--step` must be positive and the sample count may not exceed 5,000,000 (over-limit returns `limit_exceeded`).
- `--frame` defaults to ICRF; OEM output also states the coordinate frame and time system so independent tools can parse it.
- Output failure (disk full, permissions, missing path) returns `io_error` and exit code 1 and deletes partial files.

### report

Use `--scenario` to load a project. Omitting it loads the built-in sample. Omitted `--start-minutes` or `--stop-minutes` use the corresponding analysis bounds. Times are signed TAI minutes from the scenario epoch. Use `--out` for a file. Text reports can also go to standard output.

- `--kind orbit --target NAME` gives geocentric ICRF position and velocity. The default is ten equal intervals. Set `--sample-seconds` for fixed steps plus the exact stop. The limit is 10,000 rows. Use `--chart svg` or `--chart png` with `--series position` (default) or `--series velocity` for the three components. Supply `--out`, width 320–4096 and height 200–4096 pixels.
- Use `--from` and `--to` for the ordered pair in `--kind access` and `--kind aer`. AER observes from Earth sites or their mounted sensors. It includes both endpoints and samples each window every 60 seconds by default. Set `--sample-seconds` to change this independently of the access search.
- For either report set `--step-seconds`, `--tolerance-seconds`, `--search-mode adaptive|fixed` and `--constraints-json` (the `access.compute` array, up to 64 KiB). Use `--expected-context-sha256` to require an existing access context digest. Changed inputs or unavailable endpoint sources prevent export. Access windows and gaps use separate lanes across the whole span. Start, end and duration columns use TAI minutes. The panel shows duration in seconds.
- Use `--kind object` for the inventory. It supports text and CSV only and rejects `--chart`. Both `--format txt` and `--format csv` write UTF-8. Skip initial `#` metadata when reading CSV. See [control protocol](control-protocol.md) for provenance limitations.

### convert

`convert` handles "file to file" conversion without entering interaction:

- `--to stkcraft`: import TLE (2LE/3LE), OEM or CSV ephemeris as a new scenario; TLE creates a Satellite bound to SGP4, OEM/CSV creates a Satellite with sampled ephemeris bound to the interpolation propagator. `--name` sets the object name, defaulting to the filename.
- `--to oem` / `--to csv`: export from the scenario (equivalent to the corresponding `export` format).
- `--to tle`: round-trip write-back only for TLE-sourced objects; no element-to-TLE fitting (not done in V0.1.0).
- `.sc` input is an experimental read-only conversion: `--allow-experimental` is mandatory, failures return `unsupported` with a reason and never panic; on success the recognisable objects, time range and view are imported into a new scenario, and unrecognised fields are listed in the result `warnings`.

### standards

`standards` maintains the local read-only standards library (default `~/.stkcraft/standards/`, overridable with
`--data-dir`; the project-level directory is set by configuration). It mounts read-only; import/indexing never modify
user files.

| Subcommand | Parameters | Behaviour and output |
|---|---|---|
| `standards import PATH` | `--recursive` (on by default), `--tags T` (repeatable), `--limit N` (≤ 200 files per call) | Compute SHA-256, extract text (PDF text layer only; scans report "no text layer" and are skipped), write metadata and index; output imported/skipped/errors |
| `standards list` | `--type pdf/text/xml/kvn/json`, `--limit N`, `--cursor C` | Metadata list (docId, title, document number, version, SHA-256, licence flag, page count) |
| `standards search QUERY` | `--top-k N` (≤ 20), `--type`, `--doc-number`, `--version` | Local inverted index + BM25 hits (docId, score, snippet, page, sha256); no hits exits 0 with an empty result |
| `standards index` | `--rebuild`, `--verify` | Rebuild the index or verify hashes; `--verify` reports each hash mismatch and exits 1 |

Exit codes: 0 success; 3 file unreadable; 4 format/platform unsupported; 5 batch size over limit; partial skips are not
failures (listed in the result), while an index-write failure is 1.

### ai

`ai` is the command-line entry of the AI assistant. AI is **off by default**; `ai ask` requires `ai consent --enable
--yes` first and a local key. The key is read only from the environment variable `STKCRAFT_AI_API_KEY` or the settings
file; the CLI also supports `--key-stdin` to read it from stdin (never in argv, never in shell history), and no log or
output ever echoes the key.

| Subcommand | Parameters | Behaviour and output |
|---|---|---|
| `ai status` | `--json` | enabled/consented/provider/model/usage/limits/lastError; never shows the key |
| `ai consent` | `--enable`/`--disable`, `--provider deepseek`, `--endpoint URL`, `--model NAME`, `--scope scene,library`, `--yes`, `--key-stdin` | Write/revoke consent; the first time requires `--yes` to confirm the send scope; never accepts keys in argv |
| `ai ask QUESTION` | `--include-scene`, `--doc ID` (repeatable, ≤ 16), `--top-k N`, `--max-tokens N`, `--json` | Output answer, citations (document number/version/page/SHA-256), suggestions (command suggestions, **never executed**) and usage; non-interactive, non-streaming |

No key / offline / no consent: `ai ask` exits 6, stderr explains why, and the `--json` output's `localHits` gives local
search results for human reference; `standards` and all numerical commands are unaffected. Suggested commands can only
be copied by the user into `run` or confirmed in the UI; the CLI never executes suggestions automatically.

### knowledge

`knowledge` reads the system knowledge pack (versioned JSON generated by the knowledge crate); it needs no AI and no
network, and is entirely read-only.

| Subcommand | Parameters | Output |
|---|---|---|
| `knowledge status` | `--json` | knowledgeVersion, generatedAt, counts (commands/objects/skills/formulas/documents), consistent |
| `knowledge search QUERY` | `--section commands/objects/skills/formulas/docs`, `--top-k N` (≤ 50) | Hit list (kind, id, title, snippet, version); no hits exits 0 with an empty result |
| `knowledge get KIND ID` | kind is command/object/skill/formula/doc; ID is the corresponding id | Entry details, related links and version; missing exits 3 |

Exit codes: 0 success (including empty results); 3 entry missing; 5 over limit; a pack/binary version mismatch prints a
stale warning but still exits 0 (data readable for reference only).

### mathlib

`mathlib` read-only queries FormulaSpecs; it never executes formulas or computes numbers.

| Subcommand | Parameters | Output |
|---|---|---|
| `mathlib lookup FORMULA_ID` | `--json` | symbol/LaTeX, inputs/outputs, units, assumptions, source, tests, usedBy, limits, version |
| `mathlib cite FORMULA_ID` | `--json` | Citation text (formulaId + source + version) ready for reports |

Exit codes: 0 success; 3 formulaId missing; 1 formula exists but lacks a source (citation_missing, a consistency
defect); 5 over limit.

### skills

`skills` read-only lists object skills, details and consistency checks; validation only reports drift and never
regenerates.

| Subcommand | Parameters | Output |
|---|---|---|
| `skills list` | `--object-type T`, `--limit N`, `--json` | Skill list (id, version, objectType, commandCount) |
| `skills get OBJECT_TYPE` | `--json` | Property schema, commands, constraints, examples, document references, related formulas |
| `skills validate [SKILL_ID]` | all when omitted | valid, drift (field diff), checkedAt; drift exits 1 |

Exit codes: 0 success; 1 validation found drift; 3 objectType/skill missing; 5 over limit. Works with AI off.

### mcp / version

Full `mcp` behaviour, tools and resources are in [mcp.md](mcp.md); the CLI only handles process lifetime, stdio transport
and the `--bridge` connection (bridge mode reads the control-channel token file automatically, or `--token-file`
explicitly). `version` prints the application version, protocol `apiVersion`, file `schemaVersion`, EOP and leap-second
table versions, build target (OS/arch) and whether the WASM backend is enabled; with `--json` the fields are fixed for
script compatibility checks.

## Script input format

Scripts are UTF-8 text executed line by line:

- Empty lines and whitespace-only lines are no-ops.
- Lines starting with `#` are comments; an in-line `#` starts a comment only at line start or after whitespace, otherwise it is part of the value (e.g. the colour `#ff8800`).
- Every other line is one command: first the command id (matching ids returned by `engine.commands`), then zero or more `key=value` parameters separated by whitespace.
- `value` is parsed as JSON: `10`, `1.5`, `true`, `null`, `"text"`, `[1,2]`, `{"tai":0}` are all valid; on parse failure it is treated as an unquoted string (wrap in double quotes when it contains spaces).
- Dotted keys nest objects: `sampling.stepSec=30` is equivalent to `{"sampling":{"stepSec":30}}`; a repeated key in the same object takes the later value.
- Multi-line commands, variables, loops and conditionals are unsupported; use multiple scripts or an external script generator. A script is capped at 100,000 lines, 64 KiB per line and 16 MiB per file; over-limit fails with `limit_exceeded`.

Example script (`build.txt`):

```text
# create a scenario with a ground station and a satellite
scenario.new name="demo" epoch="2026-11-08T00:00:00Z" stop="2026-11-09T00:00:00Z" step=60
object.create type=facility name=GroundStation props.latitudeDeg=51.5 props.longitudeDeg=-0.1
object.create type=satellite name=Sat1 props.propagator=SGP4 props.tle=["1 25544U 98067A   26200.50000000  .00016717  00000-0  30777-3 0  9993","2 25544  51.6400 208.9163 0006700  30.0000 330.0000 15.49800000400000"]
access.compute from="Scenario/GroundStation" to="Scenario/Sat1" constraints.minElevationDeg=10
report.export type=access format=csv path="access.csv"
```

Execution and output:

```text
$ stkcraft-cli run --script build.txt --save-as demo.stkcraft --json
{"line":1,"command":"scenario.new","ok":true,"result":{"scenario":"demo"}}
{"line":2,"command":"object.create","ok":true,"result":{"path":"Scenario/GroundStation"}}
...
```

Error behaviour: by default execution stops at the first `ok: false` line with exit code 1; `--keep-going` continues
and summarises failed lines at the end. Scripts may call `scenario.save`, but the global `--save`/`--save-as` is
recommended so save timing and failure handling are uniform.

## Exit codes

| Exit code | Meaning | Typical cause |
|---:|---|---|
| 0 | Success | Command completed, or `--help`/`version` printed normally |
| 1 | Run failure | Command returned `error`, save failed, report/export failed, a script line failed |
| 2 | Usage error | Unknown command/option, missing required parameter, wrong parameter type, mutually exclusive options |
| 3 | Input unreadable | Missing file, no permission, not a valid `.stkcraft`/TLE/OEM/CSV |
| 4 | Unsupported | Format/feature/platform unsupported (e.g. `--format tle` for a non-TLE object, `.sc` without `--allow-experimental`) |
| 5 | Over limit | Sample count, script lines, render size, etc. exceed limits |
| 130 | Interrupted | User Ctrl-C or SIGINT; already-written files stay atomic and no partial files remain |

stdout carries results only (one JSON object per line under `--json`); diagnostics, warnings and progress go to stderr.
So `stkcraft-cli ... | jq` or `| head` is safe: when the reader closes early the CLI stops writing stdout but completes
the command and saving, and the exit code still reflects the real result; other stdout write errors count as failures.
Warnings do not change the exit code unless `--stop-on-warning` is given.

## Output and diagnostics

Output has three paths: stdout is the result, stderr is diagnostics, the exit code is the conclusion. All three are
stable and scripts can rely on the latter two alone.

- **Human mode.** By default a summary goes to stdout (e.g. output path, byte count and sample count after export), while progress and warnings go to stderr; `--quiet` keeps only results and errors.
- **JSON mode.** With `--json`, stdout carries one JSON object per line: in script mode each line corresponds to a command (`line`, `command`, `ok`, `result` or `error`), while single-command mode gives one result object. JSON fields match the same command's `result` on the control channel/MCP, so one script set is reusable across channels.
- **Error format.** Every error carries the error code, command and line number (in script mode) plus actionable information, e.g. `io_error: cannot write C:/tmp/a.oem: access denied` or `invalid_params: params.step: expected positive number, got 0`. Parameter errors are reported before command execution and leave no half-updated state.
- **Warnings.** Warnings do not change the exit code, including: schema migration, EOP extrapolation, fields skipped by `.sc` import, CPU rendering fallback. `--stop-on-warning` upgrades warnings to a failure (exit code 1) for data-fidelity-sensitive gates; `--quiet` does not suppress warnings.
- **Pipeline safety.** A reader closing stdout early (e.g. `| head`) does not interrupt ongoing computation and saving; the CLI stops writing stdout but finishes the work, and the exit code still reflects the real result. Other stdout write errors are handled as `io_error` and return 1.
- **Logs.** `--log-level` controls stderr log verbosity; logs go to stderr only, never polluting stdout and never writing into project files. MCP-mode request logs follow the audit rules in [mcp.md](mcp.md).

## Examples

**1. TLE → scenario.** Convert a TLE into an openable project:

```sh
stkcraft-cli convert --input gps-ops.tle --output gps.stkcraft --to stkcraft --name "GPS IIF-2"
stkcraft-cli info gps.stkcraft --json
```

**2. Orbit report and velocity chart.** Both commands use the same 24-hour grid. The project must contain an object named ISS with state coverage for this interval.

```sh
stkcraft-cli report --scenario mission.stkcraft \
  --kind orbit --target ISS --start-minutes 0 --stop-minutes 1440 \
  --sample-seconds 60 --format csv --out orbit.csv

stkcraft-cli report --scenario mission.stkcraft \
  --kind orbit --target ISS --start-minutes 0 --stop-minutes 1440 \
  --sample-seconds 60 --chart svg --series velocity --out velocity.svg
```

**2a. Access windows and gaps.** The project must contain GODL and ISS. For the matching table replace the last line with `--format csv --out godl.csv`.

```sh
stkcraft-cli report --scenario mission.stkcraft \
  --kind access --from GODL --to ISS --start-minutes 0 --stop-minutes 1440 \
  --constraints-json '["los"]' --search-mode adaptive \
  --step-seconds 5 --tolerance-seconds 0.1 \
  --chart svg --width 960 --height 300 --out godl.svg
```

**3. Export OEM.** Write 24 hours of satellite ephemeris as CCSDS OEM for other tools:

```sh
stkcraft-cli export --project gps.stkcraft --object Scenario/GPS-IIF-2 \
  --format oem --start 2026-11-08T00:00:00Z --stop 2026-11-09T00:00:00Z \
  --step 60 --frame ICRF --output gps-iif-2.oem
```

**4. Headless PNG render.** Render the 3D view without opening a window:

```sh
stkcraft-cli run --project gps.stkcraft \
  --script render.txt --export shot.png --json
# render.txt:
# ui.render width=1920 height=1080 time="2026-11-08T06:00:00Z" background=dark
```

`--export shot.png` is equivalent to executing `ui.render path=shot.png` at the end of the script; without a GPU it
automatically falls back to simplified CPU rendering with `fallback: "cpu"` in the result.

**5. Batch script + save.** Create a scenario from scratch, add objects, compute access and export a report in one run:

```sh
stkcraft-cli new --output base.stkcraft --epoch 2026-11-08T00:00:00Z --stop 2026-11-09T00:00:00Z --step 60
stkcraft-cli run --project base.stkcraft --script build.txt --save --json
```

**6. Version and file check.** Confirm protocol and file compatibility before a script starts:

```sh
stkcraft-cli version --json
stkcraft-cli info mission.stkcraft --detailed
```

**7. Library import and search.** Ingest local standards material and search it (read-only, no network):

```sh
stkcraft-cli standards import ~/standards --tags ccsds --json
stkcraft-cli standards search "502.0-B-3 ephemeris" --top-k 3 --json
```

**8. AI status and question.** Check status, agree on the send scope, then ask (suggested commands are never executed):

```sh
stkcraft-cli ai status --json
stkcraft-cli ai consent --enable --provider deepseek --model deepseek-chat --scope scene,library --yes --key-stdin < key.txt
stkcraft-cli ai ask "Which time system do OEM time tags use?" --top-k 4 --json
```

Without a key, consent or network, `ai ask` exits 6 and the result gives `localHits` from local search; `standards` and
numerical commands are unaffected.

**9. Look up a formula source by id.** No AI needed; read the local formula registry directly:

```sh
stkcraft-cli mathlib lookup astro.sgp4.initl --json
stkcraft-cli mathlib cite astro.sgp4.initl
```

**10. Look up a skill by object.** Inspect an object's properties/commands/formulas and validate skill vs CommandSpec
consistency:

```sh
stkcraft-cli skills get Satellite --json
stkcraft-cli skills validate satellite
```

**11. Search the knowledge pack.** Without enabling AI:

```sh
stkcraft-cli knowledge status --json
stkcraft-cli knowledge search "attitude" --section skills --top-k 5
```

Knowledge-pack and formula/skill queries are all read-only; stale results warn about a version mismatch but never affect
numerical computation.

## Relationship to the control channel and MCP

| Comparison | CLI | Control channel | MCP |
|---|---|---|---|
| Process | A new process per invocation | Running application or headless session | CLI subprocess, stdio |
| Authentication | None (process boundary) | Per-request token | Bridge reuses the token; headless has none |
| Lifetime | Exits when the command ends | Persists while the application runs | Persists for the session |
| Output | Result/stdout or JSON lines | JSON lines | JSON-RPC results |
| Suited to | Batch work, CI, manual inspection | Driving an open application, screenshot verification | Agent tool calls, interactive loops |

All three share the same command registry: a CLI script line is the text form of `engine.execute`'s
`{"command","params"}`, and after parameter parsing they are fully equivalent. Therefore the same command has identical
parameter schema, `enabled` decisions and result fields in the UI, CLI, control channel and MCP. The CLI offers no
network service; when "no window but drivable by another process" is needed, use `run --control PORT` or `mcp`
directly.

## WASM and restricted-platform differences

- **No WASM CLI.** Browsers have no process concept; the Web build provides only the UI and limited headless computation, and export goes through browser downloads rather than local paths.
- **No GPU environment.** `run --export` and `ui.render` fall back to CPU rendering (wireframe and icons) with `fallback: "cpu"` in the result; 3D textures are not guaranteed pixel-identical to GPU rendering, and reports and numbers are unaffected.
- **No display/headless sessions.** Linux servers and CI need no X11/Wayland; `ui.screenshot` returns `unsupported` in headless sessions, so use `ui.render`.
- **FreeBSD.** Same commands and file layout as Linux; desktop-window dependencies are provided by the platform layer and the CLI computation path is unaffected.
- **Read-only filesystem.** Any write operation (save, export, report) returns `io_error` and exit code 1; read-only commands such as `info` and `version` work normally.
- **Restricted directories.** The CLI runs with the caller's permissions and does not restrict write directories; this is a known V0.1.0 gap (listed in [gaps.md](gaps.md)), not a security boundary.
- **Library and AI.** The CLI is desktop-only (the Web build has no CLI); library paths and AI settings are consistent across the four desktop platforms and the library may live on read-only media; without a key or network `ai` exits 6 while other commands work normally.

## Revision history
| Date | Change | Summary |
|---|---|---|
| 2026-12-22 | minor | Describe the local compute client, command discovery and shared admission limits. |
| 2026-12-29 | minor | Add CK output axes, returned clock and tolerance diagnostics. |
| 2026-12-29 | minor | Add host-bound native CK queries and missing rate semantics. |
| 2026-12-22 | minor | Document native managed kernel selection, source order and query checks. |
| 2026-12-22 | minor | Check the displayed Earth orientation across project rendering, PNG and MCP |
| 2026-12-21 | minor | Document current report arguments, orbit sampling, position and velocity charts and AER |
| 2026-11-08 | minor | Added knowledge (search/get/status), mathlib (lookup/cite) and skills (list/get/validate) subcommands and examples; all read-only and usable without AI |
| 2026-11-08 | minor | Added standards (import/list/search/index) and ai (status/ask/consent) subcommands, exit code 6 and no-key/offline behaviour |
| 2026-11-08 | major | Initial version: CLI installation and invocation, command table, script format, exit codes, examples, relationship to the control channel and MCP, WASM/restricted-platform differences |
