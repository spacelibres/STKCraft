# Function trace coverage plan

> 2026-11-10 · In progress, not complete. The Function diagnostics rule in `AGENTS.md` is mandatory for new functions.

A text search found about 2,373 function definitions, including tests, traits, const functions and conditional code. This is not an accurate production-function count or evidence of coverage. A Rust-syntax-aware, configuration-aware inventory must distinguish executable production functions, const/logger functions that cannot directly write records, verified functions and gaps.

Implementation order:

1. Create a shared injectable diagnostic interface independent of the engine for lower-layer time, frames, ephemeris and astrodynamics, preserving dependency layers and WASM.
2. Generate a syntax-aware inventory and verifiable coverage gate. A function name or outer snapshot alone does not prove input/output coverage.
3. Migrate time, kernels/ephemerides, frames, propagation, scenario and access first, then formats, rendering, automation, UI and the remaining runtime code. Specify units, time scales, frames and source identities; redact secrets, paths, AI text and user data.
4. Verify success, failure, DEBUG disabled, concurrency and rotation for each path; run workspace, WASM and actual application log checks. New functions follow the mandatory `AGENTS.md` rule.

Implemented: `Engine::spice_et` logs TAI input, LSK digest and ET result/error category; `cmd_kernel_state` logs selected numeric inputs and outputs. Do not mark other functions complete.
