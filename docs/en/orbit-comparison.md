# N7 · Orbit state comparisons at exact epochs

2026-12-30 · P2ex · [中文](../orbit-comparison.md)

This owner-run tool compares geocentric position and velocity for one Earth satellite. It propagates a TLE in an isolated project snapshot. The external ephemeris never becomes the mission source. Record public regressions, self-replays and independently reviewed external runs separately. No STK 13.1 measurement has been authenticated.

## Freeze the plan first

1. Keep the authorized project snapshot and JSON specification outside the repository. Check the TLE, model settings, Earth constants, axes, time data and analysis interval. Choose a positive integer step in seconds that partitions the whole interval. Document both strict limits in advance. These example limits apply only to the Vallado 00005 public regression.

```json
{
  "reference": "public",
  "objectId": 1,
  "oemObjectId": "1958-002B",
  "propagator": "sgp4",
  "frame": "TEME",
  "timeSystem": "UTC",
  "stepSeconds": 21600,
  "positionLimitKm": 0.0001,
  "velocityLimitKmS": 1e-7
}
```

2. Run the first command before inspecting reference results. Retain the plan digest and build identity independently. A byte change in the project or plan requires fresh review. Substitute actual paths for file arguments. Each digest is the SHA-256 of the original bytes in 64 lowercase hexadecimal digits.

```text
cargo xtask parity plan PROJECT SPEC NEW_PLAN
cargo xtask parity measure PROJECT PLAN PLAN_SHA OEM OEM_SHA NEW_REPORT
cargo xtask parity verify PROJECT PLAN PLAN_SHA OEM OEM_SHA REPORT REPORT_SHA
```

3. Select `public` or declare the actual version used, for example `stk-13.1.0`. See the CCSDSv2 export options in [Ansys STK ExportDataFile](https://help.agi.com/stkdevkit/SubSystems/connectCmds/Content/cmd_ExportDataFile.htm). Retain provenance, model settings, time and frame conventions and an independently verified OEM digest. Never edit the export to pass validation or commit STK output. Interpret residuals only after confirming compatible time, axes and models.
4. Run the second command and retain the report digest separately. Run the third to recompute and compare every report byte. Use the same build and platform since propagation and displayed floating-point values can vary. Destinations must be new files. Discard partial output after a write failure.

## Acceptance criteria

- Project satellite ID and model must match. Supported models are `sgp4`, `j2`, `j4` and `twobody`. Match the OEM name to the project and its ID to `oemObjectId`. The center must be Earth. The project's CCSDS 502.0-B-3 readers accept a single UTF-8 OEM 2.0 segment in KVN or XML for this check. Omit acceleration and extra metadata.
- Match `TEME`, `ICRF`, `GCRF` or `EME2000` exactly. The last maps to engine J2000. Never relabel axes. TEME rejects interpolation declarations. Other axes use the shared OEM validation. Only original nodes are compared.
- Select UTC or TAI input. Sample in elapsed TAI seconds with 2 to 10,081 inclusive nodes. Any usable interval must share the full endpoints. Each epoch must match to the nanosecond and round-trip through the mission API. Reported `taiNs` counts TAI nanoseconds from 2000-01-01T00:00:00Z. Project and OEM inputs are each limited to 8 MiB, specification and plan to 8 KiB each and report to 16 MiB.

## Proofs and temporary files

Each `cargo xtask lean` run creates its own build directory and cleans it on success or error. Explicitly exported evidence survives cleanup. Forced termination can leave a directory behind. Existing directories are neither reused nor automatically deleted. Keep other data outside the compiler workspace.

## Interpret the report

Each vector is mission minus reference, in km or km/s. Represent each finite binary64 operand as an integer times 2⁻¹⁰⁷⁴ before subtracting and summing squares in integers. Both distances must fall strictly below their positive limits. Equality fails. Exact squared distances determine the worst nodes, with the earliest zero-based index winning ties. Displayed differences and norms can round. The Lean audit of `Stkcraft.module_orbit_residual` covers equivalence of the distance criterion under a common positive scale. Decimal conversion, propagator implementations and reference provenance remain outside that proof.

Valid out-of-limit runs retain a report. Measurement and replay both exit unsuccessfully for such a report. Inspect `failedSamples`, `worstPositionNode`, `worstVelocityNode` and the row flags. Digests bind bytes only. Keep `referenceAuthenticated=false` and `productParity=unverified`. Never extrapolate to intermediate times, a population of orbits or product readiness.

`cargo test -p xtask parity::` checks TEME vectors at 0 and 360 minutes from Vallado et al., AIAA 2006-6753 Rev 3, appendices D/E, case 00005. The seven-day hourly SGP4 and J2 grids use synthetic data from the same service to test coverage and rejection of a missing node only.
