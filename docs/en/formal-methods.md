> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# Formal methods: Lean 4 + mathlib4 (Formal Methods)

STKCraft's mathematics has two layers: **runtime numerical implementations** (pure Rust, `stkcraft-mathlib`) and **formal specifications/proofs** (Lean 4 + [mathlib4](https://github.com/leanprover-community/mathlib4), `stkcraft-formal`). mathlib4 is a formal mathematics library, not a numerical library, and has no runtime directly callable from Rust — embedding it as a "math dependency" would bring a GB-scale toolchain, minute-scale builds and an uncontrollable runtime, so it is used only as a **development-time proof layer**.

## Why mathlib4 is used but not linked

- **What it provides**: formal definitions and theorems for real analysis, linear algebra, quaternions/rotations, interval arithmetic, number theory and order structures; it upgrades "formula provenance" from literature citations to **machine-checked theorems**.
- **What it does not provide**: SGP4, HPOP, access geometry, frame implementations or other spaceflight algorithms; nor a stable Rust ABI. It is not a numerical library.
- **Conclusion**: runtime remains Rust; mathlib4 is used to define and prove core identities and for FormulaSpec's `lean` references. The product binary does not link Lean, does not bundle the toolchain, and does not require users to install Lean.

## Formal project structure

```text
formal/                    # Lean 4 package (stkcraft-formal), Apache-2.0
  lakefile.toml            # depends on a pinned mathlib4 commit
  lean-toolchain           # fixed Lean version
  Stkcraft/
    Frames.lean            # rotation/quaternion/frame-transformation identities
    Orbit.lean             # Kepler equation, root uniqueness, etc.
    Geodesy.lean           # ellipsoid/geodetic identities
    Interval.lean          # interval arithmetic and access-interval properties
    Registry.lean          # formula id ↔ theorem name mapping (for xtask generation)
```

- `lake build` runs on a machine with Lean/elan installed; mathlib4 is pinned by commit (recorded in `formal/lakefile.toml` and this document); upgrades are separate PRs.
- Proof artifacts align with `stkcraft-mathlib` FormulaSpecs by id: `cargo xtask lean` reads `Registry.lean` to generate/validate the `lean` field.

## V0.1.0 proof scope (10–15 core identities)

| Formula id | Content | Form | Status |
|---|---|---|---|
| `math.quat.compose` | quaternion composition agrees with rotation composition | identity | proved (target) |
| `math.dcm.orthonormal` | direction cosine matrix is orthonormal with determinant +1 | identity | proved (target) |
| `frames.chain.assoc` | associativity of frame-chain composition | identity | proved (target) |
| `astro.kepler.unique` | Kepler equation has a unique root for 0≤e<1 | existence and uniqueness | proved (target) |
| `astro.kepler.monotone` | M → E is monotone | monotonicity | proved (target) |
| `geodesy.ellipsoid.norm` | relation between ellipsoid surface normal and geodetic latitude | identity | proved (target) |
| `geodesy.ecef.geodetic` | ECEF↔geodetic coordinates are inverses (non-polar) | inverse | proved (target) |
| `math.interval.intersect` | associativity and commutativity of interval intersection/union | algebraic law | proved (target) |
| `access.interval.order` | access intervals are ordered and non-overlapping | order property | proved (target) |
| `math.series.trunc` | truncation error bound for series (ephemeris interpolation) | error bound | target |
| Others (SGP4/HPOP numerical algorithms) | outside formal scope | — | unproved / not-formalizable |

"proved (target)" means a proof V0.1.0 will deliver, not one currently proved; unproved formulas must be marked `unproved` in FormulaSpec, and no claim that everything is formalized is allowed.

## FormulaSpec extension

`FormulaSpec` adds the following to its original fields (id, name, domain, symbolic/LaTeX, source, assumptions, units, implementation, tests, used_by):

| Field | Type | Meaning |
|---|---|---|
| `lean.project` | string | fixed `stkcraft-formal` |
| `lean.module` | string | e.g. `Stkcraft.Frames` |
| `lean.theorem` | string | e.g. `chain_assoc` |
| `lean.mathlibRev` | string | pinned mathlib4 commit |
| `proofStatus` | enum | `proved` / `unproved` / `not-formalizable` |

`cargo xtask mathlib` checks that core formulas have `lean` and `proofStatus`; `cargo xtask lean` builds proofs on the owner machine and checks Registry/FormulaSpec consistency.

## Toolchain and release gate

- Toolchain: Lean 4 + elan + lake; mathlib4 caches can be GB-scale and first builds slow, later builds incremental.
- **Not in shared CI** (house rule 11 requires CI to call craft-common-actions only); it is a **pre-release owner-run gate**: `cargo xtask lean` outputs build results and the theorem list, recorded in the release checklist. CI does lightweight checks only: the `formal/` manifest and Registry/FormulaSpec reference consistency.
- Release artifacts contain no Lean, mathlib4, `.olean` or toolchain; `formal/` sources ship with the repository (Apache-2.0).

## Licensing and attribution

- mathlib4, Lean 4: Apache-2.0 (within the Craft allowlist); definitions/proofs in `formal/` are original unless they cite a mathlib4 theorem.
- Do not copy mathlib4 source; dependencies are fetched by lake at a pinned commit. `NOTICE` records purpose and version.

## AI and the knowledge pack

- The knowledge pack's `mathlib.formulas[]` adds `lean`/`proofStatus`; AI answers about formulas must cite formula id, source and proof status (proved/unproved).
- AI must not present `unproved` as proved and must not claim SGP4/HPOP are formalized.

## Confirmed decisions (2026-11-08)

- mathlib4/Lean 4 are a **formal layer only**, not embedded in the product runtime; the product stays pure Rust.
- V0.1.0 proves **only 10–15 core identities**, with no promise for the full SGP4/HPOP algorithms.
- Pinned mathlib4/Lean are upgraded by maintainers **quarterly** in separate PRs; the upgrade window and proof-repair records go into the release checklist.

## Risks and boundaries

- Proof costs are high, mathlib4 APIs evolve quickly and the build environment is heavy; mitigation: V0.1.0 covers only core identities, pinned commits, separate proof PRs, never blocking features.
- Formal proofs do not imply numerical correctness: numerical accuracy still follows public baselines and the STK oracle.
- No Lean runtime/FFI is provided; embedding Lean later would need a new ADR and security review.

## Open verification

- Current mathlib4 and Lean versions (authoritative in lakefile/lean-toolchain).
- Which of the 10–15 identities already have reusable mathlib4 theorems and which need original proofs.
- Measured Lean build time/cache data (V0.1.0 target).

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: Lean 4/mathlib4 formal layer, proof list, FormulaSpec extension, release gate, licensing and boundaries |
| 2026-11-08 | minor | Recorded owner confirmation: formal-layer boundary, V0.1.0 proof scope, quarterly upgrade policy |
