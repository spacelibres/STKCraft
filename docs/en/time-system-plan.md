# Time system redesign and acceptance

> 2026-12-13 · In progress. Scenario, frame, ephemeris, propagation and rendering instants all use integer-nanosecond `Epoch`; `TaiSeconds(f64)` and the legacy floating-point time functions are removed. TDB is still an unverified single-sine approximation. This is not an end-to-end accuracy claim.

Use the public [hifitime capability description](https://github.com/spacelibres/hifitime) as a reference for separating instants, durations and time scales. Its MPL-2.0 licence is outside this project's dependency policy; do not depend on it or copy its implementation. Base UTC and leap seconds on IERS bulletins and [CGPM Resolution 5 (2026)](https://www.bipm.org/en/cgpm-2026/resolution-5); use the [NAIF time specification](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html) for SPICE ET/TDB conversion.

## Unified contract

1. One absolute instant type stores integer nanoseconds on the TAI timeline, relative to the instant `2000-01-01T00:00:00 UTC`; signed durations also use integer nanoseconds. Overflow and unsupported dates return errors.
2. TAI, TT and GPS readings explicitly identify their time scale, with each scale's `2000-01-01 00:00:00` as zero. TT minus TAI is 32.184 seconds; TAI minus GPS is 19 seconds. UTC conversion uses the leap table and calendar; historical `23:59:60` must remain distinct from its neighbours.
3. TDB/ET is a separate numerical boundary: identify the model and validity instead of treating a single-term approximation as exact. Check NAIF LSK parameters and independent vectors; do not present SPK double precision as integer-epoch precision. UT1 requires sourced EOP data.
4. Project files and command interfaces preserve exact values, origin and scale. Increment the schema and reject old formats without modifying the input file. Convert to floating point only at documented propagation and graphics boundaries, stating precision loss and range. Remove the old floating-point instant as a competing authority.
5. Date formats and JD/MJD must specify scale and leap-second semantics. Intervals, trajectory sampling, caches, logs, reports, CCSDS, NAIF, UI and control must use the same instant rather than implicit separate origins.

## Order and acceptance

- Establish and test integer instants, durations, UTC and TAI/TT/GPS readings against 1972, 2000, the 2016 leap second, the 2027 freeze boundary, distant dates and nanosecond values. Core tests pass; scenario and orbit epochs now use schema 11 integer seconds and nanoseconds, and old project schemas are rejected. Scenario and TLE epochs are subtracted before conversion to a floating propagation duration.
- Scenario and orbit epochs, commands, UI time and caches use integer instants. SPK scene states and trajectories use a verified external LSK model and log its digest. Integrators, frames, analytic ephemerides, some rendering and non-Earth attitude still need migration; `TaiSeconds` and the old single-term TDB approximation remain. The system is not yet unified: migrate the remaining paths and remove the old implementation without a compatibility fallback.
- The local NAIF LSK hash matches the downloaded file and its leap table matches the project policy; a published NAIF ET example exercises the model. Physical accuracy and the valid range are not yet fully verified. UTC JD/MJD rejects leap-second instants as ambiguous. UTC still uses a built-in frozen table, so the LSK is not the sole UTC data source. EOP provenance and CCSDS time-code boundaries remain to be validated; round trips alone do not establish physical accuracy.
- Finally run the full test suite, WASM and native builds; inspect actual application time displays and logs, and record what was verified, precision ranges and remaining limitations.

- 2026-12-13 (0.1.60): frames transforms and the scenario and render time entry points take `Epoch`, with TT/UT1 differenced in integer nanoseconds; analytic ephemerides, body attitude, SPICE and HPOP still use `TaiSeconds` and convert at the frames boundary.
- 2026-12-13 (0.1.63): analytic ephemerides, body attitude, the SPICE time boundary and HPOP integration take `Epoch`, with TT/TDB differenced from J2000.0 in integer nanoseconds; `TaiSeconds` remains only in formatting, mathlib, STK import and `engine_tai`.
- 2026-12-13 (0.1.64): `TaiSeconds`, the legacy f64 time functions (UTC/TT/GPS/TDB conversions, `tdb_elapsed_seconds`, the `format_time` family) and `engine_tai` are removed; formatting uses only `format_epoch`, STK import keeps exact `Epoch` values, and `epoch_from_tdb_seconds_since_j2000` inverts the same single-sine model. The mathlib time formulas are independent f64 reference implementations for the formula registry, not a second clock.
