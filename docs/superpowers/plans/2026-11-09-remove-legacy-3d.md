# Remove obsolete software 3D implementation

**Goal:** Complete the next G05/G07 and P2 cleanup identified in the foundation audit: remove the independent software 3D renderer after the map and 3D consumers have migrated.

**Architecture:** Keep `universe::WorldSnapshot`, `Camera3d`, GPU geometry and the explicitly resolved 2D map as the only scene paths. Move only the preview sampling periods needed by the unified 3D renderer out of the obsolete solar overview. Retain genuinely shared 2D scene primitives, image export, view controls and catalog types; remove old position, picking, sky, globe and orbit functions once their production and test callers have been reconciled.

**Constraints:** No compatibility shim or ad-hoc propagation; no change to 2D/map behavior, host state, frame conversions or user resources. No extra Cargo target accumulation. Every finished increment gets a PATCH version, bilingual changelog, complete `cargo xtask ci`, and a commit.

1. [x] Add unified 3D regression coverage for the outer-planet overview and scene coordinates using the shared world/camera pipeline; run it before removing the old overview.
2. [x] Replace the overview's sole remaining period-table dependency and delete the obsolete solar renderer and its superseded software-only tests.
3. [x] Trace old software 3D helpers against production 2D/UI callers. Remove obsolete entry points and exclusively owned helpers and replace valuable behavior checks with unified-renderer or map tests.
4. [x] Run targeted rendering/UI tests, inspect native offscreen output, and verify WASM and the complete quality gate. Record remaining limitations, update both changelogs and version, review and commit.

A regression also exposed a G05 inconsistency: kernel-resolved bodies received analytic orbit previews. The unified renderer now suppresses that misleading preview and reports it unavailable until kernel samples are actually provided.
