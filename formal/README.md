# STKCraft formal layer (M17)

Lean 4 + mathlib4 formalisation of the core identities listed in
[../docs/formal-methods.md](../docs/formal-methods.md).

[Osculating.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Osculating.lean) supplies seven real conic identities for classical elements. Its reviewed digest is checked separately from the 48 scoped formula claims. See the [assumptions](../docs/en/formal-methods.md#p2eo).

## Offline proof verification

The fourth separate file [CkHistory.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkHistory.lean) covers ordered search, resetting both histories, gap ties and the fixed subtype 1 derivative rate law. Audit each of the eight reports against its exact axiom set. The host uses the native reader, so the reset precondition is not satisfied by default.

The extra [CK layout file](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkLayout.lean) travels separately from the eight formula inputs. The host checks SHA-256 `1a9ed27569f9e8036342163fa8421763d5b8755eeee933ee2ccde399392ecdc9` against the Cargo input. `cargo xtask lean` compiles that file in the same isolated build and audits its seven names and axiom sets. Integer bounds only. No decoder, attitude or whole-algorithm certification.

The second independent file [Quaternion.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Quaternion.lean) has SHA-256 `b9a06fb6656fea23c857d748386ccd841580ac5118e6d78a57fa2cc2bc6ce97a`. The same verifier checks its seven real identities under a separate ordered list. It rejects a swapped file or audit report. Neither input changes the 48 formula claims. Binary64 behavior, interpolation and Rust correspondence remain outside the proofs.

The [CK clock input](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkWindow.lean) is independently pinned at SHA-256 `58757df42a375b6452028ddca8cfae5d6abd27f7916d412b0cecaaa65f1b5b34`. The host checks the original seven tick results and five additional statements about ET inversion, shifts, exact limits and jumps. The endpoint examples model two local grids. General floating-point correctness remains open.

For the independent provider workflow see the [F2 integration standard](../docs/en/module-assembly.md).
From the Rust host, `cargo xtask lean --provider <reviewed-checkout> --export-bundle <new.json>`
requires the external sources to reproduce the existing host bindings before Lean starts.
If the host has no local Lake cache, set `STKCRAFT_LAKE_PACKAGES` to the absolute path
of the operator's trusted packages directory. Provider mode cannot write host evidence.
Use `cargo xtask mathlib --check-bundle <file> <reviewed-sha256>` for a standalone file. The default check reads the package bytes against the host digest.

The eight proof inputs are maintained in [STKCraft-MathLib4 0.1.14](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/). Only the Rust verification tool depends on this pinned Git revision. Run `cargo fetch --locked` once before an offline build. Verify the provider digest through `knowledge.status.modules.formal` against an independent review record.

The verifier also checks the separate [PCK input](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/PckConstants.lean) and all seven axiom reports. See the [mathematical conditions](../docs/en/formal-methods.md) and the distinct priority evidence.

The verifier builds the reviewed Scientific module before checking the eight [binary64 declarations](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Binary64.lean). They use its packed-word decoder. A nearest-even certificate concerns one rational and one finite nonnegative encoding.

The seventh geometry source [Decimal64.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Decimal64.lean) · SHA-256 `08e1433f1f92c9f0b9923fc3cf3a1375e0797a70a3ab208e57d09d23885b1f43` imports Binary64. Use `cargo xtask lean --pck <file> <sha256> ...` to check final GM and RADII tokens from independently pinned standalone files. Numerical literals go to Lean on stdin. The local report separates per-token rounding from field acceptance. See [the limits](../docs/en/formal-methods.md).

Use the provider's [Lean toolchain](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/lean-toolchain) and [Lake manifest](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/lake-manifest.json). Prepare the matching dependencies in the reviewed provider checkout with `lake exe cache get` from its formal directory. Point `STKCRAFT_LAKE_PACKAGES` at the absolute packages path. The host also supports an existing `formal/.lake/packages` cache and a matching Windows compiler under `dist/`.

From the workspace root run `cargo xtask lean`. The task checks compiler and dependency revisions, recompiles Basic, Scientific, Kepler and KeplerInterval and imports the package root for per-theorem axiom checks. It decodes the published case's three binary64 bit patterns as exact rationals, replays the Rust solution and type-checks the resulting output claim against `Stkcraft.kepler_00005`. See [the proof](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/Stkcraft/Kepler.lean). Upstream compiled modules are trusted build inputs. No Lean dependency enters the Rust runtime.

To verify other signed principal inputs offline, run `cargo xtask lean --kepler 0.1859667 -1.5518685050737107 15` from the workspace root. Each triple gives eccentricity, signed mean radians and an absolute error requirement of 10 to the negative power of the last integer, in radians. Supply 1–16 triples with powers from 1 to 36. The solver receives already reduced binary64 inputs in [−π,π]. Requests outside the domain or beyond the available enclosure fail. Only successful runs emit JSON with the exact bits and generated proof text for each case. The text assumes `import Stkcraft.KeplerInterval`. The temporary build contains the requested values. Do not commit it or treat a custom request as a registered certificate.

Revise propositions in the independent provider and review the statement, inputs, assumptions and allowed axioms there. Update the host pins and the matching reviewed scope together. Run `cargo xtask lean --write-evidence` for the host bindings, inspect the diff and repeat the normal audit. See [formal methods](../docs/en/formal-methods.md) for the separate whole-algorithm gate.
