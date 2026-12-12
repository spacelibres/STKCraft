# Function trace coverage plan

> 2026-11-10 · In progress, not complete. The Function diagnostics rule in `AGENTS.md` is mandatory for new functions.

A text search found about 2,373 function definitions, including tests, traits, const functions and conditional code. This is not an accurate production-function count or evidence of coverage. A Rust-syntax-aware, configuration-aware inventory must distinguish executable production functions, const/logger functions that cannot directly write records, verified functions and gaps.

Implementation order:

1. Create a shared injectable diagnostic interface independent of the engine for lower-layer time, frames, ephemeris and astrodynamics, preserving dependency layers and WASM.
2. Generate a syntax-aware inventory and verifiable coverage gate. A function name or outer snapshot alone does not prove input/output coverage.
3. Migrate time, kernels/ephemerides, frames, propagation, scenario and access first, then formats, rendering, automation, UI and the remaining runtime code. Specify units, time scales, frames and source identities; redact secrets, paths, AI text and user data.
4. Verify success, failure, DEBUG disabled, concurrency and rotation for each path; run workspace, WASM and actual application log checks. New functions follow the mandatory `AGENTS.md` rule.

Implemented: `Engine::spice_et` logs TAI input, LSK digest and ET result/error category; `cmd_kernel_state` logs selected numeric inputs and outputs; `Scenario::time_at` logs scenario-relative minutes, the scenario epoch and the resulting TAI epoch or error category. Do not mark other functions complete.

Step 1 interface (0.1.59): the L0 crate `stkcraft-trace` provides `function_result(name, fields)` and a per-thread `Sink` installed with `install`. It performs no I/O, evaluates fields only when DEBUG is enabled, ignores re-entrant calls, and keeps at most 16 records per function per installed scope, reporting the remainder once as `function.suppressed`. `Engine::execute` installs the session log for the duration of each command. Limits: calls outside a command (for example interactive frame rendering) and work on other threads are not traced until a sink is installed there.
