# P1 mission-state service implementation plan

**Goal:** Resolve selected kernel states consistently across analysis and display without silently switching sources.

**Order:** First connect orbit reports and access sampling to a kernel-aware state resolver; next migrate scene states and eliminate duplicate propagation; then reconcile identity/host migrations, old projects and end-to-end entry points. Each verified increment updates both changelogs, bumps PATCH, runs `cargo xtask ci` and commits. No unsupported accuracy or STK parity is claimed.

**Constraints:** Absolute TAI epoch; ICRF km/km/s; frame transforms through `frames`; bounded sampling; selected SPK errors are propagated. Preserve scenario schema and existing non-kernel behavior. Keep numerical error sources and host origins explicit.

## First deliverable: kernel-aware analysis

- [x] Add an engine regression with an independent synthetic Earth-centered SPK and an explicit ground facility. Verify `object.state`, each report sample and an access interval use its known position, and a missing target fails.
- [x] Expose a scenario-layer state resolver contract, retain the existing scenario-only entry points, and pass the resolver through access interval sampling/refinement and reporting.
- [x] Resolve selected SPK through the engine's loaded kernel graph at each requested epoch. Transform to Earth-fixed coordinates through `frames`, including velocity from ±0.5 s transformations of the kernel position linearized with its velocity. Reject unavailable or unsupported frames/hosts rather than replacing data. The synthetic 1 mm/s comparison is not a mission-accuracy claim.
- [x] Run targeted engine/access/report tests, WASM and full CI; refresh generated knowledge and document limitations. Commit the verified version after reviewing the final diff.

## Next deliverable: host state consistency

- [x] Reproduce disagreement between the scene's kernel host and the analytically propagated spacecraft and surface state.
- [x] Rebase position and velocity using a valid host kernel state, keep analytic fallback for a missing segment, and reject a malformed selected host state.
- [x] Verify the full workspace. Commit after the final documentation and diff checks; the rendering implementation, indirect catalog hosts, other origins and complete provenance remain outstanding.

## Next deliverable: 3D scene consumers

- [x] Feed the 3D scene engine object and host states at each sample epoch in GUI, CLI and control PNG paths.
- [x] Reject frame, host and displayed-host mismatches; avoid bridging missing trajectory samples. Compare multiple epochs and inspect an offscreen image.
- [x] Run the full workspace gate; commit after the final documentation and diff checks. Retain outstanding 2D/legacy, indirect hosts, SPK tracks and provenance work.

## Next deliverable: analytic bodies with kernel ancestors

- [x] Reproduce a kernel-resolved ancestor moving the scene while an analytic planet and its spacecraft remain behind.
- [x] Compose bounded analytic host chains with kernel-resolved ancestors, including velocity and selected SPK spacecraft; label the mixed source.
- [x] Run the full workspace gate; commit after the final documentation and diff checks. Natural satellites without task ephemerides and other global origins remain explicitly unavailable or incomplete.

## Next deliverable: natural satellite hosts and orbital initial conditions

- [x] Reproduce and correct the true/mean anomaly error with independent elliptical-orbit checks.
- [x] Compose user-defined host-relative satellite orbits with a natural satellite's selected, directly geocentric SPK state; verify refusal without a kernel and preserve unsupported Earth-fixed behavior.
- [x] Run full checks; commit after the final documentation and diff checks. Relative SPK host chains, surface attitude and complete provenance remain future work.

## Remove faulty legacy paths

- [x] Reproduce and remove the legacy 3D snapshot's independent propagation and implicit rebasing. All 3D snapshot callers now provide explicit state resolvers.
- [x] Remove the unused JSON spacecraft-state bypass and reject malformed body kernels instead of silently falling back in the scene.
- [x] Run full checks; commit after final documentation and diff checks. Migrate 2D state consumers, then remove the old software 3D builder and any helpers no longer required; do not retain compatibility paths for their own sake.

## Migrate Earth map state consumers

- [x] Require mission/host state providers for 2D positions, tracks, sensor markers, picking and access overlays; reject wrong frame/host and report missing data.
- [x] Remove fabricated sensor footprint and unused direction map; avoid connecting across missing samples or the map seam. Inspect an offscreen 2D image.
- [x] Run full checks; commit after final documentation and diff checks. Remove the obsolete software 3D builder and dead helpers next; implement real footprints and bounded SPK tracks as separately verified capabilities.

## Build storage control

- [x] Measure and clean disposable historical Cargo artifacts while retaining current executables.
- [x] Disable default development/test debug information and incremental caching; measure a clean build and compare release size and a propagation workload before choosing release optimization.
- [x] Recheck the final configuration and remove dedicated validation targets with Cargo; commit after the final documentation and diff checks.

The remaining P1/P2/P3 work follows the acceptance requirements in `docs/project-plan.md`; completing these deliverables does not claim those stages are complete.
