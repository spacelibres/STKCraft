> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# ADR 0007: mathlib4/Lean 4 as the formal layer, not a runtime math library

- **Status:** Accepted (2026-11-08); the owner confirmed three points (formal-layer boundary, V0.1.0 proves only 10–15 identities, quarterly mathlib4/Lean upgrades)
- **Date:** 2026-11-08
- **Scope:** From V0.1.0 (the proof scope expands progressively)
- **Related:** [formal-methods.md](../../formal-methods.md), [mathlib.md](../mathlib.md), [architecture.md](../architecture.md), [gaps.md](../../gaps.md)

## Context

The project needs "every formula has a source and is auditable". The previous plan was a self-built Rust formula
registry (`FormulaSpec`) plus test vectors; the user asked to adopt
[mathlib4](https://github.com/leanprover-community/mathlib4) (a Lean 4 formal mathematics library).

Facts: mathlib4 is a theorem-proving library, not a numerical library; it has no SGP4/HPOP/access geometry and no
stable Rust ABI. Embedding the Lean runtime in the product would bring a GB-scale toolchain, long builds, no WASM
support and a new security surface; "auto-extracting formulas into Rust" is also infeasible.

## Decision

1. **Two mathematical layers.** The runtime numerical layer is Rust's `stkcraft-mathlib` (executable, publishable,
   MIT OR Apache-2.0); the formal layer is `stkcraft-formal` (Lean 4 + pinned mathlib4, Apache-2.0), which only
   does definitions and proofs.
2. **mathlib4 never enters the product.** Never linked, never bundled, never requiring users to install Lean; the
   product binary contains no Lean runtime or `.olean`; WASM is unaffected.
3. **FormulaSpec gains proof references.** `lean` (project/module/theorem/mathlibRev) and `proofStatus`
   (proved/unproved/not-formalizable); a core formula without a proof status fails validation.
4. **Honest proof scope.** V0.1.0 proves only 10–15 core identities (rotations/quaternions, coordinate chains,
   Kepler root uniqueness, ellipsoid/geodetic identities, interval arithmetic, etc.); it does not claim to prove
   the whole SGP4/HPOP algorithm.
5. **The proof gate is not in shared CI.** House rule 11 requires CI to call only craft-common-actions; the Lean
   build is an owner-run pre-release gate (`cargo xtask lean`) whose result is written into the release checklist;
   CI only does lightweight consistency checks of the `formal/` manifest and references.
6. **Licence and attribution.** mathlib4/Lean are Apache-2.0 (on the allowlist); only lake pulls the pinned commit,
   never copying source; original proofs in `formal/` ship with the repository under Apache-2.0.

## Consequences

- **Correctness/auditability:** core identities have machine-checked proofs; reports, the knowledge pack and AI
  can show `proved/unproved`.
- **Cost:** M17 60–100 h (package, pinned toolchain, 10–15 proofs, xtask, documentation); build caches at GB scale;
  mathlib4 upgrades need separate PRs.
- **Scope boundary:** numerical accuracy still needs public benchmarks and the STK oracle; a proof is not proof
  that the numerical implementation is correct.
- **Maintenance:** pinned mathlib4 with a fixed upgrade window; broken proofs are fixed with priority but do not
  block feature releases (unless a core identity fails).

## Alternatives

- **A. Embed the Lean runtime into Rust (FFI):** rejected. Size/build/ABI/WASM/security surface are unacceptable,
  and there is no stable embedding API.
- **B. Auto-extract Lean to Rust:** rejected. No mature path for numerical algorithms, generated code is not
  auditable, performance is uncontrolled.
- **C. Replace the Rust numerical layer with Lean:** rejected. A proof library is not a numerical library and
  cannot carry real-time orbit computation.
- **D. mathlib4 as a Cargo/build dependency:** rejected. It is not a Rust crate, the toolchain is too heavy, and
  it violates "the product is pure Rust".
- **E. Keep only the self-built FormulaSpec without mathlib4:** rejected. The user explicitly asked to adopt
  mathlib4; formalization has real value for core identities.

## Confirmation record

2026-11-08, owner confirmed: ① mathlib4/Lean 4 serve only as the formal layer and are never embedded in the product
runtime; ② V0.1.0 proves only 10–15 core identities and does not promise the whole SGP4/HPOP algorithm; ③ pinned
mathlib4/Lean are upgraded by maintainers quarterly through separate PRs. The V0.1.0 scope is frozen accordingly.

## References

- mathlib4 (leanprover-community), Apache-2.0; Lean 4, Apache-2.0.
- [formal-methods.md](../../formal-methods.md), [mathlib.md](../mathlib.md), [docs/adr/0005-mathlib-and-skills.md](0005-mathlib-and-skills.md).
- Craft house rules: Rust only for native apps; CI stays shared.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: two mathematical layers, mathlib4 as proof layer only, FormulaSpec proof fields, release gate and alternatives |
| 2026-11-08 | minor | Owner confirmed boundary, proof scope and quarterly upgrades; V0.1.0 scope frozen |
