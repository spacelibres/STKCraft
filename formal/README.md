# STKCraft formal layer (M17)

Lean 4 + mathlib4 formalisation of the core identities listed in
[../docs/formal-methods.md](../docs/formal-methods.md).

## Status

**Blocked on toolchain availability in the build environment.** Lean 4 is not installed and the
GitHub release downloads for the Windows toolchain (v4.7: 249 MB, v4.9: 278 MB, v4.35: 902 MB)
time out or stall at a few tens of MB. No proof in this directory has been compiled yet; do not
claim any identity as proved.

## Build (when the toolchain is available)

```sh
elan toolchain install leanprover/lean4:v4.7.0
lake exe cache get
lake build
```

Then add `Stkcraft/Frames.lean`, `Stkcraft/Orbit.lean`, `Stkcraft/Geodesy.lean`,
`Stkcraft/Interval.lean` and the theorem registry used by `cargo xtask lean`. The product never
links Lean; see [../docs/adr/0007-mathlib4-lean.md](../docs/adr/0007-mathlib4-lean.md).
