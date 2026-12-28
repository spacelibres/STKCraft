# STKCraft formal layer (M17)

Lean 4 + mathlib4 formalisation of the core identities listed in
[../docs/formal-methods.md](../docs/formal-methods.md).

## Offline proof verification

For the independent provider workflow see the [F2 integration standard](../docs/en/module-assembly.md).
From the Rust host, `cargo xtask lean --provider <reviewed-checkout> --export-bundle <new.json>`
requires the external sources to reproduce the existing host bindings before Lean starts.
If the host has no local Lake cache, set `STKCRAFT_LAKE_PACKAGES` to the absolute path
of the operator's trusted packages directory. Provider mode cannot write host evidence.
Only the data checker `cargo xtask mathlib --check-bundle <file> <reviewed-sha256>` takes a bundle.

Install the toolchain selected by `lean-toolchain`. In this directory prepare the pinned Lake dependencies and their compiled modules with `lake exe cache get`. Keep `lake-manifest.json` unchanged. A clean cache build may take considerably longer. On Windows the repository-local Lean 4.7.0 distribution under `dist/` also works.

From the workspace root run `cargo xtask lean`. The task checks compiler and dependency revisions, recompiles Basic, Scientific, Kepler and KeplerInterval and imports the package root for per-theorem axiom checks. It decodes the published case's three binary64 bit patterns as exact rationals, replays the Rust solution and type-checks the resulting output claim against `Stkcraft.kepler_00005`. See [the proof](Stkcraft/Kepler.lean). Upstream compiled modules are trusted build inputs. No Lean dependency enters the Rust runtime.

To verify other signed principal inputs offline, run `cargo xtask lean --kepler 0.1859667 -1.5518685050737107 15` from the workspace root. Each triple gives eccentricity, signed mean radians and an absolute error requirement of 10 to the negative power of the last integer, in radians. Supply 1–16 triples with powers from 1 to 36. The solver receives already reduced binary64 inputs in [−π,π]. Requests outside the domain or beyond the available enclosure fail. Only successful runs emit JSON with the exact bits and generated proof text for each case. The text assumes `import Stkcraft.KeplerInterval`. The temporary build contains the requested values. Do not commit it or treat a custom request as a registered certificate.

To revise a proof, change the corresponding scoped proposition in `Stkcraft/Scientific.lean`, then run `cargo xtask lean --write-evidence` and review the changed evidence. See [formal methods](../docs/en/formal-methods.md) for the offline drift check and the separate, currently failing whole-algorithm gate.
