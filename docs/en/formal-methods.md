> **Last reviewed:** 2026-12-30 · **Last updated:** 2026-12-30 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# Formal methods: Lean 4 + mathlib4 (Formal Methods)

STKCraft's mathematics has two layers: **runtime numerical implementations** (pure Rust, `stkcraft-mathlib`) and **formal specifications/proofs** (Lean 4 + [mathlib4](https://github.com/leanprover-community/mathlib4), `stkcraft-formal`). mathlib4 is a formal mathematics library, not a numerical library, and has no runtime directly callable from Rust — embedding it as a "math dependency" would bring a GB-scale toolchain, minute-scale builds and an uncontrollable runtime, so it is used only as a **development-time proof layer**.

## Replaying historical timelines

An archive digest identifies the original file. When proof inputs change, old access contexts no longer identify the new job. Keep the original and solve the same query from its project, OEM and Earth orientation data. Never edit an archive or reuse an old source ordinal in a new request.

A single station can have a line-of-sight track and another with an elevation mask. Sorting by endpoints and context digest can exchange their source numbers. First require identical saved views and filters. Match sources one to one with tracks by endpoints and context digest within each response. Only comparison copies use track order to check durations, edges, difference operands and offset sources. Downloads, MCP and Lean use the original bytes of the new solve.

These offline tests require retained, pinned inputs. Set `STKCRAFT_P2AZ_DIR` to the project directory and `STKCRAFT_ISS_OEM_XML` and `STKCRAFT_IERS_A` to the selected orbit and daily Earth orientation files. Browser tests also need `STKCRAFT_ISS_CIO_PROJECT`, `STKCRAFT_CIO_DIR`, `STKCRAFT_ISS_TIMELINE` and `STKCRAFT_WEB_CHECK`. Set `STKCRAFT_P2XX_DIR` for each archive batch, replacing XX with AT, AW, AY, BF, BI, BM, BP, BR, BS, BW and BX. The tests retain independent file or batch digests. Never substitute samples for missing inputs.

```text
cargo test --release --locked --offline -p stkcraft-engine --lib param_spec_tests:: -- --include-ignored
cargo test --release --locked --offline -p stkcraft-web --lib -- --include-ignored
cargo test --release --locked --offline -p xtask proofs:: -- --include-ignored
```

The xtask tests check claim generation and Rust/MCP agreement. Run Lean separately on the current responses with their independently retained digests. For the grouped example use `cargo xtask lean --groups at-least 5143532409668 <file> <sha256>`. The threshold is in TAI nanoseconds.

## P2eq

In the [pinned source](https://github.com/spacelibres/STKCraft-MathLib4/blob/98e4d3a6730adff2608dee5c23701f6da65f6e12/formal/Stkcraft/Scientific.lean), `Stkcraft.orbital_ntc` assumes an orthonormal RIC frame. For unit velocity components u,v along R,I with v positive, the normal and tangential components are vR−uI and uR+vI. The in-plane rotation preserves length and has an inverse. For positive steps l,r and a quadratic, `Stkcraft.sampled_secants` proves that weighting the two secants by r/(l+r) and l/(l+r) gives the center derivative. Orbital sampling error, the nearly radial limit and binary64 correspondence remain open.

## P2ep

[Relative.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/e80045bb2a6e006dc37e64057717f832daa65de6/formal/GeoCalc/Relative.lean) differentiates the squared range in a shared inertial basis for differentiable states at nonzero separation. Seven theorems include both axial signs, reversal, local angular projections and squared speed decomposition. Compare `providerPins.formal.relativeSha256` with `modules.formal.relative.sourceSha256`. The proof does not identify a propagator's output velocity with the derivative of its sampled position or certify floating-point results.

## P2eo

[Seven conic claims](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Osculating.lean) check squared momentum, squared eccentricity, the energy relation, all three conic classes and the nonparabolic periapsis formula over the reals. Use one origin, epoch and inertial basis, positive radius and GM, and nonzero angular momentum. See [NAIF OSCLTX](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/oscltx_c.html) and Vallado, fourth edition, chapter 2. Inspect `modules.formal.osculating` and run `cargo xtask lean` for the pinned source, declaration order and axioms. Floating-point correspondence, angle recovery and input accuracy remain unproved.

[GeoCalc 0.2.23](https://github.com/spacelibres/STKCraft-Geocalc/blob/v0.2.23/src/geometry/orbit.rs) normalizes eccentricity within 1e−10 of unity to a parabola and treats inclinations less than 1e−10 rad from zero or π as equatorial. At e ≤ 1e−10 we suppress angles that need periapsis, following its true-anomaly branch. These are numerical conventions. The TT-compatible test GM of 398600.4415 km³/s² comes from [IERS 2010 chapter 1](https://iers-conventions.obspm.fr/content/chapter1/icc1.pdf#page=5). No default GM is assigned.

## Evidence contract

The project requires mathematical justification and explicit proof obligations for every scientific algorithm. **The registry covers 50 scoped propositions and six individual Kepler outputs. Zero complete Rust algorithms have a refinement proof.** The denominator for project-wide coverage is unknown. Passing a build, finding an article, or observing agreement with an example cannot authorize a stronger claim.

1. Register a stable formula ID and a real Rust entry point. Specify the published model, units, frames, time scale, coefficient normalization, assumptions, failures and use sites. Resolve references at the call site before claiming that a command uses a particular implementation.
2. State the precise mathematical proposition in [STKCraft-MathLib4 Scientific.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/Stkcraft/Scientific.lean) with its formula ID, scope and outstanding obligations. `Basic.lean` supplies shared definitions. A proof over the reals only applies under its hypotheses. Each theorem has one registry owner.
3. Establish correspondence to the executable path, including finite precision, exceptional inputs, convergence, conditioning and tolerances. Keep input provenance, observational uncertainty, independent checks and reproducible reference comparisons separate. Do not manufacture an error bound from a test category.
4. `FormulaSpec.lean` identifies a scoped theorem. `proofStatus` covers the complete algorithm. The registry rejects `proved` until an executable proof format and verifier exist. The current gate neither generates such certificates nor disables existing exploratory calculations. A verified-only consumer must refuse unresolved paths.

## Reproduction and trust boundary

### Text PCK selection

P2en uses the GeoCalc standalone profile in [REVIEW-042](https://github.com/spacelibres/STKCraft-Geocalc/blob/v0.2.23/docs/science/REVIEW-042.md). The runtime and local checker borrow the same final assignments. A batch requires canonical signed body IDs, numeric winners and the exact arity. The checker rejects negative words including signed zero. A nonnegative zero can be audited and still invalidate the entire physical field. The check covers supplied token and word pairs. File attribution, Rust parsing and physical validity remain separate obligations.

P2ei uses the same `ck_scan_miss` and `ck_scan_priority` below for two separate searches. In each, the list is ordered from highest to lowest priority. A missing name is the only miss. A value with its source or a terminal validation error is a resolved reply. For each of two files, assign each of GM and RADII one of five states. The Rust test `text_pck_checks_all_two_source_definition_combinations` checks all 625 combinations against a low-to-high overwrite oracle. This tests the mapping without proving parsing, arithmetic, units, floating-point correspondence or physical accuracy.

[PckConstants.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/PckConstants.lean) has SHA-256 `fe64b8c5e76ed4dd32ce612017b2432c4b7f128dbca912d23038c289d871386a`. P2ek pins these results separately. The proof status of the 50 registered formulas is unchanged.

- `pck_gm` and `pck_radii` characterize positivity of one decoded GM and three decoded axes. `pck_wrong_arity` and `pck_not_positive` exclude incorrect counts and nonpositive elements. The reader must check finiteness.
- `pck_distance` scales absolute error by a common positive denominator. On a strictly increasing grid, `pck_nearest` derives global nearestness for an interior point from comparisons with both immediate neighbors. `pck_even_neighbor` distinguishes the parity of consecutive natural numbers. The finite-grid result below treats endpoints separately. Decimal conversion still requires independent verification.

### Finite nonnegative binary64

[Binary64.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Binary64.lean) · SHA-256 `5f5a44504c8f793f9eebdd87dc8239468179b939b78e9504532288e783949882`

P2el reuses the packed-word decoder from `Scientific.lean`. It proves the gap between consecutive encodings, strict order, parity, integer scaling of distance, the adjacent criterion and existence and uniqueness on this grid. For an input n/d with natural n and positive natural d, `binary64_certificate` proves that a successful `check64` identifies the unique nearest-even finite nonnegative word. Ten synthetic checks cover both ends, subnormals and ties around exponent transitions. Overflow to infinity, conversion from decimal text and physical validity remain separate.

### Decimal bytes and binary64 words

[Decimal64.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Decimal64.lean) · SHA-256 `08e1433f1f92c9f0b9923fc3cf3a1375e0797a70a3ab208e57d09d23885b1f43`

Run `cargo xtask lean --pck <file> <sha256> [<file> <sha256> ...]` with one to eight independently reviewed local text kernels. Supply distinct lowercase SHA-256 digests. Each file is limited to 16 MiB. The batch accepts up to 512 components. The parser keeps the last assignment to each canonical BODY key and rejects incremental assignments. GM has one component in km³/s² and RADII has three in km, indexed from zero in file order.

The [NAIF text kernel conventions](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html) inform a restricted grammar. Lean independently decodes up to 128 ASCII bytes with optional plus, digits across an optional point and optional signed E/e or D/d exponent of magnitude at most 400. Only exact zero can round to zero. Values above the largest finite word are excluded. The proof establishes nearest-even rounding for each submitted pair. The local report binds file and token digests to words and separately records field acceptance. A zero component invalidates the entire physical field. File parsing, implementation correspondence, units and source accuracy remain external.

### CK query history

[The history source](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkHistory.lean) has LF SHA-256 `42a34e143ee74418805cac2977ad2dfe6bd03939c524d089371293901507dcc9`. Inspect `modules.formal.ckHistory` for all eight reports. The search proof takes the first terminal outcome in priority order, including errors. Under a deterministic evaluator that resets both histories before each request, reversing a batch reverses its answers. The gap proof assigns an exact midpoint to the earlier endpoint. For an unchanged subtype 1 derivative product, changing a positive seconds-per-tick factor changes a nonzero rate component.

The verifier requires the exact per-theorem axiom sets. The miss report uses propext and Quot.sound. Priority, reset and reversal use only propext. The remaining four also use Classical.choice and Quot.sound. These claims do not cover packet interpolation, finite arithmetic or the native reader's retained state.

### CK clock windows

[The independent source](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkWindow.lean) has SHA-256 `58757df42a375b6452028ddca8cfae5d6abd27f7916d412b0cecaaa65f1b5b34`. Check `modules.formal.ckWindow`. Four real results address interval membership, zero tolerance, bounds on endpoint errors and offsets within one affine clock segment. They do not justify applying a constant rate across segments. Convert the selected tick through the original clock.

The five additional results in 0.1.8 cover affine inversion within one segment, decomposition of the signed offset, comparison in a common positive unit, a zero limit and a calibration jump. For each finite binary64 value, the Rust testable comparison uses the shared decoder and integer units of 2⁻¹⁰⁷⁴ second. Check both the converted clock and the actual hit against the original epoch. Only the order comparison after decoding is covered by `ck_et_units`. The proof does not validate the bit decoder, TDT conversion, calibration, physical pointing or complete program.

The same `ck_et_units` theorem applies with a positive unit of 2⁻¹⁰⁷⁴ tick for all three operands. Selection retains the rounded interval. The diagnostic compares exact values. A synthetic CK1 request at ½ − 2⁻⁵⁴ with radius 3½ can select tick 4. Both endpoints and subtraction round, hiding an excess of 2⁻⁵⁴. The exact comparison flags it. No comparison mixes ticks and seconds.

For 48 CK5 cases, two sets of positive normal binary64 inputs each occur 24 times. Scaling by 2⁵⁵ gives integer units. The excess over the encoded tolerance of 0.1 is 819 units at 260.1625 and 13,107 at 6140.1625. These are below half the respective grid spacings of 2,048 and 32,768. Three integer theorems prove strict nearest-grid selection for the two lower endpoints, without ties. The Rust regression checks the binary64 bit patterns against those integers. General rounding, packet selection and Rust correspondence remain unproved.

### Real quaternion identities

[Quaternion.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Quaternion.lean) covers the scaled squared norm, normalized products, Gram matrix, determinant, a common scale in the angular rate expression and the signed family `(t, −t, t, −t)` for nonzero real t. The seven claims use exact real arithmetic. They give no error bound for binary64 operations, derivative samples, interpolation or the Rust implementation.

`cargo xtask mathlib` checks the independent source SHA-256 against `modules.formal.quaternionScale`. Run `cargo xtask lean` to check the source before and after execution, theorem order and axioms. A CK layout report cannot replace this report. Neither changes the 50 formula claims.

### Integer DAF and CK layouts

The [separate MathLib4 input](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkLayout.lean) assumes integer controls. Seven statements cover record addressing, directory groups, fixed-width sample bounds, total extent, CK2 count recovery and the CK6 mini-segment directory and selected range.

`cargo xtask mathlib` checks the source SHA-256. Run `cargo xtask lean` to recompile it and audit every axiom report in the order given by `modules.formal.ckLayout.theorems`. Even when another formula bundle is supplied, only the CK source from the reviewed Git revision is compiled. The formula bundle still contains 50 claims. Floating-point decoding, Rust execution and pointing accuracy remain outside the proof.

### Toolchain and inputs

Lean 4.7.0 (commit prefix `6fce8f7d5cd1`) uses the mathlib4 revision `a45ae63747140c1b2cbad9d46f518015c047047a` in [lake-manifest.json](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/lake-manifest.json). Lean and mathlib4 are Apache-2.0 development inputs. No proof executable or Lean library ships inside the product. See the [build instructions](../../formal/README.md).

- `cargo xtask lean` checks the compiler and each pinned Git checkout, rebuilds the local modules with warnings as errors, then imports the package root and checks each declaration with `#print axioms`. It accepts only `propext`, `Classical.choice` and `Quot.sound`. The prepared dependency cache and compiler are trusted inputs. This check does not rebuild the upstream library from scratch.
- `cargo xtask lean --write-evidence` repeats the verification before replacing `crates/mathlib/proof-evidence.json`. Review its diff. The SHA-256 binding covers LF-normalized proof sources, toolchain and Lake inputs, the formula builder, evidence definitions and test criteria, each domain source file, serialized specification without its generated Lean reference and the audited axiom list. It does not cover transitive runtime callers or certify the correspondence of the statement to Rust.
- `cargo xtask mathlib --check` checks committed evidence, catalog entries, public Rust functions, the explicit debt list and generated documentation offline. It does not run Lean or authenticate the author. After changing a proof or binding, regenerate the evidence, run `cargo xtask mathlib --write-docs`, synchronize the English table and run `cargo xtask knowledge --write`. The separate `cargo xtask mathlib --strict` check fails while obligations remain. The shared CI workflow is unchanged.

## Covariance definiteness

The math library checks a symmetric block quadratic form in `stats.covariance.psd` using [Boyd and Vandenberghe, Appendix A.5.5](https://web.stanford.edu/~boyd/cvxbook/bv_cvxbook.pdf#page=664). Write $p$ for the pivot, $b$ for the residual column and $C$ for the trailing block. For a positive pivot, test $pC-bb^T$ for positive semidefiniteness. A zero pivot requires $b=0$ and a test of $C$. A negative pivot fails immediately.

The input to `Stkcraft.covariance_packed64` is 21 raw [binary64 words](https://docs.oracle.com/cd/E19957-01/806-3568/ncg_math.html) (Table 2-4) in lower-triangle row order. Each slot of the symmetric 6 × 6 matrix maps to one stored entry after reflection. Exponent field 2047 anywhere yields `none`, even after a negative diagonal. On finite words the fields reassemble exactly. The signed coefficient has magnitude below $2^{53}$.

The signed coefficient includes the leading unit for normals only. The base is the minimum effective exponent among nonzero entries, or 1 when none exist. Multiplying each encoded integer by $2^{\mathrm{base}-1075}$ recovers its exact real value. This also handles subnormals and both signed zeros. `Stkcraft.covariance_elimination` then proves the entire pivot recursion equivalent to nonnegativity of the quadratic form. The covariance and Kepler bindings include the shared Rust decoder. The executable Lean model relates sequential writes to this recursion. For finite inputs it returns `some true` exactly for PSD matrices and `some false` otherwise. Rust bit access, indexing, mutation, integer library execution, compilation and statistical calibration remain open.

## Remaining inventory

The Rust syntax check covers top-level public free functions in the flat formula modules. Excluding catalog builders, 50 functions are registered. The check fails on any public formula without a binding. A changed set requires explicit review. Macros, private routines, methods and other crates require further analysis.

| Area to audit | Proof obligations outside the registered statements |
|---|---|
| `astro/{propagator,sgp4,sdp4}` | Perturbation models, propagation branches, resonance, termination and state errors |
| `time`, `frames`, `ephem` | Historical offsets, data identities, Earth orientation, rotation chains and kernel interpolation |
| `access/search`, `scenario`, `report` | Event isolation, narrow intervals, discontinuities and reproducibility across consumers |
| `formats` and engine | Unit and frame interpretation, input validation, model selection and exact dispatch to the audited routine |

## Access timing

For an ordered TAI bracket `L ≤ M ≤ U`, `access.event.bracket` gives the least uniform bound `max(M − L, U − M)` on distance to the reported estimate. Only the exact midpoint has equal endpoint distances. Rust rounds the public minute midpoint through the scenario clock. An odd number of ticks cannot be split equally.

For ordered edge intervals `[a,b]` and `[c,d]` with `b < c`, `access.window.duration` gives the tight range `[c − b, d − a]` for a difference of times chosen from these intervals. A domain clip fixes one time. These real theorems assume the corresponding edges lie inside their brackets. They leave event existence, multiplicity, sampling completeness, clock rounding, implementation correspondence and model errors open.

### Interval totals

`access.interval.accumulate` uses signed integer offsets on one TAI grid and a checked unsigned sum. The Lean theorem `Stkcraft.interval_accumulation` proves additivity at an interior split and preservation of the coverage plus gap invariant when the next positive span is assigned to exactly one side. The Rust sweep checks conservation before returning. The proof assumes ordered ticks. It leaves endpoint quantization, sorting, grouping by object, machine arithmetic and correctness of the input windows open. A time grid with nanosecond spacing cannot establish nanosecond accuracy for the underlying orbit.

### Fixed-width model for one interval

`Stkcraft.interval_u128` covers all `i128` endpoints and `u128` starting totals. Endpoints are nanosecond offsets on one TAI grid. The model encodes endpoints modulo 2¹²⁸, uses signed order to select the subtraction direction and proves that the absolute difference fits in 128 unsigned bits. Comparing the low word of the sum with the previous total detects a carry. A positive interval returns its width and the new total when the exact sum is below 2¹²⁸, including the maximum representable value. Empty or reversed intervals and overflow return no pair.

The Rust entry point `accumulate_interval_ns` uses [i128::abs_diff](https://doc.rust-lang.org/std/primitive.i128.html#method.abs_diff) and [u128::checked_add](https://doc.rust-lang.org/std/primitive.u128.html#method.checked_add). `cargo xtask mathlib` checks the signature, arithmetic expressions and return order. It also checks the source, checker, theorem and registered input digests in the [evidence file](../../crates/mathlib/interval-machine.json). After reviewing a formula, model or checker change, regenerate with `cargo xtask lean --write-evidence` and replay with `cargo xtask lean`. The axiom audit allows only `propext`, `Classical.choice` and `Quot.sound`.

Pass the retained formula input digest to `stkcraft_mathlib::interval_machine::checked_for` in Rust. An exact search for `access.interval.accumulate` exposes the same record under `formula.evidence.fixedWidthModel`. Runtime queries match the embedded evidence. Source checks and Lean replay run during development. Equivalence to Rust primitive semantics, diagnostic effects and compiler output remains open, as do endpoint quantization, disjointness and event completeness.

### Checking one timeline archive

Keep the exact compact JSON bytes from `timeline.compute` with `includeTransitions: true` and an independently retained SHA-256. Use the result alone, without the MCP or HTTP envelope, whitespace changes or a trailing newline. A digest computed from the same untrusted file only checks consistency.

1. With the `access-evidence` feature, call `stkcraft_compute_api::timeline::durations::checked_durations(bytes, expected_sha256)`. The Rust reader verifies the source contexts, ordered IDs, formula reference, query, grouped transitions and reported intervals on the common TAI grid. It returns `None` on rejection. A verified empty series has zero rows. The reader does not establish the intended scene or filters. Retain the original query and snapshot separately.
2. For a local proof run `cargo xtask lean --timeline <file> <sha256>`. Supply one to eight distinct file and lowercase digest pairs. The tool rejects an entire batch on error. Each file is limited to 32 MiB and 128 total source and derived spans to bound proof generation. It reads local files only. No secrets, path names or JSON strings enter the generated theorem.
3. Compare `resultSha256`, `sourceSetSha256`, `formulaInputsSha256` and the exact integer statement in `leanSource`. Source rows follow `intervalReport.sources`, then union, intersection, gaps and optional coincidence. Lean checks positive widths, ordering, non-overlap, bounds, integer sums and coverage plus gaps. The proof concerns those numbers. Extraction, classification, completeness, model error and Rust refinement remain outside the proof. The compiler checks the declarations and the audit requires empty axiom lists for these instances.

The separate `Stkcraft.timeline_group` lemma concerns one simultaneous update and duplicate votes. Its digest is in `formula.evidence.timelineAudit.finiteSetLemma` for an exact `knowledge.search` on `access.interval.accumulate`. The solver also uses the accumulation formula in `report.preview`. A preview alone cannot supply timeline source and transition evidence. Local timeline certificates do not enter the registry, project file or product binary.

### Partition of coverage and gaps

[STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) describes union and two-list difference for ordered intervals. Here `any` is the union of the source windows. Subtracting that union from the analysis interval yields `gaps`. STKCraft uses half-open intervals on one TAI nanosecond grid. Touching coverage runs merge and the stop tick contributes no extra duration. No coverage leaves one full-domain gap. Continuous coverage leaves no gaps. These conventions apply to integer durations in a report. They say nothing about the geometric solver's treatment of instantaneous events.

Report generation and archive replay call `stkcraft_mathlib::partition::checked_partition`. Supply the analysis start and stop offsets and two chronological iterators. Each row is a triple `(i128, i128, u128)` of start offset, exclusive stop offset and width in ns. The cursor starts at the lower bound. Exactly one lane must start there at each step. The checker verifies positive widths, alternation, adjacency, the final endpoint, exhaustion of both lanes and conservation of duration. It accepts up to 20,000 coverage runs and 20,001 gaps. A failure returns `None`. Success gives the first lane, run count and both totals.

`Stkcraft.timeline_partition` uses induction over contiguous positive runs of arbitrary list length. It proves that the two totals sum to the domain length. At every integer tick the combined hit count is one inside the domain and zero outside. Rust additionally requires a nonempty domain and coalesced runs. The theorem leaves the source classification of each tag open.

Use the compact originals and independent pins from the previous section with `cargo xtask lean --partition <file> <sha256>`. Supply one to eight archives with at most 128 merged coverage and gap rows each. A limit violation rejects the batch. For each file verify the ordered rows, domain and totals in `leanSource`, declaration and result digests, source set, formula digest and both model and Rust source digests in `formula.evidence.timelineAudit.partition`. The five instances and general theorem use `propext`, `Classical.choice` and `Quot.sound`. The original `--timeline` still requires empty axiom lists. The partition claim excludes source classification, endpoint quantization, missed events, physical accuracy and Rust refinement.

### Duration selection

The [timeline command](runtime-and-data-services.md) uses the difference of integer TAI offsets as the width. Source windows use estimated event times. Merged lanes use opening and closing boundaries after grouping all simultaneous changes. Missing lower and upper limits become 0 and 2¹²⁸ − 1 respectively. Original rows with checked positive widths satisfying both bounds retain their order. Selection creates no new gaps.

`Stkcraft.duration_selection` uses induction over arbitrary lists of integer widths and a natural starting index. It proves strictly increasing indices and membership of each ordinal and width pair exactly when the original list contains it and both inclusive bounds hold. It also proves equality of the sum of the retained widths and an accumulator excluding out-of-range rows. The product starts numbering at one. Replay the proof and axiom audit with `cargo xtask lean`. For an exact query on `access.interval.accumulate`, inspect the source and theorem hashes and scope in `formula.evidence.timelineAudit.durationSelection`. Endpoint quantization, source classification, event completeness and Rust refinement remain open.

### First and last selections and the coverage partition

`Stkcraft.ordinal_selection` uses `Stkcraft.duration_selection`. The retained length is the smaller of the requested count and the number of duration matches. The original ordinals are strictly increasing and the widths satisfy the bounds. The eligible list splits into a prefix, the retained block and a suffix. The prefix is empty for a leading selection and the suffix is empty for a trailing selection. The three duration sums recover the eligible total.

`Stkcraft.ordinal_partition` assumes a contiguous partition of positive half-open runs and a nonnegative lower duration bound. Retained coverage and gap durations are nonnegative and bounded by their respective full totals. Adding the excluded duration from each lane recovers the exact domain length. Each instant inside the domain still belongs to exactly one run in the original partition. This does not establish event detection completeness.

`cargo xtask lean --timeline <file> <sha256>` accepts one to eight compact JSON replies with `includeTransitions`. Keep each digest separately from the bytes. Each reply may contain at most 128 source and derived intervals combined. For a declared `ordinalSelection`, replay the complete archive and index, then check the eligible count, original ordinal list and selected duration sum per lane using integer widths. Each applicable output identifies the index checked. Coordinates, orbit predictions and event epochs remain inputs.

`cargo xtask lean` checks the Rust-hosted models against pinned mathlib4 and audits each declaration’s axioms. `cargo xtask mathlib` checks offline bindings only. The knowledge entry `timelineAudit.ordinalSelection` records scope and source and model digests. Full Rust refinement remains open.

### Grouping across gaps

`Stkcraft.gap_groups` assumes increasing original ordinals and ordered non-overlapping intervals. A right fold over the retained rows builds nonempty groups. Expanding the result recovers the original input to that fold in order. Every internal boundary satisfies the joining rule. Every cut fails it. Missing ordinals and exact threshold equality always cause a cut. Telescoping the differences gives each span as the sum of selected widths and internal gaps.

Use `cargo xtask lean --groups <at-least|at-most> <ns> <file> <sha256>` with the same file and row budgets as `--timeline`. For each lane the kernel evaluates the declared duration and ordinal filters on integer endpoints and compares the resulting group members, endpoints, gaps and durations with Rust. Each file requires an empty instance axiom list. The general proof uses the audited set of `propext`, `Classical.choice` and `Quot.sound`. The proof does not certify the original physical events or the compilation of Rust.

For an archived `gapGrouping`, pass the original direction and threshold explicitly with `--groups`. The plain `--timeline` mode rejects grouped files. Rust checks all digests, parents and lane identities and compares every archived group to the values used in the proposition. `outputs[].gapGrouping.contextSha256` identifies that index. Lean recomputes the numeric claims independently. It does not certify JSON parsing, SHA-256, caller intent or snapshot freshness. An ungrouped archive can still be evaluated locally with `--groups` and has no archived grouping digest.

Query `knowledge.search` for `access.interval.accumulate` to read `formula.evidence.timelineAudit.gapGrouping`. It records the Rust and model digests, boundary semantics and outstanding checks. On-demand instances do not increase the registry's certified output or proved algorithm counts.

### Two-source differences and touching boundaries

For every integer instant, `Stkcraft.pair_difference` proves the left-only and right-only predicates, their disjointness and the symmetric difference predicate in both orders. Lean removes excluded intervals one by one, sorts by start and joins adjacent results. Rust tracks both source states at each change. For arbitrary x < y < z, the independent `Stkcraft.pair_touch` proves that XOR of [x,y) and [y,z) in either order gives [x,z) and preserves the sum of durations. This boundary regression is independent of observation samples.

Retain the compact result and an independent SHA-256 as described in [two-source queries](runtime-and-data-services.md). Run `cargo xtask lean --timeline <file> <sha256>`. For grouped files use `--groups` with the exact rule. The usual limits apply, up to eight files, 32 MiB each and 128 source and original derived spans per file. Each difference lane contains at most the combined number of source spans for the pair.

Inspect the ordered sources, context, three endpoint lists and total nanoseconds in `outputs[].difference`. Instance claims recompute both differences and XOR from integer endpoints and check the sum with an empty instance axiom list. The batch reports previous checks in `baseScope`. Only files carrying the index have the additional `differenceScope`. Rust checks the source binding, original change references, digests and request intent. Query `access.interval.accumulate` and inspect `formula.evidence.timelineAudit.difference`. The claims exclude Rust refinement, physical models, quantization error and event search completeness.

## Local axes and attitude

`frames.rotation.enu` follows the direction convention of [EPSG 9836](https://epsg.io/9836-method). Given two unit sine and cosine pairs, `Stkcraft.local_enu` proves that the east and north rows are orthonormal and that their cross product points up. At a pole the supplied meridian sets the horizontal axes. Callers subtract the origin before rotating a displacement.

`frames.rotation.quaternion` follows [NAIF M2Q](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/m2q_c.html). For a unit quaternion, `Stkcraft.rotation_quaternion` proves that each of the four candidates from the trace and diagonal entries equals four times the corresponding squared component, and at least one candidate is at least one. Rust separately checks unit norm and all nine components reconstructed from the basis vectors with a dimensionless absolute tolerance of `64 × f64::EPSILON`. This budget only checks numerical interoperability. Off-diagonal recovery, roundoff and physical orientation accuracy remain open.

## WGS84 inverse and reference frames

[EPSG 9602](https://epsg.io/9602-method) gives the geometry of geographic and geocentric coordinates. Set p = hypot(x,y), q = 1−e², N equal to the prime vertical radius of curvature and t = h/N. Substitution in the meridian equations gives

`p²/(1+t)² + q z²/(q+t)² = a²`.

Away from the centre, the left side decreases strictly for t > −q. `Stkcraft.geodetic_inverse` proves at most one multiplier on this branch and recovers the meridian coordinates using projected height at an exact latitude fixed point. Convergence within 12 iterations, rounding and boundary decisions remain open. In the equatorial plane with 0 < p < ae² the two nearest points lie in opposite hemispheres. The previous iteration stopped immediately at a more distant equatorial stationary point. `frames.geodetic.inverse` now requires h > −qN. Longitude on the axis defaults to zero in this helper and the basic satellite subpoint. It remains undefined in kinematic subpoints and LLA reports. The motion calculation has the stronger restriction h > −qa.

The [P03 paper by Capitaine et al.](https://www.aanda.org/articles/aa/pdf/2003/48/aa4068.pdf#page=16) supplies the equatorial angles and mean obliquity. Lean equates the relevant arcsecond polynomials in equations 39 and 40 with nested integer forms. The Rust precession angle function accepts TT seconds from J2000. Obliquity and the equinox projection accept TT Julian centuries. Independent integer evaluation covers five integral century inputs only. It gives no physical extrapolation accuracy.

`frames.equinoxes.principal` contains the classical projection whose magnitude is bounded by that of longitude nutation. Complementary terms are omitted. The three passive rotations in `frames.bias.j2000` preserve length. Direction and bias values require separate checks against the [IERS Conventions](https://www.iers.org/iers/en/publications/technicalnotes/tn36) and a reference matrix. These theorems do not establish the CIO Earth orientation chain.

## Elliptic Kepler evidence

For 0 ≤ e < 1 and real M, `Stkcraft.kepler_solution` proves existence and uniqueness within [M−e,M+e]. On the positive principal branch the bracket tightens to [M,min(π,M+e)]. For any unwrapped candidate x and residual estimate r within δ of x−e sin(x)−M, the forward error is at most (|r|+δ)/(1−e). The bound deteriorates near e=1. A rounded zero residual alone supplies no value of δ.

The Rust solver retains a signed principal angle, uses Newton steps strictly inside the bracket and falls back to bisection. It rejects exhaustion after 128 iterations. Near periapsis it evaluates E−sin(E) through degree 17 for |E| ≤ 0.5 and uses the half-angle identity for 1−cos(E). The real alternating-series remainder is bounded by |E|¹⁹/19!. This does not include rounding, argument reduction or input uncertainty. The conditioning issue is discussed in [Tommasini and Olivieri 2022](https://doi.org/10.1051/0004-6361/202141423). The classical element terminology follows [STK public documentation](https://help.agi.com/stk/content/stk/vehSat_coordType_classical.htm).

`stateContext.sources[].ellipticKernel` carries the scope and formula digests for classical relative states, TLE TwoBody, J2/J4 secular positions and HPOP initialization. Match each ID and digest against the corresponding knowledge record. TLE mean elements remain an approximation on this path. The mission service still differentiates the moving orbital plane for secular velocity. SGP4, SDP4 and OEM samples use separate paths. The element digest also covers the Rust rotation module. Higher-level callers remain outside the proof.

## Proof for one output

[Kepler.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/Stkcraft/Kepler.lean) checks the two-body equation at the epoch of [Vallado et al., AIAA 2006-6753 Rev 3, p. 32, case 00005](https://celestrak.org/publications/AIAA/2006-6753/AIAA-2006-6753-Rev3.pdf#page=32). After parsing the published elements, Rust supplies the following IEEE 754 binary64 values for eccentricity, mean anomaly and the computed eccentric anomaly. Both angles use radians.

| Quantity | Hexadecimal bits | Exact rational |
|---|---|---|
| e | `3fc7cdc1bf5290c7` | 6700156486586567 / 36028797018963968 |
| M | `3fd59679cc8481a5` | 6076424377368997 / 18014398509481984 |
| x | `3fda59d48575d23e` | 7417118701507134 / 18014398509481984 |

Lean applies `Real.sin_bound` to sin(x / 3¹¹) and checks eleven triple-angle steps with rational inequalities to enclose sin(x). Intermediate numbers merely propose intervals. The residual bound gives |x−E| ≤ 10⁻¹⁵ rad for the unique real root E with these exact inputs. The bound covers the total discrepancy of this output from that root without assumptions about the runtime sine implementation. It excludes conversion of printed decimal elements to the inputs, different inputs, state vectors, SGP4 and physical orbit errors.

`cargo xtask lean` reruns the Rust solve, decodes the significands and exponents into an exact rational claim and checks its type and axioms in Lean. The Kepler digest includes the output certificate. Rust consumers call `stkcraft_mathlib::evidence::kepler_output(e, m, x, max_error_rad)`. MCP exposes `verification.certifiedOutputs` in `knowledge.status` and `evidence.scopedProof.certifiedOutput` on exact formula search. A single bit change, a different branch or an invalid or tighter tolerance prevents reuse. The algorithm remains `unproved`.

## Signed output checks

[KeplerInterval.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/Stkcraft/KeplerInterval.lean) checks the five additional binary64 triples for case 00005 at −40, −15, +15, +40 and +59 minutes relative to its epoch. These are derived TwoBody inputs, not published SGP4 outputs. Each exact triple has an absolute eccentric anomaly bound of 10⁻¹⁵ rad. The engine replay test checks the actual signed solver trace against each record. TLE epoch DDD.dddddddd retains the original digits. Each fractional tick is 864,000 ns. An edited epoch field takes precedence over stale source text.

The Rust development tool selects a common denominator of 2ᵖ × 3ⁿ to represent the binary64 magnitudes exactly. It rounds the lower sine endpoint down and the upper endpoint up. Lean checks the initial small-angle enclosure, every triple-angle transition, the final residual inequalities and reflection for negative angles. Kepler certificates are still generated offline. The verifier and the runtime covariance check share num-bigint and its dependency num-integer under MIT OR Apache-2.0. Rust decoding, the compiler, upstream caches, original data and the model remain separate trust boundaries.

`cargo xtask lean --kepler 0.1859667 -1.5518685050737107 15` accepts one to sixteen triples of eccentricity, signed principal mean radians and a decimal exponent k from 1 to 36. Pass each value as a separate string to prevent rounding by the shell. Check the returned hexadecimal bit patterns. The requested bound is 10⁻ᵏ rad. Input means must already be within the binary64 [−π, π] interval. Each proof uses at most 32 triple-angle transitions. As e approaches one, division by 1−e can make the bound inconclusive. Neither a rounded zero nor an inconclusive bound authorizes an accuracy claim. The batch returns JSON only after all claims and axioms pass. The JSON includes the generated Lean text and SHA-256. Local checks leave the catalogue unchanged.

In read-only MCP use `knowledge.search` with the exact formula ID. Match all three bit strings and the tolerance in `scopedProof.certifiedOutput` or one entry of `scopedProof.additionalOutputs`. These records are independent. Never reuse a nearby timestamp or an equivalent wrapped angle.

## Time and interpolation call paths

- The SPK type 9 and 13 reader calls `centred_window` on TDB seconds past J2000. Odd counts use the nearer node. Equal rounded distances require comparing the discarded parts before deciding an exact tie. See [NAIF SPK Required Reading](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html) and [FastTwoSum](https://www.tuhh.de/ti3/paper/rump/RuOgOi08.pdf#page=4). The theorem proves index bounds and ordering given exact residuals. It does not prove binary64 extraction. OEM uses integer TAI epoch differences before conversion. The cubic helper delegates to the two-node derivative interpolator.
- Public time helpers use a supplied offset or an equal-day proleptic Gregorian calendar. Chrono validates dates and recovers civil fields. The [USNO integer day-number reference](https://aa.usno.navy.mil/faq/JD_formula) supplies an independent test for Gregorian dates. The mission clock uses integer TAI, leap data and Chrono separately. Its UTC leap labels do not pass through these scalar helpers. No historical calendar cutover is implied.

## Independent checks

The vertical zonal identity removes a division by latitude sine. The [published potential and Legendre definitions](https://faculty.washington.edu/mesbahi/wordpress/wp-content/uploads/2016/12/SDAC_Exercises.pdf#page=49) give a separate equator check. Differencing the scalar potential at ISS ephemeris positions tests numerical consistency. It does not measure the Earth's field or certify an orbit propagator.

## AI and reproducibility

Use `stkcraft_mathlib::evidence::records()` with `formulas::registry()`, or read `knowledge/mathlib/registry.json`. For read-only MCP, use `knowledge.status` and `knowledge.search` with `query` equal to the formula ID, such as `orbit.forces.j2j4`. The response includes `formula.source` and `formula.evidence`. Cite the theorem statement, scope, assumptions, units, revision, digest and `remaining`. Each record names the Rust test in `regression` and its local acceptance criterion in `testReferences[].tolerance`. The syntax check verifies that the test exists. Test logs supply run results. Missing records, unknown provenance, unresolved applicability or an unproved path are unverified. Never infer STK agreement from these checks.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-28 | minor | P2dq Verify the scale chosen for finite binary64 fields. |
| 2026-12-28 | minor | P2dp Check the full integer covariance recursion. |
| 2026-12-23 | minor | P2bp Document difference, XOR and handoff claims. |
| 2026-12-23 | minor | P2bm Bind archived groups to explicit offline checks. |
| 2026-12-23 | minor | P2bl Document gap grouping proofs and knowledge lookup. |
| 2026-12-23 | minor | P2bi Check ordinal selection and coverage duration bounds. |
| 2026-12-23 | minor | P2bf Verify duration selection ordinals, bounds and totals. |
| 2026-12-23 | minor | P2be Check the half-open partition of coverage and gaps. |
| 2026-12-23 | minor | P2bd records the fixed-width interval model, source checks and Rust query scope. |
| 2026-12-23 | minor | P2bc checks exact TAI durations for pinned timeline archives. |
| 2026-12-22 | minor | P2ap checks the regular inverse branch and registers the frame functions. |
| 2026-12-22 | minor | P2ao checks signed output intervals and adds time and interpolation claims. |
| 2026-12-22 | minor | P2an adds exact binary64 values, the one-output Kepler error theorem and its scope. |
| 2026-12-22 | minor | P2am adds the elliptic inverse bound and state-specific formula references. |
| 2026-12-22 | minor | P2al scoped proofs, Rust bindings, open inventory and evidence for AI |
| 2026-11-08 | major | Initial version: Lean 4/mathlib4 formal layer, proof list, FormulaSpec extension, release gate, licensing and boundaries |
| 2026-11-08 | minor | Recorded owner confirmation: formal-layer boundary, V0.1.0 proof scope, quarterly upgrade policy |
