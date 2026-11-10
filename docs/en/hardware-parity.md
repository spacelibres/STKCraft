# Performance and hardware parity (hardware-parity)

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This document records STKCraft's performance baselines, platform matrix and rendering requirements, the hardware part of the parity assessment. Performance is one of ten dimensions (weight 5%, V0.1.0 target 25%, see [target-app-parity.md](target-app-parity.md)); localization and release definitions are in [localization-parity.md](localization-parity.md) and [releasing.md](releasing.md).

Executable code exists; these historical design targets have not been comprehensively measured, so **every STKCraft number in the tables is a `target`, not a measurement**; STK-side numbers come from public material or are "pending measurement" and are never compared with vendor demo numbers. Baseline methods, fixed hardware and recording are defined in [Measurement methods](#measurement-methods). Any unmeasured performance conclusion must be marked `target, unverified`. V0.1.0 includes full CCSDS NDM read/write, SPICE kernel reading, the user standards library, the DeepSeek assistant, the mathlib public library, knowledge/skills and read-only STK `.sc` import; related parsing, interpolation, indexing, AI, formula regression, generation/retrieval and import baselines are also listed. Network and real-API numbers are measured only in the owner environment and marked target, unverified.


**Current deployment boundary:** [design realignment](design-realignment.md) and [runtime contracts](runtime-and-data-services.md) distinguish local backends, remote-backed Web/native clients and bounded offline Workers. Historical 32 MiB/64 MiB limits concern offline proposals, not remote service capability. Tables remain unmeasured targets; executable code now exists.

## Performance baseline table

Definitions first, so "satellites/second" numbers are comparable:

- **satellites/s**: one satellite over 7 days at 60 s step = 10,080 state points; throughput = total points ÷ wall time. 100/s ≈ 1.008×10⁶ points/s.
- **steps/s**: numerical HPOP integration steps ÷ wall time, per core; 60 s step, RK substeps chosen by the integrator.
- **object pairs/s**: one complete "from + to" access computation (1-day window, 60 s sampling) ÷ wall time, for single-constraint and four-constraint cases.
- **access interval accuracy**: absolute difference of interval boundaries against 0.01 s brute-force sampling (same constraint, same ephemeris); event times (ascending node, eclipse entry/exit, etc.) against an independent bisection root.
- **frame rate**: 1080p window, fixed camera path over 10 s, p50/p95 frame time; GPU time (headless) recorded separately.
- **kernel load time**: from opening the kernel file to first available state query; 1 GB SPK reference, cold and warm cache separate.
- **state-query throughput**: SPK evaluations/s single core (including Chebyshev/Lagrange interpolation), per SPK type.
- **BPC query latency**: p95 per attitude query (µs), per Euler/quaternion and BPC type.
- **NDM parse throughput and memory**: single-core MB/s (KVN vs NDM/XML); memory as peak RSS ÷ file size.
- **PDF text extraction**: PDF pages/s single core, including text-layer detection, font/encoding handling and metadata; pages without a text layer counted separately.
- **index build**: time from extracted text to searchable, and index size ÷ extracted-text size.
- **retrieval latency**: p50/p95 per query on a loaded index; cold-start first query recorded separately.
- **AI request latency**: wall time from request to first token and to complete answer (including network round trip), recording endpoint, model and network region; a network metric, not local compute; offline/no-key degradation time listed separately.
- **mathlib regression**: formula test cases/s (assertions included, I/O excluded); max absolute/relative error per domain.
- **STK `.sc` import**: object count, import time, peak memory, unknown/unsupported report count; no write-back.
- **knowledge generation and retrieval**: pack build time/size, local retrieval p95, skills generation/validation drift count.

| Metric | Unit | V0.1.0 target | Method | Status |
|---|---|---|---:|---|
| SGP4 propagation throughput | satellites/s (8 cores) | ≥ 150 (≈1.51M points/s); single core ≥ 25 | headless harness calls the propagation library; 10,000 synthetic TLEs, 7 days/60 s, median of 5; single-thread and 8-thread runs | target, unverified |
| Numerical HPOP propagation | steps/s/core | point mass + J2: ≥ 20,000; 8×8 gravity + drag + SRP + third body: ≥ 5,000 | same harness, 8 satellites, 24 h, 60 s step; steps, µs/step, force-model switches recorded; variable-step integrator records mean step | target, unverified |
| Access throughput | object pairs/s | single constraint (elevation) ≥ 50; four constraints (elevation + range + LOS + solar elevation) ≥ 20 | 100 facilities × 100 LEO satellites, 1-day window, 60 s sampling; total pairs, wall time, interval count | target, unverified |
| Access interval accuracy | ms | boundary difference ≤ 10 (vs 0.01 s brute force); event time error ≤ 1 (vs independent root) | same scenario at 1 s, 0.1 s, 0.01 s sampling vs refiner; max and p95; grazing/occlusion-edge cases separate | target, unverified |
| 3D frame rate (100 orbits) | fps | ≥ 60 (p95 frame time ≤ 16.7 ms) | fixed camera path, 100 orbit lines with different inclinations, Earth + stars + time bar; three desktop platforms; integrated and discrete GPUs separate | target, unverified |
| 3D frame rate (1,000 orbits) | fps | ≥ 30 (p95 ≤ 33.3 ms); Beta target 60 | as above; visible objects, draw calls, VRAM; picking on/off | target, unverified |
| Scenario load (1,000 objects) | s | native ≤ 2.0 (tree usable + first frame); WASM ≤ 6.0 | synthetic `.stkcraft` (1,000 satellites + 50 facilities + 100 sensors), cold (OS cache cleared) and warm, 5 runs, median and p95 | target, unverified |
| Cold start | s | ≤ 2.0 (Windows/macOS/Linux; acceptance gate) | empty scenario to first interactive frame; OS, disk type, first-run flag | target, unverified |
| Memory | MB | idle (10 objects) RSS ≤ 250; 1,000 objects + 7-day SGP4 cache ≤ 1,024 | system RSS sampling + allocator stats; cache default ≤ 5,000 points/object, configurable; peak and steady state | target, unverified |
| WASM memory cap | GiB | peak heap ≤ 1.0 (wasm32 linear memory cap 4.0) | render 1,000-object read-only scenario in browser, read peak WebAssembly.Memory pages; build ≤ 24 MiB uncompressed, ≤ 8 MiB gzip | target, unverified |
| Kernel load (1 GB SPK) | s | ≤ 2.0 (cold cache, NVMe; safe bounded reading/caching, RSS delta ≤ 1.5 GB) | one publicly redistributable NAIF kernel and one synthetic; file size, page-cache state, first query; median of 3 | target, unverified |
| SPK state-query throughput | queries/s/core | Type 2/3 ≥ 1,000,000; Type 9/13 ≥ 300,000 | synthetic kernels (self-made, not committed), 1,000,000 fixed queries; p50/p95 and cache hits | target, unverified |
| BPC attitude-query latency | µs | p95 ≤ 10 (≥ 100,000/s/core) | synthetic BPC and text PCK, random times; Euler/quaternion and BPC type separate | target, unverified |
| NDM large-message parse (KVN) | MB/s | ≥ 30 (single core, 100 MB message) | synthetic 100 MB OMM/OEM (not committed), 3 cold + 3 warm; per-MB time and peak memory | target, unverified |
| NDM large-message parse (XML) | MB/s | ≥ 8 (single core, 100 MB message) | same for NDM/XML; entity and nesting-depth caps prevent amplification | target, unverified |
| NDM parse memory | ratio | peak ≤ 3× file size (100 MB file) | allocator and RSS sampling; together with parsed object-model residency | target, unverified |
| PDF text extraction (1,000 pages) | s | ≤ 60 (single core; text-layer detection and metadata); ≥ 20 pages/s | synthetic 1,000-page PDF (text-layer and scanned samples, not committed); 3 cold + 3 warm; pages, text-layer status, failures | target, unverified |
| Index build (1,000 pages) | s | ≤ 60 (single core, after extraction); rebuildable | same text/metadata; build time, index size, rebuild time; reported separately from extraction | target, unverified |
| Index size | ratio | ≤ 3× extracted text (uncompressed) | index bytes vs text bytes; Chinese character/word mixed tokenization; tokenizer version | target, unverified |
| Standards retrieval latency | ms | p95 ≤ 50 (1,000-document warm index); cold first query ≤ 200 | 100 fixed queries (mixed Chinese/English, document-id lookup); p50/p95 and hit rate | target, unverified |
| Standards memory | MB | 1,000-document index + metadata RSS ≤ 1,536 | RSS delta before/after index load; separate from scenario memory | target, unverified |
| AI first-token latency | s | p95 ≤ 2.0 (DeepSeek official endpoint, network region recorded; model unverified) | real request in owner environment; endpoint/model/region/time; CI uses mock only | target, unverified |
| AI full-answer latency | s | p95 ≤ 15.0 (typical 500-token answer; streaming reduces first-segment wait) | as above; token count, streaming, timeouts/retries | target, unverified |
| AI module memory | MB | resident RSS ≤ 150; session cache ≤ 64 | RSS after settings/panel open; drops after clearing session; no bundled model weights | target, unverified |
| Offline/no-key degradation | s | no key: AI panel shows unavailable and how to get one within ≤ 1 s; offline: degrade after ≤ 10 s timeout, no second retry | no network/no key/wrong key; confirm no outbound request, UI not blocked, local search works | target, unverified |
| WASM standards degradation | — | read-only browsing of an indexed small library (≤ 64 MiB); no PDF extraction or AI networking; over-limit refused with desktop hint | open small library, search, refuse over-limit; no kernel loading | target, unverified |
| mathlib formula test throughput | cases/s | ≥ 20,000 (single core, pure numeric assertions); full suite (≥ 300 FormulaSpecs × 10 vectors) ≤ 5 s | headless harness calls `mathlib` tests; case count, failures, time | target, unverified |
| mathlib numerical error | relative/absolute | pure math/coordinates ≤ 1e-12 (double); TwoBody ≤ 1e-9 km/day; J2 ≤ 1e-6 km/day; SGP4 ≤ 1e-6 km | compare with public vectors or independent derivation; max error and tolerance per domain; fail over tolerance | target, unverified |
| mathlib source validation | % / s | 100% public formulas have FormulaSpec + source + test + used_by; `cargo xtask mathlib` ≤ 60 s | generate `docs/mathlib.md` and diff with no drift; missing source/test/used_by fails | target, unverified |
| STK `.sc` import (1,000 objects) | s | ≤ 60 (parse + internal model); peak RSS ≤ 1.5 GB | synthetic scenario folder (not committed); object/unknown/failure counts; 3 cold + 3 warm | target, unverified |
| STK `.sc` import (10,000 objects) | s | ≤ 600; peak RSS ≤ 4 GB | as above; per-item unknown report count and generation time | target, unverified |
| Import report generation | s | ≤ 2 (1,000 unknown/unsupported items) | per-item report (object path/type/reason); verify no write-back and no crash | target, unverified |
| skills generation and validation | s | 12 object skills generate + validate ≤ 10; `cargo xtask skills` no drift | generated from CommandSpec/schema and compared with committed copies; diff count | target, unverified |
| knowledge-pack build | s / MB | build ≤ 30 s; size ≤ 50 MB (uncompressed) | command catalog/object schemas/mathlib/skills/doc index; entry count and index size | target, unverified |
| knowledge retrieval latency | ms | p95 ≤ 20 (10,000 local entries) | 100 fixed queries (command/object/formula/skill); p50/p95 and hit rate | target, unverified |
| Leap-second/time-scale conversion | conversions/s/core | ≥ 1,000,000 (table-driven O(1)); boundary cases 100% pass | synthetic instants + historical leap-second table; UTC/TAI/GPS/TT; p50/p95 and failures | target, unverified |
| Leap-second boundary suite | s | full suite ≤ 1 (≤ 100 boundary cases, single core) | 2016-12-31 historical leap seconds, 2027-05-19/20, no 23:59:60 after freeze; CCSDS time-code/ADM/TDM/NAIF LSK tags consistent | target, unverified |
| English documentation check | s | full suite ≤ 60; missing pages/dead links 0; human review sign-off 100% | `cargo xtask docs` checks docs/en one-to-one with Chinese, status lines/revision history synced, terminology consistent | target, unverified |
| Launcher startup | ms | catalog load ≤ 100; Detect ≤ 500; Launch to first frame ≤ 2,000 | local read-only discovery + synthetic catalog; cold/warm and per-call time | target, unverified |
| Font rendering | — | no-font fallback to system fonts; CJK/Latin labels without tofu; 1,000 labels per frame ≤ 16.7 ms; manifest validation ≤ 50 ms | with/without `CRAFT_FONTS_DIR`; family/scripts, fallback and render time | target, unverified |
| Lean formal first build | h / GB | ≤ 6 (including mathlib4 cache download, owner machine, network-dependent, estimated); cache ≤ 8 GB | owner-run `cargo xtask lean`; elan/lake/mathlib4 commit, network, disk, failures; not in CI | target, unverified |
| Lean incremental proof build | s | ≤ 300 (1–3 theorems changed, pinned mathlib4 cached) | repeat build 3 times in the same environment; wall time and failures | target, unverified |
| Formal-proof release gate | — | 10–15 identities 100% proved; FormulaSpec `lean`/`proofStatus` consistent with the proof manifest; product binary/installer contains no Lean runtime or toolchain | owner-run release checklist; CI checks manifest/reference consistency only | target, unverified |

Additional definitions:

- SGP4's 150/s corresponds to the acceptance gate 1,000 satellites × 7 days × 60 s < 10 s (needs ≥ 100/s), with 1.5× margin; single-core 25/s ≈ 4 µs/point is a conservative target, not an upper bound.
- HPOP's two cases are not interchangeable: 8×8 gravity and third-body perturbations cost far more per derivative evaluation than point mass + J2; reports must state force model and integrator.
- Access accuracy and throughput go together: achieving accuracy by shrinking the sampling step does not count; the refiner must converge to tolerance.
- Frame rate and scene size go together: 1,000 orbits at 30 fps is the V0.1.0 target, 60 fps the Beta target; do not "meet" it by reducing orbit-line detail without recording.
- Memory targets exclude OS file cache; the WASM 1.0 GiB target is decided by the browser allocator; over-limit is a failure, no retry.

## Measurement methods

### Headless benchmarks

The harness starts no window and depends on no GPU window system; it calls propagation, access and render library APIs directly; rendering benchmarks use offscreen textures and read back one frame for validation. Each run emits JSON: commit, build profile (release/debug), compiler version, CPU model/cores, memory, GPU model/driver, OS version, scenario-file SHA-256, time window, step, threads, sample count, p50/p95, peak memory. JSON is archived verbatim, never hand-edited.

Rules:

- At least 5 runs per metric; report median and p95; outliers are not deleted but explained.
- Close other load before measuring, fix power mode (performance/plugged in), record whether a VM (VM results do not enter comparisons).
- Benchmarks are not CI hard gates (machine variance); CI runs only small regressions (e.g. 1,000 satellites × 1 day) and warns if more than 1.5× slower than the registered baseline.
- Results are named `bench/results/<date>-<commit>.json` and committed to the corpus repository, not the main repository (large files); the main repository keeps only summaries and links.

### Kernel and NDM benchmarks

- Kernel data does not enter the main repository: benchmarks use publicly redistributable NAIF kernels (name, version, SHA-256, licence recorded) and synthetic kernels (generator output not committed); no copied standard or help text.
- Kernels use safe bounded reading/caching, without requiring unsafe memory mapping; measure "open to first query"; cold cache requires cleared page cache or first run on another machine; warm cache recorded separately, never mixed.
- NDM messages are synthetic, one KVN and one XML per family, covering OPM/OMM/OEM/OCM, ADM, TDM and time codes; parser version, invalid input and limits recorded.
- Web calls an explicitly configured backend for formal computation. Offline Workers use explicitly prepared data and browser-storage/working-set budgets; old 32 MiB examples are not scientific eligibility limits or restrictions on the remote backend.

### Standards library and AI benchmarks

- Standards samples must be publicly redistributable or synthetic: 1,000-page PDFs (text-layer and scanned), Markdown/TXT, XML/XSD, CCSDS KVN, JSON Schema; no user material or copyrighted standard bodies in the repository or benchmark corpus.
- PDF is untrusted input: record size, pages, compression ratio and nesting-depth limits; corrupt/encrypted/no-text-layer samples recorded separately and must fail cleanly, no crash.
- Index and retrieval benchmarks fix tokenizer version and index format; Chinese character/word mixed, English by word; index rebuildable; rebuild time and size reported together.
- AI latency is a network metric, not local performance: record DeepSeek endpoint, model (unverified), network region, streaming; CI uses mock provider only, real requests only in the owner environment, no keys or user content recorded.
- AI safety and degradation: off by default; no key, offline, timeout and rate-limit paths reproducible; request logs contain no key; memory drops after clearing a session.
- Offline Worker standards/PDF/AI capabilities require separate acceptance and explicit budgets. Remote-backed Web may invoke supported backend capabilities under their permissions; library/AI consent still applies. Browser limitations do not imply the server cannot perform a task.

### mathlib, STK import and knowledge benchmarks

- `mathlib` regression runs local test vectors and independent derivations only, no network; every public formula must have FormulaSpec, source, test and used_by; missing one fails; performance numbers never replace correctness.
- Numerical error tolerances are per domain: relative error for pure math/coordinates, absolute position error for orbits; over-tolerance fails; "looks right" never relaxes it.
- STK `.sc` samples are synthetic scenario folders (not copied from an STK installation or real project), read-only, no write-back; record object coverage, unknown items, corrupt input and memory; fidelity grades in [ADR-0004](../adr/0004-project-formats.md).
- The `knowledge` pack and skills are generated from CommandSpec/object schema/mathlib; generated artifacts are not hand-edited in the repository; benchmarks record generation time, size, drift count and retrieval latency.
- These benchmarks are established in M9/M13/M14; V0.1.0 already includes STK import, mathlib and skills in acceptance gates, not deferred.

### Time policy, documentation and suite benchmarks

- Leap seconds are data, not an algorithm: tests read the versioned table (ends 2027-05-20, TAI−UTC=37 s), covering historical leap seconds, freeze boundary and post-freeze dates; a hard-coded algorithm or missing 23:59:60 test fails.
- English documentation checks target the docs/en mirror: missing pages, dead links, status-line/revision-history mismatch and glossary inconsistency fail; human review sign-off is a release gate, not replaced by CI.
- Launcher/font benchmarks use a synthetic catalog and publicly redistributable font input (craft-fonts manifest, OFL-1.1); font files never enter the repository; no-font system fallback results recorded.
- These benchmarks are established in M1/M15/M16; V0.1.0 already includes time policy, English docs, fonts and suite registration in acceptance gates.
- Lean/mathlib4 are development-time proof tools: first build in hours, cache in GB, owner-run only, not in shared CI; product binary/installer contains no Lean runtime; the proof gate records results only.

### Fixed hardware

Benchmark machines are registered at M0 and not replaced; replacement requires re-running all baselines and marking the re-measure date. At least three classes:

| Benchmark machine | Use | Recorded |
|---|---|---|
| 8-core x86_64 desktop (16 threads, 32 GB, NVMe, discrete GPU; Windows + Linux dual boot) | primary: propagation, access, loading, memory, frame rate | CPU model, memory speed, GPU/driver, OS build, file system |
| Apple Silicon laptop (unified memory, 16 GB) | macOS frame rate/startup, Apple GPU backend | chip, memory, macOS version |
| 4–6 core integrated-GPU laptop (8–16 GB) | minimum-config validation, WASM browser | iGPU model, browser and fixed major version |

WASM benchmarks fix the same browser major version (record exact version); results from different browsers are not compared. STK oracle measurements run on the same primary benchmark machine, avoiding "different machines for performance".

### Comparison with STK: owner-run oracle

Comparison with STK is an **owner-run oracle**: requires an Ansys STK 13.1.0 licence and installation, not in CI, not installed by an agent. Process:

1. Owner installs STK 13.1.0 (2026 R1 baseline) on the primary benchmark machine; record version, build, OS, GPU driver.
2. Run the same synthetic scenario (same TLE/OEM, time window and step, constraints and frames) in STKCraft and STK.
3. On the STK side, batch-execute through Connect (STK's automation command channel) to reduce GUI error; Connect is off by default from 13.0.1, enable Allow Connect in preferences. Record commands and settings.
4. Record end-to-end wall time, numerical results, peak memory, GPU frame rate; median of 3 runs.
5. Write results into the "measurement methods" section of [target-app-parity.md](target-app-parity.md) and change the corresponding row status to `measured (date, hardware, commit)`.

Comparison definitions:

- Do not cite vendor marketing numbers, whitepapers or demo videos as baselines; STK has no public SGP4/HPOP throughput comparable, so write "unmeasured" if not measured.
- Different force models are not a performance difference: STK's HPOP force model is more complete and integrator strategy differs; record force model and integrator settings; throughput is not comparable until accuracy is aligned.
- Report parallelism separately: single-thread vs single-thread, 8-thread vs 8-thread (STK multi-core use pending measurement); do not treat "we use 8 cores, STK uses 1" as equal.
- If STK is faster, write it and analyse why; if STKCraft is faster, state scene size and whether accuracy was traded. Conclusions never stand outside the scenario.

### Accuracy verification (reported with performance)

- SGP4: all vectors in the Vallado public test set, position error < 1e-6 km (implementation-level agreement).
- TwoBody/J2: compare with analytical solutions/independent implementations; TwoBody < 1e-9 km/day, J2 < 1e-6 km/day (project accuracy definition).
- Coordinate conversion: IERS/IAU public test values; each frame chain records validity period and accuracy.
- Access intervals: compare with 0.01 s brute-force sampling; grazing, occlusion-edge and constraint-switch boundaries listed separately.
- HPOP vs STK: < 100 m/day is `target`, pending measurement; do not write "matches STK" before measurement.

### Recording results

- Each measurement appends a row to [target-app-parity.md](target-app-parity.md): date, metric, value, hardware, commit, method link.
- When a row's status changes from `target, unverified` to `measured`, it must include date, hardware and scenario; otherwise treat as unmeasured.
- Record failures and regressions too: e.g. "1,000 orbits only 22 fps because orbit-line vertex buffers are rebuilt every frame" is more valuable than "unmeasured".
- Summary pages (ROADMAP/README) contain conclusion numbers only, not the raw table; update them and the revision history together.

## Platform matrix

Support-level definitions:

- **Full**: complete desktop functionality (save/export, 3D/2D, access, reports), installer available, counts in V0.1.0 acceptance gates.
- **View**: opens scenarios and does visualization/read-only inspection; computation available but save/export limited; not an acceptance gate.
- **Experimental**: builds, CLI works; GUI stability, packaging quality and performance not promised.

| Platform | Architecture | Support | V0.1.0 delivery | Notes |
|---|---|---|---|---|
| Windows 10/11 | x64 | full | MSI + portable zip | acceptance platform; DirectX 12 default, Vulkan optional |
| Windows 11 | arm64 | full | MSI + portable zip | cross-built; install/run verified on Windows 11 ARM |
| macOS 11+ | universal (Apple Silicon + Intel) | full | dmg + CLI zip | acceptance platform; Metal backend |
| Linux (glibc ≥ 2.35) | x86_64 | full | AppImage (with zsync), deb, rpm, tar.gz, Flatpak | acceptance platform; Vulkan (or GL) backend |
| Linux | aarch64 | view | AppImage, deb, rpm, tar.gz | full from V0.2.0; V0.1.0 build/startup smoke |
| FreeBSD 14 | x86_64 | experimental | pkg (tar structure, unpacked to /usr/local) | no official CI runner, FreeBSD VM; not in acceptance gates |
| Web (WASM) | wasm32 | shared-backend client; offline subset separately accepted | frontend assets plus configured backend | Formal computation uses the selected backend and pinned data; no browser kernel-size limit on remote tasks. Browser input/outputs use explicit artifact references and consent; actual browser behavior remains to be verified. |

Kernel platform policy: local/remote backends prepare pinned external originals/caches; Web ordinarily consumes standard scientific products. Offline Workers prepare their own supported data within declared budgets. No blanket automatic kernel bundling or redistribution is authorized.

Known platform gaps remain individually unverified: FreeBSD GPU/driver behavior, native ARM performance, and actual browser/backend startup, input synchronization, cancellation, reconnect, quotas and offline Worker behavior. Browser restrictions on native TCP/stdio or arbitrary server paths are transport boundaries, not proof that remote scientific tasks are unavailable. Historical platform percentages are not current acceptance evidence.

## GPU and rendering requirements

- Graphics stack: wgpu (Rust graphics abstraction). Backends: Windows DirectX 12 (default) or Vulkan; macOS Metal; Linux/FreeBSD Vulkan (GL fallback when unavailable); Web WebGPU, WebGL2 only for 2D fallback.
- Minimum GPU capability: DirectX 12 feature level 11_0, Vulkan 1.1, Metal 2.0-class hardware; vendor drivers from the last two years. STK 13.1.0 public notes require OpenGL 4.5 with a software-rendering option; STKCraft does not depend on OpenGL but needs a working wgpu backend — a substantive hardware-requirement difference.
- No GPU/driver failure: must not crash. The 3D window shows a diagnosable error and offers "2D only"; 2D map, reports and access computation remain usable. Software rendering (CPU raster) is experimental only, no frame-rate promise.
- VRAM budget: 1,000 orbits + Earth + stars + 100 FOVs ≤ 512 MB (target); textures procedural by default, optional public-domain textures no larger than 8k per side (licence recorded in [ATTRIBUTION.md](../../ATTRIBUTION.md)).
- 3D content limits (V0.1.0): 1,000 orbit lines, 10,000 point targets, 100 sensor FOVs, 10 access links simultaneously; over-limit reduces detail and explains in the status bar, never silently drops.
- Display and interaction: HiDPI/per-monitor DPI scaling; 100 orbits at ≥ 60 fps at 4K (target); swap-chain rebuild on resize must not crash; headless rendering (screenshot/automation) creates no window.
- FreeBSD and WASM GPU coverage marked separately: FreeBSD depends on system Vulkan drivers, falls back to 2D on failure; WASM without WebGPU is read-only 2D.

## Comparison basis with STK performance

- STK's public material has no directly citable SGP4/HPOP throughput, access-pair throughput or scenario-load time; vendor demos are not baselines. So this document does not write "STK takes X seconds" without measurement.
- The only accepted comparison is an owner-run oracle on the same machine, same scenario, same hardware; results record measurement date, STK version and hardware; unmeasured is always `target, unverified`.
- Do not exaggerate: "faster" is not a conclusion word. Write metric differences, scene size, accuracy and force model; if STK is faster, say so and explain whether catching up is worthwhile.
- Do not compare directly with STK's GUI frame rate: STK's 3D is affected by OpenGL driver and scene settings, definitions differ widely; only compare frame time for the same scene, resolution and camera path.
- Accuracy first: throughput numbers for propagation/coordinates/access that have not met accuracy targets do not enter comparisons; fix numerics before performance.
- Comparison lifetime: re-measure after each STK upgrade (e.g. 13.1); keep old results labelled with version, do not overwrite.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-08 | minor | Sixth-round design update: added Lean formal first build (≤6 h, cache ≤8 GB), incremental proof build (≤300 s) and formal-proof release-gate benchmarks; Lean is an owner-run development tool, not in CI, no runtime in the product; all target, unverified |
| 2026-11-08 | minor | Fifth-round design update: added leap-second/time-scale conversion and boundary suite, English documentation checks, launcher startup and font rendering benchmarks (including no-font fallback and manifest validation); added time-policy/documentation/suite benchmark subsection; platform gaps add WASM without launcher; all target, unverified |
| 2026-11-08 | minor | Fifth-round design update: added mathlib formula test throughput/numerical error/source validation, STK `.sc` import (1,000/10,000 objects, peak memory, import report), skills generation/validation, knowledge-pack build and retrieval benchmarks; added mathlib/STK/knowledge benchmark subsection; all target, unverified |
| 2026-11-08 | minor | Third-round design update: added PDF extraction/index build/index size/retrieval latency/standards memory, AI first-token and full-answer latency, AI memory, offline and WASM degradation; kernel/NDM benchmarks became V0.1.0 gates; all target, unverified |
| 2026-11-08 | minor | Second-round design update: added kernel load/interpolation benchmarks (1 GB SPK ≤ 2 s, SPK query throughput, BPC latency), NDM large-message parse throughput/memory, WASM kernel policy, all target, unverified; platform matrix adds kernel-data policy |
| 2026-11-08 | major | Review revision: STK baseline changed to 13.1.0 (2026 R1); owner-run oracle and comparison definitions updated |
| 2026-11-08 | major | Initial version: performance baseline table (SGP4/HPOP/access/accuracy/frame rate/loading/memory/WASM, all target), measurement methods (headless benchmarks, fixed hardware, owner-run oracle, recording), platform matrix, GPU and rendering requirements, STK comparison basis |
