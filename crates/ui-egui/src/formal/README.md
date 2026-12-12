# STKCraft formal layer (M17)

Lean 4 + mathlib4 formalisation of the core identities listed in
[../docs/formal-methods.md](../docs/formal-methods.md).

## Status

**Built.** The package pins Lean **v4.7.0** and mathlib4 **v4.7.0**. Ten core identities compile
with mathlib4 (quaternion associativity and units, interval intersection/union commutativity,
Kepler zero-eccentricity identity, Pythagorean identity, exponential addition, absolute-value
multiplicativity). No `sorry` remains.

The product never links Lean; this is a development-time proof artefact
(see [../docs/adr/0007-mathlib4-lean.md](../docs/adr/0007-mathlib4-lean.md)).

## Toolchain

This checkout keeps the Windows Lean 4.7 release under `dist/lean-4.7.0` (gitignored) and the
mathlib cache under `dist/home/.cache/mathlib`. `cargo xtask lean` finds that toolchain when
`lake` is not on `PATH` and runs `lake build` in this directory. CI does not run Lean
(house rule: shared CI stays shared; this is a release-time owner-run gate).

```sh
cargo xtask lean
```

To rebuild elsewhere: install `elan` + `leanprover/lean4:v4.7.0`, run `lake update`,
`lake exe cache get`, then `lake build`.
